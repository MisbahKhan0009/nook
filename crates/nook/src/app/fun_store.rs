//! Files of the Fun tab in `~/.nook/games/`: one save per game, the list index and the records.
//! Writes are atomic (temp file, then rename). Unreadable or corrupt files count as "no file".

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use nook_games::Level;
use serde::{Deserialize, Serialize};

/// `<id>.json`: everything needed to continue a game.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SaveFile {
    pub seed: u64,
    pub level: Level,
    pub started_ms: i64,
    pub played_ms: u64,
    pub state: serde_json::Value,
}

/// One game's line in `index.json`, so the list needs no game loaded.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexEntry {
    pub status: String,
    pub started_ms: i64,
    pub played_ms: u64,
}

/// One game's line in `records.json`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    #[serde(default)]
    pub won: u32,
    #[serde(default)]
    pub lost: u32,
    #[serde(default)]
    pub draw: u32,
    #[serde(default)]
    pub best: u64,
}

pub type Index = BTreeMap<String, IndexEntry>;
pub type Records = BTreeMap<String, Record>;

/// The games folder. `None` (headless snapshots) reads nothing and writes nothing.
#[derive(Clone, Debug)]
pub struct FunStore {
    dir: Option<PathBuf>,
}

impl FunStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir: Some(dir) }
    }

    pub fn disabled() -> Self {
        Self { dir: None }
    }

    /// `~/.nook/games`
    pub fn default_dir() -> PathBuf {
        crate::paths::nook_dir().join("games")
    }

    fn file(&self, name: &str) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(name))
    }

    fn read<T: serde::de::DeserializeOwned>(&self, name: &str) -> Option<T> {
        let text = fs::read_to_string(self.file(name)?).ok()?;
        serde_json::from_str(&text).ok()
    }

    fn write<T: Serialize>(&self, name: &str, value: &T) -> io::Result<()> {
        let Some(path) = self.file(name) else { return Ok(()) };
        let text = serde_json::to_string(value).map_err(io::Error::other)?;
        write_atomic(&path, text.as_bytes())
    }

    pub fn load_save(&self, id: &str) -> Option<SaveFile> {
        self.read(&format!("{id}.json"))
    }

    pub fn write_save(&self, id: &str, save: &SaveFile) -> io::Result<()> {
        self.write(&format!("{id}.json"), save)
    }

    pub fn load_index(&self) -> Index {
        self.read("index.json").unwrap_or_default()
    }

    pub fn write_index(&self, index: &Index) -> io::Result<()> {
        self.write("index.json", index)
    }

    pub fn load_records(&self) -> Records {
        self.read("records.json").unwrap_or_default()
    }

    pub fn write_records(&self, records: &Records) -> io::Result<()> {
        self.write("records.json", records)
    }
}

/// Write `bytes` to a temp file next to `path`, then rename it over `path`.
fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}
