use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::*;
use crate::explorer::Explorer;
use crate::sysstats::Stats;
use crate::theme::*;

fn top_model() -> TopBarModel {
    let tab = |l: &str, b| TabItem { label: l.into(), badge: b };
    TopBarModel {
        project: "fund-hub".into(),
        tabs: vec![
            tab("claude", None),
            tab("agents", Some((3, BadgeKind::Running))),
            tab("bg", Some((2, BadgeKind::Running))),
            tab("review", Some((4, BadgeKind::Review))),
            tab("shell", None),
            tab("fun", None),
        ],
        active: 0,
        stats: Some(Stats {
            cpu_pct: Some(21.0),
            ram_used: (7.9 * 1024.0 * 1024.0 * 1024.0) as u64,
            ram_total: 16 * 1024 * 1024 * 1024,
            own_bytes: 14 * 1024 * 1024,
            net_down_bps: Some(18_400.0),
            net_up_bps: Some(4_200.0),
        }),
        note: None,
        clock: "20:14".into(),
    }
}

fn bottom_model() -> BottomBarModel {
    let h = |k: &str, l: &str| (k.to_string(), l.to_string());
    BottomBarModel {
        mode: "CLAUDE".into(),
        hints: vec![h("^P", "palette"), h("^R", "recent"), h("^O", "open folder"), h("^G", "clone")],
        right: vec![("notify when done or waiting".into(), TEXT), ("pwsh 7.4".into(), MUTED)],
    }
}

fn line(buf: &Buffer, y: u16) -> String {
    (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect()
}

/// Draw the whole workspace chrome the way the app will.
fn draw_all(buf: &mut Buffer, root: std::path::PathBuf) {
    let a = buf.area;
    let top = Rect { height: 1, ..a };
    let bottom = Rect { y: a.bottom() - 1, height: 1, ..a };
    let body_h = a.height - 2;
    top_bar(buf, top, &top_model());
    let mut ex = Explorer::new(root);
    ex.render(buf, Rect { x: 0, y: 1, width: 34, height: body_h }, true);
    let center = Rect { x: 34, y: 1, width: a.width - 34 - 40, height: body_h };
    draw::fill(buf, center, BG_PANE);
    pane_header(buf, Rect { height: 1, ..center }, "Claude Code", "opus 5.5 · session 3h12m", true);
    side_panel(
        buf,
        Rect { x: a.width - 40, y: 1, width: 40, height: body_h },
        &SidePanelModel { git_branch: Some("feat/workspace-ui".into()), ..Default::default() },
    );
    bottom_bar(buf, bottom, &bottom_model());
}

#[test]
fn full_screen_184x45_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("README.md"), "x").unwrap();
    let mut buf = Buffer::empty(Rect::new(0, 0, 184, 45));
    draw_all(&mut buf, dir.path().to_path_buf());

    assert!(line(&buf, 0).contains("◆ nook"));
    assert!(line(&buf, 0).contains("net ↓18.4k ↑4.2k  20:14"));
    assert!(line(&buf, 1).contains("EXPLORER"));
    assert!(line(&buf, 1).contains("CLAUDE CODE"));
    assert!(line(&buf, 2).contains("▸ src"));
    assert!(line(&buf, 1).contains("USAGE"));
    // Section bodies are padded with blank rows, so find the header rows.
    let limits = (1..44).find(|&y| line(&buf, y).contains("LIMITS")).expect("LIMITS header");
    assert!(line(&buf, limits).contains("┃ = pace"));
    assert!((limits + 1..44).any(|y| line(&buf, y).contains("feat/workspace-ui")));
    assert!(line(&buf, 44).contains(" CLAUDE "));
    assert!(line(&buf, 44).contains("^P palette"));
    // Mode badge: accent background, bar-colored bold text.
    let badge = (0..184).find(|&x| buf[(x, 44)].symbol() == "C").unwrap();
    assert_eq!(buf[(badge, 44)].bg, ACCENT);
    assert_eq!(buf[(badge, 44)].fg, BG_BAR);
    // Section header rows are LINE with TEXT_2 text; no MUTED on LINE.
    for x in 145..184 {
        assert_ne!(buf[(x, limits)].fg, MUTED);
        assert_eq!(buf[(x, limits)].bg, LINE);
    }
    // Borders: explorer's right edge and the side panel's left edge.
    assert_eq!(buf[(33, 20)].symbol(), "│");
    assert_eq!(buf[(144, 20)].symbol(), "│");

    let html = snapshot::buffer_to_html(&buf, "nook snapshot test");
    assert!(html.contains(&format!("background:{}", hex(ACCENT))));
    assert!(html.contains("<span class=\"c\">◆</span> nook"));
    assert!(html.contains("EXPLORER"));
    assert!(html.contains("USAGE"));
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/snapshot-test.html");
    std::fs::create_dir_all(out.parent().unwrap()).unwrap();
    std::fs::write(out, html).unwrap();
}

#[test]
fn small_120x34_keeps_both_bars_intact() {
    let dir = tempfile::tempdir().unwrap();
    let mut buf = Buffer::empty(Rect::new(0, 0, 120, 34));
    let a = buf.area;
    // 120 cols: the app hides the side panel, but drawing it anyway must not panic.
    draw_all_narrow(&mut buf, dir.path().to_path_buf());
    let top = line(&buf, 0);
    assert!(top.contains("◆ nook"));
    assert!(top.contains("nook 14MB"), "nook RAM survives narrowing: {top}");
    assert!(top.trim_end().ends_with("20:14"));
    assert!(line(&buf, a.bottom() - 1).contains(" CLAUDE "));
    for x in 0..120 {
        assert_eq!(buf[(x, 0)].bg == BG_BAR || buf[(x, 0)].bg == BG_PANE, true);
        assert_eq!(buf[(x, 33)].bg == BG_BAR || buf[(x, 33)].bg == ACCENT, true);
    }
}

fn draw_all_narrow(buf: &mut Buffer, root: std::path::PathBuf) {
    let a = buf.area;
    let body_h = a.height - 2;
    top_bar(buf, Rect { height: 1, ..a }, &top_model());
    Explorer::new(root).render(buf, Rect { x: 0, y: 1, width: 34, height: body_h }, false);
    side_panel(buf, Rect { x: a.width - 40, y: 1, width: 40, height: body_h }, &SidePanelModel::default());
    bottom_bar(buf, Rect { y: a.bottom() - 1, height: 1, ..a }, &bottom_model());
}

#[test]
fn top_bar_drops_items_in_order_and_reports_tab_hits() {
    let m = top_model();
    let mut wide = Buffer::empty(Rect::new(0, 0, 184, 1));
    let hits = top_bar(&mut wide, Rect::new(0, 0, 184, 1), &m);
    assert_eq!(hits.len(), 6);
    assert_eq!(hits[1].1, 1);
    let tab1 = hits[1].0;
    let txt: String = (tab1.x..tab1.right()).map(|x| wide[(x, 0)].symbol()).collect();
    assert_eq!(txt, " agents ●3 ");
    assert_eq!(wide[(tab1.x + 8, 0)].fg, ACCENT);
    // Active tab: BG_PANE, TEXT, bold.
    assert_eq!(wide[(hits[0].0.x + 1, 0)].bg, BG_PANE);
    assert_eq!(wide[(hits[0].0.x + 1, 0)].fg, TEXT);

    // Width where the full right side no longer fits: net goes first, then cpu, then ram.
    let find = |w: u16| {
        let mut b = Buffer::empty(Rect::new(0, 0, w, 1));
        top_bar(&mut b, Rect::new(0, 0, w, 1), &m);
        line(&b, 0)
    };
    let l = find(150);
    assert!(l.contains("cpu") && l.contains("net"), "{l}");
    let mut seen = [true; 4]; // net, cpu, ram, nook as width shrinks
    for w in (90..150).rev() {
        let l = find(w);
        let now = [l.contains("net "), l.contains("cpu "), l.contains("ram "), l.contains("nook 14MB")];
        for i in 0..3 {
            assert!(!now[i] || seen[i], "item {i} came back at width {w}");
        }
        // Dropping order: net before cpu before ram.
        assert!(!(now[0] && !now[1]) && !(now[1] && !now[2]));
        seen = now;
    }
    assert!(seen[3], "nook value is kept down to 90 cols");
}

#[test]
fn bottom_bar_drops_hints_from_the_end() {
    let m = bottom_model();
    let mut b = Buffer::empty(Rect::new(0, 0, 120, 1));
    bottom_bar(&mut b, Rect::new(0, 0, 120, 1), &m);
    let l = line(&b, 0);
    assert!(l.contains("^P palette") && l.contains("^G clone"), "{l}");
    assert!(l.trim_end().ends_with("pwsh 7.4"));
    let mut b = Buffer::empty(Rect::new(0, 0, 75, 1));
    bottom_bar(&mut b, Rect::new(0, 0, 75, 1), &m);
    let l = line(&b, 0);
    assert!(l.contains("^P palette"));
    assert!(!l.contains("^G clone") && !l.contains("^O"));
    assert!(l.contains("pwsh 7.4"));
}

#[test]
fn side_panel_skips_sections_that_do_not_fit() {
    let mut b = Buffer::empty(Rect::new(0, 0, 40, 7));
    side_panel(&mut b, Rect::new(0, 0, 40, 7), &SidePanelModel::default());
    let all: String = (0..7).map(|y| line(&b, y)).collect();
    assert!(all.contains("USAGE") && all.contains("LIMITS"));
    assert!(!all.contains("TODOS"));
    let mut b = Buffer::empty(Rect::new(0, 0, 40, 20));
    side_panel(&mut b, Rect::new(0, 0, 40, 20), &SidePanelModel::default());
    let all: String = (0..20).map(|y| line(&b, y)).collect();
    assert!(all.contains("GIT") && all.contains("CONNECTIONS") && all.contains("/mcp"));
}

#[test]
fn pane_header_colors() {
    let mut b = Buffer::empty(Rect::new(0, 0, 40, 1));
    pane_header(&mut b, Rect::new(0, 0, 40, 1), "Explorer", "proj", false);
    assert_eq!(b[(2, 0)].symbol(), "E");
    assert_eq!(b[(2, 0)].fg, MUTED);
    assert_eq!(b[(34, 0)].symbol(), "p");
    pane_header(&mut b, Rect::new(0, 0, 40, 1), "Explorer", "proj", true);
    assert_eq!(b[(2, 0)].fg, ACCENT);
}
