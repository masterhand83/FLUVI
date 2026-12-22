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
    assert_eq!(
        names,
        [
            "backend_capabilities",
            "map_snapshot",
            "project_new",
            "project_import",
            "workspace_replace"
        ]
    );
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
        json!({"backend": "desktop", "sessionNumber": 1, "mapReadGranted": false,"replaceGranted":false})
    );
    let denied = client.tool("map_snapshot");
    assert_eq!(denied["isError"], true);
    assert_eq!(denied["structuredContent"]["code"], "access_denied");
}

#[test]
fn windowless_projects_share_contracts_but_never_target_the_desktop() {
    use std::{
        io::{BufRead, BufReader},
        process::{Command, Stdio},
    };
    let listener = Listener::start(0);
    let mut desktop = Client::connect(&listener.url(), "Visible");
    grant_client(&listener, "Visible").set_map_read(true);
    let workspace = MapSession::<()>::new(MapDocument::empty());
    let before = snapshot(&listener, &workspace, &mut desktop);
    let mut child = Command::new(env!("CARGO_BIN_EXE_ca-app"))
        .arg("--headless")
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut url = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut url)
        .unwrap();
    assert!(url.starts_with("http://127.0.0.1:"), "{url}");
    let mut client = Client::connect(url.trim(), "Research");
    assert_eq!(
        client.request("tools/list", json!({})),
        desktop.request("tools/list", json!({}))
    );
    assert_eq!(
        client.tool("backend_capabilities")["structuredContent"]["backend"],
        "headless"
    );
    assert_eq!(
        client.tool("project_new")["structuredContent"]["saved"],
        false
    );
    let blank = client.tool("map_snapshot")["structuredContent"].clone();
    assert_eq!(blank["streets"], json!([]));
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../ca-core/tests/fixtures/map-v1.json");
    let source = std::fs::read_to_string(&path).unwrap();
    let import = |client: &mut Client, args| {
        client.request(
            "tools/call",
            json!({"name":"project_import","arguments":args}),
        )
    };
    assert_eq!(
        import(&mut client, json!({"mapJson":source}))["structuredContent"]["saved"],
        false
    );
    let map = client.tool("map_snapshot")["structuredContent"].clone();
    assert_ne!(map["mapSession"], blank["mapSession"]);
    assert_eq!(map["streets"][0]["geometry"]["origin"], json!([2.0, 4.0]));
    assert_eq!(map["streets"][0]["generationProbability"], 0.35);
    assert_eq!(map["streets"][0]["lanes"][1]["direction"], "reverse");
    for (args, code) in [
        (json!({"mapJson":"{"}), "invalid_map"),
        (json!({"path":"file"}), "invalid_input"),
    ] {
        let result = import(&mut client, args);
        assert_eq!(result["isError"], true);
        assert_eq!(result["structuredContent"]["code"], code);
        assert_eq!(client.tool("map_snapshot")["structuredContent"], map);
    }
    assert_eq!(std::fs::read_to_string(path).unwrap(), source);
    assert_eq!(
        desktop.tool("project_new")["structuredContent"]["code"],
        "wrong_backend"
    );
    assert_eq!(snapshot(&listener, &workspace, &mut desktop), before);
    client.disconnect();
    drop(child.stdin.take());
    assert!(child.wait().unwrap().success());
}

#[test]
fn visible_replacement_requires_a_separate_grant_and_resets_live_state() {
    use ca_core::{
        buildings::Building,
        cell_index::CellRef,
        parking::{ParkingConfig, ParkingPair},
    };
    use ca_gpu::TrafficScene;
    let listener = Listener::start(0);
    let mut client = Client::connect(&listener.url(), "Observer");
    let grant = grant_client(&listener, "Observer");
    grant.set_map_read(true);
    let blank = json!({"source":"blank"});
    let replace = |client: &mut Client, args| {
        client.request(
            "tools/call",
            json!({"name":"workspace_replace","arguments":args}),
        )
    };
    assert_eq!(
        replace(&mut client, blank.clone())["structuredContent"]["code"],
        "access_denied"
    );
    grant.set_replace(true);
    let mut map = MapDocument::demo();
    map.model_mut().clear_vehicles();
    let building = map
        .add_building(Building::rectangle([0.; 2], [10.; 2]))
        .unwrap();
    let entrance = CellRef {
        street: 0,
        lane: 0,
        index: 1,
    };
    let mut parking = ParkingConfig::new(
        2,
        vec![ParkingPair {
            entrance,
            exit: CellRef {
                index: 5,
                ..entrance
            },
        }],
    );
    parking.entry_probabilities = [1.; 24];
    parking.exit_probabilities = [0.; 24];
    map.configure_parking(building, Some(parking)).unwrap();
    map.model_mut().toggle_vehicle(entrance);
    let mut workspace = MapSession::new(map);
    let mut scene = TrafficScene::from_document(workspace.document());
    scene.set_generation_override(Some(0.)).unwrap();
    let mut call = |ticks: usize, args: Option<serde_json::Value>| {
        for _ in 0..ticks {
            scene.tick();
        }
        std::thread::scope(|scope| {
            let task = scope.spawn(|| match args {
                Some(input) => replace(&mut client, input),
                None => client.tool("map_snapshot"),
            });
            while !task.is_finished() {
                if let Some(capture) = listener.next_request().and_then(|request| {
                    request.apply(|map| {
                        scene = TrafficScene::from_document(&map);
                        workspace.replace(true, map, &mut ())
                    })
                }) {
                    capture.finish(
                        workspace.id(),
                        workspace.revision(),
                        scene.document(),
                        ca_app::desktop_mcp::Simulation {
                            tick: scene.metrics().history().len() as u64,
                            history: scene.metrics().history(),
                            ..Default::default()
                        },
                    );
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            task.join().unwrap()["structuredContent"].clone()
        })
    };
    let initial = call(0, None);
    assert_eq!(initial["vehicles"][0]["cell"], 1);
    let live = call(65, None);
    assert_eq!(live["mapSession"], initial["mapSession"]);
    assert_eq!(live["revision"], initial["revision"]);
    assert_eq!(live["tick"], 65);
    assert_eq!(live["vehicles"], json!([]));
    assert_eq!(live["parking"][0]["occupied"], 1);
    assert_eq!(live["metricHistory"].as_array().unwrap().len(), 65);
    assert_eq!(live["metricHistory"][0]["elapsedSeconds"], 2);
    assert_eq!(live["metricHistory"][64]["elapsedSeconds"], 130);
    assert_eq!(
        call(0, Some(json!({"source":"import","mapJson":"{}"})))["code"],
        "invalid_map"
    );
    assert_eq!(call(0, None), live);
    assert_eq!(
        call(
            0,
            Some(
                json!({"source":"import","mapJson":include_str!("../../ca-core/tests/fixtures/map-v1.json")})
            )
        )["saved"],
        false
    );
    let imported = call(0, None);
    assert_ne!(imported["mapSession"], live["mapSession"]);
    assert_eq!(imported["name"], "Compatibility");
    assert_eq!(imported["tick"], 0);
    assert_eq!(imported["metricHistory"], json!([]));
    assert_eq!(imported["parking"], json!([]));
    assert_eq!(call(0, Some(blank))["saved"], false);
    let empty = call(0, None);
    assert_ne!(empty["mapSession"], imported["mapSession"]);
    assert_eq!(empty["streets"], json!([]));
}

#[test]
fn grants_follow_the_session_and_observe_only_accepted_desktop_edits() {
    let listener = Listener::start(0);
    let mut workspace = MapSession::<()>::new(MapDocument::empty());
    let mut client = Client::connect(&listener.url(), "Editor test");
    let grant = grant_client(&listener, "Editor test");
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
            if let Some(capture) = listener
                .next_request()
                .and_then(|r| r.apply(|_| panic!("unexpected replacement")))
            {
                capture.finish(
                    workspace.id(),
                    workspace.revision(),
                    workspace.document(),
                    Default::default(),
                );
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let response = call.join().unwrap();
        assert_ne!(response["isError"], true, "{response}");
        response["structuredContent"].clone()
    })
}
