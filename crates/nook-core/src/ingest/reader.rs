//! Polling reader: every 500 ms it looks at `events.jsonl`, `status.json` and
//! the transcript, reads only the new bytes, and feeds the reducers.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime};

use serde_json::Value;

use super::agents::watch::{SubWatch, load_dir};
use super::events::apply_event;
use super::state::{SessionState, apply_status};
use super::store::{EVENTS_FILE, STATUSLINE_LOG, STATUS_FILE};
use super::transcript::{apply_transcript_line, ts_ms};

pub const POLL: Duration = Duration::from_millis(500);

/// Reads complete lines appended to one file, from a stored offset.
#[derive(Debug)]
pub(crate) struct Tail {
    pub(crate) path: PathBuf,
    offset: u64,
    /// Bytes of a last line that has no newline yet.
    pending: Vec<u8>,
}

impl Tail {
    pub(crate) fn new(path: PathBuf) -> Self {
        Tail { path, offset: 0, pending: Vec::new() }
    }

    /// New complete lines, and whether the file shrank (the caller must replay from 0).
    pub(crate) fn read_new(&mut self) -> (Vec<String>, bool) {
        let Ok(len) = fs::metadata(&self.path).map(|m| m.len()) else { return (Vec::new(), false) };
        let mut truncated = false;
        if len < self.offset {
            self.offset = 0;
            self.pending.clear();
            truncated = true;
        }
        if len == self.offset {
            return (Vec::new(), truncated);
        }
        let Ok(mut f) = File::open(&self.path) else { return (Vec::new(), truncated) };
        if f.seek(SeekFrom::Start(self.offset)).is_err() {
            return (Vec::new(), truncated);
        }
        let mut buf = Vec::new();
        let _ = f.take(len - self.offset).read_to_end(&mut buf);
        self.offset += buf.len() as u64;
        self.pending.extend_from_slice(&buf);
        let mut lines = Vec::new();
        while let Some(i) = self.pending.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.pending.drain(..=i).collect();
            lines.push(String::from_utf8_lossy(&line).trim().to_owned());
        }
        (lines, truncated)
    }
}

fn parse(line: &str) -> Option<Value> {
    if line.is_empty() {
        return None;
    }
    serde_json::from_str(line).ok() // broken lines are skipped
}

/// Apply one `events.jsonl` line.
pub fn feed_event_line(st: &mut SessionState, v: &Value) {
    let event = v.get("event").and_then(Value::as_str).unwrap_or("");
    let ts = v.get("ts").and_then(Value::as_i64).unwrap_or(0);
    if let Some(p) = v.get("payload") {
        apply_event(st, event, p, ts);
    }
}

/// Incremental reader for one session folder.
pub struct Poller {
    dir: PathBuf,
    events: Tail,
    transcript: Option<Tail>,
    status_stamp: Option<(u64, SystemTime)>,
    subs: SubWatch,
    pub state: SessionState,
}

impl Poller {
    pub fn new(dir: PathBuf) -> Self {
        let events = Tail::new(dir.join(EVENTS_FILE));
        Poller { dir, events, transcript: None, status_stamp: None, subs: SubWatch::default(), state: SessionState::default() }
    }

    fn reset(&mut self) {
        let (dir, state_path) = (self.dir.clone(), self.state.transcript_path.clone());
        *self = Poller::new(dir);
        self.state.transcript_path = state_path;
    }

    /// Read what is new. Returns true when the state changed.
    pub fn poll(&mut self) -> bool {
        let before = self.state.clone();
        if !self.poll_inner() {
            self.reset();
            self.poll_inner();
        }
        self.state != before
    }

    /// False if a tailed file shrank and everything must be replayed.
    fn poll_inner(&mut self) -> bool {
        // status.json: replaced by rename, so look at size + mtime.
        let status_path = self.dir.join(STATUS_FILE);
        if let Ok(m) = fs::metadata(&status_path) {
            let stamp = (m.len(), m.modified().unwrap_or(SystemTime::UNIX_EPOCH));
            if self.status_stamp != Some(stamp) {
                self.status_stamp = Some(stamp);
                if let Some(v) = fs::read_to_string(&status_path).ok().and_then(|t| parse(t.trim())) {
                    apply_status(&mut self.state, &v);
                }
            }
        }
        let (lines, truncated) = self.events.read_new();
        if truncated {
            return false;
        }
        for v in lines.iter().filter_map(|l| parse(l)) {
            feed_event_line(&mut self.state, &v);
        }
        // Follow the transcript path; a new path means a new session (e.g. /clear).
        if let Some(p) = self.state.transcript_path.clone()
            && self.transcript.as_ref().map(|t| &t.path) != Some(&p)
        {
            if self.transcript.is_some() {
                self.state.reset_split();
                self.state.aux.tool_names.clear();
                self.state.aux.seen_msgs.clear();
            }
            self.transcript = Some(Tail::new(p));
        }
        if let Some(t) = self.transcript.as_mut() {
            let (lines, truncated) = t.read_new();
            if truncated {
                return false;
            }
            for v in lines.iter().filter_map(|l| parse(l)) {
                apply_transcript_line(&mut self.state, &v);
            }
        }
        self.subs.poll(&mut self.state);
        true
    }
}

/// Poll `session_dir` forever on a background thread; `on_update` gets a new
/// state whenever it changed. The thread ends with the process.
/// `on_update` returns `false` to stop the reader (e.g. Claude was restarted with a new pane id).
pub fn spawn(session_dir: PathBuf, mut on_update: impl FnMut(Option<SessionState>) -> bool + Send + 'static) -> JoinHandle<()> {
    thread::spawn(move || {
        let mut p = Poller::new(session_dir);
        loop {
            // `None` is a heartbeat, so a stale reader notices even when nothing changes.
            let keep = if p.poll() { on_update(Some(p.state.clone())) } else { on_update(None) };
            if !keep {
                return;
            }
            thread::sleep(POLL);
        }
    })
}

/// Load the committed fixtures through the same reducers (for `nook dev snapshot`).
/// Every `<Event>.jsonl` is a stream of `{"ts","event","payload"}` lines,
/// `statusline.jsonl` holds statusLine objects (bare or wrapped as `{"ts","payload"}`),
/// `transcript.jsonl` is a transcript. All lines are merged by timestamp.
/// A `subagents/` folder (meta files and agent transcripts) is loaded last.
pub fn from_fixture_dir(dir: &Path) -> SessionState {
    enum Item {
        Status(Value),
        Event(Value),
        Transcript(Value),
    }
    let mut items: Vec<(i64, u8, Item)> = Vec::new();
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .map(|rd| rd.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    files.sort();
    for path in files {
        if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
            continue;
        }
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_owned();
        let Ok(text) = fs::read_to_string(&path) else { continue };
        let mut last_ts = 0;
        for v in text.lines().filter_map(|l| parse(l.trim())) {
            if name == "transcript.jsonl" {
                last_ts = ts_ms(&v).unwrap_or(last_ts);
                items.push((last_ts, 2, Item::Transcript(v)));
            } else if name == STATUSLINE_LOG {
                let ts = v.get("ts").and_then(Value::as_i64).unwrap_or(0);
                let payload = v.get("payload").cloned().unwrap_or(v);
                items.push((ts, 0, Item::Status(payload)));
            } else {
                let ts = v.get("ts").and_then(Value::as_i64).unwrap_or(0);
                items.push((ts, 1, Item::Event(v)));
            }
        }
    }
    items.sort_by_key(|(ts, order, _)| (*ts, *order));
    let mut st = SessionState::default();
    for (_, _, item) in &items {
        match item {
            Item::Status(v) => apply_status(&mut st, v),
            Item::Event(v) => feed_event_line(&mut st, v),
            Item::Transcript(v) => apply_transcript_line(&mut st, v),
        }
    }
    load_dir(&mut st, &dir.join("subagents"));
    st
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ingest::store::{append_event, write_status};
    use serde_json::json;
    use std::io::Write;

    #[test]
    fn partial_lines_wait_and_broken_lines_are_skipped() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join(EVENTS_FILE);
        let mut f = fs::OpenOptions::new().create(true).append(true).open(&path).unwrap();
        let mut p = Poller::new(d.path().to_path_buf());
        write!(f, "{{\"ts\":5,\"event\":\"PreCompact\",\"pay").unwrap();
        assert!(!p.poll());
        assert!(p.state.compacts.is_empty());
        writeln!(f, "load\":{{}}}}").unwrap();
        writeln!(f, "not json").unwrap();
        writeln!(f, "{{\"ts\":6,\"event\":\"PreCompact\",\"payload\":{{}}}}").unwrap();
        assert!(p.poll());
        assert_eq!(p.state.compacts, vec![5, 6]);
        assert!(!p.poll(), "nothing new, nothing changed");
    }

    #[test]
    fn truncation_replays_from_the_start() {
        let d = tempfile::tempdir().unwrap();
        let mut p = Poller::new(d.path().to_path_buf());
        append_event(d.path(), "PreCompact", &json!({})).unwrap();
        append_event(d.path(), "PreCompact", &json!({})).unwrap();
        p.poll();
        assert_eq!(p.state.compacts.len(), 2);
        fs::write(d.path().join(EVENTS_FILE), "{\"ts\":9,\"event\":\"PreCompact\",\"payload\":{}}\n").unwrap();
        assert!(p.poll());
        assert_eq!(p.state.compacts, vec![9]);
    }

    #[test]
    fn status_events_and_transcript_follow_the_path() {
        let d = tempfile::tempdir().unwrap();
        let tpath = d.path().join("t.jsonl");
        write_status(d.path(), &json!({"model": {"display_name": "Opus 5.5"}, "cost": {"total_cost_usd": 2.0}})).unwrap();
        append_event(d.path(), "UserPromptSubmit", &json!({"prompt": "hi", "transcript_path": tpath})).unwrap();
        let mut p = Poller::new(d.path().to_path_buf());
        assert!(p.poll());
        assert_eq!(p.state.model.as_deref(), Some("Opus 5.5"));
        assert_eq!(p.state.prompts.len(), 1);
        let ts = chrono::Utc::now().to_rfc3339();
        let line = json!({"type": "assistant", "timestamp": ts, "message": {"id": "m", "usage": {"input_tokens": 1, "output_tokens": 2}}});
        fs::write(&tpath, format!("{line}\n")).unwrap();
        assert!(p.poll());
        assert_eq!(p.state.prompts[0].tokens, 3);
        assert_eq!(p.state.burn.len(), 1);
    }

    #[test]
    fn poller_links_and_tails_subagent_files() {
        use crate::ingest::agents::AgentStatus;
        let d = tempfile::tempdir().unwrap();
        let tpath = d.path().join("t.jsonl");
        let subs = d.path().join("s1").join("subagents");
        fs::create_dir_all(&subs).unwrap();
        let mut p = Poller::new(d.path().to_path_buf());
        let hook = |tool: &str, id: &str, extra: Value| {
            let mut pl = json!({"session_id": "s1", "transcript_path": tpath, "tool_name": tool, "tool_use_id": id,
                "tool_input": {"description": "scan", "subagent_type": "Explore", "prompt": "p"}});
            pl.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            pl
        };
        // no Agent yet: the folder is not even looked at
        fs::write(subs.join("agent-a1.meta.json"), r#"{"toolUseId":"tu1","finished":false}"#).unwrap();
        append_event(d.path(), "PreToolUse", &hook("Read", "r1", json!({}))).unwrap();
        p.poll();
        assert!(p.state.agents.agents.is_empty());
        append_event(d.path(), "PreToolUse", &hook("Agent", "tu1", json!({}))).unwrap();
        p.poll();
        let a = &p.state.agents.agents[0];
        assert_eq!((a.id.as_deref(), a.status), (Some("a1"), AgentStatus::Running));
        // new bytes in the agent transcript add tokens once; a half line waits
        let line = |id: &str| format!("{}
", json!({"type": "assistant", "timestamp": "2026-12-03T19:14:10Z",
            "message": {"id": id, "model": "claude-haiku-5-5", "usage": {"input_tokens": 1, "cache_creation_input_tokens": 2, "output_tokens": 3}}}));
        let log = subs.join("agent-a1.jsonl");
        let mut f = fs::OpenOptions::new().create(true).append(true).open(&log).unwrap();
        write!(f, "{}{}", line("m1"), line("m1")).unwrap();
        let half = line("m2");
        write!(f, "{}", &half[..20]).unwrap();
        assert!(p.poll());
        assert_eq!(p.state.agents.agents[0].tokens, 6);
        assert_eq!(p.state.agents.agents[0].model.as_deref(), Some("haiku 5.5"));
        write!(f, "{}", &half[20..]).unwrap();
        assert!(p.poll());
        assert_eq!(p.state.agents.tokens(), 12);
        assert!(!p.poll(), "nothing new");
        // a changed meta file finishes it
        fs::write(subs.join("agent-a1.meta.json"), r#"{"toolUseId":"tu1","finished":true,"x":1}"#).unwrap();
        assert!(p.poll());
        assert_eq!(p.state.agents.agents[0].status, AgentStatus::Done);
        assert_eq!(p.state.agents.running(), 0);
    }

    #[test]
    fn spawn_reports_changes() {
        let d = tempfile::tempdir().unwrap();
        append_event(d.path(), "PreCompact", &json!({})).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let h = spawn(d.path().to_path_buf(), move |s| match s {
            Some(s) => tx.send(s).is_ok(),
            None => true,
        });
        let s = rx.recv_timeout(Duration::from_secs(5)).expect("an update");
        assert_eq!(s.compacts.len(), 1);
        // Dropping the receiver makes the next send fail; a new change then stops the thread.
        drop(rx);
        append_event(d.path(), "PreCompact", &json!({})).unwrap();
        let t0 = std::time::Instant::now();
        while !h.is_finished() && t0.elapsed() < Duration::from_secs(5) {
            thread::sleep(Duration::from_millis(50));
        }
        assert!(h.is_finished());
    }

    #[test]
    fn spawn_stops_on_heartbeat_false() {
        let d = tempfile::tempdir().unwrap();
        let h = spawn(d.path().to_path_buf(), |_| false);
        let t0 = std::time::Instant::now();
        while !h.is_finished() && t0.elapsed() < Duration::from_secs(5) {
            thread::sleep(Duration::from_millis(50));
        }
        assert!(h.is_finished());
    }
}
