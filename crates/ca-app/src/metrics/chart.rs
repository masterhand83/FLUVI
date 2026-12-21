//! Labelled live charts. Rendering never changes the measured samples.
use super::{Metric, Point, Shell, egui};

impl Metric {
    pub(crate) fn colour(self, dark: bool) -> egui::Color32 {
        // Separate hues, with lighter variants for the dark map-control theme.
        let rgb = match (self, dark) {
            (Self::Density, false) => [0, 114, 178],
            (Self::Density, true) => [86, 180, 233],
            (Self::NetChange, false) => [166, 105, 0],
            (Self::NetChange, true) => [230, 159, 0],
            (Self::Speed, false) => [0, 128, 91],
            (Self::Speed, true) => [0, 200, 145],
            (Self::Throughput, false) => [155, 75, 135],
            (Self::Throughput, true) => [204, 121, 167],
            (Self::Entropy, false) => [190, 75, 0],
            (Self::Entropy, true) => [255, 130, 65],
        };
        egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2])
    }

    pub(crate) fn axis_key(self) -> &'static str {
        match self {
            Self::Density | Self::Speed => "metrics.axis.percentage",
            Self::NetChange | Self::Throughput => "metrics.axis.rate",
            Self::Entropy => "metrics.axis.entropy",
        }
    }

    pub(crate) fn range(self, points: &[Point]) -> (f64, f64) {
        let (minimum, maximum) =
            points
                .iter()
                .fold((0_f64, 0_f64), |(minimum, maximum), &point| {
                    let value = self.value(point);
                    (minimum.min(value), maximum.max(value))
                });
        // Always include zero. Extend below it for negative samples and leave
        // 10% beyond nonzero extremes without moving a zero-valued bound.
        let resolution = if matches!(self, Self::Entropy) {
            0.001
        } else {
            0.01
        };
        if minimum == maximum {
            return (0., resolution);
        }
        let padding = (maximum - minimum) * 0.1;
        (
            if minimum < 0. { minimum - padding } else { 0. },
            if maximum > 0. { maximum + padding } else { 0. },
        )
    }

    pub(crate) fn tick_label(self, value: f64) -> String {
        // Padding can add one decimal place beyond the recorded precision.
        let precision = if matches!(self, Self::Entropy) { 4 } else { 3 };
        let value = if value.abs() < 0.5 * 10_f64.powi(-(precision as i32)) {
            0.
        } else {
            value
        };
        let label = format!("{value:.precision$}");
        let trimmed = label.trim_end_matches('0');
        if trimmed.ends_with('.') {
            format!("{trimmed}0")
        } else {
            trimmed.to_owned()
        }
    }
}

pub(super) fn show(
    ui: &mut egui::Ui,
    points: &[Point],
    metric: Metric,
    shell: &Shell,
    height: f32,
) {
    let colour = crate::contrast::against(
        metric.colour(ui.visuals().dark_mode),
        &[ui.visuals().extreme_bg_color],
        crate::contrast::GRAPHIC,
    );
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::hover(),
    );
    let painter = ui.painter();
    let text = ui.visuals().text_color();
    let axis = egui::Stroke::new(1_f32, ui.visuals().weak_text_color());
    let grid = egui::Stroke::new(
        1_f32,
        ui.visuals().extreme_bg_color.lerp_to_gamma(axis.color, 0.2),
    );
    let font = egui::FontId::proportional(9.);
    let (minimum, maximum) = metric.range(points);
    let tick_values = [minimum, 0., maximum];
    let tick_labels = tick_values.map(|value| metric.tick_label(value));
    let label_width = tick_labels
        .iter()
        .map(|label| {
            painter
                .layout_no_wrap(label.clone(), font.clone(), text)
                .size()
                .x
        })
        .fold(19_f32, f32::max);
    let plot = egui::Rect::from_min_max(
        rect.min + egui::vec2(label_width + 6., 8.),
        rect.max - egui::vec2(5., 8.),
    );
    let value_y = |value: f64| {
        plot.bottom() - ((value - minimum) / (maximum - minimum)) as f32 * plot.height()
    };
    let position = |index: usize, point: Point| {
        let fraction = if points.len() <= 1 {
            0.5
        } else {
            index as f32 / (points.len() - 1) as f32
        };
        egui::pos2(
            plot.left() + fraction * plot.width(),
            value_y(metric.value(point)),
        )
    };
    painter.rect_filled(rect, 4., ui.visuals().extreme_bg_color);
    for (index, (value, label)) in tick_values.into_iter().zip(tick_labels).enumerate() {
        if value == 0. && index != 1 {
            continue;
        }
        let y = value_y(value);
        painter.line_segment(
            [egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)],
            if value == 0. {
                egui::Stroke::new(1.5_f32, axis.color)
            } else {
                grid
            },
        );
        // Keep the zero label readable when one sign has a much smaller range.
        if value != 0. && (y - value_y(0.)).abs() < font.size + 2. {
            continue;
        }
        painter.text(
            egui::pos2(plot.left() - 6., y),
            egui::Align2::RIGHT_CENTER,
            label,
            font.clone(),
            text,
        );
    }
    if points.is_empty() {
        return;
    }
    let path: Vec<_> = points
        .iter()
        .enumerate()
        .map(|(i, &p)| position(i, p))
        .collect();
    if path.len() > 1 {
        let series = painter.with_clip_rect(plot);
        if crate::themes::glow::enabled(ui.ctx()) {
            for (width, opacity) in [(6_f32, 0.09), (3., 0.22)] {
                series.add(egui::Shape::line(
                    path.clone(),
                    egui::Stroke::new(width, colour.gamma_multiply(opacity)),
                ));
            }
        }
        series.add(egui::Shape::line(path, egui::Stroke::new(1_f32, colour)));
    }
    let hovered = response.hover_pos().map(|pointer| {
        (((pointer.x - plot.left()) / plot.width()).clamp(0., 1.)
            * points.len().saturating_sub(1) as f32)
            .round() as usize
    });
    let index = hovered.unwrap_or(points.len() - 1);
    let marker = position(index, points[index]);
    painter.line_segment(
        [
            egui::pos2(marker.x, plot.top()),
            egui::pos2(marker.x, plot.bottom()),
        ],
        egui::Stroke::new(0.75_f32, axis.color),
    );
    painter.circle_filled(marker, if hovered.is_some() { 4. } else { 2. }, colour);
    if hovered.is_some() {
        let point = points[index];
        let label = painter.layout_no_wrap(
            format!("{} · {}", point.clock.numeric(), metric.formatted(point)),
            font,
            text,
        );
        let anchor = egui::Align2::RIGHT_TOP
            .anchor_size(rect.right_top() + egui::vec2(-4., 2.), label.size());
        painter.rect_filled(anchor.expand(2.), 3., ui.visuals().window_fill());
        painter.galley(anchor.min, label, text);
        response.show_tooltip_ui(|ui| {
            let [title, time, value, status] = metric.tooltip(point, shell.translator());
            crate::tooltip::card(ui, &title, &format!("{time}\n{value}\n{status}"));
        });
    }
}
