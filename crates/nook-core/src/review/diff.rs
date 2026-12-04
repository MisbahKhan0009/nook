//! `git diff HEAD` parsed into files, hunks and numbered lines.

use std::path::Path;

use anyhow::Result;

use super::git;

/// The empty tree, to diff a repo that has no commit yet.
const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
/// Untracked files bigger than this are listed as binary.
const MAX_UNTRACKED: u64 = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Context,
    Add,
    Del,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: LineKind,
    pub old_no: Option<u32>,
    pub new_no: Option<u32>,
    /// The line without its line ending.
    pub text: String,
    /// The line ended in `\r\n` (kept so a patch rebuilt from it applies to CRLF files).
    pub cr: bool,
    /// Followed by `\ No newline at end of file`.
    pub no_eol: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunk {
    /// The whole `@@ -138,9 +138,24 @@ script setup` line.
    pub header: String,
    pub old_start: u32,
    pub old_len: u32,
    pub new_start: u32,
    pub new_len: u32,
    pub lines: Vec<DiffLine>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileDiff {
    pub path: String,
    pub old_path: Option<String>,
    /// `M` modified, `A` added, `D` deleted, `R` renamed or copied, `?` untracked.
    pub status: char,
    pub hunks: Vec<Hunk>,
    pub added: u32,
    pub removed: u32,
    pub binary: bool,
}

impl FileDiff {
    fn new(path: String) -> Self {
        Self { path, old_path: None, status: 'M', hunks: vec![], added: 0, removed: 0, binary: false }
    }
}

/// Parse `git diff` output (unified, with `diff --git` headers).
pub fn parse_unified(text: &str) -> Vec<FileDiff> {
    let mut files: Vec<FileDiff> = vec![];
    let (mut left_old, mut left_new) = (0u32, 0u32);
    let (mut old_no, mut new_no) = (0u32, 0u32);
    for raw in text.split('\n') {
        let (line, cr) = match raw.strip_suffix('\r') {
            Some(l) => (l, true),
            None => (raw, false),
        };
        if line.starts_with('\\') {
            let last = files.last_mut().and_then(|f| f.hunks.last_mut()).and_then(|h| h.lines.last_mut());
            if let Some(l) = last {
                l.no_eol = true;
            }
            continue;
        }
        if (left_old > 0 || left_new > 0) && !line.starts_with("diff --git ") {
            let (kind, body) = match line.chars().next() {
                Some('+') => (LineKind::Add, &line[1..]),
                Some('-') => (LineKind::Del, &line[1..]),
                Some(' ') => (LineKind::Context, &line[1..]),
                None => (LineKind::Context, ""),
                Some(_) => (LineKind::Context, line),
            };
            let f = files.last_mut().expect("a hunk has a file");
            let (o, n) = match kind {
                LineKind::Add => (None, Some(new_no)),
                LineKind::Del => (Some(old_no), None),
                LineKind::Context => (Some(old_no), Some(new_no)),
            };
            if kind != LineKind::Add {
                old_no += 1;
                left_old = left_old.saturating_sub(1);
            }
            if kind != LineKind::Del {
                new_no += 1;
                left_new = left_new.saturating_sub(1);
            }
            match kind {
                LineKind::Add => f.added += 1,
                LineKind::Del => f.removed += 1,
                LineKind::Context => {}
            }
            let l = DiffLine { kind, old_no: o, new_no: n, text: body.to_string(), cr, no_eol: false };
            f.hunks.last_mut().expect("in a hunk").lines.push(l);
            continue;
        }
        left_old = 0;
        left_new = 0;
        if let Some(rest) = line.strip_prefix("diff --git ") {
            files.push(FileDiff::new(header_path(rest)));
            continue;
        }
        let Some(f) = files.last_mut() else { continue };
        if let Some(h) = parse_hunk_header(line) {
            (old_no, new_no, left_old, left_new) = (h.old_start, h.new_start, h.old_len, h.new_len);
            f.hunks.push(h);
        } else if f.hunks.is_empty() {
            file_header_line(f, line);
        }
    }
    files
}

/// `a/X b/Y` (a `diff --git` line after the command) -> `Y`.
fn header_path(rest: &str) -> String {
    let rest = rest.trim_end();
    // Equal halves around the middle space: unambiguous, also for names with spaces.
    if let Some((a, b)) = rest.split_at_checked(rest.len() / 2) {
        let b = b.strip_prefix(' ').unwrap_or(b);
        if let (Some(a), Some(b)) = (a.strip_prefix("a/"), b.strip_prefix("b/")) {
            if a == b {
                return b.to_string();
            }
        }
    }
    let b = rest.rfind(" b/").map(|i| &rest[i + 3..]).unwrap_or(rest);
    unquote(b)
}

fn unquote(s: &str) -> String {
    s.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(s).to_string()
}

/// `--- a/x`, `+++ b/x`, `new file mode`, `rename from`, ... before the first hunk.
fn file_header_line(f: &mut FileDiff, line: &str) {
    if line.starts_with("new file mode") {
        f.status = 'A';
    } else if line.starts_with("deleted file mode") {
        f.status = 'D';
    } else if let Some(p) = line.strip_prefix("rename from ").or_else(|| line.strip_prefix("copy from ")) {
        f.old_path = Some(unquote(p));
        f.status = 'R';
    } else if let Some(p) = line.strip_prefix("rename to ").or_else(|| line.strip_prefix("copy to ")) {
        f.path = unquote(p);
    } else if line.starts_with("Binary files ") || line.starts_with("GIT binary patch") {
        f.binary = true;
    } else if let Some(p) = line.strip_prefix("--- a/") {
        if f.status == 'D' {
            f.path = unquote(p.trim_end_matches('\t'));
        }
    } else if let Some(p) = line.strip_prefix("+++ b/") {
        f.path = unquote(p.trim_end_matches('\t'));
    }
}

/// `@@ -138,9 +138,24 @@ script setup`.
fn parse_hunk_header(line: &str) -> Option<Hunk> {
    let rest = line.strip_prefix("@@ -")?;
    let (ranges, _) = rest.split_once(" @@")?;
    let (old, new) = ranges.split_once(" +")?;
    let range = |s: &str| -> Option<(u32, u32)> {
        match s.split_once(',') {
            Some((a, b)) => Some((a.parse().ok()?, b.parse().ok()?)),
            None => Some((s.parse().ok()?, 1)),
        }
    };
    let ((old_start, old_len), (new_start, new_len)) = (range(old)?, range(new)?);
    Some(Hunk { header: line.to_string(), old_start, old_len, new_start, new_len, lines: vec![] })
}

/// Rows for a split view: runs of deletions are paired with the additions that follow them.
pub fn side_by_side(h: &Hunk) -> Vec<(Option<&DiffLine>, Option<&DiffLine>)> {
    let mut rows = vec![];
    let mut i = 0;
    while i < h.lines.len() {
        let l = &h.lines[i];
        if l.kind == LineKind::Context {
            rows.push((Some(l), Some(l)));
            i += 1;
            continue;
        }
        let dels: Vec<_> = h.lines[i..].iter().take_while(|l| l.kind == LineKind::Del).collect();
        i += dels.len();
        let adds: Vec<_> = h.lines[i..].iter().take_while(|l| l.kind == LineKind::Add).collect();
        i += adds.len();
        for k in 0..dels.len().max(adds.len()) {
            rows.push((dels.get(k).copied(), adds.get(k).copied()));
        }
    }
    rows
}

/// Changes since the last commit (staged and unstaged), plus untracked files as all-added.
/// `ignore_ws` passes `-w`. A repo with no commit is diffed against the empty tree.
pub fn load(repo: &Path, ignore_ws: bool) -> Result<Vec<FileDiff>> {
    let root = git::toplevel(repo)?;
    let has_head = git::run(&root, &["rev-parse", "--verify", "-q", "HEAD"], None)?.ok;
    let base = if has_head { "HEAD" } else { EMPTY_TREE };
    let mut args = vec![
        "-c", "core.quotepath=off", "diff", base, "--no-color", "--no-ext-diff", "-M",
        "--src-prefix=a/", "--dst-prefix=b/",
    ];
    if ignore_ws {
        args.push("-w");
    }
    let out = git::run_ok(&root, &args, None)?;
    let mut files = parse_unified(&out.stdout_str());
    let list = git::run_ok(&root, &["ls-files", "--others", "--exclude-standard", "-z"], None)?;
    for p in list.stdout_str().split('\0').filter(|p| !p.is_empty()) {
        files.push(untracked(&root, p));
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

/// An untracked file as an all-added diff (binary or huge ones carry no hunks).
fn untracked(root: &Path, rel: &str) -> FileDiff {
    let mut f = FileDiff::new(rel.to_string());
    f.status = '?';
    let path = root.join(rel);
    let big = std::fs::metadata(&path).map(|m| m.len() > MAX_UNTRACKED).unwrap_or(false);
    let text = if big { None } else { std::fs::read(&path).ok().and_then(|b| String::from_utf8(b).ok()) };
    let Some(text) = text.filter(|t| !t.contains('\0')) else {
        f.binary = true;
        return f;
    };
    if text.is_empty() {
        return f;
    }
    let no_eol = !text.ends_with('\n');
    let mut parts: Vec<&str> = text.split('\n').collect();
    if !no_eol {
        parts.pop();
    }
    let n = parts.len() as u32;
    let last = parts.len().saturating_sub(1);
    let lines = parts
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let (text, cr) = l.strip_suffix('\r').map_or((*l, false), |t| (t, true));
            DiffLine {
                kind: LineKind::Add,
                old_no: None,
                new_no: Some(i as u32 + 1),
                text: text.to_string(),
                cr,
                no_eol: no_eol && i == last,
            }
        })
        .collect();
    f.added = n;
    f.hunks.push(Hunk {
        header: format!("@@ -0,0 +1,{n} @@"),
        old_start: 0,
        old_len: 0,
        new_start: 1,
        new_len: n,
        lines,
    });
    f
}

#[cfg(test)]
mod tests;
