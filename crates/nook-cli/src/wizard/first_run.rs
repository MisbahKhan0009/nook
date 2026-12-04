//! First run: the wizard shows before the launcher when nook has never been set up and
//! never seen the wizard. Paths are injected so tests use a temp folder.

use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Paths {
    /// `~/.nook/installed.json`: the record `nook setup` writes.
    pub installed: PathBuf,
    /// `~/.nook/config.toml`.
    pub config: PathBuf,
    /// `~/.nook/setup-seen`: written when the wizard closes in any way.
    pub seen: PathBuf,
}

impl Paths {
    pub fn real() -> Paths {
        let dir = crate::paths::nook_dir();
        Paths { installed: dir.join("installed.json"), config: dir.join("config.toml"), seen: dir.join("setup-seen") }
    }
}

/// True when bare `nook` should show the wizard first.
pub fn needed(p: &Paths) -> bool {
    !p.installed.exists() && !p.config.exists() && !p.seen.exists()
}

/// Remember that the wizard was shown, so it never opens by itself again.
pub fn mark_seen(p: &Paths) {
    if let Some(dir) = p.seen.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&p.seen, "1\n");
}
