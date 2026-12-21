//! WCAG contrast for opaque sRGB colors.
use eframe::egui::{Color32, Visuals};

pub(crate) const TEXT: f64 = 4.5;
pub(crate) const GRAPHIC: f64 = 3.0;

fn luminance(color: Color32) -> f64 {
    let linear = |channel| {
        let x = f64::from(channel) / 255.;
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
}

pub(crate) fn against(color: Color32, backgrounds: &[Color32], minimum: f64) -> Color32 {
    let color = if color.is_opaque() {
        color
    } else {
        color.to_opaque()
    };
    let foreground = luminance(color);
    let range = backgrounds
        .iter()
        .map(|&bg| luminance(bg))
        .fold((1_f64, 0_f64), |(low, high), y| (low.min(y), high.max(y)));
    let (low, high) = range;
    let darkest = (low + 0.05) / minimum - 0.05;
    let lightest = (high + 0.05) * minimum - 0.05;
    if foreground <= darkest || foreground >= lightest {
        return color;
    }
    // Pick a reachable side of the whole range. Keep the hue by mixing toward
    // that endpoint only as far as needed.
    let (endpoint, target) =
        if lightest > 1. || (darkest >= 0. && foreground - darkest < lightest - foreground) {
            (Color32::BLACK, darkest)
        } else {
            (Color32::WHITE, lightest)
        };
    let passes = |candidate| {
        let y = luminance(candidate);
        if endpoint == Color32::BLACK {
            y <= target
        } else {
            y >= target
        }
    };
    let (mut fail, mut pass) = (0, 256);
    while pass - fail > 1 {
        let mid = (fail + pass) / 2;
        if passes(color.lerp_to_gamma(endpoint, mid as f32 / 256.)) {
            pass = mid;
        } else {
            fail = mid;
        }
    }
    color.lerp_to_gamma(endpoint, pass as f32 / 256.)
}

fn surfaces(v: &Visuals) -> [Color32; 3] {
    [v.panel_fill, v.window_fill, v.extreme_bg_color]
}

pub(crate) fn ui_text(color: Color32, v: &Visuals) -> Color32 {
    let [panel, window, input] = surfaces(v);
    against(
        color,
        &[
            panel,
            window,
            input,
            v.widgets.inactive.bg_fill,
            v.widgets.hovered.bg_fill,
            v.widgets.active.bg_fill,
        ],
        TEXT,
    )
}

pub(crate) fn apply_theme(v: &mut Visuals) {
    let text = v.text_color();
    // Use the main panel's polarity for imported palettes that mix very light
    // and very dark surfaces. A single foreground must also work in menus.
    let light_ink = luminance(v.panel_fill) < (1.05_f64 * 0.05).sqrt() - 0.05;
    let ink = if light_ink {
        Color32::WHITE
    } else {
        Color32::BLACK
    };
    let fit = |bg| against(bg, &[ink], TEXT);
    v.panel_fill = fit(v.panel_fill);
    v.window_fill = fit(v.window_fill);
    v.extreme_bg_color = fit(v.extreme_bg_color);
    for widget in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        widget.bg_fill = fit(widget.bg_fill);
        // A transparent weak fill leaves the surrounding surface visible.
        if widget.weak_bg_fill != Color32::TRANSPARENT {
            widget.weak_bg_fill = fit(widget.weak_bg_fill);
        }
    }
    fit_selection(v, ink);
    v.text_edit_bg_color = Some(v.extreme_bg_color);
    v.faint_bg_color = v.window_fill;
    v.code_bg_color = v.extreme_bg_color;
    let [panel, window, input] = surfaces(v);
    let backgrounds = [
        panel,
        window,
        input,
        v.widgets.noninteractive.bg_fill,
        v.widgets.noninteractive.weak_bg_fill,
        v.widgets.inactive.bg_fill,
        v.widgets.inactive.weak_bg_fill,
        v.widgets.hovered.bg_fill,
        v.widgets.hovered.weak_bg_fill,
        v.widgets.active.bg_fill,
        v.widgets.active.weak_bg_fill,
        v.widgets.open.bg_fill,
        v.widgets.open.weak_bg_fill,
    ];
    let backgrounds = backgrounds.map(|bg| {
        if bg == Color32::TRANSPARENT {
            panel
        } else {
            bg
        }
    });
    v.weak_text_color = Some(against(v.weak_text_color(), &backgrounds, TEXT));
    v.hyperlink_color = against(v.hyperlink_color, &backgrounds, TEXT);
    v.warn_fg_color = against(v.warn_fg_color, &backgrounds, TEXT);
    v.error_fg_color = against(v.error_fg_color, &backgrounds, TEXT);
    v.window_stroke.color = against(v.window_stroke.color, &[panel, window, input], GRAPHIC);
    v.text_cursor.stroke.color = against(v.text_cursor.stroke.color, &[input], GRAPHIC);
    v.widgets.noninteractive.fg_stroke.color = text;
    for widget in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        widget.fg_stroke.color = against(widget.fg_stroke.color, &backgrounds, TEXT);
        widget.bg_stroke.color = against(widget.bg_stroke.color, &backgrounds, GRAPHIC);
    }
    for widget in [
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.open,
    ] {
        widget.bg_stroke.width = 1.;
    }
    v.widgets.active.bg_stroke.width = 2.;
}

fn fit_selection(v: &mut Visuals, ink: Color32) {
    let fill = against(v.selection.bg_fill, &surfaces(v), GRAPHIC);
    // egui uses the selected text color for the focused text field border.
    let stroke = against(v.selection.stroke.color, &[fill], TEXT);
    let input = v.extreme_bg_color;
    if against(stroke, &[input], GRAPHIC) == stroke {
        v.selection.bg_fill = fill;
        v.selection.stroke.color = stroke;
    } else {
        // A mid-tone can contrast with both an extreme input and an opposite
        // selection. Only move the input further toward its endpoint if needed.
        let (neutral, minimum) = if ink == Color32::WHITE {
            (Color32::from_gray(113), 15.5)
        } else {
            (Color32::from_gray(119), 15.)
        };
        v.extreme_bg_color = against(input, &[ink], minimum);
        v.selection.bg_fill = against(fill, &[neutral], TEXT);
        v.selection.stroke.color = neutral;
    }
    v.selection.stroke.width = 2.;
}
