//! The desktop batch worker owns its simulation and all retained results.
use super::*;
use crate::desktop_mcp::Command;
use crossbeam_channel::{Receiver, Sender, bounded};
use std::time::{Duration, Instant};

pub struct RunLabel {
    pub name: String,
    pub seed: u64,
}

pub struct BatchActivity {
    pub id: String,
    pub runs: Arc<[RunLabel]>,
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
            self.0.as_mut().unwrap().finish(Status::Cancelled, map);
            return true;
        }
        false
    }
}

pub struct WatchFrame {
    pub id: String,
    pub index: usize,
    pub scene: Arc<ca_gpu::TrafficScene>,
    pub cells: Vec<u32>,
    pub sky: [u8; 3],
}

enum Message {
    Request(Box<ExperimentRequest>, Option<Box<MapSession<()>>>),
    Watch(Option<(String, usize)>),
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
    ) -> Option<ExperimentRequest> {
        let Command::Experiment(op) = &request.0.command else {
            unreachable!()
        };
        let source = match op {
            Operation::Batch(_) => Some(Box::new(session.batch_snapshot())),
            Operation::Cancel(id) | Operation::Status(id) if id.job_id.starts_with("batch-") => {
                None
            }
            Operation::Result(page) if page.job_id.starts_with("batch-") => None,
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

    pub fn watch(&self, selection: Option<(String, usize)>) -> bool {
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
    let mut source = MapSession::new(MapDocument::empty());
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
                let mut outcome = jobs.handle(op, snapshot.as_deref().unwrap_or(&source));
                if let Some(snapshot) = snapshot
                    && let Outcome::Progress(progress) = &mut outcome
                {
                    source = *snapshot;
                    watch = None;
                    geometry = None;
                    progress.job_id.insert_str(0, "batch-");
                    jobs.runs
                        .0
                        .as_mut()
                        .unwrap()
                        .id
                        .clone_from(&progress.job_id);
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
                let mut cells = Vec::with_capacity(scene.cells().len());
                cells.extend(ca_gpu::TrafficScene::packed_cells(map));
                let _ = frames.try_send(WatchFrame {
                    id: state.id.clone(),
                    index: state.index,
                    scene: scene.clone(),
                    cells,
                    sky: map.map_background().rgb(map.time().clock),
                });
            }
            let _ = stale.try_recv();
            let _ = updates.try_send(state);
            next = Instant::now() + Duration::from_millis(50);
        }
        if jobs.runs.running() && !jobs.advance() {
            geometry = None;
            watch = None;
            // Publish terminal state even if the client disconnected before the last tick.
            let state = jobs
                .batch
                .as_ref()
                .unwrap()
                .activity(jobs.runs.0.as_ref().unwrap());
            let _ = stale.try_recv();
            let _ = updates.try_send(state);
        }
    }
}
