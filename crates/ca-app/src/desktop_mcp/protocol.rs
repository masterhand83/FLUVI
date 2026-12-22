use std::{borrow::Cow, sync::Arc, time::Duration};

use crate::scenario_library::{Change, ScenarioLibrary};
use axum::{
    Router,
    extract::Request,
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use ca_core::map_json::MapDocument;
use crossbeam_channel::Sender;
use rmcp::{
    RoleServer, ServerHandler,
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, ErrorData, Implementation,
        JsonObject, ListToolsResult, PaginatedRequestParams, ProtocolVersion, ServerCapabilities,
        ServerConfig, Tool, ToolAnnotations,
    },
    schemars::{self, JsonSchema},
    service::{NotificationContext, RequestContext},
    transport::streamable_http_server::{
        StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
    },
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::oneshot;

use super::{
    Client, Clients, Command, MapSnapshot, Outcome, experiment, exports, metrics,
    scenarios::{self, Destination, Operation},
};

const CAPABILITIES: &str = "backend_capabilities";
const SNAPSHOT: &str = "map_snapshot";
const CAPTURE: &str = "map_capture";
const MAP_EXPORT: &str = "map_export";
const PRESENTATION: &str = "map_presentation";
const NEW: &str = "project_new";
const IMPORT: &str = "project_import";
const REPLACE: &str = "workspace_replace";
const NETWORK_EDIT: &str = "network_edit";
const STEP: &str = "simulation_step";
const CONTROL: &str = "simulation_control";
const SCENARIO_CAPTURE: &str = "scenario_capture";
const SCENARIO_EXPORT: &str = "scenario_export";
const SCENARIO_IMPORT: &str = "scenario_import";
const LIST: &str = "scenario_list";
const LOAD: &str = "scenario_load";
const SAVE: &str = "scenario_save";
const UPDATE: &str = "scenario_update";
const DELETE: &str = "scenario_delete";
const START: &str = "experiment_start";
const BATCH: &str = "experiment_batch_start";
const CONTINUE: &str = "experiment_continue";
const STATUS: &str = "experiment_status";
const CANCEL: &str = "experiment_cancel";
const RESULT: &str = "experiment_result";
const EXPORT: &str = "experiment_export";
const BUNDLE: &str = "experiment_bundle";
const METRICS: &str = "metrics_start";
const METRICS_STATUS: &str = "metrics_status";

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Step {
    pub map_session: String,
    pub revision: Option<u64>,
    /// Number of two-second ticks: 1–8 desktop, 1–100 headless.
    pub ticks: u32,
}

pub(super) fn router(
    port: u16,
    path: &str,
    clients: Arc<Clients>,
    requests: Sender<super::Request>,
    activity: Sender<super::ToolActivity>,
) -> Router {
    let config = StreamableHttpServerConfig::default()
        .with_allowed_hosts([format!("127.0.0.1:{port}")])
        .enforce_origin_validation()
        .with_max_request_body_bytes(34 * 1024 * 1024);
    let mut sessions = LocalSessionManager::default();
    sessions.session_config.completed_cache_ttl = Duration::ZERO;
    let service = StreamableHttpService::new(
        move || {
            Ok(Server {
                metrics: Default::default(),
                retained: Default::default(),
                headless: clients.headless,
                client: clients.connect()?,
                requests: requests.clone(),
                activity: activity.clone(),
            })
        },
        Arc::new(sessions),
        config,
    );
    Router::new()
        .route_service(path, service)
        .route_layer(middleware::from_fn(reject_replay))
}

async fn reject_replay(request: Request, next: Next) -> Response {
    // No browser origin is trusted. Check before the replay guard as well.
    if request.headers().contains_key(header::ORIGIN) {
        return StatusCode::FORBIDDEN.into_response();
    }
    // A previously authorized response must not be replayed after revocation.
    if request.headers().contains_key("last-event-id") {
        return StatusCode::BAD_REQUEST.into_response();
    }
    next.run(request).await
}

enum CaptureResult {
    Saved(Result<exports::Created, exports::Failure>),
    Inline(Box<MapSnapshot>, [u32; 2], String, View),
}

enum ResponseAction {
    Inline,
    Export(exports::Export),
    Analyze(Option<exports::Export>),
}

struct Server {
    metrics: metrics::Jobs,
    activity: Sender<super::ToolActivity>,
    retained: std::sync::Mutex<Option<Arc<MapSnapshot>>>,
    headless: bool,
    client: Arc<Client>,
    requests: Sender<super::Request>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.client.close();
    }
}

#[derive(JsonSchema)]
#[serde(deny_unknown_fields)]
struct NoArguments {}

#[derive(JsonSchema, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct SnapshotRequest {
    /// Omit for live data. Use the last successful map_capture ID in this session for frozen data.
    observation_id: Option<String>,
}

#[derive(JsonSchema, Deserialize)]
#[serde(deny_unknown_fields)]
struct ImageRequest {
    /// Defaults to wholeMap.
    view: Option<View>,
}

#[derive(JsonSchema, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ImageExport {
    view: Option<View>,
    file_name: String,
}

#[derive(JsonSchema, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum View {
    WholeMap,
    Viewport,
}

#[derive(JsonSchema, Serialize)]
#[serde(rename_all = "camelCase")]
struct ImageResult {
    observation_id: String,
    map_session: String,
    revision: u64,
    edit_revision: u64,
    tick: u64,
    view: View,
    width: u32,
    height: u32,
}

#[derive(JsonSchema, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Import {
    /// FLUVI project JSON text (up to 16 MiB). No file path.
    map_json: String,
}

#[derive(JsonSchema, Deserialize)]
#[serde(
    tag = "source",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[schemars(extend("type" = "object"))]
enum Replacement {
    Blank {},
    Import { map_json: String },
}

#[derive(JsonSchema, Serialize)]
struct Replaced {
    saved: bool,
}

#[derive(JsonSchema, Serialize)]
struct Edited {
    /// Live commands and headless edits: applied. Other desktop edits: accepted for rendering.
    status: String,
}

#[derive(JsonSchema, Serialize)]
#[serde(rename_all = "camelCase")]
struct Capabilities {
    rendering_available: bool,
    backend: Backend,
    /// Display number for this client in the FLUVI MCP Connections window.
    /// This is not an HTTP session identifier.
    session_number: u64,
    /// True if the desktop user granted this session access to map_snapshot.
    map_read_granted: bool,
    replace_granted: bool,
    network_edit_granted: bool,
    execution_granted: bool,
    scenario_write_granted: bool,
    export_granted: bool,
}

#[derive(JsonSchema, Serialize)]
#[serde(rename_all = "camelCase")]
enum Backend {
    Desktop,
    Headless,
}

// This describes the two structured result shapes. The SDK constructs their
// MCP envelopes separately so errors also set the tool's isError flag.
#[allow(dead_code)]
#[derive(JsonSchema)]
#[serde(untagged)]
#[schemars(extend("type" = "object"))]
enum ToolOutput<T> {
    Success(T),
    Error { code: String, message: String },
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("FLUVI", env!("CARGO_PKG_VERSION")))
            .with_protocol_version(ProtocolVersion::V_2025_11_25)
            .with_instructions(if self.headless {
                "Use project_new or project_import on this isolated map."
            } else {
                "Ask the FLUVI user to allow access in MCP Connections."
            })
    }

    fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
        Cow::Borrowed(ProtocolVersion::known_up_to(&ProtocolVersion::V_2025_11_25))
    }

    async fn on_initialized(&self, context: NotificationContext<RoleServer>) {
        if let Some(info) = context.peer.peer_info() {
            let name = info
                .client_info
                .name
                .chars()
                .filter(|ch| !ch.is_control())
                .take(80)
                .collect();
            let _ = self.client.name.set(name);
        }
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(vec![
            tool::<NoArguments, Capabilities>(
                CAPABILITIES,
                "Report the backend and this client's grants.",
            ),
            tool::<SnapshotRequest, MapSnapshot>(
                SNAPSHOT,
                "Read accepted geometry, lane configuration, live vehicles, parking, and full available metric history. Includes unsaved edits. Requires map access.",
            ),
            tool::<NoArguments, Replaced>(
                NEW,
                "Replace the headless map with a blank unsaved map. Headless only.",
            ),
            tool::<Import, Replaced>(
                IMPORT,
                "Replace the headless map from FLUVI project JSON. Headless only.",
            ),
            tool::<Replacement, Replaced>(
                REPLACE,
                "Discard the visible map and unsaved edits. Select blank or import from mapJson. Desktop only. Requires replacement permission.",
            ),
            tool::<super::network::Input, Edited>(
                NETWORK_EDIT,
                "Edit connections, lanes, demand, buildings and parking using zero-based snapshot indices. Each link must join one street pair. Refresh map_snapshot after each edit. Requires network edit permission.",
            ),
            tool::<Step, Edited>(
                STEP,
                "Advance a paused map by 1–8 ticks on desktop or 1–100 headless. Requires execution permission.",
            ),
            tool::<ImageRequest, ImageResult>(
                CAPTURE,
                "Render a desktop PNG. Pass observationId to map_snapshot for the exact data.",
            ),
            tool::<ImageExport, exports::Created>(
                MAP_EXPORT,
                "Save the wholeMap (default) or viewport to a new .png file in the approved folder. Requires desktop rendering, map, execution and export access.",
            ),
            tool::<super::presentation::Input, Edited>(
                PRESENTATION,
                "Set map background, reference image or desktop view. Requires network edit permission.",
            ),
            tool::<super::live::Input, Edited>(
                CONTROL,
                "Control playback, virtual time, vehicles, disruptions and rain. Flood blocks physical traffic cells. Use mapSession and revision from map_snapshot. Requires execution permission.",
            ),
            tool::<scenarios::Capture, scenarios::Captured>(
                SCENARIO_CAPTURE,
                "Capture live disruptions and weather settings as scenarioJson without saving. Requires map access.",
            ),
            tool::<scenarios::Export, exports::Created>(
                SCENARIO_EXPORT,
                "Capture a scenario to a new .json file in the approved folder without changing the library. Requires map, execution and export access.",
            ),
            tool::<scenarios::Import, Edited>(
                SCENARIO_IMPORT,
                "Apply scenarioJson to the working map only. Stops rain. Requires execution permission.",
            ),
            tool::<NoArguments, scenarios::Entries>(
                LIST,
                "List scenario library IDs and names. Requires map access.",
            ),
            tool::<scenarios::Load, Edited>(
                LOAD,
                "Apply a library scenario by ID. Stops rain. Requires map access and execution.",
            ),
            tool::<scenarios::Capture, Edited>(
                SAVE,
                "Save live disruptions and weather settings under a new ID. Requires map access and scenario write permission.",
            ),
            tool::<scenarios::Capture, Edited>(
                UPDATE,
                "Replace an existing scenario by ID with live settings and the supplied name. Requires map access and scenario write permission.",
            ),
            tool::<scenarios::Delete, Edited>(
                DELETE,
                "Delete a library entry by ID. Requires scenario write permission.",
            ),
            tool::<experiment::Start, experiment::Progress>(
                START,
                "Start a fresh seeded run from the unsaved configuration. Desktop replaces live traffic, clock and history. Requires execution and map access.",
            ),
            tool::<experiment::BatchStart, experiment::Progress>(
                BATCH,
                "Run explicit scenario and seed pairs in order on an isolated copy. Use experiment_status, experiment_cancel and experiment_result with jobId.",
            ),
            tool::<experiment::Continue, experiment::Progress>(
                CONTINUE,
                "Desktop only. Run additional ticks with live vehicles, clock, random streams and history intact.",
            ),
            tool::<experiment::Id, experiment::Progress>(STATUS, "Read progress by jobId."),
            tool::<experiment::Id, experiment::Progress>(
                CANCEL,
                "Stop the specified job and retain finished samples. Check returned status.",
            ),
            tool::<experiment::Page, experiment::Record>(
                RESULT,
                "Read a finished run. Supply zero-based runIndex for batches. Pass nextOffset as offset until null.",
            ),
            tool::<exports::Request, exports::Created>(
                EXPORT,
                "Write the finished run record and full history to a new JSON file in the approved directory. Supply runIndex for batches. Requires map, execution and export access.",
            ),
            tool::<exports::BundleRequest, exports::Created>(
                BUNDLE,
                "Write a stopped experiment or batch to a new portable .json file. Check complete and reconstructionLimits before replay. Requires map, execution and export access.",
            ),
            tool::<metrics::Request, metrics::State>(
                METRICS,
                "Analyze FLUVI CSV or JSON content or a finished experiment (add runIndex for a batch). Optional new fileName: .json report or .zip plots for imports; .csv or .json history or .zip charts and heatmap for runs. Poll metrics_status with analysisId.",
            ),
            tool::<metrics::Id, metrics::State>(
                METRICS_STATUS,
                "Read the current session's analysis progress, results or failure.",
            ),
        ]))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        // Only known tool identifiers and outcomes cross into the desktop log.
        let name = request.name.as_ref();
        let report = if !self.headless
            && matches!(
                name,
                SNAPSHOT
                    | CAPTURE
                    | MAP_EXPORT
                    | PRESENTATION
                    | NEW
                    | IMPORT
                    | REPLACE
                    | NETWORK_EDIT
                    | STEP
                    | CONTROL
                    | SCENARIO_CAPTURE
                    | SCENARIO_EXPORT
                    | SCENARIO_IMPORT
                    | LIST
                    | LOAD
                    | SAVE
                    | UPDATE
                    | DELETE
                    | START
                    | BATCH
                    | CONTINUE
                    | CANCEL
                    | RESULT
                    | EXPORT
                    | BUNDLE
            ) {
            let (tx, outcome) = crossbeam_channel::bounded(1);
            let _ = self.activity.try_send(super::ToolActivity {
                tool: name.into(),
                outcome,
            });
            Some(tx)
        } else {
            None
        };
        let result = self.execute_tool(request).await?;
        if let Some(tx) = report {
            let _ = tx.try_send(if result.is_error == Some(true) {
                super::RunStatus::Failed
            } else {
                super::RunStatus::Completed
            });
        }
        Ok(result.into())
    }
}

impl Server {
    fn start_metrics(&self, work: metrics::Work) -> CallToolResult {
        let activity = (!self.headless).then(|| {
            let (tx, outcome) = crossbeam_channel::bounded(1);
            let _ = self.activity.try_send(super::ToolActivity {
                tool: METRICS.into(),
                outcome,
            });
            tx
        });
        metrics_response(self.metrics.start(self.client.clone(), work, activity))
    }

    async fn execute_tool(
        &self,
        request: CallToolRequestParams,
    ) -> Result<CallToolResult, ErrorData> {
        let args = request.arguments.unwrap_or_default();
        let name = request.name.as_ref();
        let invalid = || tool_error("invalid_input", "Check the tool's input schema.");
        let result = match name {
            EXPORT | BUNDLE | MAP_EXPORT | SCENARIO_EXPORT | METRICS | METRICS_STATUS
                if !self.client.execution_granted() || !self.client.map_read_granted() =>
            {
                denied()
            }
            METRICS_STATUS => match serde_json::from_value(args.into()) {
                Ok(id) => metrics_response(self.metrics.status(id)),
                Err(_) => invalid(),
            },
            METRICS => {
                use metrics::Source;
                let Ok(request) = serde_json::from_value::<metrics::Request>(args.into()) else {
                    return Ok(invalid());
                };
                let output = match request.output(&self.client) {
                    Ok(output) => output,
                    Err((code, message)) => return Ok(tool_error(code, message)),
                };
                match request.source {
                    Source::File { format, content } => {
                        self.start_metrics(metrics::Work::File(format, content, output))
                    }
                    Source::Run { job_id, run_index } => {
                        self.dispatch_with(
                            Command::Experiment(experiment::Operation::Result(
                                experiment::Page::first(job_id, run_index),
                            )),
                            ResponseAction::Analyze(output),
                        )
                        .await
                    }
                }
            }
            BUNDLE => {
                let Ok(input) = serde_json::from_value::<exports::BundleRequest>(args.into())
                else {
                    return Ok(invalid());
                };
                self.export_json(
                    input.file_name,
                    Command::Experiment(experiment::Operation::Bundle(experiment::Id {
                        job_id: input.job_id,
                    })),
                )
                .await
            }
            EXPORT => match serde_json::from_value::<exports::Request>(args.into()) {
                Ok(request) => match request.prepare(&self.client) {
                    Ok((page, export)) => {
                        self.dispatch_with(
                            Command::Experiment(experiment::Operation::Result(page)),
                            ResponseAction::Export(export),
                        )
                        .await
                    }
                    Err((code, message)) => tool_error(code, message),
                },
                Err(_) => invalid(),
            },
            START | BATCH | CONTINUE | STATUS | CANCEL | RESULT => {
                use experiment::Operation;
                let args = args.into();
                let operation = match name {
                    START => serde_json::from_value(args)
                        .map(experiment::Input::Fresh)
                        .map(Operation::Start),
                    BATCH => serde_json::from_value(args).map(Operation::Batch),
                    CONTINUE => serde_json::from_value(args)
                        .map(experiment::Input::Continue)
                        .map(Operation::Start),
                    STATUS => serde_json::from_value(args).map(Operation::Status),
                    CANCEL => serde_json::from_value(args).map(Operation::Cancel),
                    _ => serde_json::from_value(args).map(Operation::Result),
                };
                if self.headless && name == CONTINUE {
                    tool_error("desktop_required", "Use a visible FLUVI workspace.")
                } else if !self.client.execution_granted() || !self.client.map_read_granted() {
                    denied()
                } else if let Ok(op) = operation {
                    self.dispatch(Command::Experiment(op)).await
                } else {
                    invalid()
                }
            }
            NEW | CAPABILITIES if !args.is_empty() => invalid(),
            CAPABILITIES => CallToolResult::structured(json!(Capabilities {
                rendering_available: !self.headless,
                backend: if self.headless {
                    Backend::Headless
                } else {
                    Backend::Desktop
                },
                session_number: self.client.id(),
                map_read_granted: self.client.map_read_granted(),
                replace_granted: self.client.replace_granted(),
                network_edit_granted: self.client.network_edit_granted(),
                execution_granted: self.client.execution_granted(),
                scenario_write_granted: self.client.scenario_write_granted(),
                export_granted: self.client.export_directory().is_some(),
            })),
            SNAPSHOT | CAPTURE if !self.client.map_read_granted() => denied(),
            SNAPSHOT => match serde_json::from_value::<SnapshotRequest>(args.into()) {
                Ok(SnapshotRequest {
                    observation_id: None,
                }) => self.dispatch(Command::Snapshot(None)).await,
                Ok(SnapshotRequest {
                    observation_id: Some(id),
                }) => {
                    let saved = self.retained.lock().unwrap().clone();
                    match saved.filter(|s| s.observation_id.as_ref() == Some(&id)) {
                        Some(data) => CallToolResult::structured(json!(&*data)),
                        None => tool_error(
                            "observation_unavailable",
                            "Use the latest capture ID from this session.",
                        ),
                    }
                }
                Err(_) => invalid(),
            },
            CAPTURE | MAP_EXPORT if self.headless => tool_error(
                "rendering_required",
                "Image capture requires the desktop renderer.",
            ),
            CAPTURE | MAP_EXPORT => {
                let (view, action) = if name == MAP_EXPORT {
                    let Ok(input) = serde_json::from_value::<ImageExport>(args.into()) else {
                        return Ok(invalid());
                    };
                    match exports::Export::new(
                        &self.client,
                        input.file_name,
                        &[exports::Format::Png],
                    ) {
                        Ok(output) => (input.view, ResponseAction::Export(output)),
                        Err((code, message)) => return Ok(tool_error(code, message)),
                    }
                } else {
                    let Ok(input) = serde_json::from_value::<ImageRequest>(args.into()) else {
                        return Ok(invalid());
                    };
                    (input.view, ResponseAction::Inline)
                };
                match crate::capture::CapturePermit::acquire() {
                    Ok(permit) => {
                        self.dispatch_with(
                            Command::Snapshot(Some(super::ImageJob {
                                view: view.unwrap_or(View::WholeMap),
                                permit,
                            })),
                            action,
                        )
                        .await
                    }
                    Err(_) => tool_error("busy", "Another capture is active."),
                }
            }
            SAVE | UPDATE | DELETE if !self.client.scenario_write_granted() => denied(),
            SCENARIO_CAPTURE | LIST | LOAD | SAVE | UPDATE if !self.client.map_read_granted() => {
                denied()
            }
            LOAD if !self.client.execution_granted() => denied(),
            LIST if !args.is_empty() => invalid(),
            LIST => match scenarios::library().await {
                Ok(library) if self.client.map_read_granted() => {
                    CallToolResult::structured(json!(scenarios::Entries::from_library(&library)))
                }
                Ok(_) => denied(),
                Err(e) => library_error(e),
            },
            LOAD => {
                let Ok(input) = serde_json::from_value::<scenarios::Load>(args.into()) else {
                    return Ok(invalid());
                };
                match scenarios::library().await {
                    Ok(_) if !self.client.map_read_granted() => denied(),
                    Ok(library) => match library.get(&input.id) {
                        Some(s) => {
                            self.dispatch(Command::Scenario(Operation::Load(input, s.clone())))
                                .await
                        }
                        None => missing(),
                    },
                    Err(e) => library_error(e),
                }
            }
            DELETE => match serde_json::from_value::<scenarios::Delete>(args.into()) {
                Ok(input) => self.write_scenario(Change::Delete(input.id)).await,
                Err(_) => invalid(),
            },
            SCENARIO_EXPORT => {
                let Ok(input) = serde_json::from_value::<scenarios::Export>(args.into()) else {
                    return Ok(invalid());
                };
                self.export_json(
                    input.file_name,
                    Command::Scenario(Operation::Capture(input.capture, Destination::Json)),
                )
                .await
            }
            SCENARIO_CAPTURE | SAVE | UPDATE => {
                match serde_json::from_value::<scenarios::Capture>(args.into()) {
                    Ok(input) => {
                        let destination = match name {
                            SAVE => Destination::Create,
                            UPDATE => Destination::Update,
                            _ => Destination::Json,
                        };
                        self.dispatch(Command::Scenario(Operation::Capture(input, destination)))
                            .await
                    }
                    Err(_) => invalid(),
                }
            }
            STEP | CONTROL | SCENARIO_IMPORT if !self.client.execution_granted() => tool_error(
                "access_denied",
                "Simulation control requires execution permission.",
            ),
            SCENARIO_IMPORT => {
                let Ok(input) = serde_json::from_value::<scenarios::Import>(args.into()) else {
                    return Ok(invalid());
                };
                if input.scenario_json.len() > super::IMPORT_LIMIT {
                    return Ok(tool_error("import_too_large", "Scenario exceeds 16 MiB."));
                }
                match tokio::task::spawn_blocking(move || {
                    ca_core::scenario_json::Scenario::parse(&input.scenario_json)
                })
                .await
                {
                    Ok(Ok(scenario)) => {
                        self.dispatch(Command::Scenario(Operation::Import(
                            input.map_session,
                            input.revision,
                            scenario,
                        )))
                        .await
                    }
                    _ => tool_error("invalid_input", "Cannot parse FLUVI scenario JSON."),
                }
            }
            CONTROL => match serde_json::from_value(args.into()) {
                Ok(input) => self.dispatch(Command::Live(input)).await,
                Err(_) => invalid(),
            },
            STEP => match serde_json::from_value::<Step>(args.into()) {
                Ok(step) if (1..=100).contains(&step.ticks) => {
                    self.dispatch(Command::Live(step.into())).await
                }
                _ => invalid(),
            },
            NETWORK_EDIT | PRESENTATION if !self.client.network_edit_granted() => denied(),
            PRESENTATION => {
                let Ok(input) = serde_json::from_value::<super::presentation::Input>(args.into())
                else {
                    return Ok(invalid());
                };
                if self.headless && input.needs_renderer() {
                    return Ok(tool_error(
                        "rendering_required",
                        "View controls require the desktop renderer.",
                    ));
                }
                match tokio::task::spawn_blocking(move || input.validate()).await {
                    Ok(Ok(edit)) => self.dispatch(Command::Presentation(edit)).await,
                    Ok(Err(message)) => tool_error("invalid_input", &message),
                    Err(_) => invalid(),
                }
            }
            NETWORK_EDIT => {
                match tokio::task::spawn_blocking(move || serde_json::from_value(args.into())).await
                {
                    Ok(Ok(edit)) => self.dispatch(Command::Network(edit)).await,
                    Ok(Err(error)) => tool_error("invalid_input", &error.to_string()),
                    Err(_) => invalid(),
                }
            }
            NEW | IMPORT if !self.headless => tool_error(
                "wrong_backend",
                "Use workspace_replace for the visible map.",
            ),
            REPLACE if self.headless => tool_error(
                "wrong_backend",
                "Use project_new or project_import in headless mode.",
            ),
            NEW | IMPORT | REPLACE if !self.client.replace_granted() => denied(),
            NEW => self.replace(Replacement::Blank {}).await,
            IMPORT => match serde_json::from_value::<Import>(args.into()) {
                Ok(Import { map_json }) => self.replace(Replacement::Import { map_json }).await,
                Err(_) => invalid(),
            },
            REPLACE => match serde_json::from_value(args.into()) {
                Ok(source) => self.replace(source).await,
                Err(_) => invalid(),
            },
            _ => return Err(ErrorData::invalid_params("Unknown FLUVI tool.", None)),
        };
        Ok(result)
    }
}

impl Server {
    async fn replace(&self, source: Replacement) -> CallToolResult {
        let candidate = match source {
            Replacement::Blank {} => MapDocument::empty(),
            Replacement::Import { map_json } => {
                if map_json.len() > super::IMPORT_LIMIT {
                    return tool_error("import_too_large", "Project exceeds 16 MiB.");
                }
                let Ok(Ok(map)) =
                    tokio::task::spawn_blocking(move || MapDocument::parse(&map_json)).await
                else {
                    return tool_error("invalid_map", "Cannot parse FLUVI project JSON.");
                };
                map
            }
        };
        self.dispatch(Command::Replace(Box::new(candidate))).await
    }

    async fn write_scenario(&self, change: Change) -> CallToolResult {
        let client = self.client.clone();
        let read = !matches!(change, Change::Delete(_));
        let result = scenarios::file_job(move || {
            ScenarioLibrary::remote_change(change, || {
                client.scenario_write_granted() && (!read || client.map_read_granted())
            })
        })
        .await;
        match result {
            Ok(()) => CallToolResult::structured(json!(Edited {
                status: "applied".into()
            })),
            Err(e) => match e.kind() {
                std::io::ErrorKind::AlreadyExists => tool_error(
                    "already_exists",
                    "Choose a new scenario ID or use scenario_update.",
                ),
                std::io::ErrorKind::NotFound => missing(),
                _ if !self.client.scenario_write_granted()
                    || (read && !self.client.map_read_granted()) =>
                {
                    denied()
                }
                _ => library_error(e),
            },
        }
    }

    async fn dispatch(&self, command: Command) -> CallToolResult {
        self.dispatch_with(command, ResponseAction::Inline).await
    }

    async fn export_json(&self, name: String, command: Command) -> CallToolResult {
        match exports::Export::new(&self.client, name, &[exports::Format::Json]) {
            Ok(output) => {
                self.dispatch_with(command, ResponseAction::Export(output))
                    .await
            }
            Err((code, message)) => tool_error(code, message),
        }
    }

    async fn dispatch_with(&self, command: Command, action: ResponseAction) -> CallToolResult {
        let destination = match &command {
            Command::Scenario(Operation::Capture(_, destination)) => *destination,
            _ => Destination::Json,
        };
        let (reply, result) = oneshot::channel();
        if self
            .requests
            .try_send(super::Request {
                command,
                client: self.client.clone(),
                reply,
            })
            .is_err()
        {
            return tool_error("busy", "FLUVI cannot accept the request now.");
        }
        // Once accepted, a replacement must report the owner's actual result.
        match result.await {
            Ok(Outcome::Progress(_) | Outcome::Record(_) | Outcome::Bundle(_))
                if !self.client.map_read_granted() || !self.client.execution_granted() =>
            {
                denied()
            }
            Ok(Outcome::Progress(progress)) => CallToolResult::structured(json!(progress)),
            Ok(Outcome::Bundle(bundle)) => {
                let ResponseAction::Export(output) = action else {
                    return denied();
                };
                export_response(self.client.clone(), output, move |out| bundle.write(out)).await
            }
            Ok(Outcome::Record(run)) => {
                let export = match action {
                    ResponseAction::Inline => return CallToolResult::structured(json!(run.page())),
                    ResponseAction::Analyze(output) => {
                        return self.start_metrics(metrics::Work::Run(run, output));
                    }
                    ResponseAction::Export(export) => export,
                };
                export_response(self.client.clone(), export, move |out| {
                    serde_json::to_writer(out, &run.full_record()).map_err(|_| exports::IO_ERROR)
                })
                .await
            }
            Ok(Outcome::MissingJob) => {
                tool_error("job_unavailable", "Use the current experiment job ID.")
            }
            Ok(Outcome::Captured(scenario, observation)) if self.client.map_read_granted() => {
                if let ResponseAction::Export(output) = action {
                    return export_response(self.client.clone(), output, move |out| {
                        if !scenario.has_unique_street_ids() {
                            return Err((
                                "invalid_input",
                                "Use distinct street IDs before exporting a scenario.",
                            ));
                        }
                        let text = scenario.to_json();
                        if text.len() > super::IMPORT_LIMIT {
                            return Err((
                                "limit_exceeded",
                                "Scenario exceeds the 16 MiB MCP import limit.",
                            ));
                        }
                        out.write_all(text.as_bytes())
                            .map_err(|_| exports::IO_ERROR)
                    })
                    .await;
                }
                match destination {
                    Destination::Create => self.write_scenario(Change::Create(scenario)).await,
                    Destination::Update => self.write_scenario(Change::Update(scenario)).await,
                    Destination::Json => CallToolResult::structured(json!(scenarios::Captured {
                        scenario_json: scenario.to_json(),
                        observation
                    })),
                }
            }
            Ok(Outcome::Applied) => CallToolResult::structured(json!(Edited {
                status: "applied".into()
            })),
            Ok(Outcome::Edited) => CallToolResult::structured(json!(Edited {
                status: if self.headless { "applied" } else { "accepted" }.into()
            })),
            Ok(Outcome::Changed) => {
                tool_error("state_changed", "Read map_snapshot again before editing.")
            }
            Ok(Outcome::Invalid(message)) => tool_error("invalid_input", &message),
            Ok(Outcome::LimitExceeded(message)) => tool_error("limit_exceeded", message),
            Ok(Outcome::ResourceExhausted) => {
                tool_error("resource_exhausted", "Cannot allocate batch storage.")
            }
            Ok(Outcome::Snapshot(buffer)) if self.client.map_read_granted() => {
                CallToolResult::structured(json!(buffer.into_snapshot()))
            }
            Ok(Outcome::Image(frame, buffer, job)) if self.client.map_read_granted() => {
                let client = self.client.clone();
                let result = tokio::task::spawn_blocking(move || {
                    use crate::capture::{capture_viewport, encode_png};
                    use base64::{Engine, engine::general_purpose::STANDARD};
                    let super::ImageJob {
                        view,
                        permit: _permit,
                    } = job;
                    let image = match view {
                        View::WholeMap => frame
                            .snapshot
                            .renderer
                            .export_image(&frame.snapshot.document),
                        View::Viewport => {
                            capture_viewport(frame.snapshot, frame.view, frame.pixels)
                        }
                    }?;
                    let png = encode_png(&image)?;
                    if let ResponseAction::Export(output) = action {
                        return Ok(CaptureResult::Saved(output.publish(&client, |out| {
                            out.write_all(&png).map_err(|_| exports::IO_ERROR)
                        })));
                    }
                    Ok::<_, String>(CaptureResult::Inline(
                        Box::new(buffer.into_snapshot()),
                        image.pixels,
                        STANDARD.encode(png),
                        view,
                    ))
                })
                .await;
                let Ok(Ok(capture)) = result else {
                    return tool_error(
                        "capture_failed",
                        "Check the map bounds and reference image.",
                    );
                };
                let (mut data, [width, height], png, view) = match capture {
                    CaptureResult::Inline(data, size, png, view) => (*data, size, png, view),
                    CaptureResult::Saved(result) => return created_response(result),
                };
                if !self.client.map_read_granted() {
                    return denied();
                }
                let observation_id = uuid::Uuid::new_v4().to_string();
                data.observation_id = Some(observation_id.clone());
                let mut response = CallToolResult::structured(json!(ImageResult {
                    observation_id,
                    map_session: data.map_session.clone(),
                    revision: data.revision,
                    edit_revision: data.edit_revision,
                    tick: data.tick,
                    view,
                    width,
                    height
                }));
                response
                    .content
                    .push(rmcp::model::ContentBlock::image(png, "image/png"));
                *self.retained.lock().unwrap() = Some(Arc::new(data));
                response
            }
            Ok(Outcome::Replaced) => CallToolResult::structured(json!(Replaced { saved: false })),
            Ok(Outcome::Busy) => tool_error("busy", "FLUVI could not complete the request."),
            Ok(_) => denied(),
            _ => tool_error(
                "busy",
                "FLUVI did not confirm completion. Check the working map.",
            ),
        }
    }
}

async fn export_response(
    client: std::sync::Arc<Client>,
    output: exports::Export,
    write: impl FnOnce(&mut dyn std::io::Write) -> Result<(), exports::Failure> + Send + 'static,
) -> CallToolResult {
    created_response(
        tokio::task::spawn_blocking(move || output.publish(&client, write))
            .await
            .unwrap_or(Err(exports::IO_ERROR)),
    )
}

fn created_response(result: Result<exports::Created, exports::Failure>) -> CallToolResult {
    match result {
        Ok(created) => CallToolResult::structured(json!(created)),
        Err((code, message)) => tool_error(code, message),
    }
}

fn metrics_response(result: Result<metrics::State, exports::Failure>) -> CallToolResult {
    match result {
        Ok(state) => CallToolResult::structured(json!(state)),
        Err((code, message)) => tool_error(code, message),
    }
}

fn missing() -> CallToolResult {
    tool_error("not_found", "Check the ID with scenario_list.")
}

fn library_error(e: std::io::Error) -> CallToolResult {
    if e.kind() == std::io::ErrorKind::WouldBlock {
        return tool_error("busy", "Another library operation is in progress.");
    }
    tool_error(
        "library_error",
        "Check the scenario library file and its permissions.",
    )
}

fn denied() -> CallToolResult {
    tool_error(
        "access_denied",
        "Allow this operation in FLUVI MCP Connections.",
    )
}

fn tool<I: JsonSchema + 'static, T: JsonSchema + 'static>(
    name: &'static str,
    description: &'static str,
) -> Tool {
    let read = matches!(
        name,
        CAPABILITIES
            | SNAPSHOT
            | CAPTURE
            | SCENARIO_CAPTURE
            | LIST
            | STATUS
            | RESULT
            | METRICS_STATUS
    );
    Tool::new(name, description, JsonObject::new())
        .with_input_schema::<I>()
        .with_output_schema::<ToolOutput<T>>()
        .with_annotations(
            ToolAnnotations::new()
                .read_only(read)
                .destructive(!read)
                .idempotent(read)
                .open_world(false),
        )
}

fn tool_error(code: &str, message: &str) -> CallToolResult {
    CallToolResult::structured_error(json!({"code": code, "message": message}))
}
