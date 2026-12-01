use ca_core::{
    accidents::AccidentSettings,
    traffic::{Calle, CalleConfig, CalleType, TickPhase, TrafficModel},
};

fn model(cells: Vec<u8>) -> TrafficModel {
    TrafficModel::new(
        vec![Calle::new(CalleConfig::new(1, cells.len(), CalleType::Conexion), cells).unwrap()],
        42,
    )
}

#[test]
fn accident_replaces_post_movement_car_and_blocks_one_subsequent_update() {
    let mut traffic = model(vec![1, 0, 0, 0, 0]);
    traffic.set_accidents(AccidentSettings::new(true, 1.0, 2).unwrap());
    traffic.tick();
    assert_eq!(traffic.streets()[0].cells(), &[0, 7, 0, 0, 0]);
    traffic.set_accidents(AccidentSettings::new(false, 1.0, 60).unwrap());
    assert!(traffic.toggle_vehicle(ca_core::cell_index::CellRef {
        street: 0,
        lane: 0,
        index: 0
    }));
    traffic.tick_with_hook(|phase, streets| {
        if phase == TickPhase::StreetUpdate {
            assert_eq!(streets[0].cells(), &[1, 7, 0, 0, 0]);
        }
    });
    assert_eq!(traffic.streets()[0].cells(), &[1, 0, 0, 0, 0]);
}

#[test]
fn settings_reject_invalid_values() {
    for probability in [-0.1, 1.1, f64::NAN, f64::INFINITY] {
        assert!(AccidentSettings::new(true, probability, 60).is_err());
    }
    for duration in [0, 1, 3, u32::MAX] {
        assert!(AccidentSettings::new(true, 0.001, duration).is_err());
    }
}

#[test]
fn full_duration_survives_disable_and_duration_changes() {
    let mut traffic = model(vec![1, 0, 0, 0]);
    traffic.set_accidents(AccidentSettings::new(true, 1.0, 60).unwrap());
    traffic.tick();
    traffic.set_accidents(AccidentSettings::new(false, 0.0, 2).unwrap());
    traffic.clear_vehicles();
    for _ in 0..29 {
        traffic.tick();
        assert_eq!(traffic.streets()[0].cells(), &[0, 7, 0, 0]);
    }
    traffic.tick();
    assert_eq!(traffic.streets()[0].cells(), &[0, 0, 0, 0]);
}

#[test]
fn removal_cancels_expiry_before_another_disruption_uses_the_cell() {
    use ca_core::{
        cell_index::CellRef,
        disruptions::{Disruption, ScenarioAction},
    };
    let cell = CellRef {
        street: 0,
        lane: 0,
        index: 1,
    };
    for action in [
        ScenarioAction::Clear,
        ScenarioAction::Click(cell, Disruption::Tree),
        ScenarioAction::MassFlood,
        ScenarioAction::RandomPotholes,
    ] {
        let mut traffic = model(vec![1, 0, 0, 0]);
        traffic.set_accidents(AccidentSettings::new(true, 1.0, 2).unwrap());
        traffic.tick();
        traffic.disrupt(action).unwrap();
        assert!(traffic.accidents().enabled());
        traffic.set_accidents(AccidentSettings::default());
        traffic
            .disrupt(ScenarioAction::Paint(cell, Disruption::Tree))
            .unwrap();
        traffic.tick();
        assert_eq!(traffic.streets()[0].cells()[1], 7);
        assert_eq!(traffic.disruption(cell), Some(Disruption::Tree));
    }
}

#[test]
fn fractional_selection_matches_independent_splitmix64_reference() {
    let streets = (0..12)
        .map(|i| Calle::new(CalleConfig::new(1, 1, CalleType::Conexion), vec![i % 6 + 1]).unwrap())
        .collect();
    let mut traffic = TrafficModel::new(streets, 42);
    traffic.set_accidents(AccidentSettings::new(true, 0.35, 4).unwrap());
    traffic.tick();
    // Independent Python integer-arithmetic SplitMix64 evaluation, seed
    // 42 XOR 0xbb67ae8584caa73b. No production random/rule helper is called.
    let expected = [7, 2, 7, 7, 5, 6, 7, 2, 3, 7, 5, 6];
    assert_eq!(
        traffic
            .streets()
            .iter()
            .map(|s| s.cells()[0])
            .collect::<Vec<_>>(),
        expected
    );
    traffic.set_accidents(AccidentSettings::default());
    traffic.tick();
    assert_eq!(
        traffic
            .streets()
            .iter()
            .map(|s| s.cells()[0])
            .collect::<Vec<_>>(),
        expected
    );
    traffic.tick();
    assert_eq!(
        traffic
            .streets()
            .iter()
            .map(|s| s.cells()[0])
            .collect::<Vec<_>>(),
        [0, 2, 0, 0, 5, 6, 0, 2, 3, 0, 5, 6]
    );
}

#[test]
fn disabled_and_zero_probability_preserve_baseline_traffic() {
    let mut baseline = TrafficModel::demo();
    let mut disabled = baseline.clone();
    disabled.set_accidents(AccidentSettings::new(false, 1.0, 2).unwrap());
    let mut zero = baseline.clone();
    zero.set_accidents(AccidentSettings::new(true, 0.0, 2).unwrap());
    for _ in 0..100 {
        baseline.tick();
        disabled.tick();
        zero.tick();
        for (i, street) in baseline.streets().iter().enumerate() {
            assert_eq!(disabled.streets()[i].cells(), street.cells());
            assert_eq!(zero.streets()[i].cells(), street.cells());
        }
    }
}

#[test]
fn all_classes_can_crash_and_expiry_does_not_remove_population_twice() {
    use ca_core::{metrics::Metrics, virtual_time::Clock};
    let streets = (1..=6)
        .map(|class| Calle::new(CalleConfig::new(1, 1, CalleType::Conexion), vec![class]).unwrap())
        .collect();
    let mut traffic = TrafficModel::new(streets, 42);
    let mut metrics = Metrics::new(traffic.streets());
    metrics.update(traffic.streets(), Clock::default());
    traffic.set_accidents(AccidentSettings::new(true, 1.0, 2).unwrap());
    traffic.tick();
    metrics.update(traffic.streets(), Clock::default());
    assert!(traffic.streets().iter().all(|s| s.cells() == [7]));
    assert_eq!(metrics.history().last().unwrap().population, 0);
    assert!(metrics.history().last().unwrap().net_change < 0.0);
    traffic.tick();
    metrics.update(traffic.streets(), Clock::default());
    assert!(traffic.streets().iter().all(|s| s.cells() == [0]));
    assert_eq!(metrics.history().last().unwrap().population, 0);
    assert_eq!(metrics.history().last().unwrap().net_change, 0.0);
}

#[test]
fn rain_can_fill_an_expired_accident_but_not_a_live_one() {
    let mut traffic = model(vec![1]);
    traffic.set_accidents(AccidentSettings::new(true, 1.0, 2).unwrap());
    traffic.set_rain(true, 1.0).unwrap();
    traffic.tick();
    assert_eq!(
        traffic.disruption(ca_core::cell_index::CellRef {
            street: 0,
            lane: 0,
            index: 0
        }),
        Some(ca_core::disruptions::Disruption::LaneBlock)
    );
    traffic.tick();
    assert_eq!(
        traffic.disruption(ca_core::cell_index::CellRef {
            street: 0,
            lane: 0,
            index: 0
        }),
        Some(ca_core::disruptions::Disruption::Flood)
    );
    traffic.tick();
    assert_eq!(traffic.streets()[0].cells(), &[7]);
}

#[test]
fn scenario_time_reset_clears_accidents_only_and_continues_the_random_sequence() {
    use ca_core::{
        cell_index::CellRef,
        disruptions::{Disruption, ScenarioAction},
        map_json::MapDocument,
        virtual_time::Clock,
    };
    let mut map = MapDocument::parse(
        r#"{"calles":[
        {"nombre":"A","tipo":"conexion","tamano":1},
        {"nombre":"B","tipo":"conexion","tamano":1}]}"#,
    )
    .unwrap();
    let car = CellRef {
        street: 0,
        lane: 0,
        index: 0,
    };
    let permanent = CellRef { street: 1, ..car };
    let settings = AccidentSettings::new(true, 0.35, 2).unwrap();
    map.model_mut().set_accidents(settings);
    map.model_mut()
        .disrupt(ScenarioAction::Paint(permanent, Disruption::Tree))
        .unwrap();
    map.model_mut().toggle_vehicle(car);
    map.tick(); // Reference draw 0.31899298986158053 selects the car.
    assert_eq!(map.model().streets()[0].cells(), &[7]);
    map.reset_scenario_time(Clock::default());
    assert_eq!(map.model().streets()[0].cells(), &[0]);
    assert_eq!(map.model().streets()[1].cells(), &[7]);
    assert_eq!(map.model().accidents(), settings);
    map.model_mut().toggle_vehicle(car);
    map.tick(); // Next reference draw 0.9792020762096335 does not select it.
    assert_eq!(map.model().streets()[0].cells(), &[1]);
    map.model_mut().set_accidents(AccidentSettings::default());
    map.tick(); // Disabled mode must not consume an accident draw.
    map.model_mut().set_accidents(settings);
    map.tick(); // Next reference draw 0.2475411799212517 selects the car.
    assert_eq!(map.model().streets()[0].cells(), &[7]);
}

#[test]
fn resizing_and_street_deletion_keep_only_surviving_accident_lifetimes() {
    use ca_core::{
        cell_index::CellRef,
        disruptions::{Disruption, ScenarioAction},
        map_json::MapDocument,
        streets::{StreetChange, StreetEdit},
    };
    let mut map = MapDocument::parse(
        r#"{"calles":[
        {"nombre":"A","tipo":"conexion","tamano":6,"carriles":2},
        {"nombre":"B","tipo":"conexion","tamano":1}]}"#,
    )
    .unwrap();
    for cell in [
        CellRef {
            street: 0,
            lane: 0,
            index: 0,
        },
        CellRef {
            street: 0,
            lane: 1,
            index: 4,
        },
        CellRef {
            street: 1,
            lane: 0,
            index: 0,
        },
    ] {
        map.model_mut().toggle_vehicle(cell);
    }
    map.model_mut()
        .set_accidents(AccidentSettings::new(true, 1.0, 4).unwrap());
    map.tick();
    map.model_mut().set_accidents(AccidentSettings::default());
    for (lanes, length) in [(1, 4), (2, 6)] {
        map.edit_streets(StreetEdit::Update(
            0,
            StreetChange::Dimensions { lanes, length },
        ))
        .unwrap();
    }
    let replacement = CellRef {
        street: 0,
        lane: 1,
        index: 5,
    };
    map.model_mut()
        .disrupt(ScenarioAction::Paint(replacement, Disruption::Tree))
        .unwrap();
    map.tick();
    assert_eq!(map.model().streets()[0].cells()[1], 7);
    assert_eq!(map.model().streets()[1].cells()[0], 7);
    map.tick();
    assert_eq!(map.model().streets()[0].cells()[1], 0);
    assert_eq!(map.model().disruption(replacement), Some(Disruption::Tree));
    assert_eq!(map.model().streets()[1].cells()[0], 0);
    // Start another accident in B and delete the street before it.
    map.model_mut().toggle_vehicle(CellRef {
        street: 1,
        lane: 0,
        index: 0,
    });
    map.model_mut()
        .set_accidents(AccidentSettings::new(true, 1.0, 2).unwrap());
    map.tick();
    map.model_mut().set_accidents(AccidentSettings::default());
    map.delete_street(0);
    map.tick();
    assert_eq!(map.model().streets()[0].cells(), &[0]);
}

#[test]
fn roundabout_resize_keeps_the_accident_at_its_remapped_angle_until_expiry() {
    use ca_core::{
        cell_index::CellRef,
        map_json::MapDocument,
        streets::{StreetChange, StreetEdit},
    };
    let mut map = MapDocument::parse(include_str!("fixtures/roundabout-v1.json")).unwrap();
    map.model_mut().toggle_vehicle(CellRef {
        street: 0,
        lane: 0,
        index: 2,
    });
    map.model_mut()
        .set_accidents(AccidentSettings::new(true, 1.0, 4).unwrap());
    map.tick(); // Car moves from sector 2 to sector 3 of 9.
    assert_eq!(map.model().streets()[0].cells()[3], 7);
    map.model_mut().set_accidents(AccidentSettings::default());
    map.edit_streets(StreetEdit::Update(0, StreetChange::Radius(2.0)))
        .unwrap();
    assert_eq!(map.model().streets()[0].config().tamano, 16);
    // Sector 3 of 9 maps to sector 6 of 16 by nearest sector-center angle.
    assert_eq!(map.model().streets()[0].cells()[6], 7);
    map.tick();
    assert_eq!(map.model().streets()[0].cells()[6], 7);
    map.tick();
    assert!(map.model().streets()[0].cells().iter().all(|&v| v == 0));
}

#[test]
fn generated_and_transferred_cars_are_eligible_on_their_arrival_step() {
    use ca_core::connections::{Connection, Mapping};
    let mut config = CalleConfig::new(1, 4, CalleType::Generador);
    config.generation_probability = 1.0;
    let mut generated = TrafficModel::new(vec![Calle::new(config, vec![0; 4]).unwrap()], 42);
    generated.set_accidents(AccidentSettings::new(true, 1.0, 2).unwrap());
    generated.tick();
    assert_eq!(generated.streets()[0].cells(), &[0, 7, 0, 0]);
    let streets = [4, 0]
        .into_iter()
        .map(|cell| Calle::new(CalleConfig::new(1, 1, CalleType::Conexion), vec![cell]).unwrap())
        .collect();
    let mut transferred = TrafficModel::new(streets, 42);
    transferred
        .add_connection(Connection::Lineal(Mapping {
            source_street: 0,
            source_lane: 0,
            source_cell: 0,
            destination_street: 1,
            destination_lane: 0,
            destination_cell: 0,
        }))
        .unwrap();
    transferred.set_accidents(AccidentSettings::new(true, 1.0, 2).unwrap());
    transferred.tick();
    assert_eq!(transferred.streets()[0].cells(), &[0]);
    assert_eq!(transferred.streets()[1].cells(), &[7]);
}

#[test]
fn parked_cars_are_excluded_but_parking_exits_can_crash_immediately() {
    use ca_core::{
        cell_index::CellRef,
        parking::{ParkingConfig, ParkingPair},
    };
    let mut traffic = model(vec![3, 0, 0, 0, 0, 0, 0, 0]);
    let mut parking = ParkingConfig {
        capacity: 2,
        pairs: vec![ParkingPair {
            entrance: CellRef {
                street: 0,
                lane: 0,
                index: 1,
            },
            exit: CellRef {
                street: 0,
                lane: 0,
                index: 5,
            },
        }],
        entry_probabilities: [1.0; 24],
        exit_probabilities: [0.0; 24],
    };
    traffic.configure_parking(0, Some(parking.clone())).unwrap();
    traffic.set_accidents(AccidentSettings::new(true, 1.0, 2).unwrap());
    traffic.tick();
    assert_eq!(traffic.parking(0).unwrap().occupied(), 1);
    assert_eq!(traffic.streets()[0].cells(), &[0; 8]);
    traffic.tick();
    assert_eq!(traffic.parking(0).unwrap().occupied(), 1);
    parking.exit_probabilities = [1.0; 24];
    traffic.configure_parking(0, Some(parking)).unwrap();
    traffic.tick();
    assert_eq!(traffic.parking(0).unwrap().occupied(), 0);
    assert_eq!(traffic.streets()[0].cells(), &[0, 0, 0, 0, 0, 7, 0, 0]);
}
