//! Ingest: hook events, the statusLine and the transcript, reduced into one
//! `SessionState` per nook pane. Reducers are pure; `reader` does the file polling.

#![allow(dead_code)]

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
