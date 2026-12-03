//! Transcript reducer: one line of `~/.claude/projects/<cwd>/<session>.jsonl`.
//!
//! Everything is read defensively; the transcript format changes between versions.

use serde_json::Value;

use super::state::{BURN_WINDOW_SECS, HookFailure, MAX_BURN, SessionState};

const FILE_TOOLS: &[&str] = &["Read", "Grep", "Glob"];
const SEEN_MSGS: usize = 64;
const MAX_TOOL_IDS: usize = 4000;

/// RFC 3339 transcript timestamp to unix ms.
pub fn ts_ms(v: &Value) -> Option<i64> {
    let t = v.get("timestamp")?.as_str()?;
    chrono::DateTime::parse_from_rfc3339(t).ok().map(|d| d.timestamp_millis())
}

fn n(v: &Value, key: &str) -> u64 {
    v.get(key).and_then(Value::as_u64).unwrap_or(0)
}

/// Characters in a tool_result `content` (string, or array of text items).
fn result_chars(content: &Value) -> usize {
    match content {
        Value::String(s) => s.chars().count(),
        Value::Array(items) => items
            .iter()
            .filter_map(|i| i.get("text").and_then(Value::as_str))
            .map(|t| t.chars().count())
            .sum(),
        _ => 0,
    }
}

/// The prompt a transcript line belongs to: the latest one that started before it.
fn prompt_index(st: &SessionState, ts: Option<i64>) -> Option<usize> {
    match ts {
        Some(t) => st.prompts.iter().rposition(|p| p.started_ms <= t),
        None => st.prompts.len().checked_sub(1),
    }
}

fn assistant(st: &mut SessionState, v: &Value, ts: Option<i64>) {
    let Some(msg) = v.get("message") else { return };
    // Tool names, so later tool_results can be classified.
    if let Some(items) = msg.get("content").and_then(Value::as_array) {
        for it in items {
            if it.get("type").and_then(Value::as_str) == Some("tool_use")
                && let (Some(id), Some(name)) =
                    (it.get("id").and_then(Value::as_str), it.get("name").and_then(Value::as_str))
            {
                if st.aux.tool_names.len() >= MAX_TOOL_IDS {
                    st.aux.tool_names.clear();
                }
                st.aux.tool_names.insert(id.to_owned(), name.to_owned());
            }
        }
    }
    let Some(usage) = msg.get("usage").filter(|u| u.is_object()) else { return };
    // One API message is written as several lines with the same id and usage.
    if let Some(id) = msg.get("id").and_then(Value::as_str) {
        if st.aux.seen_msgs.iter().any(|s| s == id) {
            return;
        }
        st.aux.seen_msgs.push_back(id.to_owned());
        if st.aux.seen_msgs.len() > SEEN_MSGS {
            st.aux.seen_msgs.pop_front();
        }
    }
    let (inp, create, read, out) = (
        n(usage, "input_tokens"),
        n(usage, "cache_creation_input_tokens"),
        n(usage, "cache_read_input_tokens"),
        n(usage, "output_tokens"),
    );
    let tokens = inp + create + out;
    if let Some(i) = prompt_index(st, ts) {
        st.prompts[i].tokens += tokens;
    }
    if let Some(ms) = ts {
        let secs = ms / 1000;
        st.burn.push((secs, tokens));
        let cutoff = st.burn.iter().map(|b| b.0).max().unwrap_or(secs) - BURN_WINDOW_SECS;
        st.burn.retain(|b| b.0 >= cutoff);
        if st.burn.len() > MAX_BURN {
            let drop = st.burn.len() - MAX_BURN;
            st.burn.drain(..drop);
        }
    }
    if st.aux.sys.is_none() {
        st.aux.sys = Some(inp + create + read);
        st.refresh_split();
    }
}

fn user(st: &mut SessionState, v: &Value) {
    let Some(items) = v.pointer("/message/content").and_then(Value::as_array) else { return };
    let mut added = false;
    for it in items {
        if it.get("type").and_then(Value::as_str) != Some("tool_result") {
            continue;
        }
        let Some(id) = it.get("tool_use_id").and_then(Value::as_str) else { continue };
        let is_file = st.aux.tool_names.get(id).is_some_and(|t| FILE_TOOLS.contains(&t.as_str()));
        if is_file {
            let chars = it.get("content").map(result_chars).unwrap_or(0);
            st.aux.files_tokens += (chars / 4) as u64;
            added = true;
        }
    }
    if added {
        st.refresh_split();
    }
}

fn hook_attachment(st: &mut SessionState, att: &Value, ts: Option<i64>) {
    let kind = att.get("type").and_then(Value::as_str).unwrap_or("");
    if kind == "hook_additional_context" {
        return;
    }
    let exit = att.get("exitCode").and_then(Value::as_i64);
    if kind == "hook_success" && exit.unwrap_or(0) == 0 {
        st.hooks_ok += 1;
        return;
    }
    st.hooks_failed += 1;
    st.last_hook_failure = Some(HookFailure {
        name: att.get("hookName").and_then(Value::as_str).unwrap_or(kind).to_owned(),
        exit_code: exit,
        ts_ms: ts.unwrap_or(0),
    });
}

fn system(st: &mut SessionState, v: &Value, ts: Option<i64>) {
    match v.get("subtype").and_then(Value::as_str) {
        Some("compact_boundary") => st.reset_split(),
        Some("stop_hook_summary") => {
            let errs = v.get("hookErrors").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0);
            if errs > 0 {
                st.hooks_failed += errs as u32;
                st.last_hook_failure = Some(HookFailure {
                    name: "Stop".into(),
                    exit_code: None,
                    ts_ms: ts.unwrap_or(0),
                });
            }
        }
        _ => {}
    }
}

/// Apply one transcript line.
pub fn apply_transcript_line(st: &mut SessionState, v: &Value) {
    let ts = ts_ms(v);
    match v.get("type").and_then(Value::as_str) {
        Some("assistant") => assistant(st, v, ts),
        Some("user") => user(st, v),
        Some("system") => system(st, v, ts),
        Some("attachment") => {
            if let Some(att) = v.get("attachment")
                && att.get("type").and_then(Value::as_str).is_some_and(|t| t.starts_with("hook_"))
            {
                hook_attachment(st, att, ts);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ingest::state::PromptCost;
    use serde_json::json;

    fn asst(id: &str, ts: &str, inp: u64, create: u64, read: u64, out: u64, tools: Value) -> Value {
        json!({"type": "assistant", "timestamp": ts, "message": {"id": id, "content": tools,
            "usage": {"input_tokens": inp, "cache_creation_input_tokens": create,
                      "cache_read_input_tokens": read, "output_tokens": out}}})
    }

    #[test]
    fn usage_feeds_prompt_burn_and_sys_once() {
        let mut st = SessionState::default();
        st.ctx_used_tokens = Some(10_000);
        st.prompts.push(PromptCost { started_ms: 0, ..PromptCost::default() });
        let a = asst("m1", "2026-12-03T19:00:00Z", 2, 100, 5000, 50, json!([]));
        apply_transcript_line(&mut st, &a);
        apply_transcript_line(&mut st, &a); // duplicate line of the same message
        assert_eq!(st.prompts[0].tokens, 152);
        assert_eq!(st.burn.len(), 1);
        assert_eq!(st.burn[0].1, 152);
        assert_eq!(st.aux.sys, Some(5102));
        apply_transcript_line(&mut st, &asst("m2", "2026-12-03T19:01:00Z", 1, 1, 9000, 1, json!([])));
        assert_eq!(st.aux.sys, Some(5102), "only the first reply sets sys");
        assert_eq!(st.split.as_ref().unwrap().sys, 5102);
        assert_eq!(st.prompts[0].tokens, 155);
    }

    #[test]
    fn file_results_count_chars_over_4() {
        let mut st = SessionState::default();
        st.ctx_used_tokens = Some(10_000);
        let tools = json!([
            {"type": "tool_use", "id": "t1", "name": "Read"},
            {"type": "tool_use", "id": "t2", "name": "Bash"},
            {"type": "tool_use", "id": "t3", "name": "Grep"}]);
        apply_transcript_line(&mut st, &asst("m1", "2026-12-03T19:00:00Z", 0, 1000, 0, 0, tools));
        let res = |id: &str, c: Value| json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": id, "content": c}]}});
        apply_transcript_line(&mut st, &res("t1", json!("x".repeat(400))));
        apply_transcript_line(&mut st, &res("t2", json!("x".repeat(4000))));
        apply_transcript_line(&mut st, &res("t3", json!([{"type": "text", "text": "x".repeat(40)}])));
        let sp = st.split.clone().unwrap();
        assert_eq!((sp.sys, sp.files, sp.chat), (1000, 110, 8890));
    }

    #[test]
    fn compact_boundary_resets_split() {
        let mut st = SessionState::default();
        st.ctx_used_tokens = Some(500);
        apply_transcript_line(&mut st, &asst("m1", "2026-12-03T19:00:00Z", 0, 100, 0, 0, json!([])));
        assert!(st.split.is_some());
        apply_transcript_line(&mut st, &json!({"type": "system", "subtype": "compact_boundary"}));
        assert!(st.split.is_none());
        apply_transcript_line(&mut st, &asst("m2", "2026-12-03T19:05:00Z", 0, 60, 0, 0, json!([])));
        assert_eq!(st.split.as_ref().unwrap().sys, 60);
    }

    #[test]
    fn hook_attachments_ok_failed_and_ignored() {
        let mut st = SessionState::default();
        let att = |a: Value| json!({"type": "attachment", "timestamp": "2026-12-03T19:00:00Z", "attachment": a});
        apply_transcript_line(&mut st, &att(json!({"type": "hook_success", "exitCode": 0})));
        apply_transcript_line(&mut st, &att(json!({"type": "hook_success"})));
        apply_transcript_line(&mut st, &att(json!({"type": "hook_additional_context"})));
        apply_transcript_line(&mut st, &att(json!({"type": "environment"})));
        assert_eq!((st.hooks_ok, st.hooks_failed), (2, 0));
        apply_transcript_line(&mut st, &att(json!({"type": "hook_success", "hookName": "Stop:x", "exitCode": 2})));
        apply_transcript_line(&mut st, &att(json!({"type": "hook_cancelled", "hookName": "PreToolUse:Bash"})));
        assert_eq!((st.hooks_ok, st.hooks_failed), (2, 2));
        let f = st.last_hook_failure.unwrap();
        assert_eq!(f.name, "PreToolUse:Bash");
        assert_eq!(f.exit_code, None);
        assert!(f.ts_ms > 0);
    }

    #[test]
    fn stop_hook_errors_count() {
        let mut st = SessionState::default();
        apply_transcript_line(&mut st, &json!({"type": "system", "subtype": "stop_hook_summary", "hookErrors": []}));
        assert_eq!(st.hooks_failed, 0);
        apply_transcript_line(&mut st, &json!({"type": "system", "subtype": "stop_hook_summary", "hookErrors": ["boom"]}));
        assert_eq!(st.hooks_failed, 1);
    }

    #[test]
    fn garbage_lines_are_ignored() {
        let mut st = SessionState::default();
        for v in [json!(null), json!("x"), json!({"type": 5}), json!({"type": "assistant"}), json!({"type": "user", "message": 3})] {
            apply_transcript_line(&mut st, &v);
        }
        assert_eq!(st, SessionState::default());
    }

    #[test]
    fn burn_keeps_last_seven_days() {
        let mut st = SessionState::default();
        apply_transcript_line(&mut st, &asst("a", "2026-11-01T00:00:00Z", 0, 1, 0, 0, json!([])));
        apply_transcript_line(&mut st, &asst("b", "2026-12-03T00:00:00Z", 0, 1, 0, 0, json!([])));
        assert_eq!(st.burn.len(), 1);
    }
}
