//! Watch `<transcript dir>/<session>/subagents/`: `agent-<id>.meta.json` links an agent id
//! to its `Agent` tool call, `agent-<id>.jsonl` carries its tokens and model.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

use super::{apply_agent_line, apply_meta};
use crate::ingest::reader::Tail;
use crate::ingest::state::SessionState;

/// `agent-<id>.meta.json` to `<id>`.
fn meta_id(file: &str) -> Option<&str> {
    file.strip_prefix("agent-")?.strip_suffix(".meta.json").filter(|s| !s.is_empty())
}

/// `<transcript dir>/<session id>/subagents` for a session, when both are known.
pub fn subagents_dir(st: &SessionState) -> Option<PathBuf> {
    let (t, sid) = (st.transcript_path.as_ref()?, st.session_id.as_ref()?);
    Some(t.parent()?.join(sid).join("subagents"))
}

fn mtime_ms(m: &fs::Metadata) -> Option<i64> {
    let d = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(d.as_millis() as i64)
}

/// Incremental reader of the `subagents/` folder; does nothing until an agent exists.
#[derive(Default)]
pub struct SubWatch {
    dir: Option<PathBuf>,
    /// meta file name -> (len, modified).
    metas: HashMap<String, (u64, SystemTime)>,
    tails: HashMap<String, Tail>,
}

impl SubWatch {
    /// Read what is new into `st.agents`.
    pub fn poll(&mut self, st: &mut SessionState) {
        if st.agents.agents.is_empty() {
            return; // no Agent call yet: nothing to look for
        }
        let dir = subagents_dir(st);
        if dir != self.dir {
            *self = SubWatch { dir: dir.clone(), ..SubWatch::default() };
        }
        let Some(dir) = dir else { return };
        let Ok(rd) = fs::read_dir(&dir) else { return };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some(id) = meta_id(&name) else { continue };
            let Ok(m) = e.metadata() else { continue };
            let stamp = (m.len(), m.modified().unwrap_or(SystemTime::UNIX_EPOCH));
            if self.metas.get(&name) == Some(&stamp) {
                continue;
            }
            // A file caught mid-write fails to parse; it is retried because the stamp is not stored.
            let Some(v) = fs::read_to_string(e.path()).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok())
            else {
                continue;
            };
            self.metas.insert(name.clone(), stamp);
            apply_meta(&mut st.agents, id, &v, mtime_ms(&m));
        }
        let ids: Vec<String> = st.agents.agents.iter().filter_map(|a| a.id.clone()).collect();
        for id in ids {
            let tail = self.tails.entry(id.clone()).or_insert_with(|| Tail::new(dir.join(format!("agent-{id}.jsonl"))));
            let (lines, truncated) = tail.read_new();
            if truncated && let Some(a) = st.agents.agents.iter_mut().find(|a| a.id.as_deref() == Some(&id)) {
                a.tokens = 0; // replayed from the start
                a.seen_msgs.clear();
            }
            for l in lines.iter().filter(|l| !l.is_empty()) {
                if let Ok(v) = serde_json::from_str::<Value>(l) {
                    apply_agent_line(&mut st.agents, &id, &v);
                }
            }
        }
    }
}

/// Load a whole `subagents/` folder once (fixtures, tests).
pub fn load_dir(st: &mut SessionState, dir: &Path) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    files.sort();
    for path in &files {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let Some(id) = meta_id(name) else { continue };
        if let Some(v) = fs::read_to_string(path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
            apply_meta(&mut st.agents, id, &v, None); // no wall-clock time in fixtures
        }
    }
    for path in &files {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let Some(id) = name.strip_prefix("agent-").and_then(|n| n.strip_suffix(".jsonl")) else { continue };
        let Ok(text) = fs::read_to_string(path) else { continue };
        for v in text.lines().filter_map(|l| serde_json::from_str::<Value>(l.trim()).ok()) {
            apply_agent_line(&mut st.agents, id, &v);
        }
    }
}
