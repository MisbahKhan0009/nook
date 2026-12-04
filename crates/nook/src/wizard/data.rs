//! What each step reads from the machine and the jobs it applies. All reading goes through
//! `System`; applying runs on a worker thread.

use super::{CLAUDE, DONE, EXPLORER, GITHUB, GhInfo, Item, ItemId, SHELL, WELCOME, WizEvent, Wizard};
use crate::install::record::{Kind, Record};
use crate::install::steps::shell::{self, Parts};
use crate::install::steps::{self, Options, Status, Step, claude, explorer, github, path};
use crate::install::system::{System, record_path};
use crate::ui::{CheckState, StepState};

/// One thing the wizard applies, built from a checked item.
#[derive(Clone, Debug)]
pub(crate) enum Job {
    Claude,
    CloneDir(String),
    Shell(Parts),
    Explorer,
    Path,
}

impl Job {
    pub fn step(&self) -> Box<dyn Step> {
        match self {
            Job::Claude => Box::new(claude::Claude),
            Job::CloneDir(d) => Box::new(github::Github { clone_dir: Some(d.clone()) }),
            Job::Shell(p) => Box::new(shell::Shell { parts: *p }),
            Job::Explorer => Box::new(explorer::Explorer),
            Job::Path => Box::new(path::PathStep),
        }
    }

    /// The exact changes, one per line (the `Plan` block).
    pub fn plan(&self, sys: &dyn System) -> Vec<String> {
        let lines = self.step().plan(sys);
        match self {
            // Only the line that writes; the rest is the account list.
            Job::CloneDir(_) => lines.into_iter().filter(|l| l.starts_with("set ")).collect(),
            _ => lines,
        }
    }
}

/// Apply `jobs` in order and save the record after each. Returns what was done and the first
/// error (later jobs are not run, earlier ones stay done and recorded).
pub(crate) fn run_jobs(sys: &dyn System, jobs: &[Job]) -> (Vec<String>, Option<String>) {
    let path = record_path(sys);
    let mut rec = match Record::load(sys, &path) {
        Ok(r) => r,
        Err(e) => return (Vec::new(), Some(format!("{e:#}"))),
    };
    let mut lines = Vec::new();
    for job in jobs {
        let step = job.step();
        let result = step.apply(sys, &mut rec);
        if !rec.is_empty() {
            if let Err(e) = rec.save(sys, &path) {
                return (lines, Some(format!("could not save {}: {e:#}", path.display())));
            }
        }
        match result {
            Ok(l) => lines.extend(l),
            Err(e) => return (lines, Some(format!("{} failed: {e:#}", step.title()))),
        }
    }
    (lines, None)
}

fn item(id: ItemId, label: &str, detail: &str, done: bool) -> Item {
    Item {
        id,
        label: label.into(),
        detail: detail.into(),
        checked: !done,
        state: if done { CheckState::Done } else { CheckState::Todo },
    }
}

impl Wizard {
    /// Read the machine for the current step and rebuild its checkbox rows.
    pub(crate) fn load_step(&mut self) {
        let sys = self.env.sys.clone();
        let sys: &dyn System = &*sys;
        self.items.clear();
        match self.step {
            CLAUDE => {
                self.claude = claude::claude_version(sys);
                let done = claude::Claude.check(sys) == Status::Done;
                let detail = if self.claude.is_some() { "backs up settings.json once" } else { "claude not found yet" };
                self.items.push(item(ItemId::ClaudeHooks, "Install hooks and status line", detail, done));
            }
            GITHUB => {
                self.clone_locked = false;
                if let Some(dir) = github::configured_clone_dir(sys) {
                    self.clone_cursor = dir.chars().count();
                    self.clone_dir = dir;
                    self.clone_locked = true;
                }
                let detail = "adds clone_dir to config.toml";
                self.items.push(item(ItemId::CloneDir, "Save the clone folder", detail, self.clone_locked));
            }
            SHELL => {
                self.font = shell::font_installed(sys);
                let ship = shell::starship_installed(sys);
                let prompt = shell::config_current(sys) && shell::profile_done(sys);
                let winget = shell::winget_command();
                self.items.push(item(ItemId::Starship, "Starship prompt", &winget, ship));
                self.items.push(item(ItemId::Prompt, "Prompt theme and PowerShell profile", "one marked block in $PROFILE", prompt));
                let scheme = shell::fragment_current(sys);
                self.items.push(item(ItemId::Scheme, "Windows Terminal color scheme", "a fragment, settings.json untouched", scheme));
            }
            EXPLORER => {
                let menu = explorer::Explorer.check(sys) == Status::Done;
                let on_path = path::PathStep.check(sys) == Status::Done;
                self.items.push(item(ItemId::Explorer, "Open with nook in the Explorer menu", "right-click a folder", menu));
                self.items.push(item(ItemId::Path, "Add nook to PATH", &path::exe_dir(sys), on_path));
            }
            _ => {}
        }
        self.cursor = self.cursor.min(self.items.len().saturating_sub(1));
    }

    /// Jobs for the checked items of this step.
    pub(crate) fn jobs(&self) -> Vec<Job> {
        let on = |id: ItemId| self.items.iter().any(|i| i.id == id && i.checked && i.state != CheckState::Done);
        let mut jobs = Vec::new();
        if on(ItemId::ClaudeHooks) {
            jobs.push(Job::Claude);
        }
        if on(ItemId::CloneDir) && !self.clone_dir.trim().is_empty() {
            jobs.push(Job::CloneDir(self.clone_dir.trim().to_string()));
        }
        let parts = Parts { starship: on(ItemId::Starship), prompt: on(ItemId::Prompt), scheme: on(ItemId::Scheme) };
        if parts.starship || parts.prompt || parts.scheme {
            jobs.push(Job::Shell(parts));
        }
        if on(ItemId::Explorer) {
            jobs.push(Job::Explorer);
        }
        if on(ItemId::Path) {
            jobs.push(Job::Path);
        }
        jobs
    }

    /// What every step may change, read on a worker (it runs `claude` and `gh`).
    pub(crate) fn start_overview(&self) {
        let (sys, notify) = (self.env.sys.clone(), self.env.notify.clone());
        let opts = Options { clone_dir: Some(self.env.default_clone_dir.clone()) };
        std::thread::spawn(move || {
            let rows = steps::all(&opts).iter().map(|s| (s.title().to_string(), s.plan(&*sys).join("; "))).collect();
            notify(WizEvent::Overview(rows));
        });
    }

    /// The last step: every recorded change as (step, what).
    pub(crate) fn recorded(&self) -> Vec<(String, String)> {
        let sys: &dyn System = &*self.env.sys;
        let Ok(rec) = Record::load(sys, &record_path(sys)) else { return Vec::new() };
        rec.entries
            .iter()
            .map(|e| {
                let what = match e.kind {
                    Kind::RegKey => format!("registry key HKCU\\{}", e.target),
                    Kind::PathEntry => format!("added to your PATH: {}", e.target),
                    Kind::FileWrite => format!("wrote {}", e.target),
                    Kind::FileBlock => format!("edited {}", e.target),
                    Kind::Command => format!("ran {}", e.target),
                };
                (e.step.clone(), what)
            })
            .collect()
    }

    /// Row state and status for a step the user is leaving without a failure.
    pub(crate) fn settled(&self) -> (StepState, String) {
        let all_done = self.items.iter().all(|i| i.state == CheckState::Done);
        match self.step {
            WELCOME => (StepState::Done, "ready".into()),
            DONE => (StepState::Done, String::new()),
            GITHUB => match &self.gh {
                GhInfo::List(a) if !a.is_empty() => {
                    (StepState::Done, format!("{} account{}", a.len(), if a.len() == 1 { "" } else { "s" }))
                }
                _ => (StepState::Skipped, "no account".into()),
            },
            CLAUDE if all_done => (StepState::Done, self.claude.as_deref().and_then(|v| v.split_whitespace().next()).map_or("hooks set".into(), |v| format!("claude {v}"))),
            _ if all_done => (StepState::Done, "set up".into()),
            _ => (StepState::Skipped, "skipped".into()),
        }
    }
}
