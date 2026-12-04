//! Ingest: hook events, the statusLine and the transcript, reduced into one
//! `SessionState` per nook pane. Reducers are pure; `reader` does the file polling.

#![allow(dead_code)]

pub mod agents;
pub mod burn;
pub mod events;
pub mod pace;
pub mod reader;
pub mod state;
pub mod store;
pub mod transcript;

#[allow(unused_imports)]
pub use events::apply_event;
#[allow(unused_imports)]
pub use state::{
    ContextSplit, HookFailure, Limit, PromptCost, SessionState, Todo, apply_status,
};
#[allow(unused_imports)]
pub use transcript::apply_transcript_line;

#[cfg(test)]
mod tests {
    use super::reader::from_fixture_dir;
    use std::path::Path;

    fn fixtures() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures")
    }

    #[test]
    fn phase0_fixtures_reduce_to_real_values() {
        let st = from_fixture_dir(&fixtures());
        // statusLine
        assert_eq!(st.model.as_deref(), Some("Opus 5.5"));
        assert_eq!(st.model_id.as_deref(), Some("claude-opus-5-5"));
        assert_eq!(st.ctx_size, Some(1_000_000));
        assert_eq!(st.ctx_used_pct, Some(0.0));
        assert!((st.cost_usd.unwrap() - 0.666_487_895).abs() < 1e-6);
        assert_eq!(st.duration_ms, Some(170_490));
        let five = st.five_hour.as_ref().expect("five_hour limit");
        assert_eq!((five.used_pct, five.resets_at), (3.0, 1_796_340_000));
        assert_eq!(st.seven_day.as_ref().expect("seven_day limit").used_pct, 35.0);
        // events
        assert_eq!(st.session_id.as_deref(), Some("00000000-0000-4000-8000-000000000001"));
        assert!(st.transcript_path.is_some());
        assert_eq!(st.compacts.len(), 1);
        assert_eq!(st.edits_seen, 2, "one Edit and one Write in the fixtures");
        assert!(st.last_stop_ms.is_some());
        assert!(st.needs_approval, "the Notification fixture comes after the Stop");
        // prompt closed, with transcript tokens attributed to it
        assert_eq!(st.prompts.len(), 1);
        let p = &st.prompts[0];
        assert!(p.done && p.secs.unwrap() > 20.0, "{p:?}");
        assert!(p.tokens > 4_000, "{p:?}");
        assert_eq!(p.cost_usd, None, "no statusLine cost before the prompt started");
        // transcript: one burn point per distinct assistant message (10 in the fixture)
        assert_eq!(st.burn.len(), 10);
        assert_eq!(st.burn.iter().map(|b| b.1).sum::<u64>(), p.tokens);
        assert_eq!(st.hooks_ok, 1);
        assert_eq!(st.hooks_failed, 0);
        // the fixture ends with a compact boundary, so the context estimate was reset
        assert_eq!(st.split, None);
        assert_eq!(st.todos, None, "this Claude Code build has no TodoWrite");
    }

    #[test]
    fn fixtures_yield_linked_finished_agents() {
        use super::agents::{AgentStatus, ToolCat};
        let st = from_fixture_dir(&fixtures());
        let ag = &st.agents;
        assert_eq!(ag.agents.len(), 2, "{:?}", ag.agents.iter().map(|a| (&a.key, &a.id)).collect::<Vec<_>>());
        // the Agent call (tool_use_id-7) is linked to agent_id-1 by its meta file
        let a = ag.agents.iter().find(|a| a.key == "tool_use_id-7").expect("the Agent call");
        assert_eq!(a.id.as_deref(), Some("agent_id-1"));
        assert_eq!((a.agent_type.as_str(), a.model.as_deref()), ("general-purpose", Some("haiku")));
        assert!(a.background, "meta requestShape is background");
        assert!(a.tool_calls > 0 && !a.log.is_empty() && !a.spans.is_empty());
        assert!(a.spans.iter().any(|s| s.cat == ToolCat::Shell));
        assert!(a.tokens > 0, "tokens come from agent-agent_id-1.jsonl");
        // the second agent is only known from its own tool calls and meta file
        let b = ag.agents.iter().find(|a| a.id.as_deref() == Some("agent_id-2")).expect("agent_id-2");
        assert!(b.tool_calls > 0 && b.tokens > 0);
        assert!(!b.name.is_empty());
        for a in &ag.agents {
            assert_eq!(a.status, AgentStatus::Done, "{}", a.key);
            assert!(a.ended_ms.is_some() && a.started_ms.is_some());
            assert!(a.spans.iter().all(|s| s.end_ms.is_some()), "no open spans left");
        }
        assert_eq!(ag.running(), 0);
        assert!(ag.tokens() > 0 && ag.first_start().is_some());
        // main lane: its own calls only (Read, Write, Edit, Bash x2, TaskStop, Agent)
        assert_eq!(ag.main.tool_calls, 7);
        assert_eq!(ag.main.status, AgentStatus::Done);
        assert_eq!(a.tool_calls + b.tool_calls, 3, "agent_id-1 x2 and agent_id-2 x1 in the fixtures");
    }

    #[test]
    fn fixture_transcript_before_compact_has_a_split() {
        use super::{apply_status, apply_transcript_line};
        let text = std::fs::read_to_string(fixtures().join("transcript.jsonl")).unwrap();
        let mut st = super::SessionState::default();
        for l in text.lines() {
            let v: serde_json::Value = serde_json::from_str(l).unwrap();
            if v["subtype"] == "compact_boundary" {
                break;
            }
            apply_transcript_line(&mut st, &v);
        }
        apply_status(&mut st, &serde_json::json!({"context_window": {"current_usage": {
            "input_tokens": 4, "cache_creation_input_tokens": 1276, "cache_read_input_tokens": 74458}}}));
        let sp = st.split.clone().expect("split");
        assert_eq!(sp.sys, 2 + 35465 + 34710);
        assert!(sp.files > 0, "Read results were counted");
        assert_eq!(sp.sys + sp.files + sp.chat, 4 + 1276 + 74458);
    }
}
