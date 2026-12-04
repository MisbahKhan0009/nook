//! Keys on the repos screen: owners, list, search, and the new-repository form.

use super::repos::{GITIGNORES, LICENSES};
use super::{Host, JobKind, Outcome, Screen, workers};
use crate::github::create::{CreateForm, validate_name};
use crate::input::{Key, Mods};
use crate::ui::ReposFocus;
use crate::ui::repos::{FIELD_ABOUT, FIELD_LICENSE, FIELD_NAME, FIELD_OWNER, FIELD_START_WITH, FIELD_VISIBILITY};

/// Step an optional index through `none, 0, 1, …, n-1` (wrapping), forward or back.
fn cycle(cur: Option<usize>, n: usize, forward: bool) -> Option<usize> {
    let slot = cur.map_or(0, |i| i + 1);
    let next = if forward { (slot + 1) % (n + 1) } else { (slot + n) % (n + 1) };
    next.checked_sub(1)
}

impl Host {
    pub(super) fn repos_key(&mut self, key: Key, mods: Mods) -> Outcome {
        if mods.ctrl && !mods.alt {
            match (key, self.repos.focus) {
                (Key::Char('n' | 'N'), _) => self.repos_new_form(),
                (Key::Enter, ReposFocus::Form) => self.create_repo(),
                _ => {}
            }
            return Outcome::None;
        }
        if mods.alt {
            return Outcome::None;
        }
        match self.repos.focus {
            ReposFocus::Form => self.form_key(key),
            ReposFocus::Owners => self.owners_key(key),
            ReposFocus::List => return self.list_key(key),
        }
        Outcome::None
    }

    fn owners_key(&mut self, key: Key) {
        match key {
            Key::Up => self.step_owner(-1),
            Key::Down | Key::Tab => self.step_owner(1),
            Key::Right | Key::Enter | Key::Esc => self.repos.focus = ReposFocus::List,
            Key::Char('r') if !self.repos.loading => {
                self.repos.loading = true;
                self.repos.action_error = None;
                workers::spawn_repos(&self.env);
            }
            // The in-app device login comes with the setup wizard (Phase 7).
            Key::Char('a') => {
                self.repos.action_error =
                    Some("add an account: run `gh auth login` in the shell tab, then press r".into())
            }
            _ => {}
        }
    }

    /// Select the next or previous owner (wrapping); the list starts over.
    fn step_owner(&mut self, d: isize) {
        let r = &mut self.repos;
        let n = r.cache.owners.len();
        if n == 0 {
            return;
        }
        r.owner = (r.owner as isize + d).rem_euclid(n as isize) as usize;
        r.sel = 0;
        r.action_error = None;
    }

    fn list_key(&mut self, key: Key) -> Outcome {
        let n = self.repos.visible().len();
        match key {
            Key::Esc if !self.repos.search.is_empty() => {
                self.repos.search.clear();
                self.repos.sel = 0;
            }
            Key::Esc => return self.back_out(),
            Key::Up => self.repos.sel = self.repos.sel.saturating_sub(1),
            Key::Down => self.repos.sel = (self.repos.sel + 1).min(n.saturating_sub(1)),
            Key::PageUp => self.repos.sel = self.repos.sel.saturating_sub(10),
            Key::PageDown => self.repos.sel = (self.repos.sel + 10).min(n.saturating_sub(1)),
            Key::Tab => self.step_owner(1),
            Key::BackTab => self.step_owner(-1),
            Key::Left if self.repos.search.is_empty() => self.repos.focus = ReposFocus::Owners,
            Key::Backspace => {
                self.repos.search.pop();
                self.repos.sel = 0;
            }
            Key::Enter => return self.repos_enter(),
            Key::Char(c) if !c.is_control() => {
                self.repos.search.push(c);
                self.repos.sel = 0;
            }
            _ => {}
        }
        Outcome::None
    }

    /// Enter on a repo: open it when it is on this PC, else clone it first.
    fn repos_enter(&mut self) -> Outcome {
        self.repos.action_error = None;
        let Some((owner, name, local)) =
            self.repos.visible().get(self.repos.sel).map(|r| (r.owner.clone(), r.name.clone(), self.repos.local_of(r).cloned()))
        else {
            return Outcome::None;
        };
        match local {
            Some(path) => Outcome::Open(path),
            None => self.start_clone(&owner, &name, Screen::Repos),
        }
    }

    fn form_key(&mut self, key: Key) {
        let n_owners = self.repos.cache.owners.len();
        let f = &mut self.repos.form;
        match key {
            Key::Esc => self.repos.focus = ReposFocus::List,
            Key::Tab | Key::Down => f.field = (f.field + 1) % 6,
            Key::BackTab | Key::Up => f.field = (f.field + 5) % 6,
            Key::Enter if f.field == FIELD_LICENSE => self.create_repo(),
            Key::Enter => f.field = (f.field + 1) % 6,
            Key::Left | Key::Right => {
                let fwd = key == Key::Right;
                match f.field {
                    FIELD_OWNER if n_owners > 0 => {
                        f.owner = (f.owner + if fwd { 1 } else { n_owners - 1 }) % n_owners;
                    }
                    FIELD_VISIBILITY => f.private = !f.private,
                    FIELD_START_WITH => f.gitignore = cycle(f.gitignore, GITIGNORES.len(), fwd),
                    FIELD_LICENSE => f.license = cycle(f.license, LICENSES.len(), fwd),
                    _ => {}
                }
            }
            Key::Backspace => {
                match f.field {
                    FIELD_NAME => f.name.pop(),
                    FIELD_ABOUT => f.about.pop(),
                    _ => None,
                };
                f.error = None;
            }
            Key::Char(' ') if f.field == FIELD_VISIBILITY => f.private = !f.private,
            Key::Char(' ') if f.field == FIELD_START_WITH => f.readme = !f.readme,
            Key::Char(c) if !c.is_control() => {
                match f.field {
                    FIELD_NAME => f.name.push(c),
                    FIELD_ABOUT => f.about.push(c),
                    _ => {}
                }
                f.error = None;
            }
            _ => {}
        }
    }

    /// Validate the form (errors show inline), then create and clone in the background.
    pub(super) fn create_repo(&mut self) {
        let f = &self.repos.form;
        if let Err(e) = validate_name(&f.name) {
            self.repos.form.error = Some(e);
            return;
        }
        let Some(owner) = self.repos.cache.owners.get(f.owner).cloned() else {
            self.repos.form.error = Some("No GitHub account is connected. Run `gh auth login` first.".into());
            return;
        };
        if self.job.is_some() {
            self.repos.form.error = Some("Another clone or create is still running.".into());
            return;
        }
        let form = CreateForm {
            owner: owner.login.clone(),
            name: f.name.clone(),
            description: f.about.clone(),
            private: f.private,
            readme: f.readme,
            gitignore: f.gitignore.map(|i| GITIGNORES[i].to_string()),
            license: f.license.map(|i| LICENSES[i].to_string()),
        };
        self.repos.form.error = None;
        let id = self.begin_job(JobKind::Create, Screen::Repos);
        self.progress = Some(format!("creating {}/{}…", form.owner, form.name));
        workers::spawn_create(&self.env, id, form, owner.account);
    }
}
