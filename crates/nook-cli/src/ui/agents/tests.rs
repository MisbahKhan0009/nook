use std::sync::MutexGuard;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::*;
use crate::glyphs;
use crate::theme::*;
use crate::ui::ASCII_LOCK;

/// The ASCII switch is process-global: hold the shared lock and start from Unicode.
fn lock() -> MutexGuard<'static, ()> {
    let g = ASCII_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    glyphs::set_ascii(false);
    g
}

fn card(name: &str, model: &str, now: &str, status: CardStatus, p: Progress, tok: Option<u64>, t: Option<&str>) -> CardView {
    CardView {
        name: name.into(),
        model_line: model.into(),
        now: now.into(),
        status,
        progress: p,
        tokens: tok,
        elapsed: t.map(Into::into),
        depth: 0,
        selected: false,
    }
}

fn lane(name: &str, role: LaneRole, segs: &[(f32, f32, SegKind)]) -> LaneView {
    LaneView { name: name.into(), color_role: role, segs: segs.to_vec() }
}

/// The design's sample data.
fn sample() -> AgentsView {
    use CardStatus::*;
    use SegKind::*;
    let mut cards = vec![
        card("explore-api", "haiku 5.5 · Explore", "Grep \"deadline\" server/", Running, Progress::Ratio(7.0 / 12.0), Some(12_400), Some("0:48")),
        card("write-tests", "sonnet 5.5 · general", "Edit FundTable.spec.ts", Running, Progress::Ratio(0.75), Some(8_100), Some("1:12")),
        card("ui-research", "sonnet 5.5 · general", "returned 3 findings", Done, Progress::Ratio(1.0), Some(22_000), Some("2:05")),
        card("update-docs", "haiku 5.5 · general", "waits for write-tests", Queued, Progress::Ratio(0.0), Some(0), None),
    ];
    cards[1].selected = true;
    AgentsView {
        main: MainView { status_text: "orchestrating".into(), model: "opus 5.5".into(), elapsed: "2:51".into() },
        cards,
        counts_text: "3 running · 1 done · 1 queued".into(),
        lanes: vec![
            lane("main", LaneRole::Main, &[(0.0, 0.06, Thinking), (0.06, 0.10, Read), (0.40, 0.43, Thinking)]),
            lane("ui-research", LaneRole::Done, &[(0.10, 0.13, Thinking), (0.13, 0.21, Read), (0.21, 0.23, Shell)]),
            lane("explore-api", LaneRole::Running, &[(0.28, 0.30, Thinking), (0.30, 0.36, Read), (0.36, 0.39, Shell)]),
            lane("write-tests", LaneRole::Running, &[(0.40, 0.43, Thinking), (0.50, 0.58, Edit), (0.62, 0.69, Shell)]),
            lane("update-docs", LaneRole::Queued, &[]),
        ],
        axis: ["20:11", "20:12", "20:13", "now"].iter().map(|s| s.to_string()).collect(),
        detail: Some(DetailView {
            name: "write-tests".into(),
            status: Running,
            model: "sonnet 5.5".into(),
            time: "1:12".into(),
            tokens: Some(8_100),
            tool_calls: Some(9),
            task: "Add tests for the deadline filter in FundTable.spec.ts: 7 days, 30 days, all, and that the choice syncs to ?deadline=."
                .into(),
            log: vec![
                LogView { time: "13:02".into(), tool: "Read".into(), cat: Read, arg: "tests/FundTable.spec.ts".into(), result: None },
                LogView { time: "13:09".into(), tool: "Read".into(), cat: Read, arg: "useRouteQuery.ts".into(), result: None },
                LogView { time: "13:31".into(), tool: "Edit".into(), cat: Edit, arg: "FundTable.spec.ts +22 -1".into(), result: None },
                LogView {
                    time: "13:48".into(),
                    tool: "Shell".into(),
                    cat: Shell,
                    arg: "npm run test -- FundTable".into(),
                    result: Some(("11 passed, 1 failed".into(), true)),
                },
                LogView { time: "14:05".into(), tool: "think".into(), cat: Thinking, arg: "fixing date boundary…".into(), result: None },
                LogView { time: "14:09".into(), tool: "Edit".into(), cat: Edit, arg: "FundTable.spec.ts".into(), result: None },
            ],
            following: true,
            input: String::new(),
            input_focused: false,
        }),
        list_mode: false,
    }
}

fn render(w: u16, h: u16, v: &AgentsView) -> Buffer {
    let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
    agents_screen(&mut buf, Rect::new(0, 0, w, h), v);
    buf
}

fn row(buf: &Buffer, y: u16) -> String {
    (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect()
}

fn text(buf: &Buffer) -> String {
    (0..buf.area.height).map(|y| row(buf, y)).collect::<Vec<_>>().join("\n")
}

fn find(buf: &Buffer, needle: &str) -> Option<(u16, u16)> {
    (0..buf.area.height).find_map(|y| {
        let r = row(buf, y);
        r.find(needle).map(|i| (r[..i].chars().count() as u16, y))
    })
}

#[test]
fn design_sample_at_184x43() {
    let _g = lock();
    let buf = render(184, 43, &sample());
    let t = text(&buf);
    for s in [
        "AGENT GRAPH",
        "3 running · 1 done · 1 queued",
        "◆ main",
        "orchestrating",
        "opus 5.5 · 2:51",
        "explore-api",
        "haiku 5.5 · Explore",
        "Grep \"deadline\" server/",
        "▰▰▰▰▰▰▰▱▱▱▱▱",
        "12.4k tok",
        "● running",
        "✓ done",
        "○ queued",
        "22k tok",
        "TIMELINE",
        "■ read",
        "thinking",
        "20:11",
        "now",
        "SELECTED · WRITE-TESTS",
        "tool calls",
        "TASK FROM MAIN",
        "LIVE LOG",
        "following",
        "13:02 Read  tests/FundTable.spec.ts",
        "⎿ 11 passed, 1 failed",
        "message this agent",
    ] {
        assert!(t.contains(s), "missing {s:?}\n{t}");
    }
    assert!(!t.contains("{{"));
    // Running card: accent border, BG_BAR fill; selected card: LINE fill.
    let (x, y) = find(&buf, "explore-api").unwrap();
    assert_eq!(buf[(x - 2, y)].fg, ACCENT);
    assert_eq!(buf[(x, y)].bg, BG_BAR);
    let (x2, y2) = find(&buf, "write-tests").unwrap();
    assert_eq!(buf[(x2, y2)].bg, LINE);
    // Done card: SELECT border, dim name; queued card is dashed.
    let (x3, y3) = find(&buf, "ui-research").unwrap();
    assert_eq!(buf[(x3 - 2, y3)].fg, SELECT);
    assert_eq!(buf[(x3, y3)].fg, TEXT_2);
    assert!(t.contains('┄') && t.contains('┆'));
    // Main box, connectors and the result colors.
    let (mx, my) = find(&buf, "◆ main").unwrap();
    assert_eq!(buf[(mx, my)].fg, ACCENT);
    assert!(t.contains('┬'));
    let (rx, ry) = find(&buf, "⎿").unwrap();
    assert_eq!(buf[(rx, ry)].fg, DANGER);
    let (cx, cy) = find(&buf, "▌").unwrap();
    assert_eq!(buf[(cx, cy)].fg, ACCENT);
    // Detail panel is 48 columns wide with a border on its left.
    assert_eq!(buf[(184 - 48, 10)].symbol(), "│");
    // The tool-call count is at a fixed column.
    let (vx, _) = find(&buf, "sonnet 5.5").unwrap();
    let (tx, _) = find(&buf, "tool calls").unwrap();
    assert!(vx > tx + 10);
}

#[test]
fn timeline_segments_use_kind_colors() {
    let _g = lock();
    let buf = render(184, 43, &sample());
    let (_, y) = find(&buf, "explore-api").map(|(x, _)| x).zip(timeline_row(&buf, "explore-api")).unwrap();
    let bg: Vec<_> = (17..136).map(|x| buf[(x, y)].bg).collect();
    assert!(bg.contains(&TEXT_2), "read segment");
    assert!(bg.contains(&WARN), "shell segment");
    assert!(bg.contains(&ACCENT_DIM), "thinking segment");
    assert!(bg.contains(&BG_BAR), "empty track");
    // Lane label is the running color.
    let (x, _) = (2, y);
    assert_eq!(buf[(x, y)].fg, TEXT);
}

/// The timeline lane row for `name` (the last row where it appears).
fn timeline_row(buf: &Buffer, name: &str) -> Option<u16> {
    (0..buf.area.height).rev().find(|&y| row(buf, y).starts_with(&format!("  {name}")))
}

#[test]
fn empty_state() {
    let _g = lock();
    let mut v = sample();
    v.cards.clear();
    v.lanes.clear();
    v.detail = None;
    v.counts_text = "0 running".into();
    let t = text(&render(184, 43, &v));
    assert!(t.contains("◆ main"));
    assert!(t.contains("No agents yet. They appear here when Claude starts one."));
    assert!(t.contains("No agent selected."));
    assert!(!t.contains("TIMELINE"));
}

#[test]
fn unknown_values_are_dashes() {
    let _g = lock();
    let mut v = sample();
    v.cards[3].tokens = None;
    v.cards[3].elapsed = None;
    let d = v.detail.as_mut().unwrap();
    d.tokens = None;
    d.tool_calls = None;
    d.time = String::new();
    let t = text(&render(184, 43, &v));
    assert!(!t.contains("0 tok"));
    let tokens_line = t.lines().find(|l| l.contains("tokens") && !l.contains("tok ")).unwrap();
    assert!(tokens_line.contains('–'), "{tokens_line}");
}

#[test]
fn narrow_100_columns() {
    let _g = lock();
    let buf = render(100, 43, &sample());
    let t = text(&buf);
    assert!(t.contains("AGENT GRAPH"));
    assert!(t.contains("◆ main"));
    assert!(t.contains("explore-api"));
    assert!(t.contains("SELECTED · WRITE-TESTS"));
    // Nothing drawn past the buffer, every row is exactly 100 cells.
    for y in 0..43 {
        assert_eq!(row(&buf, y).chars().count(), 100);
    }
}

#[test]
fn short_20_rows() {
    let _g = lock();
    let buf = render(184, 20, &sample());
    let t = text(&buf);
    assert!(t.contains("◆ main"));
    assert!(t.contains("explore-api"), "one card row fits in 20 rows");
    assert!(t.contains("message this agent"));
}

#[test]
fn no_panics_at_any_size() {
    let _g = lock();
    let mut many = sample();
    for i in 0..11 {
        let mut c = many.cards[0].clone();
        c.name = format!("agent-{i}");
        c.depth = (i % 3) as u8;
        many.cards.push(c);
    }
    let mut listed = many.clone();
    listed.list_mode = true;
    let mut sweeping = sample();
    sweeping.cards[0].progress = Progress::Sweep(200);
    for v in [sample(), many, listed, sweeping] {
        for w in [0u16, 1, 3, 10, 24, 40, 69, 70, 71, 100, 119, 120, 129, 130, 184, 240] {
            for h in [0u16, 1, 2, 3, 6, 10, 14, 15, 16, 20, 23, 30, 43, 60] {
                render(w, h, &v);
            }
        }
    }
}

#[test]
fn many_cards_wrap_and_note_hidden() {
    let _g = lock();
    let mut v = sample();
    for i in 0..8 {
        let mut c = v.cards[0].clone();
        c.name = format!("extra-{i}");
        v.cards.push(c);
    }
    // 12 cards at 4 per row: 3 rows need 7 + 3*7 + 2 rows; 43 rows fit all with no timeline room.
    let t = text(&render(184, 43, &v));
    assert!(t.contains("extra-7"));
    // 25 rows only fit 1 card row: the rest is counted, not drawn.
    let t = text(&render(184, 25, &v));
    assert!(t.contains("more · v for the list"), "{t}");
}

#[test]
fn nested_agent_is_indented() {
    let _g = lock();
    let mut v = sample();
    v.cards.push(card("child", "haiku 5.5 · x", "Read a.ts", CardStatus::Running, Progress::Sweep(0), None, None));
    v.cards[4].depth = 1;
    let buf = render(184, 43, &v);
    let (cx, _) = find(&buf, "child").unwrap();
    let (px, _) = find(&buf, "explore-api").unwrap();
    // Second row, first column: two cells to the right of its parent column.
    assert_eq!(cx, px + 2);
}

#[test]
fn sweep_lights_three_cells_and_moves() {
    let _g = lock();
    let lit = |frame: u8| {
        let mut v = sample();
        v.cards[0].progress = Progress::Sweep(frame);
        let t = text(&render(184, 43, &v));
        t.lines().find(|l| l.contains('▰') && l.contains("▱") && l.contains("tok") == false).map(|l| {
            let i = l.find(['▰', '▱']).unwrap();
            l[i..].chars().take(12).collect::<String>()
        })
    };
    let a = lit(5).unwrap();
    let b = lit(6).unwrap();
    assert_eq!(a.chars().filter(|&c| c == '▰').count(), 3, "{a}");
    assert_ne!(a, b);
}

#[test]
fn list_mode_table() {
    let _g = lock();
    let mut v = sample();
    v.list_mode = true;
    let t = text(&render(184, 43, &v));
    for s in ["AGENT LIST", "AGENT", "STATUS", "MODEL", "TOKENS", "TIME", "NOW", "write-tests", "● running", "✓ done", "22k", "waits for write-tests"] {
        assert!(t.contains(s), "missing {s:?}\n{t}");
    }
    assert!(!t.contains("TIMELINE"));
}

#[test]
fn message_box_states() {
    let _g = lock();
    let mut v = sample();
    {
        let d = v.detail.as_mut().unwrap();
        d.input = "run the suite again".into();
        d.input_focused = true;
    }
    let buf = render(184, 43, &v);
    let t = text(&buf);
    assert!(t.contains("› run the suite again"));
    assert!(!t.contains("message this agent"));
    let (x, y) = find(&buf, "› run").unwrap();
    // Focused: accent border on the box row above.
    assert_eq!(buf[(x - 2, y)].fg, ACCENT);
}

#[test]
fn ascii_fallback_has_no_special_glyphs() {
    let _g = lock();
    let mut v = sample();
    v.cards[3].status = CardStatus::Failed;
    glyphs::set_ascii(true);
    let t = text(&render(184, 43, &v));
    glyphs::set_ascii(false);
    for c in "┌┐└┘─│┄┆┬┴┼▰▱●○✓✗◆▌■⎿›".chars() {
        assert!(!t.contains(c), "found {c:?} in ASCII mode\n{t}");
    }
    assert!(t.contains("* running") && t.contains("x failed") && t.contains("v done"));
}

#[test]
fn hints() {
    let h = agents_hints();
    assert_eq!(h.len(), 5);
    assert_eq!(h[0], ("tab", "next agent"));
    assert_eq!(h[4], ("esc", "back to claude"));
}
