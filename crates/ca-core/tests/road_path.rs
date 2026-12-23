use ca_core::{geometry::RoadPath, map_json::MapDocument};

#[test]
fn malformed_display_geometry_is_rejected_before_sampling() {
    let document = MapDocument::parse(
        r#"{"calles":[
        {"nombre":"Road","tipo":"conexion","tamano":1,"carriles":1}]}"#,
    )
    .unwrap();
    let placement = &document.layout()[0];
    assert!(RoadPath::new(placement, &[], &[]).is_none());
    assert!(RoadPath::new(placement, &[vec![]], &[vec![]]).is_none());
    assert!(RoadPath::new(placement, &[vec![[0., 0.]]], &[]).is_none());
    assert!(RoadPath::new(placement, &[vec![[0., 0.]]], &[vec![[1., 0.]; 2]]).is_none());
}

#[test]
fn road_boundaries_follow_straight_and_circular_geometry() {
    let document = MapDocument::parse(
        r#"{"calles":[
        {"nombre":"Straight","tipo":"conexion","tamano":10,"carriles":2,"x":0,"y":0},
        {"nombre":"Ring","tipo":"conexion","tamano":16,"carriles":2,"x":50,"y":50,
         "geometryType":"roundabout","innerRadius":10,"startAngle":0}]}"#,
    )
    .unwrap();
    let geometry = document.geometry_snapshot();
    let path = RoadPath::new(
        &document.layout()[0],
        &geometry.streets[0].centers,
        &geometry.axes[0],
    )
    .unwrap();
    assert_eq!(path.boundary(0.0, 0.0), [0., 0.]);
    assert_eq!(path.boundary(1.0, 2.0), [10., 2.]);
    let ring = RoadPath::new(
        &document.layout()[1],
        &geometry.streets[1].centers,
        &geometry.axes[1],
    )
    .unwrap();
    assert_eq!(ring.boundary(0.0, 0.0), [12., 10.]);
    let outer = ring.boundary(0.25, 2.0);
    assert!((outer[0] - 10.).abs() < 0.0001);
    assert!((outer[1] - 14.).abs() < 0.0001);
}

#[test]
fn single_cell_lookup_matches_full_cell_geometry() {
    let document = MapDocument::parse(
        r#"{"calles":[
        {"nombre":"Straight","tipo":"conexion","tamano":10,"carriles":2,"x":0,"y":0},
        {"nombre":"Legacy","tipo":"conexion","tamano":21,"carriles":2,"esCurva":true,
         "vertices":[{"indiceCelda":0,"anguloOffset":0},{"indiceCelda":10,"anguloOffset":90},
         {"indiceCelda":20,"anguloOffset":0}]},
        {"nombre":"Curve","tipo":"conexion","tamano":23,"carriles":2,
         "esCurva":true,"bezierGeometry":true,"vertices":[],"angulo":0,
         "x":10,"y":20,"endX":110,"endY":20,"bezierControls":[{"x":60,"y":70}]},
        {"nombre":"Ring","tipo":"conexion","tamano":16,"carriles":2,
         "geometryType":"roundabout","innerRadius":10,"startAngle":0,"x":200,"y":100}
    ]}"#,
    )
    .unwrap();
    let streets = document.layout();
    assert_eq!(streets[0].cell_center(1, 2, 10, 9), Some([9.5, 1.5]));
    assert_eq!(streets[1].cell_center(0, 2, 21, 0), Some([0.5, -0.5]));
    // Outer lane radius 3.5, half a 22.5-degree cell past the start.
    let [x, y] = streets[3].cell_center(1, 2, 16, 0).unwrap();
    assert!((x - 43.43275).abs() < 0.00001);
    assert!((y - 20.682816).abs() < 0.00001);
    for (placement, street) in streets.iter().zip(document.model().streets()) {
        let lanes = street.config().carriles;
        let length = street.config().tamano;
        let geometry = placement.cells(lanes, length);
        for lane in 0..lanes {
            for index in 0..length {
                assert_eq!(
                    placement.cell_center(lane, lanes, length, index),
                    Some(geometry.centers[lane][index]),
                    "{} lane {lane} cell {index}",
                    placement.name
                );
            }
        }
        assert_eq!(placement.cell_center(lanes, lanes, length, 0), None);
        assert_eq!(placement.cell_center(0, lanes, length, length), None);
    }
}
