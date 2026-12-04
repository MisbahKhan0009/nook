use super::*;
use crate::ui::ASCII_LOCK;

fn lock() -> std::sync::MutexGuard<'static, ()> {
    let g = ASCII_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::glyphs::set_ascii(false);
    g
}

fn render(w: u16, m: &ScreenTopBar) -> (Buffer, Vec<(Rect, usize)>) {
    let mut buf = Buffer::empty(Rect::new(0, 0, w, 1));
    let hits = screen_top_bar(&mut buf, Rect::new(0, 0, w, 1), m);
    (buf, hits)
}

fn line(buf: &Buffer) -> String {
    (0..buf.area.width).map(|x| buf[(x, 0)].symbol()).collect()
}

fn launcher() -> ScreenTopBar {
    ScreenTopBar {
        title: "no workspace open".into(),
        right: "claude 2.1 · pwsh 7.4".into(),
        clock: "20:14".into(),
        ..Default::default()
    }
}

#[test]
fn launcher_bar_like_the_design() {
    let _g = lock();
    let (buf, hits) = render(184, &launcher());
    let l = line(&buf);
    assert!(l.starts_with(" ◆ nook  no workspace open"));
    assert!(l.trim_end().ends_with("claude 2.1 · pwsh 7.4  20:14"), "{l}");
    assert!(hits.is_empty());
    assert_eq!((buf[(1, 0)].fg, buf[(1, 0)].bg), (ACCENT, BG_BAR));
    assert_eq!(buf[(10, 0)].fg, MUTED);
    assert_eq!(buf[(183, 0)].bg, BG_BAR);
    // The clock is the last item, one cell from the edge.
    assert_eq!(buf[(182, 0)].symbol(), "4");
    assert_eq!(buf[(182, 0)].fg, MUTED);
}

#[test]
fn time_bar_tabs_and_hits() {
    let _g = lock();
    let m = ScreenTopBar {
        title: "time".into(),
        tabs: vec!["day".into(), "week".into(), "month".into()],
        active: Some(1),
        right: "Nov 30 – Dec 6".into(),
        clock: "20:36".into(),
    };
    let (buf, hits) = render(184, &m);
    let l = line(&buf);
    assert!(l.contains("time   day  week  month"), "{l}");
    assert!(l.trim_end().ends_with("Nov 30 – Dec 6  20:36"));
    assert_eq!(hits.len(), 3);
    let week = hits[1].0;
    assert_eq!((buf[(week.x + 1, 0)].fg, buf[(week.x + 1, 0)].bg), (TEXT, BG_PANE));
    let day = hits[0].0;
    assert_eq!((buf[(day.x + 1, 0)].fg, buf[(day.x + 1, 0)].bg), (MUTED, BG_BAR));
    assert_eq!(hits[1].1, 1);
}

#[test]
fn narrow_bars_drop_the_note_first() {
    let _g = lock();
    let (buf, _) = render(40, &launcher());
    let l = line(&buf);
    assert!(l.contains("20:14") && !l.contains("claude 2.1"), "{l}");
    for w in [0u16, 1, 3, 8, 20] {
        render(w, &launcher());
    }
}

#[test]
fn ascii_diamond() {
    let _g = lock();
    crate::glyphs::set_ascii(true);
    let (buf, _) = render(60, &launcher());
    crate::glyphs::set_ascii(false);
    assert!(line(&buf).starts_with(" * nook"));
}

#[test]
fn rule_header_has_title_right_text_and_a_rule() {
    let mut buf = Buffer::empty(Rect::new(0, 0, 40, 3));
    let clip = Rect::new(0, 0, 40, 3);
    rule_header(&mut buf, clip, (0, 40), 0, "Today", MUTED, Some(("5h 12m", TEXT)));
    let r0: String = (0..40).map(|x| buf[(x, 0)].symbol()).collect();
    assert!(r0.starts_with("  TODAY") && r0.trim_end().ends_with("5h 12m"));
    assert_eq!(buf[(2, 0)].fg, MUTED);
    assert_eq!(buf[(33, 0)].fg, TEXT);
    assert_eq!(buf[(5, 1)].fg, LINE);
}
