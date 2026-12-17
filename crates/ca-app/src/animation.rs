/// Use instant transitions for widgets that read animation timing from the egui
/// context and do not expose a per-widget setting for it.
pub(crate) fn instant<R>(ctx: &egui::Context, show: impl FnOnce() -> R) -> R {
    let style = ctx.style();
    ctx.style_mut(|style| style.animation_time = 0.);
    let result = show();
    ctx.set_style(style);
    result
}

#[cfg(test)]
mod tests {
    use super::instant;

    #[test]
    fn scoped_area_opens_at_full_opacity_while_another_area_fades() {
        let ctx = egui::Context::default();
        let show = |id, x| {
            egui::Area::new(egui::Id::new(id))
                .fixed_pos([x, 0.])
                .show(&ctx, |ui| {
                    ui.label(id);
                    ui.opacity()
                })
                .inner
        };

        // Let egui measure each area before checking the first visible frame.
        let _ = ctx.run(egui::RawInput::default(), |_| {
            instant(&ctx, || show("instant", 0.));
            show("default", 100.);
        });
        let _ = ctx.run(egui::RawInput::default(), |_| {
            assert_eq!(instant(&ctx, || show("instant", 0.)), 1.);
            assert!(show("default", 100.) < 1.);
        });
    }
}
