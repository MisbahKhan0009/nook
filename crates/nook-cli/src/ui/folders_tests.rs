use ratatui::style::Modifier;

use super::*;
use crate::ui::ASCII_LOCK;

fn lock() -> std::sync::MutexGuard<'static, ()> {
    let g = ASCII_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    glyphs::set_ascii(false);
    g
}

fn sample() -> FolderView {
    FolderView {
        label: "D:\\projects".into(),
        entries: vec![
            ("Fund-Hub".into(), false),
            ("nook".into(), true),
            ("nook-themes".into(), false),
            ("Relayless".into(), false),
        ],
        filter: String::new(),
        scroll: 0,
    }
}

fn render(w: u16, h: u16, v: &FolderView) -> Buffer {
    let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
    folder_browser(&mut buf, Rect::new(0, 0, w, h), v);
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
        "OPEN FOLDER",
        "D:\\projects",
        "type to filter",
        "▸ Fund-Hub",
        "▸ nook-themes",
        "↑↓ move  → open folder  ← up  enter open here  esc cancel",
    ] {
        assert!(t.contains(s), "missing {s:?}\n{t}");
    }
    // Box: ACCENT border on BG_BAR, centred.
    let (tx, ty) = find(&buf, "OPEN FOLDER").unwrap();
    assert_eq!(buf[(tx, ty)].fg, ACCENT);
    assert!(buf[(tx, ty)].modifier.contains(Modifier::BOLD));
    assert_eq!(buf[(tx - 3, ty)].fg, ACCENT);
    assert_eq!(buf[(tx - 3, ty)].symbol(), "┌");
    assert_eq!(buf[(tx + 3, ty + 10)].bg, BG_BAR);
    // Selected entry: LINE fill and an accent edge.
    let (nx, ny) = find(&buf, "▸ nook ").unwrap();
    assert_eq!(buf[(nx + 2, ny)].bg, LINE);
    assert_eq!(buf[(nx - 1, ny)].symbol(), "▌");
    assert_eq!(buf[(nx - 1, ny)].fg, ACCENT);
    let (ox, oy) = find(&buf, "▸ Fund-Hub").unwrap();
    assert_eq!(buf[(ox + 2, oy)].bg, BG_BAR);
    // Hint keys TEXT, labels MUTED.
    let (hx, hy) = find(&buf, "↑↓ move").unwrap();
    assert_eq!(buf[(hx, hy)].fg, TEXT);
    assert_eq!(buf[(hx + 3, hy)].fg, MUTED);
}

#[test]
fn filter_empty_list_and_scrolling() {
    let _g = lock();
    let mut v = sample();
    v.filter = "no".into();
    let t = text(&render(184, 43, &v));
    assert!(t.contains("› no▌") && !t.contains("type to filter"));
    v.entries.clear();
    assert!(text(&render(184, 43, &v)).contains("No folders here."));
    v.entries = (0..60).map(|i| (format!("dir-{i}"), i == 45)).collect();
    v.scroll = 0;
    let t = text(&render(184, 24, &v));
    assert!(t.contains("dir-45") && t.contains("more"));
}

#[test]
fn long_label_keeps_its_tail() {
    let _g = lock();
    let mut v = sample();
    v.label = format!("D:\\{}\\deep\\nook", "x".repeat(200));
    let t = text(&render(100, 30, &v));
    assert!(t.contains("deep\\nook") && t.contains('…'));
}

#[test]
fn tiny_areas_draw_nothing_and_never_panic() {
    let _g = lock();
    for w in [0u16, 1, 10, 23, 24, 40, 60, 100] {
        for h in [0u16, 1, 5, 7, 8, 12, 20, 43] {
            render(w, h, &sample());
            render(w, h, &FolderView::default());
        }
    }
    assert!(!text(&render(20, 30, &sample())).contains("OPEN FOLDER"));
}

#[test]
fn ascii_fallback() {
    let _g = lock();
    glyphs::set_ascii(true);
    let buf = render(184, 43, &sample());
    let hints = folder_hints();
    glyphs::set_ascii(false);
    let t = text(&buf);
    for c in ['▸', '▌', '│', '─', '┌', '›', '↑', '→', '←'] {
        assert!(!t.contains(c), "found {c:?} in ASCII mode\n{t}");
    }
    assert_eq!(hints[0].0, "up/dn");
    assert!(t.contains("> Fund-Hub"));
}
