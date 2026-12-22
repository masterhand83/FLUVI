use std::time::Duration;

use serde_json::{Value, json};
use ureq::{Agent, http::Response};

pub struct Client {
    agent: Agent,
    url: String,
    pub session: String,
    version: String,
    next_id: u64,
}

impl Client {
    /// Run the caller and the actual map owner's request loop on separate threads.
    pub fn with_owner(
        &mut self,
        listener: &ca_app::desktop_mcp::Listener,
        call: impl FnOnce(&mut Self) -> Value + Send,
        mut handle: impl FnMut(ca_app::desktop_mcp::Request),
    ) -> Value {
        std::thread::scope(|scope| {
            let task = scope.spawn(move || call(self));
            while !task.is_finished() {
                if let Some(request) = listener.next_request() {
                    handle(request);
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            task.join().unwrap()
        })
    }

    pub fn connect(url: &str, name: &str) -> Self {
        let mut client = Self {
            agent: Agent::config_builder()
                .proxy(None)
                .timeout_global(Some(Duration::from_secs(5)))
                .http_status_as_error(false)
                .build()
                .into(),
            url: url.into(),
            session: String::new(),
            version: String::new(),
            next_id: 1,
        };
        let response = client.post(&json!({
            "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": {"name": name, "version": "1"}
            }
        }));
        client.session = response.headers()["mcp-session-id"]
            .to_str()
            .unwrap()
            .into();
        let result = result(response);
        assert_eq!(result["serverInfo"]["name"], "FLUVI");
        assert!(result["capabilities"]["tools"].is_object());
        client.version = result["protocolVersion"].as_str().unwrap().into();
        assert_eq!(
            client
                .post(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))
                .status(),
            202
        );
        client
    }

    pub fn request(&mut self, method: &str, params: Value) -> Value {
        result(self.raw_request(method, params))
    }

    fn raw_request(&mut self, method: &str, params: Value) -> Response<ureq::Body> {
        let id = self.next_id;
        self.next_id += 1;
        self.post(&json!({
            "jsonrpc": "2.0", "id": id, "method": method, "params": params
        }))
    }

    pub fn tool(&mut self, name: &str) -> Value {
        self.call(name, json!({}))
    }

    pub fn call(&mut self, name: &str, arguments: Value) -> Value {
        result(self.unread_tool(name, arguments))
    }

    pub fn reconnect(&self) -> Self {
        Self::connect(&self.url, "Reconnected")
    }

    pub fn unread_tool(&mut self, name: &str, arguments: Value) -> Response<ureq::Body> {
        self.raw_request("tools/call", json!({"name":name,"arguments":arguments}))
    }

    pub fn status_with_headers(&self, headers: &[(&str, &str)]) -> u16 {
        self.send(
            &json!({"jsonrpc": "2.0", "id": 91, "method": "ping"}),
            headers,
        )
        .status()
        .as_u16()
    }

    pub fn disconnect(&self) {
        let response = self
            .agent
            .delete(&self.url)
            .header("Mcp-Session-Id", &self.session)
            .header("Mcp-Protocol-Version", &self.version)
            .call()
            .unwrap();
        assert_eq!(response.status(), 202);
    }

    fn post(&self, message: &Value) -> Response<ureq::Body> {
        self.send(message, &[])
    }

    fn send(&self, message: &Value, headers: &[(&str, &str)]) -> Response<ureq::Body> {
        let mut request = self
            .agent
            .post(&self.url)
            .header("Accept", "application/json, text/event-stream")
            .header("Content-Type", "application/json");
        if !self.version.is_empty() {
            request = request.header("Mcp-Protocol-Version", &self.version);
        }
        if !self.session.is_empty() {
            request = request.header("Mcp-Session-Id", &self.session);
        }
        for (key, value) in headers {
            request = request.header(*key, *value);
        }
        request.send(message.to_string()).unwrap()
    }
}

fn result(mut response: Response<ureq::Body>) -> Value {
    assert_eq!(response.status(), 200);
    let sse = response.headers()["content-type"]
        .to_str()
        .unwrap()
        .starts_with("text/event-stream");
    let body = response.body_mut().read_to_string().unwrap();
    let message: Value = if sse {
        body.lines()
            .filter_map(|line| line.strip_prefix("data:"))
            .filter_map(|data| serde_json::from_str::<Value>(data).ok())
            .find(|message| message.get("id").is_some())
            .unwrap_or_else(|| panic!("No MCP response: {body}"))
    } else {
        serde_json::from_str(&body).unwrap()
    };
    message
        .get("result")
        .unwrap_or_else(|| panic!("{message}"))
        .clone()
}
