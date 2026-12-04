//! `~/.nook/installed.json`: the ordered list of changes nook made to this PC. `nook uninstall`
//! replays it backwards, so it removes exactly what was added and nothing else.

use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::system::{System, read_text};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    /// A registry key nook created (HKCU, relative path). Undo deletes the tree.
    RegKey,
    /// A folder added to the user PATH. Undo removes that entry if still present.
    PathEntry,
    /// A whole file nook wrote. Undo restores `backup` if there is one, else deletes it.
    FileWrite,
    /// A part of a file nook edited (profile block, config line, Claude settings).
    FileBlock,
    /// A command nook ran (winget). Undo leaves its result and says so.
    Command,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Step id: claude, github, shell, explorer, path.
    pub step: String,
    pub kind: Kind,
    /// Registry key, PATH entry, file path or command line.
    pub target: String,
    /// A copy of the file as it was before nook, when nook made one in this change.
    pub backup: Option<String>,
    /// RFC 3339 time of the change.
    pub at: String,
    /// Kind-specific note (e.g. a profile block that added a line break before itself).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl Entry {
    pub fn new(step: &str, kind: Kind, target: &str) -> Self {
        Entry {
            step: step.into(),
            kind,
            target: target.into(),
            backup: None,
            at: chrono::Utc::now().to_rfc3339(),
            detail: None,
        }
    }

    pub fn backup(mut self, path: Option<&Path>) -> Self {
        self.backup = path.map(|p| p.to_string_lossy().into_owned());
        self
    }

    pub fn detail(mut self, d: &str) -> Self {
        self.detail = Some(d.into());
        self
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Record {
    pub entries: Vec<Entry>,
}

impl Record {
    /// Read the record; a missing file is an empty record.
    pub fn load(sys: &dyn System, path: &Path) -> Result<Record> {
        match read_text(sys, path) {
            None => Ok(Record::default()),
            Some(t) if t.trim().is_empty() => Ok(Record::default()),
            Some(t) => serde_json::from_str(&t).with_context(|| format!("{} is not valid JSON", path.display())),
        }
    }

    pub fn save(&self, sys: &dyn System, path: &Path) -> Result<()> {
        sys.write(path, (serde_json::to_string_pretty(self)? + "\n").as_bytes())
    }

    /// Append a change. A repeat of the same step, kind and target is kept once (the first
    /// entry holds the original backup).
    pub fn push(&mut self, e: Entry) {
        if !self.entries.iter().any(|x| x.step == e.step && x.kind == e.kind && x.target == e.target) {
            self.entries.push(e);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
