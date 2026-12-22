//! Shared run records. Only headless jobs own a separate simulation.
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

#[derive(Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Start {
    map_session: String,
    revision: u64,
    seed: u64,
    /// Positive number of two-second simulation steps.
    ticks: u64,
    /// Nonempty list of distinct zero-based street indices.
    metric_streets: Vec<usize>,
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
    job_id: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Page {
    job_id: String,
    /// Number of measurements to skip. Defaults to zero.
    offset: Option<usize>,
}

#[derive(Clone, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Continue {
    map_session: String,
    revision: u64,
    ticks: u64,
    metric_streets: Vec<usize>,
}

#[derive(Clone, Serialize, JsonSchema)]
#[serde(untagged)]
pub(super) enum Input {
    Fresh(Start),
    Continue(Continue),
}

impl Input {
    fn matches<S>(&self, session: &MapSession<S>) -> bool {
        let (id, revision) = match self {
            Self::Fresh(i) => (&i.map_session, i.revision),
            Self::Continue(i) => (&i.map_session, i.revision),
        };
        session.matches_snapshot(id, Some(revision))
    }
}

pub(super) enum Operation {
    Start(Input),
    Status(Id),
    Cancel(Id),
    Result(Page),
}

#[derive(Clone, Copy, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
enum Status {
    Running,
    Completed,
    Cancelled,
    Failed,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct Progress {
    job_id: String,
    status: Status,
    requested_ticks: u64,
    actual_ticks: u64,
    simulated_seconds: u64,
    complete: bool,
    modified: bool,
    error: Option<String>,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct Record {
    #[serde(flatten)]
    progress: Progress,
    schema_version: u32,
    fluvi_version: String,
    request: Input,
    start_tick: u64,
    start_clock: [u8; 4],
    initial_vehicles: Vec<Vehicle>,
    interventions: Vec<Intervention>,
    map_json: String,
    scenario_json: String,
    rain_active: bool,
    generation_override: Option<f64>,
    vehicles: Vec<Vehicle>,
    units: serde_json::Value,
    measurements: Vec<Sample>,
    next_offset: Option<usize>,
}

#[derive(Clone, Serialize, JsonSchema)]
struct Intervention {
    /// Completed experiment ticks before this change, independent of clock edits.
    tick: u64,
    origin: &'static str,
    kind: &'static str,
    details: serde_json::Value,
}

#[derive(Default)]
pub(super) struct Jobs {
    runs: VisibleExperiments,
    isolated: Option<MapDocument>,
}

impl Jobs {
    pub fn advance(&mut self) -> bool {
        if self.runs.running() {
            let map = self.isolated.as_mut().expect("seeded job");
            map.tick();
            self.runs.sample(map);
        }
        self.runs.running()
    }

    pub fn handle(&mut self, op: Operation, session: &MapSession<()>) -> Outcome {
        if let Operation::Start(input) = &op
            && !input.matches(session)
        {
            return Outcome::Changed;
        }
        let map = if matches!(op, Operation::Cancel(_)) {
            self.isolated.as_ref().unwrap_or(session.document())
        } else {
            session.document()
        };
        let (response, seeded) = self.runs.apply(op, map, 0);
        if seeded.is_some() {
            self.isolated = seeded;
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
pub struct VisibleExperiments(Option<Job>);

impl VisibleExperiments {
    pub fn intervene(
        &mut self,
        origin: &'static str,
        kind: &'static str,
        details: serde_json::Value,
    ) {
        if let Some(job) = &mut self.0
            && job.status == Status::Running
        {
            job.interventions.push(Intervention {
                tick: job.metrics.history().len() as u64,
                origin,
                kind,
                details,
            });
        }
    }

    pub fn reconcile(&mut self, map: &MapDocument, deleted: Option<usize>) {
        if let Some(job) = &mut self.0
            && job.status == Status::Running
        {
            let streets = map.model().streets();
            let mut included = job.metrics.included().to_vec();
            if let Some(index) = deleted {
                included.remove(index);
            }
            included.resize(streets.len(), false);
            job.metrics.reconcile(streets, deleted);
            job.metrics.set_included(streets, included);
        }
    }

    pub fn replaced(&mut self, map: &MapDocument, origin: &'static str) {
        if self.running() {
            self.intervene(origin, "workspaceReplace", serde_json::Value::Null);
            self.0.as_mut().unwrap().finish(Status::Cancelled, map);
        }
    }

    pub fn running(&self) -> bool {
        self.0.as_ref().is_some_and(|j| j.status == Status::Running)
    }

    pub fn sample(&mut self, map: &MapDocument) {
        if let Some(job) = &mut self.0
            && job.status == Status::Running
        {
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
            Operation::Status(ref id) | Operation::Cancel(ref id) => &id.job_id,
            Operation::Result(ref page) => &page.job_id,
            Operation::Start(input) => {
                if self.running() {
                    return (Outcome::Busy, None);
                }
                match Job::new(input, map, tick) {
                    Ok((job, seeded)) => {
                        let progress = job.progress();
                        self.0 = Some(job);
                        return (Outcome::Progress(progress), seeded);
                    }
                    Err(message) => return (Outcome::Invalid(message.into()), None),
                }
            }
        };
        let Some(job) = self.0.as_mut().filter(|job| &job.id == id) else {
            return (Outcome::MissingJob, None);
        };
        if matches!(op, Operation::Cancel(_)) && job.status == Status::Running {
            job.finish(Status::Cancelled, map);
        }
        if let Operation::Result(page) = op {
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
    start_tick: u64,
    start_clock: [u8; 4],
    initial_vehicles: Vec<Vehicle>,
    vehicles: Vec<Vehicle>,
    rain_active: bool,
    generation_override: Option<f64>,
    status: Status,
    map_json: String,
    scenario_json: String,
    metrics: Metrics,
}

impl Job {
    fn new(
        request: Input,
        source: &MapDocument,
        tick: u64,
    ) -> Result<(Self, Option<MapDocument>), &'static str> {
        let (ticks, roads) = match &request {
            Input::Fresh(i) => (i.ticks, &i.metric_streets),
            Input::Continue(i) => (i.ticks, &i.metric_streets),
        };
        if ticks == 0 || ticks.checked_mul(SECONDS_PER_TICK.into()).is_none() {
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
        let (map_json, scenario) = source
            .experiment_inputs()
            .map_err(|_| "Cannot capture the working scenario.")?;
        let seeded = if let Input::Fresh(request) = &request {
            let [d, h, m, s] = request.initial.clock;
            let clock = Clock::new(d, h, m, s).ok_or("Invalid initial clock.")?;
            let mut map = MapDocument::parse_seeded(&map_json, request.seed)
                .map_err(|_| "Cannot reconstruct the working map.")?;
            map.load_scenario(&scenario)
                .map_err(|_| "Cannot restore the working scenario.")?;
            let (active, probability) = source.model().rain();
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
        Ok((
            Self {
                interventions: Vec::new(),
                id: uuid::Uuid::new_v4().to_string(),
                request,
                status,
                map_json,
                scenario_json: scenario.to_json(),
                ticks,
                start_tick: if seeded.is_some() { 0 } else { tick },
                start_clock: map.time().clock.parts(),
                initial_vehicles: Vehicle::collect(map),
                vehicles: if status == Status::Failed {
                    Vehicle::collect(map)
                } else {
                    Vec::new()
                },
                rain_active: map.model().rain().0,
                generation_override: map.model().generation_override(),
                metrics,
            },
            seeded.filter(|_| status == Status::Running),
        ))
    }

    fn finish(&mut self, status: Status, map: &MapDocument) {
        self.status = status;
        self.vehicles = Vehicle::collect(map);
    }

    fn progress(&self) -> Progress {
        let history = self.metrics.history();
        Progress {
            job_id: self.id.clone(),
            status: self.status,
            requested_ticks: self.ticks,
            modified: !self.interventions.is_empty(),
            actual_ticks: history.len() as u64,
            simulated_seconds: history.last().map_or(0, |p| p.elapsed_seconds),
            complete: self.status == Status::Completed,
            error: (self.status == Status::Failed)
                .then(|| "Cannot allocate metric history.".into()),
        }
    }

    fn record(&self, offset: usize) -> Outcome {
        let history = self.metrics.history();
        let Some(rest) = history.get(offset..) else {
            return Outcome::Invalid("Offset exceeds recorded ticks.".into());
        };
        let end = rest.len().min(1024);
        Outcome::Record(Box::new(Record {
            progress: self.progress(),
            schema_version: 1,
            fluvi_version: env!("CARGO_PKG_VERSION").into(),
            request: self.request.clone(),
            map_json: self.map_json.clone(),
            scenario_json: self.scenario_json.clone(),
            start_tick: self.start_tick,
            start_clock: self.start_clock,
            initial_vehicles: self.initial_vehicles.clone(),
            interventions: self.interventions.clone(),
            rain_active: self.rain_active,
            generation_override: self.generation_override,
            vehicles: self.vehicles.clone(),
            units: serde_json::json!({"population":"vehicles","density":"%","speed":"%",
                "netChange":"vehicles/s","throughput":"vehicles/s","entropy":"bits","elapsedSeconds":"s"}),
            measurements: rest[..end].iter().map(Sample::from).collect(),
            next_offset: (end < rest.len()).then_some(offset + end),
        }))
    }
}
