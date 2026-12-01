use ca_core::traffic::{Calle, CalleConfig, CalleType, LaneDirection};

#[test]
fn opposing_lanes_are_always_solid_and_same_direction_uses_exact_configured_probability() {
    use LaneDirection::{Forward, Reverse};
    for probability in [0., f64::MIN_POSITIVE, 0.000001, 1.] {
        let street = Calle::new(
            CalleConfig {
                tamano: 4,
                carriles: 4,
                lane_change_probability: probability,
                lane_directions: vec![Some(Forward), Some(Forward), Some(Reverse), Some(Reverse)],
                ..CalleConfig::new(4, 4, CalleType::Conexion)
            },
            vec![0; 16],
        )
        .unwrap();
        assert_eq!(street.lane_divider_dashed(0), None);
        assert_eq!(street.lane_divider_dashed(1), Some(probability != 0.));
        assert_eq!(street.lane_divider_dashed(2), Some(false));
        assert_eq!(street.lane_divider_dashed(3), Some(probability != 0.));
        assert_eq!(street.lane_divider_dashed(4), None);
    }
    let single = Calle::new(CalleConfig::new(1, 4, CalleType::Conexion), vec![0; 4]).unwrap();
    assert_eq!(single.lane_divider_dashed(1), None);
}
