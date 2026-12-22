//! MCP stdio adapter. Project operations own access checks and map state.
use std::{ffi::OsString, path::Path, sync::Arc};

use anyhow::{Context, bail};
use rmcp::{
    ErrorData, RoleServer, ServerHandler, ServiceExt,
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, Implementation, JsonObject,
        ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
        ToolAnnotations,
    },
    schemars::{self, JsonSchema},
    service::RequestContext,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use tokio::sync::Mutex;

use crate::project::{
    MapSnapshot, ProjectCapabilities, ProjectError, ProjectGrants, ProjectOperations,
};

pub fn run(mut args: impl Iterator<Item = OsString>) -> anyhow::Result<()> {
    let mut grants = ProjectGrants::default();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--allow-edit") => grants.allow_edit(),
            Some("--allow-import") => {
                let path = args.next().context("--allow-import needs a file path")?;
                grants
                    .allow_import(Path::new(&path))
                    .with_context(|| format!("Cannot grant import for {path:?}"))?;
            }
            _ => bail!(
                "unknown MCP argument: {arg:?}; usage: ca-app --mcp [--allow-edit] [--allow-import PATH]..."
            ),
        }
    }
    let server = Server(Arc::new(Mutex::new(ProjectOperations::new(grants))));
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            let service = server.serve(rmcp::transport::stdio_pipes()).await?;
            service.waiting().await?;
            Ok(())
        })
}

struct Server(Arc<Mutex<ProjectOperations>>);

const CAPABILITIES: &str = "backend_capabilities";
const SNAPSHOT: &str = "map_snapshot";
const NEW: &str = "project_new";
const IMPORT: &str = "project_import";

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct NoArguments {}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ImportArguments {
    /// Absolute path from backend_capabilities.importPaths. The source file is read-only.
    path: String,
}

#[derive(Serialize, JsonSchema)]
struct Replacement {
    /// Revision of the new unsaved working map.
    revision: u64,
}

#[derive(Serialize, JsonSchema)]
#[serde(untagged)]
#[schemars(extend("type" = "object"))]
enum ToolOutput<T> {
    Success(T),
    Error { code: &'static str, message: String },
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("FLUVI", env!("CARGO_PKG_VERSION")))
            .with_instructions(
                "Inspect the unsaved working map. Replacement and import need user grants.",
            )
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(vec![
            tool::<NoArguments, ProjectCapabilities>(
                CAPABILITIES,
                "Report the backend and user grants for this session.",
                true,
            ),
            tool::<NoArguments, MapSnapshot>(
                SNAPSHOT,
                "Read the working map name, revision, street geometry, and street configuration.",
                true,
            ),
            tool::<NoArguments, Replacement>(
                NEW,
                "Replace the working map with a blank unsaved map. Requires an edit grant.",
                false,
            ),
            tool::<ImportArguments, Replacement>(
                IMPORT,
                "Read a granted FLUVI map JSON file and replace the working map with an unsaved copy. Requires an edit grant.",
                false,
            ),
        ]))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        // Wait without blocking the protocol. Only one worker can access the map.
        let mut project = self.0.clone().lock_owned().await;
        tokio::task::spawn_blocking(move || call_project(&mut project, request))
            .await
            .map_err(|_| ErrorData::internal_error("Working map operation failed.", None))?
    }
}

fn call_project(
    project: &mut ProjectOperations,
    request: CallToolRequestParams,
) -> Result<CallToolResponse, ErrorData> {
    let arguments = request.arguments.unwrap_or_default();
    let result = match request.name.as_ref() {
        CAPABILITIES => call(arguments, |_: NoArguments| Ok(project.capabilities())),
        SNAPSHOT => call(arguments, |_: NoArguments| Ok(project.map_snapshot())),
        NEW => call(arguments, |_: NoArguments| {
            project
                .project_new()
                .map(|revision| Replacement { revision })
        }),
        IMPORT => call(arguments, |args: ImportArguments| {
            project
                .project_import(&args.path)
                .map(|revision| Replacement { revision })
        }),
        _ => return Err(ErrorData::invalid_params("Unknown FLUVI tool.", None)),
    };
    Ok(result?.into())
}

fn tool<I: JsonSchema + 'static, O: JsonSchema + 'static>(
    name: &'static str,
    description: &'static str,
    read_only: bool,
) -> Tool {
    Tool::new(name, description, JsonObject::new())
        .with_input_schema::<I>()
        .with_output_schema::<ToolOutput<O>>()
        .with_annotations(
            ToolAnnotations::new()
                .read_only(read_only)
                .destructive(!read_only)
                .open_world(false),
        )
}

fn call<I: DeserializeOwned, O: Serialize>(
    arguments: JsonObject,
    operation: impl FnOnce(I) -> Result<O, ProjectError>,
) -> Result<CallToolResult, ErrorData> {
    let output = match serde_json::from_value(Value::Object(arguments)) {
        Ok(params) => match operation(params) {
            Ok(output) => ToolOutput::Success(output),
            Err(error) => {
                let message = match error {
                    ProjectError::EditDenied => {
                        "Start FLUVI with --allow-edit to permit replacement.".into()
                    }
                    ProjectError::ImportDenied => {
                        "Use an absolute path from backend_capabilities.importPaths.".into()
                    }
                    _ => error.to_string(),
                };
                ToolOutput::Error {
                    code: error.code(),
                    message,
                }
            }
        },
        Err(error) => ToolOutput::Error {
            code: "invalid_input",
            message: error.to_string(),
        },
    };
    let value = serde_json::to_value(&output)
        .map_err(|_| ErrorData::internal_error("Cannot serialize the tool result.", None))?;
    Ok(match output {
        ToolOutput::Success(_) => CallToolResult::structured(value),
        ToolOutput::Error { .. } => CallToolResult::structured_error(value),
    })
}
