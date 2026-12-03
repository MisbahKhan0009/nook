//! Background-process worker: polls `~/.nook/bg/*.json` every 150 ms for one pane and tails
//! the log of the selected process. Events are sent only when something changed.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use super::AppEvent;
use crate::bg::store::{self, BgProc, LogEntry, LogTail};

const POLL: Duration = Duration::from_millis(150);

/// The process whose log the worker tails; set by the app.
pub type Selected = Arc<Mutex<Option<String>>>;

/// Which of `procs` still have a live pid (finished ones are not asked).
pub fn alive_flags(procs: &[BgProc]) -> Vec<bool> {
    procs.iter().map(|p| p.ended_ms.is_none() && store::pid_alive(p.pid)).collect()
}

/// Start the poller for `pane`; it ends when `gen_cell` no longer equals `gen_now` (Claude
/// restarted) or the app is gone.
pub fn spawn(dir: PathBuf, pane: String, gen_cell: Arc<AtomicU64>, gen_now: u64, selected: Selected, tx: Sender<AppEvent>) {
    thread::spawn(move || {
        let mut last: Option<(Vec<BgProc>, Vec<bool>)> = None;
        let mut tail = LogTail::default();
        let mut tailing: Option<String> = None;
        loop {
            if gen_cell.load(Ordering::Acquire) != gen_now {
                return;
            }
            let procs = store::list(&dir, Some(&pane));
            let alive = alive_flags(&procs);
            if last.as_ref().is_none_or(|(p, a)| *p != procs || *a != alive) {
                last = Some((procs.clone(), alive));
                if tx.send(AppEvent::Bg(procs)).is_err() {
                    return;
                }
            }
            let want = selected.lock().ok().and_then(|g| g.clone());
            if want != tailing {
                tail = LogTail::default();
                tailing = want;
                if let Some(id) = &tailing {
                    let entries = tail.read_new(&dir.join(format!("{id}.log")));
                    if tx.send(AppEvent::BgLog { id: id.clone(), reset: true, entries }).is_err() {
                        return;
                    }
                }
            } else if let Some(id) = &tailing {
                let entries = tail.read_new(&dir.join(format!("{id}.log")));
                if !entries.is_empty() && tx.send(AppEvent::BgLog { id: id.clone(), reset: false, entries }).is_err() {
                    return;
                }
            }
            thread::sleep(POLL);
        }
    });
}

/// Read a whole bg folder once (headless snapshots): every process, all marked alive unless
/// they ended, and the log of the first one.
pub fn load_dir(dir: &Path) -> (Vec<BgProc>, Vec<bool>, Option<(String, Vec<LogEntry>)>) {
    let procs = store::list(dir, None);
    let alive = procs.iter().map(|p| p.ended_ms.is_none()).collect();
    let log = procs.first().map(|p| (p.id.clone(), LogTail::default().read_new(&dir.join(format!("{}.log", p.id)))));
    (procs, alive, log)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn meta(id: &str, pane: &str, ended: Option<i64>) -> BgProc {
        BgProc {
            id: id.into(),
            pane: pane.into(),
            cmd: "x".into(),
            by: "main".into(),
            pid: 1,
            cwd: String::new(),
            started_ms: 10,
            ended_ms: ended,
            exit_code: ended.map(|_| 0),
            port: None,
        }
    }

    #[test]
    fn worker_sends_on_change_only_and_tails_the_selected_log() {
        let d = tempfile::tempdir().unwrap();
        store::write_meta(d.path(), &meta("a", "p1", Some(20))).unwrap();
        store::write_meta(d.path(), &meta("other", "p2", Some(20))).unwrap();
        std::fs::write(d.path().join("a.log"), "5\to\thello\n").unwrap();
        let (tx, rx) = mpsc::channel();
        let gen_cell = Arc::new(AtomicU64::new(1));
        let selected: Selected = Arc::new(Mutex::new(Some("a".into())));
        spawn(d.path().to_path_buf(), "p1".into(), gen_cell.clone(), 1, selected, tx);
        let wait = Duration::from_secs(3);
        let AppEvent::Bg(procs) = rx.recv_timeout(wait).unwrap() else { panic!("want Bg") };
        assert_eq!(procs.len(), 1);
        let AppEvent::BgLog { id, reset, entries } = rx.recv_timeout(wait).unwrap() else { panic!("want BgLog") };
        assert_eq!((id.as_str(), reset, entries.len()), ("a", true, 1));
        assert_eq!(entries[0].text, "hello");
        // Nothing changed: silence. Then an appended line arrives alone.
        assert!(rx.recv_timeout(Duration::from_millis(400)).is_err());
        let mut f = std::fs::OpenOptions::new().append(true).open(d.path().join("a.log")).unwrap();
        std::io::Write::write_all(&mut f, b"6\te\toops\n").unwrap();
        let AppEvent::BgLog { reset, entries, .. } = rx.recv_timeout(wait).unwrap() else { panic!("want BgLog") };
        assert!(!reset && entries[0].stderr && entries[0].text == "oops");
        // A new process shows up as a Bg event.
        store::write_meta(d.path(), &meta("b", "p1", Some(30))).unwrap();
        let AppEvent::Bg(procs) = rx.recv_timeout(wait).unwrap() else { panic!("want Bg") };
        assert_eq!(procs.len(), 2);
        // A newer generation stops the worker (its channel closes).
        gen_cell.store(2, Ordering::Release);
        assert!(matches!(rx.recv_timeout(Duration::from_secs(1)), Err(mpsc::RecvTimeoutError::Disconnected)));
    }

    #[test]
    fn load_dir_reads_procs_and_first_log() {
        let d = tempfile::tempdir().unwrap();
        store::write_meta(d.path(), &meta("a", "p", None)).unwrap();
        std::fs::write(d.path().join("a.log"), "1\to\tx\n").unwrap();
        let (procs, alive, log) = load_dir(d.path());
        assert_eq!((procs.len(), alive), (1, vec![true]));
        assert_eq!(log.unwrap().1.len(), 1);
    }
}
