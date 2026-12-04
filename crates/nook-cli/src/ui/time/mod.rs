//! Time screen (design/Time.dc.html): headline, stacked bars by day, share by project, and a
//! side panel with today's timeline, a 4-week heatmap and the month summary. Everything is
//! drawn from numbers the caller computed from the log; nothing here invents a value.
#![allow(dead_code)]

mod calendar;
mod chart;
mod main_col;
mod side;

#[cfg(test)]
mod tests;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::glyphs;
use crate::theme::*;
use crate::ui::draw::fill;
use crate::ui::headers::vline;

/// Heatmap level 1: the design's `#2c3d2e`, between the track and `ACCENT_DIM`.
pub const HEAT_1: Color = Color::Rgb(0x2C, 0x3D, 0x2E);

/// Heatmap and calendar fill for a level 0..=3.
pub fn heat_color(level: u8) -> Color {
    [LINE, HEAT_1, ACCENT_DIM, ACCENT][level.min(3) as usize]
}

/// Project colors by order of appearance: the design's fixed series.
pub fn project_color(i: usize) -> Color {
    [ACCENT, INFO, WARN, TEXT_2, ACCENT_DIM][i % 5]
}

pub const RIGHT_NOTE: &str = "open from launcher or ^P → time";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TimeMode {
    Day,
    #[default]
    Week,
    Month,
}

#[derive(Clone, Debug, Default)]
pub struct DayBar {
    /// `Mon 1`, `Thu`.
    pub label: String,
    /// `6.9h`, or `–` for a day that has not happened.
    pub total_text: String,
    /// (hours, project color index) from the bottom up.
    pub segs: Vec<(f32, usize)>,
    pub today: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ProjectRow {
    pub name: String,
    /// Project color index (`project_color`).
    pub color: usize,
    /// `15h 54m`.
    pub hours_text: String,
    /// `50%`.
    pub pct_text: String,
    /// 0..=1 of the widest bar.
    pub share: f32,
}

/// Today's timeline: blocks of active time over an hour axis.
#[derive(Clone, Debug, Default)]
pub struct TodayView {
    /// `5h 12m`.
    pub total: String,
    /// First and last hour on the axis (the design uses 9 to 21); 0/0 means 9 to 21.
    pub axis: (u8, u8),
    /// (start hour, end hour, project color index); hours since midnight as fractions.
    pub blocks: Vec<(f32, f32, usize)>,
}

#[derive(Clone, Debug, Default)]
pub struct CalDay {
    /// Heat level 0..=3.
    pub level: u8,
    pub today: bool,
    /// Short hours text (`5.2h`); empty for none.
    pub text: String,
}

/// The month calendar (month mode).
#[derive(Clone, Debug, Default)]
pub struct MonthCal {
    /// Weekday of the 1st, Monday = 0.
    pub first_weekday: u8,
    pub days: Vec<CalDay>,
}

#[derive(Clone, Debug, Default)]
pub struct MonthStats {
    pub total: String,
    pub daily_avg: String,
    /// `Nov 26 · 9h 10m`.
    pub longest: String,
    pub top_project: String,
}

#[derive(Clone, Debug, Default)]
pub struct TimeView {
    pub mode: TimeMode,
    /// `31h 40m`; `None` shows `–`.
    pub headline: Option<String>,
    /// `this week so far`.
    pub headline_note: String,
    /// (`▲ 12% vs last week`, up).
    pub delta: Option<(String, bool)>,
    /// (Claude active, you only), as `19h 05m`.
    pub split: Option<(String, String)>,
    pub bars: Vec<DayBar>,
    pub projects: Vec<ProjectRow>,
    pub today: Option<TodayView>,
    /// Last 4 weeks, Monday first, 28 levels 0..=3.
    pub heat: Vec<u8>,
    pub month: Option<MonthStats>,
    pub cal: Option<MonthCal>,
}

/// Bottom-bar hints for the time screen.
pub fn time_hints() -> Vec<(&'static str, &'static str)> {
    let lr = if glyphs::is_ascii() { "left/right" } else { "← →" };
    vec![("d w m", "day / week / month"), (lr, "previous / next"), ("enter", "open project"), ("esc", "back")]
}

/// Width of the right panel (border included) for a body `w` cells wide.
fn side_width(w: u16) -> u16 {
    match w {
        130.. => 48,
        100..130 => 40,
        _ => 0,
    }
}

pub fn time_screen(buf: &mut Buffer, area: Rect, v: &TimeView) {
    let area = area.intersection(buf.area);
    if area.width < 4 || area.height < 2 {
        return;
    }
    fill(buf, area, BG_PANE);
    let rw = side_width(area.width);
    if rw > 0 {
        let r = Rect { x: area.right() - rw, width: rw, ..area };
        vline(buf, r.x, area.y, area.bottom());
        side::draw_side(buf, r, v);
    }
    main_col::draw_main(buf, Rect { width: area.width - rw, ..area }, v);
}
