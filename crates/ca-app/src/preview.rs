//! Cached display-only street geometry. Saved cells and links stay unchanged.
use ca_core::{camera::Camera, geometry::CellGeometry, streets::StreetError};
use eframe::egui;

pub struct GeometryPreview {
    pub road: std::sync::Arc<ca_gpu::RoadPreview>,
    pub street: usize,
    pub geometry: CellGeometry,
    pub error: Option<StreetError>,
    drawing: egui::Shape,
    view: (egui::Rect, ca_core::camera::WorldView, f32),
}

impl GeometryPreview {
    pub(crate) fn new(
        road: ca_gpu::RoadPreview,
        error: Option<StreetError>,
        ui: &egui::Ui,
        rect: egui::Rect,
        camera: &Camera,
        shift: [f32; 2],
    ) -> Self {
        let street = road.street;
        let geometry = CellGeometry {
            centers: road
                .geometry
                .centers
                .iter()
                .map(|lane| {
                    lane.iter()
                        .map(|p| std::array::from_fn(|i| p[i] + shift[i] + road.translation[i]))
                        .collect()
                })
                .collect(),
            axes: road.geometry.axes.clone(),
        };
        let screen = |p| {
            let p = camera.world_to_screen(p);
            rect.min + egui::vec2(p[0], p[1])
        };
        let color = if error.is_some() {
            egui::Color32::RED
        } else {
            egui::Color32::YELLOW
        };
        let mut shapes = Vec::new();
        let path = ca_core::geometry::RoadPath::new(
            &road.placement,
            &road.geometry.centers,
            &road.geometry.axes,
        )
        .expect("preview geometry");
        for boundary in [0., geometry.centers.len() as f32] {
            let steps = geometry.centers[0].len() * 4;
            let points: Vec<_> = (0..=steps)
                .map(|index| {
                    let point = path.boundary(index as f32 / steps as f32, boundary);
                    screen(std::array::from_fn(|i| {
                        point[i] + shift[i] + road.translation[i]
                    }))
                })
                .collect();
            for stroke in crate::map::ink::strokes(1.5, color) {
                shapes.push(egui::epaint::ClippedShape {
                    clip_rect: rect,
                    shape: egui::Shape::line(points.clone(), stroke),
                });
            }
        }
        let mut mesh = egui::Mesh::default();
        for primitive in ui.ctx().tessellate(shapes, ui.ctx().pixels_per_point()) {
            if let egui::epaint::Primitive::Mesh(part) = primitive.primitive {
                mesh.append(part);
            }
        }
        Self {
            road: std::sync::Arc::new(road),
            street,
            geometry,
            error,
            drawing: egui::Shape::mesh(mesh),
            view: (rect, camera.view(), ui.ctx().pixels_per_point()),
        }
    }

    pub(crate) fn matches_view(&self, ui: &egui::Ui, rect: egui::Rect, camera: &Camera) -> bool {
        self.view == (rect, camera.view(), ui.ctx().pixels_per_point())
    }

    pub(crate) fn paint(&self, painter: &egui::Painter) {
        // Cloning a mesh shape clones an Arc, not its vertex/index buffers.
        painter.add(self.drawing.clone());
    }
}
