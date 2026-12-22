//! One isolated run owned by the headless process. No updates are pushed to clients.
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

pub(super) enum Operation {
    Start(Start),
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
    error: Option<String>,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct Record {
    #[serde(flatten)]
    progress: Progress,
    schema_version: u32,
    fluvi_version: String,
    request: Start,
    map_json: String,
    scenario_json: String,
    rain_active: bool,
    generation_override: Option<f64>,
    vehicles: Vec<Vehicle>,
    units: serde_json::Value,
    measurements: Vec<Sample>,
    next_offset: Option<usize>,
}

#[derive(Default)]
pub(super) struct Jobs(Option<Job>);

impl Jobs {
    pub fn advance(&mut self) -> bool {
        self.0.as_mut().is_some_and(Job::advance)
    }

    pub fn handle(&mut self, op: Operation, session: &MapSession<()>) -> Outcome {
        let id = match &op {
            Operation::Status(id) | Operation::Cancel(id) => &id.job_id,
            Operation::Result(page) => &page.job_id,
            Operation::Start(input) => {
                if !session.matches_snapshot(&input.map_session, Some(input.revision)) {
                    return Outcome::Changed;
                }
                if self
                    .0
                    .as_ref()
                    .is_some_and(|job| job.status == Status::Running)
                {
                    return Outcome::Busy;
                }
                match Job::new(input.clone(), session.document()) {
                    Ok(job) => {
                        let progress = job.progress();
                        self.0 = Some(job);
                        return Outcome::Progress(progress);
                    }
                    Err(message) => return Outcome::Invalid(message.into()),
                }
            }
        };
        let Some(job) = self.0.as_mut().filter(|job| &job.id == id) else {
            return Outcome::MissingJob;
        };
        if matches!(op, Operation::Cancel(_)) && job.status == Status::Running {
            job.status = Status::Cancelled;
        }
        if let Operation::Result(page) = op {
            if job.status == Status::Running {
                return Outcome::Busy;
            }
            return job.record(page.offset.unwrap_or_default());
        }
        Outcome::Progress(job.progress())
    }
}

struct Job {
    id: String,
    request: Start,
    status: Status,
    map_json: String,
    scenario_json: String,
    map: MapDocument,
    metrics: Metrics,
}

impl Job {
    fn new(request: Start, source: &MapDocument) -> Result<Self, &'static str> {
        if request.ticks == 0 || request.ticks.checked_mul(SECONDS_PER_TICK.into()).is_none() {
            return Err("Supply positive ticks with a duration that fits in u64 seconds.");
        }
        let [d, h, m, s] = request.initial.clock;
        let clock = Clock::new(d, h, m, s).ok_or("Invalid initial clock.")?;
        let mut selected = vec![false; source.model().streets().len()];
        if request.metric_streets.is_empty() {
            return Err("Select at least one metric street.");
        }
        for &street in &request.metric_streets {
            let flag = selected.get_mut(street).ok_or("Unknown metric street.")?;
            if *flag {
                return Err("Duplicate metric street.");
            }
            *flag = true;
        }
        let (map_json, scenario) = source
            .experiment_inputs()
            .map_err(|_| "Cannot capture the working scenario.")?;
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
        let streets = map.model().streets();
        let mut metrics = Metrics::new(streets);
        metrics.set_included(streets, selected);
        let status = if usize::try_from(request.ticks)
            .is_ok_and(|ticks| metrics.reserve_history(ticks).is_ok())
        {
            Status::Running
        } else {
            Status::Failed
        };
        Ok(Self {
            id: uuid::Uuid::new_v4().to_string(),
            request,
            status,
            map_json,
            scenario_json: scenario.to_json(),
            map,
            metrics,
        })
    }

    fn advance(&mut self) -> bool {
        if self.status != Status::Running {
            return false;
        }
        self.map.tick();
        self.metrics
            .update(self.map.model().streets(), self.map.time().clock);
        if self.metrics.history().len() as u64 == self.request.ticks {
            self.status = Status::Completed;
        }
        self.status == Status::Running
    }

    fn progress(&self) -> Progress {
        let history = self.metrics.history();
        Progress {
            job_id: self.id.clone(),
            status: self.status,
            requested_ticks: self.request.ticks,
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
            rain_active: self.map.model().rain().0,
            generation_override: self.map.model().generation_override(),
            vehicles: Vehicle::collect(&self.map),
            units: serde_json::json!({"population":"vehicles","density":"%","speed":"%",
                "netChange":"vehicles/s","throughput":"vehicles/s","entropy":"bits","elapsedSeconds":"s"}),
            measurements: rest[..end].iter().map(Sample::from).collect(),
            next_offset: (end < rest.len()).then_some(offset + end),
        }))
    }
}
