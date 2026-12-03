//! Test helpers: throw-away git repos. Nothing here ever touches the nook repo itself.

use std::path::Path;

use tempfile::TempDir;

use super::git;

/// Run git in `dir` (a temp repo) and return its stdout; panics on failure.
pub fn git_in(dir: &Path, args: &[&str]) -> String {
    let out = git::run(dir, args, None).expect("git runs");
    assert!(out.ok, "git {args:?} failed: {}", out.stderr);
    out.stdout_str()
}

/// A new temp repo with these files committed, local identity set; `None` when git is missing.
pub fn temp_repo(files: &[(&str, &str)]) -> Option<TempDir> {
    if !git::available() {
        eprintln!("git not found: skipping");
        return None;
    }
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    git_in(p, &["init", "-q"]);
    git_in(p, &["config", "user.name", "Test User"]);
    git_in(p, &["config", "user.email", "test@example.com"]);
    git_in(p, &["config", "commit.gpgsign", "false"]);
    git_in(p, &["config", "core.autocrlf", "false"]);
    for (name, body) in files {
        std::fs::write(p.join(name), body).unwrap();
    }
    git_in(p, &["add", "-A"]);
    git_in(p, &["commit", "-q", "-m", "init"]);
    Some(dir)
}
