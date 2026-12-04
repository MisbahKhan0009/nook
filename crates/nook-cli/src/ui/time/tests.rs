use std::sync::MutexGuard;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::*;
use crate::glyphs;
use crate::ui::ASCII_LOCK;

fn lock() -> MutexGuard<'static, ()> {
    let g = ASCII_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    glyphs::set_ascii(false);
    g
}

fn bar(label: &str, segs: &[(f32, usize)], today: bool) -> DayBar {
    let total: f32 = segs.iter().map(|s| s.0).sum();
    DayBar {
        label: label.into(),
        total_text: if segs.is_empty() { "–".into() } else { format!("{total:.1}h") },
        segs: segs.to_vec(),
        today,
    }
}

fn proj(name: &str, color: usize, t: &str, pct: &str, share: f32) -> ProjectRow {
    ProjectRow { name: name.into(), color, hours_text: t.into(), pct_text: pct.into(), share }
}

fn sample() -> TimeView {
    let pct = |p: f32| 9.0 + p * 12.0;
    TimeView {
        mode: TimeMode::Week,
        headline: Some("31h 40m".into()),
        headline_note: "this week so far".into(),
        delta: Some(("▲ 12% vs last week".into(), true)),
        split: Some(("19h 05m".into(), "12h 35m".into())),
        bars: vec![
            bar("Sun", &[(2.1, 0), (0.9, 3)], false),
            bar("Mon", &[(3.8, 0), (2.2, 1), (1.0, 2)], false),
            bar("Tue", &[(4.4, 0), (1.6, 1), (1.4, 4)], false),
            bar("Wed", &[(3.0, 0), (3.1, 2), (0.7, 3)], false),
            bar("Thu", &[(2.6, 0), (1.6, 1), (1.0, 2)], true),
            bar("Fri", &[], false),
            bar("Sat", &[], false),
        ],
        projects: vec![
            proj("fund-hub", 0, "15h 54m", "50%", 1.0),
            proj("Big-Brain", 1, "7h 48m", "25%", 0.49),
            proj("akkhor", 2, "5h 30m", "17%", 0.35),
            proj("portfolio-website", 3, "1h 36m", "5%", 0.10),
            proj("Relayless", 4, "1h 24m", "4%", 0.09),
        ],
        today: Some(TodayView {
            total: "5h 12m".into(),
            axis: (9, 21),
            blocks: vec![
                (pct(0.08), pct(0.22), 1),
                (pct(0.28), pct(0.38), 0),
                (pct(0.50), pct(0.58), 2),
                (pct(0.74), pct(0.96), 0),
            ],
        }),
        heat: vec![1, 2, 3, 2, 3, 0, 1, 2, 3, 3, 1, 2, 0, 0, 1, 2, 3, 3, 2, 1, 0, 2, 3, 2, 3, 1, 0, 0],
        month: Some(MonthStats {
            total: "94h 20m".into(),
            daily_avg: "4h 33m".into(),
            longest: "Nov 26 · 9h 10m".into(),
            top_project: "fund-hub".into(),
        }),
        cal: None,
    }
}

fn render(w: u16, h: u16, v: &TimeView) -> Buffer {
    let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
    time_screen(&mut buf, Rect::new(0, 0, w, h), v);
    buf
}

fn row(buf: &Buffer, y: u16) -> String {
    (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect()
}

fn text(buf: &Buffer) -> String {
    (0..buf.area.height).map(|y| row(buf, y)).collect::<Vec<_>>().join("\n")
}

fn find(buf: &Buffer, needle: &str) -> Option<(u16, u16)> {
    find_from(buf, needle, 0)
}

/// First match at or below row `y0`.
fn find_from(buf: &Buffer, needle: &str, y0: u16) -> Option<(u16, u16)> {
    (y0..buf.area.height).find_map(|y| {
        let r = row(buf, y);
        r.find(needle).map(|i| (r[..i].chars().count() as u16, y))
    })
}

/// Number of cells in rows `y0..y1`, columns `x0..x1`, with background `c`.
fn count_bg(buf: &Buffer, (x0, x1): (u16, u16), (y0, y1): (u16, u16), c: Color) -> usize {
    (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).filter(|&(x, y)| buf[(x, y)].bg == c).count()
}

#[test]
fn design_sample_at_184x43() {
    let _g = lock();
    let buf = render(184, 43, &sample());
    let t = text(&buf);
    for s in [
        "31h 40m",
        "this week so far",
        "▲ 12% vs last week",
        "Claude active 19h 05m · you only 12h 35m",
        "BY DAY",
        "hours",
        "3.0h",
        "7.4h",
        "5.2h",
        "Sun",
        "Thu",
        "Sat",
        "BY PROJECT",
        "share of week",
        "fund-hub",
        "Big-Brain",
        "portfolio-website",
        "15h 54m",
        "50%",
        "4%",
        "TODAY",
        "5h 12m",
        "09",
        "21",
        "idle after 5 min doesn't count",
        "LAST 4 WEEKS",
        "less",
        "more",
        "THIS MONTH",
        "daily average",
        "4h 33m",
        "longest day",
        "Nov 26 · 9h 10m",
        "top project",
        "e export csv · stored in ~/.nook/time.jsonl",
    ] {
        assert!(t.contains(s), "missing {s:?}\n{t}");
    }
    assert!(!t.contains("{{") && !t.contains("time.db"));
    // Right panel is 48 columns with a border.
    assert_eq!(buf[(184 - 48, 20)].symbol(), "│");
    // Headline: bold TEXT; note MUTED; delta ACCENT.
    let (hx, hy) = find(&buf, "31h 40m").unwrap();
    assert_eq!(buf[(hx, hy)].fg, TEXT);
    assert!(buf[(hx, hy)].modifier.contains(ratatui::style::Modifier::BOLD));
    let (nx, ny) = find(&buf, "this week").unwrap();
    assert_eq!(buf[(nx, ny)].fg, MUTED);
    let (dx, dy) = find(&buf, "▲ 12%").unwrap();
    assert_eq!(buf[(dx, dy)].fg, ACCENT);
    // Today's label is accent, the others muted; future days show an en dash total.
    let (tx, ty) = find(&buf, "Thu").unwrap();
    assert_eq!(buf[(tx, ty)].fg, ACCENT);
    let (mx, my) = find(&buf, "Mon").unwrap();
    assert_eq!(buf[(mx, my)].fg, MUTED);
    // Top project and key labels.
    let (_, ky2) = find(&buf, "top project").unwrap();
    let r = row(&buf, ky2);
    let px = r[..r.find("fund-hub").unwrap()].chars().count() as u16;
    let py = ky2;
    assert_eq!(buf[(px, py)].fg, ACCENT);
    let (kx, ky) = find(&buf, "top project").unwrap();
    assert_eq!(buf[(kx, ky)].fg, MUTED);
}

#[test]
fn stacked_bars_show_each_segment_colour_bottom_up() {
    let _g = lock();
    let buf = render(184, 43, &sample());
    let (lx, ly) = find(&buf, "Mon").unwrap();
    // The label is centred under a 7-column bar: its middle is inside the bar.
    let x = lx + 1;
    let mut seen: Vec<Color> = Vec::new();
    let mut y = ly - 1;
    while "█▁▂▃▄▅▆▇".contains(buf[(x, y)].symbol()) {
        let c = &buf[(x, y)];
        for fg in [c.fg, c.bg] {
            if fg != BG_PANE && seen.last() != Some(&fg) {
                seen.push(fg);
            }
        }
        y -= 1;
    }
    assert_eq!(seen.first(), Some(&ACCENT));
    assert!(seen.contains(&INFO) && seen.contains(&WARN), "{seen:?}");
    let pos = |c| seen.iter().position(|x| *x == c).unwrap();
    assert!(pos(ACCENT) < pos(INFO) && pos(INFO) < pos(WARN));
    // The total sits right above the stack.
    assert!(row(&buf, y).contains("7.0h"), "{}", row(&buf, y));
    // Tue (7.4h) is the tallest and Mon (7.0h) nearly so; Sun (3.0h) is much shorter.
    let (_, ty) = find(&buf, "7.4h").unwrap();
    assert_eq!(ty, y);
    let (_, sy) = find(&buf, "3.0h").unwrap();
    assert!(sy > y + 3);
    // Future days draw no bar: the cell above their label is empty.
    let (fx, fy) = find(&buf, "Fri").unwrap();
    assert_eq!(buf[(fx + 1, fy - 2)].symbol(), " ");
}

#[test]
fn project_share_bars_scale_with_share() {
    let _g = lock();
    let buf = render(184, 43, &sample());
    let (_, y1) = find(&buf, "fund-hub").unwrap();
    let (_, y2) = find(&buf, "Big-Brain").unwrap();
    let filled = |y: u16, c: Color| (0..136u16).filter(|&x| buf[(x, y)].fg == c && buf[(x, y)].symbol() == "▄").count();
    let (a, b) = (filled(y1, ACCENT), filled(y2, INFO));
    assert!(a > 40, "full bar is {a} cells");
    assert!((b as i32 - (a as f32 * 0.49) as i32).abs() <= 2, "{b} vs {a}");
    // The track is BG_BAR.
    assert!((0..136u16).any(|x| buf[(x, y2)].fg == BG_BAR && buf[(x, y2)].symbol() == "▄"));
    // The colour square.
    let sx = (0..20u16).find(|&x| buf[(x, y1)].symbol() == "■").unwrap();
    let sy = y1;
    assert_eq!(buf[(sx, sy)].fg, ACCENT);
}

#[test]
fn today_timeline_blocks() {
    let _g = lock();
    let buf = render(184, 43, &sample());
    let (ax, ay) = find(&buf, "09").unwrap();
    assert!(ax > 136);
    let cols = (ax, 184);
    assert_eq!(buf[(ax, ay + 1)].bg, BG_BAR);
    let rows = (ay + 1, ay + 2);
    // 43 columns: 14%, 10%, 8% and 22% of the track.
    assert!((5..=7).contains(&count_bg(&buf, cols, rows, INFO)));
    assert!((3..=4).contains(&count_bg(&buf, cols, rows, WARN)));
    assert!((13..=15).contains(&count_bg(&buf, cols, rows, ACCENT)));
    assert!(row(&buf, ay + 2).contains("idle after 5 min"));
}

#[test]
fn heatmap_levels_and_legend() {
    let _g = lock();
    let buf = render(184, 43, &sample());
    let (_, hy) = find(&buf, "LAST 4 WEEKS").unwrap();
    let (_, my) = find(&buf, "THIS MONTH").unwrap();
    let cols = (137, 184);
    // 8 level-3 days, 5 cells wide each, filled on one row each.
    assert_eq!(count_bg(&buf, cols, (hy, my), ACCENT), 8 * 5);
    // Level 1 (#2c3d2e) and level 2 (ACCENT_DIM): 6 and 7 days.
    assert_eq!(count_bg(&buf, cols, (hy, my), HEAT_1), 6 * 5);
    assert_eq!(count_bg(&buf, cols, (hy, my), ACCENT_DIM), 8 * 5);
    // Weekday letters and legend.
    assert!(row(&buf, hy + 2).contains("M     T     W     T     F     S     S"), "{}", row(&buf, hy + 2));
    let (lx, ly) = find(&buf, "less").unwrap();
    assert_eq!(buf[(lx + 5, ly)].fg, LINE);
    assert_eq!(buf[(lx + 7, ly)].fg, HEAT_1);
    assert_eq!(buf[(lx + 9, ly)].fg, ACCENT_DIM);
    assert_eq!(buf[(lx + 11, ly)].fg, ACCENT);
    assert!(row(&buf, ly).trim_end().ends_with("more"));
}

#[test]
fn hints_and_note_match_the_design() {
    let _g = lock();
    assert_eq!(
        time_hints(),
        vec![("d w m", "day / week / month"), ("← →", "previous / next"), ("enter", "open project"), ("esc", "back")]
    );
    assert_eq!(RIGHT_NOTE, "open from launcher or ^P → time");
}

#[test]
fn empty_view_invents_nothing() {
    let _g = lock();
    let buf = render(184, 43, &TimeView::default());
    let t = text(&buf);
    assert!(t.contains("No tracked time in this range."));
    let (hx, hy) = find_from(&buf, "–", 1).unwrap();
    assert!(hx < 10 && hy == 1);
    assert!(t.contains("top project") && t.contains("daily average"));
    for line in t.lines() {
        // Month values, today's total and project rows are all dashes.
        if line.contains("daily average") || line.contains("longest day") {
            assert!(line.contains('–'), "{line}");
        }
    }
    // Heatmap is all level 0 (LINE), no accent cells anywhere in the panel.
    let (_, hy) = find(&buf, "LAST 4 WEEKS").unwrap();
    assert_eq!(count_bg(&buf, (137, 184), (hy, hy + 12), ACCENT), 0);
}

#[test]
fn day_mode_has_a_big_timeline() {
    let _g = lock();
    let mut v = sample();
    v.mode = TimeMode::Day;
    v.headline = Some("5h 12m".into());
    v.headline_note = "today so far".into();
    v.bars.clear();
    let buf = render(184, 43, &v);
    let t = text(&buf);
    assert!(t.contains("TODAY") && t.contains("share of day") && !t.contains("BY DAY"));
    // The main timeline is 3 rows of track in the left column.
    let (ax, ay) = find_from(&buf, "09", 6).unwrap();
    assert!(ax < 20);
    assert!(count_bg(&buf, (0, 136), (ay + 1, ay + 4), BG_BAR) > 0);
    assert!(row(&buf, ay + 4).contains("idle after 5 min"));
}

#[test]
fn month_mode_has_a_calendar() {
    let _g = lock();
    let mut v = sample();
    v.mode = TimeMode::Month;
    v.cal = Some(MonthCal {
        first_weekday: 5,
        days: (0..30)
            .map(|i| CalDay { level: (i % 4) as u8, today: i == 3, text: if i % 4 == 0 { String::new() } else { format!("{}.0h", i % 4) } })
            .collect(),
    });
    let buf = render(184, 43, &v);
    let t = text(&buf);
    for s in ["CALENDAR", "Mon", "Sun", "share of month", "30"] {
        assert!(t.contains(s), "missing {s:?}\n{t}");
    }
    // The 1st falls on a Saturday (6th column): cell bg is level 0 (LINE), 4th is today.
    let (mx, my) = find(&buf, "Mon").unwrap();
    let (sx, _) = find(&buf, "Sat").unwrap();
    assert!(sx > mx);
    let first = (0..136u16).find(|&x| buf[(x, my + 1)].bg == LINE && x >= sx).unwrap();
    assert!(first >= sx - 1);
    assert!(row(&buf, my + 1).contains('1'));
    // No calendar data: a dash.
    v.cal = None;
    assert!(text(&render(184, 43, &v)).contains("CALENDAR"));
}

#[test]
fn medium_width_and_narrow_widths() {
    let _g = lock();
    let t = text(&render(120, 43, &sample()));
    assert!(t.contains("BY DAY") && t.contains("TODAY") && t.contains("THIS MONTH"));
    let t = text(&render(100, 43, &sample()));
    assert!(t.contains("31h 40m") && t.contains("TODAY") && t.contains("fund-hub"));
    let t = text(&render(80, 43, &sample()));
    assert!(t.contains("31h 40m") && t.contains("BY DAY") && !t.contains("TODAY"));
}

#[test]
fn short_screens_drop_sections_in_order() {
    let _g = lock();
    let t = text(&render(184, 20, &sample()));
    assert!(t.contains("31h 40m") && t.contains("BY PROJECT") && t.contains("TODAY"));
    assert!(!t.contains("THIS MONTH") || t.contains("daily average"));
    let t = text(&render(184, 12, &sample()));
    assert!(t.contains("31h 40m") && t.contains("BY PROJECT"));
}

#[test]
fn never_panics_on_any_size() {
    let _g = lock();
    for mode in [TimeMode::Day, TimeMode::Week, TimeMode::Month] {
        for w in [0u16, 1, 2, 4, 8, 20, 40, 60, 80, 100, 130, 184] {
            for h in [0u16, 1, 2, 3, 5, 8, 12, 16, 20, 30, 43] {
                let mut v = sample();
                v.mode = mode;
                v.cal = Some(MonthCal { first_weekday: 6, days: vec![CalDay::default(); 31] });
                render(w, h, &v);
                render(w, h, &TimeView { mode, ..Default::default() });
            }
        }
    }
    // Oversized or odd data.
    let mut v = sample();
    v.bars = (0..40).map(|i| bar(&format!("d{i}"), &[(i as f32, 0)], false)).collect();
    v.heat = vec![9; 100];
    render(184, 43, &v);
}

#[test]
fn ascii_fallback_has_no_block_glyphs() {
    let _g = lock();
    glyphs::set_ascii(true);
    let buf = render(184, 43, &sample());
    glyphs::set_ascii(false);
    let t = text(&buf);
    for c in ['█', '▄', '■', '▁', '▂', '▇', '│', '─', '▌'] {
        assert!(!t.contains(c), "found {c:?} in ASCII mode");
    }
    assert!(t.contains('#'));
}

