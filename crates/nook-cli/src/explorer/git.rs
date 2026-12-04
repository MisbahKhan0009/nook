//! Git status markers for the explorer, from `git status --porcelain=v2 -z`.

use std::collections::HashMap;
use std::path::Path;
use std::process::{Command, Stdio};

/// Run git in `root`; `None` when git is missing or the command fails.
fn git(root: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(root).args(args).stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Markers keyed by path relative to `root` (forward slashes). `None` = not a repo.
pub fn load(root: &Path) -> Option<HashMap<String, char>> {
    // Porcelain paths are relative to the repo top, so we need root's offset inside it.
    let prefix = git(root, &["rev-parse", "--show-prefix"])?;
    let prefix = prefix.trim_end_matches(['\n', '\r']);
    let out = git(root, &["status", "--porcelain=v2", "--untracked-files=all", "-z"])?;
    Some(parse_porcelain_v2(&out, prefix))
}

/// One marker char from a porcelain `XY` pair (`.` = unchanged).
fn marker(xy: &str) -> char {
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

/// Parse `status --porcelain=v2 --untracked-files=all -z` output.
/// `prefix` is `git rev-parse --show-prefix` (e.g. `"crates/nook/"`, or empty);
/// entries outside it are dropped.
pub fn parse_porcelain_v2(out: &str, prefix: &str) -> HashMap<String, char> {
    let mut map = HashMap::new();
    let mut parts = out.split('\0');
    let mut put = |path: &str, m: char| {
        if let Some(rel) = path.strip_prefix(prefix) {
            if !rel.is_empty() {
                map.insert(rel.to_string(), m);
            }
        }
    };
    while let Some(e) = parts.next() {
        match e.as_bytes().first() {
            // 1 XY sub mH mI mW hH hI path
            Some(b'1') => {
                let f: Vec<&str> = e.splitn(9, ' ').collect();
                if f.len() == 9 {
                    put(f[8], marker(f[1]));
                }
            }
            // 2 XY sub mH mI mW hH hI Xscore path, then the original path as its own entry
            Some(b'2') => {
                let f: Vec<&str> = e.splitn(10, ' ').collect();
                if f.len() == 10 {
                    put(f[9], 'R');
                }
                parts.next();
            }
            // u XY sub m1 m2 m3 mW h1 h2 h3 path
            Some(b'u') => {
                let f: Vec<&str> = e.splitn(11, ' ').collect();
                if f.len() == 11 {
                    put(f[10], 'U');
                }
            }
            Some(b'?') => {
                if let Some(p) = e.strip_prefix("? ") {
                    put(p, '?');
                }
            }
            _ => {}
        }
    }
    map
}

/// (changed, new) over all markers; new = added + untracked.
pub fn counts(markers: &HashMap<String, char>) -> (usize, usize) {
    let new = markers.values().filter(|m| matches!(**m, 'A' | '?')).count();
    (markers.len() - new, new)
}
