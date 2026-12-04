//! The time screen's model: spans from the log become a `TimeView` for day, week or month,
//! previous / next, and CSV export. Numbers come only from the spans; nothing is invented.

use std::path::PathBuf;

use chrono::{Datelike, Duration, FixedOffset, Months, NaiveDate};

use super::{Env, Host, Outcome};
use crate::input::{Key, Mods};
use crate::recent::home_short;
use crate::timelog::stats::{self, day_start, fmt_hm, local_date, week_start_of};
use crate::timelog::{Kind, Span, csv, store};
use crate::ui::{CalDay, DayBar, MonthCal, MonthStats, ProjectRow, TimeMode, TimeView, TodayView};

const DAY: i64 = 86_400;
const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

#[derive(Default)]
pub(super) struct TimeUi {
    pub mode: TimeMode,
    /// Ranges back from now: 0 is this day / week / month, -1 the one before.
    pub offset: i64,
    pub spans: Vec<Span>,
}

/// The local-time range a mode and offset select.
pub(super) struct Range {
    pub from: i64,
    pub to: i64,
    /// First day of the range.
    pub start: NaiveDate,
    pub label: String,
}

pub(super) fn mode_name(mode: TimeMode) -> &'static str {
    match mode {
        TimeMode::Day => "day",
        TimeMode::Week => "week",
        TimeMode::Month => "month",
    }
}

fn short(d: NaiveDate) -> String {
    format!("{} {}", d.format("%b"), d.day())
}

pub(super) fn range(mode: TimeMode, offset: i64, now: i64, tz: FixedOffset) -> Range {
    let today = local_date(now, tz);
    match mode {
        TimeMode::Day => {
            let d = today + Duration::days(offset);
            let from = day_start(d, tz);
            Range { from, to: from + DAY, start: d, label: format!("{} {}", d.format("%a"), short(d)) }
        }
        TimeMode::Week => {
            let ws = week_start_of(today) + Duration::weeks(offset);
            let from = day_start(ws, tz);
            let label = format!("{} – {}", short(ws), short(ws + Duration::days(6)));
            Range { from, to: from + 7 * DAY, start: ws, label }
        }
        TimeMode::Month => {
            let first = today.with_day(1).unwrap_or(today);
            let back = Months::new(offset.unsigned_abs() as u32);
            let first = first.checked_sub_months(back).unwrap_or(first);
            let next = first.checked_add_months(Months::new(1)).unwrap_or(first + Duration::days(31));
            let label = first.format("%B %Y").to_string();
            Range { from: day_start(first, tz), to: day_start(next, tz), start: first, label }
        }
    }
}

/// Spans cut to `[from, to)`, dropping the ones outside.
pub(super) fn clip(spans: &[Span], from: i64, to: i64) -> Vec<Span> {
    spans
        .iter()
        .filter(|s| s.end > from && s.start < to && s.end > s.start)
        .map(|s| Span { start: s.start.max(from), end: s.end.min(to), ..s.clone() })
        .collect()
}

/// Project name -> color index, in order of first use.
#[derive(Default)]
struct Colors(Vec<String>);

impl Colors {
    fn idx(&mut self, name: &str) -> usize {
        match self.0.iter().position(|n| n == name) {
            Some(i) => i,
            None => {
                self.0.push(name.to_string());
                self.0.len() - 1
            }
        }
    }
}

/// Heat level 0..=3 for a day's seconds.
fn level(secs: i64) -> u8 {
    match secs {
        ..=0 => 0,
        1..7200 => 1,
        7200..14_400 => 2,
        _ => 3,
    }
}

fn hours(secs: i64) -> String {
    format!("{:.1}h", secs as f32 / 3600.0)
}

fn day_secs(spans: &[Span], day: NaiveDate, tz: FixedOffset) -> i64 {
    let a = day_start(day, tz);
    clip(spans, a, a + DAY).iter().map(Span::secs).sum()
}

fn pct_text(share: f32) -> String {
    format!("{}%", (share * 100.0).round() as i64)
}

/// Build the view for `mode` / `offset` at clock `now` from every loaded span.
pub(super) fn build(spans: &[Span], mode: TimeMode, offset: i64, now: i64, tz: FixedOffset) -> TimeView {
    let today = local_date(now, tz);
    let r = range(mode, offset, now, tz);
    let in_range = clip(spans, r.from, r.to);
    let total: i64 = in_range.iter().map(Span::secs).sum();
    let mut colors = Colors::default();

    let shares = stats::by_project(&in_range, r.from, r.to);
    let widest = shares.first().map_or(1.0, |p| p.2).max(f32::EPSILON);
    let projects = shares
        .iter()
        .map(|(name, secs, share)| ProjectRow {
            name: name.clone(),
            color: colors.idx(name),
            hours_text: fmt_hm(*secs),
            pct_text: pct_text(*share),
            share: share / widest,
        })
        .collect();

    let (note_now, note_past) = match mode {
        TimeMode::Day => ("today so far", "that day"),
        TimeMode::Week => ("this week so far", "that week"),
        TimeMode::Month => ("this month so far", "that month"),
    };
    let mut v = TimeView {
        mode,
        headline: (total > 0).then(|| fmt_hm(total)),
        headline_note: if offset == 0 { note_now } else { note_past }.into(),
        projects,
        ..TimeView::default()
    };
    if total > 0 {
        let claude: i64 = in_range.iter().filter(|s| s.kind == Kind::Claude).map(Span::secs).sum();
        v.split = Some((fmt_hm(claude), fmt_hm(total - claude)));
    }

    if mode == TimeMode::Week {
        let w = stats::week_summary(spans, r.start, tz);
        v.delta = w.vs_last_week_pct.map(|p| {
            let up = p >= 0.0;
            let arrow = match (up, crate::glyphs::is_ascii()) {
                (true, false) => "▲",
                (false, false) => "▼",
                (true, true) => "^",
                (false, true) => "v",
            };
            (format!("{arrow} {}% vs last week", p.abs().round() as i64), up)
        });
        v.bars = stats::by_day(spans, r.start, tz)
            .iter()
            .enumerate()
            .map(|(i, d)| DayBar {
                label: WEEKDAYS[i].into(),
                total_text: if d.total() > 0 { hours(d.total()) } else { "–".into() },
                segs: d.by_project.iter().map(|(n, s)| (*s as f32 / 3600.0, colors.idx(n))).collect(),
                today: r.start + Duration::days(i as i64) == today,
            })
            .collect();
    }

    // Day mode shows the chosen day; the side panel always shows today.
    let tl_day = if mode == TimeMode::Day { r.start } else { today };
    v.today = today_view(spans, tl_day, tz, &mut colors);

    v.heat = stats::heatmap(spans, today, 4, tz).iter().flatten().map(|d| level(d.unwrap_or(0))).collect();

    let month = if mode == TimeMode::Month { r.start } else { today };
    let m = stats::month_summary(spans, month, today, tz);
    if m.total > 0 {
        v.month = Some(MonthStats {
            total: fmt_hm(m.total),
            daily_avg: fmt_hm(m.daily_avg),
            longest: m.longest_day.map(|(d, s)| format!("{} · {}", short(d), fmt_hm(s))).unwrap_or_default(),
            top_project: m.top_project.unwrap_or_default(),
        });
    }
    if mode == TimeMode::Month {
        let next = r.start.checked_add_months(Months::new(1)).unwrap_or(r.start);
        let days = (next - r.start).num_days();
        v.cal = Some(MonthCal {
            first_weekday: r.start.weekday().num_days_from_monday() as u8,
            days: (0..days)
                .map(|i| {
                    let day = r.start + Duration::days(i);
                    let secs = day_secs(spans, day, tz);
                    CalDay { level: level(secs), today: day == today, text: if secs > 0 { hours(secs) } else { String::new() } }
                })
                .collect(),
        });
    }
    v
}

/// The blocks of active time on `day`; `None` when there are none.
fn today_view(spans: &[Span], day: NaiveDate, tz: FixedOffset, colors: &mut Colors) -> Option<TodayView> {
    let tl = stats::day_timeline(spans, day, tz);
    let (first, last) = (tl.iter().map(|t| t.0).min()?, tl.iter().map(|t| t.1).max()?);
    let mins: u32 = tl.iter().map(|t| t.1 - t.0).sum();
    Some(TodayView {
        total: fmt_hm(i64::from(mins) * 60),
        axis: ((first / 60).min(9) as u8, last.div_ceil(60).clamp(21, 24) as u8),
        blocks: tl.iter().map(|(a, b, _, p)| (*a as f32 / 60.0, *b as f32 / 60.0, colors.idx(p))).collect(),
    })
}

impl TimeUi {
    pub fn reload(&mut self, env: &Env) {
        self.spans = store::load(&env.time_file, 0, i64::MAX);
    }

    pub fn mode_index(&self) -> usize {
        self.mode as usize
    }

    pub fn range_label(&self, env: &Env) -> String {
        range(self.mode, self.offset, env.now(), env.tz).label
    }

    pub fn view(&self, env: &Env) -> TimeView {
        build(&self.spans, self.mode, self.offset, env.now(), env.tz)
    }

    /// Write the shown range to `<export_dir>/time-<range>.csv`.
    pub fn export(&self, env: &Env) -> Result<PathBuf, String> {
        let r = range(self.mode, self.offset, env.now(), env.tz);
        let csv = csv::to_csv(&clip(&self.spans, r.from, r.to), env.tz);
        let path = env.export_dir.join(format!("time-{}.csv", mode_name(self.mode)));
        std::fs::create_dir_all(&env.export_dir).map_err(|e| format!("{}: {e}", env.export_dir.display()))?;
        std::fs::write(&path, csv).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(path)
    }
}

impl Host {
    pub(super) fn time_key(&mut self, key: Key, mods: Mods) -> Outcome {
        if mods.ctrl || mods.alt {
            return Outcome::None;
        }
        let t = &mut self.time;
        t.reload(&self.env);
        match key {
            Key::Esc => return self.back_out(),
            Key::Char('d' | 'D') => (t.mode, t.offset) = (TimeMode::Day, 0),
            Key::Char('w' | 'W') => (t.mode, t.offset) = (TimeMode::Week, 0),
            Key::Char('m' | 'M') => (t.mode, t.offset) = (TimeMode::Month, 0),
            Key::Left => t.offset -= 1,
            Key::Right => t.offset = (t.offset + 1).min(0),
            Key::Char('e' | 'E') => {
                let msg = match t.export(&self.env) {
                    Ok(p) => (format!("exported {}", home_short(&p)), false),
                    Err(e) => (format!("export failed: {e}"), true),
                };
                self.status = Some(msg);
            }
            _ => {}
        }
        Outcome::None
    }
}
