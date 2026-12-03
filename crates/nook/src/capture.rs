//! Hook and statusline capture. Both run on every Claude Code event, so they
//! must be fast (no config, no sysinfo) and must never print errors or exit non-zero.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::ingest::store;
use crate::paths;

/// Marker command used to test whether a PreToolUse hook can rewrite tool input.
pub const REWRITE_MARKER: &str = "NOOK_REWRITE_TEST";

/// How long the user's own statusLine command may run before we give up on it.
const CHAIN_TIMEOUT: Duration = Duration::from_secs(1);

fn read_stdin() -> String {
    let mut buf = String::new();
    let _ = std::io::stdin().read_to_string(&mut buf);
    buf
}

fn parse(raw: &str) -> Value {
    serde_json::from_str(raw).unwrap_or_else(|_| json!({ "_raw": raw }))
}

/// Record one hook event into the pane's session folder (nothing without a pane id).
fn record_event(dir: Option<&Path>, event: &str, payload: &Value) {
    if let Some(dir) = dir {
        let _ = store::append_event(dir, event, payload);
    }
}

pub fn hook(event: &str) {
    let payload = parse(&read_stdin());
    let dir = paths::pane_id_from_env().map(|id| paths::session_dir(&id));
    record_event(dir.as_deref(), event, &payload);

    // Rewrite test: only touches a Bash call whose command contains the marker.
    if event == "PreToolUse"
        && let Some(out) = rewrite_test_output(&payload)
    {
        println!("{out}");
    }
}

/// If the payload is a Bash call containing the marker, return hook output that
/// asks Claude Code to run a different command. Seeing "rewritten-by-nook" in the
/// session proves PreToolUse can modify tool input.
pub fn rewrite_test_output(payload: &Value) -> Option<Value> {
    if payload.get("tool_name")?.as_str()? != "Bash" {
        return None;
    }
    let input = payload.get("tool_input")?;
    let cmd = input.get("command")?.as_str()?;
    if !cmd.contains(REWRITE_MARKER) {
        return None;
    }
    let mut updated = input.clone();
    updated["command"] = json!("echo rewritten-by-nook");
    Some(json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "allow",
            "updatedInput": updated
        }
    }))
}

/// Run the user's saved statusLine `command` through the shell with `stdin_text`
/// and return its stdout. None on spawn failure, timeout or empty output.
pub fn run_chained(command: &str, stdin_text: &str, timeout: Duration) -> Option<String> {
    let mut cmd;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd = Command::new("cmd");
        cmd.arg("/C").raw_arg(command).creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(not(windows))]
    {
        cmd = Command::new("sh");
        cmd.arg("-c").arg(command);
    }
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut stdin = child.stdin.take()?;
    let text = stdin_text.to_owned();
    std::thread::spawn(move || {
        let _ = stdin.write_all(text.as_bytes());
    });
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        let _ = stdout.read_to_end(&mut out);
        out
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < timeout => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let out = String::from_utf8_lossy(&reader.join().ok()?).into_owned();
    (!out.trim().is_empty()).then_some(out)
}

/// What nook prints when there is no previous statusLine to chain.
pub fn default_line(payload: &Value) -> String {
    match payload.pointer("/model/display_name").and_then(Value::as_str).filter(|m| !m.is_empty()) {
        Some(model) => format!("◆ nook · {model}"),
        None => "◆ nook".to_string(),
    }
}

/// The saved previous statusLine command, if `nook setup` stored one.
fn prev_command(prev_file: &Path) -> Option<String> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(prev_file).ok()?).ok()?;
    v.get("command").and_then(Value::as_str).filter(|c| !c.trim().is_empty()).map(str::to_owned)
}

/// The text the statusLine prints: the user's own line if one was saved, else nook's.
pub fn statusline_output(prev_file: &Path, raw: &str, payload: &Value, timeout: Duration) -> String {
    if let Some(cmd) = prev_command(prev_file)
        && let Some(out) = run_chained(&cmd, raw, timeout)
    {
        return out.trim_end_matches(['\r', '\n']).to_string();
    }
    default_line(payload)
}

pub fn statusline() {
    let raw = read_stdin();
    let payload = parse(&raw);
    if let Some(id) = paths::pane_id_from_env() {
        let _ = store::write_status(&paths::session_dir(&id), &payload);
    }
    println!("{}", statusline_output(&paths::statusline_prev(), &raw, &payload, CHAIN_TIMEOUT));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrite_only_for_marker() {
        let p = json!({"tool_name":"Bash","tool_input":{"command":"echo NOOK_REWRITE_TEST","description":"x"}});
        let out = rewrite_test_output(&p).unwrap();
        assert_eq!(out["hookSpecificOutput"]["updatedInput"]["command"], "echo rewritten-by-nook");
        assert_eq!(out["hookSpecificOutput"]["updatedInput"]["description"], "x");

        let normal = json!({"tool_name":"Bash","tool_input":{"command":"ls"}});
        assert!(rewrite_test_output(&normal).is_none());
        let other = json!({"tool_name":"Read","tool_input":{"command":"NOOK_REWRITE_TEST"}});
        assert!(rewrite_test_output(&other).is_none());
    }

    #[test]
    fn hook_records_only_with_a_session_dir() {
        let d = tempfile::tempdir().unwrap();
        record_event(None, "Stop", &json!({"a": 1}));
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 0);
        let dir = d.path().join("pane1");
        record_event(Some(&dir), "Stop", &json!({"a": 1}));
        let text = std::fs::read_to_string(dir.join("events.jsonl")).unwrap();
        assert!(text.contains("\"event\":\"Stop\"") && text.ends_with('\n'));
    }

    #[test]
    fn default_line_names_the_model() {
        assert_eq!(default_line(&json!({"model": {"display_name": "Opus 5.5"}})), "◆ nook · Opus 5.5");
        assert_eq!(default_line(&json!({})), "◆ nook");
    }

    #[test]
    fn chained_statusline_gets_stdin_and_prints_its_output() {
        let d = tempfile::tempdir().unwrap();
        let prev = d.path().join("prev.json");
        assert_eq!(statusline_output(&prev, "{}", &json!({}), CHAIN_TIMEOUT), "◆ nook");
        std::fs::write(&prev, json!({"type": "command", "command": "echo hello-from-user"}).to_string()).unwrap();
        assert_eq!(statusline_output(&prev, "{}", &json!({}), CHAIN_TIMEOUT), "hello-from-user");
    }

    #[test]
    fn slow_chain_falls_back_to_nook_line() {
        let d = tempfile::tempdir().unwrap();
        let prev = d.path().join("prev.json");
        #[cfg(windows)]
        let slow = "ping -n 6 127.0.0.1 >nul";
        #[cfg(not(windows))]
        let slow = "sleep 5";
        std::fs::write(&prev, json!({"type": "command", "command": slow}).to_string()).unwrap();
        let t = Instant::now();
        let out = statusline_output(&prev, "{}", &json!({"model": {"display_name": "M"}}), Duration::from_millis(300));
        assert_eq!(out, "◆ nook · M");
        assert!(t.elapsed() < Duration::from_secs(3));
    }
}
