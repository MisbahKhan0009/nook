//! Install / uninstall nook's hooks and statusLine in a Claude Code `settings.json`.
//!
//! The merge works on `serde_json::Value` so unknown user settings survive.
//! nook entries are recognised by their command string, so nothing extra is
//! written into the user's settings. Every function that touches disk takes
//! explicit paths so tests can use temp files.
//!
//! Backup policy: `settings.json.nook-bak` is written once, the first time nook
//! changes the file, and never overwritten, so it always holds the file as it
//! was before nook.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::{Map, Value, json};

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

/// A statusLine nook can chain: a command string it can run through the shell.
pub fn is_chainable(statusline: &Value) -> bool {
    statusline.get("type").and_then(Value::as_str).is_none_or(|t| t == "command")
        && statusline.get("command").and_then(Value::as_str).is_some_and(|c| !c.trim().is_empty())
}

/// Add nook hooks and statusLine to `settings`. Idempotent.
pub fn install_value(settings: &mut Value, self_cmd: &str, force_statusline: bool) -> StatusLineOutcome {
    if !settings.is_object() {
        *settings = json!({});
    }
    // Remove any previous nook entries first so repeated installs don't duplicate.
    remove_nook_hooks(settings);

    let root = settings.as_object_mut().expect("object");
    let hooks = root.entry("hooks").or_insert_with(|| json!({}));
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
                list.retain(|h| !h.get("command").and_then(Value::as_str).map(is_nook_hook).unwrap_or(false));
            }
        }
        groups.retain(|g| g.get("hooks").and_then(Value::as_array).map(|l| !l.is_empty()).unwrap_or(true));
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

pub fn read_settings(path: &Path) -> Result<Value> {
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
    fs::write(path, serde_json::to_string_pretty(v)? + "\n").with_context(|| format!("writing {}", path.display()))
}

/// What an install or uninstall did.
#[derive(Debug)]
pub struct Report {
    /// False when the file already matched and nothing was written.
    pub changed: bool,
    /// Set when a new backup was made by this run.
    pub backup: Option<PathBuf>,
    pub statusline: StatusLineOutcome,
    /// Uninstall only: the user's statusLine was put back.
    pub restored_statusline: bool,
}

/// Install with an explicit choice about replacing a user statusLine.
/// A replaced statusLine is saved to `prev_path`; one nook cannot chain (not a
/// command) is never touched.
pub fn install_with(
    settings_path: &Path,
    prev_path: &Path,
    self_cmd: &str,
    force_statusline: bool,
) -> Result<Report> {
    let original = read_settings(settings_path)?;
    let mut settings = original.clone();
    let chain_ok = settings.get("statusLine").is_none_or(is_chainable);
    let outcome = install_value(&mut settings, self_cmd, force_statusline && chain_ok);
    let changed = settings != original || !settings_path.exists();

    let mut backup = None;
    if changed {
        let bak = settings_path.with_extension("json.nook-bak");
        if settings_path.exists() && !bak.exists() {
            fs::copy(settings_path, &bak).with_context(|| format!("backing up to {}", bak.display()))?;
            backup = Some(bak);
        }
        if let StatusLineOutcome::Replaced(prev) = &outcome {
            if let Some(dir) = prev_path.parent() {
                fs::create_dir_all(dir)?;
            }
            fs::write(prev_path, serde_json::to_string_pretty(prev)?)
                .with_context(|| format!("writing {}", prev_path.display()))?;
        }
        write_settings(settings_path, &settings)?;
    }
    Ok(Report { changed, backup, statusline: outcome, restored_statusline: false })
}

/// `nook setup`: hooks plus a chained statusLine.
pub fn install_at(settings_path: &Path, prev_path: &Path, self_cmd: &str) -> Result<Report> {
    install_with(settings_path, prev_path, self_cmd, true)
}

/// Remove nook's entries, put the saved statusLine back, delete `prev_path`.
pub fn uninstall_at(settings_path: &Path, prev_path: &Path) -> Result<Report> {
    let none = Report { changed: false, backup: None, statusline: StatusLineOutcome::Installed, restored_statusline: false };
    if !settings_path.exists() {
        return Ok(none);
    }
    let original = read_settings(settings_path)?;
    let mut settings = original.clone();
    let prev: Option<Value> = fs::read_to_string(prev_path).ok().and_then(|t| serde_json::from_str(&t).ok());
    let had_ours = settings
        .pointer("/statusLine/command")
        .and_then(Value::as_str)
        .is_some_and(is_nook_statusline);
    let restored = had_ours && prev.is_some();
    uninstall_value(&mut settings, prev);
    let changed = settings != original;
    if changed {
        write_settings(settings_path, &settings)?;
    }
    if restored {
        let _ = fs::remove_file(prev_path);
    }
    Ok(Report { changed, restored_statusline: restored, ..none })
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

    // ---- file-level tests on temp files ----

    fn write(path: &Path, v: &Value) {
        fs::write(path, serde_json::to_string_pretty(v).unwrap()).unwrap();
    }

    fn read(path: &Path) -> Value {
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn install_at_keeps_user_hooks_backs_up_and_is_idempotent() {
        let d = tempfile::tempdir().unwrap();
        let (sp, pp) = (d.path().join("settings.json"), d.path().join("nook").join("prev.json"));
        write(&sp, &user_settings());
        let r = install_at(&sp, &pp, CMD).unwrap();
        assert!(r.changed && r.backup.is_some());
        assert_eq!(read(&d.path().join("settings.json.nook-bak")), user_settings());
        let once = fs::read_to_string(&sp).unwrap();
        assert_eq!(read(&sp)["hooks"]["PostToolUse"][0]["hooks"][0]["command"], "npx prettier --write");

        let r2 = install_at(&sp, &pp, CMD).unwrap();
        assert!(!r2.changed && r2.backup.is_none());
        assert_eq!(fs::read_to_string(&sp).unwrap(), once);
        assert!(!pp.exists(), "no user statusLine, nothing saved");
        // the backup still holds the pre-nook file
        assert_eq!(read(&d.path().join("settings.json.nook-bak")), user_settings());
    }

    #[test]
    fn user_statusline_is_saved_chained_and_restored() {
        let d = tempfile::tempdir().unwrap();
        let (sp, pp) = (d.path().join("settings.json"), d.path().join("prev.json"));
        let mut orig = user_settings();
        orig["statusLine"] = json!({ "type": "command", "command": "ccusage statusline", "padding": 1 });
        write(&sp, &orig);

        let r = install_at(&sp, &pp, CMD).unwrap();
        assert!(matches!(r.statusline, StatusLineOutcome::Replaced(_)));
        assert_eq!(read(&pp), orig["statusLine"]);
        assert_eq!(read(&sp)["statusLine"]["command"], format!("{CMD} statusline"));

        // a second install must not overwrite the saved statusLine with nook's own
        install_at(&sp, &pp, CMD).unwrap();
        assert_eq!(read(&pp), orig["statusLine"]);

        let u = uninstall_at(&sp, &pp).unwrap();
        assert!(u.changed && u.restored_statusline);
        assert_eq!(read(&sp), orig);
        assert!(!pp.exists());
    }

    #[test]
    fn unchainable_statusline_is_left_alone() {
        let d = tempfile::tempdir().unwrap();
        let (sp, pp) = (d.path().join("settings.json"), d.path().join("prev.json"));
        write(&sp, &json!({ "statusLine": { "type": "static", "text": "hi" } }));
        let r = install_at(&sp, &pp, CMD).unwrap();
        assert_eq!(r.statusline, StatusLineOutcome::KeptUser);
        assert_eq!(read(&sp)["statusLine"]["text"], "hi");
        assert!(!pp.exists());
    }

    #[test]
    fn uninstall_leaves_the_original_and_is_safe_when_missing() {
        let d = tempfile::tempdir().unwrap();
        let (sp, pp) = (d.path().join("settings.json"), d.path().join("prev.json"));
        assert!(!uninstall_at(&sp, &pp).unwrap().changed);
        assert!(!sp.exists(), "uninstall must not create settings.json");
        write(&sp, &user_settings());
        install_at(&sp, &pp, CMD).unwrap();
        uninstall_at(&sp, &pp).unwrap();
        assert_eq!(read(&sp), user_settings());
        assert!(!uninstall_at(&sp, &pp).unwrap().changed, "second uninstall is a no-op");
    }

    #[test]
    fn invalid_json_is_refused_untouched() {
        let d = tempfile::tempdir().unwrap();
        let (sp, pp) = (d.path().join("settings.json"), d.path().join("prev.json"));
        fs::write(&sp, "{ not json").unwrap();
        assert!(install_at(&sp, &pp, CMD).is_err());
        assert_eq!(fs::read_to_string(&sp).unwrap(), "{ not json");
    }

    #[test]
    fn missing_settings_file_is_created() {
        let d = tempfile::tempdir().unwrap();
        let (sp, pp) = (d.path().join("sub").join("settings.json"), d.path().join("prev.json"));
        let r = install_at(&sp, &pp, CMD).unwrap();
        assert!(r.changed && r.backup.is_none());
        assert!(read(&sp)["hooks"]["Stop"].is_array());
    }
}
