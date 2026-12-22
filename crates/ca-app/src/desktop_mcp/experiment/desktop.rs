//! The desktop batch worker owns its simulation and all retained results.
use super::*;
use crate::desktop_mcp::Command;
use crossbeam_channel::{Receiver, Sender, bounded};
use std::time::{Duration, Instant};
pub(super) const BATCH_PREFIX: &str = "batch-";

pub struct RunLabel {
    pub name: String,
    pub seed: u64,
}

pub struct BatchActivity {
    pub id: Arc<str>,
    pub runs: Arc<Vec<RunLabel>>,
    pub completed: usize,
    pub index: usize,
    pub status: Status,
    pub ticks: u64,
    pub target: u64,
    pub setup_failed: bool,
}

#[derive(Clone, Copy)]
pub struct VisibleActivity {
    pub id: uuid::Uuid,
    pub status: Status,
    pub ticks: u64,
    pub target: u64,
}

impl ExperimentRuns {
    pub fn activity(&self) -> Option<VisibleActivity> {
        let job = self.0.as_ref()?;
        Some(VisibleActivity {
            id: job.id.parse().ok()?,
            status: job.status,
            ticks: job.metrics.history().len() as u64,
            target: job.ticks,
        })
    }

    pub fn cancel_visible(&mut self, id: uuid::Uuid, map: &MapDocument) -> bool {
        if self.running() && self.activity().is_some_and(|a| a.id == id) {
            self.active().unwrap().finish(Status::Cancelled, map);
            return true;
        }
        false
    }
}

pub struct WatchFrame {
    pub id: Arc<str>,
    pub index: usize,
    pub scene: Arc<ca_gpu::TrafficScene>,
    pub cells: Vec<u32>,
    pub sky: [u8; 3],
    spare: Sender<Vec<u32>>,
}

impl Drop for WatchFrame {
    fn drop(&mut self) {
        let _ = self.spare.try_send(std::mem::take(&mut self.cells));
    }
}

enum Message {
    Request(Box<ExperimentRequest>, Option<Box<MapSession<()>>>),
    Watch(Option<(Arc<str>, usize)>),
    Cancel(String),
}

pub struct DesktopBatches {
    commands: Sender<Message>,
    pub activity: Receiver<BatchActivity>,
    pub frames: Receiver<WatchFrame>,
}

impl Default for DesktopBatches {
    fn default() -> Self {
        let (commands, input) = bounded(8);
        let (updates, activity) = bounded(1);
        let (images, frames) = bounded(1);
        let stale = activity.clone();
        std::thread::Builder::new()
            .name("fluvi-batches".into())
            .spawn(move || run(input, updates, stale, images))
            .expect("start desktop batch worker");
        Self {
            commands,
            activity,
            frames,
        }
    }
}

impl DesktopBatches {
    /// Leave visible run commands with the render owner.
    pub fn route<S>(
        &self,
        request: ExperimentRequest,
        session: &MapSession<S>,
        rain_active: bool,
    ) -> Option<ExperimentRequest> {
        let Command::Experiment(op) = &request.0.command else {
            unreachable!()
        };
        let source = match op {
            Operation::Batch(_) => Some(Box::new(session.batch_snapshot(rain_active))),
            Operation::Cancel(id) | Operation::Status(id) | Operation::Bundle(id)
                if id.job_id.starts_with(BATCH_PREFIX) =>
            {
                None
            }
            Operation::Result(page) if page.job_id.starts_with(BATCH_PREFIX) => None,
            _ => return Some(request),
        };
        if let Err(e) = self
            .commands
            .try_send(Message::Request(Box::new(request), source))
            && let Message::Request(request, _) = e.into_inner()
        {
            let _ = request.0.reply.send(Outcome::Busy);
        }
        None
    }

    pub fn watch(&self, selection: Option<(Arc<str>, usize)>) -> bool {
        self.commands.try_send(Message::Watch(selection)).is_ok()
    }

    pub fn cancel(&self, id: &str) -> bool {
        self.commands.try_send(Message::Cancel(id.into())).is_ok()
    }
}

fn run(
    input: Receiver<Message>,
    updates: Sender<BatchActivity>,
    stale: Receiver<BatchActivity>,
    frames: Sender<WatchFrame>,
) {
    let mut jobs = Jobs::default();
    // Queries use the batch's isolated map. The fallback is only needed before a start.
    let source = MapSession::new(MapDocument::empty());
    let (spare, reuse) = bounded::<Vec<u32>>(3);
    let mut watch = None;
    let mut geometry = None;
    let mut next = Instant::now();
    loop {
        let message = if jobs.runs.running() {
            match input.try_recv() {
                Ok(m) => Some(m),
                Err(crossbeam_channel::TryRecvError::Empty) => None,
                Err(_) => break,
            }
        } else {
            let Ok(m) = input.recv() else { break };
            Some(m)
        };
        let mut publish = false;
        match message {
            Some(Message::Request(request, snapshot)) => {
                let request = request.0;
                if request.reply.is_closed() {
                    continue;
                }
                if !request.client.map_read_granted() || !request.client.execution_granted() {
                    let _ = request.reply.send(Outcome::Denied);
                    continue;
                }
                let Command::Experiment(op) = request.command else {
                    unreachable!()
                };
                publish = matches!(op, Operation::Batch(_) | Operation::Cancel(_));
                let outcome = jobs.handle(op, snapshot.as_deref().unwrap_or(&source));
                if snapshot.is_some() && matches!(outcome, Outcome::Progress(_)) {
                    watch = None;
                    geometry = None;
                }
                let _ = request.reply.send(outcome);
            }
            Some(Message::Cancel(job_id)) => {
                jobs.handle(Operation::Cancel(Id { job_id }), &source);
                publish = true;
            }
            Some(Message::Watch(selection)) => {
                watch = selection;
                geometry = None;
                publish = true;
            }
            None => {}
        }
        if jobs.runs.running() && !jobs.advance() {
            publish = true;
        }
        if (publish || Instant::now() >= next)
            && let (Some(batch), Some(job)) = (&jobs.batch, &jobs.runs.0)
        {
            let state = batch.activity(job);
            if state.status != Status::Running
                || watch.as_ref().is_some_and(|(_, i)| *i < state.index)
            {
                geometry = None;
                watch = None;
            }
            if state.status == Status::Running
                && frames.is_empty()
                && watch
                    .as_ref()
                    .is_some_and(|(id, i)| *id == state.id && *i == state.index)
                && let Some(map) = &jobs.isolated
            {
                let scene = geometry
                    .get_or_insert_with(|| Arc::new(ca_gpu::TrafficScene::from_document(map)));
                let mut cells = reuse.try_recv().unwrap_or_default();
                cells.clear();
                cells.reserve(scene.cells().len());
                cells.extend(ca_gpu::TrafficScene::packed_cells(map));
                let _ = frames.try_send(WatchFrame {
                    id: state.id.clone(),
                    index: state.index,
                    scene: scene.clone(),
                    cells,
                    sky: map.map_background().rgb(map.time().clock),
                    spare: spare.clone(),
                });
            }
            let _ = stale.try_recv();
            let _ = updates.try_send(state);
            next = Instant::now() + Duration::from_millis(50);
        }
    }
}
