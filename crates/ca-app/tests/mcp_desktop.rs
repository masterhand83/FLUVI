#[path = "support/mcp_client.rs"]
mod mcp_client;

use std::{
    net::{SocketAddr, TcpListener, TcpStream},
    time::{Duration, Instant},
};

use ca_app::{
    desktop_mcp::{Listener, Status},
    map_session::MapSession,
};
use ca_core::{
    map_json::MapDocument,
    streets::{StreetDraft, StreetEdit},
};
use mcp_client::Client;
use serde_json::json;

#[test]
fn connects_and_discovers_before_a_project_is_open() {
    let listener = Listener::start(0);
    assert_eq!(listener.status(), Status::Listening);
    let mut client = Client::connect(&listener.url(), "FLUVI test");
    let tools = client.request("tools/list", json!({}));
    let names: Vec<_> = tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["backend_capabilities", "map_snapshot"]);
    let schema = &tools["tools"][1];
    assert_eq!(schema["inputSchema"]["additionalProperties"], false);
    let output = schema["outputSchema"].to_string();
    for convention in [
        "five v1 map units",
        "Y increases down",
        "Zero-based physical lane",
    ] {
        assert!(output.contains(convention), "{output}");
    }
    let capabilities = client.tool("backend_capabilities");
    assert_eq!(
        capabilities["structuredContent"],
        json!({"backend": "desktop", "sessionNumber": 1, "mapReadGranted": false})
    );
    let denied = client.tool("map_snapshot");
    assert_eq!(denied["isError"], true);
    assert_eq!(denied["structuredContent"]["code"], "access_denied");
}

#[test]
fn grants_follow_the_session_and_observe_only_accepted_desktop_edits() {
    let listener = Listener::start(0);
    let mut workspace = MapSession::<()>::new(MapDocument::empty());
    let mut client = Client::connect(&listener.url(), "Editor test");
    let grant = grant_client(&listener, "Editor test");
    assert!(grant.map_snapshot(workspace.document(), 0).is_err());
    grant.set_map_read(true);
    assert_eq!(
        snapshot(&listener, &workspace, &mut client)["streets"],
        json!([])
    );

    workspace
        .edit_streets(StreetEdit::Draw(
            StreetDraft::between([3.0, 4.0], [9.0, 4.0]).unwrap(),
        ))
        .unwrap();
    let first = snapshot(&listener, &workspace, &mut client);
    assert_eq!(first["revision"], 1);
    assert_eq!(first["streets"][0]["index"], 0);
    assert_eq!(first["streets"][0]["cellsPerLane"], 6);
    assert_eq!(
        first["streets"][0]["geometry"],
        json!({
            "type": "straight", "origin": [3.0, 4.0], "angleDegrees": 0.0
        })
    );

    let mut other = Client::connect(&listener.url(), "Editor test");
    assert_eq!(
        other.tool("map_snapshot")["structuredContent"]["code"],
        "access_denied"
    );
    other.disconnect();
    grant.set_map_read(false);
    assert_eq!(
        client.tool("map_snapshot")["structuredContent"]["code"],
        "access_denied"
    );
    assert!(grant.map_snapshot(workspace.document(), 1).is_err());
    client.disconnect();
    assert_eq!(client.status_with_headers(&[]), 404);
    drop(grant);

    workspace
        .edit_streets(StreetEdit::Draw(
            StreetDraft::between([-2.0, 7.0], [2.0, 7.0]).unwrap(),
        ))
        .unwrap();
    let mut reconnected = Client::connect(&listener.url(), "Reconnect test");
    grant_client(&listener, "Reconnect test").set_map_read(true);
    let latest = snapshot(&listener, &workspace, &mut reconnected);
    assert_eq!(latest["revision"], 2);
    assert_eq!(
        latest["streets"][1]["geometry"]["origin"],
        json!([-2.0, 7.0])
    );
    assert_eq!(latest["streets"][1]["cellsPerLane"], 4);

    // Close Map uses the same replacement path as New Map.
    workspace.replace(true, MapDocument::empty(), &mut ());
    assert_eq!(
        snapshot(&listener, &workspace, &mut reconnected)["streets"],
        json!([])
    );
}

#[test]
fn resists_untrusted_headers_and_restarts_only_at_the_requested_address() {
    let listener = Listener::start(0);
    let url = listener.url();
    let address: SocketAddr = url
        .trim_start_matches("http://")
        .trim_end_matches("/mcp")
        .parse()
        .unwrap();
    assert!(address.ip().is_loopback());
    let mut client = Client::connect(&url, "Lifecycle test");
    assert_eq!(
        client.status_with_headers(&[("Origin", "https://example.com")]),
        403
    );
    assert_eq!(client.status_with_headers(&[("Origin", "null")]), 403);
    assert_eq!(client.status_with_headers(&[("Host", "example.com")]), 403);
    assert_eq!(client.status_with_headers(&[("Last-Event-ID", "0")]), 400);
    assert_eq!(
        client.tool("map_snapshot")["structuredContent"]["code"],
        "access_denied"
    );
    let conflict = Listener::start(address.port());
    assert_eq!(conflict.status(), Status::PortInUse);
    assert_eq!(conflict.url(), url);
    assert!(conflict.clients().unwrap().is_empty());
    drop(listener);

    assert!(TcpStream::connect_timeout(&address, Duration::from_secs(1)).is_err());
    let port_owner = TcpListener::bind(address).unwrap();
    assert_eq!(Listener::start(address.port()).status(), Status::PortInUse);
    drop(port_owner);

    let reopened = Listener::start(address.port());
    assert_eq!(reopened.status(), Status::Listening);
    assert_eq!(reopened.url(), url);
    assert_eq!(client.status_with_headers(&[]), 404);
    let mut new_client = Client::connect(&url, "Lifecycle test");
    assert_ne!(client.session, new_client.session);
    assert_eq!(
        new_client.tool("backend_capabilities")["structuredContent"]["mapReadGranted"],
        false
    );
}

fn grant_client(listener: &Listener, name: &str) -> std::sync::Arc<ca_app::desktop_mcp::Client> {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if let Some(client) = listener
            .clients()
            .into_iter()
            .flatten()
            .find(|client| client.name() == name)
        {
            return client;
        }
        assert!(
            Instant::now() < deadline,
            "Client did not appear in MCP Connections"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn snapshot(
    listener: &Listener,
    workspace: &MapSession<()>,
    client: &mut Client,
) -> serde_json::Value {
    std::thread::scope(|scope| {
        let call = scope.spawn(move || client.tool("map_snapshot"));
        while !call.is_finished() {
            listener.observe(workspace.document(), workspace.revision());
            std::thread::sleep(Duration::from_millis(2));
        }
        let response = call.join().unwrap();
        assert_ne!(response["isError"], true, "{response}");
        response["structuredContent"].clone()
    })
}
