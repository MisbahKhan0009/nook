use std::sync::MutexGuard;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::*;
use crate::glyphs;
use crate::ui::ASCII_LOCK;

fn lock() -> MutexGuard<'static, ()> {
    let g = ASCII_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    glyphs::set_ascii(false);
    g
}

fn rr(n: usize, name: &str, path: &str, branch: &str, ahead: u32, dirty: bool, when: &str, sel: bool) -> RecentRow {
    RecentRow {
        n,
        name: name.into(),
        path: path.into(),
        branch: Some(branch.into()),
        ahead,
        dirty,
        when: when.into(),
        selected: sel,
    }
}

fn sample() -> LauncherView {
    LauncherView {
        input: "fund".into(),
        recent: vec![
            rr(1, "fund-hub", "~/dev/fund-hub", "main", 2, false, "now", true),
            rr(2, "Big-Brain", "~/work/BigMatrixLab/Big-Brain", "dev", 0, false, "2h ago", false),
            rr(3, "akkhor", "~/dev/akkhor", "main", 0, true, "yesterday", false),
            rr(4, "Relayless", "~/dev/Relayless", "main", 0, false, "Mon", false),
            rr(5, "portfolio-website", "~/dev/portfolio-website", "main", 0, false, "Nov 28", false),
        ],
        folder_input: "D:\\projects\\".into(),
        repos_line: Some("91 repos · 2 accounts".into()),
        message: None,
    }
}

fn render(w: u16, h: u16, v: &LauncherView) -> Buffer {
    let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
    launcher_screen(&mut buf, Rect::new(0, 0, w, h), v);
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
        "◆ nook",
        "a workspace for Claude Code",
        "› fund type to filter projects, or paste a path or git URL",
        "RECENT WORKSPACES",
        "^R",
        "fund-hub",
        "~/dev/fund-hub",
        "main ↑2",
        "now",
        "Big-Brain",
        "~/work/BigMatrixLab/Big-Brain",
        "dev",
        "2h ago",
        "main ●",
        "yesterday",
        "portfolio-website",
        "Nov 28",
        "OPEN FOLDER",
        "^O",
        "Browse with arrow keys, enter to open.",
        "D:\\projects\\▌",
        "YOUR GITHUB REPOS",
        "^G",
        "91 repos · 2 accounts",
        "^N new",
    ] {
        assert!(t.contains(s), "missing {s:?}\n{t}");
    }
    assert!(!t.contains("{{"));
    // 105-column centred column.
    let (tx, ty) = find(&buf, "◆ nook").unwrap();
    assert_eq!(tx, (184 - 105) / 2);
    assert_eq!(buf[(tx, ty)].fg, ACCENT);
    assert_eq!(buf[(tx + 2, ty)].fg, TEXT);
    // Input box: SELECT border on BG_BAR, typed text TEXT, placeholder MUTED.
    let (ix, iy) = find(&buf, "› fund").unwrap();
    assert_eq!(buf[(ix - 2, iy)].fg, SELECT);
    assert_eq!(buf[(ix, iy)].fg, ACCENT);
    assert_eq!(buf[(ix + 2, iy)].fg, TEXT);
    assert_eq!(buf[(ix + 2, iy)].bg, BG_BAR);
    let (px, py) = find(&buf, "type to filter").unwrap();
    assert_eq!(buf[(px, py)].fg, MUTED);
    // Selected row: LINE fill, accent edge, accent number, ACCENT branch with its ahead count.
    let (nx, ny) = find(&buf, "fund-hub").unwrap();
    assert_eq!(buf[(nx, ny)].bg, LINE);
    assert_eq!(buf[(tx, ny)].symbol(), "▌");
    assert_eq!(buf[(tx, ny)].fg, ACCENT);
    assert_eq!(buf[(tx + 2, ny)].fg, ACCENT);
    let (ax, ay) = find(&buf, "main ↑2").unwrap();
    assert_eq!(buf[(ax, ay)].fg, ACCENT);
    assert_eq!(buf[(ax + 5, ay)].fg, ACCENT);
    // Unselected rows: MUTED number and path, TEXT_2 branch, WARN dirty dot, no fill.
    let (bx, by) = find(&buf, "Big-Brain").unwrap();
    assert_eq!(buf[(bx, by)].bg, BG_PANE);
    assert_eq!(buf[(tx + 2, by)].fg, MUTED);
    let (dx, dy) = find(&buf, "dev").map(|_| find(&buf, "~/work").unwrap()).unwrap();
    assert_eq!(buf[(dx, dy)].fg, MUTED);
    let (wx, wy) = find(&buf, "main ●").unwrap();
    assert_eq!(buf[(wx, wy)].fg, TEXT_2);
    assert_eq!(buf[(wx + 5, wy)].fg, WARN);
    // The right edge of the column holds the `when` text, right-aligned.
    assert!(row(&buf, ny).trim_end().ends_with("now"));
    // Cards: LINE border, BG_BAR field, ^N button.
    let (cx, cy) = find(&buf, "OPEN FOLDER").unwrap();
    assert_eq!(buf[(cx, cy)].fg, TEXT);
    assert_eq!(buf[(cx - 2, cy)].fg, LINE);
    let (fx, fy) = find(&buf, "D:\\projects").unwrap();
    assert_eq!(buf[(fx, fy)].bg, BG_BAR);
    let (kx, ky) = find(&buf, "^N").unwrap();
    assert_eq!(buf[(kx, ky)].fg, ACCENT);
    assert_eq!(buf[(kx, ky)].bg, BG_BAR);
    // Body background.
    assert_eq!(buf[(0, 0)].bg, BG_PANE);
}

#[test]
fn hints_match_the_design() {
    let _g = lock();
    assert_eq!(
        launcher_hints(),
        vec![("↑↓", "move"), ("enter", "open"), ("1-9", "quick open"), ("del", "forget"), ("esc", "back")]
    );
    glyphs::set_ascii(true);
    assert_eq!(launcher_hints()[0].0, "up/dn");
    glyphs::set_ascii(false);
}

#[test]
fn empty_states_show_no_invented_data() {
    let _g = lock();
    let v = LauncherView { folder_input: "D:\\projects\\".into(), ..Default::default() };
    let buf = render(184, 43, &v);
    let t = text(&buf);
    assert!(t.contains("No workspaces yet."));
    assert!(t.contains(PLACEHOLDER));
    let (x, y) = find(&buf, "connect GitHub in setup").unwrap();
    assert_eq!(buf[(x, y)].fg, MUTED);
    assert!(!t.contains("repos ·"));
}

#[test]
fn branch_unknown_draws_nothing() {
    let _g = lock();
    let mut v = sample();
    v.recent[1].branch = None;
    let buf = render(184, 43, &v);
    let (_, y) = find(&buf, "Big-Brain").unwrap();
    let r = row(&buf, y);
    assert!(!r.contains("dev") && r.contains("2h ago"));
}

#[test]
fn message_goes_under_the_input() {
    let _g = lock();
    let mut v = sample();
    v.message = Some(("not a git repository".into(), true));
    let buf = render(184, 43, &v);
    let (x, y) = find(&buf, "not a git repository").unwrap();
    assert_eq!(buf[(x, y)].fg, DANGER);
    let (_, iy) = find(&buf, "› fund").unwrap();
    assert_eq!(y, iy + 2);
    v.message = Some(("cloning…".into(), false));
    let buf = render(184, 43, &v);
    let (x, y) = find(&buf, "cloning…").unwrap();
    assert_eq!(buf[(x, y)].fg, TEXT_2);
}

#[test]
fn narrow_100_columns() {
    let _g = lock();
    let buf = render(100, 43, &sample());
    let t = text(&buf);
    for s in ["RECENT WORKSPACES", "fund-hub", "main ↑2", "OPEN FOLDER", "YOUR GITHUB REPOS", "^N new"] {
        assert!(t.contains(s), "missing {s:?}\n{t}");
    }
    // Column is `width - 4`, still centred; nothing leaks past it.
    let (tx, _) = find(&buf, "◆ nook").unwrap();
    assert_eq!(tx, 2);
}

#[test]
fn stacked_cards_when_very_narrow() {
    let _g = lock();
    let buf = render(60, 43, &sample());
    let (_, a) = find(&buf, "OPEN FOLDER").unwrap();
    let (_, b) = find(&buf, "YOUR GITHUB REPOS").unwrap();
    assert!(b > a + 4, "cards should stack");
}

#[test]
fn short_screens_drop_cards_then_the_title() {
    let _g = lock();
    let buf = render(184, 14, &sample());
    let t = text(&buf);
    assert!(!t.contains("OPEN FOLDER"));
    assert!(t.contains("RECENT WORKSPACES") && t.contains("fund-hub"));
    let buf = render(184, 8, &sample());
    let t = text(&buf);
    assert!(!t.contains("a workspace for Claude Code"));
    assert!(t.contains("RECENT WORKSPACES"));
    // 20 rows: everything still fits.
    let t = text(&render(184, 20, &sample()));
    assert!(t.contains("OPEN FOLDER") && t.contains("fund-hub"));
}

#[test]
fn long_list_keeps_the_selection_visible() {
    let _g = lock();
    let mut v = sample();
    v.recent = (0..30).map(|i| rr(i + 1, &format!("proj-{i}"), "~/dev/x", "main", 0, false, "now", i == 25)).collect();
    let buf = render(184, 20, &v);
    assert!(text(&buf).contains("proj-25"));
    assert!(!text(&buf).contains("proj-0 "));
}

#[test]
fn never_panics_on_any_size() {
    let _g = lock();
    for w in [0u16, 1, 2, 5, 6, 7, 10, 20, 40, 60, 80, 100, 184] {
        for h in [0u16, 1, 2, 3, 5, 8, 12, 20, 43] {
            render(w, h, &sample());
            render(w, h, &LauncherView::default());
        }
    }
    // An area bigger than the buffer is clipped.
    let mut buf = Buffer::empty(Rect::new(0, 0, 30, 10));
    launcher_screen(&mut buf, Rect::new(0, 0, 200, 80), &sample());
}

#[test]
fn ascii_fallback_has_no_unicode_glyphs() {
    let _g = lock();
    glyphs::set_ascii(true);
    let buf = render(184, 43, &sample());
    glyphs::set_ascii(false);
    let t = text(&buf);
    for c in ['◆', '●', '↑', '▌', '›', '│', '─', '┌'] {
        assert!(!t.contains(c), "found {c:?} in ASCII mode\n{t}");
    }
    assert!(t.contains("* nook") && t.contains("main ^2"));
}

