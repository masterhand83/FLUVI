//! Dev-only: cargo run -p ca-app --example street_inspector
//! Reload a case to discard edits. No production preferences or maps are opened.
use ca_app::{inspector::StreetInspector, shell::Shell};
use ca_core::map_json::MapDocument;
use eframe::egui::{self, Align2, Color32, RichText};
use serde_json::{Value, json};
use std::{fs, path::PathBuf};

const CASES: [&str; 5] = ["Demo data", "Worst case", "Empty", "One", "Curve"];

fn fixture(case: usize) -> MapDocument {
    let roads = match case {
        0 => json!([{"nombre":"University Avenue","tipo":"generador","x":110,"y":380,
            "angulo":-9,"tamano":64,"carriles":4,"laneDirections":[-1,-1,1,1],
            "probabilidadGeneracion":0.35,"probabilidadSaltoDeCarril":0.12}]),
        1 => json!([
            {"nombre":"Avenida de la Constitución de 1917 — Acceso norte","tipo":"generador",
             "tamano":2500,"carriles":10,"x":-999999.875,"y":1000000,"angulo":-179.9999999,
             "probabilidadGeneracion":0.3333333333333333,"probabilidadSaltoDeCarril":0.9999999999,
             "laneDirections":[-1,1,-1,1,-1,1,-1,1,-1,1],
             "laneGenerationEnabled":[false,false,false,false,false,false,false,false,false,true]},
            {"nombre":"Avenida de la Constitución de 1917 — Acceso sur","tipo":"generador",
             "tamano":42,"carriles":2,"laneGenerationEnabled":[false,false],
             "probabilidadGeneracion":1,"probabilidadSaltoDeCarril":0},
            {"nombre":"環状第七号線","tipo":"conexion","tamano":9,"carriles":2,
             "geometryType":"roundabout","innerRadius":5,"startAngle":30,"laneDirections":[1,-1]},
            {"nombre":"شارع الملك عبد العزيز","tipo":"devorador","tamano":28,"carriles":3,
             "laneDirections":[-1],"laneGenerationEnabled":[false]},
            {"nombre":"Đường Nguyễn Thị Minh Khai","tipo":"generador","tamano":50,
             "carriles":2,"probabilidadGeneracion":0.005,"probabilidadSaltoDeCarril":0.125},
            {"nombre":"  Bypass_Northbound_Interchange_042_Exit_B  ","tipo":"conexion","tamano":31},
            {"nombre":"","tipo":"conexion","tamano":10},
            {"nombre":"Queen & King\nService Road","tipo":"generador","tamano":15,"carriles":2},
            {"nombre":"🚲 Ciclovía 3","tipo":"conexion","tamano":35,"carriles":2},
            {"nombre":"M-30","tipo":"generador","tamano":2,"carriles":2,
             "probabilidadGeneracion":1,"probabilidadSaltoDeCarril":1}
        ]),
        2 => return MapDocument::empty(),
        3 => json!([{"nombre":"J","tipo":"generador","tamano":1,"carriles":1,
                    "probabilidadGeneracion":1,"probabilidadSaltoDeCarril":0}]),
        4 => {
            // Exercise both section and control limits within the sampler's work budget.
            let sections: Vec<_> = (0..128)
                .map(|i| {
                    let n = if i == 0 { 32 } else { 15 };
                    let controls: Vec<_> = (1..=n)
                        .map(|j| {
                            json!({
                                "x":80.0*(i as f64+j as f64/(n+1) as f64),"y":0
                            })
                        })
                        .collect();
                    json!({"controls":controls,"end":{"x":80*(i+1),"y":0}})
                })
                .collect();
            json!([{"nombre":"Eje Metropolitano","tipo":"conexion","tamano":2048,
                "x":0,"y":0,"endX":10240,"endY":0,"bezierSegments":sections}])
        }
        _ => unreachable!(),
    };
    MapDocument::parse(&json!({"calles":roads}).to_string()).expect("valid inspector fixture")
}

struct Lab {
    dir: PathBuf,
    shell: Shell,
    inspector: StreetInspector,
    map: MapDocument,
    case: usize,
    index: usize,
    spanish: bool,
    dark: bool,
    closed: bool,
}

impl Lab {
    fn new() -> Self {
        let dir = std::env::var_os("FLUVI_INSPECTOR_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/inspector-lab")
            });
        fs::create_dir_all(&dir).expect("create dev settings directory");
        let state: Value = fs::read(dir.join("case.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let case = (state["case"].as_u64().unwrap_or(0) as usize).min(CASES.len() - 1);
        let map = fixture(case);
        let index = (state["index"].as_u64().unwrap_or(0) as usize)
            .min(map.layout().len().saturating_sub(1));
        let mut lab = Self {
            dir,
            shell: Shell::load(None),
            inspector: StreetInspector::default(),
            map,
            case,
            index,
            spanish: state["es"] == true,
            dark: state["dark"] == true,
            closed: false,
        };
        lab.settings();
        lab
    }

    fn settings(&mut self) {
        let state = json!({"case":self.case,"index":self.index,"es":self.spanish,"dark":self.dark,
            "theme":if self.dark {"nord"}else{"nord-light"},"language":if self.spanish {"es"}else{"en"}});
        let path = self.dir.join("case.json");
        fs::write(&path, state.to_string()).expect("save dev selection");
        self.shell = Shell::load(Some(path));
    }
}

impl eframe::App for Lab {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.shell.update_fonts(ctx);
        self.shell.apply_theme(ctx);
        let narrow = ctx.content_rect().width() < 760.0;
        let mut pick = None;
        let mut changed = false;
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                if self.case == 1 {
                    let len = self.map.layout().len();
                    if ui.button("<").clicked() {
                        self.index = (self.index + len - 1) % len;
                        changed = true;
                    }
                    ui.label(format!("{}/{len}", self.index + 1));
                    if ui.button(">").clicked() {
                        self.index = (self.index + 1) % len;
                        changed = true;
                    }
                }
                changed |= ui.checkbox(&mut self.spanish, "ES").changed();
                changed |= ui.checkbox(&mut self.dark, "Dark").changed();
                if ui
                    .button(if ctx.zoom_factor() > 1.5 {
                        "1×"
                    } else {
                        "2×"
                    })
                    .clicked()
                {
                    ctx.set_zoom_factor(if ctx.zoom_factor() > 1.5 { 1.0 } else { 2.0 });
                }
            });
            if self.case == 2 {
                ui.label("No streets selected");
            }
            if self.closed && ui.button("Reopen").clicked() {
                self.closed = false;
            }
        });
        // In a narrow window the inspector reaches the bottom. Use its reserved top margin.
        let (anchor, offset) = if narrow {
            (Align2::CENTER_TOP, 40.0)
        } else {
            (Align2::CENTER_BOTTOM, -12.0)
        };
        egui::Area::new("fixtures".into())
            .order(egui::Order::Foreground)
            .anchor(anchor, [0.0, offset])
            .fade_in(false)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(Color32::from_gray(203))
                    .corner_radius(16)
                    .inner_margin(3)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.x = 1.0;
                        ui.spacing_mut().button_padding.x = if narrow { 4.0 } else { 10.0 };
                        ui.horizontal(|ui| {
                            for (i, label) in CASES.iter().enumerate() {
                                let fill = if i == self.case {
                                    Color32::WHITE
                                } else {
                                    Color32::TRANSPARENT
                                };
                                let button = egui::Button::new(
                                    RichText::new(*label)
                                        .size(12.0)
                                        .color(Color32::from_gray(25)),
                                )
                                .fill(fill)
                                .stroke(egui::Stroke::NONE)
                                .corner_radius(14);
                                if ui.add(button).clicked() {
                                    pick = Some(i);
                                }
                            }
                        });
                    });
            });
        if let Some(case) = pick {
            self.case = case;
            self.index = 0;
            self.map = fixture(case);
            changed = true;
        }
        if changed {
            self.closed = false;
            self.inspector = StreetInspector::default();
            ctx.memory_mut(|m| m.stop_text_input());
            self.settings();
            ctx.request_repaint();
        }
        let selected = (!self.closed && self.case != 2).then_some(self.index);
        let response = self.inspector.show(ctx, &self.map, selected, &self.shell);
        self.closed |= response.closed;
        for edit in response.edits {
            if let Err(e) = self.map.edit_streets(edit) {
                eprintln!("{e:?}");
            }
            ctx.request_repaint();
        }
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 850.0])
            .with_min_inner_size([320.0, 240.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Street inspector · Data lab",
        options,
        Box::new(|_| Ok(Box::new(Lab::new()))),
    )
}
