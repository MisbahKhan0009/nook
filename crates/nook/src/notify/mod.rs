//! Desktop notifications: build a `Note` from a hook payload, throttle, show a native toast.
//!
//! The in-app toast is the designed one; the native toast is a best-effort extra (see `windows`).
#![allow(dead_code)]

use std::collections::HashMap;

use serde_json::Value;

mod windows;

#[allow(unused_imports)]
pub use windows::{show_native, toast_script};

/// Longest body text shown, in characters.
const MAX_BODY: usize = 120;
/// Same kind + project within this window is dropped.
const THROTTLE_MS: i64 = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Finished,
    Approval,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub kind: Kind,
    pub project: String,
    pub title: String,
    pub body: String,
    pub at_ms: i64,
}

/// `Stop` hook: "Claude finished" with the first line of the last message.
pub fn from_stop(project: &str, last_assistant_message: Option<&str>, at_ms: i64) -> Note {
    let body = last_assistant_message
        .and_then(first_line)
        .unwrap_or_else(|| "Done.".to_string());
    Note {
        kind: Kind::Finished,
        project: project.to_string(),
        title: "Claude finished".to_string(),
        body,
        at_ms,
    }
}

/// `Notification` hook. `permission_prompt` is an approval request; any other type
/// (e.g. `idle_prompt`) is "Claude is waiting". `None` when the payload carries neither a
/// type nor a message.
pub fn from_notification(project: &str, payload: &Value, at_ms: i64) -> Option<Note> {
    let ntype = payload.get("notification_type").and_then(Value::as_str);
    let message = payload.get("message").and_then(Value::as_str);
    if ntype.is_none() && message.is_none() {
        return None;
    }
    let (title, fallback) = if ntype == Some("permission_prompt") {
        ("Claude needs approval", "Permission needed.")
    } else {
        ("Claude is waiting", "Waiting for your input.")
    };
    let body = message
        .and_then(first_line)
        .unwrap_or_else(|| fallback.to_string());
    Some(Note {
        kind: Kind::Approval,
        project: project.to_string(),
        title: title.to_string(),
        body,
        at_ms,
    })
}

/// First non-empty line, markdown markers stripped, capped at 120 chars.
fn first_line(text: &str) -> Option<String> {
    let line = text.lines().map(clean_line).find(|l| !l.is_empty())?;
    Some(truncate(&line, MAX_BODY))
}

fn clean_line(line: &str) -> String {
    let t = line.trim().trim_start_matches(['#', '>', '-', '*', '+', ' ']);
    let t: String = t.chars().filter(|c| !matches!(c, '*' | '`')).collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max - 1).collect();
    out.push('…');
    out
}

/// Drops repeats of the same kind + project inside 10 s.
#[derive(Debug, Default)]
pub struct Notifier {
    last: HashMap<(Kind, String), i64>,
}

impl Notifier {
    pub fn new() -> Self {
        Self::default()
    }

    /// True when the note should be shown; records it as sent.
    pub fn should_send(&mut self, note: &Note) -> bool {
        let key = (note.kind, note.project.clone());
        if let Some(&prev) = self.last.get(&key)
            && note.at_ms >= prev
            && note.at_ms - prev < THROTTLE_MS
        {
            return false;
        }
        self.last.insert(key, note.at_ms);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn stop_uses_first_clean_line() {
        let n = from_stop("nook", Some("\n\n## **Fixed** the `bug`\nmore"), 1);
        assert_eq!(n.title, "Claude finished");
        assert_eq!(n.body, "Fixed the bug");
        assert_eq!(n.kind, Kind::Finished);
    }

    #[test]
    fn stop_missing_or_blank_is_done() {
        assert_eq!(from_stop("p", None, 1).body, "Done.");
        assert_eq!(from_stop("p", Some("  \n \n"), 1).body, "Done.");
    }

    #[test]
    fn body_capped_at_120() {
        let n = from_stop("p", Some(&"x".repeat(300)), 1);
        assert_eq!(n.body.chars().count(), 120);
        assert!(n.body.ends_with('…'));
    }

    #[test]
    fn permission_prompt_is_approval() {
        let p = json!({"notification_type": "permission_prompt", "message": "Run rm -rf?"});
        let n = from_notification("p", &p, 1).unwrap();
        assert_eq!(n.title, "Claude needs approval");
        assert_eq!(n.body, "Run rm -rf?");
        assert_eq!(n.kind, Kind::Approval);
    }

    #[test]
    fn other_types_are_waiting() {
        let p = json!({"notification_type": "idle_prompt", "message": "Claude is waiting for you"});
        let n = from_notification("p", &p, 1).unwrap();
        assert_eq!(n.title, "Claude is waiting");
        assert_eq!(n.kind, Kind::Approval);
        let bare = json!({"notification_type": "idle_prompt"});
        let n = from_notification("p", &bare, 1).unwrap();
        assert_eq!(n.body, "Waiting for your input.");
    }

    #[test]
    fn empty_payload_is_none() {
        assert!(from_notification("p", &json!({}), 1).is_none());
    }

    #[test]
    fn throttle_same_kind_and_project() {
        let mut t = Notifier::new();
        assert!(t.should_send(&from_stop("p", None, 1_000)));
        assert!(!t.should_send(&from_stop("p", None, 5_000)));
        assert!(t.should_send(&from_stop("q", None, 5_000)));
        let appr = from_notification("p", &json!({"message": "m"}), 5_000).unwrap();
        assert!(t.should_send(&appr));
        assert!(t.should_send(&from_stop("p", None, 11_000)));
    }
}
