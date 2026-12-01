use ca_core::{
    accidents::AccidentSettings, cell_index::CellRef, disruptions::Disruption,
    map_json::MapDocument, scenario_json::Scenario,
};

#[test]
fn accident_settings_round_trip_without_live_blocks_or_timers() {
    let mut map =
        MapDocument::parse(r#"{"calles":[{"nombre":"A","tipo":"conexion","tamano":5}]}"#).unwrap();
    let cell = CellRef {
        street: 0,
        lane: 0,
        index: 0,
    };
    map.model_mut().toggle_vehicle(cell);
    map.model_mut()
        .set_accidents(AccidentSettings::new(true, 1.0, 60).unwrap());
    map.tick();
    assert_eq!(map.model().streets()[0].cells()[1], 7);
    map.model_mut()
        .disrupt(ca_core::disruptions::ScenarioAction::Paint(
            cell,
            Disruption::Tree,
        ))
        .unwrap();
    let settings = AccidentSettings::new(true, 0.001, 4).unwrap();
    map.model_mut().set_accidents(settings);
    let scenario =
        Scenario::parse(&map.capture_scenario("Accidents", "a").unwrap().to_json()).unwrap();
    assert_eq!(scenario.accidents(), settings);
    assert_eq!(
        scenario.to_value()["modoAccidental"],
        serde_json::json!({
            "activa":true,"probabilidad":0.1,"duracionSegundos":4
        })
    );
    assert_eq!(
        scenario.to_value()["celdasBloqueadas"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    map.load_scenario(&scenario).unwrap();
    assert_eq!(map.model().streets()[0].cells(), &[7, 0, 0, 0, 0]);
    map.tick();
    assert_eq!(map.model().streets()[0].cells(), &[7, 0, 0, 0, 0]);
    assert_eq!(map.model().accidents(), settings);
}

#[test]
fn older_scenarios_default_off_and_invalid_accident_settings_are_rejected() {
    let original: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/scenario-v1.json")).unwrap();
    assert_eq!(
        Scenario::from_value(original.clone()).unwrap().accidents(),
        AccidentSettings::default()
    );
    for invalid in [
        serde_json::json!(null),
        serde_json::json!({"activa":true,"probabilidad":-1,"duracionSegundos":60}),
        serde_json::json!({"activa":true,"probabilidad":101,"duracionSegundos":60}),
        serde_json::json!({"activa":true,"probabilidad":1,"duracionSegundos":0}),
        serde_json::json!({"activa":true,"probabilidad":1,"duracionSegundos":3}),
        serde_json::json!({"activa":true,"probabilidad":1,"duracionSegundos":4294967296_u64}),
        serde_json::json!({"activa":"true","probabilidad":1,"duracionSegundos":60}),
    ] {
        let mut value = original.clone();
        value["modoAccidental"] = invalid;
        assert!(Scenario::from_value(value).is_err());
    }
}

#[test]
fn v1_scenario_restores_marks_and_loads_rain_off() {
    let mut map = MapDocument::parse(include_str!("fixtures/map-v1.json")).unwrap();
    let scenario = Scenario::parse(r#"{
        "version":"1.0","id":"42","nombre":"Storm","descripcion":"",
        "callesConfig":[
            {"id":"Entrada","nombre":"Entrada","tamano":6,"carriles":2},
            {"id":"Salida","nombre":"Salida","tamano":6,"carriles":2}
        ],
        "lluviaAleatoria":{"activa":true,"probabilidad":37},
        "celdasBloqueadas":[
            {"calleNombre":"Entrada","calleId":"Entrada","carril":1,"indice":2,"tipo":"inundacion","texture":"inundacion"},
            {"calleNombre":"Salida","calleId":"Salida","carril":0,"indice":3,"tipo":"obstaculo","texture":"arbol"}
        ]
    }"#).unwrap();
    map.load_scenario(&scenario).unwrap();
    assert_eq!(
        map.model().disruption(CellRef {
            street: 0,
            lane: 1,
            index: 2
        }),
        Some(Disruption::Flood)
    );
    assert_eq!(
        map.model().disruption(CellRef {
            street: 1,
            lane: 0,
            index: 3
        }),
        Some(Disruption::Tree)
    );
    assert_eq!(map.model().rain(), (false, 0.37));
}

#[test]
fn capture_exports_all_v1_marks_and_rain_without_language() {
    let mut map = MapDocument::parse(include_str!("fixtures/map-v1.json")).unwrap();
    map.load_scenario(&Scenario::parse(include_str!("fixtures/scenario-v1.json")).unwrap())
        .unwrap();
    for (index, expected) in [
        Disruption::LaneBlock,
        Disruption::Pothole,
        Disruption::Worker,
        Disruption::Tree,
        Disruption::Cone,
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(
            map.model().disruption(CellRef {
                street: 1,
                lane: 0,
                index
            }),
            Some(expected)
        );
    }
    let saved = map.capture_scenario("Storm", "export-1").unwrap();
    let value: serde_json::Value = serde_json::from_str(&saved.to_json()).unwrap();
    assert_eq!(value["celdasBloqueadas"].as_array().unwrap().len(), 6);
    assert_eq!(
        value["lluviaAleatoria"],
        serde_json::json!({"probabilidad":37.0})
    );
    assert!(value.get("language").is_none());
}

#[test]
fn invalid_layout_and_addresses_leave_existing_marks_unchanged() {
    let mut map = MapDocument::parse(include_str!("fixtures/map-v1.json")).unwrap();
    let scenario = Scenario::parse(include_str!("fixtures/scenario-v1.json")).unwrap();
    map.load_scenario(&scenario).unwrap();
    for (field, value) in [("tamano", 7), ("carriles", 1)] {
        let mut bad = scenario.to_value();
        bad["callesConfig"][0][field] = value.into();
        let error = map
            .load_scenario(&Scenario::from_value(bad).unwrap())
            .unwrap_err();
        assert_eq!(error.translation_key(), "scenarios.layoutMismatch");
        assert_eq!(
            map.model().disruption(CellRef {
                street: 0,
                lane: 1,
                index: 2
            }),
            Some(Disruption::Flood)
        );
    }
    let mut bad = scenario.to_value();
    bad["celdasBloqueadas"][0]["indice"] = 6.into();
    assert!(
        map.load_scenario(&Scenario::from_value(bad).unwrap())
            .is_err()
    );
    assert_eq!(map.model().rain(), (false, 0.37));
}

#[test]
fn map_and_rain_only_scenario_save_probability_and_load_rain_off() {
    let mut map = MapDocument::parse(include_str!("fixtures/map-v1.json")).unwrap();
    map.model_mut().set_rain(true, 0.63).unwrap();
    let scenario = map.capture_scenario("Rain only", "rain-1").unwrap();
    assert!(
        scenario.to_value()["celdasBloqueadas"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let saved: serde_json::Value = serde_json::from_str(&map.to_json()).unwrap();
    assert_eq!(
        saved["lluviaAleatoria"],
        serde_json::json!({"probabilidad":63.0})
    );
    assert_eq!(
        MapDocument::parse(&saved.to_string())
            .unwrap()
            .model()
            .rain(),
        (false, 0.63)
    );
    map.load_scenario(&scenario).unwrap();
    assert_eq!(map.model().rain(), (false, 0.63));
    let mut old = scenario.to_value();
    old.as_object_mut().unwrap().remove("lluviaAleatoria");
    map.load_scenario(&Scenario::from_value(old).unwrap())
        .unwrap();
    assert_eq!(map.model().rain(), (false, 0.1));
}

#[test]
fn exact_street_ids_take_priority_over_names() {
    let mut input: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/map-v1.json")).unwrap();
    input["calles"][0]["id"] = "Salida".into();
    input["calles"][1]["id"] = "Entrada".into();
    input["calles"][0]["nombre"] = "Road".into();
    input["calles"][1]["nombre"] = "Road".into();
    let mut map = MapDocument::parse(&input.to_string()).unwrap();
    map.model_mut()
        .disrupt(ca_core::disruptions::ScenarioAction::Paint(
            CellRef {
                street: 1,
                lane: 0,
                index: 3,
            },
            Disruption::Cone,
        ))
        .unwrap();
    let scenario = map.capture_scenario("IDs", "ids").unwrap();
    map.load_scenario(&scenario).unwrap();
    assert_eq!(
        map.model().disruption(CellRef {
            street: 1,
            lane: 0,
            index: 3
        }),
        Some(Disruption::Cone)
    );
    assert_eq!(
        map.model().disruption(CellRef {
            street: 0,
            lane: 0,
            index: 3
        }),
        None
    );
}
