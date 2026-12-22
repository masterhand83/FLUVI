use std::{borrow::Cow, sync::Arc, time::Duration};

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

use super::{Client, Clients, MapSnapshot, Outcome};

const CAPABILITIES: &str = "backend_capabilities";
const SNAPSHOT: &str = "map_snapshot";
const NEW: &str = "project_new";
const IMPORT: &str = "project_import";
const REPLACE: &str = "workspace_replace";

pub(super) fn router(
    port: u16,
    path: &str,
    clients: Arc<Clients>,
    requests: Sender<super::Request>,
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
                headless: clients.headless,
                client: clients.connect()?,
                requests: requests.clone(),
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

struct Server {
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
#[serde(rename_all = "camelCase")]
struct Capabilities {
    backend: Backend,
    /// Display number for this client in the FLUVI MCP Connections window.
    /// This is not an HTTP session identifier.
    session_number: u64,
    /// True if the desktop user granted this session access to map_snapshot.
    map_read_granted: bool,
    replace_granted: bool,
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
            tool::<NoArguments, MapSnapshot>(
                SNAPSHOT,
                "Read the working map's accepted street geometry and lane configuration, including unsaved edits. Requires map access.",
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
        ]))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let args = request.arguments.unwrap_or_default();
        let name = request.name.as_ref();
        let invalid = || tool_error("invalid_input", "Check the tool's input schema.");
        let result = match name {
            NEW | CAPABILITIES | SNAPSHOT if !args.is_empty() => invalid(),
            CAPABILITIES => CallToolResult::structured(json!(Capabilities {
                backend: if self.headless {
                    Backend::Headless
                } else {
                    Backend::Desktop
                },
                session_number: self.client.id(),
                map_read_granted: self.client.map_read_granted(),
                replace_granted: self.client.replace_granted(),
            })),
            SNAPSHOT => self.dispatch(None).await,
            NEW | IMPORT if !self.headless => tool_error(
                "wrong_backend",
                "Use workspace_replace for the visible map.",
            ),
            REPLACE if self.headless => tool_error(
                "wrong_backend",
                "Use project_new or project_import in headless mode.",
            ),
            NEW | IMPORT | REPLACE if !self.client.replace_granted() => denied(),
            NEW | IMPORT | REPLACE => {
                let args = serde_json::Value::Object(args);
                let source = match name {
                    NEW => Ok(Replacement::Blank {}),
                    IMPORT => {
                        serde_json::from_value::<Import>(args).map(|input| Replacement::Import {
                            map_json: input.map_json,
                        })
                    }
                    _ => serde_json::from_value(args),
                };
                match source {
                    Err(_) => invalid(),
                    Ok(Replacement::Blank {}) => {
                        self.dispatch(Some(Box::new(MapDocument::empty()))).await
                    }
                    Ok(Replacement::Import { map_json }) => {
                        if map_json.len() > 16 * 1024 * 1024 {
                            return Ok(
                                tool_error("import_too_large", "Project exceeds 16 MiB.").into()
                            );
                        }
                        match tokio::task::spawn_blocking(move || MapDocument::parse(&map_json))
                            .await
                        {
                            Ok(Ok(map)) => self.dispatch(Some(Box::new(map))).await,
                            _ => tool_error("invalid_map", "Cannot parse FLUVI project JSON."),
                        }
                    }
                }
            }
            _ => return Err(ErrorData::invalid_params("Unknown FLUVI tool.", None)),
        };
        Ok(result.into())
    }
}

impl Server {
    async fn dispatch(&self, candidate: Option<Box<MapDocument>>) -> CallToolResult {
        if candidate.is_none() && !self.client.map_read_granted() {
            return denied();
        }
        let (reply, result) = oneshot::channel();
        if self
            .requests
            .try_send(super::Request {
                candidate,
                client: self.client.clone(),
                reply,
            })
            .is_err()
        {
            return tool_error("busy", "FLUVI cannot accept the request now.");
        }
        match tokio::time::timeout(Duration::from_secs(5), result).await {
            Ok(Ok(Outcome::Snapshot(snapshot))) if self.client.map_read_granted() => {
                CallToolResult::structured(json!(snapshot))
            }
            Ok(Ok(Outcome::Replaced)) => {
                CallToolResult::structured(json!(Replaced { saved: false }))
            }
            Ok(Ok(Outcome::Busy)) => tool_error("busy", "FLUVI could not replace the map."),
            Ok(Ok(_)) => denied(),
            _ => tool_error(
                "busy",
                "FLUVI did not confirm completion. Check the working map.",
            ),
        }
    }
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
    let read = matches!(name, CAPABILITIES | SNAPSHOT);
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
