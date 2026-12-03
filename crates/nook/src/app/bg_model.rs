//! Bg tab view model: processes and their log tail to `BgView`, plus the text builders for
//! "send output to Claude" and the output search.

use std::collections::VecDeque;

use chrono::{DateTime, Local};

use super::agents_model::{hhmm, mmss};
use crate::bg::store::{BgProc, BgState, LogEntry};
use crate::ingest::agents::AgentsState;
use crate::ui::{BgView, OutputView, ProcState, ProcView};

/// Output lines kept in memory for the selected process.
pub const MAX_LINES: usize = 5_000;
/// Lines pasted into Claude by `s`.
pub const SEND_LINES: usize = 50;

/// What the user changed on the Bg tab.
#[derive(Debug, Clone)]
pub struct BgUi {
    /// Selected process id (`None` = the first one).
    pub sel_id: Option<String>,
    pub follow: bool,
    /// First visible line when not following.
    pub scroll: usize,
    /// Search text; `Some` while typing or after Enter keeps it.
    pub search: Option<String>,
    pub search_typing: bool,
    /// Line of the last `n` / `N` jump.
    pub match_at: Option<usize>,
    /// Typing buffer while attached to the process.
    pub attach: Option<String>,
    pub confirm_kill: bool,
}

impl Default for BgUi {
    fn default() -> Self {
        Self {
            sel_id: None,
            follow: true,
            scroll: 0,
            search: None,
            search_typing: false,
            match_at: None,
            attach: None,
            confirm_kill: false,
        }
    }
}

impl BgUi {
    /// Forget everything tied to the previously selected process.
    pub fn reset_view(&mut self) {
        *self = BgUi { sel_id: self.sel_id.take(), ..BgUi::default() };
    }
}

/// Index of the selected process (0 when the id is unknown or unset).
pub fn selected_index(procs: &[BgProc], ui: &BgUi) -> usize {
    ui.sel_id.as_deref().and_then(|id| procs.iter().position(|p| p.id == id)).unwrap_or(0)
}

fn proc_state(s: BgState) -> (ProcState, String) {
    match s {
        BgState::Running => (ProcState::Running, "running".into()),
        BgState::Exited(0) => (ProcState::Ok, "exit 0".into()),
        BgState::Exited(n) => (ProcState::Failed, format!("exit {n}")),
        BgState::Stopped => (ProcState::Stopped, "stopped".into()),
    }
}

/// `main` or `<agent name> agent`.
fn by_text(by: &str, agents: &AgentsState) -> String {
    if by.is_empty() || by == "main" {
        return "main".into();
    }
    match agents.agents.iter().find(|a| a.id.as_deref() == Some(by)) {
        Some(a) => format!("{} agent", a.name),
        None => by.to_string(),
    }
}

fn runtime(p: &BgProc, now_ms: i64, running: bool) -> i64 {
    let end = if running { now_ms } else { p.ended_ms.unwrap_or(now_ms) };
    end - p.started_ms
}

fn hhmmss(ms: i64) -> String {
    if ms <= 0 {
        return String::new();
    }
    DateTime::from_timestamp_millis(ms)
        .map_or_else(String::new, |t| t.with_timezone(&Local).format("%H:%M:%S").to_string())
}

/// Counts for the badge and the header: (running, failed).
pub fn counts(procs: &[BgProc], alive: &[bool]) -> (usize, usize) {
    let mut running = 0;
    let mut failed = 0;
    for (p, a) in procs.iter().zip(alive.iter().copied().chain(std::iter::repeat(false))) {
        match p.state(a) {
            BgState::Running => running += 1,
            BgState::Exited(c) if c != 0 => failed += 1,
            _ => {}
        }
    }
    (running, failed)
}

pub fn build(
    procs: &[BgProc],
    alive: &[bool],
    ui: &BgUi,
    lines: &VecDeque<LogEntry>,
    agents: &AgentsState,
    now_ms: i64,
) -> BgView {
    let sel = selected_index(procs, ui);
    let alive_at = |i: usize| alive.get(i).copied().unwrap_or(false);
    let views = procs
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let state = p.state(alive_at(i));
            let (icon_state, state_text) = proc_state(state);
            let mut meta = mmss(runtime(p, now_ms, state == BgState::Running));
            if let Some(port) = p.port {
                meta.push_str(&format!(" · :{port}"));
            }
            ProcView {
                icon_state,
                cmd: p.cmd.lines().next().unwrap_or("").to_string(),
                state_text,
                by: format!("{} · {}", by_text(&p.by, agents), hhmm(p.started_ms)),
                meta,
                selected: i == sel,
            }
        })
        .collect();
    let output = procs.get(sel).map(|p| {
        let running = p.state(alive_at(sel)) == BgState::Running;
        let mut info = format!("pid {} · {}", p.pid, hhmm(p.started_ms));
        if let Some(port) = p.port {
            info.push_str(&format!(" · port {port}"));
        }
        OutputView {
            title: p.cmd.lines().next().unwrap_or("").to_string(),
            info,
            lines: lines.iter().map(|l| (hhmmss(l.ts_ms), l.text.clone(), l.stderr)).collect(),
            scroll: ui.scroll,
            following: ui.follow,
            running,
            search: ui.search.clone(),
            attach: ui.attach.clone().filter(|_| running),
        }
    });
    BgView { procs: views, output, confirm_kill: ui.confirm_kill }
}

/// Index of the next (or previous) line containing `term`, wrapping; `from` is the line the
/// search starts after. Case-insensitive.
pub fn find_match(lines: &VecDeque<LogEntry>, term: &str, from: Option<usize>, forward: bool) -> Option<usize> {
    if term.is_empty() || lines.is_empty() {
        return None;
    }
    let needle = term.to_lowercase();
    let n = lines.len();
    let hit = |i: usize| lines[i].text.to_lowercase().contains(&needle);
    let start = match (from, forward) {
        (Some(f), true) => f + 1,
        (Some(f), false) => f + n - 1,
        (None, true) => 0,
        (None, false) => n - 1,
    };
    (0..n).map(|k| if forward { (start + k) % n } else { (start + n - k) % n }).find(|&i| hit(i))
}

/// The paste for "send output to Claude": a header line, then the last `SEND_LINES` lines.
pub fn send_text(cmd: &str, lines: &VecDeque<LogEntry>) -> String {
    let skip = lines.len().saturating_sub(SEND_LINES);
    let body: Vec<&str> = lines.iter().skip(skip).map(|l| l.text.as_str()).collect();
    let cmd = cmd.lines().next().unwrap_or("");
    format!("Output of `{cmd}` (last {SEND_LINES} lines):\n{}", body.join("\n"))
}

/// All kept lines as plain text (for copy).
pub fn plain_text(lines: &VecDeque<LogEntry>) -> String {
    lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n")
}

/// Keep the newest `MAX_LINES`.
pub fn push_lines(buf: &mut VecDeque<LogEntry>, entries: Vec<LogEntry>) {
    buf.extend(entries);
    while buf.len() > MAX_LINES {
        buf.pop_front();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ingest::agents::Agent;

    fn proc(id: &str, by: &str, started: i64) -> BgProc {
        BgProc {
            id: id.into(),
            pane: "p".into(),
            cmd: "npm run dev".into(),
            by: by.into(),
            pid: 42,
            cwd: String::new(),
            started_ms: started,
            ended_ms: None,
            exit_code: None,
            port: Some(3000),
        }
    }

    fn lines(texts: &[&str]) -> VecDeque<LogEntry> {
        texts.iter().map(|t| LogEntry { ts_ms: 0, stderr: false, text: (*t).into() }).collect()
    }

    #[test]
    fn states_runtime_and_by() {
        let mut ended_ok = proc("b", "ag1", 1_000_000);
        ended_ok.ended_ms = Some(1_038_000);
        ended_ok.exit_code = Some(0);
        ended_ok.port = None;
        let mut failed = proc("c", "ghost", 1_000_000);
        failed.ended_ms = Some(1_004_000);
        failed.exit_code = Some(1);
        let procs = vec![proc("a", "main", 1_000_000), ended_ok, failed];
        let mut agents = AgentsState::default();
        agents.agents.push(Agent { id: Some("ag1".into()), name: "write-tests".into(), ..Agent::default() });
        let v = build(&procs, &[true, false, false], &BgUi::default(), &VecDeque::new(), &agents, 1_761_000);
        assert_eq!(v.procs[0].icon_state, ProcState::Running);
        assert_eq!(v.procs[0].state_text, "running");
        assert_eq!(v.procs[0].meta, "12:41 · :3000");
        assert_eq!(v.procs[0].by, format!("main · {}", hhmm(1_000_000)));
        assert_eq!((v.procs[1].icon_state, v.procs[1].state_text.as_str()), (ProcState::Ok, "exit 0"));
        assert_eq!(v.procs[1].meta, "0:38");
        assert!(v.procs[1].by.starts_with("write-tests agent · "));
        assert_eq!((v.procs[2].icon_state, v.procs[2].state_text.as_str()), (ProcState::Failed, "exit 1"));
        assert!(v.procs[2].by.starts_with("ghost · "));
        assert!(v.procs[0].selected && !v.procs[1].selected);
        assert_eq!(counts(&procs, &[true, false, false]), (1, 1));
    }

    #[test]
    fn a_dead_wrapper_shows_stopped() {
        let procs = vec![proc("a", "main", 0)];
        let v = build(&procs, &[false], &BgUi::default(), &VecDeque::new(), &AgentsState::default(), 5_000);
        assert_eq!((v.procs[0].icon_state, v.procs[0].state_text.as_str()), (ProcState::Stopped, "stopped"));
        assert!(!v.output.unwrap().running);
    }

    #[test]
    fn output_view_follows_the_ui() {
        let procs = vec![proc("a", "main", 1_000_000), proc("b", "main", 500_000)];
        let ui = BgUi {
            sel_id: Some("b".into()),
            follow: false,
            scroll: 3,
            search: Some("err".into()),
            attach: Some("ls".into()),
            confirm_kill: true,
            ..BgUi::default()
        };
        let mut l = lines(&["one", "two"]);
        l[1].stderr = true;
        l[1].ts_ms = 1_000_000;
        let v = build(&procs, &[true, true], &ui, &l, &AgentsState::default(), 2_000_000);
        assert!(v.procs[1].selected && v.confirm_kill);
        let o = v.output.unwrap();
        assert_eq!(o.info, format!("pid 42 · {} · port 3000", hhmm(500_000)));
        assert_eq!((o.scroll, o.following, o.running), (3, false, true));
        assert_eq!((o.search.as_deref(), o.attach.as_deref()), (Some("err"), Some("ls")));
        assert_eq!(o.lines[0].0, "");
        assert_eq!(o.lines[1].0.len(), 8);
        assert!(o.lines[1].2 && !o.lines[0].2);
    }

    #[test]
    fn empty_list_has_no_output() {
        let v = build(&[], &[], &BgUi::default(), &VecDeque::new(), &AgentsState::default(), 1);
        assert!(v.procs.is_empty() && v.output.is_none());
    }

    #[test]
    fn unknown_selection_falls_back_to_first() {
        let procs = vec![proc("a", "main", 0), proc("b", "main", 0)];
        let ui = BgUi { sel_id: Some("gone".into()), ..BgUi::default() };
        assert_eq!(selected_index(&procs, &ui), 0);
        let ui = BgUi { sel_id: Some("b".into()), ..BgUi::default() };
        assert_eq!(selected_index(&procs, &ui), 1);
    }

    #[test]
    fn search_walks_matches_both_ways_and_wraps() {
        let l = lines(&["a ERR", "b", "c err", "d", "e Err"]);
        assert_eq!(find_match(&l, "err", None, true), Some(0));
        assert_eq!(find_match(&l, "err", Some(0), true), Some(2));
        assert_eq!(find_match(&l, "err", Some(4), true), Some(0));
        assert_eq!(find_match(&l, "err", Some(0), false), Some(4));
        assert_eq!(find_match(&l, "err", Some(4), false), Some(2));
        assert_eq!(find_match(&l, "err", None, false), Some(4));
        assert_eq!(find_match(&l, "zzz", None, true), None);
        assert_eq!(find_match(&l, "", None, true), None);
        assert_eq!(find_match(&VecDeque::new(), "x", None, true), None);
    }

    #[test]
    fn send_text_has_header_and_last_50_lines() {
        let texts: Vec<String> = (0..60).map(|i| format!("line {i}")).collect();
        let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
        let t = send_text("npm run dev", &lines(&refs));
        let mut it = t.lines();
        assert_eq!(it.next(), Some("Output of `npm run dev` (last 50 lines):"));
        assert_eq!(it.next(), Some("line 10"));
        assert_eq!(t.lines().last(), Some("line 59"));
        assert_eq!(t.lines().count(), 51);
        assert_eq!(send_text("x", &VecDeque::new()), "Output of `x` (last 50 lines):\n");
    }

    #[test]
    fn push_keeps_the_newest_5000() {
        let mut buf = VecDeque::new();
        let mk = |a: usize, b: usize| (a..b).map(|i| LogEntry { ts_ms: 0, stderr: false, text: i.to_string() }).collect();
        push_lines(&mut buf, mk(0, 4_990));
        push_lines(&mut buf, mk(4_990, 5_010));
        assert_eq!(buf.len(), MAX_LINES);
        assert_eq!(buf.front().unwrap().text, "10");
        assert_eq!(buf.back().unwrap().text, "5009");
        assert_eq!(plain_text(&lines(&["a", "b"])), "a\nb");
    }

    #[test]
    fn reset_view_keeps_only_the_selection() {
        let mut ui = BgUi { sel_id: Some("a".into()), follow: false, scroll: 9, search: Some("x".into()), ..BgUi::default() };
        ui.reset_view();
        assert_eq!(ui.sel_id.as_deref(), Some("a"));
        assert!(ui.follow && ui.scroll == 0 && ui.search.is_none());
    }
}
