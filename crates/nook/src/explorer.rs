//! File explorer: lazy tree, git markers, keyboard/mouse navigation and rendering.
//! Opening files is delegated to an external editor (`editor.rs`).
//! Nothing auto-expands, so `node_modules` and `target` stay closed until asked.
#![allow(dead_code)]

mod editor;
mod git;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

#[allow(unused_imports)]
pub use editor::open_in_editor;

use crate::glyphs::{Glyph, g};
use crate::theme::*;
use crate::ui::draw::{fill, put, row, st, truncate};
use crate::ui::{pane_header, vline};

#[derive(Clone, Debug)]
struct Entry {
    name: String,
    path: PathBuf,
    is_dir: bool,
}

#[derive(Clone, Debug)]
struct Row {
    entry: Entry,
    depth: usize,
    open: bool,
}

pub struct Explorer {
    root: PathBuf,
    expanded: HashSet<PathBuf>,
    /// Lazily loaded directory listings, dropped on `refresh`.
    cache: HashMap<PathBuf, Vec<Entry>>,
    rows: Vec<Row>,
    selected: usize,
    offset: usize,
    /// Rows in the list area at the last render, for paging and keeping the selection visible.
    view_h: usize,
    /// Scroll to the selection at the next render (set by every selection change).
    follow: bool,
    /// Git markers keyed by path relative to root (forward slashes).
    markers: HashMap<String, char>,
    repo: bool,
}

/// Sorted children: directories first, then files, case-insensitive. `.git` is hidden.
fn list_dir(dir: &Path) -> Vec<Entry> {
    let mut v: Vec<Entry> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if name == ".git" {
                return None;
            }
            let path = e.path();
            let is_dir = path.is_dir();
            Some(Entry { name, path, is_dir })
        })
        .collect();
    v.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
    v
}

impl Explorer {
    /// The root's children are the rows; the root itself is not shown.
    pub fn new(root: PathBuf) -> Self {
        let root = std::path::absolute(&root).unwrap_or(root);
        let mut e = Self {
            root,
            expanded: HashSet::new(),
            cache: HashMap::new(),
            rows: Vec::new(),
            selected: 0,
            offset: 0,
            view_h: 0,
            follow: true,
            markers: HashMap::new(),
            repo: false,
        };
        e.rebuild();
        e.refresh_git();
        e
    }

    fn rebuild(&mut self) {
        let mut rows = Vec::new();
        let root = self.root.clone();
        self.walk(&root, 0, &mut rows);
        self.rows = rows;
        self.selected = self.selected.min(self.rows.len().saturating_sub(1));
    }

    fn walk(&mut self, dir: &Path, depth: usize, out: &mut Vec<Row>) {
        if !self.cache.contains_key(dir) {
            self.cache.insert(dir.to_path_buf(), list_dir(dir));
        }
        let children = self.cache[dir].clone();
        for entry in children {
            let open = entry.is_dir && self.expanded.contains(&entry.path);
            let path = entry.path.clone();
            out.push(Row { entry, depth, open });
            if open {
                self.walk(&path, depth + 1, out);
            }
        }
    }

    /// Rebuild keeping the selection on the same path when it still exists.
    fn rebuild_keep(&mut self) {
        let sel = self.selected_path().map(Path::to_path_buf);
        self.rebuild();
        if let Some(p) = sel {
            if let Some(i) = self.rows.iter().position(|r| r.entry.path == p) {
                self.selected = i;
            }
        }
    }

    /// Reload expanded directories and git markers, keeping the selection by path.
    pub fn refresh(&mut self) {
        self.cache.clear();
        self.expanded.retain(|p| p.is_dir());
        self.rebuild_keep();
        self.refresh_git();
    }

    /// Reload git markers (no repo: no markers).
    pub fn refresh_git(&mut self) {
        match git::load(&self.root) {
            Some(m) => {
                self.markers = m;
                self.repo = true;
            }
            None => {
                self.markers.clear();
                self.repo = false;
            }
        }
    }

    pub fn is_repo(&self) -> bool {
        self.repo
    }

    /// (changed, new) where new = added + untracked.
    pub fn changed_counts(&self) -> (usize, usize) {
        git::counts(&self.markers)
    }

    pub fn selected_path(&self) -> Option<&Path> {
        self.rows.get(self.selected).map(|r| r.entry.path.as_path())
    }

    fn select(&mut self, i: usize) {
        self.selected = i.min(self.rows.len().saturating_sub(1));
        self.follow = true;
    }

    pub fn up(&mut self) {
        self.select(self.selected.saturating_sub(1));
    }

    pub fn down(&mut self) {
        self.select(self.selected + 1);
    }

    pub fn page_up(&mut self, rows: usize) {
        self.select(self.selected.saturating_sub(rows.max(1)));
    }

    pub fn page_down(&mut self, rows: usize) {
        self.select(self.selected + rows.max(1));
    }

    fn set_open(&mut self, path: PathBuf, open: bool) {
        if open {
            self.expanded.insert(path);
        } else {
            self.expanded.remove(&path);
        }
        self.rebuild_keep();
        self.follow = true;
    }

    /// Dir: toggle and return `None`. File: return its path.
    pub fn enter(&mut self) -> Option<PathBuf> {
        let r = self.rows.get(self.selected)?;
        let (path, is_dir, open) = (r.entry.path.clone(), r.entry.is_dir, r.open);
        if is_dir {
            self.set_open(path, !open);
            None
        } else {
            Some(path)
        }
    }

    /// Collapse an open directory, else jump to the parent row.
    pub fn left(&mut self) {
        let Some(r) = self.rows.get(self.selected) else { return };
        if r.entry.is_dir && r.open {
            let p = r.entry.path.clone();
            self.set_open(p, false);
        } else if r.depth > 0 {
            let want = r.depth - 1;
            if let Some(i) = (0..self.selected).rev().find(|&i| self.rows[i].depth == want) {
                self.select(i);
            }
        }
    }

    /// Expand a closed directory; on an open one, step into its first child.
    pub fn right(&mut self) {
        let Some(r) = self.rows.get(self.selected) else { return };
        if !r.entry.is_dir {
            return;
        }
        if !r.open {
            let p = r.entry.path.clone();
            self.set_open(p, true);
        } else if self.rows.get(self.selected + 1).is_some_and(|n| n.depth > r.depth) {
            self.select(self.selected + 1);
        }
    }

    /// Click on a list row (0 = first tree row). Clicking the selected row acts like Enter.
    pub fn click(&mut self, row_in_list: usize) -> Option<PathBuf> {
        let idx = self.offset + row_in_list;
        if idx >= self.rows.len() {
            return None;
        }
        if idx == self.selected {
            return self.enter();
        }
        self.selected = idx;
        None
    }

    /// Scroll the list by `delta` rows without moving the selection (mouse wheel).
    pub fn scroll(&mut self, delta: i32) {
        let max = self.rows.len().saturating_sub(self.view_h.max(1));
        let next = (self.offset as i64 + delta as i64).clamp(0, max as i64);
        self.offset = next as usize;
        self.follow = false;
    }

    fn marker_of(&self, r: &Row) -> Option<char> {
        let rel = r.entry.path.strip_prefix(&self.root).ok()?;
        let key: Vec<_> = rel.components().map(|c| c.as_os_str().to_string_lossy()).collect();
        self.markers.get(&key.join("/")).copied()
    }

    fn footer(&self) -> String {
        if !self.repo {
            return "not a git repo".into();
        }
        match self.changed_counts() {
            (0, 0) => "no changes".into(),
            (c, n) => format!("{c} changed · {n} new"),
        }
    }

    fn keep_selection_visible(&mut self) {
        let h = self.view_h;
        if h == 0 {
            return;
        }
        if self.selected < self.offset {
            self.offset = self.selected;
        } else if self.selected >= self.offset + h {
            self.offset = self.selected + 1 - h;
        }
    }

    /// Draw into `area` (34 columns in the app); its last column is the right border.
    pub fn render(&mut self, buf: &mut Buffer, area: Rect, focused: bool) {
        let area = area.intersection(buf.area);
        if area.width < 4 || area.height == 0 {
            return;
        }
        fill(buf, area, BG_PANE);
        vline(buf, area.right() - 1, area.top(), area.bottom());
        let inner = Rect { width: area.width - 1, ..area };
        let root_name = self.root.file_name().map(|n| n.to_string_lossy().into_owned());
        let root_name = root_name.unwrap_or_else(|| self.root.display().to_string());
        pane_header(buf, row(inner, 0), "Explorer", &root_name, focused);
        if inner.height < 2 {
            return;
        }

        let list_h = (inner.height as usize).saturating_sub(2);
        self.view_h = list_h;
        if self.follow {
            self.keep_selection_visible();
            self.follow = false;
        }
        self.offset = self.offset.min(self.rows.len().saturating_sub(list_h.max(1)));

        let right = inner.right();
        for i in 0..list_h {
            let Some(r) = self.rows.get(self.offset + i) else { break };
            let y = inner.y + 1 + i as u16;
            let sel = self.offset + i == self.selected;
            let bg = if sel { LINE } else { BG_PANE };
            if sel {
                fill(buf, row(inner, 1 + i as u16), LINE);
                put(buf, inner.x, y, g(Glyph::BarLeft), st(ACCENT, LINE), right);
            }
            let x0 = inner.x + 2 + 2 * r.depth as u16;
            let mark = self.marker_of(r);
            let name_limit = if mark.is_some() { right.saturating_sub(3) } else { right.saturating_sub(1) };
            let name_x = if r.entry.is_dir {
                let glyph = if r.open { Glyph::TriDown } else { Glyph::TriRight };
                put(buf, x0, y, g(glyph), st(if sel { TEXT_2 } else { MUTED }, bg), right);
                x0 + 2
            } else {
                x0 + 2
            };
            let name = truncate(&r.entry.name, name_limit.saturating_sub(name_x));
            put(buf, name_x, y, &name, st(if sel { TEXT } else { TEXT_2 }, bg), name_limit);
            if let Some(m) = mark {
                let fg = match (m, sel) {
                    (_, true) => TEXT_2,
                    ('M' | 'R', _) => WARN,
                    ('A', _) => ACCENT,
                    ('D' | 'U', _) => DANGER,
                    _ => MUTED,
                };
                put(buf, right - 2, y, &m.to_string(), st(fg, bg), right);
            }
        }

        let footer = truncate(&self.footer(), inner.width.saturating_sub(4));
        put(buf, inner.x + 2, inner.bottom() - 1, &footer, st(MUTED, BG_PANE), right);
    }
}
