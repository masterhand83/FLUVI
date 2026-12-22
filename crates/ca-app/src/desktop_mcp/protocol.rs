use std::{borrow::Cow, sync::Arc, time::Duration};

use axum::{
    Router,
    extract::Request,
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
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
use serde::Serialize;
use serde_json::json;
use tokio::sync::oneshot;

use super::{Client, Clients, MapSnapshot, SnapshotRequest};

const CAPABILITIES: &str = "backend_capabilities";
const SNAPSHOT: &str = "map_snapshot";

pub(super) fn router(
    port: u16,
    clients: Arc<Clients>,
    requests: Sender<SnapshotRequest>,
) -> Router {
    let config = StreamableHttpServerConfig::default()
        .with_allowed_hosts([format!("127.0.0.1:{port}")])
        .enforce_origin_validation()
        .with_max_request_body_bytes(32 * 1024);
    let mut sessions = LocalSessionManager::default();
    sessions.session_config.completed_cache_ttl = Duration::ZERO;
    let service = StreamableHttpService::new(
        move || {
            Ok(Server {
                client: clients.connect()?,
                requests: requests.clone(),
            })
        },
        Arc::new(sessions),
        config,
    );
    Router::new()
        .route_service("/mcp", service)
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
    client: Arc<Client>,
    requests: Sender<SnapshotRequest>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.client.close();
    }
}

#[derive(JsonSchema)]
#[serde(deny_unknown_fields)]
struct NoArguments {}

#[derive(JsonSchema, Serialize)]
#[serde(rename_all = "camelCase")]
struct Capabilities {
    backend: Backend,
    /// Display number for this client in the FLUVI MCP Connections window.
    /// This is not an HTTP session identifier.
    session_number: u64,
    /// True if the desktop user granted this session access to map_snapshot.
    map_read_granted: bool,
}

#[derive(JsonSchema, Serialize)]
#[serde(rename_all = "camelCase")]
enum Backend {
    Desktop,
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
            .with_instructions("Ask the FLUVI user to allow map access in MCP Connections.")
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
            tool::<Capabilities>(CAPABILITIES, "Report the backend and this client's grants."),
            tool::<MapSnapshot>(
                SNAPSHOT,
                "Read the working map's accepted street geometry and lane configuration, including unsaved edits. Requires map access.",
            ),
        ]))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        if request.arguments.is_some_and(|args| !args.is_empty()) {
            return Err(ErrorData::invalid_params(
                "This tool takes no arguments.",
                None,
            ));
        }
        let result = match request.name.as_ref() {
            CAPABILITIES => CallToolResult::structured(json!(Capabilities {
                backend: Backend::Desktop,
                session_number: self.client.id(),
                map_read_granted: self.client.map_read_granted(),
            })),
            SNAPSHOT => self.snapshot().await,
            _ => return Err(ErrorData::invalid_params("Unknown FLUVI tool.", None)),
        };
        Ok(result.into())
    }
}

impl Server {
    async fn snapshot(&self) -> CallToolResult {
        let denied = || {
            tool_error(
                "access_denied",
                "Allow map access in FLUVI MCP Connections.",
            )
        };
        if !self.client.map_read_granted() {
            return denied();
        }
        let (reply, result) = oneshot::channel();
        if self
            .requests
            .try_send(SnapshotRequest {
                client: self.client.clone(),
                reply,
            })
            .is_err()
        {
            return tool_error("busy", "FLUVI cannot accept the snapshot now. Try again.");
        }
        match tokio::time::timeout(Duration::from_secs(5), result).await {
            Ok(Ok(Ok(snapshot))) if self.client.map_read_granted() => {
                CallToolResult::structured(json!(snapshot))
            }
            Ok(Ok(_)) => denied(),
            _ => tool_error("busy", "FLUVI did not complete the snapshot. Try again."),
        }
    }
}

fn tool<T: JsonSchema + 'static>(name: &'static str, description: &'static str) -> Tool {
    Tool::new(name, description, JsonObject::new())
        .with_input_schema::<NoArguments>()
        .with_output_schema::<ToolOutput<T>>()
        .with_annotations(
            ToolAnnotations::new()
                .read_only(true)
                .destructive(false)
                .idempotent(true)
                .open_world(false),
        )
}

fn tool_error(code: &str, message: &str) -> CallToolResult {
    CallToolResult::structured_error(json!({"code": code, "message": message}))
}
