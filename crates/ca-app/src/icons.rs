//! UI icons share one texture cache for Remix and bundled drawing symbols.
use eframe::egui;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Expand,
    Collapse,
    ChevronUp,
    About,
    Tools,
    Constructor,
    Streets,
    Scenarios,
    Metrics,
    Occupancy,
    NetChange,
    Moving,
    Flow,
    Entropy,
    Heat,
    MapPin,
    Customization,
    Settings,
    Information,
    Guide,
    CellDetection,
    DarkMode,
    Sidebar,
    Play,
    Pause,
    Step,
    More,
    Road,
    Roundabout,
    Connection,
    RectangleBuilding,
    PolygonBuilding,
    BuildingImage,
    Eye,
    Time,
    Vehicle,
    NextChange,
    Download,
    OpenFile,
    NewFile,
    Library,
    LaneBlock,
    Flood,
    Pothole,
    Worker,
    Tree,
    Cone,
    Rain,
    Trash,
}

impl Icon {
    pub const ALL: [Self; 49] = [
        Self::Expand,
        Self::Collapse,
        Self::ChevronUp,
        Self::About,
        Self::Tools,
        Self::Constructor,
        Self::Streets,
        Self::Scenarios,
        Self::Metrics,
        Self::Occupancy,
        Self::NetChange,
        Self::Moving,
        Self::Flow,
        Self::Entropy,
        Self::Heat,
        Self::MapPin,
        Self::Customization,
        Self::Settings,
        Self::Information,
        Self::Guide,
        Self::CellDetection,
        Self::DarkMode,
        Self::Sidebar,
        Self::Play,
        Self::Pause,
        Self::Step,
        Self::More,
        Self::Road,
        Self::Roundabout,
        Self::Connection,
        Self::RectangleBuilding,
        Self::PolygonBuilding,
        Self::BuildingImage,
        Self::Eye,
        Self::Time,
        Self::Vehicle,
        Self::NextChange,
        Self::Download,
        Self::OpenFile,
        Self::NewFile,
        Self::Library,
        Self::LaneBlock,
        Self::Flood,
        Self::Pothole,
        Self::Worker,
        Self::Tree,
        Self::Cone,
        Self::Rain,
        Self::Trash,
    ];

    fn svg_parts(self) -> (&'static str, &'static str, &'static str) {
        use icondata_ri::*;
        fn outline(body: &'static str) -> (&'static str, &'static str, &'static str) {
            (
                "0 0 24 24",
                body,
                r#"fill="none" stroke="white" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round""#,
            )
        }

        let data: icondata_core::Icon = match self {
            Self::Expand => RiArrowRightSArrowsLine,
            Self::Collapse => RiArrowDownSArrowsLine,
            Self::ChevronUp => RiArrowUpSArrowsLine,
            Self::About => RiInformationSystemLine,
            Self::Tools => RiToolsDesignLine,
            Self::Constructor => RiRoadMapMapLine,
            Self::Streets => RiSettings3SystemLine,
            Self::Scenarios => RiMovieMediaLine,
            Self::Metrics => RiBarChartBusinessLine,
            Self::Occupancy => RiGridDesignLine,
            Self::NetChange => RiPulseHealthMedicalLine,
            Self::Moving => RiDashboard3DeviceLine,
            Self::Flow => RiArrowLeftRightArrowsLine,
            Self::Entropy => RiNodeTreeEditor,
            Self::Heat => RiTempHotWeatherLine,
            Self::MapPin => RiMapPin2MapLine,
            Self::Customization => RiPaletteDesignLine,
            Self::Settings => RiSettings3SystemLine,
            Self::Information => RiBookOpenDocumentLine,
            Self::Guide => RiBookReadDocumentLine,
            Self::CellDetection => RiGridDesignLine,
            Self::DarkMode => RiMoonWeatherLine,
            Self::Sidebar => RiSideBarSystemLine,
            Self::Play => RiPlayMediaFill,
            Self::Pause => RiPauseMediaFill,
            Self::Step => RiSkipForwardMediaFill,
            Self::More => RiMoreSystemLine,
            Self::Eye => RiEyeSystemLine,
            Self::Time => RiTimeSystemLine,
            Self::Vehicle => {
                return outline(
                    r#"<path d="M5 16v2m14-2v2M4 16v-5l2-5h12l2 5v5H4zm0-5h16M7 13h1m8 0h1"/>"#,
                );
            }
            Self::NextChange => {
                return outline(r#"<path d="M4 12h13m-5-5 5 5-5 5m7-10v10"/>"#);
            }
            Self::Download => RiDownload2SystemLine,
            Self::OpenFile => RiFolderOpenDocumentLine,
            Self::NewFile => RiFileAddDocumentLine,
            Self::Library => return outline(r#"<path d="M3 4h12v16H3zm4 4h4m-4 4h4m7-7 3 14"/>"#),
            Self::LaneBlock => {
                return outline(r#"<path d="M4 8h16v7H4zm2 7v4m12-4v4M6 14l5-6m2 7 6-7"/>"#);
            }
            Self::Flood => {
                return outline(
                    r#"<path d="M2 9c3 0 3-3 6-3s3 3 6 3 3-3 6-3h2M2 16c3 0 3-3 6-3s3 3 6 3 3-3 6-3h2"/>"#,
                );
            }
            Self::Pothole => {
                return outline(r#"<path d="m3 13 5-6 4 1 5-2 4 7-5 5-9-1zm5 0 3 1 4-3 2 2"/>"#);
            }
            Self::Worker => {
                return outline(r#"<path d="M3 15h18v3H3zm2 0a7 7 0 0 1 14 0M12 7v5"/>"#);
            }
            Self::Tree => return outline(r#"<path d="m12 3 5 7h-2l4 6H5l4-6H7zm0 13v5"/>"#),
            Self::Cone => {
                return outline(
                    r#"<path d="m10 4-5 14m9-14 5 14M10 4h4m-6 7h8m-9 4h10M3 18h18v3H3z"/>"#,
                );
            }
            Self::Rain => {
                return outline(
                    r#"<path d="M6 15a4 4 0 1 1 1-8 5 5 0 0 1 10 0 4 4 0 1 1 1 8M9 15l-2 4m7-4-2 4m7-4-2 4"/>"#,
                );
            }
            Self::Trash => {
                return outline(r#"<path d="M4 6h16M9 6V3h6v3M6 6l1 14h10l1-14m-8 4v6m4-6v6"/>"#);
            }
            Self::Road => return outline(r#"<path d="M7 3 4 21M17 3l3 18M12 3v4m0 3v4m0 3v4"/>"#),
            Self::Roundabout => {
                return outline(
                    r#"<circle cx="12" cy="12" r="8"/><path d="m17 12-2 3M7 12l2-3m3-6v4m0 10v4"/>"#,
                );
            }
            Self::Connection => {
                return outline(
                    r#"<circle cx="5" cy="17" r="2"/><path d="M7 17h4a3 3 0 0 0 3-3V9a3 3 0 0 1 3-3h4m-3-3 3 3-3 3"/>"#,
                );
            }
            Self::RectangleBuilding => {
                return outline(
                    r#"<rect x="4" y="5" width="16" height="14" rx="1"/><path d="M8 10h2m4 0h2m-8 4h2m4 0h2"/>"#,
                );
            }
            Self::PolygonBuilding => {
                return outline(
                    r#"<path d="m3 9 8-5 9 3 1 11-11 3-6-4Z"/><circle cx="11" cy="4" r="1"/><circle cx="21" cy="18" r="1"/>"#,
                );
            }
            Self::BuildingImage => {
                return outline(
                    r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="m4 17 5-5 3 3 4-5 4 5"/><circle cx="8" cy="8" r="1"/>"#,
                );
            }
        };
        (
            data.view_box.unwrap_or("0 0 24 24"),
            data.data,
            r#"fill="white" color="white""#,
        )
    }

    pub fn section(section: &str) -> Option<Self> {
        match section {
            "about" => Some(Self::About),
            "tools" => Some(Self::Tools),
            "constructor" => Some(Self::Constructor),
            "streetSettings" => Some(Self::Streets),
            "scenarios" => Some(Self::Scenarios),
            "metrics" => Some(Self::Metrics),
            "customization" => Some(Self::Customization),
            _ => None,
        }
    }

    /// Rasterize trusted icon paths once. White pixels are tinted at paint time.
    /// A fixed 4x backing size stays sharp across normal desktop display scales.
    pub fn rasterize(self) -> egui::ColorImage {
        let (view_box, body, paint) = self.svg_parts();
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="{view_box}" {paint}>{body}</svg>"#,
        );
        let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default())
            .expect("valid bundled icon");
        let mut pixmap = resvg::tiny_skia::Pixmap::new(64, 64).expect("small icon image");
        resvg::render(
            &tree,
            resvg::tiny_skia::Transform::from_scale(64.0 / 24.0, 64.0 / 24.0),
            &mut pixmap.as_mut(),
        );
        egui::ColorImage::new(
            [64, 64],
            pixmap
                .data()
                .as_chunks::<4>()
                .0
                .iter()
                .map(|pixel| {
                    egui::Color32::from_rgba_premultiplied(pixel[0], pixel[1], pixel[2], pixel[3])
                })
                .collect(),
        )
    }

    pub fn image(self, ctx: &egui::Context) -> egui::Image<'static> {
        let cache_id = egui::Id::new("remix-icons");
        let cached = ctx.data_mut(|data| {
            data.get_temp_mut_or_default::<IconTextures>(cache_id)
                .0
                .get(&self)
                .cloned()
        });
        let texture = cached.unwrap_or_else(|| {
            // load_texture also locks the context. Never call it inside data_mut.
            let texture = ctx.load_texture(
                format!("remix-{self:?}"),
                self.rasterize(),
                egui::TextureOptions::LINEAR,
            );
            ctx.data_mut(|data| {
                data.get_temp_mut_or_default::<IconTextures>(cache_id)
                    .0
                    .insert(self, texture.clone());
            });
            texture
        });
        egui::Image::new((texture.id(), egui::vec2(16., 16.)))
    }
}

#[derive(Clone, Default)]
struct IconTextures(HashMap<Icon, egui::TextureHandle>);

pub fn button(ui: &mut egui::Ui, icon: Icon, text: impl Into<egui::WidgetText>) -> egui::Response {
    ui.add(
        egui::Button::image_and_text(icon.image(ui.ctx()), text)
            .image_tint_follows_text_color(true),
    )
}

pub fn icon_button(ui: &mut egui::Ui, icon: Icon, label: &str, enabled: bool) -> egui::Response {
    let button = egui::Button::image(icon.image(ui.ctx()))
        .image_tint_follows_text_color(true)
        .min_size(egui::vec2(28., 0.));
    let response = ui.add_enabled(enabled, button);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, response.enabled(), label)
    });
    response.on_hover_text(label).on_disabled_hover_text(label)
}

pub fn section_button(ui: &mut egui::Ui, icon: Icon, open: bool, text: String) -> egui::Response {
    let arrow = if open { Icon::Collapse } else { Icon::Expand };
    ui.scope(|ui| {
        let visuals = ui.visuals_mut();
        let accent = visuals.hyperlink_color;
        let base = visuals.widgets.inactive.bg_fill;
        let fill = if open {
            base.lerp_to_gamma(accent, 0.17)
        } else {
            base
        };
        let foreground = visuals.text_color();
        let border = if open {
            accent
        } else {
            visuals.widgets.noninteractive.bg_stroke.color
        };
        for (widget, background, edge) in [
            (&mut visuals.widgets.inactive, fill, border),
            (
                &mut visuals.widgets.hovered,
                fill.lerp_to_gamma(accent, 0.12),
                accent,
            ),
            (
                &mut visuals.widgets.active,
                fill.lerp_to_gamma(accent, 0.24),
                accent,
            ),
        ] {
            widget.bg_fill = background;
            widget.weak_bg_fill = background;
            widget.fg_stroke.color = foreground;
            widget.bg_stroke = egui::Stroke::new(1_f32, edge);
        }
        ui.spacing_mut().button_padding = egui::vec2(10., 8.);
        let response = ui.add_sized(
            [ui.available_width(), 44.],
            egui::Button::new((
                icon.image(ui.ctx()),
                egui::RichText::new(&text)
                    .font(crate::shell::section_font(ui.ctx()))
                    .color(foreground),
                egui::Atom::grow(),
                arrow.image(ui.ctx()),
            ))
            .corner_radius(6)
            .image_tint_follows_text_color(true)
            .wrap(),
        );
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::CollapsingHeader,
                ui.is_enabled(),
                open,
                &text,
            )
        });
        response
    })
    .inner
}

pub fn heading(ui: &mut egui::Ui, icon: Icon, text: String) {
    ui.horizontal(|ui| {
        ui.add(icon.image(ui.ctx()).tint(ui.visuals().text_color()));
        ui.heading(text);
    });
}

pub fn checkbox(ui: &mut egui::Ui, icon: Icon, value: &mut bool, text: String) -> egui::Response {
    ui.horizontal(|ui| {
        ui.add(icon.image(ui.ctx()).tint(ui.visuals().text_color()));
        ui.checkbox(value, text)
    })
    .inner
}
