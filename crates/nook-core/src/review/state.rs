//! Reviewed state per repo: `~/.nook/review/<repo-hash>.json` holds, for each approved file, a
//! hash of its working-tree content. A file that changes again no longer matches: back to unreviewed.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::notes::Note;

/// What is written to the json file.
#[derive(Default, Serialize, Deserialize)]
pub(super) struct Saved {
    /// Repo-relative path -> content hash when approved (`deleted` for a removed file).
    #[serde(default)]
    pub approved: BTreeMap<String, String>,
    #[serde(default)]
    pub notes: Vec<Note>,
}

/// Approvals and notes of one repo. Every change is written to disk right away.
pub struct ReviewState {
    file: PathBuf,
    root: PathBuf,
    pub(super) data: Saved,
}

/// FNV-1a, 64 bit: small, stable across runs and platforms.
pub fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3))
}

/// Short stable id of a repo path (canonical, `/` separators, case-folded on Windows).
pub fn repo_hash(repo: &Path) -> String {
    let p = repo.canonicalize().unwrap_or_else(|_| repo.to_path_buf());
    let s = p.to_string_lossy();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s).replace('\\', "/");
    let s = if cfg!(windows) { s.to_lowercase() } else { s };
    format!("{:016x}", fnv1a(s.as_bytes()))[..12].to_string()
}

/// Hash of a working-tree file, `deleted` when it is gone.
pub fn content_hash(root: &Path, rel: &str) -> String {
    match std::fs::read(root.join(rel)) {
        Ok(b) => format!("{:016x}", fnv1a(&b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => "deleted".into(),
        Err(_) => "unreadable".into(),
    }
}

impl ReviewState {
    /// The state of `repo` kept in `dir` (the repo's json is created on the first change).
    pub fn open(dir: &Path, repo: &Path) -> Self {
        let root = repo.to_path_buf();
        let file = dir.join(format!("{}.json", repo_hash(&root)));
        let data = std::fs::read_to_string(&file)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Self { file, root, data }
    }

    /// `open` in `~/.nook/review`.
    pub fn open_default(repo: &Path) -> Self {
        Self::open(&crate::paths::review_dir(), repo)
    }

    /// Write to disk (done after every change; errors from those are ignored, call this to see them).
    pub fn save(&self) -> Result<()> {
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        let tmp = self.file.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&self.data)?)?;
        std::fs::rename(&tmp, &self.file).with_context(|| format!("writing {}", self.file.display()))
    }

    /// Approved, and not changed since.
    pub fn is_reviewed(&self, file: &str) -> bool {
        self.data.approved.get(file).is_some_and(|h| *h == content_hash(&self.root, file))
    }

    pub fn approve(&mut self, file: &str) {
        let h = content_hash(&self.root, file);
        self.data.approved.insert(file.to_string(), h);
        let _ = self.save();
    }

    pub fn unapprove(&mut self, file: &str) {
        if self.data.approved.remove(file).is_some() {
            let _ = self.save();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approval_follows_content() {
        let repo = tempfile::tempdir().unwrap();
        let store = tempfile::tempdir().unwrap();
        let f = repo.path().join("a.txt");
        std::fs::write(&f, "one").unwrap();
        let mut st = ReviewState::open(store.path(), repo.path());
        assert!(!st.is_reviewed("a.txt"));
        st.approve("a.txt");
        assert!(st.is_reviewed("a.txt"));
        // reopened from disk
        let st2 = ReviewState::open(store.path(), repo.path());
        assert!(st2.is_reviewed("a.txt"));
        // changed again -> unreviewed
        std::fs::write(&f, "two").unwrap();
        assert!(!st.is_reviewed("a.txt"));
        st.approve("a.txt");
        assert!(st.is_reviewed("a.txt"));
        st.unapprove("a.txt");
        assert!(!st.is_reviewed("a.txt"));
    }

    #[test]
    fn deleted_files_can_be_approved() {
        let repo = tempfile::tempdir().unwrap();
        let store = tempfile::tempdir().unwrap();
        let mut st = ReviewState::open(store.path(), repo.path());
        st.approve("gone.txt");
        assert!(st.is_reviewed("gone.txt"));
        std::fs::write(repo.path().join("gone.txt"), "back").unwrap();
        assert!(!st.is_reviewed("gone.txt"));
    }

    #[test]
    fn hash_is_stable_and_per_repo() {
        assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c);
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        assert_eq!(repo_hash(a.path()), repo_hash(a.path()));
        assert_ne!(repo_hash(a.path()), repo_hash(b.path()));
        assert_eq!(repo_hash(a.path()).len(), 12);
    }
}
