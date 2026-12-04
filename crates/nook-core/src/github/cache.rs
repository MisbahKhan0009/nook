//! `~/.nook/repos-cache.json`: owners and repos from the last fetch, shown instantly while a
//! background refresh runs. The caller passes the path.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::repos::{Owner, Repo};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cache {
    /// Unix milliseconds of the fetch.
    pub fetched_ms: u64,
    pub owners: Vec<Owner>,
    pub repos: BTreeMap<String, Vec<Repo>>,
}

/// Load the cache; a missing or corrupt file is an empty cache.
pub fn load(path: &Path) -> Cache {
    fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// Save atomically (temp file, then rename).
pub fn save(path: &Path, cache: &Cache) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(cache)?)?;
    fs::rename(&tmp, path).with_context(|| format!("replace {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::repos::OwnerKind;

    fn sample() -> Cache {
        let repo = Repo {
            owner: "alice".into(),
            name: "tool".into(),
            description: "A tool".into(),
            language: Some("Rust".into()),
            private: false,
            updated_at: "2026-10-06T21:59:42Z".into(),
            default_branch: Some("main".into()),
            url: "https://github.com/alice/tool".into(),
        };
        Cache {
            fetched_ms: 1_700_000_000_000,
            owners: vec![Owner { login: "alice".into(), kind: OwnerKind::User, account: "alice".into() }],
            repos: BTreeMap::from([("alice".to_string(), vec![repo])]),
        }
    }

    #[test]
    fn round_trip_creates_dirs_and_leaves_no_temp() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub").join("repos-cache.json");
        save(&path, &sample()).unwrap();
        save(&path, &sample()).unwrap(); // overwrite works
        assert_eq!(load(&path), sample());
        assert!(!path.with_extension("json.tmp").exists());
    }

    #[test]
    fn missing_or_corrupt_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.json");
        assert_eq!(load(&path), Cache::default());
        fs::write(&path, "{not json").unwrap();
        assert_eq!(load(&path), Cache::default());
    }
}
