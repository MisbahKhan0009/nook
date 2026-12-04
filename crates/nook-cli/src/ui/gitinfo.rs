//! Git summary for the side panel: branch, ahead/behind, changed files with +/- counts.

use std::collections::HashMap;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitFile {
    /// `M`, `A`, `D`, `R`, `U` or `?`.
    pub status: char,
    pub path: String,
    pub added: Option<u32>,
    pub removed: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitInfo {
    pub branch: String,
    pub ahead: u32,
    pub behind: u32,
    pub files: Vec<GitFile>,
}

/// Run git in `dir`; `None` when git is missing or the command fails.
fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(dir).args(["-c", "core.quotepath=false"]).args(args);
    cmd.stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Status letter from a porcelain `XY` pair.
fn letter(xy: &str) -> char {
    let mut c = xy.chars();
    let (x, y) = (c.next().unwrap_or('.'), c.next().unwrap_or('.'));
    if x == 'A' {
        'A'
    } else if x == 'D' || y == 'D' {
        'D'
    } else if x == 'R' || x == 'C' {
        'R'
    } else {
        'M'
    }
}

fn unquote(p: &str) -> String {
    p.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(p).to_string()
}

/// Parse `git status --porcelain=v2 --branch` text (no `-z`).
pub fn parse_status_v2(text: &str) -> GitInfo {
    let mut info = GitInfo::default();
    let (mut head, mut oid) = (String::new(), String::new());
    for line in text.lines() {
        if let Some(h) = line.strip_prefix("# branch.head ") {
            head = h.trim().to_string();
        } else if let Some(o) = line.strip_prefix("# branch.oid ") {
            oid = o.trim().to_string();
        } else if let Some(ab) = line.strip_prefix("# branch.ab ") {
            for tok in ab.split_whitespace() {
                if let Some(n) = tok.strip_prefix('+') {
                    info.ahead = n.parse().unwrap_or(0);
                } else if let Some(n) = tok.strip_prefix('-') {
                    info.behind = n.parse().unwrap_or(0);
                }
            }
        } else if let Some(rest) = line.strip_prefix("? ") {
            info.files.push(GitFile { status: '?', path: unquote(rest), ..Default::default() });
        } else if line.starts_with("1 ") {
            let f: Vec<&str> = line.splitn(9, ' ').collect();
            if f.len() == 9 {
                info.files.push(GitFile { status: letter(f[1]), path: unquote(f[8]), ..Default::default() });
            }
        } else if line.starts_with("2 ") {
            let f: Vec<&str> = line.splitn(10, ' ').collect();
            if f.len() == 10 {
                let new = f[9].split('\t').next().unwrap_or(f[9]);
                info.files.push(GitFile { status: letter(f[1]), path: unquote(new), ..Default::default() });
            }
        } else if line.starts_with("u ") {
            let f: Vec<&str> = line.splitn(11, ' ').collect();
            if f.len() == 11 {
                info.files.push(GitFile { status: 'U', path: unquote(f[10]), ..Default::default() });
            }
        }
    }
    info.branch = if head == "(detached)" {
        if oid.is_empty() || oid == "(initial)" { head } else { oid.chars().take(7).collect() }
    } else {
        head
    };
    info
}

/// Parse `git diff --numstat` text into `path -> (added, removed)`. Binary files (`-`) are skipped.
pub fn parse_numstat(text: &str) -> HashMap<String, (u32, u32)> {
    let mut map = HashMap::new();
    for line in text.lines() {
        let mut it = line.splitn(3, '\t');
        let (Some(a), Some(r), Some(path)) = (it.next(), it.next(), it.next()) else { continue };
        if let (Ok(a), Ok(r)) = (a.parse(), r.parse()) {
            map.insert(unquote(path), (a, r));
        }
    }
    map
}

/// Fill `added`/`removed` on tracked files from numstat data.
pub fn merge_numstat(info: &mut GitInfo, stats: &HashMap<String, (u32, u32)>) {
    for f in info.files.iter_mut().filter(|f| f.status != '?') {
        if let Some(&(a, r)) = stats.get(&f.path) {
            f.added = Some(a);
            f.removed = Some(r);
        }
    }
}

/// Read the repo at `dir`; `None` outside a repo or when git is missing.
pub fn read(dir: &Path) -> Option<GitInfo> {
    let status = git(dir, &["status", "--porcelain=v2", "--branch", "--untracked-files=normal"])?;
    let mut info = parse_status_v2(&status);
    // Fails on a repo with no commits: then there are simply no counts.
    if let Some(num) = git(dir, &["diff", "--numstat", "--no-renames", "HEAD"]) {
        merge_numstat(&mut info, &parse_numstat(&num));
    }
    Some(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS: &str = "\
# branch.oid 876499b0c1d2e3f4a5b6c7d8e9f0a1b2c3d4e5f6
# branch.head feat/workspace-ui
# branch.upstream origin/feat/workspace-ui
# branch.ab +2 -1
1 .M N... 100644 100644 100644 aaaa bbbb src/ui/side_panel.rs
1 A. N... 000000 100644 100644 0000 cccc src/ui/fmt.rs
1 .D N... 100644 100644 000000 dddd 0000 old.rs
2 R. N... 100644 100644 100644 eeee ffff R100 src/new name.rs\tsrc/old.rs
u UU N... 100644 100644 100644 100644 1 2 3 conflict.rs
? notes.txt
! target/
";

    #[test]
    fn status_headers_and_entries() {
        let i = parse_status_v2(STATUS);
        assert_eq!((i.branch.as_str(), i.ahead, i.behind), ("feat/workspace-ui", 2, 1));
        let got: Vec<(char, &str)> = i.files.iter().map(|f| (f.status, f.path.as_str())).collect();
        assert_eq!(
            got,
            vec![
                ('M', "src/ui/side_panel.rs"),
                ('A', "src/ui/fmt.rs"),
                ('D', "old.rs"),
                ('R', "src/new name.rs"),
                ('U', "conflict.rs"),
                ('?', "notes.txt"),
            ]
        );
    }

    #[test]
    fn detached_no_upstream_no_commits() {
        let i = parse_status_v2("# branch.oid 1234567890abcdef\n# branch.head (detached)\n");
        assert_eq!((i.branch.as_str(), i.ahead, i.behind), ("1234567", 0, 0));
        let i = parse_status_v2("# branch.oid (initial)\n# branch.head main\n? a.txt\n");
        assert_eq!(i.branch, "main");
        assert_eq!(i.files.len(), 1);
        let i = parse_status_v2("# branch.oid (initial)\n# branch.head (detached)\n");
        assert_eq!(i.branch, "(detached)");
        assert_eq!(parse_status_v2(""), GitInfo::default());
    }

    #[test]
    fn numstat_merge() {
        let stats = parse_numstat("18\t3\tsrc/ui/side_panel.rs\n41\t0\tsrc/ui/fmt.rs\n-\t-\timg.png\nbad line\n");
        assert_eq!(stats.get("src/ui/side_panel.rs"), Some(&(18, 3)));
        assert!(!stats.contains_key("img.png"));
        let mut i = parse_status_v2(STATUS);
        merge_numstat(&mut i, &stats);
        assert_eq!((i.files[0].added, i.files[0].removed), (Some(18), Some(3)));
        assert_eq!((i.files[1].added, i.files[1].removed), (Some(41), Some(0)));
        assert_eq!(i.files[2].added, None);
        assert_eq!(i.files[5].added, None);
    }

    #[test]
    fn read_outside_a_repo_does_not_panic() {
        let dir = tempfile::tempdir().unwrap();
        let _ = read(dir.path());
    }
}
