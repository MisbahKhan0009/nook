//! The launcher: filter input, recent workspaces, number keys, `Del` to forget, and the
//! paths and GitHub URLs people paste.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::{Host, JobKind, Outcome, Screen, clean, workers};
use crate::github::cache;
use crate::github::local::normalize;
use crate::input::{Key, Mods};
use crate::recent::{self, GitMark, Recent};
use crate::ui::{LauncherView, RecentRow};

#[derive(Default)]
pub(super) struct Launcher {
    pub input: String,
    pub sel: usize,
    pub recent: Vec<Recent>,
    /// Branch and dirty state per workspace, read in the background (`None`: not a repo).
    pub marks: HashMap<PathBuf, Option<GitMark>>,
    /// A line under the input: (text, is_error).
    pub message: Option<(String, bool)>,
    /// `91 repos · 2 accounts`, from the cache; `None` when GitHub is not connected.
    pub repos_line: Option<String>,
    /// Where the open-folder card starts.
    pub folder_line: String,
}

impl Launcher {
    /// Recent workspaces whose name or path contains the filter (case-insensitive).
    pub fn filtered(&self) -> Vec<&Recent> {
        let f = self.input.to_lowercase();
        self.recent
            .iter()
            .filter(|r| {
                f.is_empty()
                    || r.name.to_lowercase().contains(&f)
                    || r.path.to_string_lossy().to_lowercase().contains(&f)
            })
            .collect()
    }

    fn clamp(&mut self) {
        let n = self.filtered().len();
        self.sel = self.sel.min(n.saturating_sub(1));
    }
}

/// `owner`, `name` of a github.com URL (https or ssh).
pub(super) fn github_url(text: &str) -> Option<(String, String)> {
    let (owner, name) = normalize(text)?.split_once('/').map(|(o, n)| (o.to_string(), n.to_string()))?;
    Some((owner, name))
}

/// `~` and `~/x` expanded to the home folder.
fn expand(text: &str) -> PathBuf {
    if let Some(rest) = text.strip_prefix('~')
        && (rest.is_empty() || rest.starts_with(['/', '\\']))
        && let Some(home) = dirs::home_dir()
    {
        return home.join(rest.trim_start_matches(['/', '\\']));
    }
    PathBuf::from(text)
}

impl Host {
    pub(super) fn enter_launcher(&mut self) {
        let l = &mut self.launcher;
        l.input.clear();
        l.sel = 0;
        l.message = None;
        l.recent = recent::load(&self.env.recent_file);
        l.repos_line = repos_line(&self.env.cache_file);
        let start = self.env.clone_dir.as_path();
        l.folder_line = if start.as_os_str().is_empty() { String::new() } else { recent::home_short(start) };
        let paths: Vec<PathBuf> = l.recent.iter().map(|r| r.path.clone()).collect();
        workers::spawn_marks(&self.env, paths);
    }

    pub(super) fn launcher_key(&mut self, key: Key, mods: Mods) -> Outcome {
        if mods.ctrl && !mods.alt {
            match key {
                Key::Char('o' | 'O') => self.push(Screen::Folders),
                Key::Char('g' | 'G') => self.push(Screen::Repos),
                Key::Char('n' | 'N') => {
                    self.push(Screen::Repos);
                    self.repos_new_form();
                }
                _ => {}
            }
            return Outcome::None;
        }
        if mods.alt {
            return Outcome::None;
        }
        let n = self.launcher.filtered().len();
        match key {
            Key::Esc if !self.launcher.input.is_empty() => {
                self.launcher.input.clear();
                self.launcher.message = None;
                self.launcher.sel = 0;
            }
            Key::Esc => return self.back_out(),
            Key::Up => self.launcher.sel = self.launcher.sel.saturating_sub(1),
            Key::Down => self.launcher.sel = (self.launcher.sel + 1).min(n.saturating_sub(1)),
            Key::Backspace => {
                self.launcher.input.pop();
                self.launcher.message = None;
                self.launcher.sel = 0;
            }
            Key::Delete => self.forget_selected(),
            Key::Enter => return self.launcher_enter(),
            Key::Char(c @ '1'..='9') if self.launcher.input.is_empty() && (c as usize - '1' as usize) < n => {
                let path = self.launcher.filtered()[c as usize - '1' as usize].path.clone();
                return self.open_path(&path);
            }
            Key::Char(c) if !c.is_control() => {
                self.launcher.input.push(c);
                self.launcher.message = None;
                self.launcher.sel = 0;
            }
            _ => {}
        }
        Outcome::None
    }

    pub(super) fn launcher_paste(&mut self, text: &str) -> Outcome {
        let text = clean(text);
        if text.is_empty() {
            return Outcome::None;
        }
        let path = expand(&text);
        if path.is_dir() {
            return self.open_path(&path);
        }
        if let Some((owner, name)) = github_url(&text) {
            return self.start_clone(&owner, &name, Screen::Launcher);
        }
        self.launcher.input.push_str(&text);
        self.launcher.sel = 0;
        self.launcher.message = Some((format!("{text} is not a folder or a GitHub URL"), true));
        Outcome::None
    }

    fn launcher_enter(&mut self) -> Outcome {
        let sel = self.launcher.sel;
        if let Some(r) = self.launcher.filtered().get(sel) {
            let path = r.path.clone();
            return self.open_path(&path);
        }
        let text = self.launcher.input.trim().to_string();
        if text.is_empty() {
            self.launcher.message = Some(("No recent workspaces. Open a folder or a repo below.".into(), false));
            return Outcome::None;
        }
        if expand(&text).is_dir() {
            return self.open_path(&expand(&text));
        }
        if let Some((owner, name)) = github_url(&text) {
            return self.start_clone(&owner, &name, Screen::Launcher);
        }
        self.launcher.message = Some(("No match. Paste a folder path or a GitHub URL.".into(), true));
        Outcome::None
    }

    /// Open `path` as a workspace, or say it is gone.
    pub(super) fn open_path(&mut self, path: &Path) -> Outcome {
        if path.is_dir() {
            Outcome::Open(path.to_path_buf())
        } else {
            self.launcher.message = Some((format!("{} is not a folder any more", path.display()), true));
            Outcome::None
        }
    }

    fn forget_selected(&mut self) {
        let sel = self.launcher.sel;
        let Some(path) = self.launcher.filtered().get(sel).map(|r| r.path.clone()) else { return };
        recent::forget(&self.env.recent_file, &path);
        self.launcher.recent.retain(|r| r.path != path);
        self.launcher.clamp();
    }

    /// Clone `owner/name` into the clone folder, or open it when it is already there.
    pub(super) fn start_clone(&mut self, owner: &str, name: &str, from: Screen) -> Outcome {
        let dest = self.env.clone_dir.join(name);
        if dest.join(".git").exists() {
            return Outcome::Open(dest);
        }
        let account = self
            .repos
            .cache
            .owners
            .iter()
            .find(|o| o.login.eq_ignore_ascii_case(owner))
            .map(|o| o.account.clone())
            .or_else(|| cache::load(&self.env.cache_file).owners.into_iter().find(|o| o.login.eq_ignore_ascii_case(owner)).map(|o| o.account));
        if self.job.is_some() {
            let msg = "a clone is already running".to_string();
            self.launcher.message = Some((msg, true));
            return Outcome::None;
        }
        self.launcher.message = None;
        let id = self.begin_job(JobKind::Clone, from);
        self.progress = Some(format!("cloning {owner}/{name}…"));
        workers::spawn_clone(&self.env, id, owner.to_string(), name.to_string(), account);
        Outcome::None
    }

    pub(super) fn launcher_view(&self) -> LauncherView {
        let l = &self.launcher;
        let now_ms = self.env.now() * 1000;
        let recent = l
            .filtered()
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let mark = l.marks.get(&r.path).and_then(Option::as_ref);
                RecentRow {
                    n: i + 1,
                    name: r.name.clone(),
                    path: recent::home_short(&r.path),
                    branch: mark.and_then(|m| m.branch.clone()),
                    ahead: mark.map_or(0, |m| m.ahead),
                    dirty: mark.is_some_and(|m| m.dirty),
                    when: recent::rel_time(r.last_opened_ms, now_ms, self.env.tz),
                    selected: i == l.sel,
                }
            })
            .collect();
        let message = match (&self.job, &self.progress) {
            (Some(_), Some(p)) => Some((p.clone(), false)),
            _ => l.message.clone(),
        };
        LauncherView {
            input: l.input.clone(),
            recent,
            folder_input: l.folder_line.clone(),
            repos_line: l.repos_line.clone(),
            message,
        }
    }
}

/// `91 repos · 2 accounts` from the cache file.
fn repos_line(cache_file: &Path) -> Option<String> {
    let c = cache::load(cache_file);
    if c.owners.is_empty() {
        return None;
    }
    let repos: usize = c.repos.values().map(Vec::len).sum();
    let mut accounts: Vec<&str> = c.owners.iter().map(|o| o.account.as_str()).collect();
    accounts.sort_unstable();
    accounts.dedup();
    let s = |n: usize| if n == 1 { "" } else { "s" };
    Some(format!("{repos} repo{} · {} account{}", s(repos), accounts.len(), s(accounts.len())))
}
