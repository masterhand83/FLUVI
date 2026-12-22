use std::time::Duration;

use rmcp::{
    RoleClient, ServiceExt,
    model::{CallToolRequestParams, CallToolResult, Tool},
    service::RunningService,
    transport::TokioChildProcess,
};
use serde_json::Value;
use tokio::{process::Command, time::timeout};

const DEADLINE: Duration = Duration::from_secs(15);

pub struct McpClient(RunningService<RoleClient, ()>);

impl McpClient {
    pub async fn launch(command: Command) -> Self {
        let transport = TokioChildProcess::new(command).expect("launch FLUVI");
        let service = timeout(DEADLINE, ().serve(transport))
            .await
            .expect("MCP initialize timed out")
            .expect("MCP initialize failed");
        Self(service)
    }

    pub fn server_name(&self) -> String {
        let info = self.0.peer_info().expect("server info");
        assert!(info.capabilities.tools.is_some());
        info.server_info
            .as_ref()
            .expect("server identity")
            .name
            .clone()
    }

    pub async fn tools(&self) -> Vec<Tool> {
        timeout(DEADLINE, self.0.list_all_tools())
            .await
            .expect("MCP tools/list timed out")
            .expect("MCP tools/list failed")
    }

    pub async fn call(&self, name: &str, arguments: Value) -> CallToolResult {
        let params = CallToolRequestParams::new(name.to_owned())
            .with_arguments(arguments.as_object().expect("tool arguments").clone());
        timeout(DEADLINE, self.0.call_tool(params))
            .await
            .expect("MCP tools/call timed out")
            .unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    pub async fn success(&self, name: &str, arguments: Value) -> Value {
        let result = self.call(name, arguments).await;
        assert_ne!(result.is_error, Some(true), "{name}: {result:?}");
        result.structured_content.expect("structured tool result")
    }

    pub async fn close(self) {
        timeout(DEADLINE, self.0.cancel())
            .await
            .expect("MCP shutdown timed out")
            .expect("MCP shutdown failed");
    }
}
