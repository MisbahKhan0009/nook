//! The launcher, folder browser, repos and time screens, hosted two ways: standalone (bare
//! `nook`) and as a full-screen overlay inside the workspace. A `Host` holds the current
//! screen, handles keys and draws; slow work runs on threads that report `ScreenEvent`s
//! through a callback the caller injects.
#![allow(dead_code)]

mod fixtures;
mod folders;
mod launcher;
mod repos;
mod repos_keys;
pub mod standalone;
mod time;
pub mod tools;
mod workers;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_repos;
#[cfg(test)]
mod tests_time;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::FixedOffset;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::config::Config;
use crate::github::cache::Cache;
use crate::input::{Key, Mods};
use crate::paths;
use crate::recent::GitMark;
use crate::theme::*;
use crate::ui::draw::fill;
use crate::ui::{BottomBarModel, ScreenTopBar, bottom_bar, screen_top_bar};

pub use fixtures::FixtureScreen;
pub use tools::{NoTools, RealTools, Tools};

/// What a key or event did, for whoever hosts the screens.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    None,
    /// Leave the screens (back to the workspace, or exit the standalone launcher).
    Close,
    /// Open this folder as a workspace.
    Open(PathBuf),
    /// Ctrl+Q: quit nook.
    Quit,
}

/// Result of a GitHub refresh: the new cache and how many accounts answered.
#[derive(Debug)]
pub struct Fresh {
    pub cache: Cache,
    pub accounts: usize,
}

/// Reports from worker threads, delivered to `Host::on_event` on the UI thread.
#[derive(Debug)]
pub enum ScreenEvent {
    /// Branch and dirty state of one recent workspace (`None`: not a git repo).
    Mark { path: PathBuf, mark: Option<GitMark> },
    /// The background GitHub refresh finished.
    Repos(Result<Fresh, String>),
    /// Repos already on this PC: lowercase `owner/name` -> folder.
    Locals(HashMap<String, PathBuf>),
    /// One live status line of a clone or create.
    Progress { job: u64, line: String },
    /// A clone or create finished: the folder to open, or gh's error.
    Done { job: u64, result: Result<PathBuf, String> },
}

/// Delivers a `ScreenEvent` to the UI thread.
pub type Notify = Arc<dyn Fn(ScreenEvent) + Send + Sync>;

/// Everything outside the process the screens touch. Paths are set by the caller, so tests
/// use temp folders and never the real home.
#[derive(Clone)]
pub struct Env {
    pub recent_file: PathBuf,
    pub time_file: PathBuf,
    pub cache_file: PathBuf,
    /// Where `time-<range>.csv` is written.
    pub export_dir: PathBuf,
    /// Where repos are cloned and created.
    pub clone_dir: PathBuf,
    /// The workspace this runs inside, if any.
    pub root: Option<PathBuf>,
    pub tz: FixedOffset,
    /// Fixed clock (unix s) for fixtures and tests; the wall clock when `None`.
    pub now: Option<i64>,
    pub tools: Arc<dyn Tools>,
    pub notify: Notify,
}

impl Env {
    /// The real files under `~/.nook` and the real `gh`.
    pub fn real(cfg: &Config, root: Option<PathBuf>, notify: Notify) -> Env {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        let clone_dir = cfg.clone_dir.as_deref().map_or_else(|| home.join("projects"), PathBuf::from);
        Env {
            recent_file: paths::recent_file(),
            time_file: paths::time_file(),
            cache_file: paths::repos_cache_file(),
            export_dir: paths::nook_dir(),
            clone_dir,
            root,
            tz: *chrono::Local::now().offset(),
            now: None,
            tools: Arc::new(RealTools),
            notify,
        }
    }

    /// No files, no `gh`, no events: headless snapshots.
    pub fn inert() -> Env {
        let none = PathBuf::new();
        Env {
            recent_file: none.clone(),
            time_file: none.clone(),
            cache_file: none.clone(),
            export_dir: none.clone(),
            clone_dir: none,
            root: None,
            tz: FixedOffset::east_opt(0).expect("UTC offset"),
            now: None,
            tools: Arc::new(NoTools),
            notify: Arc::new(|_| {}),
        }
    }

    pub fn now(&self) -> i64 {
        self.now.unwrap_or_else(|| chrono::Utc::now().timestamp())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Launcher,
    Folders,
    Repos,
    Time,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum JobKind {
    Clone,
    Create,
}

/// The clone or create in flight (one at a time).
struct Job {
    pub id: u64,
    pub kind: JobKind,
    /// The screen that started it, where an error is shown.
    pub from: Screen,
}

pub struct Host {
    env: Env,
    screen: Screen,
    /// Folders or Repos were opened from the launcher: Esc goes back to it.
    back: bool,
    launcher: launcher::Launcher,
    folders: folders::Folders,
    repos: repos::Repos,
    time: time::TimeUi,
    job: Option<Job>,
    next_job: u64,
    /// Last live status line of the job.
    progress: Option<String>,
    /// Bottom-bar message: (text, is_error).
    status: Option<(String, bool)>,
}

impl Host {
    pub fn new(env: Env, screen: Screen) -> Host {
        let mut h = Host::bare(env, screen);
        h.enter(screen);
        h
    }

    /// A host that has loaded nothing and started no workers (fixtures fill it directly).
    fn bare(env: Env, screen: Screen) -> Host {
        Host {
            env,
            screen,
            back: false,
            launcher: launcher::Launcher::default(),
            folders: folders::Folders::default(),
            repos: repos::Repos::default(),
            time: time::TimeUi::default(),
            job: None,
            next_job: 1,
            progress: None,
            status: None,
        }
    }

    pub fn screen(&self) -> Screen {
        self.screen
    }

    /// Switch to `screen`, (re)loading what it shows and starting its workers.
    fn enter(&mut self, screen: Screen) {
        self.screen = screen;
        self.status = None;
        match screen {
            Screen::Launcher => self.enter_launcher(),
            Screen::Folders => self.enter_folders(),
            Screen::Repos => self.enter_repos(),
            Screen::Time => self.time.reload(&self.env),
        }
    }

    /// Open Folders or Repos on top of the launcher (Esc comes back).
    fn push(&mut self, screen: Screen) {
        self.back = self.screen == Screen::Launcher;
        self.enter(screen);
    }

    /// Esc: back to the launcher when the screen came from it, else leave.
    fn back_out(&mut self) -> Outcome {
        if self.back && matches!(self.screen, Screen::Folders | Screen::Repos) {
            self.back = false;
            self.enter(Screen::Launcher);
            return Outcome::None;
        }
        Outcome::Close
    }

    pub fn key(&mut self, key: Key, mods: Mods) -> Outcome {
        if mods.ctrl && !mods.alt && matches!(key, Key::Char('q' | 'Q')) {
            return Outcome::Quit;
        }
        match self.screen {
            Screen::Launcher => self.launcher_key(key, mods),
            Screen::Folders => self.folders_key(key, mods),
            Screen::Repos => self.repos_key(key, mods),
            Screen::Time => self.time_key(key, mods),
        }
    }

    pub fn paste(&mut self, text: &str) -> Outcome {
        match self.screen {
            Screen::Launcher => self.launcher_paste(text),
            Screen::Folders => {
                self.folders_paste(text);
                Outcome::None
            }
            Screen::Repos => {
                self.repos_paste(text);
                Outcome::None
            }
            Screen::Time => Outcome::None,
        }
    }

    pub fn on_event(&mut self, ev: ScreenEvent) -> Outcome {
        match ev {
            ScreenEvent::Mark { path, mark } => {
                self.launcher.marks.insert(path, mark);
            }
            ScreenEvent::Repos(r) => self.repos_fetched(r),
            ScreenEvent::Locals(m) => self.repos.locals = m,
            ScreenEvent::Progress { job, line } => {
                if self.job.as_ref().is_some_and(|j| j.id == job) {
                    self.progress = Some(line);
                }
            }
            ScreenEvent::Done { job, result } => {
                let Some(j) = self.job.take_if(|j| j.id == job) else { return Outcome::None };
                self.progress = None;
                match result {
                    Ok(path) => return Outcome::Open(path),
                    Err(e) => self.job_failed(&j, e),
                }
            }
        }
        Outcome::None
    }

    fn job_failed(&mut self, j: &Job, e: String) {
        match (j.kind, j.from) {
            (JobKind::Create, _) => self.repos.form.error = Some(e),
            (JobKind::Clone, Screen::Launcher) => self.launcher.message = Some((e, true)),
            (JobKind::Clone, _) => self.repos.action_error = Some(e),
        }
    }

    /// Draw the whole screen: top bar, body, bottom bar.
    pub fn draw(&mut self, buf: &mut Buffer, area: Rect) {
        let area = area.intersection(buf.area);
        if area.height < 3 || area.width < 8 {
            return;
        }
        fill(buf, area, BG_PANE);
        let top = Rect { height: 1, ..area };
        let bottom = Rect { y: area.bottom() - 1, height: 1, ..area };
        let body = Rect { y: area.y + 1, height: area.height - 2, ..area };
        let (bar, mode, hints, note) = self.chrome();
        screen_top_bar(buf, top, &bar);
        match self.screen {
            Screen::Launcher => crate::ui::launcher_screen(buf, body, &self.launcher_view()),
            Screen::Folders => {
                if self.back {
                    crate::ui::launcher_screen(buf, body, &self.launcher_view());
                }
                let v = self.folders.view(body);
                crate::ui::folder_browser(buf, body, &v);
            }
            Screen::Repos => crate::ui::repos_screen(buf, body, &self.repos_view(&self.env)),
            Screen::Time => crate::ui::time_screen(buf, body, &self.time.view(&self.env)),
        }
        let mut right = Vec::new();
        if let Some((text, error)) = &self.status {
            right.push((text.clone(), if *error { DANGER } else { WARN }));
        }
        if !note.is_empty() {
            right.push((note.to_string(), MUTED));
        }
        let hints = hints.into_iter().map(|(k, l)| (k.to_string(), l.to_string())).collect();
        bottom_bar(buf, bottom, &BottomBarModel { mode: mode.into(), hints, right });
    }

    /// Top bar, mode badge, bottom-bar hints and right-hand note of the current screen.
    fn chrome(&self) -> (ScreenTopBar, &'static str, Vec<(&'static str, &'static str)>, &'static str) {
        let clock = chrono::DateTime::from_timestamp(self.env.now(), 0)
            .unwrap_or_default()
            .with_timezone(&self.env.tz)
            .format("%H:%M")
            .to_string();
        let mut bar = ScreenTopBar { clock, ..ScreenTopBar::default() };
        let (mode, hints, note) = match self.screen {
            Screen::Launcher => {
                bar.title = if self.env.root.is_some() { "open another workspace" } else { "no workspace open" }.into();
                ("LAUNCH", crate::ui::launcher_hints(), "")
            }
            Screen::Folders => {
                bar.title = "open folder".into();
                ("OPEN", vec![("esc", "cancel")], "")
            }
            Screen::Repos => {
                bar.title = "clone or create".into();
                bar.right = self.repos.top_note();
                ("REPOS", crate::ui::repos_hints(), crate::ui::repos::RIGHT_NOTE)
            }
            Screen::Time => {
                bar.title = "time".into();
                bar.tabs = ["day", "week", "month"].map(String::from).to_vec();
                bar.active = Some(self.time.mode_index());
                bar.right = self.time.range_label(&self.env);
                let hints = crate::ui::time_hints().into_iter().filter(|h| h.0 != "enter");
                let mut hints: Vec<_> = hints.collect();
                hints.insert(2, ("e", "export csv"));
                ("TIME", hints, crate::ui::time::RIGHT_NOTE)
            }
        };
        (bar, mode, hints, note)
    }
}

/// One line of pasted text: first line, trimmed, with wrapping quotes removed.
fn clean(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    line.trim_matches(|c| c == '"' || c == '\'').to_string()
}

/// True when two paths name the same folder (case-insensitive on Windows).
pub fn same_dir(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        let p = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let s = p.to_string_lossy().replace('\\', "/");
        let s = s.trim_end_matches('/').to_string();
        if cfg!(windows) { s.to_lowercase() } else { s }
    };
    norm(a) == norm(b)
}
