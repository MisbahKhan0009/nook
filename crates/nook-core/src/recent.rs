//! Recent workspaces (`~/.nook/recent.json`) and the small helpers the launcher list needs.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use chrono::{Datelike, FixedOffset, TimeZone, Utc};
use serde::{Deserialize, Serialize};

/// Most entries kept in the file.
pub const MAX_RECENT: usize = 50;

/// One recently opened workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recent {
    pub path: PathBuf,
    pub name: String,
    pub last_opened_ms: i64,
}

/// Newest first. A missing or broken file gives an empty list.
pub fn load(file: &Path) -> Vec<Recent> {
    let Ok(text) = fs::read_to_string(file) else {
        return Vec::new();
    };
    let mut list: Vec<Recent> = serde_json::from_str(&text).unwrap_or_default();
    list.sort_by_key(|r| std::cmp::Reverse(r.last_opened_ms));
    list
}

/// Add `path` or move it to the front, stamped with the current time.
pub fn touch(file: &Path, path: &Path) {
    touch_at(file, path, Utc::now().timestamp_millis());
}

/// `touch` with an explicit clock, for tests.
pub fn touch_at(file: &Path, path: &Path, now_ms: i64) {
    let mut list = load(file);
    list.retain(|r| !same_path(&r.path, path));
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    list.insert(0, Recent { path: path.to_path_buf(), name, last_opened_ms: now_ms });
    list.truncate(MAX_RECENT);
    save(file, &list);
}

/// Remove `path` from the list.
pub fn forget(file: &Path, path: &Path) {
    let mut list = load(file);
    let before = list.len();
    list.retain(|r| !same_path(&r.path, path));
    if list.len() != before {
        save(file, &list);
    }
}

/// Atomic write: temp file in the same folder, then rename.
fn save(file: &Path, list: &[Recent]) {
    let Ok(json) = serde_json::to_string_pretty(list) else {
        return;
    };
    if let Some(dir) = file.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let tmp = file.with_extension(format!("json.tmp{}", std::process::id()));
    if fs::write(&tmp, json).is_ok() && fs::rename(&tmp, file).is_err() {
        let _ = fs::remove_file(&tmp);
    }
}

/// Paths are the same folder: ignoring slash direction, a trailing slash, and case on Windows.
fn same_path(a: &Path, b: &Path) -> bool {
    norm(a) == norm(b)
}

fn norm(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let s = s.trim_end_matches('/');
    if cfg!(windows) { s.to_lowercase() } else { s.to_string() }
}

/// Relative time like the design: `now`, `5m ago`, `2h ago`, `yesterday`, `Mon`, `Nov 28`.
pub fn rel_time(ms: i64, now_ms: i64, tz: FixedOffset) -> String {
    let diff = now_ms - ms;
    if diff < 60_000 {
        return "now".into();
    }
    if diff < 3_600_000 {
        return format!("{}m ago", diff / 60_000);
    }
    let (Some(then), Some(now)) =
        (tz.timestamp_millis_opt(ms).single(), tz.timestamp_millis_opt(now_ms).single())
    else {
        return String::new();
    };
    let days = (now.date_naive() - then.date_naive()).num_days();
    match days {
        ..=0 => format!("{}h ago", diff / 3_600_000),
        1 => "yesterday".into(),
        2..=6 => then.format("%a").to_string(),
        _ => format!("{} {}", then.format("%b"), then.day()),
    }
}

/// `~/dev/fund-hub`: the home folder becomes `~`, slashes are forward.
pub fn home_short(path: &Path) -> String {
    let home = dirs::home_dir().unwrap_or_default();
    home_short_with(path, &home)
}

/// `home_short` with an explicit home folder, for tests.
pub fn home_short_with(path: &Path, home: &Path) -> String {
    let p = path.to_string_lossy().replace('\\', "/");
    let p = p.strip_prefix("//?/").unwrap_or(&p).to_string();
    let h = home.to_string_lossy().replace('\\', "/");
    let h = h.trim_end_matches('/');
    if h.is_empty() {
        return p;
    }
    let (pl, hl) =
        if cfg!(windows) { (p.to_lowercase(), h.to_lowercase()) } else { (p.clone(), h.to_string()) };
    if pl == hl {
        "~".into()
    } else if pl.starts_with(&format!("{hl}/")) {
        format!("~{}", &p[h.len()..])
    } else {
        p
    }
}

/// Branch and state of a repo for the launcher row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitMark {
    /// `None` when detached.
    pub branch: Option<String>,
    pub ahead: u32,
    pub dirty: bool,
}

/// Read the mark with git; `None` when `path` is not a repo or git is missing.
pub fn git_mark(path: &Path) -> Option<GitMark> {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(path).args(["status", "--porcelain=v2", "--branch"]);
    cmd.stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(parse_git_mark(&String::from_utf8_lossy(&out.stdout)))
}

/// Parse `git status --porcelain=v2 --branch` output.
pub fn parse_git_mark(text: &str) -> GitMark {
    let mut mark = GitMark { branch: None, ahead: 0, dirty: false };
    for line in text.lines() {
        if let Some(head) = line.strip_prefix("# branch.head ") {
            if head != "(detached)" {
                mark.branch = Some(head.trim().to_string());
            }
        } else if let Some(ab) = line.strip_prefix("# branch.ab ") {
            mark.ahead = ab
                .split_whitespace()
                .next()
                .and_then(|a| a.strip_prefix('+'))
                .and_then(|a| a.parse().ok())
                .unwrap_or(0);
        } else if !line.starts_with('#') && !line.trim().is_empty() {
            mark.dirty = true;
        }
    }
    mark
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utc() -> FixedOffset {
        FixedOffset::east_opt(0).unwrap()
    }

    fn ms(y: i32, m: u32, d: u32, h: u32, mi: u32) -> i64 {
        Utc.with_ymd_and_hms(y, m, d, h, mi, 0).unwrap().timestamp_millis()
    }

    #[test]
    fn missing_or_broken_file_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        assert!(load(&dir.path().join("none.json")).is_empty());
        let f = dir.path().join("bad.json");
        fs::write(&f, "{not json").unwrap();
        assert!(load(&f).is_empty());
    }

    #[test]
    fn touch_orders_newest_first_and_moves_to_front() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("sub").join("recent.json");
        touch_at(&f, Path::new("/p/a"), 1);
        touch_at(&f, Path::new("/p/b"), 2);
        touch_at(&f, Path::new("/p/c"), 3);
        touch_at(&f, Path::new("/p/a"), 4);
        let l = load(&f);
        let names: Vec<_> = l.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["a", "c", "b"]);
        assert_eq!(l[0].last_opened_ms, 4);
        assert_eq!(l[0].path, PathBuf::from("/p/a"));
    }

    #[test]
    fn touch_caps_at_fifty() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("r.json");
        for i in 0..60 {
            touch_at(&f, Path::new(&format!("/p/d{i}")), i);
        }
        let l = load(&f);
        assert_eq!(l.len(), MAX_RECENT);
        assert_eq!(l[0].name, "d59");
        assert_eq!(l[49].name, "d10");
    }

    #[test]
    fn forget_removes_only_that_path() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("r.json");
        touch_at(&f, Path::new("/p/a"), 1);
        touch_at(&f, Path::new("/p/b"), 2);
        forget(&f, Path::new("/p/a"));
        forget(&f, Path::new("/p/zzz"));
        let l = load(&f);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].name, "b");
        // no temp files left behind
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn slash_and_trailing_slash_are_the_same_path() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("r.json");
        touch_at(&f, Path::new("C:\\dev\\app"), 1);
        touch_at(&f, Path::new("C:/dev/app/"), 2);
        assert_eq!(load(&f).len(), 1);
    }

    #[test]
    fn rel_time_buckets() {
        let now = ms(2026, 12, 4, 15, 0); // a Friday
        let tz = utc();
        assert_eq!(rel_time(now - 30_000, now, tz), "now");
        assert_eq!(rel_time(now + 5_000, now, tz), "now");
        assert_eq!(rel_time(now - 5 * 60_000, now, tz), "5m ago");
        assert_eq!(rel_time(now - 59 * 60_000, now, tz), "59m ago");
        assert_eq!(rel_time(ms(2026, 12, 4, 13, 0), now, tz), "2h ago");
        assert_eq!(rel_time(ms(2026, 12, 3, 23, 0), now, tz), "yesterday");
        assert_eq!(rel_time(ms(2026, 12, 2, 9, 0), now, tz), "Wed");
        assert_eq!(rel_time(ms(2026, 11, 28, 9, 0), now, tz), "Sat");
        assert_eq!(rel_time(ms(2026, 11, 27, 9, 0), now, tz), "Nov 27");
        assert_eq!(rel_time(ms(2025, 1, 5, 9, 0), now, tz), "Jan 5");
    }

    #[test]
    fn rel_time_uses_local_midnight() {
        let tz = FixedOffset::east_opt(5 * 3600).unwrap();
        // 23:00 UTC is 04:00 local on Dec 5; 20:00 UTC is 01:00 local the same day.
        let now = ms(2026, 12, 4, 23, 0);
        assert_eq!(rel_time(ms(2026, 12, 4, 20, 0), now, tz), "3h ago");
        assert_eq!(rel_time(ms(2026, 12, 4, 18, 0), now, tz), "yesterday");
    }

    #[test]
    fn home_short_replaces_home() {
        let home = Path::new("C:\\Users\\me");
        let short = |p: &str| home_short_with(Path::new(p), home);
        if cfg!(windows) {
            assert_eq!(short("C:\\Users\\me\\dev\\fund-hub"), "~/dev/fund-hub");
            assert_eq!(short("c:\\users\\ME"), "~");
        }
        assert_eq!(short("D:\\x\\y"), "D:/x/y");
        assert_eq!(short("C:\\Users\\meow\\x"), "C:/Users/meow/x");
        assert_eq!(home_short_with(Path::new("/home/me/dev"), Path::new("/home/me")), "~/dev");
    }

    #[test]
    fn parses_git_mark() {
        let m = parse_git_mark("# branch.oid abc\n# branch.head main\n# branch.ab +3 -1\n");
        assert_eq!(m, GitMark { branch: Some("main".into()), ahead: 3, dirty: false });
        let m = parse_git_mark("# branch.head feat/x\n1 .M N... 100644 100644 100644 a b src/x.rs\n");
        assert_eq!(m, GitMark { branch: Some("feat/x".into()), ahead: 0, dirty: true });
        let m = parse_git_mark("# branch.head (detached)\n? new.txt\n");
        assert_eq!(m, GitMark { branch: None, ahead: 0, dirty: true });
    }

    #[test]
    fn git_mark_of_a_plain_folder_is_none() {
        let dir = tempfile::tempdir().unwrap();
        // Not a repo (unless the temp dir sits inside one, which it does not).
        assert!(git_mark(dir.path()).is_none());
    }
}
