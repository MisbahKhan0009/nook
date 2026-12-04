//! Keys, step navigation, the two-step confirm and worker events.

use super::data::{Job, run_jobs};
use super::{DONE, GITHUB, GhInfo, ItemId, LoginState, Outcome, Phase, WELCOME, WizEvent, Wizard};
use crate::input::{Key, Mods};
use crate::ui::{CheckState, StepState};

/// Steps with checkbox items the user can skip.
fn skippable(step: usize) -> bool {
    (1..DONE).contains(&step)
}

impl Wizard {
    pub fn key(&mut self, key: Key, mods: Mods) -> Outcome {
        if mods.ctrl && !mods.alt && matches!(key, Key::Char('q' | 'Q')) {
            self.cancel_login();
            return Outcome::Quit;
        }
        if matches!(self.phase, Phase::Applying) {
            return Outcome::None;
        }
        if self.focus_input {
            self.input_key(key, mods);
            return Outcome::None;
        }
        let plain = !mods.ctrl && !mods.alt;
        match key {
            Key::Enter => return self.enter(),
            Key::Esc => return self.esc(),
            Key::Up => self.cursor = self.cursor.saturating_sub(1),
            Key::Down => self.cursor = (self.cursor + 1).min(self.items.len().saturating_sub(1)),
            Key::Tab if self.step == GITHUB && !self.clone_locked => self.focus_input = true,
            Key::Char(' ') if plain => self.toggle(),
            Key::Char('s') if plain && skippable(self.step) => self.skip(),
            Key::Char('r') if plain => self.retry(),
            Key::Char('a') if plain && self.step == GITHUB => self.start_login(),
            Key::Char('c') if plain && self.step == GITHUB => self.copy_code(),
            Key::Char('o') if plain && self.step == GITHUB => self.open_browser(),
            _ => {}
        }
        Outcome::None
    }

    pub fn paste(&mut self, text: &str) {
        if self.focus_input {
            let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
            for c in line.chars() {
                self.insert_clone_char(c);
            }
        }
    }

    fn toggle(&mut self) {
        if !matches!(self.phase, Phase::Edit) {
            return;
        }
        if let Some(i) = self.items.get_mut(self.cursor).filter(|i| i.state != CheckState::Done) {
            i.checked = !i.checked;
        }
    }

    /// `enter`: continue; on a step with checked items, show the plan first and apply on the next.
    fn enter(&mut self) -> Outcome {
        match &self.phase {
            Phase::Confirm(_) => self.apply_now(),
            Phase::Result { .. } => self.next(),
            Phase::Applying => {}
            Phase::Edit if self.step == DONE => return Outcome::Finished,
            Phase::Edit => {
                let jobs = self.jobs();
                let sys = &*self.env.sys;
                let mut lines: Vec<String> = Vec::new();
                for l in jobs.iter().flat_map(|j| j.plan(sys)) {
                    if !lines.contains(&l) {
                        lines.push(l);
                    }
                }
                if jobs.is_empty() || lines.is_empty() {
                    self.next();
                } else {
                    self.phase = Phase::Confirm(lines);
                }
            }
        }
        Outcome::None
    }

    fn esc(&mut self) -> Outcome {
        if matches!(self.phase, Phase::Confirm(_)) {
            self.phase = Phase::Edit;
            return Outcome::None;
        }
        if self.step == WELCOME {
            return Outcome::Close;
        }
        let back = self.step - 1;
        self.goto(back);
        Outcome::None
    }

    fn skip(&mut self) {
        self.settle(true);
        self.goto(self.step + 1);
    }

    fn next(&mut self) {
        self.settle(false);
        self.goto(self.step + 1);
    }

    /// `r` after a failed apply: back to the choices, re-reading the machine.
    fn retry(&mut self) {
        if matches!(self.phase, Phase::Result { error: Some(_), .. }) {
            self.phase = Phase::Edit;
            self.rows[self.step].state = StepState::Current;
            self.rows[self.step].status.clear();
            self.load_step();
        }
    }

    /// Record how the current step ended in the rail (a failed step stays failed).
    fn settle(&mut self, skipped: bool) {
        let i = self.step;
        if self.rows[i].state == StepState::Failed {
            return;
        }
        let (state, status) = if skipped { (StepState::Skipped, "skipped".into()) } else { self.settled() };
        self.rows[i].state = state;
        self.rows[i].status = status;
    }

    /// Show step `n`: read the machine for it and start what it needs.
    pub(crate) fn goto(&mut self, n: usize) {
        let n = n.min(DONE);
        if self.step == GITHUB && n != GITHUB {
            self.cancel_login();
        }
        if self.rows[self.step].state == StepState::Current {
            self.rows[self.step].state = StepState::Todo;
        }
        self.step = n;
        self.rows[n].state = StepState::Current;
        self.phase = Phase::Edit;
        self.cursor = 0;
        self.focus_input = false;
        self.load_step();
        if n == GITHUB {
            self.refresh_accounts();
        }
    }

    fn apply_now(&mut self) {
        let jobs: Vec<Job> = self.jobs();
        self.phase = Phase::Applying;
        let (sys, notify, step) = (self.env.sys.clone(), self.env.notify.clone(), self.step);
        std::thread::spawn(move || {
            let (lines, error) = run_jobs(&*sys, &jobs);
            notify(WizEvent::Applied { step, lines, error });
        });
    }

    pub fn on_event(&mut self, ev: WizEvent) {
        match ev {
            WizEvent::Overview(rows) => self.overview = rows,
            WizEvent::Accounts(list) => {
                self.gh = match list {
                    Some(a) => GhInfo::List(a),
                    None => GhInfo::Missing,
                }
            }
            WizEvent::Applied { step, lines, error } => {
                if step != self.step || !matches!(self.phase, Phase::Applying) {
                    return;
                }
                self.load_step();
                let lines = if lines.is_empty() && error.is_none() { vec!["nothing to change".to_string()] } else { lines };
                if error.is_some() {
                    self.rows[step].state = StepState::Failed;
                    self.rows[step].status = "failed".into();
                }
                self.phase = Phase::Result { lines, error };
            }
            WizEvent::LoginCode { id, code } => {
                if let LoginState::Running { id: cur, code: slot, .. } = &mut self.login {
                    if *cur == id {
                        *slot = Some(code);
                    }
                }
            }
            WizEvent::LoginDone { id, result } => {
                if !matches!(self.login, LoginState::Running { id: cur, .. } if cur == id) {
                    return;
                }
                self.login = match result {
                    Ok(0) => LoginState::Idle,
                    Ok(n) => LoginState::Failed(format!("gh exited with code {n}")),
                    Err(e) => LoginState::Failed(e),
                };
                if matches!(self.login, LoginState::Idle) {
                    self.refresh_accounts();
                }
            }
        }
    }

    /// Items checked on this step (for the primary button label).
    pub(crate) fn has_checked(&self) -> bool {
        self.items.iter().any(|i| i.checked && i.state != CheckState::Done)
    }

    pub(crate) fn clone_item_on(&self) -> bool {
        self.items.iter().any(|i| i.id == ItemId::CloneDir && i.checked)
    }
}
