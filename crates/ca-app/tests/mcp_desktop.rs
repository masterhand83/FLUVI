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
            "map_export",
            "map_presentation",
            "simulation_control",
            "scenario_capture",
            "scenario_export",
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
            "experiment_result",
            "experiment_export",
            "experiment_bundle",
            "metrics_start",
            "metrics_status"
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
        json!({"backend": "desktop", "sessionNumber": 1, "mapReadGranted": false,"replaceGranted":false,"networkEditGranted":false,"executionGranted":false,"renderingAvailable":true,"scenarioWriteGranted":false,"exportGranted":false})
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

fn call(client: &mut Client, name: &str, arguments: serde_json::Value) -> serde_json::Value {
    client.call(name, arguments)["structuredContent"].clone()
}

fn empty_run(client: &mut Client) -> serde_json::Value {
    empty_run_ticks(client, 1025)
}

fn empty_run_ticks(client: &mut Client, ticks: u64) -> serde_json::Value {
    let map = network(client);
    assert_eq!(
        edit(
            client,
            &map,
            json!({"type":"generationOverride","probability":0})
        )["status"],
        "applied"
    );
    let map = client.tool("map_snapshot")["structuredContent"].clone();
    let start = call(
        client,
        "experiment_start",
        json!({"mapSession":map["mapSession"],"revision":map["revision"],
        "seed":42,"ticks":ticks,"metricStreets":[0],"initial":{"clock":[1,8,0,0],"fillProbability":0}}),
    );
    let id = json!({"jobId":start["jobId"]});
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let state = call(client, "experiment_status", id.clone());
        if state["status"] == "completed" {
            return id;
        }
        assert!(
            state["status"] == "running" && Instant::now() < deadline,
            "{start} {state}"
        );
    }
}

fn metrics(client: &mut Client, args: serde_json::Value) -> serde_json::Value {
    let start = call(client, "metrics_start", args);
    assert_eq!(start["status"], "running", "{start}");
    wait_for_metrics(client, &start)
}

fn wait_for_metrics(client: &mut Client, start: &serde_json::Value) -> serde_json::Value {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let state = call(
            client,
            "metrics_status",
            json!({"analysisId":start["analysisId"]}),
        );
        if state["status"] != "running" {
            return state;
        }
        assert!(Instant::now() < deadline, "{state}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn metrics_native_files_and_errors() {
    let client = &mut Research::new().client;
    let report = metrics(
        client,
        json!({"source":{"format":"json","content":include_str!("../../ca-analysis/tests/fixtures/input.json")}}),
    );
    assert_eq!(report["status"], "completed", "{report}");
    assert_eq!(report["samples"], 160);
    assert_eq!(report["units"]["Velocidad"], "%");
    let means = &report["results"]["estadisticas"]["rows"][1];
    for (i, value) in [26.3, 1.34, -0.021875, 53., 1.471875]
        .into_iter()
        .enumerate()
    {
        assert!((means[i + 1].as_f64().unwrap() - value).abs() < 1e-9);
    }
    let csv = metrics(
        client,
        json!({"source":{"format":"csv","content":include_str!("fixtures/metric-exports/all.csv")}}),
    );
    assert_eq!(csv["samples"], 55);
    let bad = metrics(client, json!({"source":{"format":"json","content":"{}"}}));
    assert_eq!(bad["status"], "failed");
    assert_eq!(bad["code"], "invalid_metrics");
    let partial = metrics(
        client,
        json!({"source":{"format":"csv","content":"Marca_Tiempo,a,b,c,d,e\n10:00:00,1,2,3,4,5\n10:00:02,1,x,3,4,5"}}),
    );
    assert_eq!(partial["samples"], 1);
    assert_eq!(partial["skippedRows"], json!([2]));
    let invalid = metrics(
        client,
        json!({"source":{"format":"csv","content":"Marca_Tiempo,a,b,c,d,e\n10:00:00,1,2,3,4,5\n25:00:00,1,2,3,4,5"}}),
    );
    assert_eq!(invalid["code"], "invalid_timestamp");
    assert_eq!(invalid["row"], 2);
}

#[test]
fn metrics_import_exports_native_tables_and_plots() {
    let Research { dir, client, .. } = &mut Research::new();
    let source = json!({"format":"json","content":include_str!("../../ca-analysis/tests/fixtures/input.json")});
    let result = metrics(client, json!({"source":source,"fileName":"report.json"}));
    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(result["path"].as_str().unwrap()).unwrap()).unwrap();
    assert_eq!(report["results"]["estadisticas"]["rows"][1][4], 53.);
    let result = metrics(client, json!({"source":source,"fileName":"plots.zip"}));
    assert_eq!(
        result["path"],
        json!(dir.canonicalize().unwrap().join("plots.zip"))
    );
    let mut zip =
        zip::ZipArchive::new(std::fs::File::open(dir.join("plots.zip")).unwrap()).unwrap();
    assert_eq!(zip.len(), 3);
    for name in [
        "analisis_temporal.png",
        "diagramas_fundamentales.png",
        "distribuciones_correlaciones.png",
    ] {
        let mut png = Vec::new();
        std::io::Read::read_to_end(&mut zip.by_name(name).unwrap(), &mut png).unwrap();
        assert_eq!(image::load_from_memory(&png).unwrap().width(), 1600);
    }
}

#[test]
fn metrics_large_export_retains_history_beyond_analyzer_limit() {
    let client = &mut Research::new().client;
    let source = empty_run_ticks(client, 100001);
    let state = metrics(client, json!({"source":source,"fileName":"long.csv"}));
    assert_eq!(state["status"], "completed", "{state}");
    assert_eq!(state["analysisWarning"], "metrics_limit");
    assert_eq!(state["simulatedSeconds"], 200002);
    let csv = std::fs::read_to_string(state["path"].as_str().unwrap()).unwrap();
    assert_eq!(
        csv.lines()
            .filter(|line| line.ends_with(",0,0,0,0,0"))
            .count(),
        100001
    );
}

#[test]
fn metrics_run_preserves_duration_selection_and_all_samples() {
    let Research { dir, client, .. } = &mut Research::new();
    let id = empty_run(client);
    let args = json!({"source":id,"fileName":"metrics.json"});
    let state = metrics(client, args.clone());
    assert_eq!(state["status"], "completed", "{state}");
    assert_eq!(state["metricStreets"], json!([0]));
    assert_eq!(state["simulatedSeconds"], 2050);
    assert_eq!(state["runStatus"], "completed");
    assert_eq!(state["results"]["estadisticas"]["rows"][0][1], 1025.);
    let path = dir.canonicalize().unwrap().join("metrics.json");
    assert_eq!(state["path"], json!(path));
    let bytes = std::fs::read(&path).unwrap();
    let data: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(data["metrics"]["density"][1024], 0);
    assert_eq!(data["metrics"]["timestamps"][1024], "Lunes 08:34:10");
    assert_eq!(metrics(client, args)["code"], "destination_exists");
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    let csv = metrics(client, json!({"source":id,"fileName":"metrics.csv"}));
    let text = std::fs::read_to_string(csv["path"].as_str().unwrap()).unwrap();
    assert!(text.contains("Lunes 08:34:10,0,0,0,0,0\n"));
}

#[test]
fn metrics_desktop_reports_worker_outcome_and_serves_the_map_during_analysis() {
    use ca_app::desktop_mcp::RunStatus;
    let listener = Listener::start(0);
    let mut client = Client::connect(&listener.url(), "Tables");
    let grant = grant_client(&listener, "Tables");
    grant.set_map_read(true);
    grant.set_execution(true);
    let session = MapSession::<()>::new(MapDocument::demo());
    let content = format!(
        "Marca_Tiempo,a,b,c,d,e\n{}",
        "08:00:00,25,1,0,50,1\n".repeat(100000)
    );
    let job = call(
        &mut client,
        "metrics_start",
        json!({"source":{"format":"csv","content":content}}),
    );
    assert_eq!(job["status"], "running", "{job}");
    assert_eq!(snapshot(&listener, &session, &mut client)["revision"], 0);
    let state = call(
        &mut client,
        "metrics_status",
        json!({"analysisId":job["analysisId"]}),
    );
    assert_eq!(state["stage"], "analyzing");
    assert_eq!(wait_for_metrics(&mut client, &job)["samples"], 100000);
    let activity = || {
        listener
            .recent()
            .find(|item| item.tool == "metrics_start")
            .unwrap()
            .outcome
            .recv_timeout(Duration::from_secs(1))
            .unwrap()
    };
    assert!(activity() == RunStatus::Completed);
    let failed = metrics(
        &mut client,
        json!({"source":{"format":"json","content":"{}"}}),
    );
    assert_eq!(failed["status"], "failed");
    assert!(activity() == RunStatus::Failed);
}

#[test]
fn metrics_desktop_draws_recorded_series_and_cells_while_accepting_requests() {
    let listener = Listener::start(0);
    let mut client = Client::connect(&listener.url(), "Charts");
    let grant = grant_client(&listener, "Charts");
    grant.set_map_read(true);
    grant.set_execution(true);
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    std::fs::create_dir(&dir).unwrap();
    grant.set_export_directory(Some(
        ca_app::desktop_mcp::ExportDirectory::open(dir.clone()).unwrap(),
    ));
    let mut project: serde_json::Value =
        serde_json::from_str(include_str!("../../ca-core/tests/fixtures/map-v1.json")).unwrap();
    project["conexiones"] = json!([]);
    let street = &mut project["calles"][0];
    street["probabilidadGeneracion"] = json!(1.);
    street["probabilidadSaltoDeCarril"] = json!(0.);
    let session = MapSession::<()>::new(MapDocument::parse(&project.to_string()).unwrap());
    let scenario = session
        .document()
        .capture_scenario("Dry", "dry")
        .unwrap()
        .to_json();
    let batches = ca_app::desktop_mcp::DesktopBatches::default();
    let mut routed = |name: &str, args: serde_json::Value| {
        client.with_owner(
            &listener,
            |c| call(c, name, args),
            |r| {
                assert!(
                    batches
                        .route(r.experiment(&session, false).unwrap(), &session, false)
                        .is_none()
                );
            },
        )
    };
    let start = routed(
        "experiment_batch_start",
        json!({"mapSession":session.id().to_string(),"revision":0,"metricStreets":[0],
        "initial":{"clock":[1,8,0,0],"fillProbability":0.},
        "runs":[{"seed":41,"scenarioJson":scenario,"ticks":2}]}),
    );
    let source = json!({"jobId":start["jobId"],"runIndex":0});
    let deadline = Instant::now() + Duration::from_secs(30);
    while routed("experiment_status", json!({"jobId":start["jobId"]}))["status"] == "running" {
        assert!(Instant::now() < deadline);
    }
    let job = routed(
        "metrics_start",
        json!({"source":source,"fileName":"images.zip"}),
    );
    assert_eq!(job["status"], "running", "{start} {job}");
    let id = json!({"analysisId":job["analysisId"]});
    let current = snapshot(&listener, &session, &mut client);
    assert_eq!(current["revision"], 0);
    let state = call(&mut client, "metrics_status", id);
    assert_eq!(state["status"], "running", "{state}");
    let state = wait_for_metrics(&mut client, &job);
    assert_eq!(state["status"], "completed", "{state}");
    assert_eq!(state["simulatedSeconds"], 4);
    let path = dir.canonicalize().unwrap().join("images.zip");
    assert_eq!(state["path"], json!(path));
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(std::fs::read(path).unwrap())).unwrap();
    assert_eq!(zip.len(), 7);
    let mut decode = |name: &str| {
        let mut png = Vec::new();
        std::io::Read::read_to_end(&mut zip.by_name(name).unwrap(), &mut png).unwrap();
        image::load_from_memory(&png).unwrap().to_rgb8()
    };
    // Two six-cell lanes. One car per lane, then two: 16.67% to 33.33%.
    // Throughput doubles, speed stays at 100%, net generation rises from 0 to 1,
    // and entropy stays at zero through the first two ticks.
    for (name, ys, color) in [
        ("densidad.png", [401, 293, 185], [0u8, 114, 178]),
        ("flujo_vehicular.png", [400, 293, 185], [155, 75, 135]),
        ("velocidad.png", [184, 184, 184], [0, 128, 91]),
        ("tasa_de_cambio.png", [618, 402, 185], [166, 105, 0]),
        ("entropia.png", [620, 620, 620], [190, 75, 0]),
    ] {
        let series = decode(name);
        for (x, y) in [185, 830, 1475].into_iter().zip(ys) {
            assert!(
                (y - 2..=y + 2).any(|row| series
                    .get_pixel(x, row)
                    .0
                    .into_iter()
                    .zip(color)
                    .all(|(a, b)| a.abs_diff(b) < 75)),
                "missing {name} at {x},{y}"
            );
        }
    }
    let heat = decode("mapa_de_calor.png");
    // Cars at cells 0 and 2: two of three cells at the end, two of five inside.
    for (x, color) in [
        (150, [238, 211, 173]),
        (250, [91, 101, 116]),
        (350, [226, 224, 173]),
        (950, [91, 101, 116]),
    ] {
        assert_eq!(heat.get_pixel(x, 225).0, color, "heatmap x={x}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

struct Research {
    root: std::path::PathBuf,
    dir: std::path::PathBuf,
    child: std::process::Child,
    client: Client,
}

impl Research {
    fn new() -> Self {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let dir = root.join("approved");
        std::fs::create_dir_all(&dir).unwrap();
        let (child, client) = launch_headless(&["--export-dir", dir.to_str().unwrap()]);
        Self {
            root,
            dir,
            child,
            client,
        }
    }
}

impl Drop for Research {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let status = self.child.wait();
        let cleanup = std::fs::remove_dir_all(&self.root);
        if !std::thread::panicking() {
            assert!(status.unwrap().success());
            cleanup.unwrap();
        }
    }
}

#[cfg(unix)]
#[test]
fn research_export_rejects_a_replaced_approved_folder() {
    let Research {
        root, dir, client, ..
    } = &mut Research::new();
    let mut args = empty_run(client);
    args["fileName"] = json!("wrong.json");
    let moved = root.join("moved");
    std::fs::rename(&*dir, &moved).unwrap();
    std::os::unix::fs::symlink(&*root, &*dir).unwrap();
    let result = call(client, "experiment_export", args);
    assert_eq!(result["code"], "destination_changed", "{result}");
    assert!(!root.join("wrong.json").exists());
    assert!(!moved.join("wrong.json").exists());
}

#[test]
fn portable_bundle_identifies_missing_artwork_and_failed_execution() {
    let Research { client, dir, .. } = &mut Research::new();
    let mut project: serde_json::Value =
        serde_json::from_str(include_str!("../../ca-core/tests/fixtures/map-v1.json")).unwrap();
    project["imagenReferencia"] = json!({"width":8,"height":8,"url":"file:///missing.png"});
    project["edificios"] = json!([{"width":5,"height":5,"x":0,"y":0,"imagen":"unknown.png"}]);
    assert_eq!(
        call(
            client,
            "project_import",
            json!({"mapJson":project.to_string()})
        )["saved"],
        false
    );
    let map = call(client, "map_snapshot", json!({}));
    for (ticks, name) in [(2, "missing.json"), (u64::MAX / 2, "failed.json")] {
        let request = json!({"mapSession":map["mapSession"],"revision":map["revision"],
            "seed":93,"ticks":ticks,"metricStreets":[0],"initial":{"clock":[1,8,0,0],"fillProbability":0}});
        let run = if ticks == 2 {
            run_two_ticks(client, request)
        } else {
            call(client, "experiment_start", request)
        };
        let result = call(
            client,
            "experiment_bundle",
            json!({"jobId":run["jobId"],"fileName":name}),
        );
        assert_eq!(
            result["path"],
            json!(dir.canonicalize().unwrap().join(name)),
            "{result}"
        );
        let bundle: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dir.join(name)).unwrap()).unwrap();
        assert_eq!(bundle["complete"], false);
        assert_eq!(
            bundle["missingDependencies"],
            json!(["imagenReferencia", "edificios[0]"])
        );
        if ticks != 2 {
            assert_eq!(bundle["records"][0]["errorCode"], "resource_exhausted");
            assert_eq!(bundle["records"][0]["actualTicks"], 0);
        }
    }
}

#[test]
fn portable_bundle_replays_after_source_process_and_folder_are_removed() {
    let mut recipient = Research::new();
    let moved = recipient.root.join("shared.json");
    {
        let Research { dir, client, .. } = &mut Research::new();
        let map = network(client);
        let building = json!({"type":"addBuilding","label":"Library","shape":{
            "type":"image","center":[10.,20.],"size":[30.,30.],"image":PNG}});
        assert_eq!(edit(client, &map, building)["status"], "applied");
        let map = call(client, "map_snapshot", json!({}));
        assert_eq!(
            edit(
                client,
                &map,
                json!({"type":"generationOverride","probability":1})
            )["status"],
            "applied"
        );
        let map = call(client, "map_snapshot", json!({}));
        let run = run_two_ticks(
            client,
            json!({"mapSession":map["mapSession"],"revision":map["revision"],
            "seed":93,"ticks":2,"metricStreets":[0],"initial":{"clock":[1,8,0,0],"fillProbability":0.05}}),
        );
        let args = json!({"jobId":run["jobId"],"fileName":"experiment.json"});
        assert_eq!(
            call(
                client,
                "experiment_bundle",
                json!({"jobId":run["jobId"],"fileName":"../outside.json"})
            )["code"],
            "invalid_destination"
        );
        let result = call(client, "experiment_bundle", args.clone());
        let path = dir.canonicalize().unwrap().join("experiment.json");
        assert_eq!(result["path"], json!(path), "{result}");
        assert_eq!(
            call(client, "experiment_bundle", args)["code"],
            "destination_exists"
        );
        std::fs::rename(path, &moved).unwrap();
    }
    let bundle: serde_json::Value = serde_json::from_slice(&std::fs::read(moved).unwrap()).unwrap();
    assert_eq!(bundle["bundleVersion"], 1);
    assert_eq!(bundle["complete"], true);
    let record = &bundle["records"][0];
    assert_eq!(record["schemaVersion"], 1);
    assert_eq!(record["request"]["seed"], 93);
    assert_eq!(record["measurements"][1]["population"], 4);
    let client = &mut recipient.client;
    assert_eq!(
        call(
            client,
            "project_import",
            json!({"mapJson":record["mapJson"]})
        )["saved"],
        false
    );
    let map = call(client, "map_snapshot", json!({}));
    let image = map["buildings"][0]["shape"]["image"].as_str().unwrap();
    assert_eq!(image, PNG);
    assert_eq!(
        ca_app::building_images::DecodedImage::from_data(image)
            .unwrap()
            .pixels,
        [1, 1]
    );
    assert_eq!(
        call(
            client,
            "scenario_import",
            json!({"mapSession":map["mapSession"],"scenarioJson":record["scenarioJson"]})
        )["status"],
        "applied"
    );
    let map = call(client, "map_snapshot", json!({}));
    assert_eq!(
        edit(
            client,
            &map,
            json!({"type":"generationOverride","probability":record["generationOverride"]})
        )["status"],
        "applied"
    );
    let map = call(client, "map_snapshot", json!({}));
    let mut request = record["request"].clone();
    request["mapSession"] = map["mapSession"].clone();
    request["revision"] = map["revision"].clone();
    let replay = run_two_ticks(client, request);
    // Seed 93: the 15th and 23rd SplitMix64 draws fall below 0.05.
    // Each success consumes one extra draw for the state (0.9313, 0.8209).
    assert_eq!(
        replay["initialVehicles"],
        json!([
            {"street":1,"lane":0,"cell":2,"state":6},
            {"street":1,"lane":1,"cell":3,"state":5}
        ])
    );
    assert_eq!(replay["measurements"][0]["population"], 2);
    assert_eq!(replay["measurements"][1]["population"], 4);
    assert_eq!(replay["simulatedSeconds"], 4);
}

fn run_two_ticks(client: &mut Client, request: serde_json::Value) -> serde_json::Value {
    let start = call(client, "experiment_start", request);
    let id = json!({"jobId":start["jobId"]});
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let result = call(client, "experiment_result", id.clone());
        if result["code"] != "busy" {
            assert_eq!(result["status"], "completed", "{start} {result}");
            return result;
        }
        assert!(Instant::now() < deadline);
    }
}

#[test]
fn portable_scenario_is_a_new_importable_file() {
    let Research { dir, client, .. } = &mut Research::new();
    let map = network(client);
    let mut args = json!({"mapSession":map["mapSession"],"id":"test","name":"Baseline","fileName":"baseline.json"});
    let result = call(client, "scenario_export", args.clone());
    let path = dir.canonicalize().unwrap().join("baseline.json");
    assert_eq!(result["path"], json!(path), "{result}");
    let text = std::fs::read_to_string(&path).unwrap();
    let scenario = ca_core::scenario_json::Scenario::parse(&text).unwrap();
    assert_eq!(scenario.name(), "Baseline");
    assert_eq!(
        call(
            client,
            "scenario_import",
            json!({"mapSession":map["mapSession"],"scenarioJson":text})
        )["status"],
        "applied"
    );
    args["name"] = json!("Changed");
    assert_eq!(
        call(client, "scenario_export", args.clone())["code"],
        "destination_exists"
    );
    assert_eq!(std::fs::read_to_string(path).unwrap(), text);
    args["fileName"] = json!("../escape.json");
    assert_eq!(
        call(client, "scenario_export", args)["code"],
        "invalid_destination"
    );
}

#[test]
fn portable_scenario_refuses_ambiguous_street_ids() {
    let Research { dir, client, .. } = &mut Research::new();
    let mut project: serde_json::Value =
        serde_json::from_str(include_str!("../../ca-core/tests/fixtures/map-v1.json")).unwrap();
    for street in project["calles"].as_array_mut().unwrap() {
        street["id"] = json!("duplicate");
    }
    assert_eq!(
        call(
            client,
            "project_import",
            json!({"mapJson":project.to_string()})
        )["saved"],
        false
    );
    let map = call(client, "map_snapshot", json!({}));
    let result = call(
        client,
        "scenario_export",
        json!({"mapSession":map["mapSession"],"id":"test","name":"Ambiguous","fileName":"bad.json"}),
    );
    assert_eq!(result["code"], "invalid_input", "{result}");
    assert!(!dir.join("bad.json").exists());
}

#[test]
fn research_export_includes_the_entire_seeded_record() {
    let Research { dir, client, .. } = &mut Research::new();
    let mut args = empty_run(client);
    args["fileName"] = json!("empty.json");
    let result = call(client, "experiment_export", args);
    let path = dir.canonicalize().unwrap().join("empty.json");
    assert_eq!(result["path"], json!(path), "{result}");
    let record: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(record["request"]["seed"], 42);
    assert_eq!(record["status"], "completed");
    assert_eq!(record["measurements"].as_array().unwrap().len(), 1025);
    assert_eq!(record["measurements"][1024]["elapsedSeconds"], 2050);
    assert_eq!(record["measurements"][1024]["population"], 0);
    assert_eq!(record["nextOffset"], serde_json::Value::Null);
}

#[test]
fn research_export_requires_a_separate_session_grant() {
    let listener = Listener::start(0);
    let mut client = Client::connect(&listener.url(), "Research");
    let grant = grant_client(&listener, "Research");
    grant.set_map_read(true);
    grant.set_execution(true);
    grant.set_scenario_write(true);
    let args = json!({"jobId":"missing","fileName":"data.json"});
    assert_eq!(
        call(&mut client, "experiment_export", args.clone())["code"],
        "access_denied"
    );
    grant.set_export_directory(Some(
        ca_app::desktop_mcp::ExportDirectory::open(std::env::temp_dir()).unwrap(),
    ));
    assert_eq!(
        client.tool("backend_capabilities")["structuredContent"]["exportGranted"],
        true
    );
    let mut second = client.reconnect();
    assert_eq!(
        second.tool("backend_capabilities")["structuredContent"]["exportGranted"],
        false
    );
    grant.set_export_directory(None);
    assert_eq!(
        call(&mut client, "experiment_export", args)["code"],
        "access_denied"
    );
}

#[test]
fn research_export_refuses_source_aliases_and_directory_traversal() {
    use std::fs;
    let Research {
        root, dir, client, ..
    } = &mut Research::new();
    let mut args = empty_run(client);
    let source = dir.join("source.json");
    let original = include_bytes!("../../ca-core/tests/fixtures/map-v1.json");
    fs::write(&source, original).unwrap();
    fs::hard_link(&source, dir.join("alias.json")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(&*root, dir.join("outside")).unwrap();
        symlink(&source, dir.join("link.json")).unwrap();
        symlink(root.join("escape.json"), dir.join("dangling.json")).unwrap();
    }
    for name in [
        "source.json",
        "alias.json",
        #[cfg(unix)]
        "link.json",
        #[cfg(unix)]
        "dangling.json",
    ] {
        args["fileName"] = json!(name);
        let error = call(client, "experiment_export", args.clone());
        assert_eq!(error["code"], "destination_exists", "{error}");
        assert!(error["message"].as_str().unwrap().contains("new fileName"));
        assert_eq!(fs::read(&source).unwrap(), original);
    }
    for name in [
        "../escape.json",
        "outside/escape.json",
        r"..\escape.json",
        "source.json:stream.json",
        root.join("escape.json").to_str().unwrap(),
    ] {
        args["fileName"] = json!(name);
        assert_eq!(
            call(client, "experiment_export", args.clone())["code"],
            "invalid_destination"
        );
    }
    assert!(!root.join("escape.json").exists());
}

#[test]
fn research_export_race_publishes_one_complete_file() {
    let Research { dir, client, .. } = &mut Research::new();
    let mut other = client.reconnect();
    let mut args = empty_run(client);
    args["fileName"] = json!("race.json");
    let gate = std::sync::Barrier::new(2);
    let race = |c: &mut Client| {
        gate.wait();
        call(c, "experiment_export", args.clone())
    };
    let results = std::thread::scope(|scope| {
        let task = scope.spawn(|| race(&mut other));
        [race(client), task.join().unwrap()]
    });
    assert_eq!(
        results.iter().filter(|r| r["path"].is_string()).count(),
        1,
        "{results:?}"
    );
    assert_eq!(
        results
            .iter()
            .filter(|r| r["code"] == "destination_exists")
            .count(),
        1
    );
    assert_eq!(std::fs::read_dir(&*dir).unwrap().count(), 1);
    let record: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("race.json")).unwrap()).unwrap();
    assert_eq!(record["measurements"].as_array().unwrap().len(), 1025);
    assert_eq!(record["measurements"][1024]["elapsedSeconds"], 2050);
}

fn launch_headless(options: &[&str]) -> (std::process::Child, Client) {
    use std::{
        io::{BufRead, BufReader},
        process::{Command, Stdio},
    };
    let mut child = Command::new(env!("CARGO_BIN_EXE_ca-app"))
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

const PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";

#[test]
fn building_shapes_and_artwork_round_trip_through_mcp() {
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
