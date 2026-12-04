//! Agent reducers: hook events, `*.meta.json` files and subagent transcript lines.
//! Everything is read defensively; unknown shapes are ignored.

use serde_json::Value;

use super::{
    Agent, AgentStatus, AgentsState, LogLine, MAX_AGENTS, MAX_LOG, MAX_SPANS, OpenCall, SEEN_MSGS,
    Span, model_label, short_arg, tool_cat, trim60,
};
use crate::ingest::events::todos;
use crate::ingest::transcript::ts_ms;

/// Open calls remembered per agent (parallel tool calls are few).
const MAX_OPEN: usize = 64;
/// Adjacent same-category spans closer than this are merged.
const MERGE_GAP_MS: i64 = 100;

#[derive(Clone, Copy)]
enum Lane {
    Main,
    Sub(usize),
}

fn str_of<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

fn lane_mut(st: &mut AgentsState, lane: Lane) -> &mut Agent {
    match lane {
        Lane::Main => &mut st.main,
        Lane::Sub(i) => &mut st.agents[i],
    }
}

fn find_by_id(st: &AgentsState, id: &str) -> Option<usize> {
    st.agents.iter().position(|a| a.id.as_deref() == Some(id))
}

/// Add an agent, dropping the oldest finished ones beyond the cap. Returns its index.
fn push_agent(st: &mut AgentsState, agent: Agent) -> usize {
    while st.agents.len() >= MAX_AGENTS {
        let done = |a: &Agent| matches!(a.status, AgentStatus::Done | AgentStatus::Failed);
        match st.agents.iter().position(done) {
            Some(i) => {
                st.agents.remove(i);
            }
            None => break,
        }
    }
    st.agents.push(agent);
    st.agents.len() - 1
}

/// The lane a tool call belongs to: the agent with that `agent_id`, main when absent.
/// An unknown id is matched to the oldest agent without an id and with the same type
/// (a spawned agent we could not link yet), else it gets a card of its own.
fn resolve_lane(st: &mut AgentsState, p: &Value, ts: i64) -> Lane {
    let Some(aid) = str_of(p, "agent_id") else { return Lane::Main };
    if let Some(i) = find_by_id(st, aid) {
        return Lane::Sub(i);
    }
    let ty = str_of(p, "agent_type").unwrap_or("");
    let waiting = |a: &Agent| {
        a.id.is_none() && matches!(a.status, AgentStatus::Queued | AgentStatus::Running)
    };
    let i = st.agents.iter().position(|a| waiting(a) && (ty.is_empty() || a.agent_type == ty));
    if let Some(i) = i {
        st.agents[i].id = Some(aid.to_owned());
        return Lane::Sub(i);
    }
    let agent = Agent {
        key: aid.to_owned(),
        id: Some(aid.to_owned()),
        name: if ty.is_empty() { aid.to_owned() } else { ty.to_owned() },
        agent_type: ty.to_owned(),
        status: AgentStatus::Running,
        started_ms: Some(ts),
        ..Agent::default()
    };
    Lane::Sub(push_agent(st, agent))
}

/// Close every open call at `ts` (the agent finished) and clear the current action.
fn close_open(a: &mut Agent, ts: i64) {
    for c in std::mem::take(&mut a.open) {
        if let Some(s) = c.span_idx.and_then(|i| a.spans.get_mut(i)) {
            s.end_ms.get_or_insert(ts);
        }
    }
    a.now = None;
}

fn begin_call(a: &mut Agent, tool: &str, input: &Value, call_id: &str, ts: i64) {
    if !call_id.is_empty() && a.open.iter().any(|c| c.call_id == call_id) {
        return; // the same hook line twice
    }
    let sub = a.key != "main";
    match a.status {
        AgentStatus::Queued => a.status = AgentStatus::Running,
        AgentStatus::Done | AgentStatus::Failed if sub => {
            a.status = AgentStatus::Running; // continued with a new message
            a.ended_ms = None;
        }
        _ => {}
    }
    a.tool_calls += 1;
    let arg = short_arg(tool, input);
    let label = if arg.is_empty() { tool.to_owned() } else { format!("{tool} {arg}") };
    a.now = Some(label.clone());
    if a.log.len() >= MAX_LOG {
        a.log.pop_front();
        a.log_dropped += 1;
    }
    a.log.push_back(LogLine { ts_ms: ts, tool: tool.to_owned(), arg, result: None, failed: false });
    let log_seq = a.log_dropped + a.log.len() as u64 - 1;
    if a.spans.len() >= MAX_SPANS {
        a.spans.remove(0);
        for c in &mut a.open {
            c.span_idx = c.span_idx.and_then(|i| i.checked_sub(1));
        }
    }
    a.spans.push(Span { start_ms: ts, end_ms: None, cat: tool_cat(tool) });
    if a.open.len() >= MAX_OPEN {
        a.open.remove(0);
    }
    a.open.push(OpenCall { call_id: call_id.to_owned(), log_seq, span_idx: Some(a.spans.len() - 1), label });
}

/// Close the open call `call_id` (the last open one when empty). False when not found.
fn end_call(a: &mut Agent, call_id: &str, ts: i64, failed: bool, result: Option<String>) -> bool {
    let pos = if call_id.is_empty() {
        a.open.len().checked_sub(1)
    } else {
        a.open.iter().position(|c| c.call_id == call_id)
    };
    let Some(pos) = pos else { return false };
    let c = a.open.remove(pos);
    if let Some(i) = c.span_idx.filter(|i| *i < a.spans.len()) {
        a.spans[i].end_ms = Some(ts);
        // Fold a tiny gap after a same-category span into it (only the newest span moves).
        if i > 0 && i + 1 == a.spans.len() {
            let (prev_end, prev_cat) = (a.spans[i - 1].end_ms, a.spans[i - 1].cat);
            if prev_end.is_some_and(|e| a.spans[i].start_ms - e <= MERGE_GAP_MS) && prev_cat == a.spans[i].cat {
                a.spans.pop();
                a.spans[i - 1].end_ms = Some(ts);
            }
        }
    }
    if let Some(l) = c.log_seq.checked_sub(a.log_dropped).and_then(|i| a.log.get_mut(i as usize)) {
        l.result = result;
        l.failed = failed;
    }
    a.now = a.open.last().map(|c| c.label.clone());
    true
}

fn first_text(v: &Value, key: &str) -> Option<String> {
    let s = v.get(key)?.as_str()?;
    let line = trim60(s);
    (!line.is_empty()).then_some(line)
}

/// (failed, result line) of a tool response.
fn classify(tool: &str, resp: &Value) -> (bool, Option<String>) {
    let error = resp.get("error").filter(|e| !e.is_null() && e.as_str() != Some(""));
    if resp.get("is_error").and_then(Value::as_bool) == Some(true) || error.is_some() {
        let msg = error
            .and_then(Value::as_str)
            .map(trim60)
            .or_else(|| first_text(resp, "stderr"))
            .or_else(|| first_text(resp, "message"));
        return (true, Some(msg.filter(|m| !m.is_empty()).unwrap_or_else(|| "error".into())));
    }
    if matches!(tool, "Bash" | "PowerShell") {
        if resp.get("interrupted").and_then(Value::as_bool) == Some(true) {
            return (false, Some("interrupted".into()));
        }
        let code = ["exitCode", "exit_code", "returncode"].iter().find_map(|k| resp.get(*k)?.as_i64());
        if let Some(n) = code {
            return (n != 0, Some(format!("exit {n}")));
        }
        return (false, first_text(resp, "stdout").or_else(|| first_text(resp, "stderr")));
    }
    (false, None)
}

fn spawn(st: &mut AgentsState, p: &Value, ts: i64) {
    let Some(key) = str_of(p, "tool_use_id") else { return };
    if st.agents.iter().any(|a| a.key == key) {
        return;
    }
    let input = p.get("tool_input").unwrap_or(&Value::Null);
    let agent = Agent {
        key: key.to_owned(),
        name: str_of(input, "description").unwrap_or("agent").to_owned(),
        agent_type: str_of(input, "subagent_type").unwrap_or("").to_owned(),
        model: str_of(input, "model").map(model_label),
        task: str_of(input, "prompt").unwrap_or("").to_owned(),
        parent: str_of(p, "agent_id").map(str::to_owned),
        background: input.get("run_in_background").and_then(Value::as_bool) == Some(true),
        started_ms: Some(ts),
        ..Agent::default()
    };
    push_agent(st, agent);
}

fn pre(st: &mut AgentsState, p: &Value, ts: i64) {
    let tool = str_of(p, "tool_name").unwrap_or("");
    let input = p.get("tool_input").unwrap_or(&Value::Null);
    let lane = resolve_lane(st, p, ts);
    begin_call(lane_mut(st, lane), tool, input, str_of(p, "tool_use_id").unwrap_or(""), ts);
    if tool == "Agent" {
        spawn(st, p, ts); // after the lane is resolved, so the new card is never matched as it
    }
}

/// An `Agent` tool call returned: a foreground agent is done, a background one keeps running.
fn agent_returned(st: &mut AgentsState, key: &str, resp: &Value, failed: bool, ts: i64) {
    let Some(a) = st.agents.iter_mut().find(|a| a.key == key) else { return };
    if a.id.is_none()
        && let Some(id) = str_of(resp, "agentId").filter(|id| !id.starts_with('<'))
    {
        a.id = Some(id.to_owned());
    }
    if resp.get("isAsync").and_then(Value::as_bool) == Some(true) {
        a.background = true;
    }
    if failed {
        a.status = AgentStatus::Failed;
    } else if a.background && !a.stopped {
        if a.status == AgentStatus::Queued {
            a.status = AgentStatus::Running;
        }
        return;
    } else {
        a.status = AgentStatus::Done;
    }
    a.ended_ms = Some(ts);
    close_open(a, ts);
}

fn post(st: &mut AgentsState, p: &Value, ts: i64, hook_failed: bool) {
    let tool = str_of(p, "tool_name").unwrap_or("");
    let call_id = str_of(p, "tool_use_id").unwrap_or("");
    let resp = p.get("tool_response").unwrap_or(&Value::Null);
    let (mut failed, mut result) = classify(tool, resp);
    if hook_failed {
        failed = true;
        result = first_text(p, "error").or(result).or_else(|| Some("error".into()));
    }
    let lane = match str_of(p, "agent_id").and_then(|id| find_by_id(st, id)) {
        Some(i) => Lane::Sub(i),
        None => Lane::Main,
    };
    if !end_call(lane_mut(st, lane), call_id, ts, failed, result.clone()) && !call_id.is_empty() {
        let found = std::iter::once(&mut st.main).chain(st.agents.iter_mut());
        for a in found {
            if end_call(a, call_id, ts, failed, result.clone()) {
                break;
            }
        }
    }
    if tool == "TodoWrite"
        && let Some(list) = p.pointer("/tool_input/todos").and_then(Value::as_array)
    {
        lane_mut(st, lane).todos = Some(todos(list));
    }
    if tool == "Agent" {
        agent_returned(st, call_id, resp, failed, ts);
    }
}

/// `background_tasks[]` of `Stop` / `SubagentStop`: link ids, keep running agents Running.
fn background_tasks(st: &mut AgentsState, p: &Value) {
    let Some(list) = p.get("background_tasks").and_then(Value::as_array) else { return };
    for t in list.iter().filter(|t| str_of(t, "type") == Some("subagent")) {
        let Some(id) = str_of(t, "id") else { continue };
        let idx = find_by_id(st, id).or_else(|| {
            let (desc, ty) = (str_of(t, "description")?, str_of(t, "agent_type").unwrap_or(""));
            st.agents.iter().position(|a| {
                a.id.is_none() && a.name == desc && (ty.is_empty() || a.agent_type == ty)
            })
        });
        let Some(a) = idx.map(|i| &mut st.agents[i]) else { continue };
        a.id.get_or_insert_with(|| id.to_owned());
        if str_of(t, "status") == Some("running") && a.status == AgentStatus::Queued {
            a.status = AgentStatus::Running;
        }
    }
}

fn subagent_stop(st: &mut AgentsState, p: &Value, ts: i64) {
    if let Some(i) = str_of(p, "agent_id").and_then(|id| find_by_id(st, id)) {
        let a = &mut st.agents[i];
        a.stopped = true;
        a.agent_transcript = str_of(p, "agent_transcript_path").map(str::to_owned);
        if a.status != AgentStatus::Failed {
            a.status = AgentStatus::Done;
        }
        a.ended_ms.get_or_insert(ts);
        close_open(a, ts);
    }
    background_tasks(st, p);
}

/// Apply one hook event to the agents state (called by `events::apply_event`).
pub fn on_event(st: &mut AgentsState, event: &str, p: &Value, ts: i64) {
    st.main.started_ms.get_or_insert(ts);
    match event {
        "UserPromptSubmit" => {
            st.main.status = AgentStatus::Running;
            st.main.ended_ms = None;
        }
        "Stop" => {
            st.main.status = AgentStatus::Done;
            st.main.ended_ms = Some(ts);
            close_open(&mut st.main, ts);
            background_tasks(st, p);
        }
        "SubagentStop" => subagent_stop(st, p, ts),
        "PreToolUse" => pre(st, p, ts),
        "PostToolUse" => post(st, p, ts, false),
        "PostToolUseFailure" => post(st, p, ts, true),
        _ => {}
    }
}

/// Best guess of when an agent last did something.
fn last_activity(a: &Agent) -> Option<i64> {
    let span = a.spans.iter().filter_map(|s| s.end_ms.or(Some(s.start_ms))).max();
    span.max(a.log.back().map(|l| l.ts_ms)).or(a.started_ms)
}

/// Apply a `agent-<id>.meta.json` file. `mtime_ms` is the file's modified time.
/// An agent we never saw spawn (missed hook) gets a card built from the file.
pub fn apply_meta(st: &mut AgentsState, id: &str, meta: &Value, mtime_ms: Option<i64>) {
    let key = str_of(meta, "toolUseId");
    let idx = find_by_id(st, id)
        .or_else(|| key.and_then(|k| st.agents.iter().position(|a| a.key == k)))
        .unwrap_or_else(|| {
            let agent = Agent { key: key.unwrap_or(id).to_owned(), started_ms: mtime_ms, ..Agent::default() };
            push_agent(st, agent)
        });
    let a = &mut st.agents[idx];
    a.id.get_or_insert_with(|| id.to_owned());
    if a.name.is_empty()
        && let Some(d) = str_of(meta, "description")
    {
        a.name = d.to_owned();
    }
    if a.agent_type.is_empty() {
        a.agent_type = str_of(meta, "agentType").unwrap_or("").to_owned();
    }
    if a.model.is_none() {
        a.model = str_of(meta, "model").map(model_label);
    }
    if str_of(meta, "requestShape") == Some("background") {
        a.background = true;
    }
    if a.status == AgentStatus::Queued {
        a.status = AgentStatus::Running;
    }
    let finished = meta.get("finished").and_then(Value::as_bool) == Some(true);
    if finished && a.status != AgentStatus::Failed {
        a.status = AgentStatus::Done;
        let end = a.ended_ms.or(mtime_ms).or_else(|| last_activity(a));
        a.ended_ms = end;
        close_open(a, end.unwrap_or(0));
    } else if !finished && a.background && !a.stopped && a.status == AgentStatus::Done {
        a.status = AgentStatus::Running; // the Agent call returned early, the agent did not
        a.ended_ms = None;
    }
}

/// Apply one line of `agent-<id>.jsonl`: tokens (once per message id) and the model.
pub fn apply_agent_line(st: &mut AgentsState, id: &str, v: &Value) {
    let Some(i) = find_by_id(st, id) else { return };
    let a = &mut st.agents[i];
    if a.started_ms.is_none() {
        a.started_ms = ts_ms(v);
    }
    if v.get("type").and_then(Value::as_str) != Some("assistant") {
        return;
    }
    let Some(msg) = v.get("message") else { return };
    if a.model.is_none()
        && let Some(m) = str_of(msg, "model").filter(|m| !m.starts_with('<'))
    {
        a.model = Some(model_label(m));
    }
    let Some(usage) = msg.get("usage").filter(|u| u.is_object()) else { return };
    if let Some(mid) = str_of(msg, "id") {
        if a.seen_msgs.iter().any(|s| s == mid) {
            return;
        }
        a.seen_msgs.push_back(mid.to_owned());
        if a.seen_msgs.len() > SEEN_MSGS {
            a.seen_msgs.pop_front();
        }
    }
    let n = |k: &str| usage.get(k).and_then(Value::as_u64).unwrap_or(0);
    a.tokens += n("input_tokens") + n("cache_creation_input_tokens") + n("output_tokens");
}

#[cfg(test)]
mod tests;
