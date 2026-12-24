//! Immediate street fields. Validation belongs to the document, not the widgets.
use crate::shell::Shell;
use ca_core::{
    bezier::{BezierChange, CurvePoint, MAX_CONTROLS, MAX_SECTIONS},
    map_json::MapDocument,
    streets::{StreetChange, StreetEdit, StreetError},
    traffic::CalleType,
};
use eframe::egui;
mod lanes;

#[derive(Default)]
pub struct StreetInspector {
    selected: Option<usize>,
    values: [String; 8],
    error: Option<StreetError>,
    field_error: Option<(Field, StreetError)>,
    pending: Option<Field>,
    curve_point: Option<CurvePoint>,
    open_section: Option<usize>,
}

#[derive(Default)]
pub struct InspectorResponse {
    pub edits: Vec<StreetEdit>,
    pub closed: bool,
    pub editing: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Field {
    Name,
    X,
    Y,
    Angle,
    Length,
    Lanes,
    Generation,
    LaneChange,
}

impl Field {
    fn id(self) -> egui::Id {
        egui::Id::new(("street-field", self))
    }

    fn probability(self) -> bool {
        matches!(self, Self::Generation | Self::LaneChange)
    }

    fn input(
        self,
        ui: &mut egui::Ui,
        value: &mut String,
        width: f32,
        shell: &Shell,
    ) -> egui::Response {
        let probability = self.probability();
        let mut margin = egui::Margin::same(5);
        if probability {
            margin.right = 24;
        }
        // Only format the idle view. The edit buffer retains the original digits
        // and logical Unicode order, including when copied or saved.
        let display = match self {
            Self::Name => display_name(value),
            Self::Generation | Self::LaneChange => compact(value),
            _ => value.clone(),
        };
        let idle = !ui.memory(|m| m.has_focus(self.id())) && display != *value;
        let mut layouter = |ui: &egui::Ui, _: &dyn egui::TextBuffer, _: f32| {
            ui.painter().layout_no_wrap(
                display.clone(),
                egui::TextStyle::Body.resolve(ui.style()),
                ui.visuals().text_color(),
            )
        };
        let mut edit = egui::TextEdit::singleline(value)
            .id(self.id())
            .margin(margin)
            .horizontal_align(if probability {
                egui::Align::RIGHT
            } else {
                egui::Align::LEFT
            })
            .desired_width(width - margin.sum().x);
        if self == Self::Name {
            edit = edit.hint_text(shell.tr("streetInspector.unnamed", &[]));
        }
        if idle {
            edit = edit.layouter(&mut layouter);
        }
        let mut response = ui.add(edit);
        if self == Self::Name {
            response = response.on_hover_text(display);
        } else if self.dimension() {
            response = response.on_hover_text(shell.tr("streetInspector.dimensionHint", &[]));
        } else {
            response = response.on_hover_text(value.as_str());
        }
        if probability {
            ui.painter().text(
                response.rect.right_center() - egui::vec2(7.0, 0.0),
                egui::Align2::RIGHT_CENTER,
                "%",
                egui::FontId::proportional(12.0),
                ui.visuals().text_color(),
            );
        }
        response
    }

    const ALL: [Self; 8] = [
        Self::Name,
        Self::X,
        Self::Y,
        Self::Angle,
        Self::Length,
        Self::Lanes,
        Self::Generation,
        Self::LaneChange,
    ];
    fn dimension(self) -> bool {
        matches!(self, Self::Length | Self::Lanes)
    }
    fn key(self) -> &'static str {
        match self {
            Self::Name => "streetInspector.name",
            Self::X => "streetInspector.x",
            Self::Y => "streetInspector.y",
            Self::Angle => "streetInspector.angle",
            Self::Length => "streetInspector.length",
            Self::Lanes => "streetInspector.lanes",
            Self::Generation => "streetInspector.generation",
            Self::LaneChange => "streetInspector.laneChange",
        }
    }
    fn current(self, document: &MapDocument, street: usize) -> String {
        let p = &document.layout()[street];
        let c = document.model().streets()[street].config();
        match self {
            Self::Name => p.name.clone(),
            Self::X => (p.origin[0] * 5.0).to_string(),
            Self::Y => (p.origin[1] * 5.0).to_string(),
            Self::Angle => p
                .roundabout
                .map_or(p.angle_degrees, |r| r.start_angle)
                .to_string(),
            Self::Length => c.tamano.to_string(),
            Self::Lanes => c.carriles.to_string(),
            Self::Generation => percent(c.generation_probability),
            Self::LaneChange => percent(c.lane_change_probability),
        }
    }
}

fn percent(value: f64) -> String {
    (value * 100.0).to_string()
}

fn compact(value: &str) -> String {
    let Ok(number) = value.parse::<f64>() else {
        return value.to_owned();
    };
    format!("{number:.2}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

fn display_name(value: &str) -> String {
    let line = value.replace(['\r', '\n'], " ");
    if !line.chars().any(|c| matches!(c, '\u{590}'..='\u{8ff}')) {
        return line;
    }
    let shaped = ar_reshaper::reshape_line(&line);
    let bidi = unicode_bidi::ParagraphBidiInfo::new(&shaped, None);
    bidi.reorder_line(0..shaped.len()).into_owned()
}

fn probability_slider(ui: &mut egui::Ui, probability: f64) -> Option<f64> {
    let mut value = probability * 100.0;
    let accent = ui.visuals().hyperlink_color;
    let slider = ui
        .scope(|ui| {
            ui.spacing_mut().slider_width = ui.available_width();
            ui.spacing_mut().interact_size.y = 20.0;
            ui.visuals_mut().selection.bg_fill = accent;
            ui.visuals_mut().widgets.inactive.fg_stroke = egui::Stroke::NONE;
            ui.add(
                egui::Slider::new(&mut value, 0.0..=100.0)
                    .show_value(false)
                    .handle_shape(egui::style::HandleShape::Circle)
                    .trailing_fill(true)
                    .clamping(egui::SliderClamping::Edits)
                    .step_by(1.0),
            )
        })
        .inner;
    // egui shares the resting thumb color with the empty rail. Tint just the thumb.
    if !slider.hovered() && !slider.has_focus() && !slider.dragged() {
        let radius = slider.rect.height() / 2.5;
        let track = slider.rect.shrink(radius);
        let x = egui::lerp(track.x_range(), value as f32 / 100.0);
        ui.painter()
            .circle_filled(egui::pos2(x, track.center().y), radius, accent);
    }
    slider.changed().then_some(value / 100.0)
}

/// Structural edits stay paused until the user explicitly resumes.
#[derive(Default)]
pub struct EditPause {
    active: bool,
}

impl EditPause {
    pub fn begin(&mut self, playing: &mut bool) {
        self.active = true;
        *playing = false;
    }

    pub fn resume(&mut self, playing: &mut bool) {
        self.active = false;
        *playing = true;
    }

    pub fn can_step(&self, playing: bool) -> bool {
        !playing && !self.active
    }
}

/// Shared wording for inspector fields and map gestures.
pub fn geometry_error_message(shell: &Shell, reason: StreetError) -> String {
    shell.tr(reason.translation_key(), &[])
}

impl StreetInspector {
    pub fn curve_point(&self) -> Option<CurvePoint> {
        self.curve_point
    }
    pub fn set_curve_point(&mut self, point: Option<CurvePoint>) {
        self.curve_point = point;
    }
    pub fn finish(
        &mut self,
        ctx: &egui::Context,
        document: &MapDocument,
    ) -> Result<Option<StreetEdit>, StreetError> {
        let edit = if let (Some(field), Some(street)) = (self.pending, self.selected) {
            let p = &document.layout()[street];
            let c = document.model().streets()[street].config();
            let change = parse_field(
                field,
                &self.values[field as usize],
                p.origin,
                c.carriles,
                c.tamano,
            )?;
            let edit = StreetEdit::Update(street, change);
            document.validate_street_edit(&edit)?;
            Some(edit)
        } else {
            None
        };
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        self.error = None;
        self.pending = None;
        self.field_error = None;
        Ok(edit)
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        document: &MapDocument,
        selected: Option<usize>,
        shell: &Shell,
    ) -> InspectorResponse {
        let mut result = InspectorResponse::default();
        if document.editing_street().is_some() {
            let mut open = true;
            egui::Window::new(shell.tr("streetSession.title", &[]))
                .id(egui::Id::new("street-edit-session"))
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(shell.tr("streetSession.hint", &[]));
                    if ui.button(shell.tr("streetSession.save", &[])).clicked() {
                        result.edits.push(StreetEdit::SaveSession);
                    }
                    if ui.button(shell.tr("streetSession.cancel", &[])).clicked() {
                        result.edits.push(StreetEdit::CancelSession);
                    }
                });
            if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                result.edits = vec![StreetEdit::CancelSession];
            }
            return result;
        }
        if self.selected != selected {
            for field in Field::ALL {
                ctx.memory_mut(|m| m.surrender_focus(field.id()));
            }
            self.selected = selected;
            self.error = None;
            self.values = Default::default();
            self.pending = None;
            self.field_error = None;
            self.curve_point = None;
            self.open_section = None;
        }
        let Some(street) = selected.filter(|&id| id < document.layout().len()) else {
            return result;
        };
        let p = &document.layout()[street];
        let model_street = &document.model().streets()[street];
        let c = model_street.config();
        let mut changes = Vec::new();
        let mut begin_session = false;
        let lane_count = if self.pending == Some(Field::Lanes) {
            self.values[Field::Lanes as usize]
                .trim()
                .parse()
                .unwrap_or(c.carriles)
        } else {
            c.carriles
        };
        let mut lane_step = 0_isize;
        let mut edited = None;
        let mut bounds = ctx.content_rect();
        bounds.min.y += 82.0;
        egui::Window::new(shell.tr("streetInspector.title", &[]))
            .id(egui::Id::new("street-inspector"))
            .default_pos([bounds.right() - 314.0, bounds.top()])
            .constrain_to(bounds)
            .default_width(284.0)
            .default_height(680.0)
            .resizable(false)
            .title_bar(false)
            .frame(
                egui::Frame::window(&ctx.style())
                    .inner_margin(10)
                    .corner_radius(9)
                    .fill(ctx.style().visuals.extreme_bg_color),
            )
            .show(ctx, |ui| {
                ui.set_width(284.0);
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
                ui.spacing_mut().interact_size.y = 26.0;
                let mut heading = crate::shell::section_font(ctx);
                heading.size = 14.0;
                let visuals = ui.visuals_mut();
                let border = visuals
                    .window_stroke
                    .color
                    .lerp_to_gamma(visuals.extreme_bg_color, 0.4);
                if !visuals.dark_mode {
                    visuals.text_edit_bg_color = Some(egui::Color32::WHITE);
                }
                visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, border);
                visuals.widgets.inactive.bg_stroke = visuals.widgets.noninteractive.bg_stroke;
                visuals.widgets.inactive.weak_bg_fill = visuals.panel_fill;
                visuals.widgets.inactive.corner_radius = 5.into();
                let top = ui.cursor().min - egui::vec2(10.0, 10.0);
                let mut header = ui.painter().clone();
                header.set_clip_rect(bounds);
                header.rect_filled(
                    egui::Rect::from_min_size(top, egui::vec2(304.0, 40.0)),
                    egui::CornerRadius {
                        nw: 8,
                        ne: 8,
                        sw: 0,
                        se: 0,
                    },
                    ui.visuals().window_fill,
                );
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(shell.tr("streetInspector.title", &[]))
                            .font(heading.clone()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        result.closed = ui
                            .add_sized([22.0, 26.0], egui::Button::new("×").frame(false))
                            .on_hover_text(shell.tr("common.close", &[]))
                            .clicked();
                    });
                });
                heading.size = 12.5;
                ui.separator();
                egui::ScrollArea::vertical()
                    .min_scrolled_height(32.0)
                    .max_height((bounds.height() - 70.0).clamp(32.0, 680.0))
                    .show(ui, |ui| {
                        let mut input =
                            |state: &mut Self,
                             ui: &mut egui::Ui,
                             field: Field,
                             width: f32,
                             changes: &mut Vec<StreetChange>| {
                                let index = field as usize;
                                if !ctx.memory(|m| m.has_focus(field.id()))
                                    && state.pending != Some(field)
                                {
                                    state.values[index] = field.current(document, street);
                                    if state.field_error.is_some_and(|(f, _)| f == field) {
                                        state.field_error = None;
                                    }
                                }
                                if (p.roundabout.is_some() || p.bezier.is_some())
                                    && field == Field::Length
                                {
                                    ui.label(c.tamano.to_string());
                                    return;
                                }
                                let response =
                                    field.input(ui, &mut state.values[index], width, shell);
                                if response.changed() {
                                    let value = &state.values[index];
                                    if field.dimension() || field.probability() {
                                        edited = Some(field);
                                    }
                                    let parsed =
                                        parse_field(field, value, p.origin, c.carriles, c.tamano);
                                    state.field_error = match parsed.and_then(|change| {
                                        document.validate_street_edit(&StreetEdit::Update(
                                            street,
                                            change.clone(),
                                        ))?;
                                        Ok(change)
                                    }) {
                                        Ok(change) => {
                                            if !field.dimension() && !field.probability() {
                                                changes.push(change);
                                            }
                                            None
                                        }
                                        Err(reason) => Some((field, reason)),
                                    };
                                }
                            };
                        ui.label(shell.tr(Field::Name.key(), &[]));
                        input(self, ui, Field::Name, ui.available_width(), &mut changes);
                        self.feedback(ui, shell, &[Field::Name]);
                        ui.horizontal(|ui| {
                            ui.label(shell.tr("streetInspector.type", &[]));
                            let mut tipo = c.tipo;
                            ui.add_enabled_ui(p.roundabout.is_none(), |ui| {
                                ui.visuals_mut().widgets.inactive.weak_bg_fill = ui
                                    .visuals()
                                    .text_edit_bg_color
                                    .unwrap_or(ui.visuals().extreme_bg_color);
                                egui::ComboBox::from_id_salt("street-type")
                                    .width(ui.available_width())
                                    .selected_text(type_label(shell, tipo))
                                    .show_ui(ui, |ui| {
                                        for t in [
                                            CalleType::Generador,
                                            CalleType::Conexion,
                                            CalleType::Devorador,
                                        ] {
                                            ui.selectable_value(&mut tipo, t, type_label(shell, t));
                                        }
                                    });
                            });
                            if tipo != c.tipo {
                                changes.push(StreetChange::Type(tipo));
                            }
                        });
                        ui.columns(2, |cols| {
                            let ui = &mut cols[0];
                            ui.scope(|ui| {
                                ui.spacing_mut().interact_size.y = 16.0;
                                ui.horizontal(|ui| {
                                    ui.add_space(25.0);
                                    ui.label(shell.tr(Field::Lanes.key(), &[]));
                                });
                            });
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                let less = ui
                                    .add_enabled(
                                        lane_count > 1,
                                        egui::Button::new("−").min_size(egui::vec2(21.0, 26.0)),
                                    )
                                    .clicked();
                                input(self, ui, Field::Lanes, 88.0, &mut changes);
                                let more = ui
                                    .add_enabled(
                                        lane_count < 10,
                                        egui::Button::new("+").min_size(egui::vec2(21.0, 26.0)),
                                    )
                                    .clicked();
                                lane_step = isize::from(more) - isize::from(less);
                            });
                            let ui = &mut cols[1];
                            ui.label(shell.tr(Field::Length.key(), &[]));
                            input(self, ui, Field::Length, ui.available_width(), &mut changes);
                        });
                        self.feedback(ui, shell, &[Field::Lanes, Field::Length]);
                        lanes::diagram(
                            ui,
                            shell,
                            model_street,
                            p.roundabout.is_some(),
                            &mut changes,
                        );
                        ui.separator();
                        ui.colored_label(
                            ui.visuals().hyperlink_color,
                            egui::RichText::new(shell.tr("streetInspector.chance", &[]))
                                .font(heading.clone()),
                        );
                        for (field, probability) in [
                            (Field::Generation, c.generation_probability),
                            (Field::LaneChange, c.lane_change_probability),
                        ] {
                            if p.roundabout.is_some() && field == Field::Generation {
                                continue;
                            }
                            ui.add_space(5.0);
                            let (hint, warning) = lanes::hint(shell, model_street, field);
                            let expanded = ui.memory(|m| m.has_focus(field.id()))
                                && self.values[field as usize].len() > 6;
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(if expanded { 106.0 } else { 198.0 });
                                    ui.label(
                                        egui::RichText::new(shell.tr(field.key(), &[]))
                                            .font(heading.clone()),
                                    );
                                    let color = if warning {
                                        ui.visuals().warn_fg_color
                                    } else {
                                        ui.visuals().weak_text_color()
                                    };
                                    if !expanded {
                                        ui.colored_label(
                                            color,
                                            egui::RichText::new(hint).size(12.0),
                                        );
                                    }
                                });
                                ui.add_enabled_ui(!warning, |ui| {
                                    input(
                                        self,
                                        ui,
                                        field,
                                        if expanded { 170.0 } else { 78.0 },
                                        &mut changes,
                                    );
                                });
                            });
                            self.feedback(ui, shell, &[field]);
                            if let Some(value) = ui
                                .add_enabled_ui(!warning, |ui| probability_slider(ui, probability))
                                .inner
                            {
                                self.field_error = None;
                                changes.push(if field == Field::Generation {
                                    StreetChange::Generation(value)
                                } else {
                                    StreetChange::LaneChange(value)
                                });
                            }
                        }
                        ui.separator();
                        let geometry = [Field::X, Field::Y, Field::Angle];
                        let long_geometry = geometry.into_iter().any(|field| {
                            field.current(document, street).len() > 9
                                || (ui.memory(|m| m.has_focus(field.id()))
                                    && self.values[field as usize].len() > 9)
                        });
                        if long_geometry {
                            for field in geometry {
                                ui.horizontal(|ui| {
                                    ui.add_sized(
                                        [76., 26.],
                                        egui::Label::new(shell.tr(field.key(), &[])),
                                    );
                                    input(self, ui, field, ui.available_width(), &mut changes);
                                });
                            }
                        } else {
                            ui.columns(3, |cols| {
                                for (ui, field) in cols.iter_mut().zip(geometry) {
                                    ui.label(shell.tr(field.key(), &[]));
                                    input(self, ui, field, ui.available_width(), &mut changes);
                                }
                            });
                        }
                        self.feedback(ui, shell, &[Field::X, Field::Y, Field::Angle]);
                        if let Some(ring) = p.roundabout {
                            ui.horizontal(|ui| {
                                ui.label(shell.tr("roundaboutDrawing.radius", &[]));
                                ui.label((ring.inner_radius * 5.0).to_string());
                            });
                        }
                        if ui
                            .add_sized(
                                [ui.available_width(), 26.0],
                                egui::Button::new(shell.tr("streetSession.enter", &[])),
                            )
                            .clicked()
                        {
                            begin_session = true;
                        }
                        if p.roundabout.is_none() {
                            if let Some(curve) = &p.bezier {
                                self.curve_controls(ui, shell, curve, &mut changes);
                            } else if !p.curved
                                && ui
                                    .add_sized(
                                        [ui.available_width(), 26.0],
                                        egui::Button::new(shell.tr("bezier.convert", &[])),
                                    )
                                    .clicked()
                            {
                                changes.push(StreetChange::Bezier(BezierChange::Convert));
                            }
                        }
                        if let Some(error) = self.error {
                            ui.colored_label(
                                ui.visuals().error_fg_color,
                                geometry_error_message(shell, error),
                            );
                        }
                    });
            });
        // A later widget can take focus after the dimension widget has run.
        let focus = ctx.memory(|m| m.focused());
        result.editing = [Field::Length, Field::Lanes]
            .iter()
            .any(|field| focus == Some(field.id()));
        let pending = edited.or(self.pending);
        self.pending = pending.filter(|field| focus == Some(field.id()));
        let mut dimensions = (c.carriles, c.tamano);
        let mut resize = lane_step != 0;
        if let Some(field) = pending.filter(|_| self.pending.is_none()) {
            let value = &self.values[field as usize];
            match parse_field(field, value, p.origin, c.carriles, c.tamano) {
                Ok(StreetChange::Dimensions { lanes, length }) => {
                    dimensions = (lanes, length);
                    resize = true;
                }
                Ok(change) => changes.insert(0, change),
                Err(_) => {
                    resize = false;
                    self.field_error = None;
                }
            }
        }
        if resize {
            let (lanes, length) = dimensions;
            changes.insert(
                0,
                StreetChange::Dimensions {
                    lanes: lanes.saturating_add_signed(lane_step).clamp(1, 10),
                    length,
                },
            );
        }
        for change in changes {
            let edit = StreetEdit::Update(street, change);
            match document.validate_street_edit(&edit) {
                Ok(()) => {
                    self.error = None;
                    result.edits.push(edit);
                }
                Err(error) => self.error = Some(error),
            }
        }
        if begin_session {
            result.edits.push(StreetEdit::BeginSession(street));
        }
        result
    }

    fn feedback(&self, ui: &mut egui::Ui, shell: &Shell, fields: &[Field]) {
        if let Some((field, reason)) = self.field_error
            && fields.contains(&field)
        {
            ui.colored_label(
                ui.visuals().error_fg_color,
                geometry_error_message(shell, reason),
            );
        }
    }

    fn curve_controls(
        &mut self,
        ui: &mut egui::Ui,
        shell: &Shell,
        curve: &ca_core::bezier::BezierCurve,
        changes: &mut Vec<StreetChange>,
    ) {
        let mut strength = curve.strength() * 100.0;
        ui.horizontal(|ui| {
            ui.label(shell.tr("bezier.strength", &[]));
            if ui
                .add(
                    egui::DragValue::new(&mut strength)
                        .range(0.0..=1000.0)
                        .speed(1.0)
                        .suffix("%"),
                )
                .changed()
            {
                changes.push(StreetChange::Bezier(BezierChange::Strength(
                    strength / 100.0,
                )));
            }
        });
        ui.small(shell.tr("bezier.dragHint", &[]));
        let selected_section = match self.curve_point {
            Some(CurvePoint::Control(i, _) | CurvePoint::Anchor(i)) => i,
            _ => 0,
        }
        .min(curve.sections().len() - 1);
        let previous = self.open_section.replace(selected_section);
        for (i, s) in curve.sections().iter().enumerate() {
            if curve.sections().len() > 1 {
                let title = shell.tr("bezier.section", &[("number", &(i + 1).to_string())]);
                let header = ui.selectable_label(i == selected_section, title);
                if header.clicked() && i != selected_section {
                    self.curve_point = Some(CurvePoint::Anchor(i));
                }
                if i != selected_section {
                    continue;
                }
                // Scroll after the old section collapses, when the header has its new position.
                if previous.is_some_and(|old| old != i) {
                    header.scroll_to_me(Some(egui::Align::TOP));
                }
            }
            ui.horizontal_wrapped(|ui| {
                for (point, key, number) in (i == 0)
                    .then_some((CurvePoint::Start, "bezier.start", String::new()))
                    .into_iter()
                    .chain([(
                        CurvePoint::Anchor(i),
                        if i + 1 == curve.sections().len() {
                            "bezier.end"
                        } else {
                            "bezier.anchor"
                        },
                        (i + 1).to_string(),
                    )])
                    .chain(s.controls.iter().enumerate().map(|(j, _)| {
                        (
                            CurvePoint::Control(i, j),
                            "bezier.control",
                            format!("{}.{}", i + 1, j + 1),
                        )
                    }))
                {
                    if ui
                        .selectable_label(
                            self.curve_point == Some(point),
                            shell.tr(key, &[("number", &number)]),
                        )
                        .clicked()
                    {
                        self.curve_point = Some(point);
                    }
                }
            });
            self.curve_actions(ui, shell, curve, i, changes);
        }
    }

    fn curve_actions(
        &mut self,
        ui: &mut egui::Ui,
        shell: &Shell,
        curve: &ca_core::bezier::BezierCurve,
        selected_section: usize,
        changes: &mut Vec<StreetChange>,
    ) {
        let section_limit = curve.sections().len() >= MAX_SECTIONS;
        let control_limit = curve.sections()[selected_section].controls.len() >= MAX_CONTROLS;
        let merge_limit = matches!(self.curve_point, Some(CurvePoint::Anchor(i))
            if i + 1 < curve.sections().len()
                && curve.sections()[i].controls.len() + curve.sections()[i+1].controls.len() > MAX_CONTROLS);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    !section_limit,
                    egui::Button::new(shell.tr("bezier.split", &[])),
                )
                .clicked()
            {
                changes.push(StreetChange::Bezier(BezierChange::Split(
                    selected_section,
                    0.5,
                )));
                self.curve_point = Some(CurvePoint::Anchor(selected_section));
            }
            if ui
                .add_enabled(
                    !control_limit,
                    egui::Button::new(shell.tr("bezier.addControl", &[])),
                )
                .clicked()
            {
                changes.push(StreetChange::Bezier(BezierChange::AddControl(
                    selected_section,
                )));
                self.curve_point = Some(CurvePoint::Control(
                    selected_section,
                    curve.sections()[selected_section].controls.len(),
                ));
            }
            let removable = self.curve_point.filter(|point| match point {
                CurvePoint::Control(i, j) => curve
                    .sections()
                    .get(*i)
                    .is_some_and(|s| *j < s.controls.len()),
                CurvePoint::Anchor(i) => i + 1 < curve.sections().len(),
                CurvePoint::Start => false,
            });
            if ui
                .add_enabled(
                    removable.is_some() && !merge_limit,
                    egui::Button::new(shell.tr("bezier.remove", &[])),
                )
                .clicked()
            {
                changes.push(StreetChange::Bezier(BezierChange::Remove(
                    removable.expect("selected point"),
                )));
                self.curve_point = None;
            }
        });
        if section_limit {
            ui.small(shell.tr(
                "bezier.sectionLimit",
                &[("limit", &MAX_SECTIONS.to_string())],
            ));
        }
        if control_limit || merge_limit {
            ui.small(shell.tr(
                "bezier.controlLimit",
                &[("limit", &MAX_CONTROLS.to_string())],
            ));
        }
    }
}

pub(crate) fn type_label(shell: &Shell, tipo: CalleType) -> String {
    shell.tr(
        match tipo {
            CalleType::Generador => "streetInspector.generator",
            CalleType::Conexion => "streetInspector.connection",
            CalleType::Devorador => "streetInspector.devourer",
        },
        &[],
    )
}

fn parse_field(
    field: Field,
    text: &str,
    origin: [f64; 2],
    lanes: usize,
    length: usize,
) -> Result<StreetChange, StreetError> {
    if field == Field::Name {
        return Ok(StreetChange::Name(text.to_owned()));
    }
    let error = StreetError(match field {
        Field::Length => "streetInspector.errors.length",
        Field::Lanes => "streetInspector.errors.lanes",
        Field::Generation | Field::LaneChange => "streetInspector.percent",
        _ => "streetInspector.errors.geometry",
    });
    let n: f64 = text.trim().replace(',', ".").parse().map_err(|_| error)?;
    if !n.is_finite()
        || (matches!(field, Field::Generation | Field::LaneChange) && !(0.0..=100.0).contains(&n))
    {
        return Err(error);
    }
    let max = if field == Field::Lanes { 10.0 } else { 2500.0 };
    if field.dimension() && (n.fract() != 0.0 || n < 1.0 || n > max) {
        return Err(error);
    }
    Ok(match field {
        Field::X => StreetChange::Origin([n / 5.0, origin[1]]),
        Field::Y => StreetChange::Origin([origin[0], n / 5.0]),
        Field::Angle => StreetChange::Angle(n),
        Field::Length => StreetChange::Dimensions {
            lanes,
            length: n as usize,
        },
        Field::Lanes => StreetChange::Dimensions {
            lanes: n as usize,
            length,
        },
        Field::Generation => StreetChange::Generation(n / 100.0),
        Field::LaneChange => StreetChange::LaneChange(n / 100.0),
        _ => unreachable!(),
    })
}
