//! Shared records for visible experiments and isolated simulations.
use super::{
    Outcome,
    snapshot::{Sample, Vehicle},
};
use crate::map_session::MapSession;
use ca_core::{
    map_json::MapDocument,
    metrics::Metrics,
    virtual_time::{Clock, SECONDS_PER_TICK},
};
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
mod batch;
mod bundle;
pub(super) use bundle::Bundle;
mod desktop;
pub(super) use batch::BatchStart;
pub use desktop::{BatchActivity, DesktopBatches, RunLabel, VisibleActivity, WatchFrame};

#[derive(Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Start {
    #[serde(flatten)]
    run: Continue,
    seed: u64,
    initial: Initial,
}

#[derive(Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Initial {
    /// Sunday-based weekday, hour, minute, second.
    clock: [u8; 4],
    /// Seeded fill of empty cells, 0 (empty) through 1 (full).
    fill_probability: f64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Id {
    pub(super) job_id: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Page {
    job_id: String,
    run_index: Option<usize>,
    /// Number of measurements to skip. Defaults to zero.
    offset: Option<usize>,
}

impl Page {
    pub(super) fn first(job_id: String, run_index: Option<usize>) -> Self {
        Self {
            job_id,
            run_index,
            offset: None,
        }
    }
}

#[derive(Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Continue {
    map_session: String,
    revision: u64,
    /// Positive number of two-second simulation steps.
    ticks: u64,
    /// Nonempty list of distinct zero-based street indices.
    metric_streets: Vec<usize>,
}

#[derive(Clone, Serialize, JsonSchema)]
#[serde(untagged)]
pub(super) enum Input {
    Fresh(Start),
    Continue(Continue),
}

impl Input {
    fn run(&self) -> &Continue {
        match self {
            Self::Fresh(i) => &i.run,
            Self::Continue(i) => i,
        }
    }

    fn matches<S>(&self, session: &MapSession<S>) -> bool {
        session.matches_snapshot(&self.run().map_session, Some(self.run().revision))
    }
}

pub(super) enum Operation {
    Batch(BatchStart),
    Start(Input),
    Status(Id),
    Cancel(Id),
    Result(Page),
    Bundle(Id),
}

#[derive(Clone, Copy, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Running,
    Completed,
    Cancelled,
    Failed,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct Progress {
    #[serde(skip_serializing_if = "Option::is_none")]
    batch: Option<Box<batch::Counts>>,
    job_id: String,
    status: Status,
    requested_ticks: u64,
    actual_ticks: u64,
    simulated_seconds: u64,
    complete: bool,
    modified: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error_code: Option<&'static str>,
    error: Option<String>,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct Record<'a> {
    /// Final speed minus run zero's final speed, for completed batch runs.
    #[serde(skip_serializing_if = "Option::is_none")]
    speed_delta_percentage_points: Option<f64>,
    #[serde(flatten)]
    progress: Progress,
    schema_version: u32,
    fluvi_version: String,
    request: &'a Input,
    #[serde(flatten)]
    initial: &'a StartingState,
    interventions: &'a [Intervention],
    map_json: &'a str,
    scenario_json: &'a str,
    vehicles: &'a [Vehicle],
    units: serde_json::Value,
    #[schemars(with = "Vec<Sample>")]
    measurements: Measurements<'a>,
    next_offset: Option<usize>,
}

struct Measurements<'a>(&'a [ca_core::metrics::Point]);

impl Serialize for Measurements<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.iter().map(Sample::from))
    }
}

/// Only terminal jobs can be shared with a reader.
pub(super) struct Finished {
    job: Arc<Job>,
    offset: usize,
    batch: Option<batch::Counts>,
    delta: Option<f64>,
}

#[derive(Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct StartingState {
    start_tick: u64,
    start_clock: [u8; 4],
    initial_vehicles: Vec<Vehicle>,
    /// Pairs of building index and occupied spaces.
    initial_parking: Vec<(usize, usize)>,
    initial_accidents: Vec<Accident>,
    rain_active: bool,
    generation_override: Option<f64>,
}

#[derive(Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct Accident {
    street: usize,
    lane: usize,
    cell: usize,
    remaining_ticks: u32,
}

impl StartingState {
    fn capture(map: &MapDocument, start_tick: u64) -> Self {
        let model = map.model();
        Self {
            start_tick,
            start_clock: map.time().clock.parts(),
            initial_vehicles: Vehicle::collect(map),
            initial_parking: (0..map.buildings().len())
                .filter_map(|i| model.parking(i).map(|p| (i, p.occupied())))
                .collect(),
            initial_accidents: model
                .active_accidents()
                .map(|(cell, remaining_ticks)| Accident {
                    street: cell.street,
                    lane: cell.lane,
                    cell: cell.index,
                    remaining_ticks,
                })
                .collect(),
            rain_active: model.rain().0,
            generation_override: model.generation_override(),
        }
    }
}

#[derive(Clone, Copy, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Origin {
    Human,
    Agent,
}

#[derive(Clone, Serialize, JsonSchema)]
struct Intervention {
    /// Completed experiment ticks before this change, independent of clock edits.
    tick: u64,
    origin: Origin,
    kind: &'static str,
    details: serde_json::Value,
}

#[derive(Default)]
pub(super) struct Jobs {
    batch: Option<batch::Batch>,
    runs: ExperimentRuns,
    isolated: Option<MapDocument>,
}

impl Jobs {
    pub fn advance(&mut self) -> bool {
        if self.runs.running() {
            let map = self.isolated.as_mut().expect("seeded job");
            map.tick();
            self.runs.sample(map);
            if !self.runs.running()
                && let Some(batch) = &mut self.batch
            {
                let current = self.runs.0.as_mut().expect("active batch");
                self.isolated = batch.next(current);
            }
        }
        self.runs.running()
    }

    pub fn handle(&mut self, op: Operation, session: &MapSession<()>) -> Outcome {
        if let Operation::Bundle(id) = &op
            && let Some(batch) = &self.batch
        {
            return batch.bundle(id, &self.runs);
        }
        let map = match op {
            Operation::Batch(_) if self.runs.running() => return Outcome::Busy,
            Operation::Batch(start) => return self.start_batch(start, session),
            Operation::Start(ref input) if !input.matches(session) => return Outcome::Changed,
            Operation::Result(ref page) => {
                if let Some(batch) = &self.batch {
                    return batch.result(page, &self.runs);
                }
                session.document()
            }
            Operation::Cancel(_) => self.isolated.as_ref().unwrap_or(session.document()),
            _ => session.document(),
        };
        let starting = matches!(op, Operation::Start(_));
        let (mut response, seeded) = self.runs.apply(op, map, 0);
        if let Outcome::Progress(progress) = &mut response {
            if starting {
                self.batch = None;
                self.isolated = seeded;
            } else if let Some(batch) = &self.batch {
                batch.update_progress(progress);
            }
        }
        response
    }
}

pub struct ExperimentRequest(super::Request);

impl ExperimentRequest {
    pub fn fresh(&self) -> bool {
        matches!(
            self.0.command,
            super::Command::Experiment(Operation::Start(Input::Fresh(_)))
        )
    }
}

impl super::Request {
    pub fn is_experiment(&self) -> bool {
        matches!(self.command, super::Command::Experiment(_))
    }

    pub fn experiment<S>(self, session: &MapSession<S>, busy: bool) -> Option<ExperimentRequest> {
        let super::Command::Experiment(op) = &self.command else {
            return None;
        };
        let error = if !self.client.execution_granted() || !self.client.map_read_granted() {
            Outcome::Denied
        } else if matches!(op, Operation::Batch(_)) && busy {
            Outcome::Busy
        } else if let Operation::Start(input) = op {
            if !input.matches(session) {
                Outcome::Changed
            } else if busy {
                Outcome::Busy
            } else {
                return Some(ExperimentRequest(self));
            }
        } else {
            return Some(ExperimentRequest(self));
        };
        let _ = self.reply.send(error);
        None
    }
}

#[derive(Default)]
pub struct ExperimentRuns(Option<Arc<Job>>);

impl ExperimentRuns {
    fn active(&mut self) -> Option<&mut Job> {
        self.0
            .as_mut()
            .filter(|job| job.status == Status::Running)
            .map(|job| Arc::get_mut(job).expect("running jobs are private"))
    }
    pub fn check_step(&self, ticks: u32) -> Result<(), &'static str> {
        if let Some(job) = &self.0
            && job.status == Status::Running
            && u64::from(ticks) > job.ticks - job.metrics.history().len() as u64
        {
            return Err("Step exceeds the remaining experiment ticks.");
        }
        Ok(())
    }

    pub fn playback(&mut self, origin: Origin, before: (bool, f64), after: (bool, f64)) {
        if before.0 != after.0 {
            self.intervene(origin, "playing", after.0.into());
        }
        if before.1 != after.1 {
            self.intervene(origin, "speed", after.1.into());
        }
    }

    pub fn intervene(&mut self, origin: Origin, kind: &'static str, details: serde_json::Value) {
        if let Some(job) = self.active() {
            job.interventions.push(Intervention {
                tick: job.metrics.history().len() as u64,
                origin,
                kind,
                details,
            });
        }
    }

    pub fn vertex_changed(&mut self, scene: &ca_gpu::TrafficScene, street: usize) {
        if let Some(job) = self.active() {
            scene.update_heatmap_street(street, &mut job.heatmap);
        }
    }

    pub fn reconcile(&mut self, map: &MapDocument, deleted: Option<usize>) {
        if let Some(job) = self.active() {
            job.heatmap = ca_core::heatmap::Snapshot::from_document(map);
            let streets = map.model().streets();
            job.vehicles
                .reserve(streets.iter().map(|s| s.cells().len()).sum());
            let mut included = job.metrics.included().to_vec();
            if let Some(index) = deleted {
                included.remove(index);
            }
            included.resize(streets.len(), false);
            job.metrics.reconcile(streets, deleted);
            job.metrics.set_included(streets, included);
        }
    }

    pub fn replaced(&mut self, map: &MapDocument, origin: Origin) {
        if self.running() {
            self.intervene(origin, "workspaceReplace", serde_json::Value::Null);
            self.active().unwrap().finish(Status::Cancelled, map);
        }
    }

    pub fn running(&self) -> bool {
        self.0.as_ref().is_some_and(|j| j.status == Status::Running)
    }

    pub fn sample(&mut self, map: &MapDocument) {
        if let Some(job) = self.active() {
            job.metrics.update(map.model().streets(), map.time().clock);
            if job.metrics.history().len() as u64 == job.ticks {
                job.finish(Status::Completed, map);
            }
        }
    }

    /// Returns the requested playback change, if any.
    pub fn handle(
        &mut self,
        ExperimentRequest(request): ExperimentRequest,
        scene: &mut ca_gpu::TrafficScene,
    ) -> Option<bool> {
        let super::Command::Experiment(op) = request.command else {
            unreachable!()
        };
        let before = self.running();
        let (response, seeded) =
            self.apply(op, scene.document(), scene.metrics().history().len() as u64);
        if let Some(map) = seeded {
            scene.restart_traffic(map);
        }
        let _ = request.reply.send(response);
        (before != self.running()).then_some(self.running())
    }

    fn apply(
        &mut self,
        op: Operation,
        map: &MapDocument,
        tick: u64,
    ) -> (Outcome, Option<MapDocument>) {
        let id = match op {
            Operation::Batch(_) => return (Outcome::Denied, None),
            Operation::Status(ref id) | Operation::Cancel(ref id) | Operation::Bundle(ref id) => {
                &id.job_id
            }
            Operation::Result(ref page) => &page.job_id,
            Operation::Start(input) => {
                if self.running() {
                    return (Outcome::Busy, None);
                }
                match Job::new(input, map, tick, None) {
                    Ok((job, seeded)) => {
                        let progress = job.progress();
                        self.0 = Some(Arc::new(job));
                        return (Outcome::Progress(progress), seeded);
                    }
                    Err(message) => return (Outcome::Invalid(message.into()), None),
                }
            }
        };
        let Some(job) = self.0.as_mut().filter(|job| &job.id == id) else {
            return (Outcome::MissingJob, None);
        };
        if matches!(op, Operation::Bundle(_)) {
            return (Bundle::single(job), None);
        }
        if matches!(op, Operation::Cancel(_)) && job.status == Status::Running {
            Arc::get_mut(job)
                .expect("running job")
                .finish(Status::Cancelled, map);
        }
        if let Operation::Result(page) = op {
            if page.run_index.is_some() {
                return (
                    Outcome::Invalid("Only batches accept runIndex.".into()),
                    None,
                );
            }
            if job.status == Status::Running {
                return (Outcome::Busy, None);
            }
            return (job.record(page.offset.unwrap_or_default()), None);
        }
        (Outcome::Progress(job.progress()), None)
    }
}

struct Job {
    interventions: Vec<Intervention>,
    id: String,
    request: Input,
    ticks: u64,
    initial: StartingState,
    vehicles: Vec<Vehicle>,
    status: Status,
    map_json: Arc<str>,
    scenario_json: String,
    metrics: Metrics,
    final_time: ca_core::virtual_time::VirtualTime,
    heatmap: ca_core::heatmap::Snapshot,
}

impl Job {
    fn valid_ticks(ticks: u64) -> bool {
        ticks > 0 && ticks.checked_mul(SECONDS_PER_TICK.into()).is_some()
    }

    fn final_speed(&self) -> f64 {
        self.metrics.history().last().expect("completed tick").speed
    }

    fn new(
        request: Input,
        source: &MapDocument,
        tick: u64,
        supplied: Option<(Arc<str>, ca_core::scenario_json::Scenario)>,
    ) -> Result<(Self, Option<MapDocument>), &'static str> {
        let ticks = request.run().ticks;
        let roads = &request.run().metric_streets;
        if !Self::valid_ticks(ticks) {
            return Err("Supply positive ticks with a duration that fits in u64 seconds.");
        }
        let mut selected = vec![false; source.model().streets().len()];
        if roads.is_empty() {
            return Err("Select at least one metric street.");
        }
        for &street in roads {
            let flag = selected.get_mut(street).ok_or("Unknown metric street.")?;
            if *flag {
                return Err("Duplicate metric street.");
            }
            *flag = true;
        }
        let (map_json, scenario, probability) = if let Some((json, scenario)) = supplied {
            let probability = scenario.probability();
            (json, scenario, probability)
        } else {
            let (json, scenario) = source
                .experiment_inputs()
                .map_err(|_| "Cannot capture the working scenario.")?;
            (json.into(), scenario, source.model().rain().1)
        };
        let seeded = if let Input::Fresh(request) = &request {
            let [d, h, m, s] = request.initial.clock;
            let clock = Clock::new(d, h, m, s).ok_or("Invalid initial clock.")?;
            let mut map = MapDocument::parse_seeded(&map_json, request.seed)
                .map_err(|_| "Cannot reconstruct the working map.")?;
            map.load_scenario(&scenario)
                .map_err(|_| "Cannot restore the working scenario.")?;
            let active = source.model().rain().0;
            map.model_mut()
                .set_rain(active, probability)
                .expect("working rain");
            map.model_mut()
                .set_generation_override(source.model().generation_override())
                .expect("working generation");
            map.reset_scenario_time(clock);
            map.model_mut()
                .random_fill(request.initial.fill_probability)
                .map_err(|_| "Supply fillProbability between 0 and 1.")?;
            Some(map)
        } else {
            None
        };
        let map = seeded.as_ref().unwrap_or(source);
        let streets = map.model().streets();
        let mut metrics = Metrics::new(streets);
        metrics.set_included(streets, selected);
        let status =
            if usize::try_from(ticks).is_ok_and(|ticks| metrics.reserve_history(ticks).is_ok()) {
                Status::Running
            } else {
                Status::Failed
            };
        let mut vehicles = Vec::new();
        let status = if status == Status::Running
            && vehicles
                .try_reserve_exact(streets.iter().map(|s| s.cells().len()).sum())
                .is_err()
        {
            Status::Failed
        } else {
            status
        };
        if status == Status::Failed {
            Vehicle::collect_into(map, &mut vehicles);
        }
        Ok((
            Self {
                interventions: Vec::new(),
                id: uuid::Uuid::new_v4().to_string(),
                request,
                status,
                map_json,
                scenario_json: scenario.to_json(),
                ticks,
                initial: StartingState::capture(map, if seeded.is_some() { 0 } else { tick }),
                vehicles,
                metrics,
                final_time: map.time().clone(),
                heatmap: ca_core::heatmap::Snapshot::from_document(map),
            },
            seeded.filter(|_| status == Status::Running),
        ))
    }

    fn finish(&mut self, status: Status, map: &MapDocument) {
        self.status = status;
        self.final_time.clone_from(map.time());
        self.heatmap.refresh_traffic(map.model().streets());
        Vehicle::collect_into(map, &mut self.vehicles);
    }

    fn progress(&self) -> Progress {
        let history = self.metrics.history();
        Progress {
            batch: None,
            job_id: self.id.clone(),
            status: self.status,
            requested_ticks: self.ticks,
            modified: !self.interventions.is_empty(),
            actual_ticks: history.len() as u64,
            simulated_seconds: history.last().map_or(0, |p| p.elapsed_seconds),
            complete: self.status == Status::Completed,
            error_code: (self.status == Status::Failed).then_some("resource_exhausted"),
            error: (self.status == Status::Failed)
                .then(|| "Cannot allocate experiment buffers.".into()),
        }
    }

    fn record(self: &Arc<Self>, offset: usize) -> Outcome {
        if offset > self.metrics.history().len() {
            return Outcome::Invalid("Offset exceeds recorded ticks.".into());
        }
        Outcome::Record(self.finished(offset))
    }

    fn finished(self: &Arc<Self>, offset: usize) -> Finished {
        Finished {
            job: self.clone(),
            offset,
            batch: None,
            delta: None,
        }
    }
}

impl Finished {
    pub(super) fn images(&self, progress: impl FnMut(usize)) -> Result<Vec<u8>, String> {
        crate::metric_exports::build_image_zip_reporting(
            self.history(),
            &self.job.heatmap,
            self.job
                .metrics
                .included()
                .iter()
                .filter(|&&flag| flag)
                .count(),
            Default::default(),
            progress,
        )
    }

    pub(super) fn history(&self) -> &[ca_core::metrics::Point] {
        self.job.metrics.history()
    }

    pub(super) fn context(&self) -> crate::metric_exports::Context {
        crate::metric_exports::Context {
            time: self.job.final_time.clone(),
            export_date: crate::metric_exports::timestamp(),
        }
    }

    pub(super) fn describe(&self, result: &mut serde_json::Value) {
        let progress = self.job.progress();
        result["runStatus"] = serde_json::json!(progress.status);
        result["simulatedSeconds"] = progress.simulated_seconds.into();
        result["requestedMetricStreets"] = serde_json::json!(self.job.request.run().metric_streets);
        result["metricStreets"] = self
            .job
            .metrics
            .included()
            .iter()
            .enumerate()
            .filter_map(|(id, &included)| included.then_some(serde_json::Value::from(id)))
            .collect();
    }

    pub(super) fn page(&self) -> Record<'_> {
        self.record(self.offset, 1024)
    }

    pub(super) fn full_record(&self) -> Record<'_> {
        self.record(0, usize::MAX)
    }

    fn record(&self, offset: usize, limit: usize) -> Record<'_> {
        let job = &self.job;
        let rest = &job.metrics.history()[offset..];
        let end = rest.len().min(limit);
        let mut progress = job.progress();
        progress.batch = self.batch.clone().map(Box::new);
        Record {
            speed_delta_percentage_points: self.delta,
            progress,
            schema_version: 1,
            fluvi_version: env!("CARGO_PKG_VERSION").into(),
            request: &job.request,
            map_json: &job.map_json,
            scenario_json: &job.scenario_json,
            initial: &job.initial,
            interventions: &job.interventions,
            vehicles: &job.vehicles,
            units: serde_json::json!({"population":"vehicles","density":"%","speed":"%",
                "netChange":"vehicles/s","throughput":"vehicles/s","entropy":"bits","elapsedSeconds":"s"}),
            measurements: Measurements(&rest[..end]),
            next_offset: (end < rest.len()).then_some(offset + end),
        }
    }
}
