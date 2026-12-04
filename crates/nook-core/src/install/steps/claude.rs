//! Step 1: Claude Code. Checks `claude --version`, then installs nook's hooks and statusLine
//! with the Phase 2 merge (`setup::settings`), which backs up `settings.json` once.
//!
//! The merge works on the real file system at the path the `System` gives (`<home>\.claude`),
//! so tests point the fake's home at a temp dir.

use std::path::PathBuf;

use anyhow::Result;

use crate::setup::settings::{self, EVENTS, StatusLineOutcome};

use super::{Status, Step, StepId};
use crate::install::record::{Entry, Kind, Record};
use crate::install::system::System;

pub struct Claude;

pub fn settings_path(sys: &dyn System) -> PathBuf {
    sys.home().join(".claude").join("settings.json")
}

pub fn prev_path(sys: &dyn System) -> PathBuf {
    sys.home().join(".nook").join("statusline-prev.json")
}

/// The command Claude Code runs to reach this exe: quoted, forward slashes (works from Git Bash too).
pub fn self_command(sys: &dyn System) -> String {
    format!("\"{}\"", sys.current_exe().to_string_lossy().replace('\\', "/"))
}

/// `Some(version text)` when `claude --version` works.
pub fn claude_version(sys: &dyn System) -> Option<String> {
    let out = sys.run("claude", &["--version"]).ok()?;
    (out.status == 0).then(|| out.stdout.trim().to_string())
}

/// True when settings already hold nook's hooks and statusLine for this exe.
fn installed(sys: &dyn System) -> bool {
    let Ok(original) = settings::read_settings(&settings_path(sys)) else { return false };
    let mut merged = original.clone();
    let chain_ok = original.get("statusLine").is_none_or(settings::is_chainable);
    settings::install_value(&mut merged, &self_command(sys), chain_ok);
    merged == original
}

impl Step for Claude {
    fn id(&self) -> StepId {
        StepId::Claude
    }

    fn title(&self) -> &'static str {
        "Claude Code"
    }

    fn check(&self, sys: &dyn System) -> Status {
        match (installed(sys), claude_version(sys).is_some()) {
            (true, true) => Status::Done,
            (true, false) => Status::Partial("hooks are in place but `claude` was not found".into()),
            (false, _) => Status::Todo,
        }
    }

    fn plan(&self, sys: &dyn System) -> Vec<String> {
        let path = settings_path(sys);
        let mut v = Vec::new();
        match claude_version(sys) {
            Some(ver) => v.push(format!("found Claude Code ({ver})")),
            None => v.push("`claude` not found on PATH: install Claude Code first (hooks are added anyway)".into()),
        }
        if installed(sys) {
            v.push(format!("hooks and statusLine already in {}", path.display()));
            return v;
        }
        if path.exists() {
            v.push(format!("back up {} to settings.json.nook-bak (once)", path.display()));
        }
        v.push(format!("add nook hooks for {} events to {}", EVENTS.len(), path.display()));
        v.push("set statusLine to nook (an existing command statusLine is saved and chained)".into());
        v
    }

    fn apply(&self, sys: &dyn System, rec: &mut Record) -> Result<Vec<String>> {
        let path = settings_path(sys);
        let r = settings::install_at(&path, &prev_path(sys), &self_command(sys))?;
        let mut out = Vec::new();
        if !r.changed {
            return Ok(out);
        }
        let key = path.to_string_lossy();
        rec.push(Entry::new("claude", Kind::FileBlock, &key).backup(r.backup.as_deref()));
        if let Some(b) = &r.backup {
            out.push(format!("backup: {}", b.display()));
        }
        out.push(format!("hooks: {} events added to {}", EVENTS.len(), path.display()));
        out.push(match r.statusline {
            StatusLineOutcome::Installed => "statusLine: nook".into(),
            StatusLineOutcome::Replaced(_) => {
                format!("statusLine: nook, chaining your old one (saved to {})", prev_path(sys).display())
            }
            StatusLineOutcome::KeptUser => "statusLine: yours is not a command nook can chain, left alone".into(),
        });
        out.push("restart Claude Code to pick this up".into());
        Ok(out)
    }
}
