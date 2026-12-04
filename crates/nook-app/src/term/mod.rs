//! The terminal widget: a `PtyPane` painted as a cell grid inside a rectangle.

mod colors;
mod grid;
mod keys;
mod paint;
mod wheel;

use std::path::PathBuf;

use egui::{self, Align2, Event, EventFilter, FontId, Rect, Sense, Ui};
use nook_core::palette::{BG_PANE, MUTED, TEXT_2};
use nook_core::pty::PtyPane;

use crate::theme::color;

pub struct TermView {
    cmd: Option<Vec<String>>,
    cwd: PathBuf,
    pane: Option<PtyPane>,
    /// Why the last spawn failed.
    error: Option<String>,
    palette: colors::Palette,
    wheel_acc: f32,
}

impl TermView {
    pub fn new(cmd: Option<Vec<String>>, cwd: PathBuf) -> Self {
        Self { cmd, cwd, pane: None, error: None, palette: colors::Palette::new(), wheel_acc: 0.0 }
    }

    /// The program's window title (OSC 0/2), or "".
    pub fn title(&self) -> String {
        self.pane.as_ref().map(PtyPane::title).unwrap_or_default()
    }

    fn spawn(&mut self, ctx: &egui::Context, cols: u16, rows: u16) {
        let Some(cmd) = &self.cmd else { return };
        let repaint = ctx.clone();
        match PtyPane::spawn(cmd, &self.cwd, cols, rows, &[], move || repaint.request_repaint()) {
            Ok(p) => {
                self.pane = Some(p);
                self.error = None;
            }
            Err(e) => {
                self.pane = None;
                self.error = Some(format!("{e:#}"));
            }
        }
    }

    /// Draw into `rect` and handle input. Repaints only on PTY output or input.
    pub fn show(&mut self, ui: &mut Ui, rect: Rect) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter_at(rect);
        if self.cmd.is_none() {
            let text = "no terminal pane \u{b7} started with --cmd none";
            painter.text(rect.center(), Align2::CENTER_CENTER, text, FontId::proportional(13.0), color(MUTED));
            return;
        }
        let m = paint::metrics(&ctx);
        let (cols, rows) = grid::dims(rect.width(), rect.height(), &m);
        let id = ui.make_persistent_id("nook-terminal");
        let response = ui.interact(rect, id, Sense::click());
        let focused = ctx.input(|i| i.focused);
        ui.memory_mut(|mem| {
            mem.request_focus(id);
            mem.set_focus_lock_filter(id, EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true });
        });

        if self.pane.is_none() && self.error.is_none() {
            self.spawn(&ctx, cols, rows);
        }
        let ended = self.pane.as_mut().is_some_and(|p| p.exited().is_some() && p.output_ended());
        if self.pane.is_none() || ended {
            let enter = ctx.input(|i| i.events.iter().any(|e| matches!(e, Event::Key { key: egui::Key::Enter, pressed: true, .. })));
            if enter {
                self.pane = None;
                self.spawn(&ctx, cols, rows);
            }
        }
        let Some(pane) = self.pane.as_mut() else {
            centered_note(&painter, rect, self.error.clone().map_or_else(|| "session ended".into(), |e| format!("could not start: {e}")));
            return;
        };
        if !ended {
            pane.resize(cols, rows);
            let events = ctx.input(|i| if i.focused { i.events.clone() } else { Vec::new() });
            let (app_cursor, bracketed) = pane.with_screen(|s| (s.application_cursor(), s.bracketed_paste()));
            let bytes = keys::encode(&events, app_cursor, bracketed);
            if !bytes.is_empty() {
                let back = pane.scrolled();
                if back > 0 {
                    pane.scroll_lines(-i32::try_from(back).unwrap_or(i32::MAX));
                }
                pane.write(&bytes);
            }
            if response.hovered() || ctx.input(|i| i.pointer.hover_pos().is_some_and(|p| rect.contains(p))) {
                let n = wheel::notches(&events_all(&ctx), &mut self.wheel_acc, m.ch);
                let (col, row) = cell_under_pointer(&ctx, rect, &m, cols, rows);
                for _ in 0..n.unsigned_abs() {
                    pane.wheel(n > 0, col, row);
                }
            }
        }
        let scrolled = pane.scrolled() > 0;
        pane.with_screen(|screen| {
            let (cr, cc) = screen.cursor_position();
            let cursor = (!screen.hide_cursor() && !scrolled && !ended).then_some(paint::CursorView { row: cr, col: cc, focused });
            paint::paint(&painter, rect.min, screen, &self.palette, &m, cursor);
        });
        if ended {
            centered_note(&painter, rect, "session ended \u{b7} press Enter to restart".to_string());
        }
    }
}

fn cell_under_pointer(ctx: &egui::Context, rect: Rect, m: &grid::Metrics, cols: u16, rows: u16) -> (u16, u16) {
    let p = ctx.input(|i| i.pointer.hover_pos()).unwrap_or(rect.min);
    let c = ((p.x - rect.min.x) / m.cw).floor().clamp(0.0, f32::from(cols - 1));
    let r = ((p.y - rect.min.y) / m.ch).floor().clamp(0.0, f32::from(rows - 1));
    (c as u16, r as u16)
}

fn centered_note(painter: &egui::Painter, rect: Rect, text: String) {
    let galley = painter.layout_no_wrap(text, FontId::proportional(13.0), color(TEXT_2));
    let pos = rect.center() - galley.size() / 2.0;
    let pad = egui::vec2(16.0, 10.0);
    let bg = Rect::from_min_size(pos - pad, galley.size() + pad * 2.0);
    painter.rect_filled(bg, 6.0, color(BG_PANE));
    painter.rect_stroke(bg, 6.0, egui::Stroke::new(1.0_f32, color(MUTED)), egui::StrokeKind::Inside);
    painter.galley(pos, galley, color(TEXT_2));
}

fn events_all(ctx: &egui::Context) -> Vec<Event> {
    ctx.input(|i| i.events.clone())
}
