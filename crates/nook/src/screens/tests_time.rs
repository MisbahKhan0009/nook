//! The time screen model on a fixture span list (UTC, clock fixed on Thursday 2026-12-03),
//! its keys, and the CSV export to a temp folder.

use chrono::{FixedOffset, NaiveDate};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::tests::{NOW, env, lock, press};
use super::time::{build, range};
use super::*;
use crate::timelog::stats::day_start;
use crate::timelog::{Kind, Span, store};
use crate::ui::TimeMode;

fn utc() -> FixedOffset {
    FixedOffset::east_opt(0).unwrap()
}

/// A span on 2026-`m`-`d` at `h`:00 UTC lasting `mins`.
fn sp(project: &str, kind: Kind, m: u32, d: u32, h: i64, mins: i64) -> Span {
    let day = NaiveDate::from_ymd_opt(2026, m, d).unwrap();
    let start = day_start(day, utc()) + h * 3600;
    Span { project: project.into(), path: format!("C:\\dev\\{project}"), start, end: start + mins * 60, kind }
}

/// This week (Mon Nov 30 to Sun Dec 6): 4h 30m. Last week: 1h.
fn spans() -> Vec<Span> {
    vec![
        sp("demo-app", Kind::Claude, 11, 30, 9, 120),
        sp("demo-app", Kind::You, 11, 30, 11, 60),
        sp("acme-site", Kind::Claude, 12, 1, 10, 90),
        sp("demo-app", Kind::You, 11, 24, 10, 60),
    ]
}

#[test]
fn week_totals_delta_split_bars_and_projects() {
    let _l = lock();
    let v = build(&spans(), TimeMode::Week, 0, NOW, utc());
    assert_eq!(v.headline.as_deref(), Some("4h 30m"));
    assert_eq!(v.headline_note, "this week so far");
    assert_eq!(v.delta, Some(("▲ 350% vs last week".to_string(), true)));
    assert_eq!(v.split, Some(("3h 30m".to_string(), "1h 0m".to_string())));
    let labels: Vec<_> = v.bars.iter().map(|b| b.label.as_str()).collect();
    assert_eq!(labels, ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]);
    let totals: Vec<_> = v.bars.iter().map(|b| b.total_text.as_str()).collect();
    assert_eq!(totals, ["3.0h", "1.5h", "–", "–", "–", "–", "–"]);
    assert_eq!(v.bars.iter().map(|b| b.today).collect::<Vec<_>>(), [false, false, false, true, false, false, false]);
    assert_eq!(v.bars[0].segs, [(3.0, 0)]);
    assert_eq!(v.bars[1].segs, [(1.5, 1)]);
    let p = &v.projects;
    assert_eq!((p[0].name.as_str(), p[0].hours_text.as_str(), p[0].pct_text.as_str()), ("demo-app", "3h 0m", "67%"));
    assert_eq!((p[1].name.as_str(), p[1].hours_text.as_str(), p[1].pct_text.as_str()), ("acme-site", "1h 30m", "33%"));
    assert_eq!((p[0].color, p[1].color, p[0].share, p[1].share), (0, 1, 1.0, 0.5));
    assert!(v.today.is_none(), "nothing tracked on Thursday yet");
    // Heat: Nov 24 (1h) is level 1, Nov 30 (3h) level 2, Dec 1 (1h 30m) level 1; the rest 0.
    assert_eq!(v.heat.len(), 28);
    assert_eq!((v.heat[15], v.heat[21], v.heat[22]), (1, 2, 1));
    assert_eq!(v.heat.iter().filter(|l| **l > 0).count(), 3);
    // The month is December: only Dec 1 counts.
    let m = v.month.unwrap();
    assert_eq!((m.total.as_str(), m.top_project.as_str(), m.longest.as_str()), ("1h 30m", "acme-site", "Dec 1 · 1h 30m"));
}

#[test]
fn empty_ranges_show_nothing_not_invented_numbers() {
    let v = build(&[], TimeMode::Week, 0, NOW, utc());
    assert!(v.headline.is_none() && v.split.is_none() && v.delta.is_none());
    assert!(v.projects.is_empty() && v.today.is_none() && v.month.is_none() && v.cal.is_none());
    assert_eq!(v.bars.len(), 7);
    assert!(v.bars.iter().all(|b| b.total_text == "–" && b.segs.is_empty()));
    assert_eq!(v.heat, vec![0; 28]);
    for mode in [TimeMode::Day, TimeMode::Month] {
        let v = build(&[], mode, 0, NOW, utc());
        assert!(v.headline.is_none() && v.projects.is_empty() && v.month.is_none(), "{mode:?}");
    }
    // A week with data last week only: no delta against an empty current week is invented.
    let v = build(&spans(), TimeMode::Week, -2, NOW, utc());
    assert!(v.headline.is_none() && v.delta.is_none());
    assert_eq!(v.headline_note, "that week");
}

#[test]
fn day_mode_shows_the_chosen_day_as_a_timeline() {
    let mut s = spans();
    s.push(sp("demo-app", Kind::You, 12, 3, 9, 30));
    s.push(sp("notes", Kind::Claude, 12, 3, 10, 45));
    let v = build(&s, TimeMode::Day, 0, NOW, utc());
    assert_eq!((v.headline.as_deref(), v.headline_note.as_str()), (Some("1h 15m"), "today so far"));
    assert!(v.bars.is_empty());
    let t = v.today.unwrap();
    assert_eq!((t.total.as_str(), t.axis), ("1h 15m", (9, 21)));
    // Colors follow the by-project order: notes (45m) first, demo-app (30m) second.
    assert_eq!(t.blocks, [(9.0, 9.5, 1), (10.0, 10.75, 0)]);
    let y = build(&s, TimeMode::Day, -1, NOW, utc());
    assert!(y.headline.is_none() && y.today.is_none() && y.headline_note == "that day");
    // The side panel still shows today's blocks in the other modes.
    assert_eq!(build(&s, TimeMode::Week, 0, NOW, utc()).today.unwrap().blocks.len(), 2);
}

#[test]
fn the_axis_widens_for_early_and_late_work() {
    let mut s = vec![sp("demo-app", Kind::You, 12, 3, 6, 30), sp("demo-app", Kind::You, 12, 3, 22, 90)];
    let t = build(&s, TimeMode::Day, 0, NOW + 36_000, utc()).today.unwrap();
    assert_eq!(t.axis, (6, 24));
    s.clear();
}

#[test]
fn month_mode_builds_a_calendar_and_steps_back() {
    let v = build(&spans(), TimeMode::Month, 0, NOW, utc());
    assert_eq!(v.headline.as_deref(), Some("1h 30m"));
    let cal = v.cal.unwrap();
    assert_eq!((cal.first_weekday, cal.days.len()), (1, 31), "Dec 1 2026 is a Tuesday");
    assert_eq!((cal.days[0].level, cal.days[0].text.as_str()), (1, "1.5h"));
    assert!(cal.days[2].today && !cal.days[1].today);
    assert_eq!(cal.days[1].text, "");
    let nov = build(&spans(), TimeMode::Month, -1, NOW, utc());
    assert_eq!(nov.headline.as_deref(), Some("4h 0m"));
    assert_eq!(nov.cal.unwrap().days.len(), 30);
    assert_eq!(range(TimeMode::Month, 0, NOW, utc()).label, "December 2026");
    assert_eq!(range(TimeMode::Month, -1, NOW, utc()).label, "November 2026");
    assert_eq!(range(TimeMode::Month, -12, NOW, utc()).label, "December 2025");
    assert_eq!(range(TimeMode::Week, 0, NOW, utc()).label, "Nov 30 – Dec 6");
    assert_eq!(range(TimeMode::Week, -1, NOW, utc()).label, "Nov 23 – Nov 29");
    assert_eq!(range(TimeMode::Day, 0, NOW, utc()).label, "Thu Dec 3");
}

#[test]
fn local_days_follow_the_time_zone() {
    // 23:30 UTC on Monday is already Tuesday at +02:00.
    let tz = FixedOffset::east_opt(2 * 3600).unwrap();
    let s = [sp("demo-app", Kind::You, 11, 30, 23, 30)];
    let v = build(&s, TimeMode::Week, 0, NOW, tz);
    assert_eq!((v.bars[0].total_text.as_str(), v.bars[1].total_text.as_str()), ("–", "0.5h"));
}

fn time_host(spans: &[Span]) -> (Host, tempfile::TempDir) {
    let d = tempfile::tempdir().unwrap();
    let (e, _rx) = env(d.path());
    for s in spans {
        store::append(&e.time_file, s).unwrap();
    }
    (Host::new(e, Screen::Time), d)
}

fn label(h: &Host) -> String {
    h.time.range_label(&h.env)
}

#[test]
fn keys_switch_mode_and_step_through_ranges() {
    let (mut h, _d) = time_host(&spans());
    assert_eq!(label(&h), "Nov 30 – Dec 6");
    assert_eq!(h.time.view(&h.env).headline.as_deref(), Some("4h 30m"), "spans load from the log");
    press(&mut h, Key::Char('m'));
    assert_eq!(label(&h), "December 2026");
    press(&mut h, Key::Left);
    assert_eq!(label(&h), "November 2026");
    press(&mut h, Key::Right);
    press(&mut h, Key::Right);
    assert_eq!(label(&h), "December 2026", "no stepping into the future");
    press(&mut h, Key::Char('d'));
    assert_eq!(label(&h), "Thu Dec 3");
    press(&mut h, Key::Left);
    assert_eq!(label(&h), "Wed Dec 2");
    press(&mut h, Key::Char('w'));
    assert_eq!(label(&h), "Nov 30 – Dec 6", "a mode switch starts at the current range");
    press(&mut h, Key::Left);
    assert_eq!(h.time.view(&h.env).headline.as_deref(), Some("1h 0m"));
}

#[test]
fn e_exports_the_shown_range_to_a_csv_named_after_it() {
    let (mut h, d) = time_host(&spans());
    press(&mut h, Key::Char('e'));
    let week = std::fs::read_to_string(d.path().join("export").join("time-week.csv")).unwrap();
    let lines: Vec<_> = week.lines().collect();
    assert_eq!(lines[0], "project,path,start_local,end_local,minutes,kind");
    assert_eq!(lines.len(), 4, "the three spans of this week, not last week's");
    assert_eq!(lines[1], "demo-app,C:\\dev\\demo-app,2026-11-30 09:00,2026-11-30 11:00,120,claude");
    let (msg, error) = h.status.clone().unwrap();
    assert!(!error && msg.starts_with("exported ") && msg.contains("time-week.csv"), "{msg}");
    // Month: only December's rows, clipped to the month.
    press(&mut h, Key::Char('m'));
    press(&mut h, Key::Char('e'));
    let month = std::fs::read_to_string(d.path().join("export").join("time-month.csv")).unwrap();
    assert_eq!(month.lines().count(), 2);
    assert!(month.contains("acme-site") && !month.contains("demo-app"));
    // An empty range still writes a header.
    press(&mut h, Key::Char('d'));
    press(&mut h, Key::Char('e'));
    let day = std::fs::read_to_string(d.path().join("export").join("time-day.csv")).unwrap();
    assert_eq!(day, "project,path,start_local,end_local,minutes,kind\n");
}

#[test]
fn the_screen_draws_numbers_from_the_log_and_dashes_when_empty() {
    let _l = lock();
    let draw = |h: &mut Host| {
        let mut buf = Buffer::empty(Rect::new(0, 0, 160, 40));
        h.draw(&mut buf, Rect::new(0, 0, 160, 40));
        (0..40).map(|y| (0..160).map(|x| buf[(x, y)].symbol()).collect::<String>()).collect::<Vec<_>>().join("\n")
    };
    let (mut h, _d) = time_host(&spans());
    let all = draw(&mut h);
    for want in ["4h 30m", "▲ 350% vs last week", "demo-app", "Nov 30 – Dec 6", " TIME ", "export csv", "67%"] {
        assert!(all.contains(want), "{want}\n{all}");
    }
    let (mut h, _d) = time_host(&[]);
    let all = draw(&mut h);
    assert!(all.contains("–  this week so far") && all.contains("BY DAY"), "{all}");
    assert!(!all.contains("NaN") && !all.contains("inf"), "{all}");
}
