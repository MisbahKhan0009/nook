//! The install steps. Each knows whether it is already done (`check`), exactly what it would
//! change (`plan`), and how to do it (`apply`, which records every change). Undo is driven by
//! the record (`install::undo`), not by the step.

use std::path::Path;

use anyhow::Result;

use super::record::{Entry, Kind, Record};
use super::system::{System, backup_path};

pub mod claude;
pub mod explorer;
pub mod fragment;
pub mod github;
pub mod path;
pub mod shell;

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum StepId {
    Claude,
    Github,
    Shell,
    Explorer,
    Path,
}

impl StepId {
    pub const ALL: [StepId; 5] = [StepId::Claude, StepId::Github, StepId::Shell, StepId::Explorer, StepId::Path];

    pub fn as_str(self) -> &'static str {
        match self {
            StepId::Claude => "claude",
            StepId::Github => "github",
            StepId::Shell => "shell",
            StepId::Explorer => "explorer",
            StepId::Path => "path",
        }
    }
}

/// Where a step stands on this PC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Done,
    Todo,
    /// Some of it is in place; the text says what is missing.
    Partial(String),
}

pub trait Step {
    fn id(&self) -> StepId;
    fn title(&self) -> &'static str;
    fn check(&self, sys: &dyn System) -> Status;
    /// The exact changes `apply` would make, one per line. Nothing is changed.
    fn plan(&self, sys: &dyn System) -> Vec<String>;
    /// Make the changes, recording each one. Returns what was done (empty when already done).
    fn apply(&self, sys: &dyn System, rec: &mut Record) -> Result<Vec<String>>;
}

/// Choices the caller makes before steps are built.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Where `gh repo clone` puts new clones. `None` keeps whatever the config has.
    pub clone_dir: Option<String>,
}

pub fn build(id: StepId, opts: &Options) -> Box<dyn Step> {
    match id {
        StepId::Claude => Box::new(claude::Claude),
        StepId::Github => Box::new(github::Github { clone_dir: opts.clone_dir.clone() }),
        StepId::Shell => Box::new(shell::Shell::default()),
        StepId::Explorer => Box::new(explorer::Explorer),
        StepId::Path => Box::new(path::PathStep),
    }
}

pub fn all(opts: &Options) -> Vec<Box<dyn Step>> {
    StepId::ALL.iter().map(|&id| build(id, opts)).collect()
}

/// Write a whole file nook owns. A different file already there is backed up once and the
/// backup recorded, so undo can put it back. Returns false when it already had these bytes.
pub fn write_tracked(sys: &dyn System, rec: &mut Record, step: StepId, path: &Path, bytes: &[u8]) -> Result<bool> {
    if sys.read(path).ok().as_deref() == Some(bytes) {
        return Ok(false);
    }
    let bak = backup_path(path);
    let backup = if sys.exists(path) && !sys.exists(&bak) {
        sys.copy(path, &bak)?;
        Some(bak.as_path())
    } else {
        None
    };
    sys.write(path, bytes)?;
    rec.push(Entry::new(step.as_str(), Kind::FileWrite, &path.to_string_lossy()).backup(backup));
    Ok(true)
}
