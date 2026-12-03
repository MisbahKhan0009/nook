use std::sync::Mutex;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::*;
use crate::glyphs;
use crate::theme::*;
use crate::ui::draw::width;

/// The ASCII switch is process-global: tests that render hold this lock.
static LOCK: Mutex<()> = Mutex::new(());

fn full() -> SidePanelModel {
    let f = |s: char, p: &str, a, r| GitFileView { status: s, path: p.into(), added: a, removed: r };
    let t = |s, text: &str| TodoView { text: text.into(), status: s };
    SidePanelModel {
        context: Some(ContextView {
            used: 124_000,
            size: 200_000,
            pct: 62.0,
            split: Some((26_000, 58_000, 40_000)),
            compact_pct: 80,
        }),
        tokens_in: Some(1_920_000),
        tokens_out: Some(86_000),
        cost_usd: Some(4.18),
        five_hour: Some(LimitView {
            label: "5-hour".into(),
            used_pct: 48.0,
            pace_pct: Some(65.0),
            reset_label: "resets 22:00".into(),
            pace_text: Some("17% under pace · lasts past reset".into()),
            ..Default::default()
        }),
        weekly: Some(LimitView {
            label: "weekly".into(),
            used_pct: 81.0,
            pace_pct: Some(70.0),
            reset_label: "resets Mon".into(),
            pace_text: Some("11% over pace · runs out Sun ~18:00".into()),
            over: true,
            est: false,
        }),
        burn: Some(BurnView { buckets: vec![0, 1, 2, 4, 6, 5, 3, 1, 0, 1, 2, 5, 6, 4, 2, 0, 0, 1, 2, 3], start_label: "17:00".into() }),
        todos: Some(vec![
            t(TodoStatus::Done, "read FundTable.vue"),
            t(TodoStatus::Done, "add useRouteQuery"),
            t(TodoStatus::Done, "wire filter + tests"),
            t(TodoStatus::Active, "add DeadlineChip styles"),
            t(TodoStatus::Pending, "update PLAN.md"),
        ]),
        git: Some(GitView {
            branch: "main".into(),
            ahead: 2,
            behind: 0,
            files: vec![
                f('M', "FundTable.vue", Some(18), Some(3)),
                f('A', "useRouteQuery.ts", Some(41), None),
                f('A', "DeadlineChip.vue", Some(27), Some(0)),
                f('?', "notes.txt", None, None),
            ],
        }),
        git_branch: None,
        mcp: Some(vec![
            McpView { name: "github".into(), ok: true },
            McpView { name: "figma".into(), ok: true },
            McpView { name: "slack".into(), ok: false },
        ]),
        hooks_ok: Some(5),
        hooks_failed: 1,
        hook_failure: Some("PostToolUse · prettier: exit 2 · 20:09".into()),
    }
}

fn render(w: u16, h: u16, m: &SidePanelModel) -> Buffer {
    let mut b = Buffer::empty(Rect::new(0, 0, w, h));
    side_panel(&mut b, Rect::new(0, 0, w, h), m);
    b
}

fn line(b: &Buffer, y: u16) -> String {
    (0..b.area.width).map(|x| b[(x, y)].symbol()).collect()
}

fn all(b: &Buffer) -> String {
    (0..b.area.height).map(|y| line(b, y)).collect::<Vec<_>>().join("\n")
}

/// Row index of the first line containing `needle`.
fn find(b: &Buffer, needle: &str) -> Option<u16> {
    (0..b.area.height).find(|&y| line(b, y).contains(needle))
}

/// Column of `needle` within row `y`, in cells.
fn col(b: &Buffer, y: u16, needle: &str) -> u16 {
    let l = line(b, y);
    width(&l[..l.find(needle).unwrap_or_else(|| panic!("{needle:?} not in {l:?}"))])
}

#[test]
fn full_model_at_40x43() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    glyphs::set_ascii(false);
    let b = render(40, 43, &full());
    let text = all(&b);
    for want in [
        "USAGE", "context", "124k / 200k 62%", "■ sys ~26k ■ files ~58k ■ chat ~40k", "in / out · cost",
        "1.92M / 86k · $4.18", "LIMITS", "┃ = pace", "5-hour", "48% · resets 22:00", "▼ 17% under pace",
        "17:00", "burn / 15 min", "now", "weekly", "81% · resets Mon", "▲ 11% over pace · runs out Sun ~18…",
        "TODOS", "3 / 5", "✓ read FundTable.vue", "▸ add DeadlineChip styles", "○ update PLAN.md", "GIT",
        "main ↑2 ↓0", "M FundTable.vue", "+18 -3", "A useRouteQuery.ts", "+41", "CONNECTIONS", "/mcp",
        "● github  ● figma  ○ slack", "5 ok  1 failed", "PostToolUse · prettier: exit 2 · 2…",
    ] {
        assert!(text.contains(want), "missing {want:?} in:\n{text}");
    }
    // Nothing leaks past the panel and the left border stays.
    for y in 0..43 {
        assert_eq!(b[(0, y)].symbol(), "│");
        assert_eq!(width(&line(&b, y)), 40);
    }
}

#[test]
fn usage_colors_and_bar() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    glyphs::set_ascii(false);
    let b = render(40, 43, &full());
    let y = find(&b, "124k / 200k").unwrap();
    let c = col(&b, y, "62%");
    assert_eq!(b[(c, y)].fg, ACCENT);
    assert_eq!(b[(col(&b, y, "context"), y)].fg, MUTED);
    // Bar row: iw = 40 - 1 - 4 = 35 cells starting at column 3.
    let bar = y + 1;
    let fg = |x: u16| b[(x, bar)].fg;
    let (x0, n) = (3u16, 35u16);
    assert_eq!(fg(x0), ACCENT_DIM);
    assert!((0..n).any(|i| fg(x0 + i) == ACCENT));
    assert!((0..n).any(|i| fg(x0 + i) == TEXT_2));
    assert_eq!(fg(x0 + n - 1), SELECT);
    let marker = x0 + 28; // round(0.8 * 35)
    assert_eq!((b[(marker, bar)].symbol(), fg(marker)), ("▕", WARN));
    // Legend squares use the segment colors.
    let l = bar + 1;
    assert_eq!(b[(3, l)].fg, ACCENT_DIM);
    assert_eq!(b[(col(&b, l, "■ files"), l)].fg, ACCENT);
    assert_eq!(b[(col(&b, l, "■ chat"), l)].fg, TEXT_2);
    assert_eq!(b[(col(&b, l, "sys"), l)].fg, MUTED);
    // Warn / danger percentages.
    let mut m = full();
    m.context.as_mut().unwrap().pct = 85.0;
    let b = render(40, 43, &m);
    let y = find(&b, "85%").unwrap();
    assert_eq!(b[(col(&b, y, "85%"), y)].fg, WARN);
    m.context.as_mut().unwrap().pct = 96.0;
    let b = render(40, 43, &m);
    let y = find(&b, "96%").unwrap();
    assert_eq!(b[(col(&b, y, "96%"), y)].fg, DANGER);
}

#[test]
fn context_without_split_is_all_accent() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    glyphs::set_ascii(false);
    let mut m = full();
    m.context.as_mut().unwrap().split = None;
    let b = render(40, 43, &m);
    let bar = find(&b, "124k / 200k").unwrap() + 1;
    assert_eq!(b[(3, bar)].fg, ACCENT);
    assert!((0..35).all(|i| b[(3 + i, bar)].fg != ACCENT_DIM && b[(3 + i, bar)].fg != TEXT_2));
    assert!(!all(&b).contains("sys 26k"));
}

#[test]
fn limits_bars_pace_and_colors() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    glyphs::set_ascii(false);
    let b = render(40, 43, &full());
    let y5 = find(&b, "5-hour").unwrap();
    assert_eq!(b[(col(&b, y5, "48%"), y5)].fg, TEXT);
    assert_eq!(b[(col(&b, y5, "· resets"), y5)].fg, MUTED);
    // 5-hour: 48% of 35 = 17 filled, pace mark at round(0.65 * 35) = 23.
    let bar = y5 + 1;
    assert_eq!(b[(3, bar)].fg, ACCENT);
    assert_eq!(b[(3 + 16, bar)].fg, ACCENT);
    assert_eq!(b[(3 + 17, bar)].fg, SELECT);
    assert_eq!((b[(3 + 23, bar)].symbol(), b[(3 + 23, bar)].fg), ("┃", TEXT));
    let pace = y5 + 2;
    assert_eq!(b[(3, pace)].symbol(), "▼");
    assert_eq!(b[(3, pace)].fg, ACCENT);
    // Burn graph sits between the two limits.
    let graph = pace + 1;
    assert!(line(&b, graph).contains('⣿') || line(&b, graph).contains('⣾'));
    assert_eq!(b[(col(&b, graph, "⣿").min(col(&b, graph, "⣾")), graph)].fg, ACCENT);
    let labels = graph + 1;
    let l = line(&b, labels);
    assert!(l.contains("17:00") && l.contains("burn / 15 min") && l.trim_end().ends_with("now"));
    assert_eq!(b[(col(&b, labels, "burn"), labels)].fg, MUTED);
    // Weekly is over pace: WARN fill, WARN percentage, WARN pace text.
    let yw = find(&b, "weekly").unwrap();
    assert_eq!(b[(col(&b, yw, "81%"), yw)].fg, WARN);
    assert_eq!(b[(3, yw + 1)].fg, WARN);
    assert_eq!(b[(3, yw + 2)].symbol(), "▲");
    assert_eq!(b[(3, yw + 2)].fg, WARN);
    // Danger above 95%.
    let mut m = full();
    m.five_hour.as_mut().unwrap().used_pct = 97.0;
    let b = render(40, 43, &m);
    let y5 = find(&b, "5-hour").unwrap();
    assert_eq!(b[(3, y5 + 1)].fg, DANGER);
}

#[test]
fn limit_est_and_missing() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    glyphs::set_ascii(false);
    let mut m = full();
    m.five_hour.as_mut().unwrap().est = true;
    m.weekly = None;
    m.burn = None;
    let b = render(40, 43, &m);
    let y5 = find(&b, "5-hour").unwrap();
    assert!(line(&b, y5).contains("48% est · resets 22:00"));
    assert_eq!(b[(col(&b, y5, "est"), y5)].fg, MUTED);
    assert!(!all(&b).contains("burn / 15 min"));
    let yw = find(&b, "weekly").unwrap();
    assert!(line(&b, yw).trim_end().ends_with('–'));
}

#[test]
fn todos_git_and_connections_colors() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    glyphs::set_ascii(false);
    let b = render(40, 43, &full());
    let y = find(&b, "✓ read").unwrap();
    assert_eq!((b[(3, y)].fg, b[(5, y)].fg), (ACCENT, MUTED));
    let y = find(&b, "▸ add").unwrap();
    assert_eq!((b[(3, y)].fg, b[(5, y)].fg), (ACCENT, TEXT));
    let y = find(&b, "○ update").unwrap();
    assert_eq!((b[(3, y)].fg, b[(5, y)].fg), (MUTED, TEXT_2));
    // Git header: branch TEXT, ↑2 ACCENT, ↓0 MUTED (shown as TEXT_2 on LINE).
    let y = find(&b, "main ↑2").unwrap();
    assert_eq!(b[(col(&b, y, "main"), y)].fg, TEXT);
    assert_eq!(b[(col(&b, y, "↑2"), y)].fg, ACCENT);
    assert_eq!(b[(col(&b, y, "↓0"), y)].fg, TEXT_2);
    assert_eq!(b[(col(&b, y, "↓0"), y)].bg, LINE);
    let y = find(&b, "M FundTable.vue").unwrap();
    assert_eq!(b[(3, y)].fg, WARN);
    assert_eq!(b[(col(&b, y, "+18"), y)].fg, ACCENT);
    assert_eq!(b[(col(&b, y, "-3"), y)].fg, DANGER);
    assert_eq!(b[(37, y)].symbol(), "3");
    let y = find(&b, "A useRouteQuery").unwrap();
    assert_eq!(b[(3, y)].fg, ACCENT);
    let y = find(&b, "? notes.txt").unwrap();
    assert_eq!(b[(3, y)].fg, MUTED);
    // Connections.
    let y = find(&b, "● github").unwrap();
    assert_eq!(b[(col(&b, y, "● github"), y)].fg, ACCENT);
    assert_eq!(b[(col(&b, y, "○ slack"), y)].fg, MUTED);
    assert_eq!(b[(col(&b, y, "slack"), y)].fg, MUTED);
    let y = find(&b, "5 ok").unwrap();
    assert_eq!(b[(col(&b, y, "5 ok"), y)].fg, ACCENT);
    assert_eq!(b[(col(&b, y, "1 failed"), y)].fg, DANGER);
    let y = find(&b, "PostToolUse").unwrap();
    assert_eq!(b[(3, y)].fg, DANGER);
    // No failed hooks: the part is omitted.
    let mut m = full();
    m.hooks_failed = 0;
    m.hook_failure = None;
    let b = render(40, 43, &m);
    assert!(!all(&b).contains("failed") && !all(&b).contains("PostToolUse"));
}

#[test]
fn all_none_shows_dashes_and_does_not_panic() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    glyphs::set_ascii(false);
    let b = render(40, 43, &SidePanelModel::default());
    let text = all(&b);
    for h in ["USAGE", "LIMITS", "TODOS", "GIT", "CONNECTIONS"] {
        assert!(text.contains(h), "{h}");
    }
    assert!(text.matches('–').count() >= 8, "{text}");
    let y = find(&b, "context").unwrap();
    assert!(line(&b, y).trim_end().ends_with('–'));
    assert_eq!(b[(width(line(&b, y).trim_end()) - 1, y)].fg, MUTED);
    // Git falls back to the plain branch name.
    let m = SidePanelModel { git_branch: Some("feat/x".into()), ..Default::default() };
    let b = render(40, 43, &m);
    let y = find(&b, "GIT").unwrap();
    assert!(line(&b, y).contains("feat/x"));
}

#[test]
fn short_heights_shrink_lists_then_drop_sections() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    glyphs::set_ascii(false);
    let m = full();
    // 30 rows: lists shrink, every section stays.
    let b = render(40, 30, &m);
    let text = all(&b);
    for h in ["USAGE", "LIMITS", "TODOS", "GIT", "CONNECTIONS"] {
        assert!(text.contains(h), "{h} at 30 rows:\n{text}");
    }
    assert!(text.contains("▸ add DeadlineChip"), "active todo stays visible");
    // Every height down to 0 draws without panicking and keeps the order.
    for h in 0..=45u16 {
        let b = render(40, h.max(1), &m);
        let text = all(&b);
        let pos: Vec<usize> =
            ["USAGE", "LIMITS", "TODOS", "GIT", "CONNECTIONS"].iter().filter_map(|k| text.find(k)).collect();
        assert!(pos.windows(2).all(|w| w[0] < w[1]), "order at {h}");
    }
    let b = render(40, 10, &m);
    let text = all(&b);
    assert!(text.contains("USAGE") && text.contains("LIMITS"));
    assert!(!text.contains("CONNECTIONS"));
    // A buffer taller than the area: nothing is drawn below the area.
    let mut big = Buffer::empty(Rect::new(0, 0, 40, 20));
    side_panel(&mut big, Rect::new(0, 0, 40, 10), &m);
    assert!(line(&big, 15).trim().is_empty());
}

#[test]
fn narrow_widths_clip_without_overlap() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    glyphs::set_ascii(false);
    for w in [3u16, 4, 5, 8, 12, 20, 24] {
        let b = render(w, 43, &full());
        for y in 0..43 {
            assert_eq!(width(&line(&b, y)), w);
        }
    }
    let b = render(20, 43, &full());
    let text = all(&b);
    assert!(text.contains("124k / 200k"), "{text}");
    let y = find(&b, "1.92M / 86k").unwrap();
    assert!(!line(&b, y).contains("$4.18"), "cost dropped when too wide");
    // Long paths are cut from the left, the file name survives.
    let mut m = full();
    m.git.as_mut().unwrap().files =
        vec![GitFileView { status: 'M', path: "src/components/funds/FundTable.vue".into(), added: Some(18), removed: Some(3) }];
    let b = render(30, 43, &m);
    let y = find(&b, "+18 -3").unwrap();
    let l = line(&b, y);
    assert!(l.contains("M …") && l.contains("FundTable.vue") && l.contains("+18 -3"), "{l}");
    // MCP list ends in +n when it does not fit.
    let mut m = full();
    m.mcp = Some((0..6).map(|i| McpView { name: format!("server{i}"), ok: true }).collect());
    let b = render(40, 43, &m);
    let y = find(&b, "● server0").unwrap();
    let l = line(&b, y);
    assert!(l.contains("+"), "{l}");
    assert!(l.contains("● server0"));
}

#[test]
fn ascii_fallback() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    glyphs::set_ascii(true);
    let b = render(40, 43, &full());
    glyphs::set_ascii(false);
    let text = all(&b);
    // Only the border `│` and the `–` / `·` / `…` text marks may stay non-ASCII.
    let bad: Vec<char> = text.chars().filter(|c| !c.is_ascii() && !"–·…\n".contains(*c)).collect();
    assert!(bad.is_empty(), "{bad:?} in\n{text}");
    assert!(text.contains("v read FundTable.vue") && text.contains("> add DeadlineChip"));
    assert!(text.contains("o update PLAN.md"));
    assert!(text.contains("main ^2 v0") && text.contains("| = pace"));
    assert!(text.contains("* github") && text.contains("o slack"));
    assert!(text.contains("# sys ~26k"));
}

#[test]
fn wide_panel_shows_est_and_compact_in_legend() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    glyphs::set_ascii(false);
    let b = render(60, 43, &full());
    let y = find(&b, "■ sys").unwrap();
    assert!(line(&b, y).contains("■ sys 26k ■ files 58k ■ chat 40k est ▕ compact"), "{}", line(&b, y));
    assert_eq!(b[(col(&b, y, "▕ compact"), y)].fg, WARN);
    assert_eq!(b[(col(&b, y, "est"), y)].fg, MUTED);
    assert_eq!(b[(col(&b, y, "■ chat"), y)].fg, TEXT_2);
    let y = find(&b, "in / out").unwrap();
    assert!(line(&b, y).contains("1.92M / 86k · $4.18"));
}
