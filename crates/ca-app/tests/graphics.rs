use ca_app::{graphics::ExportQuality, shell::Preferences};

#[test]
fn export_quality_survives_restart_and_invalid_values_fall_back_to_balance() {
    let path = std::env::temp_dir().join(format!("fluvi-graphics-{}.json", std::process::id()));
    assert_eq!(
        Preferences::default().export_quality,
        ExportQuality::Balance
    );
    for (quality, code, width) in [
        (ExportQuality::Performance, "performance", 1600),
        (ExportQuality::Balance, "balance", 1600),
        (ExportQuality::Quality, "quality", 2400),
        (ExportQuality::Ultraquality, "ultraquality", 3200),
    ] {
        let prefs = Preferences {
            export_quality: quality,
            ..Default::default()
        };
        prefs.save(&path).unwrap();
        let saved: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved["export_quality"], code);
        let (loaded, warning) = Preferences::load(&path);
        assert!(!warning);
        assert_eq!(loaded.export_quality, quality);
        assert_eq!(quality.width(), width);
    }
    std::fs::write(&path, r#"{"export_quality":"unknown","dark_mode":true}"#).unwrap();
    let (loaded, warning) = Preferences::load(&path);
    assert!(warning);
    assert_eq!(loaded.export_quality, ExportQuality::Balance);
    assert!(loaded.dark_mode);
    std::fs::write(&path, "{}").unwrap();
    let (loaded, warning) = Preferences::load(&path);
    assert!(!warning);
    assert_eq!(loaded.export_quality, ExportQuality::Balance);
    std::fs::remove_file(path).unwrap();
}

fn shell_frame(
    ctx: &eframe::egui::Context,
    shell: &mut ca_app::shell::Shell,
    events: Vec<eframe::egui::Event>,
) -> eframe::egui::FullOutput {
    use eframe::egui;
    ctx.style_mut(|style| style.animation_time = 0.);
    ctx.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000., 800.),
            )),
            events,
            ..Default::default()
        },
        |ctx| {
            shell.sidebar(ctx);
            shell.overlays(ctx);
        },
    )
}

fn click_label(ctx: &eframe::egui::Context, shell: &mut ca_app::shell::Shell, label: &str) {
    use eframe::egui;
    shell_frame(ctx, shell, vec![]);
    let frame = shell_frame(ctx, shell, vec![]);
    let position = frame
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.job.text == label => {
                Some(text.pos + text.galley.size() * 0.5)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing {label}"));
    for pressed in [true, false] {
        shell_frame(
            ctx,
            shell,
            vec![
                egui::Event::PointerMoved(position),
                egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
    }
}

#[test]
fn advanced_settings_has_graphics_controls_that_save_the_selected_quality() {
    let path = std::env::temp_dir().join(format!("fluvi-graphics-ui-{}.json", std::process::id()));
    let mut shell = ca_app::shell::Shell::load(Some(path.clone()));
    let mut prefs = shell.preferences().clone();
    prefs.panels_open = [false, false, false, false, false, false, true];
    shell.set_preferences(prefs).unwrap();
    let ctx = eframe::egui::Context::default();
    shell_frame(&ctx, &mut shell, vec![]);
    let sidebar = shell_frame(&ctx, &mut shell, vec![]);
    assert!(!sidebar.shapes.iter().any(|s| matches!(
        &s.shape, eframe::egui::Shape::Text(t)
        if ["Tema", "Fuentes", "Fuente de la interfaz"].contains(&t.galley.text())
    )));
    let text_rect = |label: &str| {
        sidebar
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                eframe::egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.visual_bounding_rect())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {label}"))
    };
    let gap = text_rect("Sobre FLUVI").top() - text_rect("Personalización").bottom();
    assert!((0.0..48.0).contains(&gap), "unused section space: {gap}");
    assert!(text_rect("Activador de Celdas").bottom() > 720.);
    assert!(text_rect("Configuración avanzada").bottom() < 800.);
    click_label(&ctx, &mut shell, "Configuración avanzada");
    let frame = shell_frame(&ctx, &mut shell, vec![]);
    for label in [
        "Configuración de la aplicación",
        "Fuentes",
        "Fuente de la interfaz",
        "Oxanium (incluida)",
        "Gráficos",
    ] {
        assert!(
            frame.shapes.iter().any(
                |s| matches!(&s.shape, eframe::egui::Shape::Text(t) if t.galley.job.text == label)
            ),
            "{label}"
        );
    }
    click_label(&ctx, &mut shell, "Configuración de la aplicación");
    let frame = shell_frame(&ctx, &mut shell, vec![]);
    for label in [
        "Calidad de exportación",
        "Rendimiento",
        "Equilibrio",
        "Calidad",
        "Ultracalidad",
    ] {
        assert!(
            frame.shapes.iter().any(
                |s| matches!(&s.shape, eframe::egui::Shape::Text(t) if t.galley.job.text == label)
            ),
            "{label}"
        );
    }
    click_label(&ctx, &mut shell, "Calidad");
    assert_eq!(shell.preferences().export_quality, ExportQuality::Quality);
    assert_eq!(
        Preferences::load(&path).0.export_quality,
        ExportQuality::Quality
    );
    std::fs::remove_file(path).unwrap();
}

#[test]
fn app_settings_theme_picker_applies_and_saves_a_light_variant() {
    let path = std::env::temp_dir().join(format!("fluvi-theme-picker-{}.json", std::process::id()));
    let mut shell = ca_app::shell::Shell::load(Some(path.clone()));
    let ctx = eframe::egui::Context::default();
    click_label(&ctx, &mut shell, "Configuración avanzada");
    click_label(&ctx, &mut shell, "Default");
    click_label(&ctx, &mut shell, "Monokai Light");
    shell_frame(&ctx, &mut shell, vec![]);
    assert_eq!(shell.preferences().theme, "monokai-light");
    assert_eq!(Preferences::load(&path).0.theme, "monokai-light");
    assert!(!ctx.style().visuals.dark_mode);
    assert_eq!(
        ctx.style().visuals.panel_fill,
        eframe::egui::Color32::from_rgb(250, 250, 245)
    );
    std::fs::remove_file(path).unwrap();
}

#[test]
fn road_resolution_is_separate_from_export_quality_and_is_not_saved() {
    use ca_app::shell::{Language, Shell};
    use ca_gpu::RoadResolution;
    let path = std::env::temp_dir().join(format!("fluvi-road-quality-{}.json", std::process::id()));
    let mut shell = Shell::load(Some(path.clone()));
    let mut prefs = shell.preferences().clone();
    prefs.language = Language::English;
    shell.set_preferences(prefs).unwrap();
    let mut shell = Shell::load(Some(path.clone()));
    let ctx = eframe::egui::Context::default();
    click_label(&ctx, &mut shell, "Advanced settings");
    click_label(&ctx, &mut shell, "App settings");
    click_label(&ctx, &mut shell, "Balanced (0.5 px)");
    click_label(&ctx, &mut shell, "Performance (1 px)");
    assert_eq!(
        shell.road_appearance.resolution,
        RoadResolution::Performance
    );
    assert_eq!(shell.preferences().export_quality, ExportQuality::Balance);
    assert_eq!(
        Shell::load(Some(path.clone())).road_appearance.resolution,
        RoadResolution::Balanced
    );
    std::fs::remove_file(path).unwrap();
}
