use ca_app::{
    scenarios::{ScenarioCommand, ScenarioControls},
    shell::Shell,
};
use ca_core::disruptions::{Disruption, ScenarioAction};
use eframe::egui::{self, Event, Modifiers, PointerButton};

fn frame(
    controls: &mut ScenarioControls,
    ctx: &egui::Context,
    events: Vec<Event>,
) -> (egui::FullOutput, Option<ScenarioCommand>) {
    let mut command = None;
    let output = ctx.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000., 900.),
            )),
            events,
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                command = controls.show(ui, &Shell::load(None));
            });
        },
    );
    (output, command)
}

fn text(output: &egui::FullOutput, label: &str) -> egui::Rect {
    fn find(shape: &egui::Shape, label: &str) -> Option<egui::Rect> {
        match shape {
            egui::Shape::Text(t) if t.galley.job.text == label => Some(t.visual_bounding_rect()),
            egui::Shape::Vec(v) => v.iter().find_map(|s| find(s, label)),
            _ => None,
        }
    }
    output
        .shapes
        .iter()
        .find_map(|s| find(&s.shape, label))
        .unwrap_or_else(|| panic!("{label}"))
}

fn click(
    controls: &mut ScenarioControls,
    ctx: &egui::Context,
    rect: egui::Rect,
) -> Option<ScenarioCommand> {
    let mut command = None;
    for pressed in [true, false] {
        let next = frame(
            controls,
            ctx,
            vec![
                Event::PointerMoved(rect.center()),
                Event::PointerButton {
                    pos: rect.center(),
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
        )
        .1;
        command = command.or(next);
    }
    command
}

#[test]
fn controls_have_session_defaults_emit_one_shot_actions_and_confirm_clear() {
    let ctx = egui::Context::default();
    let mut controls = ScenarioControls::default();
    assert!(!controls.rain_active);
    assert_eq!(controls.rain_probability, 0.1);
    assert_eq!(controls.flood_percent, 10);
    frame(&mut controls, &ctx, vec![]);
    let collapsed = frame(&mut controls, &ctx, vec![]).0;
    assert_eq!(
        click(
            &mut controls,
            &ctx,
            text(
                &collapsed,
                "Aplicar a todo el mapa\nInunda vías o distribuye baches"
            ),
        ),
        None
    );
    let output = frame(&mut controls, &ctx, vec![]).0;
    assert_eq!(
        click(&mut controls, &ctx, text(&output, "Inundar ahora")),
        Some(ScenarioCommand::Action(ScenarioAction::InstantFlood(10)))
    );
    assert_eq!(
        click(&mut controls, &ctx, text(&output, "Inundación")),
        Some(ScenarioCommand::Mode(Some(Disruption::Flood)))
    );
    assert!(controls.raining());
    assert_eq!(
        click(&mut controls, &ctx, text(&output, "Limpiar interrupciones")),
        None
    );
    frame(&mut controls, &ctx, vec![]);
    let confirmation = frame(&mut controls, &ctx, vec![]).0;
    assert_eq!(
        click(&mut controls, &ctx, text(&confirmation, "Confirmar")),
        Some(ScenarioCommand::Action(ScenarioAction::Clear))
    );
    controls = ScenarioControls::default();
    assert!(!controls.raining());
    assert_eq!(controls.flood_percent, 10);
}

#[test]
fn accidental_mode_defaults_off_and_emits_validated_toggle_settings() {
    let ctx = egui::Context::default();
    let mut controls = ScenarioControls::default();
    assert_eq!(
        controls.accidents,
        ca_core::accidents::AccidentSettings::new(false, 0.001, 60).unwrap()
    );
    frame(&mut controls, &ctx, vec![]);
    let output = frame(&mut controls, &ctx, vec![]).0;
    assert_eq!(
        click(&mut controls, &ctx, text(&output, "Accidentes aleatorios")),
        Some(ScenarioCommand::Accidents(
            ca_core::accidents::AccidentSettings::new(true, 0.001, 60).unwrap()
        ))
    );
}

fn replace_input(
    controls: &mut ScenarioControls,
    ctx: &egui::Context,
    current: &str,
    replacement: &str,
) -> Option<ScenarioCommand> {
    let output = frame(controls, ctx, vec![]).0;
    click(controls, ctx, text(&output, current));
    frame(
        controls,
        ctx,
        vec![
            Event::Key {
                key: egui::Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers {
                    ctrl: true,
                    command: true,
                    ..Default::default()
                },
            },
            Event::Text(replacement.into()),
        ],
    )
    .1
}

#[test]
fn accident_inputs_apply_fractional_values_and_keep_last_valid_settings_on_invalid_edits() {
    let ctx = egui::Context::default();
    let mut controls = ScenarioControls::default();
    let output = frame(&mut controls, &ctx, vec![]).0;
    click(&mut controls, &ctx, text(&output, "Accidentes aleatorios"));
    assert_eq!(
        replace_input(&mut controls, &ctx, "0.1", "0.25"),
        Some(ScenarioCommand::Accidents(
            ca_core::accidents::AccidentSettings::new(true, 0.0025, 60).unwrap()
        ))
    );
    for (before, invalid) in [("0.25", "NaN"), ("NaN", "101"), ("101", "-1")] {
        assert_eq!(replace_input(&mut controls, &ctx, before, invalid), None);
        assert_eq!(controls.accidents.probability(), 0.0025);
    }
    replace_input(&mut controls, &ctx, "-1", "0.25");
    assert_eq!(replace_input(&mut controls, &ctx, "60", "3"), None);
    assert_eq!(controls.accidents.duration_seconds(), 60);
    assert_eq!(
        replace_input(&mut controls, &ctx, "3", "4"),
        Some(ScenarioCommand::Accidents(
            ca_core::accidents::AccidentSettings::new(true, 0.0025, 4).unwrap()
        ))
    );
}

#[test]
fn shelf_selects_each_brush_directly_and_can_stop_painting() {
    let ctx = egui::Context::default();
    let mut controls = ScenarioControls::default();
    for (label, brush) in [
        ("Bloqueo de carril", Disruption::LaneBlock),
        ("Inundación", Disruption::Flood),
        ("Bache", Disruption::Pothole),
        ("Trabajador vial", Disruption::Worker),
        ("Árbol", Disruption::Tree),
        ("Cono vial", Disruption::Cone),
    ] {
        let output = frame(&mut controls, &ctx, vec![]).0;
        assert_eq!(
            click(&mut controls, &ctx, text(&output, label)),
            Some(ScenarioCommand::Mode(Some(brush)))
        );
    }
    let active = frame(&mut controls, &ctx, vec![]).0;
    assert_eq!(
        click(&mut controls, &ctx, text(&active, "Detener")),
        Some(ScenarioCommand::Mode(None))
    );
}

#[test]
fn expanded_rain_settings_keep_the_next_rule_nearby() {
    let ctx = egui::Context::default();
    let mut controls = ScenarioControls::default();
    let collapsed = frame(&mut controls, &ctx, vec![]).0;
    assert_eq!(
        click(&mut controls, &ctx, text(&collapsed, "Lluvia aleatoria")),
        Some(ScenarioCommand::Rain(true, 0.1))
    );
    let expanded = frame(&mut controls, &ctx, vec![]).0;
    let rain = text(&expanded, "Lluvia aleatoria");
    let accidents = text(&expanded, "Accidentes aleatorios");
    assert!((70. ..170.).contains(&(accidents.top() - rain.top())));
}
