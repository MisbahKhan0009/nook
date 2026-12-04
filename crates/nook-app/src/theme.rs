//! The nook palette as egui visuals.

use egui::{Color32, Context, Stroke, Visuals};
use nook_core::palette::{ACCENT_DIM, BG_BAR, BG_PANE, LINE, Rgb, SELECT, TEXT};

pub fn color(c: Rgb) -> Color32 {
    Color32::from_rgb(c.0, c.1, c.2)
}

pub fn apply(ctx: &Context) {
    let mut v = Visuals::dark();
    v.panel_fill = color(BG_PANE);
    v.window_fill = color(BG_BAR);
    v.extreme_bg_color = color(BG_BAR);
    v.faint_bg_color = color(SELECT);
    v.window_stroke = Stroke::new(1.0_f32, color(LINE));
    v.override_text_color = Some(color(TEXT));
    v.selection.bg_fill = color(ACCENT_DIM);
    v.selection.stroke = Stroke::new(1.0_f32, color(TEXT));
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, color(LINE));
    ctx.set_visuals(v);
}
