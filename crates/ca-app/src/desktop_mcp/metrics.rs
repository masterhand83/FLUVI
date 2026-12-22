//! One current analysis per MCP session. Workers never need the UI event loop.
use super::{
    Client,
    experiment::{Finished, Status},
    exports::{Export, Failure, IO_ERROR},
};
use crate::metric_exports::{build_csv, build_json};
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
        let extensions: &[&str] = match self.source {
            Source::Run { .. } => &["csv", "json", "zip"],
            Source::File { .. } => &["json", "zip"],
        };
        self.file_name
            .as_ref()
            .map(|name| Export::new(client, name.clone(), extensions))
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

#[derive(Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct State {
    analysis_id: String,
    status: Status,
    stage: &'static str,
    #[serde(flatten)]
    details: Value,
}

#[derive(Default)]
pub(super) struct Jobs(Arc<Mutex<Option<State>>>);

static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
const BUSY: Failure = ("busy", "Wait for a metrics job to finish.");

impl Jobs {
    pub fn status(&self, id: Id) -> Result<State, Failure> {
        self.0
            .lock()
            .expect("metrics")
            .as_ref()
            .filter(|s| s.analysis_id == id.analysis_id)
            .cloned()
            .ok_or((
                "job_unavailable",
                "Use the current analysisId for this session.",
            ))
    }

    pub fn start(&self, client: Arc<Client>, work: Work) -> Result<State, Failure> {
        let permit = SLOTS.try_acquire().map_err(|_| BUSY)?;
        let mut current = self.0.lock().expect("metrics");
        if current
            .as_ref()
            .is_some_and(|s| s.status == Status::Running)
        {
            return Err(BUSY);
        }
        let start = State {
            analysis_id: uuid::Uuid::new_v4().to_string(),
            status: Status::Running,
            stage: "queued",
            details: json!({}),
        };
        *current = Some(start.clone());
        let slot = self.0.clone();
        tokio::spawn(async move {
            let progress = slot.clone();
            let result = tokio::task::spawn_blocking(move || {
                let _permit = permit;
                work.execute(&client, |stage| {
                    progress.lock().expect("metrics").as_mut().unwrap().stage = stage
                })
            })
            .await
            .unwrap_or(Err(("analysis_failed", "The analysis worker stopped.")));
            let mut current = slot.lock().expect("metrics");
            let state = current.as_mut().unwrap();
            match result {
                Ok(details) => {
                    state.status = Status::Completed;
                    state.stage = "ready";
                    state.details = details;
                }
                Err((code, message)) => {
                    state.status = Status::Failed;
                    state.details = json!({"code":code,"message":message});
                }
            }
        });
        Ok(start)
    }
}

impl Work {
    fn execute(self, client: &Client, stage: impl Fn(&'static str)) -> Result<Value, Failure> {
        stage("analyzing");
        match self {
            Self::File(format, content, output) => {
                let report = analyze(format, &content)?;
                let mut result = tables(&report);
                if let Some(output) = output {
                    let data = if output.extension() == "zip" {
                        stage("temporal");
                        crate::analyzer::report_archive(&report, |done| {
                            stage(match done {
                                1 => "fundamental",
                                2 => "distributions",
                                _ => "archiving",
                            })
                        })
                        .map_err(|_| ("render_failed", "Cannot draw the analyzer plots."))?
                    } else {
                        serde_json::to_vec_pretty(&result).map_err(|_| IO_ERROR)?
                    };
                    stage("writing");
                    save(client, output, &data, &mut result)?;
                }
                Ok(result)
            }
            Self::Run(run, output) => {
                let history = run.history();
                if history.len() > ca_analysis::MAX_ROWS {
                    return Err(("metrics_limit", "Analysis supports up to 100,000 samples."));
                }
                let context = run.context();
                let csv = build_csv(history, &context);
                let mut result = tables(&analyze(Format::Csv, &csv.content)?);
                run.describe(&mut result);
                if let Some(output) = output {
                    stage("encoding");
                    let data = match output.extension() {
                        "csv" => csv.content.into_bytes(),
                        "json" => build_json(history, &context).content.into_bytes(),
                        "zip" => {
                            stage("charts");
                            run.images(|done| match done {
                                5 => stage("summary"),
                                6 => stage("heatmap"),
                                7 => stage("archiving"),
                                _ => (),
                            })
                            .map_err(|_| ("render_failed", "Cannot render the metric images."))?
                        }
                        _ => unreachable!(),
                    };
                    stage("writing");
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

fn analyze(format: Format, content: &str) -> Result<ca_analysis::Report, Failure> {
    let format = match format {
        Format::Csv => ca_analysis::Format::Csv,
        Format::Json => ca_analysis::Format::Json,
    };
    ca_analysis::analyze(content, format).map_err(|error| match error {
        ca_analysis::Error::Empty => ("empty_metrics", "No valid numeric samples."),
        ca_analysis::Error::Limit => (
            "metrics_limit",
            "Supply at most 16 MiB and 100,000 samples.",
        ),
        ca_analysis::Error::Invalid => (
            "invalid_metrics",
            "Check the FLUVI CSV header, JSON metric array lengths and timestamps.",
        ),
    })
}

fn tables(report: &ca_analysis::Report) -> Value {
    json!({
        "results":report.results,
        "samples":report.samples.len(),
        "units":{"Densidad":"%","Flujo":"vehicles/s","Generacion":"vehicles/s","Velocidad":"%","Entropia":"bits"}
    })
}
