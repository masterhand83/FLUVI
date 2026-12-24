use ca_app::{inspector::StreetInspector, shell::Shell};
use ca_core::{
    map_json::MapDocument,
    streets::{StreetChange, StreetEdit},
};
use eframe::egui::{self, Event, Modifiers, PointerButton};

#[test]
fn percentage_entries_keep_fractional_precision_and_reject_out_of_range_values() {
    let document = MapDocument::parse(r#"{"calles":[{"nombre":"North","tipo":"generador",
        "tamano":60,"carriles":2,"probabilidadGeneracion":0.35,"probabilidadSaltoDeCarril":0.125}]}"#).unwrap();
    let ctx = egui::Context::default();
    let mut inspector = StreetInspector::default();
    frame(&mut inspector, &ctx, &document, vec![]);
    let (output, edits) = frame_all(&mut inspector, &ctx, &document, vec![]);
    assert!(edits.is_empty());
    text_rect(&output, "12.5");
    click_text(&mut inspector, &ctx, &document, "35");
    let replace = |value: &str| {
        vec![
            Event::Key {
                key: egui::Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            },
            Event::Text(value.into()),
        ]
    };
    for events in [replace("1"), vec![Event::Text("4".into())]] {
        assert!(
            frame_all(&mut inspector, &ctx, &document, events)
                .1
                .is_empty()
        );
    }
    let (output, edits) = frame_all(
        &mut inspector,
        &ctx,
        &document,
        vec![Event::Text("2".into())],
    );
    assert!(edits.is_empty());
    text_rect(&output, "Introduzca un porcentaje de 0 a 100.");
    assert!(click_at(&mut inspector, &ctx, &document, egui::pos2(300., 200.)).is_empty());
    click_text(&mut inspector, &ctx, &document, "35");
    assert!(
        frame_all(&mut inspector, &ctx, &document, replace("63,5"))
            .1
            .is_empty()
    );
    assert_eq!(
        click_text(&mut inspector, &ctx, &document, "12.5"),
        [StreetEdit::Update(0, StreetChange::Generation(0.635))]
    );
    assert!(
        frame_all(&mut inspector, &ctx, &document, replace("80"))
            .1
            .is_empty()
    );
    assert_eq!(
        inspector.finish(&ctx, &document).unwrap(),
        Some(StreetEdit::Update(0, StreetChange::LaneChange(0.8)))
    );
}

#[test]
fn focusing_a_rounded_percentage_reveals_digits_without_saving_rounding() {
    let document = MapDocument::parse(
        r#"{"calles":[{"nombre":"A","tipo":"generador","tamano":64,
        "probabilidadGeneracion":0.12345625}]}"#,
    )
    .unwrap();
    let ctx = egui::Context::default();
    let mut inspector = StreetInspector::default();
    frame(&mut inspector, &ctx, &document, vec![]);
    assert!(click_text(&mut inspector, &ctx, &document, "12.35").is_empty());
    let (output, edits) = frame_all(&mut inspector, &ctx, &document, vec![]);
    text_rect(&output, "12.345625");
    assert!(edits.is_empty());
    assert!(inspector.finish(&ctx, &document).unwrap().is_none());
}

#[test]
fn long_coordinates_and_angles_fit_inside_the_inspector() {
    let document = MapDocument::parse(
        r#"{"calles":[{"nombre":"North","tipo":"generador","tamano":60,
        "x":-999999.875,"y":1000000,"angulo":-179.9999999}]}"#,
    )
    .unwrap();
    let ctx = egui::Context::default();
    let mut inspector = StreetInspector::default();
    frame(&mut inspector, &ctx, &document, vec![]);
    let (output, _) = frame(&mut inspector, &ctx, &document, vec![]);
    let x = text_rect(&output, "-999999.875");
    let y = text_rect(&output, "1000000");
    let angle = text_rect(&output, "-179.9999999");
    assert!(x.bottom() < y.top() && y.bottom() < angle.top());
    for rect in [x, y, angle] {
        assert!(rect.right() < 1080.0);
    }
}

#[test]
fn stepper_uses_pending_dimensions() {
    let document = MapDocument::parse(
        r#"{"calles":[{"nombre":"A","tipo":"generador","tamano":64,"carriles":4}]}"#,
    )
    .unwrap();
    for (field, value, lanes, length) in [("4", "8", 9, 64), ("64", "128", 5, 128)] {
        let ctx = egui::Context::default();
        let mut inspector = StreetInspector::default();
        frame(&mut inspector, &ctx, &document, vec![]);
        click_text(&mut inspector, &ctx, &document, field);
        let events = vec![
            Event::Key {
                key: egui::Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            },
            Event::Text(value.into()),
        ];
        assert!(
            frame_all(&mut inspector, &ctx, &document, events)
                .1
                .is_empty()
        );
        assert_eq!(
            click_text(&mut inspector, &ctx, &document, "+"),
            [StreetEdit::Update(
                0,
                StreetChange::Dimensions { lanes, length }
            )]
        );
    }
}

#[test]
fn inactive_controls_leave_a_reversed_lane_and_saved_probabilities_alone() {
    let document = MapDocument::parse(
        r#"{"calles":[{"nombre":"A","tipo":"conexion","tamano":2,"carriles":1,
        "laneDirections":[-1],"probabilidadSaltoDeCarril":0.375}]}"#,
    )
    .unwrap();
    let ctx = egui::Context::default();
    let mut inspector = StreetInspector::default();
    frame(&mut inspector, &ctx, &document, vec![]);
    let (out, _) = frame(&mut inspector, &ctx, &document, vec![]);
    text_rect(&out, "El cambio de carril requiere al menos tres celdas.");
    for text in ["Dos sentidos", "37.5"] {
        assert!(click_text(&mut inspector, &ctx, &document, text).is_empty());
        assert!(!ctx.wants_keyboard_input());
    }
}

#[test]
fn clicking_the_middle_of_each_slider_sets_a_half_probability() {
    let document = MapDocument::parse(
        r#"{"calles":[{"nombre":"North","tipo":"generador","tamano":60,"carriles":2}]}"#,
    )
    .unwrap();
    let ctx = egui::Context::default();
    let mut inspector = StreetInspector::default();
    frame(&mut inspector, &ctx, &document, vec![]);
    let (output, _) = frame_all(&mut inspector, &ctx, &document, vec![]);
    let rails: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Rect(r)
                if r.rect.width() > 250.0 && (3.0..=10.0).contains(&r.rect.height()) =>
            {
                Some(r.rect.center())
            }
            _ => None,
        })
        .collect();
    assert_eq!(rails.len(), 2);
    for (pos, change) in rails
        .into_iter()
        .zip([StreetChange::Generation(0.5), StreetChange::LaneChange(0.5)])
    {
        let edits = click_at(&mut inspector, &ctx, &document, pos);
        assert!(edits.contains(&StreetEdit::Update(0, change)), "{edits:?}");
    }
}

#[test]
fn lane_shortcuts_change_only_the_affected_physical_lanes() {
    use ca_core::traffic::LaneDirection::{Forward, Reverse};
    let document = MapDocument::parse(
        r#"{"calles":[{"nombre":"North","tipo":"generador",
        "tamano":60,"carriles":3,"laneDirections":[1,-1,1]}]}"#,
    )
    .unwrap();
    let ctx = egui::Context::default();
    let mut inspector = StreetInspector::default();
    frame(&mut inspector, &ctx, &document, vec![]);
    frame(&mut inspector, &ctx, &document, vec![]);
    let direction =
        |lane, direction| StreetEdit::Update(0, StreetChange::Direction { lane, direction });
    let (output, _) = frame_all(&mut inspector, &ctx, &document, vec![]);
    let arrow = egui::pos2(
        text_rect(&output, "Sentido").center().x,
        text_rect(&output, "2").center().y,
    );
    assert_eq!(
        click_at(&mut inspector, &ctx, &document, arrow),
        [direction(1, Forward)]
    );
    let mut click = |text| click_text(&mut inspector, &ctx, &document, text);
    assert_eq!(click("Adelante"), [direction(1, Forward)]);
    assert_eq!(
        click("Dos sentidos"),
        [direction(0, Reverse), direction(1, Forward)]
    );
    assert_eq!(
        click("Invertir todos"),
        [
            direction(0, Reverse),
            direction(1, Forward),
            direction(2, Reverse)
        ]
    );
    assert_eq!(
        click("+"),
        [StreetEdit::Update(
            0,
            StreetChange::Dimensions {
                lanes: 4,
                length: 60
            }
        )]
    );
}

#[test]
fn edit_session_has_enter_save_and_cancel_controls() {
    let ctx = egui::Context::default();
    let mut inspector = StreetInspector::default();
    let mut document =
        MapDocument::parse(r#"{"calles":[{"nombre":"A","tipo":"conexion","tamano":10}]}"#).unwrap();
    frame(&mut inspector, &ctx, &document, vec![]);
    frame(&mut inspector, &ctx, &document, vec![]);
    let edits = click_text(&mut inspector, &ctx, &document, "Editar posición y ángulo");
    assert_eq!(edits, [StreetEdit::BeginSession(0)]);
    document.edit_streets(edits[0].clone()).unwrap();
    frame(&mut inspector, &ctx, &document, vec![]);
    assert_eq!(
        click_text(&mut inspector, &ctx, &document, "Guardar"),
        [StreetEdit::SaveSession]
    );
    assert_eq!(
        click_text(&mut inspector, &ctx, &document, "Cancelar"),
        [StreetEdit::CancelSession]
    );
}

#[test]
fn inspector_converts_a_street_to_bezier_and_translates_overlap_errors() {
    use ca_core::bezier::BezierChange;
    let ctx = egui::Context::default();
    let mut inspector = StreetInspector::default();
    let document =
        MapDocument::parse(r#"{"calles":[{"nombre":"A","tipo":"conexion","tamano":10}]}"#).unwrap();
    frame(&mut inspector, &ctx, &document, vec![]);
    frame(&mut inspector, &ctx, &document, vec![]);
    let edits = click_text(&mut inspector, &ctx, &document, "Convertir a Bézier");
    assert_eq!(
        edits,
        [StreetEdit::Update(
            0,
            StreetChange::Bezier(BezierChange::Convert)
        )]
    );
    let shell = Shell::load(None);
    let message = ca_app::inspector::geometry_error_message(
        &shell,
        ca_core::streets::StreetError("bezier.overlap"),
    );
    assert_eq!(
        message,
        "La curva superpone carriles. Reduzca la curvatura o mueva los puntos."
    );
}

#[test]
fn inspector_can_add_an_anchor_and_remove_the_selected_curve_point() {
    use ca_core::bezier::{BezierChange, CurvePoint};
    let ctx = egui::Context::default();
    let mut inspector = StreetInspector::default();
    let mut document =
        MapDocument::parse(r#"{"calles":[{"nombre":"A","tipo":"conexion","tamano":10}]}"#).unwrap();
    document
        .edit_streets(StreetEdit::Update(
            0,
            StreetChange::Bezier(BezierChange::Convert),
        ))
        .unwrap();
    frame(&mut inspector, &ctx, &document, vec![]);
    frame(&mut inspector, &ctx, &document, vec![]);
    let edits = click_text(&mut inspector, &ctx, &document, "Dividir tramo");
    assert_eq!(
        edits,
        [StreetEdit::Update(
            0,
            StreetChange::Bezier(BezierChange::Split(0, 0.5))
        )]
    );
    for edit in edits {
        document.edit_streets(edit).unwrap();
    }
    assert_eq!(inspector.curve_point(), Some(CurvePoint::Anchor(0)));
    let edits = click_text(&mut inspector, &ctx, &document, "Eliminar punto");
    assert_eq!(
        edits,
        [StreetEdit::Update(
            0,
            StreetChange::Bezier(BezierChange::Remove(CurvePoint::Anchor(0)))
        )]
    );
    for edit in edits {
        document.edit_streets(edit).unwrap();
    }
    assert_eq!(document.layout().len(), 1);
    assert_eq!(
        document.layout()[0]
            .bezier
            .as_ref()
            .unwrap()
            .sections()
            .len(),
        1
    );
}

#[test]
fn roundabout_cell_count_and_radius_are_read_only() {
    let document = MapDocument::parse(
        r#"{"calles":[{
        "nombre":"Ring","tipo":"conexion","geometryType":"roundabout",
        "x":100,"y":200,"innerRadius":5,"startAngle":30,"angulo":30,
        "tamano":9,"carriles":2,"probabilidadSaltoDeCarril":0.12
    }]}"#,
    )
    .unwrap();
    let ctx = egui::Context::default();
    let mut inspector = StreetInspector::default();
    frame(&mut inspector, &ctx, &document, vec![]);
    let (output, _) = frame(&mut inspector, &ctx, &document, vec![]);
    text_rect(&output, "Radio interior");
    for value in ["9", "5"] {
        assert!(click_text(&mut inspector, &ctx, &document, value).is_empty());
        let (_, edits) = frame_all(
            &mut inspector,
            &ctx,
            &document,
            vec![Event::Text("99".into())],
        );
        assert!(edits.is_empty());
    }
    assert!(inspector.finish(&ctx, &document).unwrap().is_none());
}

fn frame(
    inspector: &mut StreetInspector,
    ctx: &egui::Context,
    document: &MapDocument,
    events: Vec<Event>,
) -> (egui::FullOutput, Option<StreetEdit>) {
    let (output, edits) = frame_all(inspector, ctx, document, events);
    (output, edits.into_iter().next())
}

fn frame_all(
    inspector: &mut StreetInspector,
    ctx: &egui::Context,
    document: &MapDocument,
    events: Vec<Event>,
) -> (egui::FullOutput, Vec<StreetEdit>) {
    let mut edits = Vec::new();
    let output = ctx.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1100.0, 850.0),
            )),
            events,
            ..Default::default()
        },
        |ctx| {
            edits = inspector
                .show(ctx, document, Some(0), &Shell::load(None))
                .edits;
        },
    );
    (output, edits)
}

fn click_text(
    inspector: &mut StreetInspector,
    ctx: &egui::Context,
    document: &MapDocument,
    text: &str,
) -> Vec<StreetEdit> {
    let (output, _) = frame_all(inspector, ctx, document, vec![]);
    let pos = text_rect(&output, text).center();
    click_at(inspector, ctx, document, pos)
}

fn click_at(
    inspector: &mut StreetInspector,
    ctx: &egui::Context,
    document: &MapDocument,
    pos: egui::Pos2,
) -> Vec<StreetEdit> {
    let mut edits = Vec::new();
    for pressed in [true, false] {
        edits.extend(
            frame_all(
                inspector,
                ctx,
                document,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            )
            .1,
        );
    }
    edits
}

#[test]
fn changing_focus_commits_the_pending_dimension_without_losing_a_switch_click() {
    for target in ["6", "Generar"] {
        let mut document = MapDocument::parse(
            r#"{"calles":[{
            "nombre":"North","tipo":"generador","tamano":6,"carriles":2
        }]}"#,
        )
        .unwrap();
        let ctx = egui::Context::default();
        let mut inspector = StreetInspector::default();
        frame(&mut inspector, &ctx, &document, vec![]);
        frame(&mut inspector, &ctx, &document, vec![]);
        click_text(&mut inspector, &ctx, &document, "2");
        frame(
            &mut inspector,
            &ctx,
            &document,
            vec![
                Event::Key {
                    key: egui::Key::A,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::COMMAND,
                },
                Event::Text("10".into()),
            ],
        );
        let edits = if target == "Generar" {
            let (output, _) = frame_all(&mut inspector, &ctx, &document, vec![]);
            let switch = egui::pos2(
                text_rect(&output, "Generar").center().x,
                text_rect(&output, "1").center().y,
            );
            click_at(&mut inspector, &ctx, &document, switch)
        } else {
            click_text(&mut inspector, &ctx, &document, target)
        };
        assert!(
            edits.contains(&StreetEdit::Update(
                0,
                StreetChange::Dimensions {
                    lanes: 10,
                    length: 6
                }
            )),
            "{target}: {edits:?}"
        );
        if target == "Generar" {
            assert!(
                edits.contains(&StreetEdit::Update(
                    0,
                    StreetChange::LaneGeneration {
                        lane: 0,
                        enabled: false
                    }
                )),
                "{edits:?}"
            );
        }
        for edit in edits {
            document.edit_streets(edit).unwrap();
        }
        assert_eq!(document.model().streets()[0].config().carriles, 10);
    }
}

fn text_rect(output: &egui::FullOutput, text: &str) -> egui::Rect {
    output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(s) if s.galley.job.text == text => Some(s.visual_bounding_rect()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing text: {text}"))
}

#[test]
fn typing_ten_lanes_does_not_apply_the_destructive_one_lane_prefix() {
    let mut document = MapDocument::parse(
        r#"{"calles":[{
        "nombre":"North","tipo":"generador","tamano":6,"carriles":2,
        "laneDirections":[1,-1],"laneGenerationEnabled":[true,false]
    }]}"#,
    )
    .unwrap();
    document
        .model_mut()
        .toggle_vehicle(ca_core::cell_index::CellRef {
            street: 0,
            lane: 1,
            index: 1,
        });
    let ctx = egui::Context::default();
    let mut inspector = StreetInspector::default();
    frame(&mut inspector, &ctx, &document, vec![]);
    let (output, _) = frame(&mut inspector, &ctx, &document, vec![]);
    let pos = text_rect(&output, "2").center();
    for pressed in [true, false] {
        frame(
            &mut inspector,
            &ctx,
            &document,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    }
    for events in [
        vec![
            Event::Key {
                key: egui::Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            },
            Event::Text("1".into()),
        ],
        vec![Event::Text("0".into())],
    ] {
        assert_eq!(frame(&mut inspector, &ctx, &document, events).1, None);
    }
    let (_, edit) = frame(
        &mut inspector,
        &ctx,
        &document,
        vec![Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
    );
    assert_eq!(
        edit,
        Some(StreetEdit::Update(
            0,
            StreetChange::Dimensions {
                lanes: 10,
                length: 6
            }
        ))
    );
    document.edit_streets(edit.unwrap()).unwrap();
    assert_eq!(
        document.model().streets()[0].lane_direction(1),
        ca_core::traffic::LaneDirection::Reverse
    );
    assert_eq!(
        document.model().streets()[0]
            .config()
            .lane_generation_enabled[1],
        Some(false)
    );
    assert_eq!(document.model().streets()[0].cells()[7], 1);

    // Resume commits a complete focused dimension before ending the edit.
    let (output, _) = frame(&mut inspector, &ctx, &document, vec![]);
    let pos = text_rect(&output, "6").center();
    for pressed in [true, false] {
        frame(
            &mut inspector,
            &ctx,
            &document,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    }
    assert_eq!(
        frame(
            &mut inspector,
            &ctx,
            &document,
            vec![
                Event::Key {
                    key: egui::Key::A,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::COMMAND
                },
                Event::Text("8".into()),
            ]
        )
        .1,
        None
    );
    let mut finished = None;
    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1100.0, 850.0),
            )),
            ..Default::default()
        },
        |ctx| {
            // App handles Resume before drawing the inspector in this same frame.
            finished = inspector.finish(ctx, &document).unwrap();
            let response = inspector.show(ctx, &document, Some(0), &Shell::load(None));
            assert!(
                response.edits.is_empty(),
                "Resume must not emit a second edit"
            );
            assert!(!response.editing, "Resume must not enter edit pause again");
        },
    );
    assert_eq!(
        finished,
        Some(StreetEdit::Update(
            0,
            StreetChange::Dimensions {
                lanes: 10,
                length: 8
            }
        ))
    );
    assert_eq!(
        frame(&mut inspector, &ctx, &document, vec![]).1,
        None,
        "the inspector frame after Resume must not emit the same edit again"
    );
}

#[test]
fn invalid_length_shows_a_translated_reason_and_keeps_the_document() {
    let document =
        MapDocument::parse(r#"{"calles":[{"nombre":"North","tipo":"conexion","tamano":6}]}"#)
            .unwrap();
    let ctx = egui::Context::default();
    let mut inspector = StreetInspector::default();
    frame(&mut inspector, &ctx, &document, vec![]);
    let (output, _) = frame(&mut inspector, &ctx, &document, vec![]);
    let pos = text_rect(&output, "6").center();
    for pressed in [true, false] {
        frame(
            &mut inspector,
            &ctx,
            &document,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    }
    let (_, edit) = frame(
        &mut inspector,
        &ctx,
        &document,
        vec![
            Event::Key {
                key: egui::Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            },
            Event::Text("0".into()),
        ],
    );
    assert_eq!(edit, None);
    let (output, _) = frame(&mut inspector, &ctx, &document, vec![]);
    text_rect(&output, "Use un número entero de celdas entre 1 y 2500.");
    assert_eq!(document.model().streets()[0].config().tamano, 6);
}

#[test]
fn structural_edits_block_steps_until_explicit_resume() {
    use ca_app::inspector::EditPause;
    let mut pause = EditPause::default();
    let mut playing = true;
    pause.begin(&mut playing);
    assert!(!playing);
    assert!(!pause.can_step(playing));
    pause.resume(&mut playing);
    assert!(playing);
    playing = false; // A normal Pause after Resume permits manual steps.
    assert!(pause.can_step(playing));
}

#[test]
fn selecting_a_street_opens_exact_fields_and_name_edits_apply_immediately() {
    let document =
        MapDocument::parse(r#"{"calles":[{"nombre":"North","tipo":"generador","tamano":6}]}"#)
            .unwrap();
    let ctx = egui::Context::default();
    let mut inspector = StreetInspector::default();
    frame(&mut inspector, &ctx, &document, vec![]);
    let (output, _) = frame(&mut inspector, &ctx, &document, vec![]);
    text_rect(&output, "Inspector de calle");
    text_rect(&output, "Generar");
    let pos = text_rect(&output, "North").center();
    for pressed in [true, false] {
        frame(
            &mut inspector,
            &ctx,
            &document,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    }
    let (_, edit) = frame(
        &mut inspector,
        &ctx,
        &document,
        vec![
            Event::Key {
                key: egui::Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            },
            Event::Text("South".into()),
        ],
    );
    assert_eq!(
        edit,
        Some(StreetEdit::Update(0, StreetChange::Name("South".into())))
    );
}
