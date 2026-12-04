//! Reversing one recorded change. Only what the record names is touched, and a change that
//! is already gone is a no-op with a message.

use std::path::Path;

use anyhow::Result;

use super::profile;
use super::record::{Entry, Kind};
use super::steps::{claude, path as path_step};
use super::system::{System, read_text};
use crate::setup::settings;

/// What undoing this entry will do, in words.
pub fn describe(e: &Entry) -> String {
    match e.kind {
        Kind::RegKey => format!("delete HKCU\\{}", e.target),
        Kind::PathEntry => format!("remove {} from your user PATH", e.target),
        Kind::FileWrite => match &e.backup {
            Some(b) => format!("put back {} from {b}", e.target),
            None => format!("delete {}", e.target),
        },
        Kind::FileBlock => match e.step.as_str() {
            "claude" => format!("remove nook's hooks and statusLine from {}", e.target),
            "github" => format!("remove the clone_dir line nook added to {}", e.target),
            _ => format!("remove the nook block from {}", e.target),
        },
        Kind::Command => format!("leave the result of `{}` in place", e.target),
    }
}

/// Reverse `e`. Returns a one-line message of what happened.
pub fn undo_entry(sys: &dyn System, e: &Entry) -> Result<String> {
    let target = Path::new(&e.target);
    match e.kind {
        Kind::RegKey => {
            if !sys.key_exists(&e.target) {
                return Ok(format!("HKCU\\{} was already gone", e.target));
            }
            sys.delete_tree(&e.target)?;
            Ok(format!("deleted HKCU\\{}", e.target))
        }
        Kind::PathEntry => {
            let Some(cur) = sys.get_user_path().filter(|p| path_step::contains(p, &e.target)) else {
                return Ok(format!("{} was not on your user PATH", e.target));
            };
            sys.set_user_path(&path_step::without(&cur, &e.target))?;
            Ok(format!("removed {} from your user PATH", e.target))
        }
        Kind::FileWrite => undo_file_write(sys, e, target),
        Kind::FileBlock => match e.step.as_str() {
            "claude" => undo_claude(sys, target),
            "github" => undo_config_line(sys, e, target),
            _ => undo_profile_block(sys, e, target),
        },
        Kind::Command => Ok(format!(
            "left what `{}` installed (remove it yourself, e.g. `winget uninstall Starship.Starship`)",
            e.target
        )),
    }
}

fn undo_file_write(sys: &dyn System, e: &Entry, target: &Path) -> Result<String> {
    if let Some(b) = e.backup.as_deref().map(Path::new).filter(|b| sys.exists(b)) {
        sys.copy(b, target)?;
        sys.remove(b)?;
        return Ok(format!("restored {} from its backup", target.display()));
    }
    if !sys.exists(target) {
        return Ok(format!("{} was already gone", target.display()));
    }
    sys.remove(target)?;
    // The fragment folder is nook's own; drop it when empty.
    if let Some(dir) = target.parent().filter(|d| d.file_name().is_some_and(|n| n == "nook")) {
        sys.remove_dir_if_empty(dir);
    }
    Ok(format!("deleted {}", target.display()))
}

fn undo_claude(sys: &dyn System, settings_path: &Path) -> Result<String> {
    let r = settings::uninstall_at(settings_path, &claude::prev_path(sys))?;
    Ok(if r.changed {
        let extra = if r.restored_statusline { " (your statusLine is back)" } else { "" };
        format!("removed nook hooks and statusLine from {}{extra}", settings_path.display())
    } else {
        format!("no nook hooks in {}", settings_path.display())
    })
}

fn undo_config_line(sys: &dyn System, e: &Entry, target: &Path) -> Result<String> {
    let line = e.detail.as_deref().unwrap_or_default();
    let Some(text) = read_text(sys, target) else { return Ok(format!("{} was already gone", target.display())) };
    let Some(rest) = text.strip_prefix(line).filter(|_| !line.is_empty()) else {
        return Ok(format!("the clone_dir line is no longer in {} (left as is)", target.display()));
    };
    if rest.trim().is_empty() {
        sys.remove(target)?;
        return Ok(format!("deleted {} (it only held nook's line)", target.display()));
    }
    sys.write(target, rest.as_bytes())?;
    Ok(format!("removed the clone_dir line from {}", target.display()))
}

fn undo_profile_block(sys: &dyn System, e: &Entry, target: &Path) -> Result<String> {
    let Some(text) = read_text(sys, target) else { return Ok(format!("{} was already gone", target.display())) };
    let Some(rest) = profile::remove_block(&text, e.detail.as_deref() == Some("lead-eol")) else {
        return Ok(format!("no nook block in {}", target.display()));
    };
    let backup = e.backup.as_deref().map(Path::new);
    // nook created the profile (no backup was needed) and nothing else is in it.
    if backup.is_none() && rest.is_empty() {
        sys.remove(target)?;
        return Ok(format!("deleted {} (nook had created it)", target.display()));
    }
    sys.write(target, rest.as_bytes())?;
    if let Some(b) = backup.filter(|b| sys.exists(b)) {
        sys.remove(b)?;
    }
    Ok(format!("removed the nook block from {}", target.display()))
}
