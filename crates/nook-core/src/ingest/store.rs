//! On-disk session store: `~/.nook/sessions/<pane id>/`.
//!
//! Hooks and the statusLine run as parallel processes, so every line is built in
//! memory and written with ONE `write_all` on an append handle (Phase 0 saw two
//! writes interleave). `status.json` is replaced through a temp file and a rename.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

pub const EVENTS_FILE: &str = "events.jsonl";
pub const STATUS_FILE: &str = "status.json";
pub const STATUSLINE_LOG: &str = "statusline.jsonl";

/// Sessions untouched for this long are removed at startup.
pub const MAX_AGE: Duration = Duration::from_secs(7 * 24 * 3600);

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Append one line to `dir/file` in a single write call.
pub fn append_line(dir: &Path, file: &str, line: &Value) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let mut buf = serde_json::to_string(line).unwrap_or_default();
    buf.push('\n');
    let mut f = OpenOptions::new().create(true).append(true).open(dir.join(file))?;
    f.write_all(buf.as_bytes())
}

/// `{"ts":<ms>,"event":..,"payload":..}` appended to `events.jsonl`.
pub fn append_event(dir: &Path, event: &str, payload: &Value) -> std::io::Result<()> {
    let line = json!({ "ts": now_ms(), "event": event, "payload": payload });
    append_line(dir, EVENTS_FILE, &line)
}

/// Replace `status.json` atomically and log the statusLine to `statusline.jsonl`.
pub fn write_status(dir: &Path, status: &Value) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{STATUS_FILE}.{}.tmp", std::process::id()));
    fs::write(&tmp, serde_json::to_string(status).unwrap_or_default())?;
    if let Err(e) = fs::rename(&tmp, dir.join(STATUS_FILE)) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    let line = json!({ "ts": now_ms(), "event": "statusline", "payload": status });
    append_line(dir, STATUSLINE_LOG, &line)
}

/// Newest modification time of any file directly inside `dir` (or the dir itself).
fn newest_mtime(dir: &Path) -> Option<SystemTime> {
    let mut newest = fs::metadata(dir).and_then(|m| m.modified()).ok();
    for e in fs::read_dir(dir).ok()?.flatten() {
        if let Ok(t) = e.metadata().and_then(|m| m.modified()) {
            newest = Some(newest.map_or(t, |n| n.max(t)));
        }
    }
    newest
}

/// Remove session folders whose newest file is older than `max_age`. Returns how many.
pub fn cleanup_old(sessions_dir: &Path, max_age: Duration) -> usize {
    let Ok(rd) = fs::read_dir(sessions_dir) else { return 0 };
    let mut removed = 0;
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        let old = newest_mtime(&p)
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age > max_age);
        if old && fs::remove_dir_all(&p).is_ok() {
            removed += 1;
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_are_one_line_each() {
        let d = tempfile::tempdir().unwrap();
        append_event(d.path(), "Stop", &json!({"a": "multi\nline"})).unwrap();
        append_event(d.path(), "PreCompact", &json!({})).unwrap();
        let text = fs::read_to_string(d.path().join(EVENTS_FILE)).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        let v: Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(v["event"], "Stop");
        assert_eq!(v["payload"]["a"], "multi\nline");
        assert!(v["ts"].as_i64().unwrap() > 1_600_000_000_000);
    }

    #[test]
    fn parallel_appends_do_not_interleave() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().to_path_buf();
        let big = "y".repeat(8000);
        let hs: Vec<_> = (0..8)
            .map(|i| {
                let (p, big) = (path.clone(), big.clone());
                std::thread::spawn(move || {
                    for _ in 0..25 {
                        append_event(&p, "E", &json!({"i": i, "big": big})).unwrap();
                    }
                })
            })
            .collect();
        for h in hs {
            h.join().unwrap();
        }
        let text = fs::read_to_string(path.join(EVENTS_FILE)).unwrap();
        assert_eq!(text.lines().count(), 200);
        assert!(text.lines().all(|l| serde_json::from_str::<Value>(l).is_ok()));
    }

    #[test]
    fn status_replaces_and_logs() {
        let d = tempfile::tempdir().unwrap();
        write_status(d.path(), &json!({"n": 1})).unwrap();
        write_status(d.path(), &json!({"n": 2})).unwrap();
        let v: Value = serde_json::from_str(&fs::read_to_string(d.path().join(STATUS_FILE)).unwrap()).unwrap();
        assert_eq!(v["n"], 2);
        assert_eq!(fs::read_to_string(d.path().join(STATUSLINE_LOG)).unwrap().lines().count(), 2);
        // no temp files left behind
        let names: Vec<_> = fs::read_dir(d.path()).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(names.len(), 2, "{names:?}");
    }

    #[test]
    fn cleanup_removes_only_stale_sessions() {
        let d = tempfile::tempdir().unwrap();
        append_event(&d.path().join("fresh"), "Stop", &json!({})).unwrap();
        append_event(&d.path().join("stale"), "Stop", &json!({})).unwrap();
        // max_age zero makes everything stale; a huge max_age keeps everything.
        assert_eq!(cleanup_old(d.path(), MAX_AGE), 0);
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(cleanup_old(d.path(), Duration::from_millis(1)), 2);
        assert!(!d.path().join("stale").exists());
    }
}
