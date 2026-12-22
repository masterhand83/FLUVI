//! Session-only arrow display. Uses the same world view as the traffic shader.
use ca_core::camera::WorldView;
use ca_core::connections::{ConnectionArrow, ConnectionKind};
use eframe::egui;
use std::ops::Range;

use crate::shell::Shell;

#[derive(Default)]
pub struct SavedConnections {
    pub search: String,
}

pub struct SavedConnectionRow<'a> {
    pub index: usize,
    pub source: &'a str,
    pub destination: &'a str,
    pub incompatible: bool,
}

pub enum SavedConnectionAction {
    Edit(usize),
    Delete(usize),
}

impl SavedConnections {
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        document: &ca_core::map_json::MapDocument,
        shell: &Shell,
        mut overlays: Option<&mut ConnectionOverlays>,
    ) -> Option<SavedConnectionAction> {
        let search_label = ui.label(shell.tr("savedConnections.search", &[]));
        ui.add(egui::TextEdit::singleline(&mut self.search).desired_width(f32::INFINITY))
            .labelled_by(search_label.id);
        let mut action = None;
        let from = shell.tr("savedConnections.from", &[]);
        let to = shell.tr("savedConnections.to", &[]);
        egui::ScrollArea::vertical()
            .id_salt("saved-connection-rows")
            .max_height(250.0)
            .show(ui, |ui| {
                let rows = self.rows(document);
                if rows.is_empty() {
                    ui.label(shell.tr("savedConnections.empty", &[]));
                }
                for row in rows {
                    ui.push_id(row.index, |ui| {
                        ui.separator();
                        ui.label(format!("{from}: {}", row.source));
                        ui.label(format!("{to}: {}", row.destination));
                        if row.incompatible {
                            ui.colored_label(
                                ui.visuals().warn_fg_color,
                                shell.tr("connections.direction", &[]),
                            );
                        }
                        ui.horizontal(|ui| {
                            if let Some(overlays) = overlays.as_deref_mut()
                                && ui
                                    .selectable_label(
                                        overlays.highlighted_connection == Some(row.index),
                                        shell.tr("savedConnections.show", &[]),
                                    )
                                    .clicked()
                            {
                                overlays
                                    .toggle_highlight(document.model().connections(), row.index);
                            }
                            if ui.button(shell.tr("savedConnections.edit", &[])).clicked() {
                                action = Some(SavedConnectionAction::Edit(row.index));
                            }
                            if ui
                                .button(shell.tr("savedConnections.delete", &[]))
                                .clicked()
                            {
                                action = Some(SavedConnectionAction::Delete(row.index));
                            }
                        });
                    });
                }
            });
        action
    }

    /// Read current topology each frame, including lane-direction edits.
    pub fn rows<'a>(
        &self,
        document: &'a ca_core::map_json::MapDocument,
    ) -> Vec<SavedConnectionRow<'a>> {
        let search = self.search.trim().to_lowercase();
        document
            .model()
            .connections()
            .iter()
            .enumerate()
            .filter_map(|(index, link)| {
                let mapping = link.mappings().next()?;
                let source = document.layout()[mapping.source_street].name.as_str();
                let destination = document.layout()[mapping.destination_street].name.as_str();
                (search.is_empty()
                    || source.to_lowercase().contains(&search)
                    || destination.to_lowercase().contains(&search))
                .then(|| SavedConnectionRow {
                    index,
                    source,
                    destination,
                    incompatible: !document.model().connection_direction_compatible(link),
                })
            })
            .collect()
    }
}

pub struct ConnectionOverlays {
    arrows: Vec<ConnectionArrow>,
    visible: bool,
    highlighted_connection: Option<usize>,
    highlighted_arrows: Range<usize>,
}

impl ConnectionOverlays {
    pub fn new(arrows: Vec<ConnectionArrow>) -> Self {
        Self {
            arrows,
            visible: true,
            highlighted_connection: None,
            highlighted_arrows: 0..0,
        }
    }

    /// Map replacement changes topology, not the session display preference.
    pub fn set_arrows(&mut self, arrows: Vec<ConnectionArrow>) {
        self.arrows = arrows;
        self.highlighted_connection = None;
        self.highlighted_arrows = 0..0;
    }

    fn toggle_highlight(&mut self, connections: &[ca_core::connections::Connection], index: usize) {
        if self.highlighted_connection == Some(index) {
            self.highlighted_connection = None;
            self.highlighted_arrows = 0..0;
        } else {
            // The model emits one arrow per mapping, in connection registration order.
            let start: usize = connections[..index]
                .iter()
                .map(|link| link.mappings().count())
                .sum();
            self.highlighted_arrows = start..start + connections[index].mappings().count();
            self.highlighted_connection = Some(index);
        }
    }

    pub fn show_toggle(&mut self, ui: &mut egui::Ui, shell: &Shell) -> egui::Response {
        ui.checkbox(&mut self.visible, shell.tr("connections.showArrows", &[]))
    }

    pub fn screen_arrows(
        &self,
        view: WorldView,
        rect: egui::Rect,
    ) -> impl Iterator<Item = (egui::Pos2, egui::Pos2)> + '_ {
        self.arrows
            .iter()
            .filter(|_| self.visible)
            .map(move |arrow| {
                let [source, destination] =
                    arrow.endpoints.map(|world| screen_point(world, view, rect));
                (source, destination)
            })
    }

    /// Called after the GPU map callback; clip arrows to the map panel.
    pub fn paint(&self, painter: &egui::Painter, view: WorldView, rect: egui::Rect) {
        let painter = painter.with_clip_rect(rect);
        let cell = rect.width() / view.span[0];
        let draw = |arrow: &ConnectionArrow, color| {
            let [start, end] = arrow.endpoints.map(|world| screen_point(world, view, rect));
            paint_kite(&painter, start, end, arrow.source_heading, cell, color);
        };
        if self.visible {
            for arrow in &self.arrows {
                draw(arrow, connection_color(arrow.kind));
            }
        }
        if let Some(arrows) = self.arrows.get(self.highlighted_arrows.clone()) {
            for arrow in arrows {
                draw(arrow, egui::Color32::WHITE);
            }
        }
    }
}

/// Allow for rounding when two street transforms project to the same point.
pub(crate) const SHARED_CENTER_TOLERANCE: f32 = 0.01;

/// Screen-space dimensions keep the head independent of the street gap.
pub(crate) fn paint_kite(
    painter: &egui::Painter,
    start: egui::Pos2,
    end: egui::Pos2,
    heading: [f32; 2],
    cell: f32,
    color: egui::Color32,
) {
    let scale = (cell / 14.).clamp(0.55, 1.);
    let delta = end - start;
    let distance = delta.length();
    let shared = distance < SHARED_CENTER_TOLERANCE;
    let forward = if shared {
        egui::Vec2::from(heading).normalized()
    } else {
        delta / distance
    } * scale;
    let tip = if shared { end + forward * 5. } else { end };
    let tail = end - forward * (distance / scale).max(15.);
    if !painter
        .clip_rect()
        .intersects(egui::Rect::from_two_pos(tail, tip).expand(12.))
    {
        return;
    }
    // Two closed wings form the concave notch without allocating a polygon per arrow.
    for (ink, extra) in [(egui::Color32::BLACK, 2.2), (color, 0.)] {
        if !shared {
            painter.line_segment(
                [tail, tip - forward * 4.],
                egui::Stroke::new((2.2 + extra) * scale, ink),
            );
        }
        for side in [forward.rot90(), -forward.rot90()] {
            painter.add(egui::epaint::QuadraticBezierShape::from_points_stroke(
                [
                    tip,
                    tip - forward * 7. - side * 2.5,
                    tip - forward * 10. + side * 6.,
                ],
                true,
                ink,
                egui::Stroke::new((0.8 + extra) * scale, ink),
            ));
        }
    }
}

fn screen_point(world: [f32; 2], view: WorldView, rect: egui::Rect) -> egui::Pos2 {
    egui::pos2(
        rect.left() + (world[0] - view.origin[0]) / view.span[0] * rect.width(),
        rect.top() + (world[1] - view.origin[1]) / view.span[1] * rect.height(),
    )
}

pub fn connection_color(kind: ConnectionKind) -> egui::Color32 {
    match kind {
        ConnectionKind::Linear => egui::Color32::from_rgb(34, 197, 94),
        ConnectionKind::Incorporation => egui::Color32::from_rgb(249, 115, 22),
        ConnectionKind::Probabilistic => egui::Color32::from_rgb(168, 85, 247),
    }
}
