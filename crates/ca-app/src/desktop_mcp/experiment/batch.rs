use super::*;
use ca_core::scenario_json::Scenario;

#[derive(Deserialize, Serialize, JsonSchema)]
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

#[derive(Default, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Limits {
    max_runs: Option<usize>,
    max_total_ticks: Option<u64>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Run {
    /// Compatible scenario from scenario_capture.
    scenario_json: String,
    seed: u64,
    ticks: u64,
}

#[derive(Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct Counts {
    total_runs: usize,
    completed_runs: usize,
    run_index: usize,
}

pub(super) struct Batch {
    request: Arc<BatchStart>,
    labels: Arc<Vec<RunLabel>>,
    id: Arc<str>,
    baseline: MapDocument,
    pending: std::vec::IntoIter<(Input, Scenario)>,
    finished: Vec<Arc<Job>>,
    setup_failure: Option<(u64, &'static str)>,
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
        let source = session.document();
        let Ok((json, _)) = source.experiment_inputs() else {
            return Outcome::Invalid("Cannot capture the working configuration.".into());
        };
        // Validate against the same normalized street IDs used for every seeded run.
        let Ok(mut baseline) = MapDocument::parse_seeded(&json, 0) else {
            return Outcome::Invalid("Cannot reconstruct the working map.".into());
        };
        let (active, probability) = source.model().rain();
        baseline
            .model_mut()
            .set_rain(active, probability)
            .expect("working rain");
        baseline
            .model_mut()
            .set_generation_override(source.model().generation_override())
            .expect("working generation");
        let mut plan = Vec::new();
        let mut finished = Vec::new();
        if plan.try_reserve_exact(start.runs.len()).is_err()
            || finished
                .try_reserve_exact(start.runs.len().saturating_sub(1))
                .is_err()
        {
            return Outcome::ResourceExhausted;
        }
        let mut labels = Vec::new();
        if labels.try_reserve_exact(start.runs.len()).is_err() {
            return Outcome::ResourceExhausted;
        }
        for (index, run) in start.runs.iter().enumerate() {
            let Ok(scenario) = Scenario::parse(&run.scenario_json) else {
                return Outcome::Invalid(format!("Invalid scenario at run {index}."));
            };
            if scenario.validate(&baseline).is_err() || !Job::valid_ticks(run.ticks) {
                return Outcome::Invalid(format!(
                    "Check scenario compatibility and ticks at run {index}."
                ));
            }
            let mut name = String::new();
            if name
                .try_reserve_exact(scenario.name().len().min(192))
                .is_err()
            {
                return Outcome::ResourceExhausted;
            }
            name.extend(scenario.name().chars().filter(|c| !c.is_control()).take(48));
            labels.push(RunLabel {
                name,
                seed: run.seed,
            });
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
        let (mut job, map) = match Job::new(input, &baseline, 0, Some((json.into(), scenario))) {
            Ok(pair) => pair,
            Err(error) => return Outcome::Invalid(error.into()),
        };
        job.id.insert_str(0, desktop::BATCH_PREFIX);
        let batch = Batch {
            request: Arc::new(start),
            labels: Arc::new(labels),
            id: job.id.as_str().into(),
            baseline,
            pending,
            finished,
            setup_failure: None,
        };
        let mut progress = job.progress();
        progress.batch = Some(Box::new(batch.counts(job.status)));
        self.batch = Some(batch);
        self.isolated = map;
        self.runs.0 = Some(Arc::new(job));
        Outcome::Progress(progress)
    }
}

impl Batch {
    pub(super) fn activity(&self, job: &Job) -> BatchActivity {
        let failed = self.setup_failure.is_some();
        let counts = self.counts(job.status);
        BatchActivity {
            id: self.id.clone(),
            runs: self.labels.clone(),
            index: counts.run_index,
            completed: counts.completed_runs,
            status: if failed { Status::Failed } else { job.status },
            ticks: if failed {
                0
            } else {
                job.metrics.history().len() as u64
            },
            target: self.setup_failure.map_or(job.ticks, |(ticks, _)| ticks),
            setup_failed: failed,
        }
    }
    pub(super) fn update_progress(&self, progress: &mut Progress) {
        let counts = self.counts(progress.status);
        if let Some((ticks, message)) = self.setup_failure {
            progress.status = Status::Failed;
            progress.requested_ticks = ticks;
            progress.actual_ticks = 0;
            progress.simulated_seconds = 0;
            progress.complete = false;
            progress.error_code = Some("setup_failed");
            progress.error = Some(message.into());
        }
        progress.batch = Some(Box::new(counts));
    }

    fn counts(&self, status: Status) -> Counts {
        Counts {
            total_runs: self.labels.len(),
            completed_runs: self.finished.len() + usize::from(status == Status::Completed),
            run_index: self.finished.len() + usize::from(self.setup_failure.is_some()),
        }
    }

    pub(super) fn next(&mut self, current: &mut Arc<Job>) -> Option<MapDocument> {
        let (input, scenario) = self.pending.next()?;
        let ticks = input.run().ticks;
        let (mut job, map) = match Job::new(
            input,
            &self.baseline,
            0,
            Some((current.map_json.clone(), scenario)),
        ) {
            Ok(pair) => pair,
            Err(error) => {
                self.setup_failure = Some((ticks, error));
                return None;
            }
        };
        job.id.clone_from(&current.id);
        Arc::get_mut(current)
            .expect("just completed")
            .vehicles
            .shrink_to_fit();
        self.finished
            .push(std::mem::replace(current, Arc::new(job)));
        map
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
            self.describe(current, record, index);
        }
        response
    }

    fn describe(&self, current: &Arc<Job>, record: &mut Finished, index: usize) {
        let mut counts = self.counts(current.status);
        counts.run_index = index;
        record.batch = Some(counts);
        if record.job.status == Status::Completed {
            record.delta = Some(
                record.job.final_speed() - self.finished.first().unwrap_or(current).final_speed(),
            );
        }
    }

    pub(super) fn bundle(&self, id: &Id, runs: &ExperimentRuns) -> Outcome {
        let current = runs.0.as_ref().expect("active batch");
        if current.id != id.job_id {
            return Outcome::MissingJob;
        }
        if current.status == Status::Running {
            return Outcome::Busy;
        }
        let mut progress = current.progress();
        self.update_progress(&mut progress);
        let runs = self
            .finished
            .iter()
            .chain([current])
            .enumerate()
            .map(|(index, job)| {
                let mut record = job.finished(0);
                self.describe(current, &mut record, index);
                record
            })
            .collect();
        Outcome::Bundle(Box::new(Bundle {
            progress,
            runs,
            batch_request: Some(self.request.clone()),
        }))
    }
}
