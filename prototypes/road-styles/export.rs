// From repo root: cargo build -p ca-core
// rustc --edition 2024 prototypes/road-styles/export.rs -L dependency=target/debug/deps --extern ca_core=target/debug/libca_core.rlib -o /tmp/opencode/roads
// /tmp/opencode/roads > prototypes/road-styles/paths.js
use ca_core::{geometry::RoadPath, map_json::MapDocument, traffic::LaneDirection};

fn scene(json: &str, angle: Option<i32>) {
    let doc = MapDocument::parse(json).unwrap();
    print!("[");
    for (id, source) in doc.layout().iter().enumerate() {
        let mut placement = source.clone();
        if let Some(a) = angle {
            assert!(placement.set_vertex_offset(1, a.into()));
        }
        let street = &doc.model().streets()[id];
        let lanes = street.config().carriles;
        let length = street.config().tamano;
        let g = placement.cells(lanes, length);
        let path = RoadPath::new(&placement, &g.centers, &g.axes).unwrap();
        let dashed: Vec<_> = (1..lanes)
            .map(|i| street.lane_divider_dashed(i).unwrap())
            .collect();
        print!("{{lanes:{lanes},length:{length},dashed:{dashed:?},arrows:[");
        // Use physical cell centers and tangents, including reverse travel.
        let ring = placement.roundabout.is_some();
        let markers = if ring {
            vec![length / 4, 3 * length / 4]
        } else if length < 4 {
            vec![length / 2]
        } else {
            vec![0, length - 1]
        };
        {
            for lane in 0..lanes {
                let reverse = street.lane_direction(lane) == LaneDirection::Reverse;
                for &i in &markers {
                    let [x, y] = g.centers[lane][i];
                    let [dx, dy] = g.axes[lane][i];
                    let a = dy.atan2(dx) + if reverse { std::f32::consts::PI } else { 0. };
                    print!("[{x:.4},{y:.4},{a:.4}],");
                }
            }
        }
        print!("],cars:[");
        for lane in 0..lanes {
            let reverse = street.lane_direction(lane) == LaneDirection::Reverse;
            for i in ((lane * 5 + id * 3 + 2) % 8..length).step_by(8 + lane) {
                if markers.contains(&i) {
                    continue;
                }
                let [x, y] = g.centers[lane][i];
                let [dx, dy] = g.axes[lane][i];
                let a = dy.atan2(dx) + if reverse { std::f32::consts::PI } else { 0. };
                print!("[{x:.4},{y:.4},{a:.4}],");
            }
        }
        print!("],points:[");
        // RoadPath is linear across lanes. Store the two extremes at each station.
        let steps = if placement.roundabout.is_some() {
            256
        } else if placement.curved || placement.bezier.is_some() {
            length * 4
        } else {
            length
        };
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let [x, y] = path.boundary(t, 0.);
            let [u, v] = path.boundary(t, lanes as f32);
            print!("[{x:.4},{y:.4},{u:.4},{v:.4}],");
        }
        println!("]}},");
    }
    println!("],");
}

fn main() {
    println!("export default [");
    scene(include_str!("../../crates/ca-core/src/campus.json"), None);
    scene(
        r#"{"calles":[{"nombre":"Ring","tipo":"conexion","tamano":16,"carriles":2,"x":50,"y":50,"geometryType":"roundabout","innerRadius":10,"startAngle":0,"probabilidadSaltoDeCarril":0.1}]}"#,
        None,
    );
    scene(
        r#"{"calles":[{"nombre":"Corner","tipo":"conexion","tamano":39,"bezierGeometry":true,"bezierControls":[],"endX":100,"endY":100,"bezierSegments":[{"controls":[],"end":{"x":100,"y":0}},{"controls":[],"end":{"x":100,"y":100}}]}]}"#,
        None,
    );
    scene(
        r#"{"calles":[{"nombre":"Opposing lanes","tipo":"conexion","tamano":20,"carriles":2,"laneDirections":[1,-1],"probabilidadSaltoDeCarril":0.1}]}"#,
        None,
    );
    for a in (-60..=60).step_by(3) {
        scene(
            r#"{"calles":[{"nombre":"Bend","tipo":"conexion","tamano":28,"carriles":4,"laneDirections":[1,1,-1,-1],"probabilidadSaltoDeCarril":0.1,"esCurva":true,"vertices":[{"indiceCelda":0,"anguloOffset":0},{"indiceCelda":10,"anguloOffset":0},{"indiceCelda":20,"anguloOffset":0},{"indiceCelda":27,"anguloOffset":0}]}]}"#,
            Some(a),
        );
    }
    println!("];");
}
