use std::sync::MutexGuard;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::side::clock;
use super::*;
use crate::ui::ASCII_LOCK;

fn lock() -> MutexGuard<'static, ()> {
    let g = ASCII_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    glyphs::set_ascii(false);
    g
}

fn rows(group: &str, items: &[(&str, &str)]) -> GroupView {
    GroupView {
        name: group.into(),
        items: items.iter().map(|(n, s)| GameRow { name: (*n).into(), save: (*s).into() }).collect(),
    }
}

fn sample() -> FunView {
    let spark = [2u8, 4, 6, 5, 3, 1, 2, 5, 6, 4, 2, 1, 3, 5, 4, 2, 1, 2, 4, 5, 3, 1];
    FunView {
        groups: vec![
            rows(
                "ARCADE",
                &[
                    ("Territory", "◐ 38%"),
                    ("Blocks", "best 41.2k"),
                    ("Snake", ""),
                    ("2048", "◐ 1024"),
                    ("Space shooter", ""),
                    ("Asteroids", "best 9.8k"),
                    ("Sokoban", "◐ lvl 7"),
                    ("Typing race", "84 wpm"),
                    ("Light cycles", ""),
                ],
            ),
            rows(
                "BOARD",
                &[
                    ("Ludo", "◐ playing"),
                    ("Property tycoon", "◐ round 14"),
                    ("Chess", "◐ move 22"),
                    ("Checkers", ""),
                    ("Connect Four", "9 W"),
                    ("Reversi", ""),
                    ("Snakes & Ladders", ""),
                    ("Sea Battle", "◐ 6 hits"),
                    ("Gomoku", ""),
                    ("Mancala", ""),
                    ("Go 9×9", ""),
                    ("Codebreaker", ""),
                ],
            ),
            rows("PUZZLE", &[("Nonograms", "◐ 12 / 50")]),
        ],
        selected: 9,
        name: "Ludo".into(),
        mode: "you vs 3 bots".into(),
        level: "normal".into(),
        autosaved: Some("move 41".into()),
        paused: false,
        confirm_new: false,
        started: "Tue 22:10".into(),
        played: "38 min".into(),
        facts: vec![Fact {
            key: "home".into(),
            value: vec![
                ("1".into(), ACCENT),
                (" · ".into(), TEXT),
                ("0".into(), WARN),
                (" · ".into(), TEXT),
                ("2".into(), DANGER),
                (" · ".into(), TEXT),
                ("0".into(), INFO),
            ],
        }],
        record: "7 W · 5 L".into(),
        game_hints: vec![("space".into(), "roll".into()), ("1-4".into(), "token".into())],
        music: MusicBoxView {
            app_label: "spotify".into(),
            levels: spark.to_vec(),
            title: "Night Drive".into(),
            subtitle: "via Windows media controls".into(),
            position: Some((84_000, 232_000)),
            playing: true,
            switch_hint: "switch to local folder · D:\\Music".into(),
            empty_text: None,
        },
    }
}

fn render(w: u16, h: u16, v: &FunView) -> (Buffer, Rect) {
    let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
    let board = fun_screen(&mut buf, Rect::new(0, 0, w, h), v);
    (buf, board)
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

fn fg_at(buf: &Buffer, needle: &str) -> Color {
    let (x, y) = find(buf, needle).unwrap_or_else(|| panic!("{needle} not found"));
    buf[(x, y)].fg
}

#[test]
fn design_sample_at_184x43() {
    let _g = lock();
    let (buf, board) = render(184, 43, &sample());
    let t = text(&buf);
    for s in [
        "GAMES",
        "22 · ◐ saved",
        "ARCADE",
        "BOARD",
        "PUZZLE",
        "◐ move 22",
        "best 41.2k",
        "Property tycoon",
        "LUDO · YOU VS 3 BOTS",
        "bots: normal · autosaved move 41",
        "THIS GAME",
        "started",
        "Tue 22:10",
        "38 min",
        "7 W · 5 L",
        "new game (replaces save)",
        "bot level: normal",
        "MUSIC",
        "spotify",
        "▃▅▇▆▄▂▃▆▇▅▃▂▄▆▅▃▂▃▅▆▄▂",
        "Night Drive",
        "via Windows media controls",
        "1:24",
        "3:52",
        "⏮  ⏸  ⏭",
        "switch to local folder · D:\\Music",
    ] {
        assert!(t.contains(s), "missing {s:?}");
    }
    // Board: inside the centre column, below the header, clear of both side columns.
    assert_eq!(board, Rect::new(39, 3, 102, 39));

    // Colours: selected row, accent header, muted save text, spark, two-colour bar.
    let (x, y) = find(&buf, "Ludo").unwrap();
    assert_eq!(buf[(x, y)].bg, SELECT);
    assert_eq!(buf[(x, y)].fg, TEXT);
    assert_eq!(buf[(0, y)].symbol(), "▌");
    assert_eq!(buf[(0, y)].fg, ACCENT);
    assert_eq!(fg_at(&buf, "◐ playing"), ACCENT);
    let (cx, cy) = find(&buf, "Chess").unwrap();
    assert_eq!(buf[(cx, cy)].bg, BG_PANE);
    assert_eq!(buf[(cx, cy)].fg, TEXT_2);
    assert_eq!(fg_at(&buf, "◐ move 22"), MUTED);
    assert_eq!(fg_at(&buf, "LUDO"), ACCENT);
    assert_eq!(fg_at(&buf, "bots: normal"), MUTED);
    assert_eq!(fg_at(&buf, "▃▅▇"), ACCENT);
    let (bx, by) = find(&buf, "━").unwrap();
    let (r0, r1) = (bx..bx + 37, by);
    let filled = r0.clone().filter(|x| buf[(*x, r1)].symbol() == "━" && buf[(*x, r1)].fg == ACCENT).count();
    let track = r0.filter(|x| buf[(*x, r1)].symbol() == "━" && buf[(*x, r1)].fg == SELECT).count();
    assert_eq!(filled, 13); // 84 / 232 of 37 cells
    assert_eq!(track, 24);
    assert_eq!(fg_at(&buf, "1:24"), MUTED);
    assert_eq!(fg_at(&buf, "⏮"), TEXT);
    // Fact colours.
    let (hx, hy) = find(&buf, "home").unwrap();
    let vx = (hx..buf.area.width).find(|x| buf[(*x, hy)].symbol() == "1").unwrap();
    assert_eq!(buf[(vx, hy)].fg, ACCENT);
    assert_eq!(buf[(vx + 4, hy)].fg, WARN);
    // Buttons: bordered in SELECT with an accent key.
    let (nx, ny) = find(&buf, "new game (replaces save)").unwrap();
    assert_eq!(buf[(nx, ny)].fg, TEXT);
    assert_eq!(buf[(nx - 3, ny)].symbol(), "n");
    assert_eq!(buf[(nx - 3, ny)].fg, ACCENT);
    assert_eq!(buf[(nx - 5, ny)].symbol(), "│");
    assert_eq!(buf[(nx - 5, ny)].fg, SELECT);
    // The three columns are split by LINE borders.
    assert_eq!(buf[(37, 10)].symbol(), "│");
    assert_eq!(buf[(37, 10)].fg, LINE);
    assert_eq!(buf[(142, 10)].symbol(), "│");
}

#[test]
fn hints_and_header_note() {
    let _g = lock();
    let mut v = sample();
    let h = fun_hints(&v);
    assert_eq!(
        h,
        vec![("space", "roll"), ("1-4", "token"), ("↑↓", "games"), ("p", "pause"), ("esc", "back to work")]
    );
    assert_eq!(fun_header_right(&v), "♪ Night Drive · saves in ~/.nook/games/");
    v.music.empty_text = Some("nothing playing".into());
    assert_eq!(fun_header_right(&v), "saves in ~/.nook/games/");
    v.confirm_new = true;
    assert_eq!(fun_hints(&v), vec![("y", "confirm new game"), ("esc", "cancel")]);
    glyphs::set_ascii(true);
    v.confirm_new = false;
    assert!(fun_hints(&v).contains(&("up/down", "games")));
    glyphs::set_ascii(false);
}

#[test]
fn empty_and_no_music_state() {
    let _g = lock();
    let mut v = sample();
    v.music = MusicBoxView {
        app_label: "local folder".into(),
        subtitle: "D:\\Music".into(),
        switch_hint: "switch to Windows media · spotify".into(),
        empty_text: Some("nothing playing".into()),
        ..Default::default()
    };
    v.started.clear();
    v.autosaved = None;
    v.facts.clear();
    v.groups[1].items[0].save.clear();
    let (buf, _) = render(184, 43, &v);
    let t = text(&buf);
    assert!(t.contains("nothing playing"));
    assert!(t.contains("local folder"));
    assert!(!t.contains("⏮") && !t.contains('━'));
    assert!(t.contains("bots: normal") && !t.contains("autosaved"));
    assert_eq!(fg_at(&buf, "nothing playing"), MUTED);
    // Empty save text shows a dash, started shows a dash.
    let (x, y) = find(&buf, "Ludo").unwrap();
    assert_eq!(buf[(34, y)].symbol(), "–");
    assert_eq!(buf[(x, y)].bg, SELECT);
    let (sx, sy) = find(&buf, "started").unwrap();
    assert_eq!(buf[(sx + 18, sy)].symbol(), "–");
    // An empty view draws too.
    let (buf, _) = render(184, 43, &FunView::default());
    assert!(text(&buf).contains("GAMES"));
}

#[test]
fn confirm_new_prompt_in_the_board_header() {
    let _g = lock();
    let mut v = sample();
    v.confirm_new = true;
    let (buf, _) = render(184, 43, &v);
    let t = text(&buf);
    assert!(t.contains("new game replaces the save · y to confirm"));
    assert!(!t.contains("bots: normal · autosaved"));
    assert_eq!(fg_at(&buf, "new game replaces"), WARN);
    assert!(t.contains("LUDO · YOU VS 3 BOTS"));
    // Paused shows instead of the bots text.
    v.confirm_new = false;
    v.paused = true;
    let (buf, _) = render(184, 43, &v);
    let t = text(&buf);
    assert!(t.contains("paused") && !t.contains("bots: normal"));
}

#[test]
fn narrow_widths_hide_the_side_and_shrink_the_list() {
    let _g = lock();
    let v = sample();
    // 130: three columns with the narrower side.
    let (buf, board) = render(130, 40, &v);
    assert!(text(&buf).contains("THIS GAME") && text(&buf).contains("MUSIC"));
    assert!(board.right() <= 130 - 34);
    // 110: no right column; the music title moves to the board header.
    let (buf, board) = render(110, 40, &v);
    let t = text(&buf);
    assert!(!t.contains("THIS GAME") && !t.contains("MUSIC"));
    assert!(t.contains("♪ Night Drive · bots: normal · autosaved move 41"));
    assert_eq!(board.x, 33);
    assert_eq!(board.right(), 109);
    // 100 keeps the 32-wide list; 80 shrinks it to 24 and truncates names.
    let (buf, _) = render(100, 30, &v);
    assert_eq!(buf[(31, 10)].symbol(), "│");
    let (buf, board) = render(80, 30, &v);
    assert_eq!(buf[(23, 10)].symbol(), "│");
    assert!(text(&buf).contains("LUDO · YOU VS 3 BOTS"));
    assert_eq!(board.x, 25);
    assert!(text(&buf).contains("Proper"));
    // Below 60 the list goes too, the board still gets the whole width.
    let (_, board) = render(50, 20, &v);
    assert_eq!(board, Rect::new(1, 3, 48, 16));
}

#[test]
fn list_scrolls_to_keep_the_selection_visible() {
    let _g = lock();
    let mut v = sample();
    v.selected = 21; // Nonograms, the very last
    let (buf, _) = render(120, 12, &v);
    let t = text(&buf);
    assert!(t.contains("Nonograms"));
    let (x, y) = find(&buf, "Nonograms").unwrap();
    assert_eq!(buf[(x, y)].bg, SELECT);
    // First item of a group brings its heading along.
    v.selected = 9;
    let (buf, _) = render(120, 8, &v);
    assert!(text(&buf).contains("BOARD") && text(&buf).contains("Ludo"));
    // Out-of-range selection does not panic.
    v.selected = 999;
    let _ = render(120, 12, &v);
}

#[test]
fn short_heights_drop_the_music_then_the_buttons() {
    let _g = lock();
    let v = sample();
    let (buf, _) = render(184, 25, &v);
    let t = text(&buf);
    assert!(t.contains("MUSIC") && t.contains("new game (replaces save)"));
    let (buf, _) = render(184, 19, &v);
    let t = text(&buf);
    assert!(!t.contains("MUSIC") && t.contains("new game (replaces save)"));
    let (buf, _) = render(184, 9, &v);
    assert!(text(&buf).contains("THIS GAME"));
}

#[test]
fn ascii_fallback() {
    let _g = lock();
    glyphs::set_ascii(true);
    let (buf, _) = render(184, 43, &sample());
    glyphs::set_ascii(false);
    let t = text(&buf);
    assert!(t.contains("22 · o saved"));
    assert!(t.contains("|<  ||  >|"));
    assert!(t.contains("---------"));
    assert!(!t.contains('━') && !t.contains('▌') && !t.contains("⏮") && !t.contains('│') && !t.contains('┌'));
    // Spark levels map to the ASCII ramp.
    assert!(t.contains("-+#*=.-*#+-.=*+-.-+*=."));
}

#[test]
fn clock_format() {
    assert_eq!(clock(0), "0:00");
    assert_eq!(clock(84_000), "1:24");
    assert_eq!(clock(232_000), "3:52");
    assert_eq!(clock(3_723_000), "1:02:03");
}

#[test]
fn progress_edge_cases_never_panic() {
    let _g = lock();
    let mut v = sample();
    for pos in [None, Some((0, 0)), Some((5, 0)), Some((9_000_000, 1000)), Some((u64::MAX, u64::MAX))] {
        v.music.position = pos;
        v.music.playing = false;
        let _ = render(184, 43, &v);
    }
    v.music.levels = vec![200; 500];
    v.music.title = "x".repeat(300);
    let _ = render(184, 43, &v);
}

#[test]
fn zero_and_tiny_sizes_never_panic() {
    let _g = lock();
    let v = sample();
    for w in (0..=200).step_by(1) {
        for h in [0u16, 1, 2, 3, 4, 5, 8, 12, 20, 43] {
            let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
            let board = fun_screen(&mut buf, Rect::new(0, 0, w, h), &v);
            assert!(board.right() <= w && board.bottom() <= h, "{w}x{h}: {board:?}");
        }
    }
    // An area bigger than the buffer, and offset.
    let mut buf = Buffer::empty(Rect::new(0, 0, 40, 10));
    let _ = fun_screen(&mut buf, Rect::new(5, 2, 200, 50), &v);
    let (_, board) = render(0, 0, &v);
    assert_eq!(board, Rect::default());
}
