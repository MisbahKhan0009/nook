//! The one door to the machine. Every install step talks to this trait, so tests run the
//! whole backend against [`super::fake::FakeSystem`] and never touch the real registry,
//! profile, PATH or home folder.

use std::io;
use std::path::{Path, PathBuf};

use anyhow::Result;

/// What a finished command produced. `status` is -1 when it had no exit code.
#[derive(Debug, Clone, Default)]
pub struct RunOutput {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
}

pub trait System {
    // Registry, always under HKCU. `key` is relative to HKCU, e.g. `Software\Classes\x`.
    // An empty `name` is the key's `(Default)` value.
    fn set_string(&self, key: &str, name: &str, value: &str) -> Result<()>;
    fn get_string(&self, key: &str, name: &str) -> Option<String>;
    fn delete_tree(&self, key: &str) -> Result<()>;
    fn key_exists(&self, key: &str) -> bool;

    // The user `Path` (HKCU\Environment). Setting it also broadcasts `WM_SETTINGCHANGE`.
    fn get_user_path(&self) -> Option<String>;
    fn set_user_path(&self, value: &str) -> Result<()>;

    // Files. `write` creates missing parent folders.
    fn read(&self, path: &Path) -> io::Result<Vec<u8>>;
    fn write(&self, path: &Path, bytes: &[u8]) -> Result<()>;
    fn exists(&self, path: &Path) -> bool;
    fn copy(&self, from: &Path, to: &Path) -> Result<()>;
    fn remove(&self, path: &Path) -> Result<()>;
    /// Remove a folder only when it is empty; anything else is left alone, errors ignored.
    fn remove_dir_if_empty(&self, path: &Path);

    // Well-known places.
    fn home(&self) -> PathBuf;
    fn local_app_data(&self) -> PathBuf;
    /// PowerShell 7 `$PROFILE`: `<Documents>\PowerShell\Microsoft.PowerShell_profile.ps1`,
    /// with Documents taken from the known folder (it may live in OneDrive).
    fn profile_path(&self) -> PathBuf;
    /// The running nook executable.
    fn current_exe(&self) -> PathBuf;

    /// Run a program to completion. `Err` when it cannot be started (not installed).
    fn run(&self, cmd: &str, args: &[&str]) -> Result<RunOutput>;
    /// Where `name` is on PATH, if anywhere.
    fn which(&self, name: &str) -> Option<PathBuf>;
    /// Value names of the installed-fonts registry keys (HKCU and HKLM, read only).
    fn installed_fonts(&self) -> Vec<String>;
}

/// Text of a file, or `None` when it is missing or not UTF-8.
pub fn read_text(sys: &dyn System, path: &Path) -> Option<String> {
    String::from_utf8(sys.read(path).ok()?).ok()
}

/// `~/.nook/installed.json`.
pub fn record_path(sys: &dyn System) -> PathBuf {
    sys.home().join(".nook").join("installed.json")
}

/// `~/.nook/config.toml`.
pub fn config_path(sys: &dyn System) -> PathBuf {
    sys.home().join(".nook").join("config.toml")
}

/// `<path>.nook-bak`, the one-time backup next to a file nook edits.
pub fn backup_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".nook-bak");
    PathBuf::from(s)
}

/// Copy `path` to its `.nook-bak` once. Returns the backup path only when this call made it.
pub fn backup_once(sys: &dyn System, path: &Path) -> Result<Option<PathBuf>> {
    let bak = backup_path(path);
    if sys.exists(path) && !sys.exists(&bak) {
        sys.copy(path, &bak)?;
        return Ok(Some(bak));
    }
    Ok(None)
}
