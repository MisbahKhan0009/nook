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

fn repo(name: &str, desc: &str, lang: &str, private: bool, upd: &str, sel: bool, local: bool) -> RepoRow {
    RepoRow {
        name: name.into(),
        desc: desc.into(),
        lang: lang.into(),
        private,
        updated: upd.into(),
        local,
        selected: sel,
    }
}

fn sample() -> ReposView {
    ReposView {
        owners: vec![
            ("MisbahKhan0009".into(), 64, true),
            ("  BigMatrixLab".into(), 18, false),
            ("work-account".into(), 9, false),
        ],
        search: String::new(),
        count_text: "64 · recently updated first".into(),
        rows: vec![
            repo("Fund-Hub", "funding tracker", "Vue", true, "2 days ago", true, false),
            repo("fund-hub-scraper", "grant site scrapers", "Python", true, "Nov 20", false, false),
            repo("nook", "terminal workspace for Claude Code", "Rust", false, "just now", false, true),
            repo("akkhor", "ebook engine", "Rust", true, "yesterday", false, true),
            repo("Relayless", "direct file transfer", "Rust", true, "Nov 30", false, true),
            repo("Video-Downloader", "desktop + android downloader", "TypeScript", true, "Nov 13", false, false),
            repo("portfolio-website", "personal site", "Vue", false, "Nov 8", false, true),
            repo("launcher", "android launcher", "Dart", true, "Oct 26", false, false),
            repo("medkeys", "research code", "Python", true, "today", false, false),
        ],
        focus: ReposFocus::Form,
        selected: Some(SelectedView {
            full_name: "MisbahKhan0009/Fund-Hub".into(),
            branch: "main".into(),
            clone_to: "D:\\projects\\Fund-Hub".into(),
            status: ("not cloned yet".into(), Tone::Accent),
            action_label: "clone and open in nook".into(),
        }),
        form: FormView {
            owner: "MisbahKhan0009".into(),
            name: "nook-themes".into(),
            about: String::new(),
            private: true,
            readme: true,
            gitignore: Some("Rust".into()),
            license: None,
            field: FIELD_NAME,
            error: None,
            note: "Creates it on GitHub, clones to D:\\projects\\nook-themes and starts Claude Code there.".into(),
        },
        progress: None,
        loading: false,
        error: None,
    }
}

fn render(w: u16, h: u16, v: &ReposView) -> Buffer {
    let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
    repos_screen(&mut buf, Rect::new(0, 0, w, h), v);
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
        "OWNERS",
        "MisbahKhan0009",
        "BigMatrixLab",
        "work-account",
        "a add account · r refresh",
        "› search your repos",
        "64 · recently updated first",
        "REPOSITORY",
        "LANG",
        "VISIBILITY",
        "UPDATED",
        "Fund-Hub  funding tracker",
        "grant site scrapers",
        "✓ nook",
        "TypeScript",
        "just now",
        "SELECTED",
        "enter",
        "MisbahKhan0009/Fund-Hub",
        "clone to",
        "D:\\projects\\Fund-Hub",
        "not cloned yet",
        "enter  clone and open in nook",
        "NEW REPOSITORY",
        "^N",
        "owner",
        "MisbahKhan0009 ▾",
        "nook-themes▌",
        "optional description",
        "● private   ○ public",
        "✓ README  ✓ .gitignore: Rust",
        "none ▾",
        "^enter  create, clone and open",
        "Creates it on GitHub, clones to",
    ] {
        assert!(t.contains(s), "missing {s:?}\n{t}");
    }
    assert!(!t.contains("{{"));
    // Column geometry: owners 33, right panel 48, borders in LINE.
    assert_eq!(buf[(32, 20)].symbol(), "│");
    assert_eq!(buf[(184 - 48, 20)].symbol(), "│");
    // Selected owner: LINE fill + accent edge, TEXT name, TEXT_2 count.
    let (ox, oy) = find(&buf, "MisbahKhan0009").unwrap();
    assert_eq!(buf[(ox, oy)].bg, LINE);
    assert_eq!(buf[(0, oy)].symbol(), "▌");
    assert_eq!(buf[(0, oy)].fg, ACCENT);
    assert_eq!(buf[(ox, oy)].fg, TEXT);
    let (bx, by) = find(&buf, "BigMatrixLab").unwrap();
    assert_eq!(buf[(bx, by)].fg, TEXT_2);
    assert_eq!(buf[(bx, by)].bg, BG_PANE);
    // Selected repo row: LINE fill, desc TEXT_2; private is WARN; public MUTED.
    let (rx, ry) = find(&buf, "Fund-Hub  funding").unwrap();
    assert_eq!(buf[(rx, ry)].bg, LINE);
    assert_eq!(buf[(33, ry)].symbol(), "▌");
    assert_eq!(buf[(rx + 10, ry)].fg, TEXT_2);
    let (px, py) = find(&buf, "private").unwrap();
    assert_eq!(buf[(px, py)].fg, WARN);
    let (nx, ny) = find(&buf, "✓ nook").unwrap();
    assert_eq!(buf[(nx, ny)].fg, ACCENT);
    assert_eq!(buf[(nx + 2, ny)].fg, TEXT);
    let (ux, uy) = find(&buf, "public").unwrap();
    assert_eq!(buf[(ux, uy)].fg, MUTED);
    // Search box: SELECT border, BG_BAR, accent chevron.
    let (sx, sy) = find(&buf, "› search").unwrap();
    assert_eq!(buf[(sx, sy)].fg, ACCENT);
    assert_eq!(buf[(sx - 2, sy)].fg, SELECT);
    assert_eq!(buf[(sx + 2, sy)].fg, MUTED);
    assert_eq!(buf[(sx + 2, sy)].bg, BG_BAR);
    // Action button: BG_BAR text on ACCENT, bold.
    let (ax, ay) = find(&buf, "enter  clone and open").unwrap();
    assert_eq!(buf[(ax, ay)].bg, ACCENT);
    assert_eq!(buf[(ax, ay)].fg, BG_BAR);
    // Status in ACCENT.
    let (tx, ty) = find(&buf, "not cloned yet").unwrap();
    assert_eq!(buf[(tx, ty)].fg, ACCENT);
    // Focused name field: accent border and cursor; others SELECT.
    let (fx, fy) = find(&buf, "nook-themes").unwrap();
    assert_eq!(buf[(fx - 2, fy)].fg, ACCENT);
    assert_eq!(buf[(fx + 11, fy)].fg, ACCENT);
    let (ox2, oy2) = find(&buf, "MisbahKhan0009 ▾").unwrap();
    assert_eq!(buf[(ox2 - 2, oy2)].fg, SELECT);
    // Visibility: private is the accent dot.
    let (vx, vy) = find(&buf, "● private").unwrap();
    assert_eq!(buf[(vx, vy)].fg, ACCENT);
    assert_eq!(buf[(vx + 12, vy)].fg, MUTED);
    // Create button is a bordered box with an accent key.
    let (cx, cy) = find(&buf, "^enter").unwrap();
    assert_eq!(buf[(cx, cy)].fg, ACCENT);
    assert_eq!(buf[(cx - 2, cy)].fg, SELECT);
    // Note is MUTED.
    let (mx, my) = find(&buf, "Creates it").unwrap();
    assert_eq!(buf[(mx, my)].fg, MUTED);
}

#[test]
fn hints_and_note_match_the_design() {
    let _g = lock();
    assert_eq!(
        repos_hints(),
        vec![("↑↓", "pick"), ("tab", "owner"), ("enter", "clone & open"), ("^N", "new repo"), ("esc", "back")]
    );
    assert_eq!(RIGHT_NOTE, "✓ = already on this PC, enter opens it");
}

#[test]
fn focus_marks_the_active_column() {
    let _g = lock();
    let mut v = sample();
    v.focus = ReposFocus::Owners;
    let buf = render(184, 43, &v);
    let (x, y) = find(&buf, "OWNERS").unwrap();
    assert_eq!(buf[(x, y)].fg, ACCENT);
    // The form shows no focused field when the focus is elsewhere.
    let (fx, fy) = find(&buf, "nook-themes").unwrap();
    assert_eq!(buf[(fx - 2, fy)].fg, SELECT);
    assert!(!text(&buf).contains("nook-themes▌"));
    v.focus = ReposFocus::List;
    let buf = render(184, 43, &v);
    let (x, y) = find(&buf, "OWNERS").unwrap();
    assert_eq!(buf[(x, y)].fg, MUTED);
}

#[test]
fn open_label_for_a_local_repo() {
    let _g = lock();
    let mut v = sample();
    v.selected = Some(SelectedView {
        full_name: "MisbahKhan0009/nook".into(),
        branch: "main".into(),
        clone_to: "D:\\projects\\nook".into(),
        status: ("on this PC".into(), Tone::Accent),
        action_label: "open in nook".into(),
    });
    let t = text(&render(184, 43, &v));
    assert!(t.contains("enter  open in nook") && t.contains("on this PC") && !t.contains("clone and open in nook"));
}

#[test]
fn empty_states() {
    let _g = lock();
    let v = ReposView { loading: true, ..Default::default() };
    let t = text(&render(184, 43, &v));
    assert!(t.contains("No accounts connected.") && t.contains("loading repos…"));
    assert!(t.contains("Nothing selected.") && t.contains("search your repos"));
    let t = text(&render(184, 43, &ReposView::default()));
    assert!(t.contains("No repos for this owner."));
    assert!(!t.contains("SELECTED\n") || !t.contains("enter  "));
}

#[test]
fn error_progress_and_form_error() {
    let _g = lock();
    let mut v = sample();
    v.error = Some("gh: could not list repos".into());
    v.progress = Some("cloning Fund-Hub… 42%".into());
    v.form.error = Some("name already exists on this account".into());
    let buf = render(184, 43, &v);
    let (x, y) = find(&buf, "gh: could not list repos").unwrap();
    assert_eq!(buf[(x, y)].fg, DANGER);
    assert_eq!(y, 42);
    let (px, py) = find(&buf, "cloning Fund-Hub… 42%").unwrap();
    assert_eq!(buf[(px, py)].fg, ACCENT);
    assert!(py >= 40);
    let (ex, ey) = find(&buf, "name already exists").unwrap();
    assert_eq!(buf[(ex, ey)].fg, DANGER);
    assert!(text(&buf).contains("Creates it on GitHub"));
    // Refresh in progress with rows shown.
    let mut v = sample();
    v.loading = true;
    assert!(text(&render(184, 43, &v)).contains("refreshing…"));
}

#[test]
fn typed_search_shows_a_cursor() {
    let _g = lock();
    let mut v = sample();
    v.search = "fund".into();
    let t = text(&render(184, 43, &v));
    assert!(t.contains("› fund▌") && !t.contains("search your repos"));
}

#[test]
fn medium_and_narrow_widths_drop_columns() {
    let _g = lock();
    let t = text(&render(120, 43, &sample()));
    assert!(t.contains("OWNERS") && t.contains("SELECTED") && t.contains("REPOSITORY"));
    let t = text(&render(100, 43, &sample()));
    assert!(t.contains("OWNERS") && t.contains("NEW REPOSITORY"));
    assert!(t.contains("UPDATED") && !t.contains("TypeScript"));
    let t = text(&render(80, 43, &sample()));
    assert!(t.contains("REPOSITORY") && t.contains("Fund-Hub") && !t.contains("OWNERS"));
}

#[test]
fn compact_form_when_short() {
    let _g = lock();
    let buf = render(184, 30, &sample());
    let t = text(&buf);
    for s in ["MisbahKhan0009 ▾", "nook-themes▌", "● private", "none ▾", "^enter  create, clone and open"] {
        assert!(t.contains(s), "missing {s:?}\n{t}");
    }
    // Inputs are single-row BG_BAR fields here.
    let (x, y) = find(&buf, "nook-themes").unwrap();
    assert_eq!(buf[(x, y)].bg, BG_BAR);
}

#[test]
fn selection_stays_visible_in_long_lists() {
    let _g = lock();
    let mut v = sample();
    v.rows = (0..80).map(|i| repo(&format!("repo-{i}"), "d", "Rust", false, "now", i == 60, false)).collect();
    let buf = render(184, 20, &v);
    assert!(text(&buf).contains("repo-60"));
}

#[test]
fn never_panics_on_any_size() {
    let _g = lock();
    for w in [0u16, 1, 2, 4, 10, 24, 40, 60, 80, 96, 100, 110, 150, 184] {
        for h in [0u16, 1, 2, 3, 4, 6, 10, 16, 20, 30, 43] {
            render(w, h, &sample());
            render(w, h, &ReposView::default());
            let mut v = sample();
            v.progress = Some("cloning…".into());
            v.error = Some("e".into());
            render(w, h, &v);
        }
    }
}

#[test]
fn ascii_fallback_has_no_unicode_glyphs() {
    let _g = lock();
    glyphs::set_ascii(true);
    let buf = render(184, 43, &sample());
    glyphs::set_ascii(false);
    let t = text(&buf);
    for c in ['●', '○', '✓', '▾', '▌', '›', '│', '─', '┌'] {
        assert!(!t.contains(c), "found {c:?} in ASCII mode\n{t}");
    }
    assert!(t.contains("v nook") && t.contains("> search your repos"));
}
