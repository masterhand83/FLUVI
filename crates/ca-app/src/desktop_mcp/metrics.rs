//! One current analysis per MCP session. Workers never need the UI event loop.
use super::{
    Client,
    experiment::{Finished, Status},
    exports::{Export, Failure, Format as Output, IO_ERROR},
};
use crate::metric_exports::{build_csv, build_json};
use crossbeam_channel::{Receiver, bounded};
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Request {
    pub source: Source,
    file_name: Option<String>,
}

impl Request {
    pub fn output(&self, client: &Client) -> Result<Option<Export>, Failure> {
        let formats: &[Output] = match self.source {
            Source::Run { .. } => &[Output::Csv, Output::Json, Output::Zip],
            Source::File { .. } => &[Output::Json, Output::Zip],
        };
        self.file_name
            .as_ref()
            .map(|name| Export::new(client, name.clone(), formats))
            .transpose()
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(untagged, deny_unknown_fields, rename_all_fields = "camelCase")]
pub(super) enum Source {
    Run {
        job_id: String,
        run_index: Option<usize>,
    },
    File {
        format: Format,
        /// UTF-8 file contents, up to 16 MiB and 100,000 samples.
        content: String,
    },
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(super) enum Format {
    Csv,
    Json,
}

pub(super) enum Work {
    File(Format, String, Option<Export>),
    Run(Finished, Option<Export>),
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Id {
    analysis_id: String,
}

#[derive(Clone, Copy, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
enum Stage {
    Queued,
    Analyzing,
    Encoding,
    Charts,
    Summary,
    Heatmap,
    Temporal,
    Fundamental,
    Distributions,
    Archiving,
    Writing,
    Ready,
}

#[derive(Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct State {
    analysis_id: String,
    status: Status,
    stage: Stage,
    #[serde(flatten)]
    details: Value,
}

struct WorkerError(Failure, Option<usize>);

impl From<Failure> for WorkerError {
    fn from(failure: Failure) -> Self {
        Self(failure, None)
    }
}

#[derive(Default)]
pub(super) struct Jobs(Mutex<Option<Job>>);

struct Job {
    state: State,
    progress: Receiver<Stage>,
    result: Receiver<Result<Value, WorkerError>>,
}

impl Job {
    fn refresh(&mut self) {
        if self.state.status != Status::Running {
            return;
        }
        let result = self.result.try_recv();
        for stage in self.progress.try_iter() {
            self.state.stage = stage;
        }
        match result {
            Ok(Ok(details)) => {
                self.state.status = Status::Completed;
                self.state.stage = Stage::Ready;
                self.state.details = details;
            }
            Ok(Err(WorkerError((code, message), row))) => {
                self.state.status = Status::Failed;
                self.state.details = json!({"code":code,"message":message,"row":row});
            }
            Err(crossbeam_channel::TryRecvError::Disconnected) => {
                self.state.status = Status::Failed;
                self.state.details =
                    json!({"code":"analysis_failed","message":"The analysis worker stopped."});
            }
            Err(crossbeam_channel::TryRecvError::Empty) => (),
        }
    }
}

static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
const BUSY: Failure = ("busy", "Wait for a metrics job to finish.");

impl Jobs {
    pub fn status(&self, id: Id) -> Result<State, Failure> {
        let mut slot = self.0.lock().expect("metrics");
        let job = slot
            .as_mut()
            .filter(|job| job.state.analysis_id == id.analysis_id)
            .ok_or((
                "job_unavailable",
                "Use the current analysisId for this session.",
            ))?;
        job.refresh();
        Ok(job.state.clone())
    }

    pub fn start(
        &self,
        client: Arc<Client>,
        work: Work,
        activity: Option<crossbeam_channel::Sender<Status>>,
    ) -> Result<State, Failure> {
        let permit = SLOTS.try_acquire().map_err(|_| BUSY)?;
        let mut current = self.0.lock().expect("metrics");
        if let Some(job) = current.as_mut() {
            job.refresh();
            if job.state.status == Status::Running {
                return Err(BUSY);
            }
        }
        let start = State {
            analysis_id: uuid::Uuid::new_v4().to_string(),
            status: Status::Running,
            stage: Stage::Queued,
            details: json!({}),
        };
        let (updates, progress) = bounded(8);
        let (reply, result) = bounded(1);
        *current = Some(Job {
            state: start.clone(),
            progress,
            result,
        });
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let result = work.execute(&client, |stage| {
                let _ = updates.try_send(stage);
            });
            if let Some(activity) = activity {
                let _ = activity.try_send(if result.is_ok() {
                    Status::Completed
                } else {
                    Status::Failed
                });
            }
            let _ = reply.try_send(result);
        });
        Ok(start)
    }
}

impl Work {
    fn execute(self, client: &Client, stage: impl Fn(Stage)) -> Result<Value, WorkerError> {
        stage(Stage::Analyzing);
        match self {
            Self::File(format, content, output) => {
                let report = analyze(format, &content)?;
                let mut result = tables(&report);
                if let Some(output) = output {
                    let data = if output.format == Output::Zip {
                        stage(Stage::Temporal);
                        crate::analyzer::report_archive(&report, |done| {
                            stage(match done {
                                1 => Stage::Fundamental,
                                2 => Stage::Distributions,
                                _ => Stage::Archiving,
                            })
                        })
                        .map_err(|_| ("render_failed", "Cannot draw the analyzer plots."))?
                    } else {
                        serde_json::to_vec_pretty(&result).map_err(|_| IO_ERROR)?
                    };
                    stage(Stage::Writing);
                    save(client, output, &data, &mut result)?;
                }
                Ok(result)
            }
            Self::Run(run, output) => {
                let history = run.history();
                let context = run.context();
                let csv =
                    (history.len() <= ca_analysis::MAX_ROWS).then(|| build_csv(history, &context));
                let mut result = if let Some(data) = &csv {
                    tables(&analyze(Format::Csv, &data.content)?)
                } else if output.is_some() {
                    json!({"analysisWarning":"metrics_limit","samples":history.len(),"units":units()})
                } else {
                    return Err(("metrics_limit", "Analysis supports up to 100,000 samples. Supply fileName to export the full history.").into());
                };
                run.describe(&mut result);
                if let Some(output) = output {
                    stage(Stage::Encoding);
                    let data = match output.format {
                        Output::Png => {
                            return Err(
                                ("invalid_destination", "Use ZIP for metric images.").into()
                            );
                        }
                        Output::Csv => csv
                            .unwrap_or_else(|| build_csv(history, &context))
                            .content
                            .into_bytes(),
                        Output::Json => build_json(history, &context).content.into_bytes(),
                        Output::Zip => {
                            stage(Stage::Charts);
                            run.images(|done| match done {
                                5 => stage(Stage::Summary),
                                6 => stage(Stage::Heatmap),
                                7 => stage(Stage::Archiving),
                                _ => (),
                            })
                            .map_err(|_| ("render_failed", "Cannot render the metric images."))?
                        }
                    };
                    stage(Stage::Writing);
                    save(client, output, &data, &mut result)?;
                }
                Ok(result)
            }
        }
    }
}

fn save(client: &Client, output: Export, data: &[u8], result: &mut Value) -> Result<(), Failure> {
    let created = output.publish(client, |writer| {
        writer.write_all(data).map_err(|_| IO_ERROR)
    })?;
    result["path"] = created.path.into();
    Ok(())
}

fn analyze(format: Format, content: &str) -> Result<ca_analysis::Report, WorkerError> {
    let format = match format {
        Format::Csv => ca_analysis::Format::Csv,
        Format::Json => ca_analysis::Format::Json,
    };
    use ca_analysis::Error;
    ca_analysis::analyze_detailed(content, format).map_err(|error| match error {
        Error::Timestamp(row) => WorkerError(
            ("invalid_timestamp", "Use HH:MM:SS with an optional Spanish weekday."),
            Some(row),
        ),
        Error::CsvRow(row) => WorkerError(
            ("invalid_csv_row", "Supply six CSV fields per data row."), Some(row),
        ),
        Error::ArrayLengths => (
            "invalid_metrics", "All JSON metric arrays must have the same length.",
        ).into(),
        Error::Empty => ("empty_metrics", "No valid numeric samples.").into(),
        Error::Limit => ("metrics_limit", "Supply at most 16 MiB and 100,000 samples.").into(),
        Error::Invalid => {
            let message = match format {
                ca_analysis::Format::Csv => "Supply six CSV columns starting with Marca de Tiempo or Marca_Tiempo.",
                ca_analysis::Format::Json => "Supply a JSON metrics object with timestamps, density, throughput, netGeneration, speed and entropy arrays.",
            };
            ("invalid_metrics", message).into()
        }
    })
}

fn units() -> Value {
    json!({"Densidad":"%","Flujo":"vehicles/s","Generacion":"vehicles/s","Velocidad":"%","Entropia":"bits"})
}

fn tables(report: &ca_analysis::Report) -> Value {
    json!({
        "results":report.results,
        "samples":report.samples.len(),
        "skippedRows":report.skipped_rows,
        "units":units()
    })
}
