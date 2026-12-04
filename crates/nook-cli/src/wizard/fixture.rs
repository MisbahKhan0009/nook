//! A wizard with fixed data for `nook dev snapshot --screen setup`. It touches nothing: the
//! system is `Inert`, no worker starts, and the view reads only what is set here.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Result, bail};

use super::login::NoLogin;
use super::{GITHUB, GhInfo, Item, ItemId, LoginState, WizEnv, Wizard};
use crate::github::accounts::Account;
use crate::install::system::{RunOutput, System};
use crate::ui::{CheckState, StepState};

/// A machine that has nothing and changes nothing.
pub struct Inert;

impl System for Inert {
    fn set_string(&self, _: &str, _: &str, _: &str) -> Result<()> {
        bail!("inert system")
    }
    fn get_string(&self, _: &str, _: &str) -> Option<String> {
        None
    }
    fn delete_tree(&self, _: &str) -> Result<()> {
        bail!("inert system")
    }
    fn key_exists(&self, _: &str) -> bool {
        false
    }
    fn get_user_path(&self) -> Option<String> {
        None
    }
    fn set_user_path(&self, _: &str) -> Result<()> {
        bail!("inert system")
    }
    fn read(&self, _: &Path) -> io::Result<Vec<u8>> {
        Err(io::Error::from(io::ErrorKind::NotFound))
    }
    fn write(&self, _: &Path, _: &[u8]) -> Result<()> {
        bail!("inert system")
    }
    fn exists(&self, _: &Path) -> bool {
        false
    }
    fn copy(&self, _: &Path, _: &Path) -> Result<()> {
        bail!("inert system")
    }
    fn remove(&self, _: &Path) -> Result<()> {
        bail!("inert system")
    }
    fn remove_dir_if_empty(&self, _: &Path) {}
    fn home(&self) -> PathBuf {
        PathBuf::new()
    }
    fn local_app_data(&self) -> PathBuf {
        PathBuf::new()
    }
    fn profile_path(&self) -> PathBuf {
        PathBuf::new()
    }
    fn current_exe(&self) -> PathBuf {
        PathBuf::new()
    }
    fn run(&self, _: &str, _: &[&str]) -> Result<RunOutput> {
        bail!("inert system")
    }
    fn which(&self, _: &str) -> Option<PathBuf> {
        None
    }
    fn installed_fonts(&self) -> Vec<String> {
        Vec::new()
    }
}

pub fn inert_env() -> WizEnv {
    WizEnv {
        sys: Arc::new(Inert),
        login: Arc::new(NoLogin),
        notify: Arc::new(|_| {}),
        write_raw: Arc::new(|_| {}),
        open_url: Arc::new(|_| {}),
        default_clone_dir: String::new(),
    }
}

/// The GitHub step as in the design: one connected account `alice`, a sign-in waiting with the
/// code `F3KD-82QA`, spinner frame 0, clone folder `D:\projects\`.
pub fn snapshot_github() -> Wizard {
    let mut w = Wizard::bare(inert_env());
    w.step = GITHUB;
    for (i, status) in [(0, "ready"), (1, "claude found")] {
        w.rows[i].state = StepState::Done;
        w.rows[i].status = status.into();
    }
    w.rows[GITHUB].state = StepState::Current;
    w.gh = GhInfo::List(vec![Account { login: "alice".into(), active: true }]);
    w.login = LoginState::Running { id: 1, code: Some("F3KD-82QA".into()), copied: false };
    w.clone_dir = "D:\\projects\\".into();
    w.clone_cursor = w.clone_dir.chars().count();
    w.items.push(Item {
        id: ItemId::CloneDir,
        label: "Save the clone folder".into(),
        detail: "adds clone_dir to config.toml".into(),
        checked: true,
        state: CheckState::Todo,
    });
    w
}
