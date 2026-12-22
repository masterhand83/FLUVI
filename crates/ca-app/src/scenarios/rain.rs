//! UI-only rain. All surfaces share the same plane in the top-down map.
use ca_core::camera::Camera;
use eframe::egui::{Color32, Painter, Rect, Stroke, Vec2, vec2};

const MAX_DROPS: usize = 480;
const FALL: f32 = 0.48;
const SPLASH: f32 = 0.15;

pub(super) struct Rain {
    particles: Vec<Drop>,
    seed: u32,
    last: f64,
    load: f32,
}

impl Default for Rain {
    fn default() -> Self {
        Self {
            particles: Vec::with_capacity(MAX_DROPS),
            seed: 0,
            last: 0.,
            load: 0.,
        }
    }
}

struct Drop {
    landing: Vec2,
    velocity: Vec2,
    stroke: Stroke,
    age: f32,
    impact: Option<[f32; 2]>,
}

impl Drop {
    fn new(seed: &mut u32, age: f32) -> Self {
        // Local random stream, independent of simulation trials.
        let mut unit = || {
            *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (*seed >> 8) as f32 / 16777216.
        };
        let speed = 320. + 300. * unit();
        Self {
            landing: vec2(unit(), unit()),
            velocity: vec2(-0.12 - 0.13 * unit(), 1.) * speed,
            stroke: Stroke::new(
                0.65 + 0.65 * unit(),
                Color32::from_rgba_unmultiplied(157, 197, 226, (65. + 70. * unit()) as u8),
            ),
            age,
            impact: None,
        }
    }

    fn paint(&mut self, painter: &Painter, rect: Rect, camera: &Camera, splash: bool) {
        let landing = rect.size() * self.landing;
        if self.age < FALL {
            let tip = rect.min + landing - self.velocity * (FALL - self.age);
            let mut stroke = self.stroke;
            stroke.color = stroke.color.gamma_multiply((self.age / 0.08).min(1.));
            painter.line_segment([tip - self.velocity * 0.024, tip], stroke);
        } else if splash {
            // Anchor the splash to the surface during a pan or zoom.
            let world = self
                .impact
                .get_or_insert_with(|| camera.screen_to_world(landing.into()));
            let center = rect.min + Vec2::from(camera.world_to_screen(*world));
            let t = (self.age - FALL) / SPLASH;
            let stroke = Stroke::new(1_f32, self.stroke.color.gamma_multiply(1. - t));
            for side in [-1., 1.] {
                let offset = vec2(side * (1. + 4. * t), -10. * t * (1. - t));
                painter.line_segment([center + offset * 0.55, center + offset], stroke);
            }
        }
    }
}

impl Rain {
    fn budget(&mut self, area: f32, probability: f32, dt: f32) -> (usize, usize) {
        // Shed splashes first. Recover slowly to avoid flicker around the threshold.
        if dt > 0.023 {
            self.load = (self.load + dt).min(1.);
        } else if dt < 0.019 {
            self.load = (self.load - dt * 0.4).max(0.);
        }
        let density = 45. + 335. * probability.clamp(0., 1.);
        let full = (area * density / 1e6).clamp(12., MAX_DROPS as f32);
        let drops = full * (1. - (self.load - 0.5).max(0.) * 1.3);
        let splashes = full * (0.55 - self.load).max(0.05);
        (drops as usize, splashes as usize)
    }

    pub(super) fn paint(
        &mut self,
        painter: &Painter,
        rect: Rect,
        camera: &Camera,
        probability: f32,
    ) {
        let now = painter.ctx().input(|i| i.time);
        let mut dt = (now - self.last) as f32;
        self.last = now;
        if !(0.0..=0.2).contains(&dt) {
            self.particles.clear();
            self.load = 0.;
            dt = 0.;
        }
        let (count, splashes) = self.budget(rect.area(), probability, dt);
        let painter = painter.with_clip_rect(rect);
        self.particles.truncate(count);
        while self.particles.len() < count {
            // Stagger new drops, including those added by the probability slider.
            let phase = (self.particles.len() as f32 * 0.618_034).fract();
            self.particles
                .push(Drop::new(&mut self.seed, phase * (FALL + SPLASH)));
        }
        for (index, drop) in self.particles.iter_mut().enumerate() {
            drop.age += dt;
            if drop.age >= FALL + SPLASH {
                *drop = Drop::new(&mut self.seed, drop.age - (FALL + SPLASH));
            }
            drop.paint(&painter, rect, camera, index < splashes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui;

    #[test]
    fn density_is_bounded_and_slow_frames_reduce_splashes_first() {
        let mut rain = Rain::default();
        let drizzle = rain.budget(1e6, 0.01, 0.);
        let heavy = rain.budget(1e6, 1., 0.);
        assert!(heavy.0 > drizzle.0 * 3);
        assert!(rain.budget(8e6, 1., 0.).0 <= 480);
        let first = rain.budget(1e6, 1., 0.04);
        assert_eq!(first.0, heavy.0);
        assert!(first.1 < heavy.1);
        for _ in 0..30 {
            rain.budget(1e6, 1., 0.04);
        }
        assert!(rain.budget(1e6, 1., 0.).0 < heavy.0);
        for _ in 0..200 {
            rain.budget(1e6, 1., 0.016);
        }
        assert_eq!(rain.budget(1e6, 1., 0.), heavy);
    }

    #[test]
    fn streak_lands_then_splash_follows_map_pan() {
        let ctx = egui::Context::default();
        let mut camera = Camera::fit([200., 200.], [200., 200.]);
        camera.zoom_at([100., 100.], 2.);
        let mut drop = Drop::new(&mut 42, 0.);
        drop.landing = Vec2::splat(0.5);
        let mut draw = |age, camera: &Camera| {
            drop.age = age;
            ctx.run(Default::default(), |ctx| {
                drop.paint(
                    &ctx.debug_painter(),
                    Rect::from_min_size(egui::Pos2::ZERO, Vec2::splat(200.)),
                    camera,
                    true,
                );
            })
            .shapes
            .into_iter()
            .filter_map(|shape| match shape.shape {
                egui::Shape::LineSegment { points, .. } => Some(points),
                _ => None,
            })
            .collect::<Vec<_>>()
        };
        let fall = draw(0.4, &camera);
        assert_eq!(fall.len(), 1);
        assert!(fall[0][0].y < fall[0][1].y && fall[0][1].y < 100.);
        let splash = draw(0.5, &camera);
        assert_eq!(splash.len(), 2);
        assert!(splash[0][1].x < 100. && splash[1][1].x > 100.);
        camera.pan([20., 0.]);
        let moved = draw(0.55, &camera);
        assert!(((moved[0][1].x + moved[1][1].x) / 2. - 120.).abs() < 0.01);
    }
}
