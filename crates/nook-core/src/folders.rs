//! Keyboard folder browser model for the launcher's "Open folder": folders only, a filter,
//! and on Windows a drives list above the drive roots. No drawing here.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub is_dir: bool,
}

#[derive(Debug, Clone)]
pub struct Browser {
    /// Current folder. Empty while the drives list is shown.
    pub dir: PathBuf,
    /// Every folder in `dir` (or every drive); `visible()` applies the filter.
    pub entries: Vec<Entry>,
    /// Index into `visible()`.
    pub sel: usize,
    pub filter: String,
    drives: bool,
}

impl Browser {
    /// Start in `start`, or its nearest existing parent, or the home folder.
    pub fn new(start: &Path) -> Browser {
        let mut dir = start.to_path_buf();
        while !dir.is_dir() {
            match dir.parent() {
                Some(p) if !p.as_os_str().is_empty() => dir = p.to_path_buf(),
                _ => {
                    dir = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
                    break;
                }
            }
        }
        let mut b = Browser { dir, entries: Vec::new(), sel: 0, filter: String::new(), drives: false };
        b.refresh();
        b
    }

    /// Re-read the folder (or the drive list). Keeps the selection index within range.
    pub fn refresh(&mut self) {
        self.entries = if self.drives { list_drives() } else { list_dirs(&self.dir) };
        self.clamp();
    }

    /// True while the drives pseudo-list is shown.
    pub fn in_drives(&self) -> bool {
        self.drives
    }

    /// Entries that match the filter (case-insensitive contains).
    pub fn visible(&self) -> Vec<&Entry> {
        let f = self.filter.to_lowercase();
        self.entries.iter().filter(|e| f.is_empty() || e.name.to_lowercase().contains(&f)).collect()
    }

    /// Go to the parent folder, selecting the one we came from. At a drive root on Windows
    /// this shows the drives list; at the top of the drives list it does nothing.
    pub fn up(&mut self) {
        if self.drives {
            return;
        }
        let from = self.dir.file_name().map(|n| n.to_string_lossy().into_owned());
        let drive = self.dir.to_string_lossy().into_owned();
        self.filter.clear();
        match self.dir.parent().map(Path::to_path_buf) {
            Some(p) if !p.as_os_str().is_empty() => {
                self.dir = p;
                self.refresh();
                self.select_name(from.as_deref());
            }
            _ if cfg!(windows) => {
                self.drives = true;
                self.dir = PathBuf::new();
                self.refresh();
                self.select_name(Some(drive.trim_end_matches(['\\', '/'])));
            }
            _ => {}
        }
    }

    /// Go into the selected folder (or drive). False when nothing is selected.
    pub fn enter(&mut self) -> bool {
        let Some(path) = self.selected_path() else {
            return false;
        };
        self.dir = path;
        self.drives = false;
        self.filter.clear();
        self.sel = 0;
        self.refresh();
        true
    }

    /// Move the selection, stopping at the ends.
    pub fn move_sel(&mut self, delta: isize) {
        let n = self.visible().len();
        if n == 0 {
            self.sel = 0;
            return;
        }
        self.sel = self.sel.saturating_add_signed(delta).min(n - 1);
    }

    /// Set the filter text and reset the selection to the first match.
    pub fn set_filter(&mut self, s: &str) {
        self.filter = s.to_string();
        self.sel = 0;
    }

    /// Full path of the selected folder, if any is visible.
    pub fn selected_path(&self) -> Option<PathBuf> {
        let e = *self.visible().get(self.sel)?;
        Some(if self.drives { PathBuf::from(format!("{}\\", e.name)) } else { self.dir.join(&e.name) })
    }

    /// Header text like `D:\projects\`, or `Drives`.
    pub fn current_label(&self) -> String {
        if self.drives {
            return "Drives".into();
        }
        let s = self.dir.to_string_lossy();
        let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
        let mut s = if cfg!(windows) { s.replace('/', "\\") } else { s.to_string() };
        let sep = if cfg!(windows) { '\\' } else { '/' };
        if !s.ends_with(sep) {
            s.push(sep);
        }
        s
    }

    fn clamp(&mut self) {
        let n = self.visible().len();
        self.sel = if n == 0 { 0 } else { self.sel.min(n - 1) };
    }

    fn select_name(&mut self, name: Option<&str>) {
        let Some(name) = name else {
            return;
        };
        let pos = self.visible().iter().position(|e| e.name.eq_ignore_ascii_case(name));
        self.sel = pos.unwrap_or(0);
    }
}

fn list_dirs(dir: &Path) -> Vec<Entry> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<Entry> = rd
        .flatten()
        .filter(|e| e.metadata().is_ok_and(|m| m.is_dir()))
        .filter(|e| !is_hidden(e))
        .map(|e| Entry { name: e.file_name().to_string_lossy().into_owned(), is_dir: true })
        .collect();
    out.sort_by_cached_key(|e| (e.name.to_lowercase(), e.name.clone()));
    out
}

/// A leading `.` or `$`, or the hidden/system attribute on Windows.
fn is_hidden(e: &fs::DirEntry) -> bool {
    let name = e.file_name();
    let name = name.to_string_lossy();
    if name.starts_with('.') || name.starts_with('$') {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const HIDDEN_OR_SYSTEM: u32 = 0x2 | 0x4;
        if e.metadata().is_ok_and(|m| m.file_attributes() & HIDDEN_OR_SYSTEM != 0) {
            return true;
        }
    }
    false
}

/// Existing drive letters as `C:`, `D:` ... (empty off Windows).
fn list_drives() -> Vec<Entry> {
    if !cfg!(windows) {
        return Vec::new();
    }
    ('A'..='Z')
        .filter(|c| Path::new(&format!("{c}:\\")).exists())
        .map(|c| Entry { name: format!("{c}:"), is_dir: true })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        for d in ["zeta", "Alpha", "beta", "beta/inner", ".git", "$Recycle", "alphabet"] {
            fs::create_dir_all(t.path().join(d)).unwrap();
        }
        fs::write(t.path().join("file.txt"), "x").unwrap();
        t
    }

    fn names(b: &Browser) -> Vec<String> {
        b.visible().iter().map(|e| e.name.clone()).collect()
    }

    #[test]
    fn lists_dirs_sorted_without_hidden_or_files() {
        let t = tree();
        let b = Browser::new(t.path());
        assert_eq!(names(&b), ["Alpha", "alphabet", "beta", "zeta"]);
        assert!(b.entries.iter().all(|e| e.is_dir));
        assert_eq!(b.sel, 0);
    }

    #[test]
    fn missing_start_falls_back_to_existing_parent() {
        let t = tree();
        let b = Browser::new(&t.path().join("beta").join("nope").join("deeper"));
        assert_eq!(b.dir, t.path().join("beta"));
        assert_eq!(names(&b), ["inner"]);
    }

    #[test]
    fn move_selection_clamps() {
        let t = tree();
        let mut b = Browser::new(t.path());
        b.move_sel(-1);
        assert_eq!(b.sel, 0);
        b.move_sel(2);
        assert_eq!(b.selected_path().unwrap(), t.path().join("beta"));
        b.move_sel(50);
        assert_eq!(b.selected_path().unwrap(), t.path().join("zeta"));
        b.move_sel(-1);
        assert_eq!(b.sel, 2);
    }

    #[test]
    fn filter_is_case_insensitive_contains() {
        let t = tree();
        let mut b = Browser::new(t.path());
        b.move_sel(3);
        b.set_filter("ALPH");
        assert_eq!(names(&b), ["Alpha", "alphabet"]);
        assert_eq!(b.sel, 0);
        b.set_filter("et");
        assert_eq!(names(&b), ["alphabet", "beta", "zeta"]);
        b.set_filter("nomatch");
        assert!(b.visible().is_empty());
        assert!(b.selected_path().is_none());
        assert!(!b.enter());
        b.move_sel(1);
        assert_eq!(b.sel, 0);
    }

    #[test]
    fn enter_descends_and_clears_filter_up_returns_to_parent() {
        let t = tree();
        let mut b = Browser::new(t.path());
        b.set_filter("bet");
        b.move_sel(0);
        assert_eq!(b.selected_path().unwrap(), t.path().join("alphabet"));
        b.move_sel(1);
        assert!(b.enter());
        assert_eq!(b.dir, t.path().join("beta"));
        assert!(b.filter.is_empty());
        assert_eq!(names(&b), ["inner"]);
        b.up();
        assert_eq!(b.dir, t.path());
        assert_eq!(b.selected_path().unwrap(), t.path().join("beta")); // came from beta
        assert_eq!(names(&b).len(), 4);
    }

    #[test]
    fn enter_on_empty_dir_then_nothing_selected() {
        let t = tree();
        let mut b = Browser::new(&t.path().join("beta").join("inner"));
        assert!(b.entries.is_empty());
        assert!(!b.enter());
        assert!(b.selected_path().is_none());
    }

    #[test]
    fn refresh_picks_up_new_folders_and_keeps_selection_in_range() {
        let t = tree();
        let mut b = Browser::new(t.path());
        b.move_sel(3);
        fs::remove_dir_all(t.path().join("zeta")).unwrap();
        fs::create_dir(t.path().join("aaa")).unwrap();
        b.refresh();
        assert_eq!(names(&b)[0], "aaa");
        assert!(b.sel < 5);
    }

    #[test]
    fn label_ends_with_a_separator() {
        let t = tree();
        let b = Browser::new(t.path());
        let l = b.current_label();
        assert!(l.ends_with(if cfg!(windows) { '\\' } else { '/' }));
        assert!(!l.starts_with(r"\\?\"));
    }

    #[cfg(windows)]
    #[test]
    fn hidden_attribute_dirs_are_skipped() {
        let t = tree();
        let hidden = t.path().join("secret");
        fs::create_dir(&hidden).unwrap();
        let ok = std::process::Command::new("attrib").arg("+H").arg(&hidden).output().map(|o| o.status.success());
        if ok.unwrap_or(false) {
            let b = Browser::new(t.path());
            assert!(!names(&b).contains(&"secret".to_string()));
        }
    }

    #[cfg(windows)]
    #[test]
    fn up_from_a_drive_root_lists_drives_and_enter_goes_back_in() {
        let root = Path::new("C:\\");
        if !root.exists() {
            return;
        }
        let mut b = Browser::new(root);
        assert_eq!(b.dir, PathBuf::from("C:\\"));
        b.up();
        assert!(b.in_drives());
        assert_eq!(b.current_label(), "Drives");
        assert!(names(&b).contains(&"C:".to_string()));
        assert_eq!(b.selected_path().unwrap(), PathBuf::from("C:\\")); // came from C:
        b.up(); // top: no-op
        assert!(b.in_drives());
        assert!(b.enter());
        assert!(!b.in_drives());
        assert_eq!(b.dir, PathBuf::from("C:\\"));
    }
}
