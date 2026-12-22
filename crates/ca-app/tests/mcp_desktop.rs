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
            "workspace_replace",
            "network_edit",
            "simulation_step",
            "map_capture",
            "map_presentation",
            "simulation_control",
            "scenario_capture",
            "scenario_import",
            "scenario_list",
            "scenario_load",
            "scenario_save",
            "scenario_update",
            "scenario_delete",
            "experiment_start",
            "experiment_batch_start",
            "experiment_continue",
            "experiment_status",
            "experiment_cancel",
            "experiment_result"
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
        json!({"backend": "desktop", "sessionNumber": 1, "mapReadGranted": false,"replaceGranted":false,"networkEditGranted":false,"executionGranted":false,"scenarioWriteGranted":false,"renderingAvailable":true})
    );
    let denied = client.tool("map_snapshot");
    assert_eq!(denied["isError"], true);
    assert_eq!(denied["structuredContent"]["code"], "access_denied");
    assert_eq!(
        client.tool("map_capture")["structuredContent"]["code"],
        "access_denied"
    );
    assert_eq!(
        client.tool("map_presentation")["structuredContent"]["code"],
        "access_denied"
    );
}

#[test]
fn presentation_edits_are_conditional_and_headless_keeps_document_settings() {
    let (mut child, mut client) = headless();
    let mut map = client.tool("map_snapshot")["structuredContent"].clone();
    let change = |client: &mut Client, map: &serde_json::Value, change| {
        client.request("tools/call",json!({
        "name":"map_presentation","arguments":{"mapSession":map["mapSession"],"revision":map["revision"],"change":change}
    }))["structuredContent"].clone()
    };
    let bg = json!({"type":"background","color":"#123456"});
    assert_eq!(change(&mut client, &map, bg.clone())["status"], "applied");
    assert_eq!(change(&mut client, &map, bg)["code"], "state_changed");
    map = client.tool("map_snapshot")["structuredContent"].clone();
    assert_eq!(map["background"]["color"], "#123456");
    assert_eq!(
        change(
            &mut client,
            &map,
            json!({"type":"camera","center":[0,0],"width":10})
        )["code"],
        "rendering_required"
    );
    let mut reference = json!({"type":"reference","x":1,"y":2,"width":5,"height":4,"opacity":0.5,"dataUrl":"invalid"});
    assert_eq!(
        change(&mut client, &map, reference.clone())["code"],
        "invalid_input"
    );
    reference["dataUrl"] = json!(
        "data:image/svg+xml,%3Csvg%20xmlns='http://www.w3.org/2000/svg'%20width='2'%20height='2'%3E%3Crect%20width='2'%20height='2'%20fill='red'/%3E%3C/svg%3E"
    );
    assert_eq!(change(&mut client, &map, reference)["status"], "applied");
    map = client.tool("map_snapshot")["structuredContent"].clone();
    assert_eq!(map["referenceImage"]["opacity"], 0.5);
    assert_eq!(
        change(&mut client, &map, json!({"type":"removeReference"}))["status"],
        "applied"
    );
    assert!(client.tool("map_snapshot")["structuredContent"]["referenceImage"].is_null());
    drop(child.stdin.take());
    assert!(child.wait().unwrap().success());
}

fn headless() -> (std::process::Child, Client) {
    launch_headless(&[])
}

fn launch_headless(options: &[&str]) -> (std::process::Child, Client) {
    launch_in(options, None)
}

fn launch_in(options: &[&str], data: Option<&std::path::Path>) -> (std::process::Child, Client) {
    use std::{
        io::{BufRead, BufReader},
        process::{Command, Stdio},
    };
    let mut command = Command::new(env!("CARGO_BIN_EXE_ca-app"));
    if let Some(data) = data {
        command
            .env("XDG_DATA_HOME", data)
            .env("HOME", data)
            .env("LOCALAPPDATA", data);
    }
    let mut child = command
        .arg("--headless")
        .args(options)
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
    (child, Client::connect(url.trim(), "Research"))
}

#[test]
fn windowless_projects_share_contracts_but_never_target_the_desktop() {
    let listener = Listener::start(0);
    let mut desktop = Client::connect(&listener.url(), "Visible");
    grant_client(&listener, "Visible").set_map_read(true);
    let workspace = MapSession::<()>::new(MapDocument::empty());
    let before = snapshot(&listener, &workspace, &mut desktop);
    let (mut child, mut client) = headless();
    assert_eq!(
        client.tool("backend_capabilities")["structuredContent"]["renderingAvailable"],
        false
    );
    assert_eq!(
        client.tool("map_capture")["structuredContent"]["code"],
        "rendering_required"
    );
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
    assert_eq!(
        map["connections"][0],
        json!({"type":"linear","mapping":{
            "sourceStreet":0,"sourceLane":0,"sourceCell":-1,
            "destinationStreet":1,"destinationLane":0,"destinationCell":0
        }})
    );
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

fn network(client: &mut Client) -> serde_json::Value {
    let mut project: serde_json::Value =
        serde_json::from_str(include_str!("../../ca-core/tests/fixtures/map-v1.json")).unwrap();
    project["conexiones"] = json!([]);
    project["configuracionTiempo"] =
        json!({"diaActual":6,"horaActual":23,"minutoActual":59,"segundoActual":58});
    let result = client.request(
        "tools/call",
        json!({"name":"project_import","arguments":{"mapJson":project.to_string()}}),
    );
    assert_eq!(result["structuredContent"]["saved"], false, "{result}");
    client.tool("map_snapshot")["structuredContent"].clone()
}

fn call_tool(client: &mut Client, name: &str, args: serde_json::Value) -> serde_json::Value {
    client.request("tools/call", json!({"name":name,"arguments":args}))["structuredContent"].clone()
}

struct Visible {
    listener: Listener,
    client: Client,
    workspace: MapSession<()>,
    scene: ca_gpu::TrafficScene,
    runs: ca_app::desktop_mcp::ExperimentRuns,
}

impl Visible {
    fn new(workspace: MapSession<()>) -> Self {
        let listener = Listener::start(0);
        let client = Client::connect(&listener.url(), "Research");
        let grant = grant_client(&listener, "Research");
        grant.set_map_read(true);
        grant.set_execution(true);
        let scene = ca_gpu::TrafficScene::from_document(workspace.document());
        Self {
            listener,
            client,
            workspace,
            scene,
            runs: Default::default(),
        }
    }

    fn tick(&mut self) {
        self.scene.tick();
        self.runs.sample(self.scene.document());
    }

    fn call(&mut self, name: &str, mut input: serde_json::Value) -> serde_json::Value {
        if matches!(name, "experiment_start" | "experiment_continue") {
            let map = snapshot(&self.listener, &self.workspace, &mut self.client);
            input["mapSession"] = map["mapSession"].clone();
            input["revision"] = map["revision"].clone();
        }
        self.client.with_owner(
            &self.listener,
            |c| call_tool(c, name, input),
            |r| {
                self.runs.handle(
                    r.experiment(&self.workspace, false).unwrap(),
                    &mut self.scene,
                );
            },
        )
    }
}

#[test]
fn visible_experiment_starts_from_unsaved_traffic_settings() {
    let mut workspace = MapSession::new(
        MapDocument::parse(include_str!("../../ca-core/tests/fixtures/map-v1.json")).unwrap(),
    );
    workspace.set_generation_override(Some(0.));
    let mut desktop = Visible::new(workspace);
    desktop.tick();
    let start = desktop.call(
        "experiment_start",
        json!({"seed":0,"ticks":2,"metricStreets":[0],"initial":{"clock":[6,23,59,58],"fillProbability":0.0}}),
    );
    let id = json!({"jobId":start["jobId"]});
    desktop.tick();
    assert_eq!(
        desktop.call("experiment_status", id.clone())["actualTicks"],
        1
    );
    desktop.tick();
    let result = desktop.call("experiment_result", id);
    assert_eq!(result["status"], "completed");
    assert_eq!(result["modified"], false);
    assert_eq!(result["measurements"][1]["clock"], json!([0, 0, 0, 2]));
    assert_eq!(result["vehicles"], json!([]));
    assert_eq!(desktop.scene.metrics().history().len(), 2);
}

#[test]
fn visible_continuation_uses_the_next_generation_draw() {
    let mut document=MapDocument::parse_seeded(r#"{"calles":[{"nombre":"A","tamano":10,"tipo":"generador","probabilidadGeneracion":0.5}]}"#,42).unwrap();
    let mut time = document.time().clone();
    time.enabled = false;
    document.set_time(time);
    let mut desktop = Visible::new(MapSession::new(document));
    // SplitMix64 seed 42: 0.742 misses, 0.160 generates, 0.279 selects state 2.
    desktop.tick();
    assert_eq!(desktop.scene.population(), 0);
    let start = desktop.call(
        "experiment_continue",
        json!({"metricStreets":[0],"ticks":1}),
    );
    desktop.tick();
    let result = desktop.call("experiment_result", json!({"jobId":start["jobId"]}));
    assert_eq!(
        result["vehicles"],
        json!([{"street":0,"lane":0,"cell":1,"state":2}])
    );
    assert_eq!(result["modified"], false);
}

#[test]
fn visible_continuation_includes_temporary_accidents_in_the_baseline() {
    let mut document =
        MapDocument::parse(r#"{"calles":[{"nombre":"A","tamano":10,"tipo":"conexion"}]}"#).unwrap();
    document
        .model_mut()
        .toggle_vehicle(ca_core::cell_index::CellRef {
            street: 0,
            lane: 0,
            index: 0,
        });
    document
        .model_mut()
        .set_accidents(ca_core::accidents::AccidentSettings::new(true, 1., 10).unwrap());
    let mut desktop = Visible::new(MapSession::new(document));
    desktop.tick();
    let start = desktop.call(
        "experiment_continue",
        json!({"metricStreets":[0],"ticks":1}),
    );
    desktop.tick();
    let result = desktop.call("experiment_result", json!({"jobId":start["jobId"]}));
    assert_eq!(
        result["initialAccidents"],
        json!([{"street":0,"lane":0,"cell":1,"remainingTicks":5}])
    );
    assert_eq!(result["modified"], false);
}

#[test]
fn visible_continuation_preserves_history_and_records_interventions() {
    let mut document =
        MapDocument::parse(include_str!("../../ca-core/tests/fixtures/map-v1.json")).unwrap();
    document
        .model_mut()
        .set_generation_override(Some(0.))
        .unwrap();
    document.reset_scenario_time(ca_core::virtual_time::Clock::new(1, 8, 0, 0).unwrap());
    document
        .model_mut()
        .toggle_vehicle(ca_core::cell_index::CellRef {
            street: 0,
            lane: 0,
            index: 0,
        });
    let mut desktop = Visible::new(MapSession::new(document));
    desktop.tick();
    let start = desktop.call(
        "experiment_continue",
        json!({"ticks":2,"metricStreets":[0]}),
    );
    desktop.tick();
    desktop.scene.set_rain(true, 0.).unwrap();
    desktop.runs.intervene(
        ca_app::desktop_mcp::Origin::Human,
        "rain",
        json!({"active":true,"probability":0.0}),
    );
    desktop.tick();
    desktop.tick();
    let result = desktop.call("experiment_result", json!({"jobId":start["jobId"]}));
    assert_eq!(result["startTick"], 1);
    assert_eq!(result["initialVehicles"][0]["cell"], 1);
    assert_eq!(result["vehicles"][0]["cell"], 3);
    assert_eq!(result["measurements"][1]["clock"], json!([1, 8, 0, 6]));
    assert_eq!(desktop.scene.metrics().history().len(), 4);
    assert_eq!(result["rainActive"], false);
    assert_eq!(result["modified"], true);
    assert_eq!(
        result["interventions"],
        json!([{"tick":1,"origin":"human","kind":"rain","details":{"active":true,"probability":0.0}}])
    );
}

#[test]
fn seeded_experiment_rebuilds_traffic_clock_and_metrics_after_random_use() {
    let (mut child, mut client) = headless();
    let map = network(&mut client);
    assert_eq!(
        edit(
            &mut client,
            &map,
            json!({"type":"generationOverride","probability":0.0})
        )["status"],
        "applied"
    );
    for ticks in [1, 2, 2] {
        let map = client.tool("map_snapshot")["structuredContent"].clone();
        let map = apply_control(
            &mut client,
            &map,
            json!({"type":"randomFill","probability":0.7}),
        );
        assert_eq!(
            call_tool(
                &mut client,
                "simulation_step",
                json!({"mapSession":map["mapSession"],"ticks":3})
            )["status"],
            "applied"
        );
        let before = client.tool("map_snapshot")["structuredContent"].clone();
        let input = json!({"mapSession":before["mapSession"],"revision":before["revision"],
            "seed":0,"ticks":ticks,"metricStreets":[0],"initial":{"clock":[6,23,59,58],"fillProbability":0.05}});
        let start = call_tool(&mut client, "experiment_start", input.clone());
        assert!(start["jobId"].is_string(), "{start}");
        let id = json!({"jobId":start["jobId"]});
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            let progress = call_tool(&mut client, "experiment_status", id.clone());
            if progress["status"] != "running" {
                assert_eq!(progress["status"], "completed", "{progress}");
                break;
            }
            assert!(std::time::Instant::now() < deadline);
        }
        let result = call_tool(&mut client, "experiment_result", id);
        assert_eq!(result["request"], input);
        assert_eq!(result["generationOverride"], 0.0);
        assert_eq!(result["actualTicks"], ticks);
        assert_eq!(result["simulatedSeconds"], ticks * 2);
        assert_eq!(result["complete"], true);
        assert_eq!(result["units"]["density"], "%");
        // SplitMix64 seed 0: only draw 2 passes 5%; draw 3 selects state 6.
        assert_eq!(
            result["vehicles"],
            json!([{"street":0,"lane":0,"cell":2+ticks,"state":6}])
        );
        let samples = result["measurements"].as_array().unwrap();
        assert_eq!(samples.len(), ticks as usize);
        assert_eq!(
            samples[0],
            json!({"clock":[0,0,0,0],"elapsedSeconds":2,"population":1,
            "density":8.33,"netChange":0.0,"speed":100.0,"throughput":0.83,"entropy":0.0})
        );
        if ticks == 2 {
            assert_eq!(samples[1]["clock"], json!([0, 0, 0, 2]));
            assert_eq!(samples[1]["density"], 8.33);
        }
        assert_eq!(client.tool("map_snapshot")["structuredContent"], before);
    }
    assert!(child.wait().unwrap().success());
}

fn clear_scenario(client: &mut Client, map: &serde_json::Value) -> serde_json::Value {
    scenario(
        client,
        "scenario_capture",
        map,
        json!({"name":"Clear","id":"clear"}),
    )
}

#[test]
fn batch_compares_explicit_runs_from_one_seeded_baseline() {
    let (mut child, mut client) = headless();
    let map = network(&mut client);
    assert_eq!(
        edit(
            &mut client,
            &map,
            json!({"type":"generationOverride","probability":0.0})
        )["status"],
        "applied"
    );
    let map = client.tool("map_snapshot")["structuredContent"].clone();
    let clear = clear_scenario(&mut client, &map);
    let map = apply_control(
        &mut client,
        &map,
        json!({"type":"disrupt","street":0,"lane":0,"cell":4,"kind":"flood"}),
    );
    let flood = scenario(
        &mut client,
        "scenario_capture",
        &map,
        json!({"name":"Flood","id":"flood"}),
    );
    let input = json!({"mapSession":map["mapSession"],"revision":map["revision"],
        "metricStreets":[0],"initial":{"clock":[6,23,59,58],"fillProbability":0.05},
        "runs":[{"seed":0,"scenarioJson":clear["scenarioJson"],"ticks":1},
                {"seed":0,"scenarioJson":flood["scenarioJson"],"ticks":1},
                {"seed":7,"scenarioJson":clear["scenarioJson"],"ticks":2},
                {"seed":0,"scenarioJson":clear["scenarioJson"],"ticks":1}]});
    let start = call_tool(&mut client, "experiment_batch_start", input);
    assert_eq!(start["batch"]["totalRuns"], 4, "{start}");
    let id = json!({"jobId":start["jobId"]});
    let done = batch_progress(&mut client, &id, 4);
    assert_eq!(done["status"], "completed", "{done}");
    assert_eq!(done["batch"]["completedRuns"], 4);
    for (index, seed) in [0, 0, 7, 0].into_iter().enumerate() {
        let result = call_tool(
            &mut client,
            "experiment_result",
            json!({"jobId":id["jobId"],"runIndex":index}),
        );
        assert_eq!(result["status"], "completed");
        assert_eq!(result["request"]["seed"], seed);
        assert_eq!(result["units"]["speed"], "%");
        assert_eq!(result["simulatedSeconds"], if index == 2 { 4 } else { 2 });
        if seed == 0 {
            assert_eq!(result["vehicles"][0]["cell"], 3);
            assert_eq!(result["measurements"].as_array().unwrap().len(), 1);
            assert_eq!(result["measurements"][0]["clock"], json!([0, 0, 0, 0]));
            assert_eq!(
                result["measurements"][0]["speed"],
                if index == 1 { 0.0 } else { 100.0 }
            );
            assert_eq!(
                result["speedDeltaPercentagePoints"],
                if index == 1 { -100.0 } else { 0.0 }
            );
        } else {
            // Seed 7: draw 1 is 0.0168, draw 2 selects state 6.
            assert_eq!(result["initialVehicles"][0]["cell"], 1);
            assert_eq!(
                result["vehicles"][0],
                json!({"street":0,"lane":0,"cell":3,"state":6})
            );
        }
    }
    assert_eq!(client.tool("map_snapshot")["structuredContent"], map);
    stop_headless(&mut child);
}

fn batch_progress(
    client: &mut Client,
    id: &serde_json::Value,
    completed: u64,
) -> serde_json::Value {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let p = call_tool(client, "experiment_status", id.clone());
        if p["status"] != "running"
            || p["batch"]["completedRuns"] == completed && p["actualTicks"].as_u64().unwrap() > 0
        {
            return p;
        }
        assert!(Instant::now() < deadline);
    }
}

#[test]
fn batch_retains_results_after_later_cancellation_or_resource_failure() {
    let (mut child, mut client) = headless();
    let map = network(&mut client);
    let clear = clear_scenario(&mut client, &map);
    for (ticks, status) in [(5_000_000, "cancelled"), (u64::MAX / 2, "failed")] {
        let start = call_tool(
            &mut client,
            "experiment_batch_start",
            json!({
                "mapSession":map["mapSession"],"revision":map["revision"],"metricStreets":[0],
                "initial":{"clock":[1,0,0,0],"fillProbability":0},
                "runs":[{"seed":0,"scenarioJson":clear["scenarioJson"],"ticks":2},
                        {"seed":1,"scenarioJson":clear["scenarioJson"],"ticks":ticks},
                        {"seed":2,"scenarioJson":clear["scenarioJson"],"ticks":1}]
            }),
        );
        let id = json!({"jobId":start["jobId"]});
        let progress = batch_progress(&mut client, &id, 1);
        assert_eq!(progress["batch"]["runIndex"], 1, "{progress}");
        assert_eq!(progress["requestedTicks"], ticks);
        let stopped = if status == "cancelled" {
            assert_eq!(progress["status"], "running");
            assert!(progress["actualTicks"].as_u64().unwrap() > 0);
            call_tool(&mut client, "experiment_cancel", id.clone())
        } else {
            assert_eq!(progress["actualTicks"], 0);
            assert_eq!(progress["errorCode"], "resource_exhausted");
            progress
        };
        assert_eq!(stopped["status"], status);
        assert_eq!(stopped["batch"]["completedRuns"], 1);
        let mut result = |index| {
            call_tool(
                &mut client,
                "experiment_result",
                json!({"jobId":id["jobId"],"runIndex":index}),
            )
        };
        let first = result(0);
        assert_eq!(first["status"], "completed");
        assert_eq!(first["measurements"][1]["elapsedSeconds"], 4);
        assert_eq!(result(1)["status"], status);
        assert_eq!(result(2)["code"], "invalid_input");
    }
    stop_headless(&mut child);
}

#[test]
fn batch_checks_user_limits_before_replacing_results() {
    let (mut child, mut client) = headless();
    let map = network(&mut client);
    let clear = clear_scenario(&mut client, &map);
    let mut input = json!({
        "mapSession":map["mapSession"],"revision":map["revision"],"metricStreets":[0],
        "initial":{"clock":[1,0,0,0],"fillProbability":0},
        "runs":[{"seed":0,"scenarioJson":clear["scenarioJson"],"ticks":2},
                {"seed":1,"scenarioJson":clear["scenarioJson"],"ticks":3}],
        "limits":{"maxRuns":2,"maxTotalTicks":5}
    });
    let start = call_tool(&mut client, "experiment_batch_start", input.clone());
    assert!(start["jobId"].is_string(), "{start}");
    let id = json!({"jobId":start["jobId"]});
    assert_eq!(batch_progress(&mut client, &id, 2)["status"], "completed");
    for limits in [json!({"maxRuns":1}), json!({"maxTotalTicks":4})] {
        input["limits"] = limits;
        assert_eq!(
            call_tool(&mut client, "experiment_batch_start", input.clone())["code"],
            "limit_exceeded"
        );
    }
    input["limits"] = json!({"maxTotalTicks":u64::MAX});
    for run in input["runs"].as_array_mut().unwrap() {
        run["ticks"] = json!(u64::MAX / 2);
    }
    let extra = input["runs"][0].clone();
    input["runs"].as_array_mut().unwrap().push(extra);
    assert_eq!(
        call_tool(&mut client, "experiment_batch_start", input)["code"],
        "limit_exceeded"
    );
    assert_eq!(
        call_tool(&mut client, "experiment_status", id)["batch"]["completedRuns"],
        2
    );
    stop_headless(&mut child);
}

#[test]
fn seeded_experiment_reports_impossible_history_capacity_without_advancing() {
    let (mut child, mut client) = headless();
    let map = network(&mut client);
    // Two seconds per tick fits u64, but the samples cannot fit in a Vec.
    let input = json!({"mapSession":map["mapSession"],"revision":map["revision"],
        "seed":7,"ticks":u64::MAX/2,"metricStreets":[0],"initial":{"clock":[1,0,0,0],"fillProbability":0}});
    let start = call_tool(&mut client, "experiment_start", input);
    assert_eq!(start["status"], "failed");
    let result = call_tool(
        &mut client,
        "experiment_result",
        json!({"jobId":start["jobId"]}),
    );
    assert_eq!(result["actualTicks"], 0);
    assert_eq!(result["simulatedSeconds"], 0);
    assert_eq!(result["complete"], false);
    assert!(result["error"].is_string());
    assert_eq!(result["measurements"], json!([]));
    assert!(child.wait().unwrap().success());
}

#[test]
fn seeded_experiment_keeps_duplicate_names_distinct_and_closes_large_streams() {
    use std::io::Read;
    let (mut child, mut client) = headless();
    let mut project: serde_json::Value =
        serde_json::from_str(include_str!("../../ca-core/tests/fixtures/map-v1.json")).unwrap();
    project["calles"][1]["nombre"] = json!("Entrada");
    project["conexiones"] = json!([]);
    // The structured result and text copy exceed the loopback socket buffers.
    project["notes"] = json!("x".repeat(6 * 1024 * 1024));
    assert_eq!(
        call_tool(
            &mut client,
            "project_import",
            json!({"mapJson":project.to_string()})
        )["saved"],
        false
    );
    let map = client.tool("map_snapshot")["structuredContent"].clone();
    let map = apply_control(
        &mut client,
        &map,
        json!({"type":"disrupt","street":1,"lane":0,"cell":3,"kind":"flood"}),
    );
    let input = json!({"mapSession":map["mapSession"],"revision":map["revision"],
        "seed":2,"ticks":1,"metricStreets":[1],"initial":{"clock":[1,0,0,0],"fillProbability":1}});
    let start = call_tool(&mut client, "experiment_start", input);
    assert!(start["jobId"].is_string(), "{start}");
    let id = json!({"jobId":start["jobId"]});
    for close in [true, false] {
        let mut response = client.unread_tool("experiment_result", id.clone());
        let mut chunk = [0; 65536];
        response
            .body_mut()
            .as_reader()
            .read_exact(&mut chunk)
            .unwrap();
        if !close {
            stop_headless(&mut child);
        }
    }
}

#[test]
fn seeded_experiment_survives_disconnect_and_retains_cancelled_samples() {
    let (mut child, mut client) = headless();
    let map = network(&mut client);
    let map = apply_control(
        &mut client,
        &map,
        json!({"type":"disrupt","street":0,"lane":0,"cell":3,"kind":"flood"}),
    );
    let input = json!({"mapSession":map["mapSession"],"revision":map["revision"],
        "seed":42,"ticks":5000000,"metricStreets":[1],"initial":{"clock":[1,0,0,0],"fillProbability":0}});
    let start = call_tool(&mut client, "experiment_start", input.clone());
    let id = json!({"jobId":start["jobId"]});
    client.disconnect();
    let mut client = client.reconnect();
    let progress = call_tool(&mut client, "experiment_status", id.clone());
    assert_eq!(progress["status"], "running", "{progress}");
    assert!(progress["actualTicks"].as_u64().unwrap() > 0);
    assert_eq!(
        call_tool(&mut client, "experiment_start", input.clone())["code"],
        "busy"
    );
    let cancelled = call_tool(&mut client, "experiment_cancel", id.clone());
    assert_eq!(cancelled["status"], "cancelled");
    let ticks = cancelled["actualTicks"].as_u64().unwrap();
    assert!((1..5000000).contains(&ticks));
    assert_eq!(cancelled["simulatedSeconds"], ticks * 2);
    let result = call_tool(&mut client, "experiment_result", id.clone());
    assert_eq!(result["complete"], false);
    assert_eq!(result["status"], "cancelled");
    assert_eq!(result["actualTicks"], ticks);
    assert_eq!(result["measurements"][0]["population"], 0);
    let scenario: serde_json::Value =
        serde_json::from_str(result["scenarioJson"].as_str().unwrap()).unwrap();
    assert_eq!(scenario["celdasBloqueadas"][0]["indice"], 3);
    let last = call_tool(
        &mut client,
        "experiment_result",
        json!({"jobId":id["jobId"],"offset":ticks-1}),
    );
    assert_eq!(last["measurements"][0]["elapsedSeconds"], ticks * 2);
    assert!(last["nextOffset"].is_null());
    let unread = client.unread_tool("experiment_result", id);
    assert_eq!(unread.status(), 200);
    assert_eq!(
        call_tool(&mut client, "experiment_start", input)["status"],
        "running"
    );
    stop_headless(&mut child);
    drop(unread);
}

fn stop_headless(child: &mut std::process::Child) {
    drop(child.stdin.take());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success());
            break;
        }
        if std::time::Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("Shutdown blocked with an unread result");
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

fn scenario(
    client: &mut Client,
    name: &str,
    map: &serde_json::Value,
    mut args: serde_json::Value,
) -> serde_json::Value {
    args["mapSession"] = map["mapSession"].clone();
    args["revision"] = map["revision"].clone();
    call_tool(client, name, args)
}

#[test]
fn scenario_import_replaces_marks_only_after_validation() {
    let (mut child, mut client) = headless();
    let map = network(&mut client);
    let map = apply_control(
        &mut client,
        &map,
        json!({"type":"disrupt","street":0,"lane":1,"cell":3,"kind":"flood"}),
    );
    let captured = scenario(
        &mut client,
        "scenario_capture",
        &map,
        json!({"name":"Storm","id":"storm"}),
    );
    let mut data: serde_json::Value =
        serde_json::from_str(captured["scenarioJson"].as_str().unwrap()).unwrap();
    assert_eq!(captured["mapSession"], map["mapSession"]);
    assert_eq!(captured["revision"], map["revision"]);
    assert_eq!(captured["tick"], 0);
    assert_eq!(data["celdasBloqueadas"][0]["indice"], 3);
    data["celdasBloqueadas"][0]["indice"] = json!(2);
    let import = |client: &mut Client, map, data: &serde_json::Value| {
        scenario(
            client,
            "scenario_import",
            map,
            json!({"scenarioJson":data.to_string()}),
        )
    };
    assert_eq!(import(&mut client, &map, &data)["status"], "applied");
    assert_eq!(import(&mut client, &map, &data)["code"], "state_changed");
    let after = client.tool("map_snapshot")["structuredContent"].clone();
    assert_eq!(
        after["disruptions"],
        json!([{"street":0,"lane":1,"cell":2,"kind":"flood"}])
    );
    data["celdasBloqueadas"][0]["indice"] = json!(9999);
    assert_eq!(import(&mut client, &after, &data)["code"], "invalid_input");
    assert_eq!(client.tool("map_snapshot")["structuredContent"], after);
    assert!(child.wait().unwrap().success());
}

#[test]
fn desktop_scenario_write_grant_can_be_revoked_before_capture() {
    let listener = Listener::start(0);
    let mut client = Client::connect(&listener.url(), "Research");
    let grant = grant_client(&listener, "Research");
    grant.set_map_read(true);
    grant.set_execution(true);
    let session = MapSession::<()>::new(MapDocument::empty());
    let map = snapshot(&listener, &session, &mut client);
    let save = |client: &mut Client| {
        scenario(
            client,
            "scenario_save",
            &map,
            json!({"name":"Storm","id":"storm"}),
        )
    };
    assert_eq!(save(&mut client)["code"], "access_denied");
    grant.set_scenario_write(true);
    assert_eq!(
        client.tool("backend_capabilities")["structuredContent"]["scenarioWriteGranted"],
        true
    );
    let result = client.with_owner(&listener, save, |request| {
        grant.set_scenario_write(false);
        request.scenario(&session, false);
    });
    assert_eq!(result["code"], "access_denied");
    assert_eq!(snapshot(&listener, &session, &mut client), map);
}

#[test]
fn scenario_library_requires_explicit_permitted_writes_across_restarts() {
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    std::fs::create_dir(&dir).unwrap();
    let start = || launch_in(&["--allow-scenario-writes"], Some(&dir));
    let list =
        |client: &mut Client| client.tool("scenario_list")["structuredContent"]["entries"].clone();
    let delete = |client: &mut Client| {
        client.request(
            "tools/call",
            json!({"name":"scenario_delete","arguments":{"id":"storm"}}),
        )["structuredContent"]
            .clone()
    };
    let entry = json!({"name":"Storm","id":"storm"});
    let (mut child, mut client) = start();
    let map = network(&mut client);
    let map = apply_control(
        &mut client,
        &map,
        json!({"type":"disrupt","street":0,"lane":1,"cell":3,"kind":"cone"}),
    );
    let captured = scenario(&mut client, "scenario_capture", &map, entry.clone());
    let import = json!({"scenarioJson":captured["scenarioJson"]});
    assert_eq!(list(&mut client), json!([]));
    assert_eq!(
        scenario(&mut client, "scenario_import", &map, import.clone())["status"],
        "applied"
    );
    assert_eq!(list(&mut client), json!([]));
    let map = client.tool("map_snapshot")["structuredContent"].clone();
    assert_eq!(
        scenario(&mut client, "scenario_update", &map, entry.clone())["code"],
        "not_found"
    );
    assert_eq!(
        scenario(&mut client, "scenario_save", &map, entry.clone())["status"],
        "applied"
    );
    assert_eq!(
        scenario(&mut client, "scenario_save", &map, entry.clone())["code"],
        "already_exists"
    );
    assert!(child.wait().unwrap().success());

    let (mut child, mut client) = launch_in(&[], Some(&dir));
    let map = network(&mut client);
    assert_eq!(list(&mut client), json!([entry]));
    for tool in ["scenario_save", "scenario_update"] {
        assert_eq!(
            scenario(&mut client, tool, &map, entry.clone())["code"],
            "access_denied"
        );
    }
    assert_eq!(delete(&mut client)["code"], "access_denied");
    assert_eq!(
        scenario(&mut client, "scenario_load", &map, json!({"id":"storm"}))["status"],
        "applied"
    );
    let map = client.tool("map_snapshot")["structuredContent"].clone();
    assert_eq!(
        map["disruptions"],
        json!([{"street":0,"lane":1,"cell":3,"kind":"cone"}])
    );
    assert!(child.wait().unwrap().success());

    let (mut child, mut client) = start();
    let map = network(&mut client);
    assert_eq!(
        scenario(
            &mut client,
            "scenario_update",
            &map,
            json!({"name":"Dry","id":"storm"})
        )["status"],
        "applied"
    );
    assert_eq!(
        scenario(&mut client, "scenario_import", &map, import)["status"],
        "applied"
    );
    let map = client.tool("map_snapshot")["structuredContent"].clone();
    assert_eq!(map["disruptions"][0]["kind"], "cone");
    assert!(child.wait().unwrap().success());

    let (mut child, mut client) = start();
    let map = network(&mut client);
    assert_eq!(list(&mut client), json!([{"id":"storm","name":"Dry"}]));
    assert_eq!(
        scenario(&mut client, "scenario_load", &map, json!({"id":"storm"}))["status"],
        "applied"
    );
    assert_eq!(
        client.tool("map_snapshot")["structuredContent"]["disruptions"],
        json!([])
    );
    assert_eq!(delete(&mut client)["status"], "applied");
    assert!(child.wait().unwrap().success());
    let (mut child, mut client) = start();
    assert_eq!(list(&mut client), json!([]));
    assert!(child.wait().unwrap().success());
    std::fs::remove_dir_all(dir).unwrap();
}

fn control(
    client: &mut Client,
    map: &serde_json::Value,
    change: serde_json::Value,
) -> serde_json::Value {
    client.request(
        "tools/call",
        json!({"name":"simulation_control","arguments":{
            "mapSession":map["mapSession"],"revision":map["revision"],"change":change
        }}),
    )["structuredContent"]
        .clone()
}

#[test]
fn controlled_time_and_playback() {
    let (mut child, mut client) = headless();
    let mut map = network(&mut client);
    map = apply_control(&mut client, &map, json!({"type":"speed","rate":30}));
    map = apply_control(&mut client, &map, json!({"type":"resume"}));
    assert_eq!(map["playing"], true);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while map["tick"] == 0 {
        assert!(
            std::time::Instant::now() < deadline,
            "resume did not start traffic"
        );
        map = client.tool("map_snapshot")["structuredContent"].clone();
    }
    let running = client.request(
        "tools/call",
        json!({"name":"simulation_step","arguments":{"mapSession":map["mapSession"],"ticks":1}}),
    );
    assert_eq!(running["structuredContent"]["code"], "invalid_input");
    map = apply_control(&mut client, &map, json!({"type":"pause"}));
    assert_eq!(client.tool("map_snapshot")["structuredContent"], map);
    map = apply_control(
        &mut client,
        &map,
        json!({"type":"time","clock":[2,23,59,56]}),
    );
    assert_eq!(map["playing"], false);
    assert_eq!(map["rate"], 30.0);
    assert_eq!(map["tick"], 0);
    assert_eq!(map["metricHistory"], json!([]));
    assert_eq!(
        control(&mut client, &map, json!({"type":"time","clock":[7,0,0,0]}))["code"],
        "invalid_input"
    );
    assert_eq!(client.tool("map_snapshot")["structuredContent"], map);
    let result=client.request("tools/call",json!({"name":"simulation_step","arguments":{"mapSession":map["mapSession"],"revision":map["revision"],"ticks":3}}));
    assert_eq!(result["structuredContent"]["status"], "applied");
    let after = client.tool("map_snapshot");
    assert_eq!(after["structuredContent"]["tick"], 3);
    assert_eq!(after["structuredContent"]["clock"], json!([3, 0, 0, 2]));
    assert!(child.wait().unwrap().success());
}

fn apply_control(
    client: &mut Client,
    map: &serde_json::Value,
    change: serde_json::Value,
) -> serde_json::Value {
    let result = control(client, map, change);
    assert_eq!(result["status"], "applied", "{result}");
    client.tool("map_snapshot")["structuredContent"].clone()
}

#[test]
fn vehicles_use_physical_cells_and_reject_stale_or_occupied_targets() {
    let (mut child, mut client) = headless();
    let initial = network(&mut client);
    let insert = json!({"type":"insert","street":0,"lane":1,"cell":4});
    let map = apply_control(&mut client, &initial, insert.clone());
    assert_eq!(
        map["vehicles"],
        json!([{"street":0,"lane":1,"cell":4,"state":1}])
    );
    assert_eq!(
        control(&mut client, &initial, json!({"type":"clearVehicles"}))["code"],
        "state_changed"
    );
    for change in [
        insert,
        json!({"type":"insert","street":0,"lane":1,"cell":6}),
        json!({"type":"randomFill","probability":1.1}),
    ] {
        assert_eq!(control(&mut client, &map, change)["code"], "invalid_input");
    }
    assert_eq!(client.tool("map_snapshot")["structuredContent"], map);
    let map = apply_control(
        &mut client,
        &map,
        json!({"type":"randomFill","probability":1}),
    );
    let cars = map["vehicles"].as_array().unwrap();
    assert_eq!(cars.len(), 24);
    for (i, car) in cars.iter().enumerate() {
        assert_eq!(car["street"], i / 12);
        assert_eq!(car["lane"], i / 6 % 2);
        assert_eq!(car["cell"], i % 6);
        assert!((1..=6).contains(&car["state"].as_u64().unwrap()));
    }
    let map = apply_control(&mut client, &map, json!({"type":"clearVehicles"}));
    assert_eq!(map["vehicles"], json!([]));
    assert!(child.wait().unwrap().success());
}

#[test]
fn weather_blocks_traffic_at_physical_cells() {
    let (mut child, mut client) = headless();
    let mut map = network(&mut client);
    assert_eq!(
        edit(
            &mut client,
            &map,
            json!({"type":"generationOverride","probability":0})
        )["status"],
        "applied"
    );
    map = client.tool("map_snapshot")["structuredContent"].clone();
    let step = |client: &mut Client, map: &serde_json::Value| {
        let result=client.request("tools/call",json!({"name":"simulation_step","arguments":{"mapSession":map["mapSession"],"ticks":1}}));
        assert_eq!(result["structuredContent"]["status"], "applied");
        client.tool("map_snapshot")["structuredContent"].clone()
    };
    map = apply_control(
        &mut client,
        &map,
        json!({"type":"insert","street":0,"lane":1,"cell":4}),
    );
    map = apply_control(
        &mut client,
        &map,
        json!({"type":"disrupt","street":0,"lane":1,"cell":3,"kind":"flood"}),
    );
    assert_eq!(
        map["disruptions"],
        json!([{"street":0,"lane":1,"cell":3,"kind":"flood"}])
    );
    for change in [
        json!({"type":"disrupt","street":0,"lane":1,"cell":4,"kind":"cone"}),
        json!({"type":"removeDisruption","street":0,"lane":1,"cell":2}),
        json!({"type":"rain","active":true,"probability":-1}),
        json!({"type":"instantFlood","percent":0}),
    ] {
        assert_eq!(control(&mut client, &map, change)["code"], "invalid_input");
    }
    assert_eq!(client.tool("map_snapshot")["structuredContent"], map);
    map = step(&mut client, &map);
    assert_eq!(map["vehicles"][0]["cell"], 4);
    map = apply_control(
        &mut client,
        &map,
        json!({"type":"removeDisruption","street":0,"lane":1,"cell":3}),
    );
    map = step(&mut client, &map);
    assert_eq!(map["vehicles"][0]["cell"], 3);
    map = apply_control(
        &mut client,
        &map,
        json!({"type":"rain","active":true,"probability":1}),
    );
    assert_eq!(map["rain"], json!({"active":true,"probability":1.0}));
    map = step(&mut client, &map);
    assert_eq!(map["disruptions"][0]["kind"], "flood");
    map = apply_control(
        &mut client,
        &map,
        json!({"type":"rain","active":false,"probability":1}),
    );
    map = step(&mut client, &map);
    assert_eq!(map["disruptions"].as_array().unwrap().len(), 1);
    map = apply_control(&mut client, &map, json!({"type":"clearVehicles"}));
    map = apply_control(&mut client, &map, json!({"type":"massFlood"}));
    let floods = map["disruptions"].as_array().unwrap();
    assert_eq!(floods.len(), 12);
    for (i, flood) in floods.iter().enumerate() {
        assert_eq!(
            *flood,
            json!({"street":i/6,"lane":1,"cell":i%6,"kind":"flood"})
        );
    }
    map = apply_control(
        &mut client,
        &map,
        json!({"type":"instantFlood","percent":25}),
    );
    assert_eq!(map["disruptions"].as_array().unwrap().len(), 18);
    map = apply_control(&mut client, &map, json!({"type":"clearDisruptions"}));
    assert_eq!(map["disruptions"], json!([]));
    assert!(child.wait().unwrap().success());
}

fn edit(
    client: &mut Client,
    map: &serde_json::Value,
    change: serde_json::Value,
) -> serde_json::Value {
    client.request(
        "tools/call",
        json!({"name":"network_edit","arguments":{
            "mapSession":map["mapSession"],"revision":map["revision"],"change":change
        }}),
    )["structuredContent"]
        .clone()
}

#[test]
fn building_shapes_and_artwork_round_trip_through_mcp() {
    const PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
    let (mut child, mut client) = headless();
    let mut map = client.tool("map_snapshot")["structuredContent"].clone();
    for (mut shape, field, replacement) in [
        (
            json!({"type":"rectangle","center":[10.,20.],"size":[30.,40.]}),
            "center",
            json!([50., 60.]),
        ),
        (
            json!({"type":"polygon","vertices":[[0.,0.],[30.,0.],[0.,30.]]}),
            "vertices",
            json!([[0., 0.], [40., 0.], [0., 40.]]),
        ),
        (
            json!({"type":"image","center":[10.,20.],"size":[30.,40.],"image":"escom"}),
            "image",
            json!("cic"),
        ),
        (
            json!({"type":"image","center":[10.,20.],"size":[30.,30.],"image":PNG}),
            "size",
            json!([40., 40.]),
        ),
    ] {
        for action in ["addBuilding", "replaceBuilding"] {
            let mut change = json!({"type":action,"label":"Library","shape":shape});
            if action == "replaceBuilding" {
                change["index"] = json!(0);
                if field == "image" {
                    change["shape"]["image"] = json!("missing");
                    assert_eq!(
                        edit(&mut client, &map, change.clone())["code"],
                        "invalid_input"
                    );
                    assert_eq!(client.tool("map_snapshot")["structuredContent"], map);
                }
                shape[field] = replacement.clone();
                change["shape"] = shape.clone();
            }
            let result = edit(&mut client, &map, change);
            assert_eq!(result["status"], "applied", "{result}");
            map = client.tool("map_snapshot")["structuredContent"].clone();
            assert_eq!(map["buildings"][0]["shape"], shape);
            assert_eq!(map["buildings"][0]["label"], "Library");
        }
        assert_eq!(
            edit(
                &mut client,
                &map,
                json!({"type":"deleteBuilding","index":0})
            )["status"],
            "applied"
        );
        map = client.tool("map_snapshot")["structuredContent"].clone();
        assert_eq!(map["buildings"], json!([]));
    }
    assert!(child.wait().unwrap().success());
}

#[test]
fn imported_artwork_reports_missing_sources_and_display_rotation() {
    let (mut child, mut client) = headless();
    let project = json!({"calles":[],"edificios":[
        {"appearanceMode":"rectangle","imagen":"escom","angle":30},
        {"imagen":"unavailable"},
        {"appearanceMode":"uploaded-image"}
    ]});
    let result = client.request(
        "tools/call",
        json!({"name":"project_import","arguments":{"mapJson":project.to_string()}}),
    );
    assert_eq!(result["structuredContent"]["saved"], false, "{result}");
    let map = client.tool("map_snapshot");
    let sites = &map["structuredContent"]["buildings"];
    assert_eq!(sites[0]["shape"]["image"], "escom");
    assert_eq!(sites[0]["displayAngle"], -30.);
    assert_eq!(sites[0]["missingImage"], false);
    assert_eq!(sites[1]["missingImage"], true);
    assert_eq!(sites[2]["missingImage"], true);
    assert!(child.wait().unwrap().success());
}

#[test]
fn parking_configuration_is_separate_from_live_traffic() {
    let (mut child, mut client) = headless();
    let mut map = network(&mut client);
    let config = json!({"capacity":3,"pairs":[{
        "entrance":{"street":0,"lane":0,"cell":1},
        "exit":{"street":1,"lane":0,"cell":3}
    }],"entryProbabilities":vec![1.;24],"exitProbabilities":vec![0.;24]});
    let configure =
        |config: &serde_json::Value| json!({"type":"configureParking","index":0,"config":config});
    for change in [
        json!({"type":"addBuilding","label":"Lot","shape":{"type":"rectangle","center":[10,10],"size":[20,20]}}),
        json!({"type":"laneGeneration","street":0,"lane":1,"enabled":false}),
        json!({"type":"laneChange","street":0,"probability":0.}),
        // The default midnight demand profile suppresses generation.
        json!({"type":"profiles","enabled":false,"week":vec![[1.;24];7]}),
        json!({"type":"generationOverride","probability":1.}),
        configure(&config),
    ] {
        let result = edit(&mut client, &map, change);
        assert_eq!(result["status"], "applied", "{result}");
        map = client.tool("map_snapshot")["structuredContent"].clone();
    }
    assert_eq!(map["buildings"][0]["parking"], config);
    assert_eq!(map["parking"][0]["occupied"], 0);
    let step = |client: &mut Client, map: &serde_json::Value, ticks: u32| {
        let result=client.request("tools/call",json!({"name":"simulation_step","arguments":{"mapSession":map["mapSession"],"ticks":ticks}}));
        assert_eq!(result["structuredContent"]["status"], "applied");
        client.tool("map_snapshot")["structuredContent"].clone()
    };
    map = step(&mut client, &map, 2);
    assert_eq!(map["parking"][0]["occupied"], 2);
    assert_eq!(map["vehicles"], json!([]));
    assert_eq!(map["buildings"][0]["parking"], config);
    for (path, value) in [
        ("/capacity", json!(0)),
        ("/capacity", json!(1)),
        ("/pairs/0/entrance/cell", json!(6)),
        ("/pairs/0/exit/lane", json!(2)),
        ("/entryProbabilities/7", json!(-0.1)),
        ("/exitProbabilities/23", json!(1.1)),
    ] {
        let mut invalid = config.clone();
        *invalid.pointer_mut(path).unwrap() = value;
        assert_eq!(
            edit(&mut client, &map, configure(&invalid))["code"],
            "invalid_input"
        );
        assert_eq!(client.tool("map_snapshot")["structuredContent"], map);
    }
    let mut exit = config.clone();
    exit["exitProbabilities"] = json!(vec![1.; 24]);
    for change in [
        json!({"type":"replaceBuilding","index":0,"label":"Garage","shape":{"type":"rectangle","center":[20,20],"size":[20,20]}}),
        json!({"type":"generationOverride","probability":0.}),
        configure(&exit),
    ] {
        assert_eq!(edit(&mut client, &map, change)["status"], "applied");
        map = client.tool("map_snapshot")["structuredContent"].clone();
        assert_eq!(map["parking"][0]["occupied"], 2);
    }
    map = step(&mut client, &map, 1);
    assert_eq!(map["parking"][0]["occupied"], 1);
    assert_eq!(map["vehicles"][0]["street"], 1);
    assert_eq!(map["vehicles"][0]["cell"], 3);
    assert_eq!(
        edit(
            &mut client,
            &map,
            json!({"type":"deleteBuilding","index":0})
        )["status"],
        "applied"
    );
    assert_eq!(
        client.tool("map_snapshot")["structuredContent"]["parking"],
        json!([])
    );
    assert!(child.wait().unwrap().success());
}

#[test]
fn headless_edits_can_be_granted_without_execution() {
    let (mut child, mut client) = launch_headless(&["--no-execution"]);
    let map = network(&mut client);
    assert_eq!(
        client.tool("backend_capabilities")["structuredContent"]["executionGranted"],
        false
    );
    let denied = client.request(
        "tools/call",
        json!({"name":"simulation_step","arguments":{"mapSession":map["mapSession"],"ticks":1}}),
    );
    assert_eq!(denied["structuredContent"]["code"], "access_denied");
    let input = json!({"mapSession":map["mapSession"],"revision":map["revision"],
        "seed":1,"ticks":1,"metricStreets":[0],"initial":{"clock":[0,0,0,0],"fillProbability":0}});
    assert_eq!(
        call_tool(&mut client, "experiment_start", input)["code"],
        "access_denied"
    );
    assert_eq!(
        edit(
            &mut client,
            &map,
            json!({"type":"generation","street":0,"probability":1.0})
        )["status"],
        "applied"
    );
    assert_eq!(client.tool("map_snapshot")["structuredContent"]["tick"], 0);
    assert!(child.wait().unwrap().success());
}

#[test]
fn unconditioned_edits_keep_their_target_scope() {
    let (mut child, mut client) = headless();
    let map = network(&mut client);
    let unconditioned = |client: &mut Client, change: serde_json::Value| {
        client.request("tools/call",json!({"name":"network_edit","arguments":{
        "mapSession":map["mapSession"],"targetRevision":map["targetRevision"],"change":change
    }}))["structuredContent"].clone()
    };
    let change = json!({"type":"laneGeneration","street":0,"lane":1,"enabled":false});
    assert_eq!(
        edit(
            &mut client,
            &map,
            json!({"type":"generation","street":1,"probability":0.5})
        )["status"],
        "applied"
    );
    assert_eq!(
        unconditioned(&mut client, change.clone())["status"],
        "applied"
    );
    let updated = client.tool("map_snapshot")["structuredContent"].clone();
    assert_eq!(
        updated["streets"][0]["lanes"][1]["generationEnabled"],
        false
    );
    assert_eq!(
        edit(
            &mut client,
            &updated,
            json!({"type":"bulkLanes","streets":[0],"directions":["reverse"]})
        )["status"],
        "applied"
    );
    assert_eq!(unconditioned(&mut client, change)["code"], "state_changed");
    assert!(child.wait().unwrap().success());
}

#[test]
fn desktop_network_changes_require_a_live_grant_and_queue_capacity() {
    let listener = Listener::start(0);
    let mut client = Client::connect(&listener.url(), "Builder");
    let grant = grant_client(&listener, "Builder");
    grant.set_map_read(true);
    let mut session = MapSession::<()>::new(
        MapDocument::parse(include_str!("../../ca-core/tests/fixtures/map-v1.json")).unwrap(),
    );
    let before = snapshot(&listener, &session, &mut client);
    let call = |client: &mut Client| {
        edit(
            client,
            &before,
            json!({"type":"deleteConnection","index":0}),
        )
    };
    assert_eq!(call(&mut client)["code"], "access_denied");
    grant.set_network_edit(true);
    let revoked = client.with_owner(&listener, call, |request| {
        grant.set_network_edit(false);
        request.network(&mut session, |_| true);
    });
    assert_eq!(revoked["code"], "access_denied");
    grant.set_network_edit(true);
    let busy = client.with_owner(&listener, call, |request| {
        request.network(&mut session, |_| false);
    });
    assert_eq!(busy["code"], "busy");
    assert_eq!(snapshot(&listener, &session, &mut client), before);
    let accepted = client.with_owner(&listener, call, |request| {
        request.network(&mut session, |_| true);
    });
    assert_eq!(accepted["status"], "accepted");
    let after = snapshot(&listener, &session, &mut client);
    assert_eq!(after["connections"][0]["type"], "incorporation");
    let stale = client.with_owner(&listener, call, |request| {
        request.network(&mut session, |_| true);
    });
    assert_eq!(stale["code"], "state_changed");
    assert_eq!(snapshot(&listener, &session, &mut client), after);
}

#[test]
fn midnight_generation_reaches_the_reverse_receiving_lane() {
    let (mut child, mut client) = headless();
    let mut map = network(&mut client);
    let mut week = [[0.0; 24]; 7];
    week[0][0] = 1.0;
    let mut invalid = week;
    invalid[6][23] = 3.1;
    assert_eq!(
        edit(
            &mut client,
            &map,
            json!({"type":"profiles","enabled":true,"week":invalid})
        )["code"],
        "invalid_input"
    );
    assert_eq!(client.tool("map_snapshot")["structuredContent"], map);
    for change in [
        json!({"type":"profiles","enabled":true,"week":week}),
        json!({"type":"laneGeneration","street":0,"lane":1,"enabled":false}),
        json!({"type":"generation","street":0,"probability":0.0}),
        json!({"type":"generationOverride","probability":1.0}),
        json!({"type":"addConnection","link":{"type":"linear","mapping":{
            "sourceStreet":0,"sourceLane":0,"sourceCell":-1,
            "destinationStreet":1,"destinationLane":1,"destinationCell":5
        }}}),
    ] {
        let result = edit(&mut client, &map, change);
        assert_eq!(result["status"], "applied", "{result}");
        map = client.tool("map_snapshot")["structuredContent"].clone();
    }
    assert_eq!(map["profiles"]["week"], json!(week));
    assert_eq!(map["profiles"]["enabled"], true);
    assert_eq!(map["generationOverride"], 1.0);
    assert_eq!(map["streets"][0]["generationProbability"], 0.0);
    let step = |client: &mut Client, map: &serde_json::Value, ticks: u32| {
        let result=client.request("tools/call",json!({"name":"simulation_step","arguments":{"mapSession":map["mapSession"],"revision":map["revision"],"ticks":ticks}}));
        assert_eq!(result["structuredContent"]["status"], "applied", "{result}");
        let after = client.tool("map_snapshot")["structuredContent"].clone();
        assert_eq!(after["revision"], map["revision"]);
        assert_eq!(after["editRevision"], map["editRevision"]);
        after
    };
    map = step(&mut client, &map, 1);
    assert_eq!(map["clock"], json!([0, 0, 0, 0]));
    assert_eq!(map["vehicles"], json!([]));
    map = step(&mut client, &map, 1);
    assert_eq!(map["vehicles"].as_array().unwrap().len(), 1);
    assert_eq!(map["vehicles"][0]["cell"], 1);
    assert_eq!(
        edit(&mut client, &map, json!({"type":"clearGenerationOverride"}))["status"],
        "applied"
    );
    map = client.tool("map_snapshot")["structuredContent"].clone();
    assert!(map["generationOverride"].is_null());
    // Four more ticks to reach cell 5. Transfer precedes movement on tick 7.
    map = step(&mut client, &map, 5);
    assert_eq!(map["tick"], 7);
    assert_eq!(map["vehicles"].as_array().unwrap().len(), 1);
    let car = &map["vehicles"][0];
    assert_eq!(car["street"], 1);
    assert_eq!(car["lane"], 1);
    assert_eq!(car["cell"], 4);
    assert!(child.wait().unwrap().success());
}

#[test]
fn lane_edits_are_atomic_and_keep_unselected_streets() {
    let (mut child, mut client) = headless();
    let mut map = network(&mut client);
    assert_eq!(
        edit(
            &mut client,
            &map,
            json!({"type":"bulkLanes","streets":[0,1],"directions":["forward","forward","reverse"]})
        )["status"],
        "applied"
    );
    map = client.tool("map_snapshot")["structuredContent"].clone();
    for street in map["streets"].as_array().unwrap() {
        assert_eq!(street["lanes"][1]["direction"], "forward");
        assert_eq!(street["lanes"][2]["direction"], "reverse");
    }
    let other = map["streets"][1].clone();
    for change in [
        json!({"type":"direction","street":0,"lane":1,"direction":"reverse"}),
        json!({"type":"laneGeneration","street":0,"lane":2,"enabled":false}),
        json!({"type":"streetKind","street":0,"kind":"connection"}),
        json!({"type":"generation","street":0,"probability":0.8}),
        json!({"type":"laneChange","street":0,"probability":0.2}),
    ] {
        assert_eq!(edit(&mut client, &map, change)["status"], "applied");
        map = client.tool("map_snapshot")["structuredContent"].clone();
    }
    let road = &map["streets"][0];
    assert_eq!(road["lanes"][1]["direction"], "reverse");
    assert_eq!(road["lanes"][2]["generationEnabled"], false);
    assert_eq!(road["kind"], "connection");
    assert_eq!(road["generationProbability"], 0.8);
    assert_eq!(road["laneChangeProbability"], 0.2);
    assert_eq!(map["streets"][1], other);
    for change in [
        json!({"type":"bulkLanes","streets":[0,2],"directions":["reverse"]}),
        json!({"type":"bulkLanes","streets":[1,1],"directions":["forward"]}),
        json!({"type":"bulkLanes","streets":[0,1],"directions":[]}),
        json!({"type":"laneGeneration","street":0,"lane":3,"enabled":true}),
        json!({"type":"generation","street":1,"probability":1.01}),
    ] {
        assert_eq!(edit(&mut client, &map, change)["code"], "invalid_input");
        assert_eq!(client.tool("map_snapshot")["structuredContent"], map);
    }
    assert!(child.wait().unwrap().success());
}

#[test]
fn connections_preserve_physical_endpoints_and_reject_stale_indices() {
    let (mut child, mut client) = headless();
    let mut map = network(&mut client);
    let a = json!({"sourceStreet":0,"sourceLane":0,"sourceCell":-1,"destinationStreet":1,"destinationLane":1,"destinationCell":5});
    let mut b = a.clone();
    b["destinationLane"] = json!(0);
    b["destinationCell"] = json!(0);
    let links = |x: &serde_json::Value, y: &serde_json::Value| {
        [
            json!({"type":"linear","mapping":x}),
            json!({"type":"incorporation","rows":[{"mapping":x,"enabled":true},{"mapping":y,"enabled":false}]}),
            json!({"type":"probabilistic","rows":[{"mapping":x,"probability":0.6},{"mapping":y,"probability":0.9}]}),
            json!({"type":"weightedSplit","rows":[{"mapping":x,"probability":0.3},{"mapping":y,"probability":0.7}]}),
        ]
    };
    for (original, replacement) in links(&a, &b).into_iter().zip(links(&b, &a)) {
        let result = edit(
            &mut client,
            &map,
            json!({"type":"addConnection","link":original}),
        );
        assert_eq!(result["status"], "applied", "{result}");
        map = client.tool("map_snapshot")["structuredContent"].clone();
        assert_eq!(map["connections"], json!([original]));
        let delete = json!({"type":"deleteConnection","index":0});
        let mut bad = a.clone();
        bad["destinationCell"] = json!(6);
        assert_eq!(
            edit(
                &mut client,
                &map,
                json!({"type":"replaceConnection","index":0,"link":{"type":"linear","mapping":bad}})
            )["code"],
            "invalid_input"
        );
        assert_eq!(client.tool("map_snapshot")["structuredContent"], map);
        assert_eq!(
            edit(
                &mut client,
                &map,
                json!({"type":"replaceConnection","index":0,"link":replacement})
            )["status"],
            "applied"
        );
        assert_eq!(
            edit(&mut client, &map, delete.clone())["code"],
            "state_changed"
        );
        map = client.tool("map_snapshot")["structuredContent"].clone();
        assert_eq!(map["connections"], json!([replacement]));
        assert_eq!(edit(&mut client, &map, delete)["status"], "applied");
        map = client.tool("map_snapshot")["structuredContent"].clone();
        assert_eq!(map["connections"], json!([]));
    }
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
        client.with_owner(
            &listener,
            |client| match args {
                Some(input) => replace(client, input),
                None => client.tool("map_snapshot"),
            },
            |request| {
                if let Some(capture) = request.apply(|map| {
                    scene = TrafficScene::from_document(&map);
                    workspace.replace(true, map, &mut ())
                }) {
                    capture.prepare(&workspace, 65).finish(
                        scene.document(),
                        ca_app::desktop_mcp::Simulation {
                            tick: scene.metrics().history().len() as u64,
                            history: scene.metrics().history(),
                            ..Default::default()
                        },
                    );
                }
            },
        )["structuredContent"]
            .clone()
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
    let response = client.with_owner(
        listener,
        |c| c.tool("map_snapshot"),
        |r| {
            if let Some(capture) = r.apply(|_| panic!("unexpected replacement")) {
                capture
                    .prepare(workspace, 0)
                    .finish(workspace.document(), Default::default());
            }
        },
    );
    assert_ne!(response["isError"], true, "{response}");
    response["structuredContent"].clone()
}
