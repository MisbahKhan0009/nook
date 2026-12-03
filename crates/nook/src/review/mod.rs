//! Review backend (Phase 4): the diff since the last commit, reviewed state, notes, reverting a
//! hunk, and committing the reviewed files. No UI here; the app wires these into the Review tab.

#![allow(dead_code)]

pub mod apply;
pub mod commit;
pub mod diff;
pub mod git;
pub mod notes;
pub mod state;
#[cfg(test)]
mod testutil;

use std::path::Path;

use anyhow::Result;

#[allow(unused_imports)]
pub use diff::{DiffLine, FileDiff, Hunk, LineKind};
#[allow(unused_imports)]
pub use notes::{Note, notes_prompt};
pub use state::ReviewState;

/// The files changed since the last commit.
pub struct Review {
    pub files: Vec<FileDiff>,
}

impl Review {
    pub fn load(repo: &Path, ignore_ws: bool) -> Result<Self> {
        Ok(Self { files: diff::load(repo, ignore_ws)? })
    }

    /// `(files, added, removed)` for the top bar: `n files · +a -b`.
    pub fn summary(&self) -> (usize, u32, u32) {
        let (a, r) = self.files.iter().fold((0, 0), |(a, r), f| (a + f.added, r + f.removed));
        (self.files.len(), a, r)
    }

    /// Files not approved (or changed since): the amber `review ●n` badge.
    pub fn unreviewed_count(&self, state: &ReviewState) -> usize {
        self.files.iter().filter(|f| !state.is_reviewed(&f.path)).count()
    }

    /// The files to commit: approved and unchanged since.
    pub fn reviewed<'a>(&'a self, state: &ReviewState) -> Vec<&'a FileDiff> {
        self.files.iter().filter(|f| state.is_reviewed(&f.path)).collect()
    }
}

/// The current branch name; `None` outside a repo (or on a detached HEAD).
pub fn branch(repo: &Path) -> Option<String> {
    let out = git::run(repo, &["branch", "--show-current"], None).ok()?;
    let name = out.stdout_str().trim().to_string();
    (out.ok && !name.is_empty()).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::testutil::temp_repo;
    use super::*;

    #[test]
    fn review_summary_and_badge() {
        let Some(r) = temp_repo(&[("a.txt", "1\n2\n"), ("b.txt", "x\n")]) else { return };
        std::fs::write(r.path().join("a.txt"), "1\n2\n3\n").unwrap();
        std::fs::remove_file(r.path().join("b.txt")).unwrap();
        std::fs::write(r.path().join("n.txt"), "p\nq\n").unwrap();
        let store = tempfile::tempdir().unwrap();
        let mut st = ReviewState::open(store.path(), r.path());
        let rv = Review::load(r.path(), false).unwrap();
        assert_eq!(rv.summary(), (3, 3, 1));
        assert_eq!(rv.unreviewed_count(&st), 3);
        st.approve("a.txt");
        assert_eq!(rv.unreviewed_count(&st), 2);
        assert_eq!(rv.reviewed(&st).len(), 1);
        assert!(branch(r.path()).is_some());
    }
}
