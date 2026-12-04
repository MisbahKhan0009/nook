//! The full-screen setup wizard (design/Setup.dc.html, PLAN 8.10). `Wizard` is the model:
//! keys go in, a `SetupView` comes out (drawn by `ui::setup`), and slow work (applying a step,
//! the GitHub sign-in, reading accounts) runs on threads that report `WizEvent`s through an
//! injected callback. Everything outside the process goes through `install::System` and
//! `Login`, so tests use `FakeSystem` and a fake `gh`.
#![allow(dead_code)]

mod data;
mod flow;
mod github;
mod view;

pub mod first_run;
pub mod fixture;
pub mod login;
pub mod run;

#[cfg(test)]
mod tests;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use crate::github::accounts::Account;
use crate::install::system::System;
use crate::ui::{CheckState, StepRow};

use login::Login;

pub type Sys = Arc<dyn System + Send + Sync>;

pub const STEP_NAMES: [&str; 6] = ["welcome", "claude code", "github accounts", "shell and prompt", "explorer menu", "done"];
pub const WELCOME: usize = 0;
pub const CLAUDE: usize = 1;
pub const GITHUB: usize = 2;
pub const SHELL: usize = 3;
pub const EXPLORER: usize = 4;
pub const DONE: usize = 5;

/// What a key did, for whoever hosts the wizard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    None,
    /// `esc` on the first step: leave the wizard.
    Close,
    /// `enter` on the last step: leave and open the launcher.
    Finished,
    /// Ctrl+Q.
    Quit,
}

/// Reports from worker threads, delivered to `Wizard::on_event` on the UI thread.
#[derive(Debug)]
pub enum WizEvent {
    /// `gh` accounts (`None`: `gh` is not installed).
    Accounts(Option<Vec<Account>>),
    /// What each step would change: (title, plan lines joined).
    Overview(Vec<(String, String)>),
    LoginCode { id: u64, code: String },
    LoginDone { id: u64, result: Result<i32, String> },
    Applied { step: usize, lines: Vec<String>, error: Option<String> },
}

pub type Notify = Arc<dyn Fn(WizEvent) + Send + Sync>;

/// Everything outside the process the wizard touches.
#[derive(Clone)]
pub struct WizEnv {
    pub sys: Sys,
    pub login: Arc<dyn Login>,
    pub notify: Notify,
    /// Raw bytes to the terminal (the OSC 52 copy sequence).
    pub write_raw: Arc<dyn Fn(&str) + Send + Sync>,
    /// Open a URL in the default browser.
    pub open_url: Arc<dyn Fn(&str) + Send + Sync>,
    /// Where new clones go when the config has no `clone_dir`.
    pub default_clone_dir: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ItemId {
    ClaudeHooks,
    CloneDir,
    Starship,
    Prompt,
    Scheme,
    Explorer,
    Path,
}

#[derive(Clone, Debug)]
pub(crate) struct Item {
    pub id: ItemId,
    pub label: String,
    pub detail: String,
    pub checked: bool,
    pub state: CheckState,
}

#[derive(Clone, Debug)]
pub(crate) enum Phase {
    /// Choosing.
    Edit,
    /// The exact plan is shown; `enter` again applies.
    Confirm(Vec<String>),
    Applying,
    Result { lines: Vec<String>, error: Option<String> },
}

#[derive(Clone, Debug)]
pub(crate) enum LoginState {
    Idle,
    Running { id: u64, code: Option<String>, copied: bool },
    Failed(String),
}

#[derive(Clone, Debug)]
pub(crate) enum GhInfo {
    Loading,
    Missing,
    List(Vec<Account>),
}

pub struct Wizard {
    pub(crate) env: WizEnv,
    pub(crate) step: usize,
    pub(crate) rows: Vec<StepRow>,
    pub(crate) items: Vec<Item>,
    pub(crate) cursor: usize,
    pub(crate) phase: Phase,
    pub(crate) spin: usize,
    /// Welcome step: what each step may change.
    pub(crate) overview: Vec<(String, String)>,
    /// `claude --version` text, when found (Claude step).
    pub(crate) claude: Option<String>,
    /// JetBrains Mono found (shell step).
    pub(crate) font: bool,
    pub(crate) gh: GhInfo,
    pub(crate) login: LoginState,
    pub(crate) next_login: u64,
    pub(crate) cancel: Arc<AtomicBool>,
    pub(crate) clone_dir: String,
    /// Char index into `clone_dir`.
    pub(crate) clone_cursor: usize,
    /// The config already has `clone_dir`: shown, not editable.
    pub(crate) clone_locked: bool,
    pub(crate) focus_input: bool,
}

impl Wizard {
    /// A wizard at its first step (or at `start`), with its workers started.
    pub fn new(env: WizEnv, start: Option<crate::install::steps::StepId>) -> Wizard {
        use crate::install::steps::StepId;
        let mut w = Wizard::bare(env);
        w.start_overview();
        let at = match start {
            None => WELCOME,
            Some(StepId::Claude) => CLAUDE,
            Some(StepId::Github) => GITHUB,
            Some(StepId::Shell) => SHELL,
            Some(StepId::Explorer | StepId::Path) => EXPLORER,
        };
        w.goto(at);
        w
    }

    /// No workers, nothing loaded (fixtures fill it directly).
    pub(crate) fn bare(env: WizEnv) -> Wizard {
        let rows = STEP_NAMES.iter().map(|n| StepRow { name: (*n).to_string(), ..Default::default() }).collect();
        let clone_dir = env.default_clone_dir.clone();
        let clone_cursor = clone_dir.chars().count();
        Wizard {
            env,
            step: WELCOME,
            rows,
            items: Vec::new(),
            cursor: 0,
            phase: Phase::Edit,
            spin: 0,
            overview: Vec::new(),
            claude: None,
            font: false,
            gh: GhInfo::Loading,
            login: LoginState::Idle,
            next_login: 0,
            cancel: Arc::new(AtomicBool::new(false)),
            clone_dir,
            clone_cursor,
            clone_locked: false,
            focus_input: false,
        }
    }

    pub fn step(&self) -> usize {
        self.step
    }

    /// True while something is running (the host animates the spinner).
    pub fn busy(&self) -> bool {
        matches!(self.phase, Phase::Applying)
            || matches!(self.login, LoginState::Running { .. })
            || (self.step == GITHUB && matches!(self.gh, GhInfo::Loading))
    }

    pub fn tick(&mut self) {
        self.spin = self.spin.wrapping_add(1);
    }
}

impl Drop for Wizard {
    fn drop(&mut self) {
        self.cancel_login();
    }
}
