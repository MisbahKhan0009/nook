//! Hook event reducer: one `{"event","payload"}` line from `events.jsonl`.

use std::path::PathBuf;

use serde_json::Value;

use super::agents;
use super::state::{MAX_PROMPTS, PromptCost, SessionState, Todo};

const EDIT_TOOLS: &[&str] = &["Edit", "Write", "MultiEdit", "NotebookEdit"];

/// First 60 chars of a prompt on one line.
fn head(prompt: &str) -> String {
    let one: Vec<&str> = prompt.split_whitespace().collect();
    one.join(" ").chars().take(60).collect()
}

fn str_of<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// Close the open prompt (the last one, if not done). `end_ms` of None only marks it done.
fn close_prompt(st: &mut SessionState, end_ms: Option<i64>) {
    let (cost_now, baseline) = (st.cost_usd, st.aux.cost_baseline.take());
    let Some(p) = st.prompts.last_mut().filter(|p| !p.done) else { return };
    p.done = true;
    if let Some(end) = end_ms {
        p.secs = Some(((end - p.started_ms).max(0)) as f64 / 1000.0);
        if let (Some(now), Some(base)) = (cost_now, baseline) {
            p.cost_usd = Some((now - base).max(0.0));
        }
    }
}

/// Apply one hook event. `ts_ms` is the capture time written by `nook hook`.
pub fn apply_event(st: &mut SessionState, event: &str, payload: &Value, ts_ms: i64) {
    if let Some(id) = str_of(payload, "session_id") {
        st.session_id = Some(id.to_owned());
    }
    if let Some(p) = str_of(payload, "transcript_path") {
        st.transcript_path = Some(PathBuf::from(p));
    }
    agents::on_event(&mut st.agents, event, payload, ts_ms);
    match event {
        "UserPromptSubmit" => {
            close_prompt(st, None); // a Stop we never saw
            st.aux.cost_baseline = st.cost_usd;
            st.prompts.push(PromptCost {
                head: head(str_of(payload, "prompt").unwrap_or("")),
                started_ms: ts_ms,
                ..PromptCost::default()
            });
            if st.prompts.len() > MAX_PROMPTS {
                st.prompts.remove(0);
            }
            st.needs_approval = false;
        }
        "Stop" => {
            close_prompt(st, Some(ts_ms));
            st.last_stop_ms = Some(ts_ms);
            st.last_assistant_message =
                payload.get("last_assistant_message").and_then(Value::as_str).map(str::to_owned);
            st.needs_approval = false;
        }
        "Notification" => {
            if str_of(payload, "notification_type") == Some("permission_prompt") {
                st.needs_approval = true;
                st.last_notification = str_of(payload, "message").map(str::to_owned);
            }
        }
        "PostToolUse" => {
            let tool = str_of(payload, "tool_name").unwrap_or("");
            if EDIT_TOOLS.contains(&tool) {
                st.edits_seen += 1;
            } else if tool == "TodoWrite" && str_of(payload, "agent_id").is_none() {
                // An agent's own todo list lives on its card (`agents`), not here.
                if let Some(list) = payload.pointer("/tool_input/todos").and_then(Value::as_array) {
                    st.todos = Some(todos(list));
                }
            }
            // Any tool finishing means the permission prompt (if any) was answered.
            st.needs_approval = false;
        }
        "PreCompact" => st.compacts.push(ts_ms),
        _ => {}
    }
}

pub(crate) fn todos(list: &[Value]) -> Vec<Todo> {
    list.iter()
        .filter_map(|t| {
            let content = str_of(t, "content").or_else(|| str_of(t, "subject"))?;
            let status = str_of(t, "status").unwrap_or("pending");
            Some(Todo { content: content.to_owned(), status: status.to_owned() })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn prompt_lifecycle_with_cost_delta() {
        let mut st = SessionState::default();
        st.cost_usd = Some(1.0);
        apply_event(&mut st, "UserPromptSubmit", &json!({"prompt": "fix\n  the   bug please"}), 10_000);
        assert_eq!(st.prompts[0].head, "fix the bug please");
        assert!(!st.prompts[0].done);
        st.cost_usd = Some(1.25);
        apply_event(&mut st, "Stop", &json!({}), 14_500);
        let p = &st.prompts[0];
        assert!(p.done);
        assert_eq!(p.secs, Some(4.5));
        assert_eq!(p.cost_usd, Some(0.25));
        assert_eq!(st.last_stop_ms, Some(14_500));
    }

    #[test]
    fn unknown_cost_stays_none() {
        let mut st = SessionState::default();
        apply_event(&mut st, "UserPromptSubmit", &json!({"prompt": "a"}), 0);
        apply_event(&mut st, "Stop", &json!({}), 1000);
        assert_eq!(st.prompts[0].cost_usd, None);
        assert_eq!(st.prompts[0].secs, Some(1.0));
    }

    #[test]
    fn head_is_capped_at_60_chars() {
        assert_eq!(head(&"é".repeat(100)).chars().count(), 60);
    }

    #[test]
    fn prompts_are_bounded() {
        let mut st = SessionState::default();
        for i in 0..250 {
            apply_event(&mut st, "UserPromptSubmit", &json!({"prompt": "p"}), i);
        }
        assert_eq!(st.prompts.len(), MAX_PROMPTS);
        assert_eq!(st.prompts[0].started_ms, 50);
    }

    #[test]
    fn approval_edits_todos_compact() {
        let mut st = SessionState::default();
        apply_event(&mut st, "Notification", &json!({"notification_type": "permission_prompt"}), 1);
        assert!(st.needs_approval);
        apply_event(&mut st, "Notification", &json!({"notification_type": "idle_prompt"}), 2);
        assert!(st.needs_approval);
        apply_event(&mut st, "PostToolUse", &json!({"tool_name": "Edit"}), 3);
        assert!(!st.needs_approval);
        assert_eq!(st.edits_seen, 1);
        apply_event(&mut st, "PostToolUse", &json!({"tool_name": "Bash"}), 4);
        assert_eq!(st.edits_seen, 1);
        apply_event(
            &mut st,
            "PostToolUse",
            &json!({"tool_name": "TodoWrite", "tool_input": {"todos": [
                {"content": "a", "status": "completed"}, {"content": "b", "status": "in_progress"}, {"bad": 1}]}}),
            5,
        );
        assert_eq!(st.todos.as_ref().unwrap().len(), 2);
        assert_eq!(st.todos.as_ref().unwrap()[1].status, "in_progress");
        apply_event(&mut st, "PreCompact", &json!({}), 99);
        assert_eq!(st.compacts, vec![99]);
    }

    #[test]
    fn ids_and_path_come_from_any_payload() {
        let mut st = SessionState::default();
        apply_event(&mut st, "SessionStart", &json!({"session_id": "s1", "transcript_path": "/t.jsonl"}), 1);
        assert_eq!(st.session_id.as_deref(), Some("s1"));
        assert_eq!(st.transcript_path, Some(PathBuf::from("/t.jsonl")));
    }
}
