//! Agent tracking: one `Agent` per subagent (keyed by the `Agent` tool_use_id) plus a
//! `main` lane for the orchestrator. Reducers live in `agents/reduce.rs`, the file
//! watching for `subagents/` in `agents/watch.rs`.

use std::collections::VecDeque;

use serde_json::Value;

use super::state::Todo;

pub mod reduce;
pub mod watch;

pub use reduce::{apply_agent_line, apply_meta, on_event};

/// Log lines kept per agent.
pub const MAX_LOG: usize = 200;
/// Timeline spans kept per agent.
pub const MAX_SPANS: usize = 2000;
/// Agents kept; beyond this the oldest finished ones are dropped.
pub const MAX_AGENTS: usize = 50;
/// Message ids remembered per agent to dedupe transcript lines.
pub const SEEN_MSGS: usize = 64;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum AgentStatus {
    #[default]
    Queued,
    Running,
    Done,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ToolCat {
    Read,
    Edit,
    Shell,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub start_ms: i64,
    pub end_ms: Option<i64>,
    pub cat: ToolCat,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LogLine {
    pub ts_ms: i64,
    pub tool: String,
    pub arg: String,
    pub result: Option<String>,
    pub failed: bool,
}

/// A tool call that has started and not finished (bookkeeping, not drawn).
#[derive(Clone, Debug, PartialEq)]
pub struct OpenCall {
    pub call_id: String,
    /// Absolute index of its log line (`log_dropped` + position).
    pub log_seq: u64,
    pub span_idx: Option<usize>,
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Agent {
    /// Agent tool_use_id; "main" for the main lane.
    pub key: String,
    /// agent_id once known.
    pub id: Option<String>,
    /// `tool_input.description` ("main" for main).
    pub name: String,
    pub agent_type: String,
    /// Label like "haiku 5.5".
    pub model: Option<String>,
    /// `tool_input.prompt`.
    pub task: String,
    /// agent_id of the agent that spawned it; None = main.
    pub parent: Option<String>,
    pub background: bool,
    pub status: AgentStatus,
    pub started_ms: Option<i64>,
    pub ended_ms: Option<i64>,
    pub tool_calls: u32,
    /// Current action, e.g. `Grep "deadline" server/`.
    pub now: Option<String>,
    /// Input + cache creation + output tokens from its transcript.
    pub tokens: u64,
    pub log: VecDeque<LogLine>,
    pub spans: Vec<Span>,
    pub todos: Option<Vec<Todo>>,
    pub agent_transcript: Option<String>,
    /// A `SubagentStop` was seen (a background agent is only Done after this or meta `finished`).
    pub stopped: bool,
    pub seen_msgs: VecDeque<String>,
    pub open: Vec<OpenCall>,
    /// Log lines dropped from the front so far.
    pub log_dropped: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AgentsState {
    pub main: Agent,
    pub agents: Vec<Agent>,
}

impl Default for AgentsState {
    fn default() -> Self {
        AgentsState {
            main: Agent { key: "main".into(), name: "main".into(), ..Agent::default() },
            agents: Vec::new(),
        }
    }
}

impl AgentsState {
    /// Subagents currently running.
    pub fn running(&self) -> usize {
        self.agents.iter().filter(|a| a.status == AgentStatus::Running).count()
    }

    /// Tokens of all subagents (the main lane is not included).
    pub fn tokens(&self) -> u64 {
        self.agents.iter().map(|a| a.tokens).sum()
    }

    /// Earliest start of any lane (the timeline's x origin).
    pub fn first_start(&self) -> Option<i64> {
        std::iter::once(&self.main).chain(&self.agents).filter_map(|a| a.started_ms).min()
    }
}

/// Timeline / log category of a tool.
pub fn tool_cat(tool: &str) -> ToolCat {
    match tool {
        "Read" | "Grep" | "Glob" | "WebFetch" | "WebSearch" | "ToolSearch" | "LS" => ToolCat::Read,
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => ToolCat::Edit,
        "Bash" | "PowerShell" | "TaskStop" | "BashOutput" | "KillShell" => ToolCat::Shell,
        _ => ToolCat::Other,
    }
}

fn text<'a>(input: &'a Value, key: &str) -> Option<&'a str> {
    input.get(key).and_then(Value::as_str).filter(|s| !s.trim().is_empty())
}

fn last_part(path: &str) -> &str {
    path.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(path)
}

fn first_line(s: &str) -> &str {
    s.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("")
}

/// Cut to 60 chars (one line).
pub fn trim60(s: &str) -> String {
    first_line(s).chars().take(60).collect()
}

/// The short argument shown next to a tool name.
pub fn short_arg(tool: &str, input: &Value) -> String {
    let arg = match tool {
        "Read" | "Edit" | "Write" | "MultiEdit" => {
            text(input, "file_path").map(|p| last_part(p).to_owned())
        }
        "NotebookEdit" => text(input, "notebook_path").map(|p| last_part(p).to_owned()),
        "Grep" => text(input, "pattern").map(|p| match text(input, "path") {
            Some(path) => format!("\"{}\" {path}", first_line(p)),
            None => format!("\"{}\"", first_line(p)),
        }),
        "Glob" => text(input, "pattern").map(str::to_owned),
        "Bash" | "PowerShell" => text(input, "command").map(str::to_owned),
        "Agent" => text(input, "description").map(str::to_owned),
        _ => None,
    };
    let arg = arg.or_else(|| {
        let map = input.as_object()?;
        let strs = || map.values().filter_map(Value::as_str).filter(|s| !s.trim().is_empty());
        strs().find(|s| s.chars().count() <= 60).or_else(|| strs().next()).map(str::to_owned)
    });
    trim60(&arg.unwrap_or_default())
}

/// `claude-haiku-5-5` to `haiku 5.5`; `claude-opus-5-5[1m]` to `opus 5.5`; `haiku` stays `haiku`.
pub fn model_label(s: &str) -> String {
    let lower = s.trim().to_lowercase();
    let base = lower.split('[').next().unwrap_or("").trim_start_matches("claude-").to_owned();
    let (mut family, mut nums) = (String::new(), Vec::new());
    for tok in base.split(['-', ' ']).filter(|t| !t.is_empty()) {
        if tok.chars().all(|c| c.is_ascii_digit() || c == '.') {
            // Version parts are short; an 8-digit tail is a date.
            nums.extend(tok.split('.').filter(|n| !n.is_empty() && n.len() <= 2).map(str::to_owned));
        } else if family.is_empty() {
            family = tok.to_owned();
        }
    }
    if family.is_empty() {
        return base;
    }
    nums.truncate(2);
    if nums.is_empty() { family } else { format!("{family} {}", nums.join(".")) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tool_categories() {
        for t in ["Read", "Grep", "Glob", "WebFetch", "WebSearch", "ToolSearch", "LS"] {
            assert_eq!(tool_cat(t), ToolCat::Read, "{t}");
        }
        for t in ["Edit", "Write", "MultiEdit", "NotebookEdit"] {
            assert_eq!(tool_cat(t), ToolCat::Edit, "{t}");
        }
        for t in ["Bash", "PowerShell", "TaskStop", "BashOutput", "KillShell"] {
            assert_eq!(tool_cat(t), ToolCat::Shell, "{t}");
        }
        assert_eq!(tool_cat("Agent"), ToolCat::Other);
        assert_eq!(tool_cat("mcp__x__y"), ToolCat::Other);
    }

    #[test]
    fn short_args() {
        assert_eq!(short_arg("Read", &json!({"file_path": "C:\\a\\b\\notes.txt"})), "notes.txt");
        assert_eq!(short_arg("Edit", &json!({"file_path": "/a/b/main.rs", "old_string": "x"})), "main.rs");
        assert_eq!(short_arg("Grep", &json!({"pattern": "deadline", "path": "server/"})), "\"deadline\" server/");
        assert_eq!(short_arg("Grep", &json!({"pattern": "foo"})), "\"foo\"");
        assert_eq!(short_arg("Glob", &json!({"pattern": "**/*.rs"})), "**/*.rs");
        assert_eq!(short_arg("Bash", &json!({"command": "\n cargo test\nmore"})), "cargo test");
        assert_eq!(short_arg("Agent", &json!({"description": "Scan repo", "prompt": "long"})), "Scan repo");
        assert_eq!(short_arg("TaskStop", &json!({"task_id": "t1"})), "t1");
        assert_eq!(short_arg("Weird", &json!({"n": 1, "q": "hello"})), "hello");
        assert_eq!(short_arg("Bash", &json!({"command": "x".repeat(100)})).chars().count(), 60);
        assert_eq!(short_arg("Read", &json!(null)), "");
    }

    #[test]
    fn model_labels() {
        assert_eq!(model_label("claude-haiku-5-5"), "haiku 5.5");
        assert_eq!(model_label("claude-opus-5-5[1m]"), "opus 5.5");
        assert_eq!(model_label("haiku"), "haiku");
        assert_eq!(model_label("sonnet"), "sonnet");
        assert_eq!(model_label("claude-3-5-haiku-20241022"), "haiku 3.5");
        assert_eq!(model_label("claude-sonnet-4-20250514"), "sonnet 4");
        assert_eq!(model_label("Opus 5.5"), "opus 5.5");
        assert_eq!(model_label("<synthetic>"), "<synthetic>");
        assert_eq!(model_label(""), "");
    }

    #[test]
    fn aggregates() {
        let mut st = AgentsState::default();
        assert_eq!((st.running(), st.tokens(), st.first_start()), (0, 0, None));
        st.main.started_ms = Some(50);
        st.main.tokens = 999;
        st.agents.push(Agent { status: AgentStatus::Running, tokens: 5, started_ms: Some(80), ..Agent::default() });
        st.agents.push(Agent { status: AgentStatus::Done, tokens: 7, started_ms: Some(60), ..Agent::default() });
        assert_eq!((st.running(), st.tokens(), st.first_start()), (1, 12, Some(50)));
    }
}
