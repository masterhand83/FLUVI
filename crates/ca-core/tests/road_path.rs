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
