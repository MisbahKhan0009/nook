//! Review tab state and its view model: the loaded diff, the cursor, notes and the commit box.
//! Pure data and mapping (no threads, no terminal), so it is tested without an `App`.

use std::time::Instant;

use crate::review::diff::{FileDiff, LineKind, side_by_side};
use crate::review::{Note, ReviewState};
use crate::ui::{CommitView, DiffKind, DiffRow, FileView, NoteView, ReviewView};

/// One row of the selected file's diff, with what the keys need to know about it.
#[derive(Clone, Debug)]
pub struct RowInfo {
    pub row: DiffRow,
    /// Index of the hunk this row belongs to (a note row: its line's hunk).
    pub hunk: usize,
    /// Line number a note on this row is stored under (`new_no`, else `old_no`).
    pub target: Option<u32>,
    /// First changed row of its hunk (`]` / `[` land here).
    pub first_change: bool,
    pub is_note: bool,
}

fn kind(k: LineKind) -> DiffKind {
    match k {
        LineKind::Context => DiffKind::Context,
        LineKind::Add => DiffKind::Add,
        LineKind::Del => DiffKind::Del,
    }
}

/// The rows of `file`: hunk headers, lines (or split rows), each note under its line.
pub fn build_rows(file: &FileDiff, split: bool, notes: &[&Note]) -> Vec<RowInfo> {
    let mut rows: Vec<RowInfo> = Vec::new();
    let mut used = vec![false; notes.len()];
    for (hi, h) in file.hunks.iter().enumerate() {
        rows.push(RowInfo { row: DiffRow::HunkHeader(h.header.clone()), hunk: hi, target: None, first_change: false, is_note: false });
        let mut first = true;
        let mut push = |rows: &mut Vec<RowInfo>, row: DiffRow, target: Option<u32>, changed: bool| {
            let first_change = changed && std::mem::take(&mut first);
            rows.push(RowInfo { row, hunk: hi, target, first_change, is_note: false });
            for (i, n) in notes.iter().enumerate() {
                if !used[i] && Some(n.line) == target {
                    used[i] = true;
                    let who = if n.sent { "you · sent" } else { "you · queued" };
                    rows.push(RowInfo {
                        row: DiffRow::Note { text: n.text.clone(), who: who.into() },
                        hunk: hi,
                        target: None,
                        first_change: false,
                        is_note: true,
                    });
                }
            }
        };
        if split {
            for (l, r) in side_by_side(h) {
                let side = |d: Option<&crate::review::DiffLine>, new: bool| {
                    d.map(|d| (if new { d.new_no } else { d.old_no }.unwrap_or(0), kind(d.kind), d.text.clone()))
                };
                let changed = l.is_some_and(|d| d.kind != LineKind::Context) || r.is_some_and(|d| d.kind != LineKind::Context);
                let target = r.and_then(|d| d.new_no).or_else(|| l.and_then(|d| d.old_no));
                push(&mut rows, DiffRow::Split { left: side(l, false), right: side(r, true) }, target, changed);
            }
        } else {
            for d in &h.lines {
                let row = DiffRow::Line { kind: kind(d.kind), old_no: d.old_no, new_no: d.new_no, text: d.text.clone() };
                push(&mut rows, row, d.new_no.or(d.old_no), d.kind != LineKind::Context);
            }
        }
    }
    rows
}

/// What the Review tab holds between draws.
#[derive(Default)]
pub struct ReviewUi {
    pub files: Vec<FileDiff>,
    /// Reviewed flag per file (hashing reads the disk: computed per load, not per draw).
    pub reviewed: Vec<bool>,
    pub state: Option<ReviewState>,
    pub loading: bool,
    /// A reload was asked for while one ran.
    pub reload_again: bool,
    /// Debounced reload due at this time.
    pub reload_at: Option<Instant>,
    pub load_error: Option<String>,
    pub sel: usize,
    pub rows: Vec<RowInfo>,
    pub cursor: usize,
    pub scroll: usize,
    pub split: bool,
    pub ignore_ws: bool,
    pub commit_text: String,
    pub commit_focus: bool,
    pub drafting: bool,
    /// `last_stop_ms` when the draft was asked for: only a later Stop carries the draft.
    pub draft_base: Option<i64>,
    pub status: Option<(String, bool)>,
    pub note_input: Option<String>,
    /// (path, hunk index) waiting for `y` / `n`.
    pub confirm: Option<(String, usize)>,
    /// A revert, commit or push runs in a worker.
    pub busy: bool,
}

impl ReviewUi {
    pub fn selected_file(&self) -> Option<&FileDiff> {
        self.files.get(self.sel)
    }

    pub fn unreviewed(&self) -> usize {
        self.reviewed.iter().filter(|r| !**r).count()
    }

    pub fn hunk_count(&self) -> usize {
        self.selected_file().map_or(0, |f| f.hunks.len())
    }

    /// Hunk under the cursor.
    pub fn cursor_hunk(&self) -> Option<usize> {
        self.rows.get(self.cursor).map(|r| r.hunk)
    }

    pub fn refresh_reviewed(&mut self) {
        self.reviewed = match &self.state {
            Some(s) => self.files.iter().map(|f| s.is_reviewed(&f.path)).collect(),
            None => vec![false; self.files.len()],
        };
    }

    /// A new diff: keep the selected file when it is still there.
    pub fn set_files(&mut self, mut files: Vec<FileDiff>) {
        // Git lists an untracked nested repo (or worktree) as `dir/`: nothing to diff there.
        files.retain(|f| !f.path.ends_with('/'));
        let keep = self.selected_file().map(|f| f.path.clone());
        self.files = files;
        let kept = keep.and_then(|p| self.files.iter().position(|f| f.path == p));
        let first = self.rows.is_empty();
        self.sel = kept.unwrap_or(0);
        self.refresh_reviewed();
        let old = self.cursor;
        self.rebuild_rows();
        if kept.is_none() || first {
            self.reset_cursor();
        } else {
            self.cursor = old.min(self.rows.len().saturating_sub(1));
            self.scroll = self.scroll.min(self.cursor);
        }
    }

    /// Rows of the selected file (after a note, a mode switch or a new diff).
    pub fn rebuild_rows(&mut self) {
        let Some(f) = self.files.get(self.sel) else {
            self.rows.clear();
            return;
        };
        let notes: Vec<&Note> = self.state.iter().flat_map(|s| s.notes()).filter(|n| n.path == f.path).collect();
        self.rows = build_rows(f, self.split, &notes);
        self.cursor = self.cursor.min(self.rows.len().saturating_sub(1));
    }

    /// Put the cursor on the first changed row of the selected file.
    pub fn reset_cursor(&mut self) {
        self.cursor = self.rows.iter().position(|r| r.first_change).unwrap_or(0);
        self.scroll = 0;
    }

    pub fn select_file(&mut self, delta: i32) {
        if self.files.is_empty() {
            return;
        }
        let n = self.files.len() as i32;
        let next = (self.sel as i32 + delta).clamp(0, n - 1) as usize;
        if next != self.sel {
            self.sel = next;
            self.rebuild_rows();
            self.reset_cursor();
        }
    }

    /// Move the cursor `delta` rows, stepping over note rows, and keep it in a window of `page` rows.
    pub fn move_cursor(&mut self, delta: i32, page: usize) {
        let mut i = self.cursor as i32;
        let step = delta.signum();
        for _ in 0..delta.abs() {
            let mut j = i + step;
            while self.rows.get(j.max(0) as usize).is_some_and(|r| r.is_note) && j >= 0 {
                j += step;
            }
            if j < 0 || j as usize >= self.rows.len() {
                break;
            }
            i = j;
        }
        self.cursor = i.max(0) as usize;
        self.ensure_visible(page);
    }

    pub fn ensure_visible(&mut self, page: usize) {
        let page = page.max(1);
        if self.cursor < self.scroll {
            self.scroll = self.cursor;
        } else if self.cursor >= self.scroll + page {
            self.scroll = self.cursor + 1 - page;
        }
    }

    /// `]` (forward) / `[` (back): the first changed line of the next / previous hunk.
    pub fn jump_hunk(&mut self, forward: bool, page: usize) {
        let Some(cur) = self.cursor_hunk() else { return };
        let first = |h: usize, rows: &[RowInfo]| rows.iter().position(|r| r.hunk == h && (r.first_change));
        let target = if forward {
            (cur + 1 < self.hunk_count()).then(|| first(cur + 1, &self.rows)).flatten()
        } else {
            let here = first(cur, &self.rows).filter(|p| *p < self.cursor);
            here.or_else(|| cur.checked_sub(1).and_then(|h| first(h, &self.rows)))
        };
        if let Some(i) = target {
            self.cursor = i;
            self.ensure_visible(page);
        }
    }

    /// Toggle the selected file's approval.
    pub fn toggle_approve(&mut self) -> Option<bool> {
        let path = self.selected_file()?.path.clone();
        let st = self.state.as_mut()?;
        let now = !st.is_reviewed(&path);
        if now {
            st.approve(&path);
        } else {
            st.unapprove(&path);
        }
        self.refresh_reviewed();
        Some(now)
    }

    /// `n files · +a -b` totals for the top bar.
    pub fn totals(&self) -> (usize, u32, u32) {
        let (a, r) = self.files.iter().fold((0, 0), |(a, r), f| (a + f.added, r + f.removed));
        (self.files.len(), a, r)
    }

    /// The question waiting for `y` / `n`.
    pub fn confirm_text(&self) -> Option<String> {
        let (path, h) = self.confirm.as_ref()?;
        let m = self.files.iter().find(|f| f.path == *path).map_or(0, |f| f.hunks.len());
        Some(format!("revert hunk {} of {m} in {path}? y yes · n no", h + 1))
    }

    pub fn view(&self) -> ReviewView {
        let sel_path = self.selected_file().map(|f| f.path.clone()).unwrap_or_default();
        let notes: Vec<NoteView> = self
            .state
            .iter()
            .flat_map(|s| s.notes())
            .map(|n| {
                let base = n.path.rsplit('/').next().unwrap_or(&n.path);
                NoteView { loc: format!("{base}:{}", n.line), text: n.text.clone(), sent: n.sent }
            })
            .collect();
        ReviewView {
            files: self
                .files
                .iter()
                .enumerate()
                .map(|(i, f)| FileView {
                    path: f.path.clone(),
                    reviewed: self.reviewed.get(i).copied().unwrap_or(false),
                    added: f.added,
                    removed: f.removed,
                    selected: i == self.sel,
                })
                .collect(),
            reviewed_count: self.reviewed.iter().filter(|r| **r).count(),
            queued_notes: self.state.as_ref().map_or(0, |s| s.queued().len()),
            notes,
            path_title: sel_path,
            hunk_pos: self.cursor_hunk().map(|h| (h + 1, self.hunk_count())),
            rows: self.rows.iter().map(|r| r.row.clone()).collect(),
            scroll: self.scroll,
            cursor: (!self.rows.is_empty()).then_some(self.cursor),
            split: self.split,
            commit: CommitView {
                text: self.commit_text.clone(),
                focused: self.commit_focus,
                drafting: self.drafting,
                status: self.status.clone(),
            },
            note_input: self.note_input.clone(),
            confirm: self.confirm_text(),
            ignore_ws: self.ignore_ws,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::diff::parse_unified;

    const DIFF: &str = "diff --git a/f.txt b/f.txt\nindex 1..2 100644\n--- a/f.txt\n+++ b/f.txt\n\
@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n@@ -10,2 +10,3 @@\n x\n y\n+z\n";

    fn file() -> FileDiff {
        parse_unified(DIFF).remove(0)
    }

    fn note(line: u32, sent: bool) -> Note {
        Note { path: "f.txt".into(), line, text: "hm".into(), sent, created_ms: 0 }
    }

    #[test]
    fn unified_rows_and_hunk_starts() {
        let rows = build_rows(&file(), false, &[]);
        // header, a, -b, +B, c, header, x, y, +z
        assert_eq!(rows.len(), 9);
        assert!(matches!(rows[0].row, DiffRow::HunkHeader(_)));
        let firsts: Vec<usize> = rows.iter().enumerate().filter(|(_, r)| r.first_change).map(|(i, _)| i).collect();
        assert_eq!(firsts, vec![2, 8]);
        assert_eq!(rows[2].target, Some(2), "a deleted line is noted by its old number");
        assert_eq!(rows[3].target, Some(2));
        assert_eq!(rows[6].hunk, 1);
    }

    #[test]
    fn split_pairs_a_deletion_with_its_addition() {
        let rows = build_rows(&file(), true, &[]);
        // header, a, (-b | +B), c, header, x, y, (| +z)
        assert_eq!(rows.len(), 8);
        match &rows[2].row {
            DiffRow::Split { left: Some((2, DiffKind::Del, l)), right: Some((2, DiffKind::Add, r)) } => {
                assert_eq!((l.as_str(), r.as_str()), ("b", "B"));
            }
            other => panic!("{other:?}"),
        }
        assert!(rows[2].first_change && rows[7].first_change);
    }

    #[test]
    fn notes_sit_under_their_line_once() {
        let (a, b) = (note(3, false), note(2, true));
        let rows = build_rows(&file(), false, &[&a, &b]);
        let notes: Vec<usize> = rows.iter().enumerate().filter(|(_, r)| r.is_note).map(|(i, _)| i).collect();
        // new line 2 is the deleted `b` (old no 2, first match) and `+B`; line 3 is `c`.
        assert_eq!(notes.len(), 2);
        match &rows[notes[0] - 1].row {
            DiffRow::Line { text, .. } => assert_eq!(text, "b"),
            other => panic!("{other:?}"),
        }
        assert!(matches!(&rows[notes[1]].row, DiffRow::Note { who, .. } if who == "you · queued"));
        assert!(matches!(&rows[notes[0]].row, DiffRow::Note { who, .. } if who == "you · sent"));
    }

    fn ui() -> ReviewUi {
        let mut u = ReviewUi::default();
        u.set_files(vec![file()]);
        u.reset_cursor();
        u
    }

    #[test]
    fn cursor_skips_notes_and_hunk_jumps() {
        let mut u = ui();
        assert_eq!(u.cursor, 2);
        assert_eq!(u.view().hunk_pos, Some((1, 2)));
        u.jump_hunk(true, 20);
        assert_eq!(u.cursor, 8);
        assert_eq!(u.view().hunk_pos, Some((2, 2)));
        u.jump_hunk(true, 20);
        assert_eq!(u.cursor, 8, "no hunk after the last one");
        u.jump_hunk(false, 20);
        assert_eq!(u.cursor, 2);
        u.move_cursor(1, 20);
        u.move_cursor(-1, 20);
        assert_eq!(u.cursor, 2);
        u.move_cursor(-99, 20);
        assert_eq!(u.cursor, 0);
        u.move_cursor(99, 20);
        assert_eq!(u.cursor, 8);
    }

    #[test]
    fn scroll_follows_the_cursor() {
        let mut u = ui();
        u.cursor = 0;
        u.move_cursor(5, 3);
        assert_eq!((u.cursor, u.scroll), (5, 3));
        u.move_cursor(-5, 3);
        assert_eq!(u.scroll, 0);
    }

    #[test]
    fn view_counts_and_confirm_text() {
        let mut u = ui();
        u.confirm = Some(("f.txt".into(), 1));
        let v = u.view();
        assert_eq!(v.files.len(), 1);
        assert_eq!((v.path_title.as_str(), v.reviewed_count), ("f.txt", 0));
        assert_eq!(v.confirm.as_deref(), Some("revert hunk 2 of 2 in f.txt? y yes · n no"));
        assert_eq!(u.unreviewed(), 1);
        assert_eq!(u.totals(), (1, 2, 1));
    }

    #[test]
    fn nested_repo_entries_are_dropped() {
        let mut u = ReviewUi::default();
        let mut dir = file();
        dir.path = ".claude/worktrees/x/".into();
        u.set_files(vec![dir, file()]);
        assert_eq!(u.files.len(), 1);
        assert_eq!(u.selected_file().unwrap().path, "f.txt");
    }

    #[test]
    fn reload_keeps_the_selected_file() {
        let mut u = ReviewUi::default();
        let mut other = file();
        other.path = "a.txt".into();
        u.set_files(vec![other.clone(), file()]);
        u.select_file(1);
        assert_eq!(u.selected_file().unwrap().path, "f.txt");
        u.set_files(vec![file()]);
        assert_eq!(u.sel, 0);
        assert_eq!(u.selected_file().unwrap().path, "f.txt");
    }
}
