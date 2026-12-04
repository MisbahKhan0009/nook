//! Top bar and bottom bar (design/Main.dc.html, 32 px and 26 px rows).
#![allow(dead_code)]

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::draw::{bold, fill, put, st, width};
use crate::glyphs::{Glyph, g};
use crate::sysstats::{Stats, fmt_mb, fmt_pct, fmt_rate, fmt_ram};
use crate::theme::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadgeKind {
    /// Running count, accent.
    Running,
    /// Needs review, amber.
    Review,
    /// Something failed, red (a failed background process).
    Failed,
}

#[derive(Clone, Debug)]
pub struct TabItem {
    pub label: String,
    pub badge: Option<(u32, BadgeKind)>,
}

#[derive(Clone, Debug)]
pub struct TopBarModel {
    pub project: String,
    pub tabs: Vec<TabItem>,
    pub active: usize,
    pub stats: Option<Stats>,
    /// Replaces the system stats when set (the agents and bg tabs show their own totals).
    pub note: Option<String>,
    pub clock: String,
}

/// One right-side stat: label, value, value color.
struct Item {
    label: &'static str,
    value: String,
    color: Color,
    /// Multi-colored text drawn after `value` (the review tab's `+108 -4`).
    spans: Vec<(String, Color)>,
}

/// Right-side items. `level` drops groups on narrow bars: 1 no net, 2 no cpu, 3 no ram.
fn right_items(m: &TopBarModel, spans: Option<&[(String, Color)]>, level: u8) -> Vec<Item> {
    if let Some(spans) = spans {
        return vec![Item { label: "", value: String::new(), color: TEXT_2, spans: spans.to_vec() }];
    }
    if let Some(note) = &m.note {
        return vec![Item { label: "", value: note.clone(), color: TEXT_2, spans: Vec::new() }];
    }
    let s = m.stats.as_ref();
    let dash = || "–".to_string();
    let mut v = Vec::new();
    if level < 2 {
        v.push(Item {
            label: "cpu ",
            value: s.map_or_else(dash, |s| fmt_pct(s.cpu_pct)),
            color: TEXT,
            spans: Vec::new(),
        });
    }
    if level < 3 {
        v.push(Item {
            label: "ram ",
            value: s.map_or_else(dash, |s| {
                if s.ram_total == 0 { dash() } else { fmt_ram(s.ram_used, s.ram_total) }
            }),
            color: TEXT,
            spans: Vec::new(),
        });
    }
    v.push(Item {
        label: "nook ",
        value: s.map_or_else(dash, |s| fmt_mb(s.own_bytes)),
        color: ACCENT,
        spans: Vec::new(),
    });
    if level < 1 {
        let rate = |r: Option<f64>| r.map_or_else(dash, fmt_rate);
        let (d, u) = s.map_or((None, None), |s| (s.net_down_bps, s.net_up_bps));
        v.push(Item {
            label: "net ",
            value: format!("{}{} {}{}", g(Glyph::Down), rate(d), g(Glyph::Up), rate(u)),
            color: TEXT,
            spans: Vec::new(),
        });
    }
    v
}

fn items_width(items: &[Item], clock: &str) -> u16 {
    let mut w = width(clock);
    for it in items {
        w += width(it.label) + width(&it.value) + 2;
        w += it.spans.iter().map(|(t, _)| width(t)).sum::<u16>();
    }
    w
}

/// Draw the top bar into a 1-row `area`. Returns tab hit boxes `(rect, tab index)`.
pub fn top_bar(buf: &mut Buffer, area: Rect, m: &TopBarModel) -> Vec<(Rect, usize)> {
    top_bar_spans(buf, area, m, None)
}

/// `top_bar` with a multi-colored right-side note (replaces `m.note` and the stats when set).
pub fn top_bar_spans(
    buf: &mut Buffer,
    area: Rect,
    m: &TopBarModel,
    spans: Option<&[(String, Color)]>,
) -> Vec<(Rect, usize)> {
    let area = area.intersection(buf.area);
    if area.is_empty() {
        return Vec::new();
    }
    let area = Rect { height: 1, ..area };
    fill(buf, area, BG_BAR);
    let y = area.y;
    let right = area.right();
    let mut hits = Vec::new();

    // Left side.
    let mut x = area.x;
    x = put(buf, x, y, &format!(" {} nook", g(Glyph::Diamond)), bold(st(ACCENT, BG_BAR)), right);
    x = put(buf, x, y, &format!("  {}", m.project), st(TEXT, BG_BAR), right);
    x = put(buf, x, y, "  ", st(TEXT, BG_BAR), right);
    for (i, tab) in m.tabs.iter().enumerate() {
        let (fg, bg) = if i == m.active { (TEXT, BG_PANE) } else { (MUTED, BG_BAR) };
        let mut base = st(fg, bg);
        if i == m.active {
            base = bold(base);
        }
        let start = x;
        x = put(buf, x, y, &format!(" {}", tab.label), base, right);
        if let Some((n, kind)) = tab.badge {
            let c = match kind {
                BadgeKind::Running => ACCENT,
                BadgeKind::Review => WARN,
                BadgeKind::Failed => DANGER,
            };
            x = put(buf, x, y, " ", base, right);
            x = put(buf, x, y, &format!("{}{n}", g(Glyph::Dot)), base.fg(c), right);
        }
        x = put(buf, x, y, " ", base, right);
        if x > start {
            hits.push((Rect { x: start, y, width: x - start, height: 1 }, i));
        }
    }
    let left_end = x;

    // Right side: pick the least-dropped level that fits.
    let avail = right.saturating_sub(left_end).saturating_sub(2);
    let mut level = 0;
    let mut items = right_items(m, spans, level);
    while level < 3 && items_width(&items, &m.clock) + 1 > avail {
        level += 1;
        items = right_items(m, spans, level);
    }
    let rw = items_width(&items, &m.clock) + 1;
    let mut rx = right.saturating_sub(rw).max(left_end + 2);
    for it in &items {
        rx = put(buf, rx, y, it.label, st(MUTED, BG_BAR), right);
        rx = put(buf, rx, y, &it.value, st(it.color, BG_BAR), right);
        for (t, c) in &it.spans {
            rx = put(buf, rx, y, t, st(*c, BG_BAR), right);
        }
        rx = put(buf, rx, y, "  ", st(MUTED, BG_BAR), right);
    }
    put(buf, rx, y, &m.clock, st(MUTED, BG_BAR), right);
    hits
}

#[derive(Clone, Debug)]
pub struct BottomBarModel {
    pub mode: String,
    /// (key, label), e.g. ("^P", "palette").
    pub hints: Vec<(String, String)>,
    /// Right-aligned items with their colors.
    pub right: Vec<(String, Color)>,
}

pub fn bottom_bar(buf: &mut Buffer, area: Rect, m: &BottomBarModel) {
    bottom_bar_hits(buf, area, m, None);
}

/// Text of the notify item: `◉ notify when done or waiting` (on) or `○ notify off`.
fn notify_text(on: bool) -> (&'static str, &'static str) {
    if on { (g(Glyph::Fisheye), " notify when done or waiting") } else { (g(Glyph::Circle), " notify off") }
}

/// `bottom_bar` plus the notify item (`Some(on)`) drawn first on the right side.
/// Returns the item's click rect, or `None` when it is not drawn.
pub fn bottom_bar_hits(buf: &mut Buffer, area: Rect, m: &BottomBarModel, notify: Option<bool>) -> Option<Rect> {
    let area = area.intersection(buf.area);
    if area.is_empty() {
        return None;
    }
    let area = Rect { height: 1, ..area };
    fill(buf, area, BG_BAR);
    let y = area.y;
    let end = area.right();

    let mut x = put(buf, area.x + 1, y, &format!(" {} ", m.mode), bold(st(BG_BAR, ACCENT)), end);

    // Right side first, so hints know how much room is left.
    let nw = notify.map_or(0, |on| {
        let (i, t) = notify_text(on);
        width(i) + width(t)
    });
    let gap = if nw > 0 && !m.right.is_empty() { 2 } else { 0 };
    let rw: u16 = m.right.iter().map(|(t, _)| width(t)).sum::<u16>()
        + 2 * m.right.len().saturating_sub(1) as u16
        + nw
        + gap;
    let rx = end.saturating_sub(rw + 1).max(x + 2);
    let mut cx = rx;
    let mut hit = None;
    if let Some(on) = notify {
        let (icon, text) = notify_text(on);
        cx = put(buf, cx, y, icon, st(if on { ACCENT } else { MUTED }, BG_BAR), end);
        cx = put(buf, cx, y, text, st(MUTED, BG_BAR), end);
        if cx > rx {
            hit = Some(Rect { x: rx, y, width: cx - rx, height: 1 });
        }
        if gap > 0 {
            cx = put(buf, cx, y, "  ", st(MUTED, BG_BAR), end);
        }
    }
    for (i, (text, color)) in m.right.iter().enumerate() {
        if i > 0 {
            cx = put(buf, cx, y, "  ", st(MUTED, BG_BAR), end);
        }
        cx = put(buf, cx, y, text, st(*color, BG_BAR), end);
    }

    // Hints, dropping from the end when they would run into the right side.
    let limit = rx.saturating_sub(2);
    for (key, label) in &m.hints {
        let need = 2 + width(key) + 1 + width(label);
        if x + need > limit {
            break;
        }
        x = put(buf, x, y, "  ", st(MUTED, BG_BAR), end);
        x = put(buf, x, y, key, st(TEXT, BG_BAR), end);
        x = put(buf, x, y, &format!(" {label}"), st(MUTED, BG_BAR), end);
    }
    hit
}
