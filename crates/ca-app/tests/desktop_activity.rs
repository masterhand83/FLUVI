#[path = "support/mcp_client.rs"]
#[allow(dead_code)]
mod mcp_client;
use ca_app::{desktop_mcp::Listener, map_session::MapSession};
use ca_core::map_json::MapDocument;
use serde_json::{Value, json};

#[test]
fn desktop_batch_retains_completed_and_partial_runs() {
    let listener = Listener::start(0);
    let mut client = mcp_client::Client::connect(&listener.url(), "Activity");
    client.tool("backend_capabilities");
    let grant = listener.clients().unwrap().pop().unwrap();
    grant.set_map_read(true);
    grant.set_execution(true);
    let session = MapSession::<()>::new(MapDocument::demo());
    let scenario = session
        .document()
        .capture_scenario("Rain", "rain")
        .unwrap()
        .to_json();
    let input = json!({"mapSession":session.id().to_string(),"revision":0,"metricStreets":[0],
        "initial":{"clock":[1,8,0,0],"fillProbability":0.1},
        "runs":[{"seed":41,"scenarioJson":scenario,"ticks":2},
                {"seed":42,"scenarioJson":scenario,"ticks":1000000},
                {"seed":43,"scenarioJson":scenario,"ticks":3}]});
    let batches = ca_app::desktop_mcp::DesktopBatches::default();
    let mut call = |name: &str, args: Value| {
        client.with_owner(
            &listener,
            |c| c.request("tools/call", json!({"name":name,"arguments":args})),
            |r| {
                assert!(
                    batches
                        .route(r.experiment(&session, false).unwrap(), &session, true)
                        .is_none()
                );
            },
        )["structuredContent"]
            .clone()
    };
    let start = call("experiment_batch_start", input.clone());
    assert_eq!(start["status"], "running", "{start}");
    let id = start["jobId"].as_str().unwrap();
    assert!(batches.frames.is_empty());
    assert_eq!(
        call("experiment_batch_start", input.clone())["code"],
        "busy"
    );
    assert!(batches.watch(Some((id.into(), 1))));
    let wait = std::time::Duration::from_secs(5);
    let frame = batches.frames.recv_timeout(wait).unwrap();
    assert_eq!(frame.index, 1);
    assert_eq!(&*frame.id, id);
    assert!(frame.scene.document().model().rain().0);
    assert!(batches.cancel(id));
    let state = call("experiment_status", json!({"jobId":id}));
    assert_eq!(state["status"], "cancelled");
    assert_eq!(state["batch"]["completedRuns"], 1);
    let first = call("experiment_result", json!({"jobId":id,"runIndex":0}));
    assert_eq!(first["status"], "completed");
    assert_eq!(first["actualTicks"], 2);
    assert_eq!(first["measurements"][1]["elapsedSeconds"], 4);
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    std::fs::create_dir(&dir).unwrap();
    let export = json!({"jobId":id,"runIndex":0,"fileName":"first.json"});
    assert_eq!(
        call("experiment_export", export.clone())["code"],
        "access_denied"
    );
    grant.set_export_directory(Some(
        ca_app::desktop_mcp::ExportDirectory::open(dir.clone()).unwrap(),
    ));
    let result = call("experiment_export", export.clone());
    assert_eq!(
        result["path"],
        json!(dir.canonicalize().unwrap().join("first.json"))
    );
    let record: Value =
        serde_json::from_slice(&std::fs::read(dir.join("first.json")).unwrap()).unwrap();
    assert_eq!(record["request"]["seed"], 41);
    assert_eq!(record["batch"]["runIndex"], 0);
    assert_eq!(record["measurements"][1]["elapsedSeconds"], 4);
    let result = call(
        "experiment_bundle",
        json!({"jobId":id,"fileName":"batch.json"}),
    );
    assert_eq!(
        result["path"],
        json!(dir.canonicalize().unwrap().join("batch.json")),
        "{result}"
    );
    let bundle: Value =
        serde_json::from_slice(&std::fs::read(dir.join("batch.json")).unwrap()).unwrap();
    assert_eq!(bundle["complete"], false);
    assert_eq!(bundle["batchRequest"]["runs"][2]["seed"], 43);
    assert_eq!(bundle["progress"]["batch"]["completedRuns"], 1);
    assert_eq!(bundle["records"].as_array().unwrap().len(), 2);
    assert_eq!(bundle["records"][0]["measurements"][1]["elapsedSeconds"], 4);
    assert_eq!(bundle["records"][1]["status"], "cancelled");
    assert_eq!(bundle["records"][1]["measurements"][0]["elapsedSeconds"], 2);
    grant.set_export_directory(None);
    assert_eq!(call("experiment_export", export)["code"], "access_denied");
    std::fs::remove_dir_all(dir).unwrap();
    let partial = call("experiment_result", json!({"jobId":id,"runIndex":1}));
    assert_eq!(partial["status"], "cancelled");
    assert_eq!(partial["actualTicks"], state["actualTicks"]);
    assert!((1..1000000).contains(&partial["actualTicks"].as_u64().unwrap()));
    assert_eq!(partial["measurements"][0]["elapsedSeconds"], 2);
    let mut stale = input.clone();
    stale["revision"] = json!(1);
    assert_eq!(
        call("experiment_batch_start", stale)["code"],
        "state_changed"
    );
    assert_eq!(
        call("experiment_status", json!({"jobId":id}))["status"],
        "cancelled"
    );
    let second = call("experiment_batch_start", input);
    let cancelled = call("experiment_cancel", json!({"jobId":second["jobId"]}));
    assert_eq!(cancelled["status"], "cancelled");
    let until = std::time::Instant::now() + wait;
    while let Ok(activity) = batches.activity.recv_deadline(until) {
        if *activity.id == second["jobId"]
            && activity.status == ca_app::desktop_mcp::RunStatus::Cancelled
        {
            assert_eq!(activity.ticks, cancelled["actualTicks"]);
            return;
        }
    }
    panic!("No cancellation in desktop activity");
}
