//! Key handling on the Agents and Bg tabs and the peek overlay, through `App::on_input`.

use std::sync::mpsc;

use super::palette::ITEMS;
use super::tabs::Tab;
use super::App;
use crate::bg::store::{BgProc, LogEntry};
use crate::ingest::SessionState;
use crate::ingest::agents::{Agent, AgentStatus};
use crate::input::{InputEvent, Key, Mods};
use crate::ui::BadgeKind;

const NONE: Mods = Mods { ctrl: false, alt: false, shift: false };
const ALT: Mods = Mods { ctrl: false, alt: true, shift: false };
const SHIFT: Mods = Mods { ctrl: false, alt: false, shift: true };

fn app() -> (App, tempfile::TempDir) {
    let d = tempfile::tempdir().unwrap();
    let (tx, _rx) = mpsc::channel();
    (App::new(d.path().to_path_buf(), Vec::new(), tx, true), d)
}

fn press(a: &mut App, key: Key, mods: Mods) {
    a.on_input(InputEvent::Key { key, mods, raw: vec![] });
}

fn typed(a: &mut App, s: &str) {
    for c in s.chars() {
        press(a, Key::Char(c), NONE);
    }
}

fn agent(key: &str, status: AgentStatus, background: bool) -> Agent {
    Agent {
        key: key.into(),
        id: Some(format!("id-{key}")),
        name: format!("name-{key}"),
        status,
        background,
        ..Agent::default()
    }
}

fn with_agents(a: &mut App, agents: Vec<Agent>) {
    let mut st = SessionState::default();
    st.agents.agents = agents;
    a.live.session = Some(st);
    a.tab = Tab::Agents;
}

fn proc(id: &str, ended: Option<i64>, code: Option<i32>) -> BgProc {
    BgProc {
        id: id.into(),
        pane: "p".into(),
        cmd: format!("cmd {id}"),
        by: "main".into(),
        pid: 1,
        cwd: String::new(),
        started_ms: 1,
        ended_ms: ended,
        exit_code: code,
        port: None,
    }
}

fn with_procs(a: &mut App, procs: Vec<(BgProc, bool)>) {
    (a.live.bg, a.live.bg_alive) = procs.into_iter().unzip();
    a.tab = Tab::Bg;
    a.sync_bg_selection();
}

fn msg(a: &App) -> String {
    a.message.as_ref().map(|(m, _)| m.clone()).unwrap_or_default()
}

#[test]
fn agent_selection_cycles_with_tab_and_arrows() {
    let (mut a, _d) = app();
    with_agents(&mut a, vec![agent("a", AgentStatus::Done, false), agent("b", AgentStatus::Done, false), agent("c", AgentStatus::Done, false)]);
    press(&mut a, Key::Tab, NONE);
    assert_eq!(a.agents_sel, 1);
    press(&mut a, Key::Right, NONE);
    press(&mut a, Key::Down, NONE);
    assert_eq!(a.agents_sel, 0);
    press(&mut a, Key::BackTab, SHIFT);
    assert_eq!(a.agents_sel, 2);
    press(&mut a, Key::Up, NONE);
    press(&mut a, Key::Left, NONE);
    assert_eq!(a.agents_sel, 0);
}

#[test]
fn v_toggles_the_list_and_esc_returns_to_claude() {
    let (mut a, _d) = app();
    with_agents(&mut a, vec![]);
    assert!(!a.agents_ui.list_mode);
    press(&mut a, Key::Char('v'), NONE);
    assert!(a.agents_ui.list_mode);
    press(&mut a, Key::Esc, NONE);
    assert_eq!(a.tab, Tab::Claude);
}

#[test]
fn stop_asks_first_and_only_for_running_agents() {
    let (mut a, _d) = app();
    with_agents(&mut a, vec![agent("a", AgentStatus::Done, true), agent("b", AgentStatus::Running, true)]);
    press(&mut a, Key::Char('x'), NONE);
    assert!(!a.agents_ui.confirm_stop);
    assert_eq!(msg(&a), "that agent is not running");
    press(&mut a, Key::Tab, NONE);
    press(&mut a, Key::Char('x'), NONE);
    assert!(a.agents_ui.confirm_stop);
    assert_eq!(a.prompt().as_deref(), Some("stop agent name-b? y yes \u{b7} n no"));
    // `n` cancels and nothing is sent.
    press(&mut a, Key::Char('n'), NONE);
    assert!(!a.agents_ui.confirm_stop);
    assert_eq!(a.tab, Tab::Agents);
    // `y` with no Claude pane says so and stays on the tab.
    press(&mut a, Key::Char('x'), NONE);
    press(&mut a, Key::Char('y'), NONE);
    assert!(!a.agents_ui.confirm_stop);
    assert_eq!(msg(&a), "Claude is not running");
    assert_eq!(a.tab, Tab::Agents);
}

#[test]
fn message_box_edits_and_esc_leaves() {
    let (mut a, _d) = app();
    with_agents(&mut a, vec![agent("a", AgentStatus::Running, true)]);
    press(&mut a, Key::Char('m'), NONE);
    assert!(a.agents_ui.input_focused);
    // Keys that are commands elsewhere are text here.
    typed(&mut a, "xv i");
    press(&mut a, Key::Backspace, NONE);
    assert_eq!(a.agents_ui.input, "xv ");
    assert!(!a.agents_ui.list_mode);
    a.on_input(InputEvent::Paste { text: "a\nb".into(), raw: vec![] });
    assert_eq!(a.agents_ui.input, "xv a b");
    // No Claude pane: the text is kept and nothing is cleared.
    press(&mut a, Key::Enter, NONE);
    assert_eq!(msg(&a), "Claude is not running");
    assert_eq!(a.agents_ui.input, "xv a b");
    press(&mut a, Key::Esc, NONE);
    assert!(!a.agents_ui.input_focused);
    assert_eq!(a.tab, Tab::Agents);
    press(&mut a, Key::Char('i'), NONE);
    assert!(a.agents_ui.input_focused);
}

#[test]
fn enter_without_a_transcript_says_so() {
    let (mut a, _d) = app();
    with_agents(&mut a, vec![agent("a", AgentStatus::Done, false)]);
    press(&mut a, Key::Enter, NONE);
    assert_eq!(msg(&a), "transcript path unknown");
}

#[test]
fn sweep_runs_only_on_the_agents_tab_with_a_running_agent() {
    let (mut a, _d) = app();
    with_agents(&mut a, vec![agent("a", AgentStatus::Done, false)]);
    assert!(!a.animating());
    with_agents(&mut a, vec![agent("a", AgentStatus::Running, false)]);
    assert!(a.animating());
    a.tab = Tab::Claude;
    assert!(!a.animating());
}

#[test]
fn badges_count_running_agents_and_processes() {
    let (mut a, _d) = app();
    assert_eq!((a.badge(Tab::Agents), a.badge(Tab::Bg)), (None, None));
    with_agents(&mut a, vec![agent("a", AgentStatus::Running, false), agent("b", AgentStatus::Running, false), agent("c", AgentStatus::Done, false)]);
    assert_eq!(a.badge(Tab::Agents), Some((2, BadgeKind::Running)));
    with_procs(&mut a, vec![(proc("a", None, None), true)]);
    assert_eq!(a.badge(Tab::Bg), Some((1, BadgeKind::Running)));
    a.live.bg.push(proc("b", Some(5), Some(1)));
    a.live.bg_alive.push(false);
    assert_eq!(a.badge(Tab::Bg), Some((1, BadgeKind::Failed)));
    assert_eq!(a.tab_header_right(Tab::Bg), "1 running \u{b7} 1 failed");
    assert_eq!(a.tab_header_right(Tab::Agents), "");
    a.live.session.as_mut().unwrap().agents.agents[0].tokens = 42_600;
    assert_eq!(a.tab_header_right(Tab::Agents), "agents 42.6k tok");
}

#[test]
fn bg_arrows_pick_and_reset_the_view() {
    let (mut a, _d) = app();
    with_procs(&mut a, vec![(proc("a", None, None), true), (proc("b", Some(2), Some(0)), false)]);
    assert_eq!(a.live.bg_selected.lock().unwrap().as_deref(), Some("a"));
    press(&mut a, Key::Char('f'), NONE);
    assert!(!a.bg_ui.follow);
    press(&mut a, Key::Down, NONE);
    assert_eq!(a.bg_ui.sel_id.as_deref(), Some("b"));
    assert_eq!(a.live.bg_selected.lock().unwrap().as_deref(), Some("b"));
    assert!(a.bg_ui.follow, "a new selection follows again");
    press(&mut a, Key::Down, NONE);
    assert_eq!(a.bg_ui.sel_id.as_deref(), Some("a"));
    press(&mut a, Key::Up, NONE);
    assert_eq!(a.bg_ui.sel_id.as_deref(), Some("b"));
}

#[test]
fn bg_scroll_leaves_follow_and_clamps() {
    let (mut a, _d) = app();
    with_procs(&mut a, vec![(proc("a", None, None), true)]);
    a.live.bg_lines = (0..100).map(|i| LogEntry { ts_ms: 0, stderr: false, text: format!("line {i}") }).collect();
    press(&mut a, Key::PageUp, NONE);
    assert!(!a.bg_ui.follow);
    let first = a.bg_ui.scroll;
    assert!(first < 100);
    a.bg_wheel(true);
    assert_eq!(a.bg_ui.scroll, first.saturating_sub(3));
    for _ in 0..50 {
        press(&mut a, Key::PageUp, NONE);
    }
    assert_eq!(a.bg_ui.scroll, 0);
    for _ in 0..50 {
        press(&mut a, Key::PageDown, NONE);
    }
    assert_eq!(a.bg_ui.scroll, 99);
    press(&mut a, Key::End, NONE);
    assert!(a.bg_ui.follow);
}

#[test]
fn bg_search_types_keeps_clears_and_jumps() {
    let (mut a, _d) = app();
    with_procs(&mut a, vec![(proc("a", None, None), true)]);
    a.live.bg_lines = ["ok", "ERROR one", "ok", "ok", "error two"]
        .iter()
        .map(|t| LogEntry { ts_ms: 0, stderr: false, text: (*t).into() })
        .collect();
    press(&mut a, Key::Char('/'), NONE);
    assert!(a.bg_ui.search_typing);
    typed(&mut a, "nfk"); // typed text includes keys that are commands outside the box
    press(&mut a, Key::Backspace, NONE);
    press(&mut a, Key::Backspace, NONE);
    press(&mut a, Key::Backspace, NONE);
    typed(&mut a, "error");
    press(&mut a, Key::Enter, NONE);
    assert_eq!((a.bg_ui.search.as_deref(), a.bg_ui.search_typing), (Some("error"), false));
    press(&mut a, Key::Char('n'), NONE);
    assert_eq!((a.bg_ui.match_at, a.bg_ui.follow), (Some(1), false));
    press(&mut a, Key::Char('n'), NONE);
    assert_eq!(a.bg_ui.match_at, Some(4));
    press(&mut a, Key::Char('n'), NONE);
    assert_eq!(a.bg_ui.match_at, Some(1));
    press(&mut a, Key::Char('N'), NONE);
    assert_eq!(a.bg_ui.match_at, Some(4));
    // Esc clears the search first, and only then leaves the tab.
    press(&mut a, Key::Esc, NONE);
    assert!(a.bg_ui.search.is_none());
    assert_eq!(a.tab, Tab::Bg);
    press(&mut a, Key::Esc, NONE);
    assert_eq!(a.tab, Tab::Claude);
    // Esc while typing clears too.
    a.tab = Tab::Bg;
    press(&mut a, Key::Char('/'), NONE);
    typed(&mut a, "x");
    press(&mut a, Key::Esc, NONE);
    assert!(a.bg_ui.search.is_none() && !a.bg_ui.search_typing);
}

#[test]
fn bg_attach_needs_a_running_process_and_esc_leaves() {
    let (mut a, _d) = app();
    with_procs(&mut a, vec![(proc("a", Some(2), Some(0)), false)]);
    press(&mut a, Key::Char('a'), NONE);
    assert!(a.bg_ui.attach.is_none());
    assert_eq!(msg(&a), "attach needs a running process");
    a.live.bg_alive[0] = true;
    a.live.bg[0].ended_ms = None;
    a.live.bg[0].exit_code = None;
    press(&mut a, Key::Char('a'), NONE);
    typed(&mut a, "ls k");
    assert_eq!(a.bg_ui.attach.as_deref(), Some("ls k"));
    a.on_input(InputEvent::Paste { text: "-l\n".into(), raw: vec![] });
    assert_eq!(a.bg_ui.attach.as_deref(), Some("ls k-l "));
    press(&mut a, Key::Esc, NONE);
    assert!(a.bg_ui.attach.is_none());
    assert_eq!(a.tab, Tab::Bg);
}

#[test]
fn bg_kill_confirms_first() {
    let (mut a, _d) = app();
    with_procs(&mut a, vec![(proc("a", Some(2), Some(0)), false)]);
    press(&mut a, Key::Char('k'), NONE);
    assert!(!a.bg_ui.confirm_kill);
    a.live.bg_alive[0] = true;
    a.live.bg[0].ended_ms = None;
    a.live.bg[0].exit_code = None;
    press(&mut a, Key::Char('k'), NONE);
    assert!(a.bg_ui.confirm_kill);
    assert_eq!(a.prompt().as_deref(), Some("kill cmd a? y yes \u{b7} n no"));
    press(&mut a, Key::Char('n'), NONE);
    assert!(!a.bg_ui.confirm_kill);
}

#[test]
fn bg_send_and_copy_report_state() {
    let (mut a, _d) = app();
    with_procs(&mut a, vec![(proc("a", None, None), true)]);
    press(&mut a, Key::Char('c'), NONE);
    assert_eq!(msg(&a), "no output to copy");
    a.live.bg_lines.push_back(LogEntry { ts_ms: 0, stderr: false, text: "x".into() });
    press(&mut a, Key::Char('c'), NONE);
    assert_eq!(msg(&a), "copied 1 lines");
    press(&mut a, Key::Char('s'), NONE);
    assert_eq!(msg(&a), "Claude is not running");
    assert_eq!(a.tab, Tab::Bg);
}

#[test]
fn peek_opens_over_any_tab_picks_and_closes() {
    let (mut a, _d) = app();
    with_procs(&mut a, vec![(proc("a", None, None), true), (proc("b", None, None), true)]);
    a.tab = Tab::Shell;
    press(&mut a, Key::Char('`'), ALT);
    assert!(a.peek);
    press(&mut a, Key::Down, NONE);
    assert_eq!(a.bg_ui.sel_id.as_deref(), Some("b"));
    // Plain keys do nothing else while it is open.
    press(&mut a, Key::Char('x'), NONE);
    assert!(a.peek && a.tab == Tab::Shell);
    press(&mut a, Key::Esc, NONE);
    assert!(!a.peek);
    press(&mut a, Key::Char('`'), ALT);
    press(&mut a, Key::Char('`'), ALT);
    assert!(!a.peek);
    // A tab switch closes it.
    press(&mut a, Key::Char('`'), ALT);
    press(&mut a, Key::Char('2'), ALT);
    assert!(!a.peek);
    assert_eq!(a.tab, Tab::Agents);
}

#[test]
fn palette_lists_peek_and_the_new_tabs() {
    let labels: Vec<&str> = ITEMS.iter().map(|i| i.label).collect();
    for want in ["Peek background processes", "Go to agents", "Go to bg"] {
        assert!(labels.contains(&want), "{want}");
    }
}

#[test]
fn bars_show_the_tab_hints_and_notes() {
    let (mut a, _d) = app();
    a.tab = Tab::Agents;
    let (hints, note) = a.tab_bar().unwrap();
    assert!(hints.iter().any(|(k, _)| k == "x") && note == "tracked from hooks");
    a.tab = Tab::Bg;
    let (hints, note) = a.tab_bar().unwrap();
    assert!(hints.iter().any(|(_, l)| l == "search output") && note == "logs kept in ~/.nook/bg/");
    a.tab = Tab::Shell;
    assert!(a.tab_bar().is_none());
}
