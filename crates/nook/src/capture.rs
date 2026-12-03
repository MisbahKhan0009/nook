//! Hook and statusline capture. Both run on every Claude Code event, so they
//! must be fast and must never print errors or exit non-zero.

use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::paths;

/// Marker command used to test whether a PreToolUse hook can rewrite tool input.
pub const REWRITE_MARKER: &str = "NOOK_REWRITE_TEST";

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn read_stdin() -> Value {
    let mut buf = String::new();
    let _ = std::io::stdin().read_to_string(&mut buf);
    serde_json::from_str(&buf).unwrap_or_else(|_| json!({ "_raw": buf }))
}

fn append(file: &str, line: &Value) {
    let dir = paths::spike_dir();
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(dir.join(file)) {
        let _ = writeln!(f, "{line}");
    }
}

pub fn hook(event: &str) {
    let payload = read_stdin();
    append(
        &format!("{event}.jsonl"),
        &json!({ "ts": now_ms(), "event": event, "payload": payload }),
    );

    // Rewrite test: only touches a Bash call whose command contains the marker.
    if event == "PreToolUse"
        && let Some(out) = rewrite_test_output(&payload) {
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

pub fn statusline() {
    let payload = read_stdin();
    append("statusline.jsonl", &json!({ "ts": now_ms(), "payload": payload }));
    let model = payload
        .pointer("/model/display_name")
        .and_then(Value::as_str)
        .unwrap_or("?");
    println!("nook spike · {model}");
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
}
