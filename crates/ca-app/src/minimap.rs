//! Retained street overview with a draggable main-camera viewport.
use crate::map::MapInteraction;
use ca_core::{camera::WorldView, map_json::MapDocument};
use eframe::egui;

pub struct Minimap {
    minimum: [f32; 2],
    maximum: [f32; 2],
    revision: Option<(u64, [f32; 2])>,
    paths: Vec<Vec<[f32; 2]>>,
    grab: Option<[f32; 2]>,
}

impl Default for Minimap {
    fn default() -> Self {
        Self::new([0.; 2], [1.; 2])
    }
}

impl Minimap {
    pub fn captures(&self, ctx: &egui::Context, rect: egui::Rect) -> bool {
        self.grab.is_some()
            || ctx.input(|i| i.pointer.interact_pos().is_some_and(|p| rect.contains(p)))
    }
    pub fn new(minimum: [f32; 2], maximum: [f32; 2]) -> Self {
        Self {
            minimum,
            maximum,
            revision: None,
            paths: vec![],
            grab: None,
        }
    }

    pub fn invalidate_geometry(&mut self) {
        self.revision = None;
        self.grab = None;
    }

    pub fn sync(&mut self, document: &MapDocument, revision: u64, shift: [f32; 2]) {
        if self.revision == Some((revision, shift)) {
            return;
        }
        self.paths.clear();
        self.minimum = [f32::INFINITY; 2];
        self.maximum = [f32::NEG_INFINITY; 2];
        for (road, model) in document.layout().iter().zip(document.model().streets()) {
            let geometry = road.cells(model.config().carriles, model.config().tamano);
            for lane in geometry.centers {
                let mut path = Vec::with_capacity(lane.len() + 1);
                for point in lane {
                    let point = std::array::from_fn(|i| point[i] + shift[i]);
                    for (i, value) in point.into_iter().enumerate() {
                        self.minimum[i] = self.minimum[i].min(value - 0.75);
                        self.maximum[i] = self.maximum[i].max(value + 0.75);
                    }
                    path.push(point);
                }
                if road.roundabout.is_some() {
                    path.push(path[0]);
                }
                self.paths.push(path);
            }
        }
        if self.paths.is_empty() {
            self.minimum = [0.; 2];
            self.maximum = [1.; 2];
        }
        self.revision = Some((revision, shift));
    }

    /// Fit the overview without distorting world distances.
    fn fit(&self, rect: egui::Rect) -> Option<Fit> {
        if !rect.is_positive() || !rect.is_finite() {
            return None;
        }
        let extent: [f32; 2] = std::array::from_fn(|i| self.maximum[i] - self.minimum[i]);
        let scale = (rect.width() / extent[0]).min(rect.height() / extent[1]);
        let span = [rect.width() / scale, rect.height() / scale];
        if !span.iter().all(|s| s.is_finite() && *s > 0.) {
            return None;
        }
        let view = WorldView {
            origin: std::array::from_fn(|i| self.minimum[i] + (extent[i] - span[i]) / 2.),
            span,
        };
        Some(Fit { rect, view })
    }

    /// A collapsed overview has no pointer scale. Return the world center.
    pub fn world_at(&self, rect: egui::Rect, point: egui::Pos2) -> [f32; 2] {
        self.fit(rect).map_or_else(
            || std::array::from_fn(|i| self.minimum[i].midpoint(self.maximum[i])),
            |fit| fit.world_at(point),
        )
    }

    pub fn viewport(&self, rect: egui::Rect, view: WorldView) -> egui::Rect {
        self.fit(rect).map_or_else(
            || egui::Rect::from_min_size(rect.min, egui::Vec2::ZERO),
            |fit| fit.viewport(view),
        )
    }

    /// Offset retains the point where the user grabbed the viewport rectangle.
    pub fn move_camera(
        &self,
        map: &mut MapInteraction,
        rect: egui::Rect,
        point: egui::Pos2,
        offset: [f32; 2],
    ) {
        if let Some(fit) = self.fit(rect) {
            fit.move_camera(map, point, offset);
        }
    }

    fn interact(&mut self, response: &egui::Response, fit: &Fit, map: &mut MapInteraction) {
        response.ctx.input(|input| {
            if !input.focused || input.key_pressed(egui::Key::Escape) {
                self.grab = None;
                return;
            }
            let pointer = &input.pointer;
            if let Some(pos) = pointer.interact_pos() {
                if response.contains_pointer() && pointer.primary_pressed() {
                    let view = map.camera().expect("camera").view();
                    self.grab = Some(if fit.viewport(view).contains(pos) {
                        let world = fit.world_at(pos);
                        std::array::from_fn(|i| world[i] - view.origin[i] - view.span[i] / 2.)
                    } else {
                        [0.; 2]
                    });
                }
                if let Some(offset) = self.grab {
                    fit.move_camera(map, pos, offset);
                }
            }
            if !pointer.primary_down() {
                self.grab = None;
            }
        });
    }

    fn paint_roads(&self, painter: &egui::Painter, fit: &Fit) {
        let width = (fit.rect.width() / fit.view.span[0]).max(1.);
        let stroke = egui::Stroke::new(width, egui::Color32::LIGHT_GRAY);
        for path in &self.paths {
            if let [point] = path.as_slice() {
                painter.circle_filled(fit.screen_at(*point), width / 2., stroke.color);
            } else {
                let points = path.iter().map(|&p| fit.screen_at(p)).collect();
                painter.add(egui::Shape::line(points, stroke));
            }
        }
    }

    /// A separate layer owns input, so minimap drags cannot reach map tools.
    pub fn show(&mut self, ui: &mut egui::Ui, rect: egui::Rect, map: &mut MapInteraction) {
        if !rect.is_positive() || !rect.is_finite() || map.camera().is_none() {
            self.grab = None;
            return;
        }
        egui::Area::new(egui::Id::new("minimap"))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .movable(false)
            .constrain(false)
            .show(ui.ctx(), |ui| {
                let (rect, response) =
                    ui.allocate_exact_size(rect.size(), egui::Sense::click_and_drag());
                let Some(fit) = self.fit(rect) else {
                    self.grab = None;
                    return;
                };
                self.interact(&response, &fit, map);
                let view = map.camera().expect("camera").view();
                let painter = ui.painter().with_clip_rect(rect);
                painter.rect_filled(rect, 4., egui::Color32::from_rgb(25, 30, 36));
                self.paint_roads(&painter, &fit);
                painter.rect_stroke(
                    fit.viewport(view),
                    0.,
                    egui::Stroke::new(1.5_f32, egui::Color32::YELLOW),
                    egui::StrokeKind::Inside,
                );
                painter.rect_stroke(
                    rect,
                    4.,
                    egui::Stroke::new(1_f32, egui::Color32::GRAY),
                    egui::StrokeKind::Inside,
                );
            });
    }
}

struct Fit {
    rect: egui::Rect,
    view: WorldView,
}

impl Fit {
    fn world_at(&self, point: egui::Pos2) -> [f32; 2] {
        let Self { rect, view } = self;
        [
            view.origin[0] + (point.x - rect.left()) / rect.width() * view.span[0],
            view.origin[1] + (point.y - rect.top()) / rect.height() * view.span[1],
        ]
    }

    fn screen_at(&self, world: [f32; 2]) -> egui::Pos2 {
        let Self { rect, view } = self;
        rect.min
            + egui::vec2(
                (world[0] - view.origin[0]) / view.span[0] * rect.width(),
                (world[1] - view.origin[1]) / view.span[1] * rect.height(),
            )
    }

    fn viewport(&self, view: WorldView) -> egui::Rect {
        egui::Rect::from_min_max(
            self.screen_at(view.origin),
            self.screen_at(std::array::from_fn(|i| view.origin[i] + view.span[i])),
        )
    }

    fn move_camera(&self, map: &mut MapInteraction, point: egui::Pos2, offset: [f32; 2]) {
        let world = self.world_at(point);
        map.center_on(std::array::from_fn(|i| world[i] - offset[i]));
    }
}
