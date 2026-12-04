use std::sync::MutexGuard;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::*;
use crate::glyphs;
use crate::theme::*;
use crate::ui::ASCII_LOCK;

fn lock() -> MutexGuard<'static, ()> {
    let g = ASCII_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    glyphs::set_ascii(false);
    g
}

fn proc(state: ProcState, cmd: &str, text: &str, by: &str, meta: &str, selected: bool) -> ProcView {
    ProcView {
        icon_state: state,
        cmd: cmd.into(),
        state_text: text.into(),
        by: by.into(),
        meta: meta.into(),
        selected,
    }
}

fn sample() -> BgView {
    use ProcState::*;
    let l = |t: &str, s: &str, e: bool| (t.to_string(), s.to_string(), e);
    BgView {
        procs: vec![
            proc(Running, "npm run dev", "running", "main · 20:01", "12:41 · :3000", true),
            proc(Running, "npx vitest --watch", "running", "write-tests agent · 20:11", "3:10 · watching", false),
            proc(Failed, "npx prisma migrate dev", "exit 1", "main · 20:06", "0:04 · read error", false),
            proc(Ok, "npm install", "exit 0", "main · 20:00", "0:38", false),
            proc(Ok, "gh pr view 14 --json files", "exit 0", "explore-api agent · 20:12", "0:02", false),
        ],
        output: Some(OutputView {
            title: "npm run dev".into(),
            info: "pid 18244 · 12:41 · port 3000".into(),
            lines: vec![
                l("20:01:52", "Nuxt 3.15 with Nitro", false),
                l("20:01:53", "  ➜ Local:    http://localhost:3000/", false),
                l("20:09:14", "[vite] hmr update /src/components/FundTable.vue", false),
                l("20:10:02", "WARN  [Vue warn]: Extraneous non-props attributes (class)", true),
                l("20:13:58", "GET /api/funds?deadline=30d  200  41ms", false),
                l("20:14:06", "GET /api/funds?deadline=7d   200  38ms", false),
            ],
            scroll: 0,
            following: true,
            running: true,
            search: None,
            attach: None,
        }),
        confirm_kill: false,
    }
}

fn render(w: u16, h: u16, v: &BgView) -> Buffer {
    let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
    bg_screen(&mut buf, Rect::new(0, 0, w, h), v);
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
        "PROCESSES CLAUDE STARTED",
        "this session",
        "● npm run dev",
        "running",
        "main · 20:01",
        "12:41 · :3000",
        "● npx vitest --watch",
        "write-tests agent · 20:11",
        "✗ npx prisma migrate dev",
        "exit 1",
        "✓ npm install",
        "Shown the moment Claude runs a command in the background.",
        "NPM RUN DEV · OUTPUT",
        "pid 18244 · 12:41 · port 3000",
        "20:01:52",
        "Nuxt 3.15 with Nitro",
        "f follow on",
        "a attach & type",
        "s send output to Claude",
        "c copy",
        "k  kill",
    ] {
        assert!(t.contains(s), "missing {s:?}\n{t}");
    }
    assert!(!t.contains("{{"));
    // Selected item: LINE fill and an accent edge.
    let (x, y) = find(&buf, "npm run dev").unwrap();
    assert_eq!(buf[(x, y)].bg, LINE);
    assert_eq!(buf[(0, y)].symbol(), "▌");
    assert_eq!(buf[(0, y)].fg, ACCENT);
    // Colors of the other icons.
    let (fx, fy) = find(&buf, "✗").unwrap();
    assert_eq!(buf[(fx, fy)].fg, DANGER);
    let (ox, oy) = find(&buf, "✓").unwrap();
    assert_eq!(buf[(ox, oy)].fg, MUTED);
    // Stderr line is WARN, timestamps MUTED, output box BG_BAR with a LINE border.
    let (wx, wy) = find(&buf, "WARN  [Vue").unwrap();
    assert_eq!(buf[(wx, wy)].fg, WARN);
    let (tx, ty) = find(&buf, "20:01:52").unwrap();
    assert_eq!(buf[(tx, ty)].fg, MUTED);
    assert_eq!(buf[(tx, ty)].bg, BG_BAR);
    // Following cursor under the last line.
    let (cx, cy) = find(&buf, "▌").map(|_| find_cursor(&buf)).unwrap();
    assert_eq!(buf[(cx, cy)].fg, ACCENT);
    // Kill button is DANGER.
    let (kx, ky) = find(&buf, "k  kill").unwrap();
    assert_eq!(buf[(kx, ky)].fg, DANGER);
    assert_eq!(buf[(kx - 2, ky)].fg, DANGER);
    // Left list is ~66 columns, border on column 66.
    assert_eq!(buf[(66, 20)].symbol(), "│");
}

/// The output cursor: the `▌` right of the timestamp column, not the selection edge.
fn find_cursor(buf: &Buffer) -> (u16, u16) {
    for y in 0..buf.area.height {
        for x in 70..buf.area.width {
            if buf[(x, y)].symbol() == "▌" {
                return (x, y);
            }
        }
    }
    panic!("no cursor");
}

#[test]
fn follow_shows_the_tail_and_scroll_the_head() {
    let _g = lock();
    let mut v = sample();
    {
        let o = v.output.as_mut().unwrap();
        o.lines = (0..100).map(|i| (format!("20:00:{:02}", i % 60), format!("line {i}"), false)).collect();
    }
    let t = text(&render(184, 20, &v));
    assert!(t.contains("line 99") && !t.contains("line 0 "));
    {
        let o = v.output.as_mut().unwrap();
        o.following = false;
        o.scroll = 10;
    }
    let buf = render(184, 20, &v);
    let t = text(&buf);
    assert!(t.contains("line 10") && !t.contains("line 99"));
    assert!(t.contains("f follow off"));
    // Not following: no cursor in the output.
    assert!((0..20).all(|y| (70..184).all(|x| buf[(x, y)].symbol() != "▌")));
}

#[test]
fn search_highlights_matches() {
    let _g = lock();
    let mut v = sample();
    v.output.as_mut().unwrap().search = Some("hmr".into());
    let buf = render(184, 43, &v);
    let (x, y) = find(&buf, "hmr update").unwrap();
    assert_eq!(buf[(x, y)].bg, SELECT);
    assert_eq!(buf[(x + 2, y)].bg, SELECT);
    assert_eq!(buf[(x + 3, y)].bg, BG_BAR);
    assert!(text(&buf).contains("/ hmr"));
}

#[test]
fn attach_line_above_buttons() {
    let _g = lock();
    let mut v = sample();
    v.output.as_mut().unwrap().attach = Some("rs".into());
    let buf = render(184, 43, &v);
    let (ax, ay) = find(&buf, "› rs").unwrap();
    let (_, by) = find(&buf, "f follow on").unwrap();
    assert!(ay < by);
    assert!(ax > 66);
}

#[test]
fn confirm_kill_replaces_buttons() {
    let _g = lock();
    let mut v = sample();
    v.confirm_kill = true;
    let buf = render(184, 43, &v);
    let t = text(&buf);
    assert!(t.contains("kill npm run dev? y yes · n no"));
    assert!(!t.contains("attach & type"));
    let (x, y) = find(&buf, "kill npm").unwrap();
    assert_eq!(buf[(x, y)].fg, DANGER);
}

#[test]
fn finished_process_has_no_attach_or_kill() {
    let _g = lock();
    let mut v = sample();
    {
        let o = v.output.as_mut().unwrap();
        o.running = false;
    }
    let t = text(&render(184, 43, &v));
    assert!(!t.contains("attach") && !t.contains("kill"));
    assert!(t.contains("copy"));
}

#[test]
fn empty_state() {
    let _g = lock();
    let v = BgView::default();
    let t = text(&render(184, 43, &v));
    assert!(t.contains("No background processes yet."));
    assert!(t.contains("PROCESSES CLAUDE STARTED"));
    assert!(t.contains("Nothing runs hidden."));
}

#[test]
fn narrow_100_and_short_20() {
    let _g = lock();
    for (w, h) in [(100, 43), (184, 20), (100, 20)] {
        let buf = render(w, h, &sample());
        let t = text(&buf);
        assert!(t.contains("● npm run dev"), "{w}x{h}\n{t}");
        assert!(t.contains("OUTPUT"), "{w}x{h}");
        for y in 0..h {
            assert_eq!(row(&buf, y).chars().count(), w as usize);
        }
    }
    // Narrow: buttons fall back to a single text row but all of them stay reachable.
    let t = text(&render(100, 43, &sample()));
    assert!(t.contains("f follow on"));
}

#[test]
fn no_panics_at_any_size() {
    let _g = lock();
    let mut variants = vec![sample(), BgView::default()];
    let mut busy = sample();
    {
        let o = busy.output.as_mut().unwrap();
        o.search = Some("é".into());
        o.attach = Some("x".repeat(300));
        o.lines.push(("20:14:09".into(), "日本語のテキスト ✔ done".repeat(20), true));
    }
    variants.push(busy.clone());
    busy.confirm_kill = true;
    variants.push(busy);
    for v in &variants {
        for w in [0u16, 1, 3, 10, 24, 40, 60, 99, 100, 129, 130, 184, 240] {
            for h in [0u16, 1, 2, 3, 6, 10, 14, 20, 43] {
                render(w, h, v);
                let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
                peek_overlay(&mut buf, Rect::new(0, 0, w, h), v);
            }
        }
    }
}

#[test]
fn peek_overlay_box() {
    let _g = lock();
    let mut buf = Buffer::empty(Rect::new(0, 0, 184, 43));
    peek_overlay(&mut buf, Rect::new(0, 0, 184, 43), &sample());
    let t = text(&buf);
    assert!(t.contains("BACKGROUND"));
    assert!(t.contains("alt+` to close"));
    assert!(t.contains("● npm run dev"));
    assert!(t.contains("✗ npx prisma migrate dev"));
    assert!(t.contains("GET /api/funds?deadline=7d"));
    let (x, y) = find(&buf, "BACKGROUND").unwrap();
    assert_eq!(buf[(x - 2, y)].fg, ACCENT, "accent border");
    // ~70% x 60% and centered.
    let (bx, by) = find(&buf, "BACKGROUND").unwrap();
    assert!(bx > 20 && bx < 40);
    assert!(by >= 8 && by <= 10, "{by}");
    // Outside the box is untouched.
    assert_eq!(buf[(0, 0)].symbol(), " ");
    // Empty peek.
    let mut buf = Buffer::empty(Rect::new(0, 0, 120, 30));
    peek_overlay(&mut buf, Rect::new(0, 0, 120, 30), &BgView::default());
    assert!(text(&buf).contains("No background processes yet."));
}

#[test]
fn ascii_fallback_has_no_special_glyphs() {
    let _g = lock();
    glyphs::set_ascii(true);
    let t = text(&render(184, 43, &sample()));
    let mut p = Buffer::empty(Rect::new(0, 0, 184, 43));
    peek_overlay(&mut p, Rect::new(0, 0, 184, 43), &sample());
    let pt = text(&p);
    let hints = bg_hints();
    glyphs::set_ascii(false);
    for c in "┌┐└┘─│●✓✗◆▌■›".chars() {
        assert!(!t.contains(c), "found {c:?}\n{t}");
        assert!(!pt.contains(c), "peek: found {c:?}\n{pt}");
    }
    assert_eq!(hints[0].0, "up/dn");
}

#[test]
fn hints() {
    let _g = lock();
    let h = bg_hints();
    assert_eq!(h.len(), 4);
    assert_eq!(h[0], ("↑↓", "pick"));
    assert_eq!(h[2], ("alt+`", "peek from any tab"));
}
