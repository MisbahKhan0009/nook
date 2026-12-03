use super::*;
use crate::ingest::agents::ToolCat;
use serde_json::json;

fn ev(st: &mut AgentsState, event: &str, p: Value, ts: i64) {
    on_event(st, event, &p, ts);
}

fn spawn_call(st: &mut AgentsState, tuid: &str, extra: Value, ts: i64) {
    let mut input = json!({"description": "scan repo", "prompt": "do it", "subagent_type": "Explore", "model": "claude-haiku-5-5"});
    if let (Some(i), Some(e)) = (input.as_object_mut(), extra.as_object()) {
        i.extend(e.clone());
    }
    ev(st, "PreToolUse", json!({"tool_name": "Agent", "tool_use_id": tuid, "tool_input": input}), ts);
}

fn tool(st: &mut AgentsState, aid: Option<&str>, tuid: &str, name: &str, input: Value, ts: i64) {
    let mut p = json!({"tool_name": name, "tool_use_id": tuid, "tool_input": input});
    if let Some(a) = aid {
        p["agent_id"] = json!(a);
        p["agent_type"] = json!("Explore");
    }
    ev(st, "PreToolUse", p, ts);
}

fn done(st: &mut AgentsState, aid: Option<&str>, tuid: &str, name: &str, resp: Value, ts: i64) {
    let mut p = json!({"tool_name": name, "tool_use_id": tuid, "tool_response": resp});
    if let Some(a) = aid {
        p["agent_id"] = json!(a);
    }
    ev(st, "PostToolUse", p, ts);
}

#[test]
fn queued_running_done() {
    let mut st = AgentsState::default();
    spawn_call(&mut st, "tu1", json!({}), 1000);
    let a = &st.agents[0];
    assert_eq!((a.key.as_str(), a.name.as_str(), a.agent_type.as_str()), ("tu1", "scan repo", "Explore"));
    assert_eq!((a.model.as_deref(), a.task.as_str(), a.status), (Some("haiku 5.5"), "do it", AgentStatus::Queued));
    assert_eq!((a.started_ms, a.parent.clone(), a.background), (Some(1000), None, false));
    assert_eq!(st.main.tool_calls, 1, "the Agent call is a main tool call");
    // its first own tool call links the id (fallback by type) and starts it
    tool(&mut st, Some("ag1"), "t2", "Grep", json!({"pattern": "deadline", "path": "server/"}), 2000);
    let a = &st.agents[0];
    assert_eq!((a.id.as_deref(), a.status, a.tool_calls), (Some("ag1"), AgentStatus::Running, 1));
    assert_eq!(a.now.as_deref(), Some("Grep \"deadline\" server/"));
    assert_eq!(a.spans[0], Span { start_ms: 2000, end_ms: None, cat: ToolCat::Read });
    done(&mut st, Some("ag1"), "t2", "Grep", json!({}), 2500);
    let a = &st.agents[0];
    assert_eq!(a.spans[0].end_ms, Some(2500));
    assert_eq!(a.now, None);
    assert_eq!(a.log[0].tool, "Grep");
    done(&mut st, None, "tu1", "Agent", json!({"status": "completed"}), 3000);
    let a = &st.agents[0];
    assert_eq!((a.status, a.ended_ms), (AgentStatus::Done, Some(3000)));
    assert_eq!((st.running(), st.agents[0].tool_calls), (0, 1));
}

#[test]
fn nested_agent_has_parent() {
    let mut st = AgentsState::default();
    spawn_call(&mut st, "tu1", json!({}), 1000);
    tool(&mut st, Some("ag1"), "t2", "Read", json!({"file_path": "/a/b.rs"}), 1100);
    // ag1 spawns a child
    let p = json!({"tool_name": "Agent", "tool_use_id": "tu3", "agent_id": "ag1", "agent_type": "Explore",
        "tool_input": {"description": "child", "prompt": "p", "subagent_type": "Plan"}});
    ev(&mut st, "PreToolUse", p, 1200);
    assert_eq!(st.agents.len(), 2);
    let child = &st.agents[1];
    assert_eq!((child.key.as_str(), child.parent.as_deref(), child.status), ("tu3", Some("ag1"), AgentStatus::Queued));
    assert_eq!(st.agents[0].tool_calls, 2, "the spawn is a tool call of ag1");
    assert_eq!(st.main.tool_calls, 1);
    // the child's own call (type Plan) links to the child, not to ag1
    let p = json!({"tool_name": "Bash", "tool_use_id": "t4", "agent_id": "ag2", "agent_type": "Plan", "tool_input": {"command": "ls"}});
    ev(&mut st, "PreToolUse", p, 1300);
    assert_eq!(st.agents[1].id.as_deref(), Some("ag2"));
    assert_eq!(st.agents.len(), 2);
}

#[test]
fn background_agent_runs_until_subagent_stop() {
    let mut st = AgentsState::default();
    spawn_call(&mut st, "tu1", json!({"run_in_background": true}), 1000);
    assert!(st.agents[0].background);
    done(&mut st, None, "tu1", "Agent", json!({"isAsync": true, "status": "async_launched", "agentId": "ag9"}), 1100);
    let a = &st.agents[0];
    assert_eq!((a.status, a.id.as_deref(), a.ended_ms), (AgentStatus::Running, Some("ag9"), None));
    // a Stop that lists it as running keeps it running
    let tasks = json!([{"id": "ag9", "type": "subagent", "status": "running", "agent_type": "Explore", "description": "scan repo"}]);
    ev(&mut st, "Stop", json!({"background_tasks": tasks}), 1200);
    assert_eq!(st.agents[0].status, AgentStatus::Running);
    assert_eq!(st.main.status, AgentStatus::Done);
    assert_eq!(st.running(), 1);
    ev(&mut st, "SubagentStop", json!({"agent_id": "ag9", "agent_transcript_path": "/x/agent-ag9.jsonl"}), 5000);
    let a = &st.agents[0];
    assert_eq!((a.status, a.ended_ms, a.stopped), (AgentStatus::Done, Some(5000), true));
    assert_eq!(a.agent_transcript.as_deref(), Some("/x/agent-ag9.jsonl"));
    assert_eq!(st.running(), 0);
}

#[test]
fn background_tasks_link_an_unknown_id_by_description() {
    let mut st = AgentsState::default();
    spawn_call(&mut st, "tu1", json!({"run_in_background": true}), 1000);
    let tasks = json!([{"id": "ag7", "type": "subagent", "status": "running", "agent_type": "Explore", "description": "scan repo"},
        {"id": "sh1", "type": "shell", "status": "running"}]);
    ev(&mut st, "Stop", json!({"background_tasks": tasks}), 1200);
    let a = &st.agents[0];
    assert_eq!((a.id.as_deref(), a.status), (Some("ag7"), AgentStatus::Running));
    assert_eq!(st.agents.len(), 1);
}

#[test]
fn async_flag_in_response_marks_background_and_failure_fails() {
    let mut st = AgentsState::default();
    spawn_call(&mut st, "tu1", json!({}), 1);
    done(&mut st, None, "tu1", "Agent", json!({"isAsync": true}), 2);
    assert_eq!((st.agents[0].background, st.agents[0].status), (true, AgentStatus::Running));
    spawn_call(&mut st, "tu2", json!({}), 3);
    done(&mut st, None, "tu2", "Agent", json!({"is_error": true, "error": "boom\nmore"}), 4);
    assert_eq!(st.agents[1].status, AgentStatus::Failed);
    assert_eq!(st.main.log.back().unwrap().result.as_deref(), Some("boom"));
}

#[test]
fn bash_results_and_errors() {
    let mut st = AgentsState::default();
    let cases = [
        (json!({"stdout": "\n\nhello world\nsecond", "stderr": ""}), false, "hello world"),
        (json!({"stdout": "", "stderr": "warn: x"}), false, "warn: x"),
        (json!({"stdout": "out", "exitCode": 2}), true, "exit 2"),
        (json!({"stdout": "out", "exit_code": 0}), false, "exit 0"),
        (json!({"interrupted": true, "stdout": "x"}), false, "interrupted"),
        (json!({"is_error": true, "error": "denied\nby rule"}), true, "denied"),
        (json!({"is_error": true}), true, "error"),
    ];
    for (i, (resp, failed, want)) in cases.iter().enumerate() {
        let id = format!("b{i}");
        tool(&mut st, None, &id, "Bash", json!({"command": "x"}), i as i64 * 10);
        done(&mut st, None, &id, "Bash", resp.clone(), i as i64 * 10 + 5);
        let l = st.main.log.back().unwrap();
        assert_eq!((l.failed, l.result.as_deref()), (*failed, Some(*want)), "case {i}");
    }
    // a tool without a result line
    tool(&mut st, None, "r", "Read", json!({"file_path": "f"}), 100);
    done(&mut st, None, "r", "Read", json!({"type": "text"}), 101);
    assert_eq!(st.main.log.back().unwrap().result, None);
    assert_eq!(st.main.tool_calls, 8);
}

#[test]
fn post_tool_use_failure_marks_the_line() {
    let mut st = AgentsState::default();
    tool(&mut st, None, "t1", "Edit", json!({"file_path": "a.rs"}), 1);
    ev(&mut st, "PostToolUseFailure", json!({"tool_name": "Edit", "tool_use_id": "t1", "error": "no match\nx"}), 2);
    let l = st.main.log.back().unwrap();
    assert_eq!((l.failed, l.result.as_deref(), l.tool.as_str()), (true, Some("no match"), "Edit"));
}

#[test]
fn log_and_spans_are_capped_and_still_close() {
    let mut st = AgentsState::default();
    for i in 0..2100 {
        let id = format!("t{i}");
        // 10 s apart so nothing merges
        tool(&mut st, None, &id, "Read", json!({"file_path": format!("f{i}.rs")}), i * 10_000);
        if i < 2099 {
            done(&mut st, None, &id, "Read", json!({}), i * 10_000 + 10);
        }
    }
    assert_eq!(st.main.log.len(), MAX_LOG);
    assert_eq!(st.main.spans.len(), MAX_SPANS);
    assert_eq!(st.main.tool_calls, 2100);
    assert_eq!(st.main.log.front().unwrap().arg, "f1900.rs");
    // the last call is still open, then closes on the right span and line
    assert_eq!(st.main.spans.last().unwrap().end_ms, None);
    assert!(st.main.now.is_some());
    done(&mut st, None, "t2099", "Bash", json!({"stdout": "ok"}), 20_990_500);
    assert_eq!(st.main.spans.last().unwrap().end_ms, Some(20_990_500));
    assert_eq!(st.main.log.back().unwrap().result.as_deref(), Some("ok"));
    assert_eq!(st.main.now, None);
}

#[test]
fn tiny_adjacent_spans_merge() {
    let mut st = AgentsState::default();
    tool(&mut st, None, "a", "Read", json!({}), 1000);
    done(&mut st, None, "a", "Read", json!({}), 1200);
    tool(&mut st, None, "b", "Grep", json!({}), 1250);
    done(&mut st, None, "b", "Grep", json!({}), 1400);
    tool(&mut st, None, "c", "Bash", json!({}), 1450);
    done(&mut st, None, "c", "Bash", json!({}), 1600);
    tool(&mut st, None, "d", "Read", json!({}), 5000);
    done(&mut st, None, "d", "Read", json!({}), 5100);
    let s = &st.main.spans;
    assert_eq!(s.len(), 3, "{s:?}");
    assert_eq!((s[0].start_ms, s[0].end_ms), (1000, Some(1400)));
    assert_eq!((s[1].cat, s[2].cat), (ToolCat::Shell, ToolCat::Read));
    assert_eq!(st.main.log.len(), 4, "log lines are never merged");
}

#[test]
fn agents_are_bounded_and_drop_the_oldest_finished() {
    let mut st = AgentsState::default();
    for i in 0..60 {
        spawn_call(&mut st, &format!("tu{i}"), json!({}), i);
        if i != 5 {
            done(&mut st, None, &format!("tu{i}"), "Agent", json!({}), i + 1);
        }
    }
    assert_eq!(st.agents.len(), MAX_AGENTS);
    assert!(st.agents.iter().any(|a| a.key == "tu5"), "the unfinished one is kept");
    assert!(st.agents.iter().all(|a| a.key != "tu0"));
}

#[test]
fn main_lane_follows_prompt_and_stop() {
    let mut st = AgentsState::default();
    assert_eq!((st.main.key.as_str(), st.main.name.as_str(), st.main.status), ("main", "main", AgentStatus::Queued));
    ev(&mut st, "UserPromptSubmit", json!({}), 500);
    assert_eq!((st.main.started_ms, st.main.status), (Some(500), AgentStatus::Running));
    tool(&mut st, None, "t", "Bash", json!({"command": "sleep 9"}), 600);
    ev(&mut st, "Stop", json!({}), 900);
    assert_eq!((st.main.status, st.main.ended_ms, st.main.started_ms), (AgentStatus::Done, Some(900), Some(500)));
    assert_eq!(st.main.spans[0].end_ms, Some(900), "open spans close at Stop");
    ev(&mut st, "UserPromptSubmit", json!({}), 1000);
    assert_eq!((st.main.status, st.main.ended_ms), (AgentStatus::Running, None));
}

#[test]
fn todos_go_to_the_lane_that_wrote_them() {
    let mut st = AgentsState::default();
    spawn_call(&mut st, "tu1", json!({}), 1);
    tool(&mut st, Some("ag1"), "t", "TodoWrite", json!({}), 2);
    let p = json!({"tool_name": "TodoWrite", "tool_use_id": "t", "agent_id": "ag1",
        "tool_input": {"todos": [{"content": "a", "status": "completed"}, {"content": "b", "status": "pending"}]}});
    ev(&mut st, "PostToolUse", p, 3);
    assert_eq!(st.agents[0].todos.as_ref().map(Vec::len), Some(2));
    assert_eq!(st.main.todos, None);
}

#[test]
fn meta_links_ids_sets_model_and_finishes() {
    let mut st = AgentsState::default();
    spawn_call(&mut st, "tu1", json!({"model": ""}), 1000);
    assert_eq!(st.agents[0].model, None);
    let meta = json!({"toolUseId": "tu1", "agentType": "Explore", "description": "other", "model": "sonnet",
        "requestShape": "background", "finished": false});
    apply_meta(&mut st, "ag1", &meta, Some(2000));
    let a = &st.agents[0];
    assert_eq!((a.id.as_deref(), a.model.as_deref(), a.background, a.status), (Some("ag1"), Some("sonnet"), true, AgentStatus::Running));
    assert_eq!(a.name, "scan repo", "the hook's description wins");
    // the Agent call returns right away for a background agent
    done(&mut st, None, "tu1", "Agent", json!({}), 1500);
    assert_eq!(st.agents[0].status, AgentStatus::Running, "background stays running");
    apply_meta(&mut st, "ag1", &json!({"toolUseId": "tu1", "finished": true}), Some(9000));
    let a = &st.agents[0];
    assert_eq!((a.status, a.ended_ms), (AgentStatus::Done, Some(9000)));
    // an agent we never saw spawn
    apply_meta(&mut st, "ag2", &json!({"toolUseId": "tuX", "agentType": "Plan", "description": "late"}), Some(3000));
    let b = &st.agents[1];
    assert_eq!((b.key.as_str(), b.id.as_deref(), b.name.as_str(), b.status), ("tuX", Some("ag2"), "late", AgentStatus::Running));
    assert_eq!(st.agents.len(), 2);
    apply_meta(&mut st, "ag3", &json!("garbage"), None);
    assert_eq!(st.agents.len(), 3, "garbage must not panic");
}

#[test]
fn agent_lines_add_tokens_once_and_set_model() {
    let mut st = AgentsState::default();
    spawn_call(&mut st, "tu1", json!({"model": ""}), 1000);
    apply_meta(&mut st, "ag1", &json!({"toolUseId": "tu1"}), None);
    let line = |id: &str, model: &str, i: u64, c: u64, r: u64, o: u64| {
        json!({"type": "assistant", "timestamp": "2026-12-03T19:14:10Z", "message": {"id": id, "model": model,
            "usage": {"input_tokens": i, "cache_creation_input_tokens": c, "cache_read_input_tokens": r, "output_tokens": o}}})
    };
    let l = line("m1", "claude-haiku-5-5", 2, 100, 5000, 50);
    apply_agent_line(&mut st, "ag1", &l);
    apply_agent_line(&mut st, "ag1", &l);
    apply_agent_line(&mut st, "ag1", &line("m2", "<synthetic>", 1, 1, 9, 1));
    apply_agent_line(&mut st, "ag1", &json!({"type": "user", "message": {"content": "x"}}));
    apply_agent_line(&mut st, "ag1", &json!(null));
    apply_agent_line(&mut st, "nope", &l);
    let a = &st.agents[0];
    assert_eq!(a.tokens, 152 + 3, "input + cache_creation + output, no cache reads");
    assert_eq!(a.model.as_deref(), Some("haiku 5.5"));
    assert_eq!(a.started_ms, Some(1000), "the hook time stays");
    assert_eq!(st.tokens(), 155);
}

#[test]
fn garbage_payloads_do_not_panic() {
    let mut st = AgentsState::default();
    for ev_name in ["PreToolUse", "PostToolUse", "PostToolUseFailure", "SubagentStop", "Stop"] {
        for p in [json!(null), json!({}), json!({"tool_name": 3, "tool_input": "x", "agent_id": 5}), json!({"background_tasks": 4})] {
            on_event(&mut st, ev_name, &p, 1);
        }
    }
    assert!(st.agents.is_empty());
}
