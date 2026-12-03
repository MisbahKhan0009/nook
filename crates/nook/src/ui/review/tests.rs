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

fn file(path: &str, reviewed: bool, a: u32, r: u32, selected: bool) -> FileView {
    FileView { path: path.into(), reviewed, added: a, removed: r, selected }
}

fn ln(kind: DiffKind, old: Option<u32>, new: Option<u32>, text: &str) -> DiffRow {
    DiffRow::Line { kind, old_no: old, new_no: new, text: text.into() }
}

fn sample() -> ReviewView {
    use DiffKind::*;
    ReviewView {
        files: vec![
            file("src/components/FundTable.vue", false, 18, 3, true),
            file("src/composables/useRouteQuery.ts", true, 41, 0, false),
            file("src/components/DeadlineChip.vue", true, 27, 0, false),
            file("tests/FundTable.spec.ts", false, 22, 1, false),
        ],
        reviewed_count: 2,
        notes: vec![NoteView {
            loc: "FundTable.vue:143".into(),
            text: "move 7 and 30 into a DEADLINES constant".into(),
            sent: false,
        }],
        queued_notes: 1,
        path_title: "src/components/FundTable.vue".into(),
        hunk_pos: Some((1, 2)),
        rows: vec![
            DiffRow::HunkHeader("@@ -138,9 +138,24 @@ script setup".into()),
            ln(Context, Some(138), Some(138), "import { computed } from 'vue'"),
            ln(Del, Some(139), None, "import { useFunds } from '../composables/useFunds'"),
            ln(Add, None, Some(139), "import { useFunds, filterByDeadline } from '../composables/useFunds'"),
            ln(Add, None, Some(140), "import { useRouteQuery } from '../composables/useRouteQuery'"),
            ln(Context, Some(140), Some(141), ""),
            ln(Context, Some(141), Some(142), "const props = defineProps<{ rows: Fund[] }>()"),
            ln(Add, None, Some(143), "const deadline = useRouteQuery('deadline', 'all')"),
            DiffRow::Note { text: "move 7 and 30 into a DEADLINES constant".into(), who: "you · queued".into() },
            ln(Add, None, Some(144), "const options = [{ label: '7 days', days: 7 }]"),
            DiffRow::HunkHeader("@@ -154,4 +169,4 @@ template".into()),
            ln(Context, Some(154), Some(169), "<tbody>"),
            ln(Del, Some(156), None, "<tr v-for=\"f in rows\" :key=\"f.id\">"),
            ln(Add, None, Some(171), "<tr v-for=\"f in visible\" :key=\"f.id\">"),
        ],
        scroll: 0,
        cursor: Some(7),
        split: false,
        commit: CommitView {
            text: "feat(fund-table): filter by deadline and keep it in ?deadline=".into(),
            ..Default::default()
        },
        note_input: None,
        confirm: None,
        ignore_ws: false,
    }
}

fn split_rows() -> Vec<DiffRow> {
    use DiffKind::*;
    let s = |t: &str, k| Some((1u32, k, t.to_string()));
    vec![
        DiffRow::HunkHeader("@@ -1,2 +1,2 @@".into()),
        DiffRow::Split { left: s("same", Context), right: s("same", Context) },
        DiffRow::Split { left: s("old line", Del), right: s("new line", Add) },
        DiffRow::Split { left: None, right: s("only added", Add) },
    ]
}

fn render(w: u16, h: u16, v: &ReviewView) -> Buffer {
    let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
    review_screen(&mut buf, Rect::new(0, 0, w, h), v);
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

fn fg_at(buf: &Buffer, needle: &str) -> ratatui::style::Color {
    let (x, y) = find(buf, needle).unwrap_or_else(|| panic!("{needle:?} not drawn"));
    buf[(x, y)].fg
}

fn bg_at(buf: &Buffer, needle: &str) -> ratatui::style::Color {
    let (x, y) = find(buf, needle).unwrap_or_else(|| panic!("{needle:?} not drawn"));
    buf[(x, y)].bg
}

#[test]
fn design_sample_unified() {
    let _l = lock();
    let buf = render(184, 43, &sample());
    let t = text(&buf);
    for s in [
        "CHANGED FILES", "2 / 4 reviewed", "FundTable.vue", "useRouteQuery.ts", "FundTable.spec.ts", "NOTES TO CLAUDE",
        "FundTable.vue:143", "move 7 and 30 into a DEADLINES constant", "S  send 1 note to Claude",
        "SRC/COMPONENTS/FUNDTABLE.VUE", "hunk 1 of 2", "a approve file", "x revert hunk", "n note", "] next",
        "@@ -138,9 +138,24 @@ script setup", "138 138 ", "you · queued", "COMMIT",
        "author: you · drafted by Claude, edit freely", "^enter commit reviewed files", "P push after commit",
        "feat(fund-table): filter by deadline",
    ] {
        assert!(t.contains(s), "missing {s:?}\n{t}");
    }
    // Colors from the design.
    assert_eq!(fg_at(&buf, "SRC/COMPONENTS"), ACCENT);
    assert_eq!(fg_at(&buf, "hunk 1 of 2"), MUTED);
    assert_eq!(fg_at(&buf, "+ import { useFunds, filter"), ACCENT);
    assert_eq!(bg_at(&buf, "+ import { useFunds, filter"), DIFF_ADD_BG);
    assert_eq!(fg_at(&buf, "- import { useFunds }"), DANGER);
    assert_eq!(fg_at(&buf, "  import { computed }"), TEXT);
    assert_eq!(fg_at(&buf, "138 138"), MUTED);
    assert_eq!(fg_at(&buf, "+18"), ACCENT);
    assert_eq!(fg_at(&buf, "-3"), DANGER);
    assert_eq!(fg_at(&buf, "useRouteQuery.ts"), MUTED);
    assert_eq!(fg_at(&buf, "FundTable.spec.ts"), TEXT);
    assert_eq!(fg_at(&buf, "FundTable.vue:143"), WARN);
    // Selected file: LINE fill with an ACCENT edge.
    let (_, y) = find(&buf, "FundTable.vue").unwrap();
    assert_eq!(buf[(0, y)].symbol(), "▌");
    assert_eq!(buf[(0, y)].fg, ACCENT);
    assert_eq!(buf[(10, y)].bg, LINE);
    // The send button is boxed in ACCENT.
    let (_, by) = find(&buf, "S  send 1 note").unwrap();
    assert_eq!(buf[(2, by)].symbol(), "│");
    assert_eq!(buf[(2, by)].fg, ACCENT);
    // Commit box is SELECT (unfocused); the note row has LINE fill and a WARN edge.
    let (cx, cy) = find(&buf, "COMMIT").unwrap();
    assert_eq!(buf[(cx - 2, cy)].fg, SELECT);
    let (_, ny) = find(&buf, "you · queued").unwrap();
    assert_eq!(bg_at(&buf, "you · queued"), LINE);
    assert!(row(&buf, ny).contains('▌'));
    // The left border column is a vline.
    assert_eq!(buf[(37, 10)].symbol(), "│");
}

#[test]
fn cursor_row_is_marked_and_filled() {
    let _l = lock();
    let buf = render(184, 43, &sample());
    let (x, y) = find(&buf, "+ const deadline").unwrap();
    assert_eq!(bg_at(&buf, "+ const deadline"), SELECT);
    assert_eq!(buf[(38 + 3, y)].symbol(), "▸");
    assert!(x > 40);
    // Other add rows keep the green tint.
    assert_eq!(bg_at(&buf, "+ const options"), DIFF_ADD_BG);
}

#[test]
fn split_mode_draws_two_columns() {
    let _l = lock();
    let mut v = sample();
    v.rows = split_rows();
    v.split = true;
    v.cursor = None;
    let buf = render(184, 43, &v);
    let (lx, y) = find(&buf, "- old line").unwrap();
    let (rx, ry) = find(&buf, "+ new line").unwrap();
    assert_eq!(y, ry);
    assert!(rx > lx + 40, "right column starts well right of the left one");
    assert_eq!(fg_at(&buf, "- old line"), DANGER);
    assert_eq!(bg_at(&buf, "+ new line"), DIFF_ADD_BG);
    assert_eq!(bg_at(&buf, "- old line"), BG_BAR);
    let (ox, oy) = find(&buf, "+ only added").unwrap();
    assert!(ox > 100);
    assert!(!row(&buf, oy)[..ox as usize].contains("old line"));
    // Context shows on both sides.
    assert_eq!(text(&buf).matches("  same").count(), 2);
}

#[test]
fn unified_row_in_split_mode_goes_to_its_side() {
    let _l = lock();
    let mut v = sample();
    v.split = true;
    v.cursor = None;
    let buf = render(184, 43, &v);
    let (dx, _) = find(&buf, "- import { useFunds }").unwrap();
    let (ax, _) = find(&buf, "+ import { useFunds, filter").unwrap();
    assert!(dx < 110 && ax > 110, "del left, add right: {dx} {ax}");
}

#[test]
fn note_input_sits_under_the_cursor_row() {
    let _l = lock();
    let mut v = sample();
    v.cursor = Some(6);
    v.note_input = Some("use a constant".into());
    let buf = render(184, 43, &v);
    let (_, cy) = find(&buf, "const props").unwrap();
    let (_, iy) = find(&buf, "note › use a constant").unwrap();
    assert_eq!(iy, cy + 1);
    assert_eq!(fg_at(&buf, "note › use"), WARN);
    assert_eq!(fg_at(&buf, "use a constant"), TEXT);
}

#[test]
fn confirm_replaces_header_hints() {
    let _l = lock();
    let mut v = sample();
    v.confirm = Some("revert hunk 1? y yes · n no".into());
    let buf = render(184, 43, &v);
    let t = text(&buf);
    assert!(!t.contains("approve file"));
    assert_eq!(fg_at(&buf, "revert hunk 1?"), DANGER);
    assert!(t.contains("SRC/COMPONENTS/FUNDTABLE.VUE"));
    let (x, y) = find(&buf, "revert hunk 1?").unwrap();
    assert_eq!(y, 0);
    assert!(x > 100);
}

#[test]
fn commit_states() {
    let _l = lock();
    // Empty, unfocused: placeholder.
    let mut v = sample();
    v.commit = CommitView::default();
    let buf = render(184, 43, &v);
    assert_eq!(fg_at(&buf, "d ask Claude for a draft"), MUTED);
    // Drafting.
    v.commit.drafting = true;
    let buf = render(184, 43, &v);
    assert_eq!(fg_at(&buf, "drafting…"), MUTED);
    assert!(!text(&buf).contains("d ask Claude"));
    // Focused: ACCENT border and a cursor.
    v.commit = CommitView { text: "fix: x".into(), focused: true, ..Default::default() };
    let buf = render(184, 43, &v);
    let (cx, cy) = find(&buf, "COMMIT").unwrap();
    assert_eq!(buf[(cx - 2, cy)].fg, ACCENT);
    assert!(row(&buf, cy + 1).contains("fix: x▌"));
    // Status ok / error, wrapped to 3 rows with a cut.
    v.commit.status = Some(("committed a1b2c3d".into(), false));
    let buf = render(184, 43, &v);
    assert_eq!(fg_at(&buf, "committed a1b2c3d"), ACCENT);
    v.commit.status = Some(("hook failed: ".to_string() + &"subject too long ".repeat(40), true));
    let buf = render(184, 43, &v);
    assert_eq!(fg_at(&buf, "hook failed:"), DANGER);
    let t = text(&buf);
    assert!(t.contains('…'), "long status is cut with an ellipsis");
    assert!(t.contains("^enter commit reviewed files"), "hints stay with 3 status rows");
}

#[test]
fn empty_state_is_a_muted_line() {
    let _l = lock();
    let buf = render(120, 30, &ReviewView::default());
    assert_eq!(fg_at(&buf, "Nothing to review"), MUTED);
    assert!(text(&buf).contains("Nothing to review: no changes since the last commit."));
    assert!(!text(&buf).contains("CHANGED FILES"));
}

#[test]
fn file_without_diff_rows_says_so() {
    let _l = lock();
    let mut v = sample();
    v.rows.clear();
    v.cursor = None;
    assert!(text(&render(150, 36, &v)).contains("No diff to show for this file."));
}

#[test]
fn narrow_100_cols() {
    let _l = lock();
    let buf = render(100, 36, &sample());
    let t = text(&buf);
    assert!(t.contains("CHANGED FILES") && t.contains("FundTable.vue") && t.contains("COMMIT"));
    assert!(t.contains("import { computed }"));
    assert!((0..36).all(|y| row(&buf, y).chars().count() == 100));
}

#[test]
fn short_20_rows_keeps_diff_and_a_commit_line() {
    let _l = lock();
    let t = text(&render(184, 20, &sample()));
    assert!(t.contains("import { computed }") && t.contains("SRC/COMPONENTS"));
    assert!(t.contains("COMMIT") && t.contains("P push after commit"), "full commit box still fits at 20 rows");
    // At 10 rows the commit box shrinks to one line and the send button to text.
    let t = text(&render(150, 10, &sample()));
    assert!(t.contains("import { computed }"));
    assert!(t.contains("› feat(fund-table)"), "compact commit line");
    assert!(t.contains("S  send 1 note"), "single-line send button");
    assert!(!t.contains("P push after commit") && !t.contains("COMMIT"));
}

#[test]
fn long_file_list_scrolls_to_the_selected_file() {
    let _l = lock();
    let mut v = sample();
    v.files = (0..30).map(|i| file(&format!("src/f{i:02}.rs"), false, 1, 0, i == 25)).collect();
    v.notes.clear();
    v.queued_notes = 0;
    let t = text(&render(150, 24, &v));
    assert!(t.contains("f25.rs"));
    assert!(!t.contains("f00.rs"));
}

#[test]
fn files_cut_off_below_show_a_more_line() {
    let _l = lock();
    let mut v = sample();
    v.files = (0..30).map(|i| file(&format!("f{i:02}.rs"), false, 1, 0, i == 0)).collect();
    assert!(text(&render(150, 24, &v)).contains(" more"));
}

#[test]
fn scroll_skips_rows() {
    let _l = lock();
    let mut v = sample();
    v.scroll = 10;
    v.cursor = None;
    let t = text(&render(184, 43, &v));
    assert!(!t.contains("@@ -138,9"));
    assert!(t.contains("@@ -154,4 +169,4 @@ template"));
}

#[test]
fn long_lines_truncate_with_ellipsis_and_tabs_are_spaces() {
    let _l = lock();
    let mut v = sample();
    v.rows = vec![
        ln(DiffKind::Add, None, Some(1), &format!("a\tb{}", "x".repeat(400))),
        ln(DiffKind::Context, Some(1), Some(2), "ok"),
    ];
    v.cursor = None;
    let t = text(&render(120, 30, &v));
    assert!(t.contains('…'));
    assert!(!t.contains('\t'));
    assert!(t.contains("+ a b"));
}

#[test]
fn sent_notes_are_muted() {
    let _l = lock();
    let mut v = sample();
    v.notes[0].sent = true;
    v.notes[0].text = "extract a constant here".into();
    v.queued_notes = 0;
    let buf = render(184, 43, &v);
    assert_eq!(fg_at(&buf, "FundTable.vue:143"), MUTED);
    assert_eq!(fg_at(&buf, "extract a constant"), MUTED);
    assert!(!text(&buf).contains("send 1 note"));
}

#[test]
fn queued_notes_plural_and_hidden_at_zero() {
    let _l = lock();
    let mut v = sample();
    v.queued_notes = 3;
    assert!(text(&render(184, 43, &v)).contains("S  send 3 notes to Claude"));
    v.queued_notes = 0;
    assert!(!text(&render(184, 43, &v)).contains("send"));
}

#[test]
fn ignore_whitespace_is_flagged_in_the_header() {
    let _l = lock();
    let mut v = sample();
    v.ignore_ws = true;
    let buf = render(184, 43, &v);
    assert_eq!(fg_at(&buf, "whitespace hidden"), WARN);
}

#[test]
fn ascii_fallback_has_no_unicode_glyphs() {
    let _l = lock();
    glyphs::set_ascii(true);
    let mut v = sample();
    v.note_input = Some("n".into());
    v.commit.focused = true;
    let t = text(&render(184, 43, &v));
    glyphs::set_ascii(false);
    // The middle dot and ellipsis come from the design's own text, not from glyphs.
    let bad: Vec<char> = t.chars().filter(|c| !c.is_ascii() && *c != '·' && *c != '…').collect();
    assert!(bad.is_empty(), "non-ascii glyphs: {bad:?}");
    assert!(t.contains("S  send 1 note to Claude"));
}

#[test]
fn hints_and_ascii_variant() {
    let _l = lock();
    let h = review_hints();
    assert_eq!(h[0], ("↑↓", "file"));
    assert_eq!(h[1], ("u", "unified / split"));
    assert_eq!(h[2], ("w", "hide whitespace"));
    assert_eq!(h[3], ("esc", "back"));
    glyphs::set_ascii(true);
    assert_eq!(review_hints()[0].0, "up/dn");
    glyphs::set_ascii(false);
    assert_eq!(review_header_hints().len(), 4);
    assert_eq!(review_header_hints()[0], ("a", "approve file"));
}

#[test]
fn tiny_and_zero_sizes_never_panic() {
    let _l = lock();
    let mut v = sample();
    v.note_input = Some("x".into());
    v.confirm = Some("revert hunk 1? y yes · n no".into());
    v.commit.status = Some(("err".into(), true));
    for w in 0..=130u16 {
        for h in [0u16, 1, 2, 3, 4, 5, 6, 8, 12, 16, 20, 30] {
            let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
            for split in [false, true] {
                v.split = split;
                review_screen(&mut buf, Rect::new(0, 0, w, h), &v);
            }
        }
    }
    // An area larger than the buffer is clipped.
    let mut buf = Buffer::empty(Rect::new(0, 0, 60, 20));
    review_screen(&mut buf, Rect::new(10, 5, 200, 80), &v);
    review_screen(&mut buf, Rect::new(0, 0, 0, 0), &ReviewView::default());
}
