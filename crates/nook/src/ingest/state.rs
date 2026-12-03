//! The per-session state the side panel draws, plus the statusLine reducer.
//! Event and transcript reducers live in `events.rs` and `transcript.rs`.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;

use serde_json::Value;

use super::agents::AgentsState;

/// Prompts kept in `SessionState::prompts`.
pub const MAX_PROMPTS: usize = 200;
/// Burn points are bounded to the last 7 days and this many entries.
pub const BURN_WINDOW_SECS: i64 = 7 * 24 * 3600;
pub const MAX_BURN: usize = 20_000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Limit {
    pub used_pct: f64,
    /// Unix seconds.
    pub resets_at: i64,
}

/// Estimate: sys = first reply's prompt, files = Read/Grep/Glob results, chat = the rest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContextSplit {
    pub sys: u64,
    pub files: u64,
    pub chat: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Todo {
    pub content: String,
    /// pending | in_progress | completed
    pub status: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PromptCost {
    /// First 60 chars of the prompt, one line.
    pub head: String,
    pub started_ms: i64,
    pub tokens: u64,
    pub cost_usd: Option<f64>,
    pub secs: Option<f64>,
    pub done: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HookFailure {
    pub name: String,
    pub exit_code: Option<i64>,
    pub ts_ms: i64,
}

/// Parser bookkeeping that is not drawn; kept in the state so reducers stay pure.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Aux {
    /// Cost at the moment the open prompt started.
    pub cost_baseline: Option<f64>,
    /// tool_use id -> tool name, for Read/Grep/Glob results.
    pub tool_names: HashMap<String, String>,
    /// Recent assistant message ids; one message is written as several lines.
    pub seen_msgs: VecDeque<String>,
    pub sys: Option<u64>,
    pub files_tokens: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionState {
    pub session_id: Option<String>,
    pub transcript_path: Option<PathBuf>,
    /// `model.display_name`.
    pub model: Option<String>,
    pub model_id: Option<String>,
    pub duration_ms: Option<u64>,
    pub cost_usd: Option<f64>,
    pub ctx_used_pct: Option<f64>,
    pub ctx_size: Option<u64>,
    pub ctx_used_tokens: Option<u64>,
    pub total_in: Option<u64>,
    pub total_out: Option<u64>,
    pub split: Option<ContextSplit>,
    /// Compact timestamps, ms.
    pub compacts: Vec<i64>,
    pub five_hour: Option<Limit>,
    pub seven_day: Option<Limit>,
    /// (unix s, tokens) per assistant message, last 7 days.
    pub burn: Vec<(i64, u64)>,
    pub todos: Option<Vec<Todo>>,
    pub prompts: Vec<PromptCost>,
    pub hooks_ok: u32,
    pub hooks_failed: u32,
    pub last_hook_failure: Option<HookFailure>,
    pub needs_approval: bool,
    /// `message` of the latest `permission_prompt` notification.
    pub last_notification: Option<String>,
    pub last_stop_ms: Option<i64>,
    /// `last_assistant_message` of the latest `Stop` (the commit-message draft comes from it).
    pub last_assistant_message: Option<String>,
    pub edits_seen: u64,
    pub agents: AgentsState,
    pub aux: Aux,
}

impl SessionState {
    /// Recompute `split` from the aux counters and the latest context size.
    pub fn refresh_split(&mut self) {
        self.split = match (self.aux.sys, self.ctx_used_tokens) {
            (Some(sys), Some(used)) => {
                let sys = sys.min(used);
                let files = self.aux.files_tokens.min(used - sys);
                Some(ContextSplit { sys, files, chat: used - sys - files })
            }
            _ => None,
        };
    }

    /// Reset the context estimate after `/compact` or `/clear`.
    pub fn reset_split(&mut self) {
        self.aux.sys = None;
        self.aux.files_tokens = 0;
        self.refresh_split();
    }
}

fn f(v: &Value, ptr: &str) -> Option<f64> {
    v.pointer(ptr).and_then(Value::as_f64)
}

fn u(v: &Value, ptr: &str) -> Option<u64> {
    let x = v.pointer(ptr)?;
    x.as_u64().or_else(|| x.as_f64().filter(|n| *n >= 0.0).map(|n| n as u64))
}

fn s(v: &Value, ptr: &str) -> Option<String> {
    v.pointer(ptr).and_then(Value::as_str).filter(|t| !t.is_empty()).map(str::to_owned)
}

fn limit(v: &Value, ptr: &str) -> Option<Limit> {
    let used = f(v, &format!("{ptr}/used_percentage"))?;
    let resets = v
        .pointer(&format!("{ptr}/resets_at"))
        .and_then(|x| x.as_i64().or_else(|| x.as_f64().map(|n| n as i64)))?;
    Some(Limit { used_pct: used, resets_at: resets })
}

/// Apply one statusLine JSON object. Missing fields keep their previous value,
/// except `used_percentage`, which is null before the first reply.
pub fn apply_status(st: &mut SessionState, v: &Value) {
    if let Some(x) = s(v, "/session_id") {
        st.session_id = Some(x);
    }
    if let Some(x) = s(v, "/transcript_path") {
        st.transcript_path = Some(PathBuf::from(x));
    }
    if let Some(x) = s(v, "/model/display_name") {
        st.model = Some(x);
    }
    if let Some(x) = s(v, "/model/id") {
        st.model_id = Some(x);
    }
    st.duration_ms = u(v, "/cost/total_duration_ms").or(st.duration_ms);
    st.cost_usd = f(v, "/cost/total_cost_usd").or(st.cost_usd);
    st.ctx_used_pct = f(v, "/context_window/used_percentage");
    st.ctx_size = u(v, "/context_window/context_window_size").or(st.ctx_size);
    if let Some(cu) = v.pointer("/context_window/current_usage").filter(|c| c.is_object()) {
        let sum: u64 = ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"]
            .iter()
            .filter_map(|k| u(cu, &format!("/{k}")))
            .sum();
        st.ctx_used_tokens = Some(sum);
    }
    st.total_in = u(v, "/context_window/total_input_tokens").or(st.total_in);
    st.total_out = u(v, "/context_window/total_output_tokens").or(st.total_out);
    if let Some(l) = limit(v, "/rate_limits/five_hour") {
        st.five_hour = Some(l);
    }
    if let Some(l) = limit(v, "/rate_limits/seven_day") {
        st.seven_day = Some(l);
    }
    st.refresh_split();
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn status_fields() {
        let mut st = SessionState::default();
        apply_status(
            &mut st,
            &json!({
                "model": {"id": "claude-opus-5-5", "display_name": "Opus 5.5"},
                "cost": {"total_cost_usd": 1.5, "total_duration_ms": 1000},
                "context_window": {
                    "used_percentage": 12.5, "context_window_size": 1000000,
                    "total_input_tokens": 10, "total_output_tokens": 20,
                    "current_usage": {"input_tokens": 1, "cache_creation_input_tokens": 2, "cache_read_input_tokens": 3, "output_tokens": 9}
                },
                "rate_limits": {"five_hour": {"used_percentage": 3, "resets_at": 100}, "seven_day": {"used_percentage": 35.5, "resets_at": 200}}
            }),
        );
        assert_eq!(st.model.as_deref(), Some("Opus 5.5"));
        assert_eq!(st.ctx_used_tokens, Some(6));
        assert_eq!(st.ctx_used_pct, Some(12.5));
        assert_eq!(st.five_hour, Some(Limit { used_pct: 3.0, resets_at: 100 }));
        assert_eq!(st.seven_day.as_ref().unwrap().used_pct, 35.5);
        assert_eq!((st.total_in, st.total_out), (Some(10), Some(20)));
    }

    #[test]
    fn null_percentage_and_missing_fields_are_none() {
        let mut st = SessionState::default();
        apply_status(&mut st, &json!({"context_window": {"used_percentage": null, "current_usage": null}}));
        assert_eq!(st.ctx_used_pct, None);
        assert_eq!(st.ctx_used_tokens, None);
        assert_eq!(st.five_hour, None);
        apply_status(&mut st, &json!("garbage"));
        assert_eq!(st.ctx_used_pct, None);
    }

    #[test]
    fn split_is_clamped_to_context() {
        let mut st = SessionState::default();
        st.ctx_used_tokens = Some(100);
        st.aux.sys = Some(150);
        st.aux.files_tokens = 10;
        st.refresh_split();
        assert_eq!(st.split, Some(ContextSplit { sys: 100, files: 0, chat: 0 }));
        st.aux.sys = Some(60);
        st.refresh_split();
        assert_eq!(st.split, Some(ContextSplit { sys: 60, files: 10, chat: 30 }));
    }
}
