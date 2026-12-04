//! The window: header bar, terminal pane, and the `--shot` / `--exit-after` timers.

use std::time::{Duration, Instant};

use egui::{Context, FontId, Pos2, Rect, Stroke, TextFormat, Vec2, text::LayoutJob};
use nook_core::palette::{ACCENT, BG_PANE, LINE, MUTED};

use crate::args::Args;
use crate::term::TermView;
use crate::theme::color;

const HEADER_H: f32 = 34.0;

pub struct NookApp {
    pub args: Args,
    term: TermView,
    label: String,
    start: Instant,
    /// Set when the frame that is on screen should be saved as the `--shot` PNG.
    pub shot_now: bool,
    shot_done: bool,
    /// Set when the window should close.
    pub close: bool,
}

impl NookApp {
    pub fn new(ctx: &Context, args: Args) -> Self {
        crate::fonts::install(ctx);
        crate::theme::apply(ctx);
        let label = match args.cmd.as_deref() {
            Some([prog, ..]) => {
                let stem = std::path::Path::new(prog).file_stem().map_or_else(|| prog.clone(), |s| s.to_string_lossy().into_owned());
                if stem.eq_ignore_ascii_case("claude") { "CLAUDE CODE".to_string() } else { stem.to_uppercase() }
            }
            _ => "NO PANE".to_string(),
        };
        let term = TermView::new(args.cmd.clone(), args.path.clone());
        Self { args, term, label, start: Instant::now(), shot_now: false, shot_done: false, close: false }
    }

    fn header(&self, ui: &egui::Ui, rect: Rect) {
        let p = ui.painter_at(rect);
        let mut job = LayoutJob::default();
        job.append(
            &self.label,
            0.0,
            TextFormat { font_id: FontId::proportional(11.0), color: color(ACCENT), extra_letter_spacing: 0.8, ..Default::default() },
        );
        let title = self.term.title();
        if !title.is_empty() {
            job.append(
                &format!("  \u{b7}  {title}"),
                0.0,
                TextFormat { font_id: FontId::proportional(12.0), color: color(MUTED), ..Default::default() },
            );
        }
        let galley = p.layout_job(job);
        let pos = Pos2::new(rect.min.x + 16.0, rect.center().y - galley.size().y / 2.0);
        p.galley(pos, galley, color(MUTED));
        let y = rect.max.y - 0.5;
        p.line_segment([Pos2::new(rect.min.x, y), Pos2::new(rect.max.x, y)], Stroke::new(1.0_f32, color(LINE)));
    }

    /// `--shot` and `--exit-after`. Asks for a repaint only at the moment something is due.
    fn timers(&mut self, ctx: &Context) {
        let elapsed = self.start.elapsed().as_secs_f64();
        let mut next: Option<f64> = None;
        let mut want = |at: f64| next = Some(next.map_or(at, |n: f64| n.min(at)));
        if (self.args.shot.is_some() || self.args.bench_frames.is_some()) && !self.shot_done {
            if elapsed >= self.args.shot_after {
                self.shot_now = true;
                self.shot_done = true;
            } else {
                want(self.args.shot_after);
            }
        }
        if let Some(t) = self.args.exit_after {
            if elapsed >= t {
                self.close = true;
            } else {
                want(t);
            }
        }
        if let Some(at) = next {
            ctx.request_repaint_after(Duration::from_secs_f64((at - elapsed).max(0.0) + 0.01));
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, color(BG_PANE));
        let header = Rect::from_min_size(full.min, Vec2::new(full.width(), HEADER_H));
        self.header(ui, header);
        let body = Rect::from_min_max(Pos2::new(full.min.x + 16.0, header.max.y + 8.0), Pos2::new(full.max.x - 12.0, full.max.y - 8.0));
        self.term.show(ui, body);
        self.timers(&ctx);
    }
}
