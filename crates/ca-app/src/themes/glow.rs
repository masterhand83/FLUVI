use eframe::egui::{self, Color32, Shape, Stroke, StrokeKind, epaint::ClippedShape};

pub(crate) const THEME: &str = "synthwave-84";

#[derive(Default)]
struct Glow {
    enabled: bool,
    accent: Color32,
    border: Color32,
    scratch: Vec<ClippedShape>,
}

pub(crate) fn configure(ctx: &egui::Context, visuals: &egui::Visuals, enabled: bool) {
    if !enabled && ctx.plugin_opt::<Glow>().is_none() {
        return;
    }
    let plugin = ctx.plugin_or_default::<Glow>();
    let mut glow = plugin.lock();
    glow.enabled = enabled;
    glow.accent = visuals.hyperlink_color;
    glow.border = visuals.window_stroke.color;
}

pub(crate) fn enabled(ctx: &egui::Context) -> bool {
    ctx.plugin_opt::<Glow>()
        .is_some_and(|plugin| plugin.lock().enabled)
}

// Bake the halo into the cached white mask so it follows each widget's tint.
pub(crate) fn soften_icon_edges(icon: &mut egui::ColorImage) {
    let alpha = image::GrayImage::from_fn(icon.width() as u32, icon.height() as u32, |x, y| {
        image::Luma([icon[(x as usize, y as usize)].a()])
    });
    let halo = image::imageops::blur(&alpha, 5.);
    for (pixel, &blur) in icon.pixels.iter_mut().zip(halo.as_raw()) {
        let a = pixel.a();
        *pixel = Color32::from_white_alpha(a + ((255 - a) as f32 * blur as f32 / 510.) as u8);
    }
}

impl egui::Plugin for Glow {
    fn debug_name(&self) -> &'static str {
        "Synthwave glow"
    }

    fn output_hook(&mut self, output: &mut egui::FullOutput) {
        if !self.enabled {
            return;
        }
        let accent = |color| {
            color == self.accent
                || crate::metrics::Metric::ALL
                    .iter()
                    .any(|m| m.colour(true) == color)
        };
        // Keep each halo behind its source, with the original clipping and layer order.
        for item in output.shapes.drain(..) {
            let mut behind = |shape| {
                self.scratch.push(ClippedShape {
                    clip_rect: item.clip_rect,
                    shape,
                })
            };
            match &item.shape {
                Shape::Rect(rect)
                    if !rect.stroke.is_empty()
                        && (rect.stroke.color == self.border || accent(rect.stroke.color)) =>
                {
                    let color = if rect.stroke.color == self.border {
                        self.accent.gamma_multiply(0.24)
                    } else {
                        rect.stroke.color.gamma_multiply(0.42)
                    };
                    let halo = egui::epaint::RectShape::stroke(
                        rect.rect,
                        rect.corner_radius,
                        Stroke::new(3_f32, color),
                        StrokeKind::Middle,
                    )
                    .with_blur_width(5.);
                    behind(Shape::Rect(halo));
                }
                Shape::Text(text) => {
                    let color = text.override_text_color.unwrap_or_else(|| {
                        text.galley
                            .job
                            .sections
                            .first()
                            .map(|s| s.format.color)
                            .filter(|&c| c != Color32::PLACEHOLDER)
                            .unwrap_or(text.fallback_color)
                    });
                    if accent(color) && text.galley.job.sections.len() == 1 {
                        for offset in [egui::Vec2::X, -egui::Vec2::X, egui::Vec2::Y, -egui::Vec2::Y]
                        {
                            let mut halo = text.clone();
                            halo.pos += offset;
                            halo.opacity_factor *= 0.16;
                            behind(Shape::Text(halo));
                        }
                    }
                }
                _ => {}
            }
            self.scratch.push(item);
        }
        std::mem::swap(&mut self.scratch, &mut output.shapes);
    }
}
