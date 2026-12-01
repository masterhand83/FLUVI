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
