use super::*;
use ca_core::scenario_json::Scenario;

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct BatchStart {
    map_session: String,
    revision: u64,
    metric_streets: Vec<usize>,
    initial: Initial,
    #[serde(default)]
    limits: Limits,
    /// Ordered, nonempty list. Repeated entries run again.
    runs: Vec<Run>,
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Limits {
    max_runs: Option<usize>,
    max_total_ticks: Option<u64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Run {
    /// Compatible scenario from scenario_capture.
    scenario_json: String,
    seed: u64,
    ticks: u64,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct Counts {
    total_runs: usize,
    completed_runs: usize,
    run_index: usize,
}

pub(super) struct Batch {
    baseline: MapDocument,
    pending: std::vec::IntoIter<(Input, Scenario)>,
    finished: Vec<Job>,
}

impl Jobs {
    pub(super) fn start_batch(&mut self, start: BatchStart, session: &MapSession<()>) -> Outcome {
        if !session.matches_snapshot(&start.map_session, Some(start.revision)) {
            return Outcome::Changed;
        }
        if start
            .limits
            .max_runs
            .is_some_and(|limit| start.runs.len() > limit)
        {
            return Outcome::LimitExceeded("The list exceeds maxRuns.");
        }
        if let Some(limit) = start.limits.max_total_ticks
            && start
                .runs
                .iter()
                .try_fold(limit, |left, run| left.checked_sub(run.ticks))
                .is_none()
        {
            return Outcome::LimitExceeded("The requested ticks exceed maxTotalTicks.");
        }
        let baseline = session.document();
        let mut plan = Vec::new();
        for (index, run) in start.runs.into_iter().enumerate() {
            let Ok(scenario) = Scenario::parse(&run.scenario_json) else {
                return Outcome::Invalid(format!("Invalid scenario at run {index}."));
            };
            if scenario.validate(baseline).is_err()
                || run.ticks == 0
                || run.ticks.checked_mul(SECONDS_PER_TICK.into()).is_none()
            {
                return Outcome::Invalid(format!(
                    "Check scenario compatibility and ticks at run {index}."
                ));
            }
            plan.push((
                Input::Fresh(Start {
                    run: Continue {
                        map_session: start.map_session.clone(),
                        revision: start.revision,
                        metric_streets: start.metric_streets.clone(),
                        ticks: run.ticks,
                    },
                    seed: run.seed,
                    initial: start.initial.clone(),
                }),
                scenario,
            ));
        }
        let mut pending = plan.into_iter();
        let Some((input, scenario)) = pending.next() else {
            return Outcome::Invalid("Supply at least one run.".into());
        };
        let (job, map) = match Job::new(input, baseline, 0, Some(scenario)) {
            Ok(pair) => pair,
            Err(error) => return Outcome::Invalid(error.into()),
        };
        let batch = Batch {
            baseline: baseline.clone(),
            pending,
            finished: Vec::new(),
        };
        let mut progress = job.progress();
        progress.batch = Some(batch.counts(job.status));
        self.batch = Some(batch);
        self.isolated = map;
        self.runs.0 = Some(job);
        Outcome::Progress(progress)
    }
}

impl Batch {
    pub(super) fn counts(&self, status: Status) -> Counts {
        Counts {
            total_runs: self.finished.len() + 1 + self.pending.len(),
            completed_runs: self.finished.len() + usize::from(status == Status::Completed),
            run_index: self.finished.len(),
        }
    }

    pub(super) fn next(&mut self, runs: &mut ExperimentRuns, isolated: &mut Option<MapDocument>) {
        let Some((input, scenario)) = self.pending.next() else {
            return;
        };
        let (mut job, map) = Job::new(input, &self.baseline, 0, Some(scenario))
            .expect("validated batch with fixed configuration");
        let previous = runs.0.take().expect("active batch");
        job.id.clone_from(&previous.id);
        self.finished.push(previous);
        runs.0 = Some(job);
        *isolated = map;
    }

    pub(super) fn result(&self, page: &Page, runs: &ExperimentRuns) -> Outcome {
        let current = runs.0.as_ref().expect("active batch");
        if current.id != page.job_id {
            return Outcome::MissingJob;
        }
        let Some(index) = page.run_index else {
            return Outcome::Invalid("Supply runIndex.".into());
        };
        let job = if index == self.finished.len() {
            current
        } else if let Some(job) = self.finished.get(index) {
            job
        } else {
            return Outcome::Invalid("Run has not started.".into());
        };
        if job.status == Status::Running {
            return Outcome::Busy;
        }
        let mut response = job.record(page.offset.unwrap_or_default());
        if let Outcome::Record(record) = &mut response {
            let mut counts = self.counts(current.status);
            counts.run_index = index;
            record.progress.batch = Some(counts);
            if job.status == Status::Completed {
                let speed = |job: &Job| job.metrics.history().last().expect("completed tick").speed;
                record.speed_delta_percentage_points =
                    Some(speed(job) - speed(self.finished.first().unwrap_or(current)));
            }
        }
        response
    }
}
