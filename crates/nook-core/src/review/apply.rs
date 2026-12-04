//! Revert one hunk: build a one-hunk patch and `git apply -R` it (checked first).

use std::path::Path;

use anyhow::{Result, bail};

use super::diff::{FileDiff, Hunk, LineKind};
use super::git;

/// A valid git patch holding only `hunk` of `file`.
pub fn hunk_patch(file: &FileDiff, hunk: &Hunk) -> String {
    let p = &file.path;
    let mut s = format!("diff --git a/{p} b/{p}\n");
    match file.status {
        'A' => s.push_str(&format!("new file mode 100644\n--- /dev/null\n+++ b/{p}\n")),
        'D' => s.push_str(&format!("deleted file mode 100644\n--- a/{p}\n+++ /dev/null\n")),
        _ => s.push_str(&format!("--- a/{p}\n+++ b/{p}\n")),
    }
    s.push_str(&hunk.header);
    s.push('\n');
    for l in &hunk.lines {
        s.push(match l.kind {
            LineKind::Context => ' ',
            LineKind::Add => '+',
            LineKind::Del => '-',
        });
        s.push_str(&l.text);
        if l.cr {
            s.push('\r');
        }
        s.push('\n');
        if l.no_eol {
            s.push_str("\\ No newline at end of file\n");
        }
    }
    s
}

/// Whether the hunk of this file may be reverted at all.
pub fn can_revert(file: &FileDiff) -> Result<()> {
    if file.status == '?' {
        bail!("{} is untracked: nook never deletes it this way", file.path);
    }
    if file.binary {
        bail!("{} is binary: it cannot be reverted by hunk", file.path);
    }
    Ok(())
}

/// Does the reversed patch apply cleanly to the working tree? (`git apply -R --check`)
pub fn check_revert(repo: &Path, patch: &str) -> Result<()> {
    apply(repo, &["apply", "-R", "--check", "-"], patch)
}

/// Undo the patch in the working tree (`git apply -R`).
pub fn revert(repo: &Path, patch: &str) -> Result<()> {
    apply(repo, &["apply", "-R", "-"], patch)
}

fn apply(repo: &Path, args: &[&str], patch: &str) -> Result<()> {
    let root = git::toplevel(repo)?;
    let out = git::run(&root, args, Some(patch.as_bytes()))?;
    if !out.ok {
        bail!("{}", out.message());
    }
    Ok(())
}

/// Check, then revert, `hunk` of `file`; refuses untracked and binary files.
pub fn revert_hunk(repo: &Path, file: &FileDiff, hunk: &Hunk) -> Result<()> {
    can_revert(file)?;
    let patch = hunk_patch(file, hunk);
    check_revert(repo, &patch)?;
    revert(repo, &patch)
}

#[cfg(test)]
mod tests {
    use super::super::diff;
    use super::super::testutil::temp_repo;
    use super::*;

    fn numbered(n: usize, tweak: &[(usize, &str)]) -> String {
        (1..=n)
            .map(|i| tweak.iter().find(|t| t.0 == i).map_or(format!("line {i}"), |t| t.1.to_string()))
            .collect::<Vec<_>>()
            .join("\n")
            + "\n"
    }

    #[test]
    fn revert_one_of_two_hunks() {
        let Some(r) = temp_repo(&[("f.txt", &numbered(40, &[]))]) else { return };
        std::fs::write(r.path().join("f.txt"), numbered(40, &[(3, "THREE"), (35, "THIRTY-FIVE")])).unwrap();
        let files = diff::load(r.path(), false).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].hunks.len(), 2);
        // revert the first hunk only
        revert_hunk(r.path(), &files[0], &files[0].hunks[0]).unwrap();
        let now = std::fs::read_to_string(r.path().join("f.txt")).unwrap();
        assert_eq!(now, numbered(40, &[(35, "THIRTY-FIVE")]));
        // the reverted hunk is gone from the diff
        assert_eq!(diff::load(r.path(), false).unwrap()[0].hunks.len(), 1);
    }

    #[test]
    fn revert_second_hunk_with_first_still_present() {
        let Some(r) = temp_repo(&[("f.txt", &numbered(40, &[]))]) else { return };
        std::fs::write(r.path().join("f.txt"), numbered(40, &[(3, "THREE"), (35, "THIRTY-FIVE")])).unwrap();
        let files = diff::load(r.path(), false).unwrap();
        revert_hunk(r.path(), &files[0], &files[0].hunks[1]).unwrap();
        let now = std::fs::read_to_string(r.path().join("f.txt")).unwrap();
        assert_eq!(now, numbered(40, &[(3, "THREE")]));
    }

    #[test]
    fn stale_patch_fails_the_check_and_changes_nothing() {
        let Some(r) = temp_repo(&[("f.txt", &numbered(10, &[]))]) else { return };
        std::fs::write(r.path().join("f.txt"), numbered(10, &[(5, "FIVE")])).unwrap();
        let files = diff::load(r.path(), false).unwrap();
        let patch = hunk_patch(&files[0], &files[0].hunks[0]);
        // the user edits that very line meanwhile
        std::fs::write(r.path().join("f.txt"), numbered(10, &[(5, "SOMETHING ELSE")])).unwrap();
        assert!(check_revert(r.path(), &patch).is_err());
        assert!(revert_hunk(r.path(), &files[0], &files[0].hunks[0]).is_err());
        let now = std::fs::read_to_string(r.path().join("f.txt")).unwrap();
        assert_eq!(now, numbered(10, &[(5, "SOMETHING ELSE")]));
    }

    #[test]
    fn crlf_and_no_newline_files_revert() {
        let Some(r) = temp_repo(&[("c.txt", "a\r\nb\r\nc")]) else { return };
        std::fs::write(r.path().join("c.txt"), "a\r\nB\r\nc").unwrap();
        let files = diff::load(r.path(), false).unwrap();
        revert_hunk(r.path(), &files[0], &files[0].hunks[0]).unwrap();
        assert_eq!(std::fs::read_to_string(r.path().join("c.txt")).unwrap(), "a\r\nb\r\nc");
    }

    #[test]
    fn untracked_and_binary_are_refused() {
        let Some(r) = temp_repo(&[("f.txt", "x\n")]) else { return };
        std::fs::write(r.path().join("new.txt"), "hi\n").unwrap();
        let files = diff::load(r.path(), false).unwrap();
        let new = files.iter().find(|f| f.path == "new.txt").unwrap();
        assert_eq!(new.status, '?');
        assert!(revert_hunk(r.path(), new, &new.hunks[0]).is_err());
        assert!(r.path().join("new.txt").exists());
        let mut bin = new.clone();
        bin.status = 'M';
        bin.binary = true;
        assert!(can_revert(&bin).is_err());
    }
}
