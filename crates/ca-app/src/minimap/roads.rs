use super::geometry::Geometry;
use super::{Fit, Minimap};
use eframe::egui::{self, Color32, ColorImage, Pos2, Rect, TextureOptions, Vec2};

// RGBA8: at most 1024² × 4 bytes per image.
const MAX_SIDE: usize = 1024;
const RESIZE_DELAY: f64 = 0.1;

#[derive(Clone, Copy, PartialEq)]
struct Key {
    geometry: (u64, [f32; 2]),
    size: [usize; 2],
    logical: Vec2,
    scale: f32,
    color: Color32,
    min_width: f32,
}

pub(super) struct Layer {
    key: Key,
    texture: egui::TextureHandle,
    view: ca_core::camera::WorldView,
    resize: Option<Resize>,
}

struct Resize {
    size: Vec2,
    deadline: f64,
}

impl Layer {
    fn defer_resize(&mut self, key: Key, ctx: &egui::Context) -> bool {
        if self.key == key
            || self.key.geometry != key.geometry
            || self.key.scale != key.scale
            || self.key.color != key.color
            || (self.key.logical == key.logical && self.resize.is_none())
        {
            self.resize = None;
            return false;
        }
        let now = ctx.input(|i| i.time);
        let resize = self
            .resize
            .take()
            .filter(|r| r.size == key.logical)
            .unwrap_or(Resize {
                size: key.logical,
                deadline: now + RESIZE_DELAY,
            });
        let remaining = resize.deadline - now;
        if remaining > 0. {
            self.resize = Some(resize);
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(remaining));
            return true;
        }
        false
    }
}

impl Minimap {
    pub(super) fn paint_roads(&mut self, painter: &egui::Painter, fit: &Fit) {
        let Some(geometry) = self.revision.filter(|_| !self.geometry.is_empty()) else {
            return;
        };
        let logical = fit.rect.size();
        let scale = painter.pixels_per_point();
        let limit = painter.ctx().input(|i| i.max_texture_side.min(MAX_SIDE));
        if limit == 0 {
            return;
        }
        let density = scale.min(limit as f32 / logical.max_elem());
        let mut key = Key {
            geometry,
            size: [logical.x, logical.y].map(|n| ((n * density).ceil() as usize).clamp(1, limit)),
            logical,
            scale,
            color: Color32::LIGHT_GRAY,
            min_width: 1.,
        };
        let mut destination = fit.rect;
        let mut raster_key = None;
        if let Some(layer) = &mut self.roads {
            if layer.defer_resize(key, painter.ctx()) {
                // The old image includes its own letterboxing. Map its world
                // extent through the current fit instead of stretching it.
                let old = fit.viewport(layer.view);
                let projected_width = (fit.rect.width() / fit.view.span[0])
                    .max(layer.key.min_width * old.width() / layer.key.logical.x);
                if projected_width >= key.min_width {
                    destination = old;
                    key = layer.key;
                } else {
                    // Leave room for further shrinking without a write on each frame.
                    key.min_width *= 1.5;
                }
            }
            if layer.key != key {
                raster_key = Some(key);
            }
        }
        if let Some(next) = raster_key {
            let tolerance = world_tolerance(fit, next.scale);
            self.geometry.ensure(tolerance);
            let image = rasterize(&self.geometry, fit, next);
            let layer = self.roads.as_mut().expect("road layer");
            if layer.key.size == next.size {
                layer
                    .texture
                    .set_partial([0, 0], image, TextureOptions::LINEAR);
            } else {
                layer.texture.set(image, TextureOptions::LINEAR);
            }
            layer.key = next;
            layer.view = fit.view;
        } else if self.roads.is_none() {
            let tolerance = world_tolerance(fit, key.scale);
            self.geometry.ensure(tolerance);
            let image = rasterize(&self.geometry, fit, key);
            let texture =
                painter
                    .ctx()
                    .load_texture("minimap roads", image, TextureOptions::LINEAR);
            self.roads = Some(Layer {
                key,
                view: fit.view,
                resize: None,
                texture,
            });
        }
        let layer = self.roads.as_ref().expect("road layer");
        painter.image(
            layer.texture.id(),
            destination,
            Rect::from_min_max(Pos2::ZERO, egui::pos2(1., 1.)),
            Color32::WHITE,
        );
    }
}

fn world_tolerance(fit: &Fit, scale: f32) -> f64 {
    let physical = f64::from(fit.rect.width() / fit.view.span[0]) * f64::from(scale);
    super::geometry::tolerance_for_density(physical)
}

fn rasterize(geometry: &Geometry, fit: &Fit, key: Key) -> ColorImage {
    let mut image = ColorImage::filled(key.size, Color32::TRANSPARENT);
    let pixels = Vec2::new(key.size[0] as f32, key.size[1] as f32);
    let local = Fit {
        rect: Rect::from_min_size(Pos2::ZERO, pixels),
        view: fit.view,
    };
    let width = (key.logical.x / fit.view.span[0]).max(key.min_width);
    let radius = (width * (pixels / key.logical).min_elem()).max(1.) * 0.5;
    for path in geometry.paths() {
        let mut points = path.iter().map(|&p| local.screen_at(p));
        let Some(mut a) = points.next() else { continue };
        if path.len() == 1 {
            stroke(&mut image, a, a, radius, key.color);
        }
        for b in points {
            stroke(&mut image, a, b, radius, key.color);
            a = b;
        }
    }
    image
}

// Distance to a finite segment gives round caps, including a dot for a zero-length lane.
// Use maximum coverage so shared endpoints do not darken or thicken the stroke.
fn stroke(image: &mut ColorImage, a: Pos2, b: Pos2, radius: f32, color: Color32) {
    let bounds = Rect::from_two_pos(a, b).expand(radius);
    let delta = b - a;
    let len_sq = delta.length_sq();
    let inv = if len_sq > 0. { len_sq.recip() } else { 0. };
    for y in bounds.min.y as usize..(bounds.max.y.ceil() as usize).min(image.size[1]) {
        for x in bounds.min.x as usize..(bounds.max.x.ceil() as usize).min(image.size[0]) {
            let pixel = &mut image[(x, y)];
            if pixel.a() == 255 {
                continue;
            }
            let offset = egui::pos2(x as f32 + 0.5, y as f32 + 0.5) - a;
            let t = (offset.dot(delta) * inv).clamp(0., 1.);
            let coverage = radius + 0.5 - (offset - delta * t).length();
            if coverage > f32::from(pixel.a()) / 255. {
                *pixel = color.gamma_multiply(coverage.min(1.));
            }
        }
    }
}
