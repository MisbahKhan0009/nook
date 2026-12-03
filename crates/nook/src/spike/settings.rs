//! Install / uninstall nook's capture hooks in `~/.claude/settings.json`.
//!
//! The merge works on `serde_json::Value` so unknown user settings survive.
//! nook entries are recognised by their command string, so nothing extra is
//! written into the user's settings.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use serde_json::{json, Map, Value};

use crate::paths;

pub const EVENTS: &[&str] = &[
    "PreToolUse",
    "PostToolUse",
    "UserPromptSubmit",
    "Notification",
    "Stop",
    "SubagentStop",
    "SessionStart",
    "SessionEnd",
    "PreCompact",
];

/// Events that take a tool `matcher`.
const TOOL_EVENTS: &[&str] = &["PreToolUse", "PostToolUse"];

pub fn is_nook_hook(cmd: &str) -> bool {
    cmd.contains("nook") && cmd.contains(" hook ")
}

pub fn is_nook_statusline(cmd: &str) -> bool {
    cmd.contains("nook") && cmd.trim_end().ends_with("statusline")
}

#[derive(Debug, PartialEq)]
pub enum StatusLineOutcome {
    Installed,
    /// Replaced a user statusLine; the old one is returned so it can be restored.
    Replaced(Value),
    /// A user statusLine exists and was left alone.
    KeptUser,
}

/// Add nook hooks and statusLine to `settings`. Idempotent.
pub fn install_value(settings: &mut Value, self_cmd: &str, force_statusline: bool) -> StatusLineOutcome {
    if !settings.is_object() {
        *settings = json!({});
    }
    // Remove any previous nook entries first so repeated installs don't duplicate.
    remove_nook_hooks(settings);

    let root = settings.as_object_mut().expect("object");
    let hooks = root
        .entry("hooks")
        .or_insert_with(|| json!({}));
    if !hooks.is_object() {
        *hooks = json!({});
    }
    let hooks = hooks.as_object_mut().expect("object");

    for event in EVENTS {
        let entry = json!({
            "type": "command",
            "command": format!("{self_cmd} hook {event}"),
            "timeout": 10
        });
        let group = if TOOL_EVENTS.contains(event) {
            json!({ "matcher": "*", "hooks": [entry] })
        } else {
            json!({ "hooks": [entry] })
        };
        let list = hooks.entry(*event).or_insert_with(|| json!([]));
        if !list.is_array() {
            *list = json!([]);
        }
        list.as_array_mut().expect("array").push(group);
    }

    let ours = json!({ "type": "command", "command": format!("{self_cmd} statusline"), "padding": 0 });
    match root.get("statusLine").cloned() {
        None => {
            root.insert("statusLine".into(), ours);
            StatusLineOutcome::Installed
        }
        Some(existing) => {
            let existing_cmd = existing.get("command").and_then(Value::as_str).unwrap_or("");
            if is_nook_statusline(existing_cmd) {
                root.insert("statusLine".into(), ours);
                StatusLineOutcome::Installed
            } else if force_statusline {
                root.insert("statusLine".into(), ours);
                StatusLineOutcome::Replaced(existing)
            } else {
                StatusLineOutcome::KeptUser
            }
        }
    }
}

/// Remove nook hooks and statusLine; restore `previous_statusline` if given.
pub fn uninstall_value(settings: &mut Value, previous_statusline: Option<Value>) {
    if !settings.is_object() {
        return;
    }
    remove_nook_hooks(settings);
    let root = settings.as_object_mut().expect("object");
    let ours = root
        .get("statusLine")
        .and_then(|s| s.get("command"))
        .and_then(Value::as_str)
        .map(is_nook_statusline)
        .unwrap_or(false);
    if ours {
        match previous_statusline {
            Some(prev) => {
                root.insert("statusLine".into(), prev);
            }
            None => {
                root.remove("statusLine");
            }
        }
    }
}

fn remove_nook_hooks(settings: &mut Value) {
    let Some(root) = settings.as_object_mut() else { return };
    let Some(hooks) = root.get_mut("hooks").and_then(Value::as_object_mut) else { return };
    let mut empty_events = Vec::new();
    for (event, groups) in hooks.iter_mut() {
        let Some(groups) = groups.as_array_mut() else { continue };
        for group in groups.iter_mut() {
            if let Some(list) = group.get_mut("hooks").and_then(Value::as_array_mut) {
                list.retain(|h| {
                    !h.get("command").and_then(Value::as_str).map(is_nook_hook).unwrap_or(false)
                });
            }
        }
        groups.retain(|g| {
            g.get("hooks").and_then(Value::as_array).map(|l| !l.is_empty()).unwrap_or(true)
        });
        if groups.is_empty() {
            empty_events.push(event.clone());
        }
    }
    for e in empty_events {
        hooks.remove(&e);
    }
    if hooks.is_empty() {
        root.remove("hooks");
    }
}

fn read_settings(path: &Path) -> Result<Value> {
    if !path.exists() {
        return Ok(Value::Object(Map::new()));
    }
    let text = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    if text.trim().is_empty() {
        return Ok(Value::Object(Map::new()));
    }
    serde_json::from_str(&text).with_context(|| format!("{} is not valid JSON; fix it first", path.display()))
}

fn write_settings(path: &Path, v: &Value) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, serde_json::to_string_pretty(v)? + "\n")
        .with_context(|| format!("writing {}", path.display()))
}

pub fn install(force_statusline: bool) -> Result<()> {
    let path = paths::claude_settings();
    let mut settings = read_settings(&path)?;

    let backup = path.with_extension("json.nook-bak");
    if path.exists() && !backup.exists() {
        fs::copy(&path, &backup).with_context(|| format!("backing up to {}", backup.display()))?;
        println!("backup: {}", backup.display());
    }

    let outcome = install_value(&mut settings, &paths::self_command(), force_statusline);
    fs::create_dir_all(paths::spike_dir())?;
    if let StatusLineOutcome::Replaced(prev) = &outcome {
        fs::write(
            paths::spike_dir().join("prev_statusline.json"),
            serde_json::to_string_pretty(prev)?,
        )?;
    }
    write_settings(&path, &settings)?;

    println!("installed capture hooks for {} events in {}", EVENTS.len(), path.display());
    match outcome {
        StatusLineOutcome::Installed => println!("statusLine: nook capture installed"),
        StatusLineOutcome::Replaced(_) => println!("statusLine: replaced yours (saved, restored on uninstall)"),
        StatusLineOutcome::KeptUser => println!(
            "statusLine: you already have one, left it alone. Rerun with --force-statusline to capture statusline data."
        ),
    }
    println!("captures go to {}", paths::spike_dir().display());
    println!("restart Claude Code so it picks up the new settings");
    Ok(())
}

pub fn uninstall() -> Result<()> {
    let path = paths::claude_settings();
    let mut settings = read_settings(&path)?;
    let prev_file = paths::spike_dir().join("prev_statusline.json");
    let prev = fs::read_to_string(&prev_file)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok());
    uninstall_value(&mut settings, prev);
    write_settings(&path, &settings)?;
    let _ = fs::remove_file(prev_file);
    println!("removed nook entries from {}", path.display());
    println!("captured data is kept in {}", paths::spike_dir().display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CMD: &str = "\"C:/Users/m/nook/target/release/nook.exe\"";

    fn user_settings() -> Value {
        json!({
            "model": "opus",
            "includeCoAuthoredBy": false,
            "hooks": {
                "PostToolUse": [
                    { "matcher": "Edit|Write", "hooks": [ { "type": "command", "command": "npx prettier --write" } ] }
                ]
            },
            "permissions": { "allow": ["Bash(npm test:*)"] }
        })
    }

    #[test]
    fn install_adds_all_events_and_keeps_user_hooks() {
        let mut s = user_settings();
        let out = install_value(&mut s, CMD, false);
        assert_eq!(out, StatusLineOutcome::Installed);
        for e in EVENTS {
            assert!(s["hooks"][e].is_array(), "missing {e}");
        }
        let post = s["hooks"]["PostToolUse"].as_array().unwrap();
        assert_eq!(post.len(), 2);
        assert_eq!(post[0]["hooks"][0]["command"], "npx prettier --write");
        assert_eq!(post[1]["matcher"], "*");
        assert!(s["hooks"]["Stop"][0].get("matcher").is_none());
        assert_eq!(s["model"], "opus");
        assert_eq!(s["statusLine"]["command"], format!("{CMD} statusline"));
    }

    #[test]
    fn install_is_idempotent() {
        let mut s = user_settings();
        install_value(&mut s, CMD, false);
        install_value(&mut s, CMD, false);
        assert_eq!(s["hooks"]["PostToolUse"].as_array().unwrap().len(), 2);
        assert_eq!(s["hooks"]["Stop"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn uninstall_restores_original() {
        let original = user_settings();
        let mut s = original.clone();
        install_value(&mut s, CMD, false);
        uninstall_value(&mut s, None);
        assert_eq!(s, original);
    }

    #[test]
    fn user_statusline_kept_unless_forced() {
        let mut s = user_settings();
        s["statusLine"] = json!({ "type": "command", "command": "ccusage statusline" });
        assert_eq!(install_value(&mut s, CMD, false), StatusLineOutcome::KeptUser);
        assert_eq!(s["statusLine"]["command"], "ccusage statusline");

        let prev = s["statusLine"].clone();
        assert_eq!(install_value(&mut s, CMD, true), StatusLineOutcome::Replaced(prev.clone()));
        uninstall_value(&mut s, Some(prev.clone()));
        assert_eq!(s["statusLine"], prev);
    }

    #[test]
    fn empty_settings_round_trip() {
        let mut s = json!({});
        install_value(&mut s, CMD, false);
        uninstall_value(&mut s, None);
        assert_eq!(s, json!({}));
    }
}
