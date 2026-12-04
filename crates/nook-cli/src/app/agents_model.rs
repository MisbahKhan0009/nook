//! Agents tab view model: `AgentsState` (from the session reader) to `AgentsView`, plus the
//! text nook types into Claude's pane to stop or message an agent.

use std::path::PathBuf;

use chrono::{DateTime, Local};

use crate::ingest::SessionState;
use crate::ingest::agents::{Agent, AgentStatus, AgentsState, ToolCat, tool_cat};
use crate::ui::agents::{
    AgentsView, CardStatus, CardView, DetailView, LaneRole, LaneView, LogView, MainView, Progress, SegKind,
};

/// Deepest nesting drawn.
const MAX_DEPTH: u8 = 3;

/// What the user changed on the Agents tab (the selection lives in `App`).
#[derive(Debug, Clone)]
pub struct AgentsUi {
    pub list_mode: bool,
    pub following: bool,
    /// Message box text and whether it has the keyboard.
    pub input: String,
    pub input_focused: bool,
    /// Waiting for `y` / `n` to stop the selected agent.
    pub confirm_stop: bool,
}

impl Default for AgentsUi {
    fn default() -> Self {
        Self { list_mode: false, following: true, input: String::new(), input_focused: false, confirm_stop: false }
    }
}

/// `HH:MM` in local time; `--:--` when the timestamp is out of range.
pub fn hhmm(ms: i64) -> String {
    DateTime::from_timestamp_millis(ms)
        .map_or_else(|| "--:--".into(), |t| t.with_timezone(&Local).format("%H:%M").to_string())
}

/// `m:ss` (minutes are not capped: `75:03`).
pub fn mmss(ms: i64) -> String {
    let s = (ms / 1000).max(0);
    format!("{}:{:02}", s / 60, s % 60)
}

/// Subagent indexes in drawing order: roots in spawn order, each followed by its children.
pub fn display_order(st: &AgentsState) -> Vec<(usize, u8)> {
    fn walk(st: &AgentsState, parent: Option<&str>, depth: u8, out: &mut Vec<(usize, u8)>) {
        for (i, a) in st.agents.iter().enumerate() {
            let is_child = match (&a.parent, parent) {
                (Some(p), Some(want)) => p == want,
                (None, None) => true,
                _ => false,
            };
            if is_child && !out.iter().any(|(j, _)| *j == i) {
                out.push((i, depth.min(MAX_DEPTH)));
                if let Some(id) = a.id.as_deref() {
                    walk(st, Some(id), depth + 1, out);
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(st, None, 0, &mut out);
    // Agents whose parent is unknown still show, at the top level.
    for i in 0..st.agents.len() {
        if !out.iter().any(|(j, _)| *j == i) {
            out.push((i, 0));
        }
    }
    out
}

fn card_status(s: AgentStatus) -> CardStatus {
    match s {
        AgentStatus::Queued => CardStatus::Queued,
        AgentStatus::Running => CardStatus::Running,
        AgentStatus::Done => CardStatus::Done,
        AgentStatus::Failed => CardStatus::Failed,
    }
}

fn seg_kind(c: ToolCat) -> SegKind {
    match c {
        ToolCat::Read | ToolCat::Other => SegKind::Read,
        ToolCat::Edit => SegKind::Edit,
        ToolCat::Shell => SegKind::Shell,
    }
}

/// `general-purpose` to `general`.
fn type_short(t: &str) -> &str {
    t.split('-').next().filter(|s| !s.is_empty()).unwrap_or("agent")
}

fn model_line(a: &Agent) -> String {
    let t = type_short(&a.agent_type);
    match &a.model {
        Some(m) => format!("{m} · {t}"),
        None => t.to_string(),
    }
}

fn progress(a: &Agent, frame: u8) -> Progress {
    if let Some(todos) = a.todos.as_ref().filter(|t| !t.is_empty()) {
        let done = todos.iter().filter(|t| t.status == "completed").count();
        return Progress::Ratio(done as f32 / todos.len() as f32);
    }
    match a.status {
        AgentStatus::Running => Progress::Sweep(frame),
        AgentStatus::Done | AgentStatus::Failed => Progress::Ratio(1.0),
        AgentStatus::Queued => Progress::Ratio(0.0),
    }
}

fn elapsed(a: &Agent, now_ms: i64) -> Option<String> {
    let start = a.started_ms?;
    let end = match a.status {
        AgentStatus::Running | AgentStatus::Queued => now_ms,
        _ => a.ended_ms.unwrap_or(now_ms),
    };
    Some(mmss(end - start))
}

fn now_text(a: &Agent) -> String {
    match (&a.now, a.status) {
        (Some(n), _) => n.clone(),
        (None, AgentStatus::Queued) => "waiting to start".into(),
        (None, AgentStatus::Running) => "thinking".into(),
        (None, AgentStatus::Done) => "finished".into(),
        (None, AgentStatus::Failed) => "failed".into(),
    }
}

fn counts_text(st: &AgentsState) -> String {
    let n = |s: AgentStatus| st.agents.iter().filter(|a| a.status == s).count();
    let mut parts = Vec::new();
    for (count, label) in [
        (n(AgentStatus::Running), "running"),
        (n(AgentStatus::Done), "done"),
        (n(AgentStatus::Queued), "queued"),
        (n(AgentStatus::Failed), "failed"),
    ] {
        if count > 0 {
            parts.push(format!("{count} {label}"));
        }
    }
    if parts.is_empty() { "no agents yet".into() } else { parts.join(" · ") }
}

/// Timeline segments of one lane over `[origin, now]` mapped to 0..=1. Gaps between calls
/// (and after the last one while `running`) are thinking time.
fn lane_segs(a: &Agent, origin: i64, now_ms: i64, running: bool) -> Vec<(f32, f32, SegKind)> {
    let span = now_ms - origin;
    let Some(start) = a.started_ms.filter(|_| span > 0) else { return Vec::new() };
    let x = |t: i64| ((t - origin) as f32 / span as f32).clamp(0.0, 1.0);
    let mut spans: Vec<(i64, i64, ToolCat)> = a
        .spans
        .iter()
        .map(|s| {
            let end = s.end_ms.unwrap_or(if running { now_ms } else { s.start_ms });
            (s.start_ms, end.max(s.start_ms), s.cat)
        })
        .collect();
    spans.sort_by_key(|s| s.0);
    let (mut out, mut cursor) = (Vec::new(), start);
    let mut push = |from: i64, to: i64, kind: SegKind| {
        let (f, t) = (x(from), x(to));
        if t > f {
            out.push((f, t, kind));
        }
    };
    for (s, e, cat) in spans {
        if s > cursor {
            push(cursor, s, SegKind::Thinking);
        }
        push(s.max(cursor), e, seg_kind(cat));
        cursor = cursor.max(e);
    }
    if running && now_ms > cursor {
        push(cursor, now_ms, SegKind::Thinking);
    }
    out
}

fn axis(origin: Option<i64>, now_ms: i64) -> Vec<String> {
    let Some(o) = origin.filter(|o| *o < now_ms) else { return Vec::new() };
    let step = (now_ms - o) / 3;
    (0..3).map(|i| hhmm(o + step * i)).chain(["now".to_string()]).collect()
}

fn log_view(a: &Agent) -> Vec<LogView> {
    a.log
        .iter()
        .map(|l| LogView {
            time: hhmm(l.ts_ms),
            tool: l.tool.clone(),
            cat: seg_kind(tool_cat(&l.tool)),
            arg: l.arg.clone(),
            result: l.result.clone().map(|r| (r, l.failed)),
        })
        .collect()
}

fn detail(a: &Agent, ui: &AgentsUi, now_ms: i64) -> DetailView {
    DetailView {
        name: a.name.clone(),
        status: card_status(a.status),
        model: a.model.clone().unwrap_or_default(),
        time: elapsed(a, now_ms).unwrap_or_default(),
        tokens: (a.tokens > 0).then_some(a.tokens),
        tool_calls: Some(a.tool_calls),
        task: a.task.clone(),
        log: log_view(a),
        following: ui.following,
        input: ui.input.clone(),
        input_focused: ui.input_focused,
    }
}

pub fn build(st: &AgentsState, sel: usize, now_ms: i64, frame: u8, ui: &AgentsUi) -> AgentsView {
    let order = display_order(st);
    let sel = sel.min(order.len().saturating_sub(1));
    let cards = order
        .iter()
        .enumerate()
        .map(|(n, &(i, depth))| {
            let a = &st.agents[i];
            CardView {
                name: a.name.clone(),
                model_line: model_line(a),
                now: now_text(a),
                status: card_status(a.status),
                progress: progress(a, frame),
                tokens: (a.tokens > 0).then_some(a.tokens),
                elapsed: elapsed(a, now_ms),
                depth,
                selected: n == sel,
            }
        })
        .collect();

    let origin = st.first_start();
    let any_running = st.running() > 0 || st.main.status == AgentStatus::Running;
    let mut lanes = Vec::new();
    if let Some(o) = origin {
        lanes.push(LaneView {
            name: "main".into(),
            color_role: LaneRole::Main,
            segs: lane_segs(&st.main, o, now_ms, any_running),
        });
        for &(i, _) in &order {
            let a = &st.agents[i];
            let role = match a.status {
                AgentStatus::Running => LaneRole::Running,
                AgentStatus::Queued => LaneRole::Queued,
                AgentStatus::Done | AgentStatus::Failed => LaneRole::Done,
            };
            lanes.push(LaneView {
                name: a.name.clone(),
                color_role: role,
                segs: lane_segs(a, o, now_ms, a.status == AgentStatus::Running),
            });
        }
    }

    let main = &st.main;
    let status_text = if st.running() > 0 {
        "orchestrating".to_string()
    } else {
        main.now.clone().unwrap_or_else(|| "idle".into())
    };
    AgentsView {
        main: MainView {
            status_text,
            model: main.model.clone().unwrap_or_else(|| "–".into()),
            elapsed: main.started_ms.map_or_else(|| "–".into(), |s| mmss(now_ms - s)),
        },
        cards,
        counts_text: counts_text(st),
        lanes,
        axis: axis(origin, now_ms),
        detail: order.get(sel).map(|&(i, _)| detail(&st.agents[i], ui, now_ms)),
        list_mode: ui.list_mode,
    }
}

/// The agent under the selection (display order).
pub fn selected(st: &AgentsState, sel: usize) -> Option<&Agent> {
    let order = display_order(st);
    order.get(sel.min(order.len().saturating_sub(1))).map(|&(i, _)| &st.agents[i])
}

/// Typed into Claude's pane (not submitted) to stop a background agent.
pub fn stop_text(id: &str, name: &str) -> String {
    format!("Stop background task {id} ({name}) with TaskStop.")
}

/// Typed into Claude's pane, then submitted, from the message box.
pub fn message_text(id: &str, text: &str) -> String {
    format!("Send this message to agent {id} with SendMessage: {}", text.trim())
}

/// `<session>/subagents/agent-<id>.jsonl`: the hook's path when known, else derived from the
/// main transcript path (`<dir>/<session>.jsonl`).
pub fn transcript_path(session: &SessionState, a: &Agent) -> Option<PathBuf> {
    if let Some(p) = a.agent_transcript.as_deref().filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    let id = a.id.as_deref()?;
    let main = session.transcript_path.as_ref()?;
    Some(main.with_extension("").join("subagents").join(format!("agent-{id}.jsonl")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ingest::agents::{LogLine, Span};
    use crate::ingest::state::Todo;

    fn agent(key: &str, id: &str, parent: Option<&str>, status: AgentStatus) -> Agent {
        Agent {
            key: key.into(),
            id: Some(id.into()),
            name: format!("agent-{key}"),
            agent_type: "general-purpose".into(),
            model: Some("haiku 5.5".into()),
            parent: parent.map(Into::into),
            status,
            started_ms: Some(1_000_000),
            ..Agent::default()
        }
    }

    fn state(agents: Vec<Agent>) -> AgentsState {
        let mut s = AgentsState::default();
        s.main.started_ms = Some(1_000_000);
        s.agents = agents;
        s
    }

    fn span(a: i64, b: Option<i64>, cat: ToolCat) -> Span {
        Span { start_ms: a, end_ms: b, cat }
    }

    #[test]
    fn cards_nest_children_under_their_parent() {
        let st = state(vec![
            agent("a", "A", None, AgentStatus::Running),
            agent("c", "C", None, AgentStatus::Queued),
            agent("b", "B", Some("A"), AgentStatus::Running),
        ]);
        let order = display_order(&st);
        assert_eq!(order, vec![(0, 0), (2, 1), (1, 0)]);
        let v = build(&st, 1, 1_060_000, 3, &AgentsUi::default());
        assert_eq!(v.cards.iter().map(|c| c.depth).collect::<Vec<_>>(), vec![0, 1, 0]);
        assert!(v.cards[1].selected && !v.cards[0].selected);
        // The detail panel follows the selection (display order, so agent B).
        assert_eq!(v.detail.unwrap().name, "agent-b");
    }

    #[test]
    fn progress_prefers_todos_then_status() {
        let mut a = agent("a", "A", None, AgentStatus::Running);
        assert_eq!(progress(&a, 7), Progress::Sweep(7));
        a.todos = Some(vec![
            Todo { content: "x".into(), status: "completed".into() },
            Todo { content: "y".into(), status: "in_progress".into() },
            Todo { content: "z".into(), status: "pending".into() },
            Todo { content: "w".into(), status: "completed".into() },
        ]);
        assert_eq!(progress(&a, 7), Progress::Ratio(0.5));
        a.todos = None;
        a.status = AgentStatus::Done;
        assert_eq!(progress(&a, 0), Progress::Ratio(1.0));
        a.status = AgentStatus::Queued;
        assert_eq!(progress(&a, 0), Progress::Ratio(0.0));
    }

    #[test]
    fn card_text_fields() {
        let mut a = agent("a", "A", None, AgentStatus::Running);
        a.tokens = 12_400;
        a.now = Some("Grep \"deadline\" server/".into());
        let st = state(vec![a]);
        let c = &build(&st, 0, 1_048_000, 0, &AgentsUi::default()).cards[0];
        assert_eq!(c.model_line, "haiku 5.5 · general");
        assert_eq!(c.elapsed.as_deref(), Some("0:48"));
        assert_eq!(c.tokens, Some(12_400));
        assert_eq!(c.now, "Grep \"deadline\" server/");
        assert_eq!(mmss(75 * 60_000 + 3000), "75:03");
    }

    #[test]
    fn counts_and_empty_state() {
        let st = state(vec![
            agent("a", "A", None, AgentStatus::Running),
            agent("b", "B", None, AgentStatus::Done),
            agent("c", "C", None, AgentStatus::Queued),
        ]);
        assert_eq!(counts_text(&st), "1 running · 1 done · 1 queued");
        let v = build(&AgentsState::default(), 0, 5, 0, &AgentsUi::default());
        assert_eq!(v.counts_text, "no agents yet");
        assert!(v.cards.is_empty() && v.detail.is_none() && v.lanes.is_empty() && v.axis.is_empty());
    }

    #[test]
    fn lanes_map_spans_and_fill_thinking_gaps() {
        let mut a = agent("a", "A", None, AgentStatus::Running);
        // Axis 1_000_000..1_100_000 (100 s). Read 10..20 s, edit 40..50 s, open shell from 80 s.
        a.spans = vec![
            span(1_040_000, Some(1_050_000), ToolCat::Edit),
            span(1_010_000, Some(1_020_000), ToolCat::Other),
            span(1_080_000, None, ToolCat::Shell),
        ];
        let st = state(vec![a]);
        let v = build(&st, 0, 1_100_000, 0, &AgentsUi::default());
        assert_eq!(v.lanes.len(), 2);
        assert_eq!(v.lanes[0].name, "main");
        assert!(v.lanes[0].segs.is_empty() || v.lanes[0].segs.iter().all(|s| s.2 == SegKind::Thinking));
        let segs = &v.lanes[1].segs;
        let kinds: Vec<SegKind> = segs.iter().map(|s| s.2).collect();
        use SegKind::*;
        assert_eq!(kinds, vec![Thinking, Read, Thinking, Edit, Thinking, Shell]);
        assert!((segs[1].0 - 0.1).abs() < 1e-6 && (segs[1].1 - 0.2).abs() < 1e-6);
        assert!((segs[5].1 - 1.0).abs() < 1e-6, "the open shell call runs to now");
        assert!(segs.windows(2).all(|w| w[0].1 <= w[1].0 + 1e-6));
    }

    #[test]
    fn finished_lane_has_no_trailing_thinking() {
        let mut a = agent("a", "A", None, AgentStatus::Done);
        a.spans = vec![span(1_010_000, Some(1_020_000), ToolCat::Read)];
        let st = state(vec![a]);
        let v = build(&st, 0, 1_100_000, 0, &AgentsUi::default());
        assert_eq!(v.lanes[1].color_role, LaneRole::Done);
        assert_eq!(v.lanes[1].segs.last().unwrap().2, SegKind::Read);
    }

    #[test]
    fn axis_has_three_times_and_now() {
        assert_eq!(axis(None, 10), Vec::<String>::new());
        let ax = axis(Some(0), 3 * 3_600_000);
        assert_eq!(ax.len(), 4);
        assert_eq!(ax[0], hhmm(0));
        assert_eq!(ax[1], hhmm(3_600_000));
        assert_eq!(ax[3], "now");
    }

    #[test]
    fn detail_carries_log_task_and_box() {
        let mut a = agent("a", "A", None, AgentStatus::Running);
        a.task = "write the tests".into();
        a.tool_calls = 4;
        a.log.push_back(LogLine {
            ts_ms: 1_000_000,
            tool: "Edit".into(),
            arg: "x.ts".into(),
            result: Some("denied".into()),
            failed: true,
        });
        let st = state(vec![a]);
        let ui = AgentsUi { input: "hi".into(), input_focused: true, ..AgentsUi::default() };
        let d = build(&st, 0, 1_005_000, 0, &ui).detail.unwrap();
        assert_eq!((d.task.as_str(), d.tool_calls, d.input.as_str(), d.input_focused), ("write the tests", Some(4), "hi", true));
        assert_eq!(d.log.len(), 1);
        assert_eq!(d.log[0].cat, SegKind::Edit);
        assert_eq!(d.log[0].result, Some(("denied".to_string(), true)));
        assert_eq!(d.log[0].time, hhmm(1_000_000));
        assert!(d.following);
    }

    #[test]
    fn stop_and_message_text() {
        assert_eq!(stop_text("ab12", "write-tests"), "Stop background task ab12 (write-tests) with TaskStop.");
        assert_eq!(
            message_text("ab12", " use vitest "),
            "Send this message to agent ab12 with SendMessage: use vitest"
        );
    }

    #[test]
    fn transcript_path_from_hook_or_session() {
        let mut a = agent("a", "ag1", None, AgentStatus::Done);
        let st = SessionState { transcript_path: Some(PathBuf::from("/p/s1.jsonl")), ..SessionState::default() };
        let p = transcript_path(&st, &a).unwrap();
        assert_eq!(p, PathBuf::from("/p/s1").join("subagents").join("agent-ag1.jsonl"));
        a.agent_transcript = Some("/x/agent-ag1.jsonl".into());
        assert_eq!(transcript_path(&st, &a), Some(PathBuf::from("/x/agent-ag1.jsonl")));
        a.agent_transcript = None;
        a.id = None;
        assert_eq!(transcript_path(&st, &a), None);
        assert_eq!(transcript_path(&SessionState::default(), &agent("b", "b", None, AgentStatus::Done)), None);
    }
}
