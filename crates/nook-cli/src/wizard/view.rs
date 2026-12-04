//! The model as a `SetupView`: the card for each step and phase.

use super::github::DEVICE_URL;
use super::{CLAUDE, DONE, EXPLORER, GITHUB, GhInfo, LoginState, Phase, SHELL, WELCOME, Wizard};
use crate::ui::{AccountRow, Block, CheckRow, SetupView, StepCard, StepState, Tone};

fn s(x: &str) -> String {
    x.to_string()
}

impl Wizard {
    pub fn view(&self) -> SetupView {
        let applying = matches!(self.phase, Phase::Applying);
        let primary = match &self.phase {
            Phase::Confirm(_) => "apply",
            Phase::Applying => "working",
            Phase::Result { .. } => "continue",
            Phase::Edit if self.step == DONE => "open nook",
            Phase::Edit if self.has_checked() => "review changes",
            Phase::Edit => "continue",
        };
        SetupView {
            steps: self.rows.clone(),
            current: self.step,
            card: self.card(),
            spin: self.spin,
            can_skip: (CLAUDE..DONE).contains(&self.step) && !applying,
            primary: s(primary),
        }
    }

    fn card(&self) -> StepCard {
        let (title, lead) = match self.step {
            WELCOME => (
                "Welcome to nook",
                "nook sets up a few things on this PC so Claude Code and your terminal work well together. \
                 Here is everything it may change.",
            ),
            CLAUDE => (
                "Claude Code",
                "Adds hooks and a status line so nook can show what Claude is doing. Your own settings are backed up first.",
            ),
            GITHUB => (
                "Connect your GitHub accounts",
                "So you can clone any of your repos, or create a new one, without leaving nook. \
                 Add as many accounts as you use.",
            ),
            SHELL => ("Shell and prompt", "Pick what nook sets up for PowerShell. Each part can be left out."),
            EXPLORER => (
                "Explorer menu and PATH",
                "Add Open with nook to the right-click menu of folders, and put nook on your PATH so `nook` works in any terminal.",
            ),
            _ => ("All set", "nook is ready. This is everything it changed on this PC."),
        };
        let mut blocks = match self.step {
            WELCOME => self.welcome_blocks(),
            CLAUDE => self.claude_blocks(),
            GITHUB => self.github_blocks(),
            SHELL => self.shell_blocks(),
            EXPLORER => self.checks_only(),
            _ => self.done_blocks(),
        };
        self.phase_blocks(&mut blocks);
        StepCard { title: s(title), lead: s(lead), blocks }
    }

    fn welcome_blocks(&self) -> Vec<Block> {
        let rows = if self.overview.is_empty() {
            vec![(s("reading"), s("checking this PC"), Tone::Muted)]
        } else {
            self.overview.iter().map(|(t, p)| (t.to_lowercase(), p.clone(), Tone::Accent)).collect()
        };
        vec![
            Block::Table { title: s("What nook may change"), rows },
            Block::Note {
                text: s("Nothing happens without your confirmation: each step lists its exact changes first. \
                         `nook uninstall` reverses everything nook added."),
            },
        ]
    }

    fn checks(&self) -> Block {
        let rows = self
            .items
            .iter()
            .map(|i| CheckRow { checked: i.checked, label: i.label.clone(), detail: i.detail.clone(), state: i.state.clone() })
            .collect();
        Block::Checks { rows, cursor: self.cursor }
    }

    fn checks_only(&self) -> Vec<Block> {
        vec![self.checks()]
    }

    fn claude_blocks(&self) -> Vec<Block> {
        let found = match &self.claude {
            Some(v) => (s("found"), format!("Claude Code {v}"), Tone::Accent),
            None => (
                s("not found"),
                s("`claude` is not on your PATH. Install Claude Code first: npm install -g @anthropic-ai/claude-code"),
                Tone::Warn,
            ),
        };
        vec![Block::Table { title: s("Claude Code on this PC"), rows: vec![found] }, self.checks()]
    }

    fn shell_blocks(&self) -> Vec<Block> {
        let font = if self.font {
            (s("font"), s("JetBrains Mono is installed"), Tone::Accent)
        } else {
            (s("font"), s("JetBrains Mono not found. nook does not install fonts: jetbrains.com/lp/mono"), Tone::Warn)
        };
        vec![self.checks(), Block::Table { title: s("Font check"), rows: vec![font] }]
    }

    fn done_blocks(&self) -> Vec<Block> {
        let mut blocks = Vec::new();
        let rec = self.recorded();
        if rec.is_empty() {
            blocks.push(Block::Note { text: s("Nothing was changed on this PC.") });
        } else {
            let rows = rec.into_iter().map(|(step, what)| (step, what, Tone::Accent)).collect();
            blocks.push(Block::Table { title: s("Applied"), rows });
        }
        let left: Vec<&str> = self.rows[..DONE]
            .iter()
            .filter(|r| matches!(r.state, StepState::Skipped | StepState::Failed))
            .map(|r| r.name.as_str())
            .collect();
        if !left.is_empty() {
            blocks.push(Block::Note { text: format!("Not done: {}. Run `nook setup <step>` any time.", left.join(", ")) });
        }
        blocks.push(Block::Note { text: s("To undo everything nook added, run `nook uninstall`.") });
        blocks
    }

    fn github_blocks(&self) -> Vec<Block> {
        let mut blocks = Vec::new();
        let accounts = match &self.gh {
            GhInfo::List(a) => a.clone(),
            _ => Vec::new(),
        };
        match &self.login {
            LoginState::Running { code, copied, .. } => {
                blocks.push(Block::Numbered { n: 1, text: s("Your browser opened"), value: Some(DEVICE_URL.replace("https://", "")), emphasis: false });
                match code {
                    Some(c) => {
                        blocks.push(Block::Numbered { n: 2, text: s("Enter this code and approve"), value: Some(c.clone()), emphasis: true });
                        blocks.push(Block::Waiting { text: s("waiting for approval") });
                        let copy = if *copied { "code copied" } else { "copy code" };
                        blocks.push(Block::KeyRow { keys: vec![(s("c"), s(copy)), (s("o"), s("reopen browser"))] });
                    }
                    None => blocks.push(Block::Waiting { text: s("starting sign-in") }),
                }
                blocks.push(Block::Table {
                    title: s("Permissions asked"),
                    rows: vec![
                        (s("repo"), s("list, clone and create your repositories"), Tone::Accent),
                        (s("read:org"), s("see repositories of your organizations"), Tone::Accent),
                        (s("workflow"), s("push changes to GitHub Actions files"), Tone::Accent),
                        (s("not asked"), s("delete_repo, admin, billing"), Tone::Muted),
                    ],
                });
                blocks.push(Block::Note {
                    text: s("Sign-in runs through the GitHub CLI. Tokens stay in Windows Credential Manager, never in nook's files."),
                });
            }
            LoginState::Failed(e) => {
                blocks.push(Block::Table { title: s("Sign-in"), rows: vec![(s("failed"), e.clone(), Tone::Danger)] });
            }
            LoginState::Idle => match &self.gh {
                GhInfo::Missing => blocks.push(Block::Table {
                    title: s("GitHub CLI"),
                    rows: vec![(s("not found"), s("install gh from https://cli.github.com, then press a"), Tone::Warn)],
                }),
                GhInfo::Loading => blocks.push(Block::Waiting { text: s("reading your accounts") }),
                GhInfo::List(a) if a.is_empty() => blocks.push(Block::Note { text: s("No account yet. Press a to sign in with your browser.") }),
                GhInfo::List(_) => {}
            },
        }
        let mut rows: Vec<AccountRow> = accounts
            .iter()
            .map(|a| AccountRow { login: a.login.clone(), active: a.active, line1: s("github.com"), ..Default::default() })
            .collect();
        if let LoginState::Running { code, .. } = &self.login {
            rows.push(AccountRow {
                login: s(if rows.is_empty() { "new account" } else { "second account" }),
                line1: code.as_ref().map(|c| format!("code {c}")).unwrap_or_default(),
                pending: Some(s("signing in")),
                ..Default::default()
            });
        }
        blocks.push(Block::Accounts { rows });
        blocks.push(self.checks());
        if self.clone_locked {
            blocks.push(Block::Note { text: s("The clone folder is already set in config.toml; change it there.") });
        } else {
            blocks.push(Block::Input { label: s("Where new clones go"), value: self.clone_dir.clone(), cursor: self.clone_cursor });
            if !self.focus_input {
                blocks.push(Block::Note { text: s("tab edits the folder") });
            }
        }
        blocks
    }

    /// The plan, the progress or the result under the step's own blocks.
    fn phase_blocks(&self, blocks: &mut Vec<Block>) {
        match &self.phase {
            Phase::Edit => {}
            Phase::Confirm(lines) => {
                blocks.push(Block::Plan { lines: lines.clone() });
                blocks.push(Block::Note { text: s("Press enter again to apply these changes, esc to go back.") });
            }
            Phase::Applying => blocks.push(Block::Waiting { text: s("applying") }),
            Phase::Result { lines, error } => {
                let mut rows: Vec<(String, String, Tone)> = lines.iter().map(|l| (s("done"), l.clone(), Tone::Accent)).collect();
                if let Some(e) = error {
                    rows.push((s("failed"), e.clone(), Tone::Danger));
                }
                blocks.push(Block::Table { title: s("Result"), rows });
                let note = if error.is_some() {
                    "enter continues to the next step; r tries again."
                } else {
                    "enter continues to the next step."
                };
                blocks.push(Block::Note { text: s(note) });
            }
        }
    }
}
