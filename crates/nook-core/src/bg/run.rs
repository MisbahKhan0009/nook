//! `nook run`: runs a command Claude Code asked to start in the background, mirrors its
//! output to our own stdout/stderr (Claude still reads it) and to `<id>.log`, records
//! `<id>.json`, and forwards text appended to `<id>.in` to the child's stdin.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, bail};

use super::job::{self, Job};
use super::store::{self, BgProc};
use crate::paths;

/// What to run and who asked.
pub struct RunOpts {
    pub dir: PathBuf,
    pub pane: String,
    pub by: String,
    pub cmd: String,
}

/// Entry point for the `run` subcommand; returns the child's exit code.
pub fn run_cli(pane: Option<String>, by: String, cmd: Vec<String>) -> Result<i32> {
    if cmd.is_empty() {
        bail!("nothing to run: nook run [--pane ID] [--by WHO] -- <command>");
    }
    let pane = match pane {
        Some(p) => paths::valid_pane_id(&p).context("bad --pane")?,
        None => String::new(),
    };
    run_core(&RunOpts { dir: paths::bg_dir(), pane, by, cmd: cmd.join(" ") })
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn new_id() -> String {
    format!("{:x}-{:x}", now_ms(), std::process::id())
}

/// The WSL launchers (`System32\bash.exe`, `WindowsApps\bash.exe`) are not a usable bash.
fn is_wsl_stub(dir: &std::path::Path) -> bool {
    let d = dir.to_string_lossy().to_ascii_lowercase();
    d.contains("\\windows\\system32") || d.contains("\\windowsapps")
}

/// Git for Windows' bash next to a `git.exe` (`<Git>\cmd\git.exe` -> `<Git>\bin\bash.exe`).
fn git_bash_from(git_dir: &std::path::Path) -> Option<PathBuf> {
    let root = git_dir.parent()?;
    ["bin/bash.exe", "usr/bin/bash.exe"].iter().map(|r| root.join(r)).find(|p| p.is_file())
}

/// First usable `bash` on PATH: Git Bash found through `git.exe` first, never a WSL stub.
fn bash_on_path() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let dirs: Vec<PathBuf> = std::env::split_paths(&path).collect();
    if cfg!(windows)
        && let Some(b) = dirs.iter().filter(|d| d.join("git.exe").is_file()).find_map(|d| git_bash_from(d))
    {
        return Some(b);
    }
    for dir in dirs.iter().filter(|d| !is_wsl_stub(d)) {
        for name in ["bash.exe", "bash"] {
            let p = dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// `CLAUDE_CODE_GIT_BASH_PATH` if it points at a file, else bash on PATH.
pub fn find_bash() -> Option<PathBuf> {
    std::env::var_os("CLAUDE_CODE_GIT_BASH_PATH").map(PathBuf::from).filter(|p| p.is_file()).or_else(bash_on_path)
}

/// The shell Claude Code itself would use: its Git Bash, else bash on PATH, else cmd.
fn shell_command(cmd: &str) -> Command {
    if let Some(bash) = find_bash() {
        let mut c = Command::new(bash);
        c.arg("-c").arg(cmd);
        return c;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new("cmd");
        c.arg("/C").raw_arg(cmd);
        c
    }
    #[cfg(not(windows))]
    {
        let mut c = Command::new("sh");
        c.arg("-c").arg(cmd);
        c
    }
}

/// Look for a local port in one output line (first match wins).
pub fn detect_port(line: &str) -> Option<u16> {
    let l = line.to_ascii_lowercase();
    for (needle, min_digits) in [("localhost:", 2), ("127.0.0.1:", 2), ("0.0.0.0:", 2), ("port ", 2), ("port:", 2)] {
        if let Some(i) = l.find(needle)
            && let Some(p) = digits_at(&l[i + needle.len()..], min_digits)
        {
            return Some(p);
        }
    }
    // ":3000/" with no host before it.
    let b = l.as_bytes();
    for (i, &c) in b.iter().enumerate() {
        if c == b':' && let Some(p) = digits_at(&l[i + 1..], 4) {
            let end = i + 1 + p.to_string().len();
            if b.get(end) == Some(&b'/') {
                return Some(p);
            }
        }
    }
    None
}

fn digits_at(s: &str, min: usize) -> Option<u16> {
    let n = s.bytes().take_while(u8::is_ascii_digit).count();
    if n < min || n > 5 {
        return None;
    }
    s[..n].parse::<u16>().ok().filter(|&p| p > 0)
}

/// Run to completion, tee output, keep the meta file current. Returns the exit code.
pub fn run_core(o: &RunOpts) -> Result<i32> {
    let id = new_id();
    let mut cmd = shell_command(&o.cmd);
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    job::prepare(&mut cmd);
    let mut child = cmd.spawn().context("spawn shell")?;
    let job = Job::new();
    if let Some(j) = &job {
        j.assign(&child);
    }
    let meta = Arc::new(Mutex::new(BgProc {
        id: id.clone(),
        pane: o.pane.clone(),
        cmd: o.cmd.clone(),
        by: o.by.clone(),
        pid: child.id(),
        cwd: std::env::current_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
        started_ms: now_ms(),
        ended_ms: None,
        exit_code: None,
        port: None,
    }));
    store::write_meta(&o.dir, &meta.lock().unwrap())?;

    let log = Arc::new(Mutex::new(
        std::fs::OpenOptions::new().create(true).append(true).open(o.dir.join(format!("{id}.log")))?,
    ));
    let out = child.stdout.take().context("stdout")?;
    let err = child.stderr.take().context("stderr")?;
    let t_out = pump(out, false, &log, &meta, &o.dir);
    let t_err = pump(err, true, &log, &meta, &o.dir);

    let stop = Arc::new(AtomicBool::new(false));
    let t_in = child.stdin.take().map(|stdin| forward_input(stdin, o.dir.join(format!("{id}.in")), stop.clone()));

    let status = child.wait()?;
    let _ = t_out.join();
    let _ = t_err.join();
    stop.store(true, Ordering::Relaxed);
    if let Some(t) = t_in {
        let _ = t.join();
    }
    let code = status.code();
    {
        let mut m = meta.lock().unwrap();
        m.ended_ms = Some(now_ms());
        m.exit_code = code;
        store::write_meta(&o.dir, &m)?;
    }
    drop(job);
    Ok(code.unwrap_or(1))
}

/// Copy one pipe line by line to our own stream and the log; note the first port seen.
fn pump(
    pipe: impl Read + Send + 'static,
    is_err: bool,
    log: &Arc<Mutex<std::fs::File>>,
    meta: &Arc<Mutex<BgProc>>,
    dir: &Path,
) -> std::thread::JoinHandle<()> {
    let (log, meta, dir) = (log.clone(), meta.clone(), dir.to_path_buf());
    std::thread::spawn(move || {
        let mut r = BufReader::new(pipe);
        let mut buf = Vec::new();
        while r.read_until(b'\n', &mut buf).unwrap_or(0) > 0 {
            if is_err {
                let mut s = std::io::stderr().lock();
                let _ = s.write_all(&buf).and_then(|_| s.flush());
            } else {
                let mut s = std::io::stdout().lock();
                let _ = s.write_all(&buf).and_then(|_| s.flush());
            }
            let text = String::from_utf8_lossy(&buf);
            let text = text.trim_end_matches(['\n', '\r']);
            let entry = format!("{}\t{}\t{}\n", now_ms(), if is_err { 'e' } else { 'o' }, text);
            let _ = log.lock().unwrap().write_all(entry.as_bytes());
            if let Some(port) = detect_port(text) {
                let mut m = meta.lock().unwrap();
                if m.port.is_none() {
                    m.port = Some(port);
                    let _ = store::write_meta(&dir, &m);
                }
            }
            buf.clear();
        }
    })
}

/// Poll `<id>.in` every 100 ms and write newly appended bytes to the child's stdin.
fn forward_input(
    mut stdin: std::process::ChildStdin,
    path: PathBuf,
    stop: Arc<AtomicBool>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut offset = 0usize;
        while !stop.load(Ordering::Relaxed) {
            if let Ok(bytes) = std::fs::read(&path)
                && bytes.len() > offset
            {
                if stdin.write_all(&bytes[offset..]).and_then(|_| stdin.flush()).is_err() {
                    return;
                }
                offset = bytes.len();
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bg::store::{BgState, LogTail};

    #[test]
    fn ports_are_detected() {
        assert_eq!(detect_port("  Local: http://localhost:3000/"), Some(3000));
        assert_eq!(detect_port("listening on 127.0.0.1:8080"), Some(8080));
        assert_eq!(detect_port("Server running on port 5173"), Some(5173));
        assert_eq!(detect_port("see https://example:4321/x"), Some(4321));
        assert_eq!(detect_port("done in 12:30"), None);
        assert_eq!(detect_port("nothing here"), None);
    }

    #[test]
    fn wsl_stubs_are_skipped() {
        assert!(is_wsl_stub(std::path::Path::new(r"C:\WINDOWS\system32")));
        assert!(is_wsl_stub(std::path::Path::new(r"C:\Users\x\AppData\Local\Microsoft\WindowsApps")));
        assert!(!is_wsl_stub(std::path::Path::new(r"C:\Program Files\Git\usr\bin")));
    }

    #[test]
    fn git_bash_found_next_to_git() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("cmd")).unwrap();
        std::fs::create_dir_all(d.path().join("bin")).unwrap();
        std::fs::write(d.path().join("bin").join("bash.exe"), "").unwrap();
        assert_eq!(git_bash_from(&d.path().join("cmd")), Some(d.path().join("bin/bash.exe")));
        // On this machine, whatever bash is picked must not be a WSL launcher.
        if let Some(b) = find_bash() {
            assert!(!is_wsl_stub(b.parent().unwrap()), "{b:?}");
        }
    }

    #[test]
    fn runs_a_command_end_to_end() {
        let d = tempfile::tempdir().unwrap();
        let o = RunOpts {
            dir: d.path().to_path_buf(),
            pane: "pane1".into(),
            by: "main".into(),
            cmd: "echo hi localhost:4000 && echo oops 1>&2 && exit 3".into(),
        };
        let code = run_core(&o).unwrap();
        assert_eq!(code, 3);
        let procs = store::list(d.path(), Some("pane1"));
        assert_eq!(procs.len(), 1);
        let p = &procs[0];
        assert_eq!((p.exit_code, p.port), (Some(3), Some(4000)));
        assert!(p.ended_ms.is_some() && p.started_ms <= p.ended_ms.unwrap());
        assert_eq!(p.state(false), BgState::Exited(3));
        let mut t = LogTail::default();
        let entries = t.read_new(&d.path().join(format!("{}.log", p.id)));
        assert!(entries.iter().any(|e| !e.stderr && e.text.starts_with("hi localhost:4000")));
        assert!(entries.iter().any(|e| e.stderr && e.text.starts_with("oops")));
        assert!(entries.iter().all(|e| e.ts_ms > 0));
    }

    #[test]
    fn typed_input_reaches_the_child() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().to_path_buf();
        // Only run where bash exists; `read` is the portable way to wait for stdin.
        if find_bash().is_none() {
            return;
        }
        let o = RunOpts { dir: dir.clone(), pane: String::new(), by: "main".into(), cmd: "read x; echo got-$x".into() };
        let t = std::thread::spawn(move || run_core(&o).unwrap());
        let id = loop {
            if let Some(p) = store::list(&dir, None).first() {
                break p.id.clone();
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        store::send_input(&dir, &id, "abc\n").unwrap();
        assert_eq!(t.join().unwrap(), 0);
        let mut tail = LogTail::default();
        let e = tail.read_new(&dir.join(format!("{id}.log")));
        assert!(e.iter().any(|e| e.text == "got-abc"));
    }
}
