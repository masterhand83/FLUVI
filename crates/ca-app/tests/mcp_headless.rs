mod support;

use std::{fs, path::PathBuf, time::SystemTime};

use ca_app::project::{ProjectError, ProjectGrants, ProjectOperations};
use serde_json::json;
use support::mcp::McpClient;
use tokio::process::Command;

const FIXTURE: &[u8] = include_bytes!("../../ca-core/tests/fixtures/map-v1.json");

async fn headless(args: &[&str]) -> McpClient {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ca-app"));
    command
        .arg("--mcp")
        .args(args)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY");
    McpClient::launch(command).await
}

#[tokio::test]
async fn discovers_and_creates_an_unsaved_headless_map() {
    let client = headless(&["--allow-edit"]).await;
    assert_eq!(client.server_name(), "FLUVI");
    let tools = client.tools().await;
    let mut names = tools
        .iter()
        .map(|tool| tool.name.as_ref())
        .collect::<Vec<_>>();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "backend_capabilities",
            "map_snapshot",
            "project_import",
            "project_new"
        ]
    );
    let snapshot = tools
        .iter()
        .find(|tool| tool.name == "map_snapshot")
        .unwrap();
    for tool in &tools {
        let output = tool.output_schema.as_ref().unwrap();
        assert_eq!(output["type"], "object");
        assert!(
            output["anyOf"]
                .as_array()
                .unwrap()
                .iter()
                .any(|branch| { branch["required"] == json!(["code", "message"]) })
        );
    }
    let schema = serde_json::to_string(&snapshot.output_schema).unwrap();
    for convention in [
        "cell widths",
        "right",
        "down",
        "zero-based",
        "degrees",
        "0 to 1",
    ] {
        assert!(
            schema.contains(convention),
            "missing {convention}: {schema}"
        );
    }
    assert_eq!(
        client.success("backend_capabilities", json!({})).await,
        json!({"backend":"headless", "allowEdit":true, "importPaths":[]})
    );
    assert_eq!(
        client.success("project_new", json!({})).await,
        json!({"revision":1})
    );
    assert_eq!(
        client.success("map_snapshot", json!({})).await,
        json!({"name":"", "saved":false, "revision":1, "streets":[]})
    );
    client.close().await;
}

#[tokio::test]
async fn imports_a_read_only_copy_and_preserves_it_on_failure() {
    let files = ProjectFiles::new("stdio");
    let valid = files.path("valid.json");
    let invalid = files.path("invalid.json");
    let denied = files.path("denied.json");
    let oversized = files.path("oversized.json");
    fs::write(&valid, FIXTURE).unwrap();
    fs::write(&invalid, br#"{"calles":[{"nombre":"Broken","tamano":0}]}"#).unwrap();
    fs::write(&denied, FIXTURE).unwrap();
    fs::File::create(&oversized)
        .unwrap()
        .set_len(16 * 1024 * 1024 + 1)
        .unwrap();

    let client = headless(&[
        "--allow-edit",
        "--allow-import",
        &valid,
        "--allow-import",
        &invalid,
        "--allow-import",
        &oversized,
    ])
    .await;
    assert_eq!(
        client.success("backend_capabilities", json!({})).await["importPaths"],
        json!([invalid, oversized, valid])
    );
    assert_eq!(
        client
            .success("project_import", json!({"path":valid}))
            .await,
        json!({"revision":1})
    );
    let snapshot = client.success("map_snapshot", json!({})).await;
    assert_eq!(
        snapshot,
        json!({
            "revision": 1, "name": "Compatibility", "saved": false,
            "streets": [
                {
                    "index": 0, "name": "Entrada", "kind": "generator",
                    "geometry": {"type": "straight", "origin": [2.0, 4.0], "angleDegrees": 0.0},
                    "cellsPerLane": 6, "generationProbability": 0.35, "laneChangeProbability": 0.05,
                    "lanes": [
                        {"direction": "forward", "generationEnabled": true},
                        {"direction": "reverse", "generationEnabled": true}
                    ]
                },
                {
                    "index": 1, "name": "Salida", "kind": "sink",
                    "geometry": {"type": "straight", "origin": [10.0, 4.0], "angleDegrees": 0.0},
                    "cellsPerLane": 6, "generationProbability": 0.0, "laneChangeProbability": 0.05,
                    "lanes": [
                        {"direction": "forward", "generationEnabled": true},
                        {"direction": "reverse", "generationEnabled": false}
                    ]
                }
            ]
        })
    );
    for (tool, args, code) in [
        ("project_new", json!({"saveTo": valid}), "invalid_input"),
        ("project_import", json!({"path": 5}), "invalid_input"),
        ("project_import", json!({"path": denied}), "import_denied"),
        ("project_import", json!({"path": invalid}), "invalid_map"),
        (
            "project_import",
            json!({"path": oversized}),
            "import_too_large",
        ),
    ] {
        let result = client.call(tool, args).await;
        assert_eq!(result.is_error, Some(true));
        let error = result.structured_content.unwrap();
        assert_eq!(error["code"], code);
        assert!(!error["message"].as_str().unwrap().is_empty());
        assert_eq!(client.success("map_snapshot", json!({})).await, snapshot);
    }
    assert_eq!(
        client.success("project_new", json!({})).await,
        json!({"revision":2})
    );
    assert_eq!(
        client.success("map_snapshot", json!({})).await,
        json!({"name":"", "saved":false, "revision":2, "streets":[]})
    );
    assert_eq!(fs::read(valid).unwrap(), FIXTURE);
    client.close().await;
}

#[tokio::test]
async fn reports_curve_geometry_in_unshifted_cell_units() {
    let files = ProjectFiles::new("curves");
    let map = files.path("curves.json");
    fs::write(
        &map,
        r#"{"calles":[
            {"nombre":"Ring","tamano":16,"tipo":"conexion","geometryType":"roundabout",
             "x":30,"y":-20,"innerRadius":10,"startAngle":90},
            {"nombre":"Legacy","tamano":4,"tipo":"conexion","esCurva":true,
             "x":-5,"y":15,"angulo":45,"vertices":[
                {"indiceCelda":0,"anguloOffset":0},{"indiceCelda":3,"anguloOffset":30}
             ]},
            {"nombre":"Bezier","tamano":6,"tipo":"conexion",
             "x":0,"y":5,"endX":30,"endY":5,"bezierControls":[{"x":10,"y":5}]}
        ]}"#,
    )
    .unwrap();
    let client = headless(&["--allow-edit", "--allow-import", &map]).await;
    client.success("project_import", json!({"path":map})).await;
    let snapshot = client.success("map_snapshot", json!({})).await;
    assert_eq!(
        snapshot["streets"][0]["geometry"],
        json!({"type":"roundabout","center":[6.0,-4.0],"innerRadius":2.0,"startAngleDegrees":90.0})
    );
    assert_eq!(
        snapshot["streets"][1]["geometry"],
        json!({"type":"legacyCurve","origin":[-1.0,3.0],"angleDegrees":45.0,"vertices":[
            {"cellIndex":0,"offsetDegrees":0.0},{"cellIndex":3,"offsetDegrees":30.0}
        ]})
    );
    assert_eq!(
        snapshot["streets"][2]["geometry"],
        json!({"type":"bezier","start":[0.0,1.0],"sections":[
            {"controls":[[2.0,1.0]],"end":[6.0,1.0]}
        ]})
    );
    client.close().await;
}

#[test]
fn direct_operations_require_both_edit_and_file_grants() {
    let files = ProjectFiles::new("direct");
    let valid = files.path("valid.json");
    fs::write(&valid, FIXTURE).unwrap();

    let mut grants = ProjectGrants::default();
    grants.allow_import(valid.as_ref()).unwrap();
    let mut read_only = ProjectOperations::new(grants);
    assert!(matches!(
        read_only.project_new(),
        Err(ProjectError::EditDenied)
    ));
    assert!(matches!(
        read_only.project_import(&valid),
        Err(ProjectError::EditDenied)
    ));

    let mut grants = ProjectGrants::default();
    grants.allow_edit();
    let mut editor = ProjectOperations::new(grants);
    assert!(matches!(
        editor.project_import(&valid),
        Err(ProjectError::ImportDenied)
    ));
    for project in [read_only, editor] {
        assert_eq!(
            serde_json::to_value(project.map_snapshot()).unwrap(),
            json!({"name":"", "saved":false, "revision":0, "streets":[]})
        );
    }
    assert_eq!(fs::read(valid).unwrap(), FIXTURE);
}

struct ProjectFiles(PathBuf);

impl ProjectFiles {
    fn new(label: &str) -> Self {
        let nonce = SystemTime::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let root =
            std::env::temp_dir().join(format!("fluvi-mcp-{label}-{}-{nonce}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }

    fn path(&self, name: &str) -> String {
        self.0.join(name).into_os_string().into_string().unwrap()
    }
}

impl Drop for ProjectFiles {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
