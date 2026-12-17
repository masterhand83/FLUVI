use ca_app::{
    control_panel::{ControlPanel, PanelAction},
    shell::Shell,
    transport::TransportControls,
};
use ca_core::map_json::MapDocument;
use eframe::egui;

#[test]
fn tools_work_with_map_constructor_open() {
    let ctx = egui::Context::default();
    let path = std::env::temp_dir().join(format!("fluvi-tools-{}.json", std::process::id()));
    ca_app::shell::Preferences::default().save(&path).unwrap();
    let mut shell = Shell::load(Some(path.clone()));
    let document = MapDocument::empty();
    let mut labels = Default::default();
    let mut render = |events| {
        let mut action = None;
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100., 1200.),
                )),
                events,
                ..Default::default()
            },
            |ctx| {
                action = ControlPanel {
                    labels: &mut labels,
                    vehicle_heat: false,
                    metrics: &mut Default::default(),
                    document: &document,
                    map: None,
                    connections: None,
                    saved_connections: &mut Default::default(),
                    transport: &mut Default::default(),
                    scenarios: &mut Default::default(),
                    tool_status: Default::default(),
                    enabled: true,
                    files_ready: true,
                }
                .show(ctx, &mut shell);
            },
        );
        (output, action)
    };
    let text = |output: &egui::FullOutput, label: &str| {
        output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == label => {
                Some(text.visual_bounding_rect().center())
            }
            _ => None,
        })
    };
    render(vec![]);
    let (closed, _) = render(vec![]);
    let street = text(&closed, "Calle").unwrap();
    let roundabout = text(&closed, "Glorieta").unwrap();
    let rectangle = text(&closed, "Edificio rectangular").unwrap();
    let polygon = text(&closed, "Edificio irregular").unwrap();
    assert!(street.x < roundabout.x && (street.y - roundabout.y).abs() < 2.);
    assert!(rectangle.x < polygon.x && (rectangle.y - polygon.y).abs() < 2.);
    assert!(street.y < rectangle.y);
    assert!(text(&closed, "Etiquetas del mapa").is_none());

    let mut click = |label| {
        let (frame, _) = render(vec![]);
        let pos = text(&frame, label).unwrap_or_else(|| panic!("missing {label}"));
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        render(vec![egui::Event::PointerMoved(pos)]);
        render(vec![button(true)]);
        render(vec![button(false)])
    };
    let display = text(&closed, "Vista del mapa").unwrap();
    let (open, _) = click("Vista del mapa");
    assert!(text(&open, "Etiquetas del mapa").unwrap().y > display.y);

    assert!(matches!(
        click("Conectar calles").1,
        Some(PanelAction::Connection)
    ));
    let (constructor, _) = click("Constructor de Mapas");
    assert!(text(&constructor, "Mapa actual").is_some());
    assert!(
        matches!(click("Conectar calles").1, Some(PanelAction::Connection)),
        "Connect Streets must also work with Map Constructor open"
    );
    use ca_app::buildings::Tool;
    assert!(matches!(
        click("Edificio rectangular").1,
        Some(PanelAction::BuildingTool(Tool::Rectangle))
    ));
    assert!(matches!(
        click("Edificio irregular").1,
        Some(PanelAction::BuildingTool(Tool::Polygon))
    ));
    assert!(matches!(
        click("Colocar imagen de edificio").1,
        Some(PanelAction::UploadBuildingImage)
    ));
    assert!(matches!(
        click("Guardar mapa completo en PNG").1,
        Some(PanelAction::Screenshot)
    ));
    assert!(matches!(
        click("Imagen de referencia").1,
        Some(PanelAction::ReferenceImage)
    ));
    click("Simulación");
    assert!(matches!(
        click("Ajustar fecha y hora").1,
        Some(PanelAction::ScenarioTime)
    ));
    assert!(matches!(
        click("Editar tráfico por hora").1,
        Some(PanelAction::Profiles)
    ));
    click("Avanzado");
    assert!(matches!(
        click("Mostrar perfilador (F12)").1,
        Some(PanelAction::Profiler(true))
    ));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn customization_shows_presets_and_previews_the_current_virtual_time() {
    let path =
        std::env::temp_dir().join(format!("fluvi-customization-{}.json", std::process::id()));
    ca_app::shell::Preferences {
        panels_open: [false, false, false, false, false, false, true],
        ..Default::default()
    }
    .save(&path)
    .unwrap();
    let mut shell = Shell::load(Some(path.clone()));
    let ctx = egui::Context::default();
    let document = MapDocument::parse(
        r##"{"calles":[],"personalizacion":{"fondoMapa":{"preset":"custom","color":"#39a57c"}}}"##,
    )
    .unwrap();
    let mut output = None;
    for _ in 0..2 {
        output = Some(ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100., 1200.),
                )),
                ..Default::default()
            },
            |ctx| {
                ControlPanel {
                    labels: &mut Default::default(),
                    vehicle_heat: false,
                    metrics: &mut Default::default(),
                    document: &document,
                    map: None,
                    connections: None,
                    saved_connections: &mut Default::default(),
                    transport: &mut Default::default(),
                    scenarios: &mut Default::default(),
                    tool_status: Default::default(),
                    enabled: true,
                    files_ready: true,
                }
                .show_at(
                    ctx,
                    &mut shell,
                    ca_core::virtual_time::Clock::new(1, 0, 0, 0).unwrap(),
                );
            },
        ));
    }
    let shapes = output.unwrap().shapes;
    for label in [
        "Cielo",
        "Azul",
        "Guinda",
        "Gris",
        "Blanco",
        "Color personalizado",
        "Vista previa a la hora virtual",
        "Color de los bordes",
        "Color de la superficie",
        "Color de los separadores de carril",
    ] {
        assert!(
            shapes
                .iter()
                .any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == label)),
            "missing {label}"
        );
    }
    assert!(
        shapes
            .iter()
            .any(|s| matches!(&s.shape, egui::Shape::Rect(r)
        if r.fill == egui::Color32::from_rgb(26, 74, 56) && r.rect.height() == 28.))
    );
    std::fs::remove_file(path).unwrap();
}

#[test]
fn constructor_groups_map_files_and_can_collapse_saved_connections() {
    let path = std::env::temp_dir().join(format!("fluvi-panel-{}.json", std::process::id()));
    let prefs = ca_app::shell::Preferences {
        panels_open: [false, false, true, false, false, false, false],
        ..Default::default()
    };
    prefs.save(&path).unwrap();
    let mut shell = Shell::load(Some(path.clone()));
    let ctx = egui::Context::default();
    let document = MapDocument::empty();
    let mut transport = TransportControls::default();
    let mut saved_connections = Default::default();
    let mut render = |events| {
        let mut action = None;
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
                action = ControlPanel {
                    labels: &mut Default::default(),
                    vehicle_heat: false,
                    metrics: &mut Default::default(),
                    document: &document,
                    map: None,
                    connections: None,
                    saved_connections: &mut saved_connections,
                    transport: &mut transport,
                    scenarios: &mut Default::default(),
                    tool_status: Default::default(),
                    enabled: true,
                    files_ready: true,
                }
                .show(ctx, &mut shell);
            },
        );
        (output, action)
    };
    render(vec![]);
    let (output, _) = render(vec![]);
    fn find(shape: &egui::Shape, label: &str) -> Option<egui::Rect> {
        match shape {
            egui::Shape::Text(s) if s.galley.job.text == label => Some(s.visual_bounding_rect()),
            egui::Shape::Vec(shapes) => shapes.iter().find_map(|s| find(s, label)),
            _ => None,
        }
    }
    let find_text = |frame: &egui::FullOutput, label: &str| {
        frame.shapes.iter().find_map(|s| find(&s.shape, label))
    };
    let text = |label: &str| find_text(&output, label).unwrap_or_else(|| panic!("missing {label}"));
    let open = text("Abrir");
    let save = text("Guardar");
    let new = text("Nuevo");
    assert!(open.left() < 400.0);
    assert!(open.top() > text("Constructor de Mapas").bottom());
    assert!(open.bottom() < text("Configuración de Calles").top());
    assert!(open.right() < save.left() && save.right() < new.left());
    assert!((open.center().y - new.center().y).abs() < 2.);
    assert!(text("Mapa actual").center().y < open.center().y);
    let reference = text("Imagen de referencia");
    let saved = text("Conexiones guardadas (0)");
    assert!(open.bottom() < reference.top() && reference.bottom() < saved.top());
    let search = "Buscar por nombre de calle";
    assert!(text(search).center().y > saved.center().y);
    for label in ["Nuevo edificio", "Nueva calle", "Nueva conexión"] {
        assert!(find_text(&output, label).is_none(), "found {label}");
    }

    let mut click = |pos| {
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        render(vec![egui::Event::PointerMoved(pos), button(true)]);
        render(vec![button(false)])
    };
    let (closed, _) = click(saved.center());
    assert!(find_text(&closed, search).is_none());
    let (reopened, _) = click(saved.center());
    assert!(find_text(&reopened, search).is_some());
    assert!(matches!(click(open.center()).1, Some(PanelAction::Open)));
    std::fs::remove_file(path).unwrap();
}
