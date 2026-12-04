//! The repos screen's state and view: owners, repo list with search, local markers, and the
//! new-repository form. Keys are in `repos_keys.rs`, `gh` work in `workers.rs`.

use std::collections::HashMap;
use std::path::PathBuf;

use super::{Env, Fresh, Host, workers};
use crate::github::cache::{self, Cache};
use crate::github::repos::{Repo, updated_label};
use crate::ui::{FormView, RepoRow, ReposFocus, ReposView, SelectedView, Tone};

pub(super) const GITIGNORES: [&str; 6] = ["Node", "Python", "Rust", "Go", "VisualStudio", "Java"];
pub(super) const LICENSES: [&str; 5] = ["mit", "apache-2.0", "gpl-3.0", "bsd-3-clause", "unlicense"];

/// The new-repository form.
pub(super) struct FormState {
    /// Index into the owners.
    pub owner: usize,
    pub name: String,
    pub about: String,
    pub private: bool,
    pub readme: bool,
    /// Index into `GITIGNORES`.
    pub gitignore: Option<usize>,
    /// Index into `LICENSES`.
    pub license: Option<usize>,
    pub field: usize,
    pub error: Option<String>,
}

impl Default for FormState {
    fn default() -> Self {
        FormState {
            owner: 0,
            name: String::new(),
            about: String::new(),
            private: true,
            readme: true,
            gitignore: None,
            license: None,
            field: crate::ui::repos::FIELD_NAME,
            error: None,
        }
    }
}

#[derive(Default)]
pub(super) struct Repos {
    pub cache: Cache,
    /// Accounts that answered the last refresh (else counted from the cache).
    pub accounts: Option<usize>,
    pub owner: usize,
    pub search: String,
    pub sel: usize,
    pub focus: ReposFocus,
    pub form: FormState,
    pub loading: bool,
    pub fetch_error: Option<String>,
    /// A clone that failed.
    pub action_error: Option<String>,
    /// Lowercase `owner/name` -> folder, for repos already on this PC.
    pub locals: HashMap<String, PathBuf>,
}

impl Repos {
    /// The repos of the selected owner that match the search, newest update first.
    pub fn visible(&self) -> Vec<&Repo> {
        let Some(o) = self.cache.owners.get(self.owner) else { return Vec::new() };
        let q = self.search.to_lowercase();
        let all = self.cache.repos.get(&o.login).map(Vec::as_slice).unwrap_or_default();
        all.iter()
            .filter(|r| q.is_empty() || r.name.to_lowercase().contains(&q) || r.description.to_lowercase().contains(&q))
            .collect()
    }

    pub fn local_of(&self, r: &Repo) -> Option<&PathBuf> {
        self.locals.get(&format!("{}/{}", r.owner, r.name).to_lowercase())
    }

    pub fn clamp(&mut self) {
        self.owner = self.owner.min(self.cache.owners.len().saturating_sub(1));
        self.sel = self.sel.min(self.visible().len().saturating_sub(1));
        self.form.owner = self.form.owner.min(self.cache.owners.len().saturating_sub(1));
    }

    /// `github · 2 accounts` for the top bar.
    pub fn top_note(&self) -> String {
        let n = self.accounts.unwrap_or_else(|| {
            let mut a: Vec<&str> = self.cache.owners.iter().map(|o| o.account.as_str()).collect();
            a.sort_unstable();
            a.dedup();
            a.len()
        });
        match n {
            0 => "github · not connected".into(),
            1 => "github · 1 account".into(),
            n => format!("github · {n} accounts"),
        }
    }
}

impl Host {
    pub(super) fn enter_repos(&mut self) {
        self.repos = Repos { cache: cache::load(&self.env.cache_file), loading: true, ..Repos::default() };
        self.repos.clamp();
        workers::spawn_repos(&self.env);
        workers::spawn_locals(&self.env);
    }

    /// Ctrl+N: focus the new-repository form with the selected owner.
    pub(super) fn repos_new_form(&mut self) {
        let r = &mut self.repos;
        r.focus = ReposFocus::Form;
        r.form.owner = r.owner;
        r.form.field = crate::ui::repos::FIELD_NAME;
        r.form.error = None;
    }

    pub(super) fn repos_fetched(&mut self, res: Result<Fresh, String>) {
        let r = &mut self.repos;
        r.loading = false;
        match res {
            Ok(f) => {
                r.accounts = Some(f.accounts);
                r.cache = f.cache;
                r.fetch_error = None;
            }
            Err(e) => r.fetch_error = Some(e),
        }
        r.clamp();
    }

    pub(super) fn repos_paste(&mut self, text: &str) {
        let text: String = super::clean(text);
        match self.repos.focus {
            ReposFocus::Form => {
                let f = &mut self.repos.form;
                match f.field {
                    crate::ui::repos::FIELD_NAME => f.name.push_str(&text),
                    crate::ui::repos::FIELD_ABOUT => f.about.push_str(&text),
                    _ => {}
                }
                f.error = None;
            }
            _ => {
                self.repos.search.push_str(&text);
                self.repos.sel = 0;
            }
        }
    }

    pub(super) fn repos_view(&self, env: &Env) -> ReposView {
        let r = &self.repos;
        let now = chrono::DateTime::from_timestamp(env.now(), 0).unwrap_or_default();
        let visible = r.visible();
        let rows: Vec<RepoRow> = visible
            .iter()
            .enumerate()
            .map(|(i, repo)| RepoRow {
                name: repo.name.clone(),
                desc: repo.description.clone(),
                lang: repo.language.clone().unwrap_or_default(),
                private: repo.private,
                updated: updated_label(&repo.updated_at, now),
                local: r.local_of(repo).is_some(),
                selected: i == r.sel,
            })
            .collect();
        let owners = r
            .cache
            .owners
            .iter()
            .enumerate()
            .map(|(i, o)| (o.login.clone(), r.cache.repos.get(&o.login).map_or(0, Vec::len), i == r.owner))
            .collect();
        let selected = visible.get(r.sel).map(|repo| {
            let local = r.local_of(repo);
            SelectedView {
                full_name: format!("{}/{}", repo.owner, repo.name),
                branch: repo.default_branch.clone().unwrap_or_else(|| "–".into()),
                clone_to: local.cloned().unwrap_or_else(|| env.clone_dir.join(&repo.name)).display().to_string(),
                status: match local {
                    Some(_) => ("on this PC".into(), Tone::Accent),
                    None => ("not cloned yet".into(), Tone::Muted),
                },
                action_label: if local.is_some() { "open in nook" } else { "clone and open in nook" }.into(),
            }
        });
        ReposView {
            owners,
            search: r.search.clone(),
            count_text: format!("{} · recently updated first", rows.len()),
            rows,
            focus: r.focus,
            selected,
            form: self.form_view(env),
            progress: self.job.as_ref().and(self.progress.clone()),
            loading: r.loading,
            error: r.action_error.clone().or_else(|| r.fetch_error.clone()),
        }
    }

    fn form_view(&self, env: &Env) -> FormView {
        let f = &self.repos.form;
        let owner = self.repos.cache.owners.get(f.owner).map_or("–", |o| o.login.as_str());
        let name = if f.name.is_empty() { "<name>" } else { f.name.as_str() };
        FormView {
            owner: owner.to_string(),
            name: f.name.clone(),
            about: f.about.clone(),
            private: f.private,
            readme: f.readme,
            gitignore: f.gitignore.map(|i| GITIGNORES[i].to_string()),
            license: f.license.map(|i| LICENSES[i].to_string()),
            field: f.field,
            error: f.error.clone(),
            note: format!(
                "Creates it on GitHub, clones to {} and starts Claude Code there.",
                env.clone_dir.join(name).display()
            ),
        }
    }
}
