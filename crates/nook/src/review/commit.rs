//! Commit the reviewed files with the user's own git identity, and optionally push.
//! Never `--no-verify`, never `-c user.*`, never `--author`: hook failures are returned in full.

use std::path::Path;

use anyhow::{Result, bail};

use super::diff::FileDiff;
use super::git;

#[derive(Debug)]
pub struct CommitResult {
    /// Short hash of the new commit.
    pub hash: String,
    /// What `git commit` printed.
    pub output: String,
}

/// What nook types into Claude to get a message to put in the commit box.
pub fn draft_request() -> &'static str {
    "Draft a commit message for the current changes. Reply with only the message, no code fences."
}

/// Trim the message and drop `Co-Authored-By:` lines (any case) and trailing blank lines.
pub fn clean_message(msg: &str) -> String {
    let kept: Vec<&str> = msg
        .lines()
        .filter(|l| !l.trim_start().to_ascii_lowercase().starts_with("co-authored-by:"))
        .collect();
    kept.join("\n").trim().to_string()
}

/// The commit message out of Claude's reply: the first fenced block if there is one, else the
/// whole reply; code fences and quotes around it are stripped.
pub fn extract_draft(last_assistant_message: &str) -> String {
    let text = last_assistant_message.replace("\r\n", "\n");
    let mut fenced: Vec<&str> = vec![];
    let mut inside = false;
    let mut seen_block = false;
    for l in text.lines() {
        if l.trim_start().starts_with("```") {
            if inside {
                seen_block = true;
            }
            inside = !inside;
            if seen_block {
                break;
            }
        } else if inside {
            fenced.push(l);
        }
    }
    let body = if seen_block {
        fenced.join("\n")
    } else {
        // no complete block: just drop any stray fence lines
        text.lines().filter(|l| !l.trim_start().starts_with("```")).collect::<Vec<_>>().join("\n")
    };
    let body = body.trim();
    for q in ['"', '\'', '`'] {
        if body.len() > 1 && body.starts_with(q) && body.ends_with(q) {
            return body[1..body.len() - 1].trim().to_string();
        }
    }
    body.to_string()
}

/// The paths to commit for these files: a rename also needs its old path (the deletion).
pub fn paths_for(files: &[&FileDiff]) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for f in files {
        v.extend(f.old_path.iter().cloned());
        v.push(f.path.clone());
    }
    v.dedup();
    v
}

/// Stage `files` and commit exactly those (other staged files stay staged, out of the commit).
pub fn commit(repo: &Path, files: &[String], msg: &str) -> Result<CommitResult> {
    let msg = clean_message(msg);
    if msg.is_empty() {
        bail!("the commit message is empty");
    }
    if files.is_empty() {
        bail!("no files to commit");
    }
    let root = git::toplevel(repo)?;
    let pathspec = |head: &[&'static str]| -> Vec<String> {
        let mut v: Vec<String> = head.iter().map(|s| s.to_string()).collect();
        v.push("--".into());
        v.extend(files.iter().cloned());
        v
    };
    // `-A` with a pathspec stages new, changed and deleted files alike.
    let add = pathspec(&["add", "-A"]);
    let add: Vec<&str> = add.iter().map(String::as_str).collect();
    git::run_ok(&root, &add, None)?;
    // The message goes through stdin: no quoting problems, any length.
    let com = pathspec(&["commit", "--only", "-F", "-"]);
    let com: Vec<&str> = com.iter().map(String::as_str).collect();
    let out = git::run(&root, &com, Some(msg.as_bytes()))?;
    if !out.ok {
        bail!("{}", out.message());
    }
    let hash = git::run(&root, &["rev-parse", "--short", "HEAD"], None)?.stdout_str().trim().to_string();
    Ok(CommitResult { hash, output: out.combined() })
}

/// `git push` as the repo's config says. No force; fails when the branch has no upstream.
pub fn push(repo: &Path) -> Result<String> {
    let root = git::toplevel(repo)?;
    let up = git::run(&root, &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"], None)?;
    if !up.ok {
        bail!("this branch has no upstream: run `git push -u <remote> <branch>` once yourself");
    }
    let out = git::run(&root, &["push"], None)?;
    if !out.ok {
        bail!("{}", out.message());
    }
    Ok(out.combined())
}

#[cfg(test)]
mod tests {
    use super::super::testutil::{git_in, temp_repo};
    use super::*;

    #[test]
    fn clean_message_drops_trailers() {
        let m = "feat: add x\n\nbody line\n\nCo-Authored-By: Claude <a@b>\nco-authored-by: Other <c@d>\n\n";
        assert_eq!(clean_message(m), "feat: add x\n\nbody line");
        assert_eq!(clean_message("  fix: y  \n"), "fix: y");
        assert_eq!(clean_message("Co-authored-by: x"), "");
    }

    #[test]
    fn extract_draft_strips_fences_and_quotes() {
        assert_eq!(extract_draft("feat(x): add y\n\nlonger body"), "feat(x): add y\n\nlonger body");
        assert_eq!(extract_draft("```\nfix: z\n```"), "fix: z");
        assert_eq!(extract_draft("```text\nfix: z\n\nbody\n```\n"), "fix: z\n\nbody");
        assert_eq!(extract_draft("Here you go:\n```\nfix: z\n```\nHope that helps"), "fix: z");
        assert_eq!(extract_draft("\"fix: z\""), "fix: z");
        assert_eq!(extract_draft("```\nfix: z"), "fix: z");
        assert!(draft_request().contains("only the message"));
    }

    #[test]
    fn commits_only_the_given_files_and_cleans_the_message() {
        let Some(r) = temp_repo(&[("a.txt", "a\n"), ("b.txt", "b\n"), ("gone.txt", "g\n")]) else { return };
        let p = r.path();
        std::fs::write(p.join("a.txt"), "a2\n").unwrap();
        std::fs::write(p.join("b.txt"), "b2\n").unwrap();
        std::fs::write(p.join("new.txt"), "n\n").unwrap();
        std::fs::remove_file(p.join("gone.txt")).unwrap();
        // b.txt is staged by the user but not reviewed: it must stay out of the commit
        git_in(p, &["add", "b.txt"]);
        let files: Vec<String> = ["a.txt", "new.txt", "gone.txt"].map(String::from).to_vec();
        let res = commit(p, &files, "feat: reviewed\n\nCo-Authored-By: Claude <x@y>\n").unwrap();
        assert!(!res.hash.is_empty());
        let shown = git_in(p, &["show", "--stat", "--format=%an <%ae>%n%B", "HEAD"]);
        assert!(shown.contains("a.txt") && shown.contains("new.txt") && shown.contains("gone.txt"), "{shown}");
        assert!(!shown.contains("b.txt"), "{shown}");
        assert!(!shown.to_lowercase().contains("co-authored-by"), "{shown}");
        assert!(shown.contains("Test User <test@example.com>"), "{shown}");
        // b.txt still pending
        assert_eq!(git_in(p, &["status", "--porcelain"]).trim(), "M  b.txt");
    }

    #[test]
    fn hook_failure_is_returned_in_full() {
        let Some(r) = temp_repo(&[("a.txt", "a\n")]) else { return };
        let p = r.path();
        let hook = p.join(".git").join("hooks").join("commit-msg");
        std::fs::write(&hook, "#!/bin/sh\necho 'subject may not be empty-ish' >&2\nexit 1\n").unwrap();
        std::fs::write(p.join("a.txt"), "a2\n").unwrap();
        let before = git_in(p, &["rev-parse", "HEAD"]);
        let err = commit(p, &["a.txt".into()], "bad").unwrap_err().to_string();
        assert!(err.contains("subject may not be empty-ish"), "{err}");
        assert_eq!(git_in(p, &["rev-parse", "HEAD"]), before);
        assert!(commit(p, &["a.txt".into()], "  ").is_err());
        assert!(commit(p, &[], "x").is_err());
    }

    #[test]
    fn push_needs_an_upstream_then_pushes_to_a_temp_bare_remote() {
        let Some(r) = temp_repo(&[("a.txt", "a\n")]) else { return };
        let p = r.path();
        assert!(push(p).unwrap_err().to_string().contains("no upstream"));
        let bare = tempfile::tempdir().unwrap();
        git_in(bare.path(), &["init", "--bare", "-q"]);
        git_in(p, &["remote", "add", "origin", &bare.path().to_string_lossy()]);
        let branch = git_in(p, &["rev-parse", "--abbrev-ref", "HEAD"]);
        git_in(p, &["push", "-u", "origin", branch.trim()]);
        std::fs::write(p.join("a.txt"), "a2\n").unwrap();
        commit(p, &["a.txt".into()], "fix: second").unwrap();
        push(p).unwrap();
        let remote = git_in(bare.path(), &["log", "--format=%s", "-1", branch.trim()]);
        assert_eq!(remote.trim(), "fix: second");
    }
}
