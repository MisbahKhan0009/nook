//! Live data for the side panel: the session reader, the git worker and the MCP worker.
//! Every worker sleeps on a timeout or a channel, so an idle nook uses no CPU.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use super::bg_worker::{self, Selected};
use super::{AppEvent, bg_model};
use crate::bg::store::{self as bg_store, BgProc, LogEntry};
use crate::ingest::{SessionState, reader, store};
use crate::paths;
use crate::ui::gitinfo::{self, GitInfo};
use crate::ui::mcp::{self, McpServer};

const GIT_EVERY: Duration = Duration::from_secs(5);
const MCP_EVERY: Duration = Duration::from_secs(300);
/// Background-process logs older than this are removed at start.
const BG_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 3600);

/// What the side panel and the Claude pane read; updated from `AppEvent`s.
#[derive(Default)]
pub struct Live {
    pub session: Option<SessionState>,
    pub git: Option<GitInfo>,
    pub mcp: Option<Vec<McpServer>>,
    /// Fixed clock (unix s) for `nook dev snapshot --fixtures`; the wall clock when `None`.
    pub now: Option<i64>,
    /// This pane's background processes, newest first, with a live-pid flag each.
    pub bg: Vec<BgProc>,
    pub bg_alive: Vec<bool>,
    /// Output of the selected process (newest `bg_model::MAX_LINES`) and whose it is.
    pub bg_lines: VecDeque<LogEntry>,
    pub bg_log_id: Option<String>,
    /// The id the bg worker tails.
    pub bg_selected: Selected,
    git_nudge: Option<Sender<()>>,
    /// Bumped on every new session reader so a stale reader's updates are dropped.
    generation: Arc<AtomicU64>,
    last_edits: u64,
    last_stop: Option<i64>,
}

impl Live {
    /// Remove old session folders and start the git and MCP workers.
    pub fn start(&mut self, tx: &Sender<AppEvent>, root: &Path) {
        let _ = store::cleanup_old(&paths::sessions_dir(), store::MAX_AGE);
        bg_store::cleanup_old(&paths::bg_dir(), BG_MAX_AGE);
        let (nudge_tx, nudge_rx) = mpsc::channel();
        self.git_nudge = Some(nudge_tx);
        git_worker(tx.clone(), root.to_path_buf(), nudge_rx);
        mcp_worker(tx.clone());
    }

    /// A fresh pane id with its own reader and an empty state; returns the id.
    pub fn new_session(&mut self, tx: &Sender<AppEvent>) -> String {
        let id = paths::new_pane_id();
        let gen_now = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        let (gen_cell, tx) = (self.generation.clone(), tx.clone());
        self.session = None;
        (self.last_edits, self.last_stop) = (0, None);
        self.bg_clear();
        bg_worker::spawn(paths::bg_dir(), id.clone(), self.generation.clone(), gen_now, self.bg_selected.clone(), tx.clone());
        reader::spawn(paths::session_dir(&id), move |st| {
            // A newer session (Claude restarted) or a closed app ends this reader.
            if gen_cell.load(Ordering::Acquire) != gen_now {
                return false;
            }
            match st {
                Some(st) => tx.send(AppEvent::Session(Box::new(st))).is_ok(),
                None => true,
            }
        });
        id
    }

    /// Drop the process list and output (a new Claude session starts empty).
    fn bg_clear(&mut self) {
        (self.bg, self.bg_alive, self.bg_log_id) = (Vec::new(), Vec::new(), None);
        self.bg_lines.clear();
        if let Ok(mut g) = self.bg_selected.lock() {
            *g = None;
        }
    }

    /// A new process list from the worker.
    pub fn on_bg(&mut self, procs: Vec<BgProc>) {
        self.bg_alive = bg_worker::alive_flags(&procs);
        self.bg = procs;
    }

    /// New output for process `id`; ignored when it is not the selected one any more.
    pub fn on_bg_log(&mut self, id: String, reset: bool, entries: Vec<LogEntry>) {
        let want = self.bg_selected.lock().ok().and_then(|g| g.clone());
        if want.as_deref() != Some(id.as_str()) {
            return;
        }
        if reset || self.bg_log_id.as_deref() != Some(id.as_str()) {
            self.bg_lines.clear();
            self.bg_log_id = Some(id);
        }
        bg_model::push_lines(&mut self.bg_lines, entries);
    }

    /// Point the log tail at `id` (the output pane empties until its first lines arrive).
    /// True when the selection changed.
    pub fn select_bg(&mut self, id: Option<String>) -> bool {
        let Ok(mut g) = self.bg_selected.lock() else { return false };
        if *g == id {
            return false;
        }
        *g = id;
        self.bg_lines.clear();
        self.bg_log_id = None;
        true
    }

    /// Load a bg folder once (headless snapshots).
    pub fn load_bg_dir(&mut self, dir: &Path) {
        let (procs, alive, log) = bg_worker::load_dir(dir);
        self.bg_selected = Arc::new(std::sync::Mutex::new(procs.first().map(|p| p.id.clone())));
        (self.bg, self.bg_alive) = (procs, alive);
        if let Some((id, entries)) = log {
            self.bg_log_id = Some(id);
            bg_model::push_lines(&mut self.bg_lines, entries);
        }
    }

    pub fn on_session(&mut self, st: SessionState) {
        if st.edits_seen > self.last_edits || st.last_stop_ms != self.last_stop {
            (self.last_edits, self.last_stop) = (st.edits_seen, st.last_stop_ms);
            if let Some(n) = &self.git_nudge {
                let _ = n.send(());
            }
        }
        self.session = Some(st);
    }
}

/// Read git at start, every 5 s, and right away when nudged. Sends only on change.
fn git_worker(tx: Sender<AppEvent>, root: PathBuf, nudge: mpsc::Receiver<()>) {
    thread::spawn(move || {
        let mut last: Option<Option<GitInfo>> = None;
        loop {
            let info = gitinfo::read(&root);
            if last.as_ref() != Some(&info) {
                last = Some(info.clone());
                if tx.send(AppEvent::Git(info)).is_err() {
                    return;
                }
            }
            match nudge.recv_timeout(GIT_EVERY) {
                Ok(()) => while nudge.try_recv().is_ok() {},
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => thread::sleep(GIT_EVERY),
            }
        }
    });
}

/// `claude mcp list` at start and every 5 minutes (it can take up to 30 s).
fn mcp_worker(tx: Sender<AppEvent>) {
    thread::spawn(move || {
        loop {
            if let Some(list) = mcp::list() {
                if tx.send(AppEvent::Mcp(list)).is_err() {
                    return;
                }
            }
            thread::sleep(MCP_EVERY);
        }
    });
}
