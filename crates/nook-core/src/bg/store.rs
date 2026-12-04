//! What the app reads: `<id>.json` meta, `<id>.log` output and `<id>.in` typed input.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

/// One background process, as written by `nook run`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BgProc {
    pub id: String,
    /// Pane that started it; empty for a manual `nook run`.
    #[serde(default)]
    pub pane: String,
    pub cmd: String,
    /// Agent id, or `main`.
    #[serde(default)]
    pub by: String,
    pub pid: u32,
    #[serde(default)]
    pub cwd: String,
    pub started_ms: i64,
    #[serde(default)]
    pub ended_ms: Option<i64>,
    #[serde(default)]
    pub exit_code: Option<i32>,
    #[serde(default)]
    pub port: Option<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BgState {
    Running,
    Exited(i32),
    /// Ended without an exit code, or the wrapper died (killed) and the pid is gone.
    Stopped,
}

impl BgProc {
    /// `alive` is `pid_alive(self.pid)`, passed in so callers can cache it.
    pub fn state(&self, alive: bool) -> BgState {
        match (self.ended_ms, self.exit_code) {
            (Some(_), Some(code)) => BgState::Exited(code),
            (Some(_), None) => BgState::Stopped,
            (None, _) if alive => BgState::Running,
            _ => BgState::Stopped,
        }
    }
}

/// Ids become file names, so keep them to `[A-Za-z0-9_-]`.
pub fn valid_id(id: &str) -> bool {
    (1..=96).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Write the meta file atomically (temp file, then rename).
pub fn write_meta(dir: &Path, p: &BgProc) -> Result<()> {
    if !valid_id(&p.id) {
        bail!("bad bg id");
    }
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{}.json.tmp", p.id));
    fs::write(&tmp, serde_json::to_vec(p)?)?;
    fs::rename(&tmp, dir.join(format!("{}.json", p.id))).context("rename meta")
}

/// All processes (optionally one pane's), newest first. Broken files are skipped.
pub fn list(dir: &Path, pane: Option<&str>) -> Vec<BgProc> {
    let Ok(rd) = fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<BgProc> = rd
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| serde_json::from_slice::<BgProc>(&fs::read(e.path()).ok()?).ok())
        .filter(|p| pane.is_none_or(|want| p.pane == want))
        .collect();
    out.sort_by(|a, b| b.started_ms.cmp(&a.started_ms).then_with(|| b.id.cmp(&a.id)));
    out
}

/// Is a process with this pid still running?
#[cfg(windows)]
pub fn pid_alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: the handle is checked and closed; the exit code is a plain out value.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return false;
        }
        let mut code: u32 = 0;
        let ok = GetExitCodeProcess(h, &mut code);
        CloseHandle(h);
        ok != 0 && code == STILL_ACTIVE as u32
    }
}

#[cfg(not(windows))]
pub fn pid_alive(pid: u32) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Stop the process and everything it started.
pub fn kill(pid: u32) -> Result<()> {
    #[cfg(windows)]
    let status = {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .status()?
    };
    #[cfg(not(windows))]
    let status = std::process::Command::new("kill").args(["-TERM", "--", &format!("-{pid}")]).status()?;
    if !status.success() {
        bail!("could not kill pid {pid}");
    }
    Ok(())
}

/// Queue text for the process's stdin; `nook run` forwards it within 100 ms.
pub fn send_input(dir: &Path, id: &str, text: &str) -> Result<()> {
    if !valid_id(id) {
        bail!("bad bg id");
    }
    let mut f = OpenOptions::new().create(true).append(true).open(dir.join(format!("{id}.in")))?;
    f.write_all(text.as_bytes())?;
    Ok(())
}

/// Delete files in `dir` not modified for `max_age`. Returns how many were removed.
pub fn cleanup_old(dir: &Path, max_age: Duration) -> usize {
    let Ok(rd) = fs::read_dir(dir) else { return 0 };
    let now = SystemTime::now();
    let mut n = 0;
    for e in rd.flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .is_some_and(|age| age > max_age);
        if old && e.path().is_file() && fs::remove_file(e.path()).is_ok() {
            n += 1;
        }
    }
    n
}

/// One line of a process's output.
#[derive(Debug, Clone, PartialEq)]
pub struct LogEntry {
    pub ts_ms: i64,
    pub stderr: bool,
    pub text: String,
}

/// Incremental reader of a `.log` file; keeps a partial last line until it completes.
#[derive(Debug, Default)]
pub struct LogTail {
    pub offset: u64,
    pub pending: Vec<u8>,
}

impl LogTail {
    /// Entries appended since the last call (none if the file is missing).
    pub fn read_new(&mut self, path: &Path) -> Vec<LogEntry> {
        let Ok(mut f) = File::open(path) else { return Vec::new() };
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        if len < self.offset {
            *self = LogTail::default(); // file was replaced
        }
        if f.seek(SeekFrom::Start(self.offset)).is_err() {
            return Vec::new();
        }
        let mut buf = Vec::new();
        if f.read_to_end(&mut buf).is_err() {
            return Vec::new();
        }
        self.offset += buf.len() as u64;
        self.pending.extend_from_slice(&buf);
        let mut out = Vec::new();
        while let Some(nl) = self.pending.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.pending.drain(..=nl).collect();
            out.push(parse_line(&String::from_utf8_lossy(&line[..nl])));
        }
        out
    }
}

fn parse_line(line: &str) -> LogEntry {
    let line = line.strip_suffix('\r').unwrap_or(line);
    let mut it = line.splitn(3, '\t');
    if let (Some(ts), Some(kind), Some(text)) = (it.next(), it.next(), it.next())
        && let Ok(ts_ms) = ts.parse::<i64>()
    {
        return LogEntry { ts_ms, stderr: kind == "e", text: text.to_string() };
    }
    LogEntry { ts_ms: 0, stderr: false, text: line.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc(id: &str, pane: &str, started: i64) -> BgProc {
        BgProc {
            id: id.into(),
            pane: pane.into(),
            cmd: "npm run dev".into(),
            by: "main".into(),
            pid: 1,
            cwd: "C:/x".into(),
            started_ms: started,
            ended_ms: None,
            exit_code: None,
            port: None,
        }
    }

    #[test]
    fn state_rules() {
        let mut p = proc("a", "p", 1);
        assert_eq!(p.state(true), BgState::Running);
        assert_eq!(p.state(false), BgState::Stopped);
        p.ended_ms = Some(5);
        assert_eq!(p.state(true), BgState::Stopped);
        p.exit_code = Some(2);
        assert_eq!(p.state(false), BgState::Exited(2));
    }

    #[test]
    fn list_filters_sorts_and_skips_broken() {
        let d = tempfile::tempdir().unwrap();
        write_meta(d.path(), &proc("a", "p1", 10)).unwrap();
        write_meta(d.path(), &proc("b", "p2", 30)).unwrap();
        write_meta(d.path(), &proc("c", "p1", 20)).unwrap();
        fs::write(d.path().join("bad.json"), "{nope").unwrap();
        fs::write(d.path().join("a.log"), "x").unwrap();
        let all: Vec<_> = list(d.path(), None).into_iter().map(|p| p.id).collect();
        assert_eq!(all, ["b", "c", "a"]);
        let p1: Vec<_> = list(d.path(), Some("p1")).into_iter().map(|p| p.id).collect();
        assert_eq!(p1, ["c", "a"]);
        assert!(list(&d.path().join("missing"), None).is_empty());
        assert!(!d.path().join("a.json.tmp").exists());
    }

    #[test]
    fn log_tail_handles_partial_lines() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("x.log");
        let mut t = LogTail::default();
        assert!(t.read_new(&path).is_empty());
        fs::write(&path, "100\to\thello\n101\te\twor").unwrap();
        let got = t.read_new(&path);
        assert_eq!(got, [LogEntry { ts_ms: 100, stderr: false, text: "hello".into() }]);
        let mut f = OpenOptions::new().append(true).open(&path).unwrap();
        f.write_all(b"ld\t!\r\nplain\n").unwrap();
        let got = t.read_new(&path);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0], LogEntry { ts_ms: 101, stderr: true, text: "world\t!".into() });
        assert_eq!(got[1].text, "plain");
        assert!(t.read_new(&path).is_empty());
    }

    #[test]
    fn input_is_appended_and_ids_are_checked() {
        let d = tempfile::tempdir().unwrap();
        send_input(d.path(), "abc", "one\n").unwrap();
        send_input(d.path(), "abc", "two\n").unwrap();
        assert_eq!(fs::read_to_string(d.path().join("abc.in")).unwrap(), "one\ntwo\n");
        assert!(send_input(d.path(), "../x", "no").is_err());
    }

    #[test]
    fn cleanup_removes_only_old_files() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("a.log"), "x").unwrap();
        assert_eq!(cleanup_old(d.path(), Duration::from_secs(3600)), 0);
        assert!(d.path().join("a.log").exists());
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(cleanup_old(d.path(), Duration::from_millis(5)), 1);
        assert!(!d.path().join("a.log").exists());
    }

    #[test]
    fn pid_alive_and_kill() {
        assert!(pid_alive(std::process::id()));
        #[cfg(windows)]
        let mut c = std::process::Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        #[cfg(not(windows))]
        let mut c = std::process::Command::new("sleep").arg("30").spawn().unwrap();
        let pid = c.id();
        assert!(pid_alive(pid));
        kill(pid).unwrap();
        c.wait().unwrap();
        assert!(!pid_alive(pid));
    }
}
