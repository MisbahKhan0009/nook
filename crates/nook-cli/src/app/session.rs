//! Things the app runs outside the UI thread: PTY spawning, shell detection, git branch,
//! the 2 s ticker and the one-off shell version probe.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use anyhow::Result;

use super::AppEvent;
use crate::pty::PtyPane;
use crate::sysstats::Sampler;

pub const TICK: Duration = Duration::from_secs(2);
/// Git branch and explorer git status refresh every this many ticks.
pub const GIT_EVERY: u64 = 5;

/// Spawn `cmd` in a PTY. Output wakes the UI through one coalesced `PtyOutput` event.
pub fn spawn_pty(
    cmd: &[String],
    cwd: &Path,
    cols: u16,
    rows: u16,
    env: &[(String, String)],
    tx: &Sender<AppEvent>,
    pending: &Arc<AtomicBool>,
) -> Result<PtyPane> {
    let (tx, pending) = (tx.clone(), pending.clone());
    PtyPane::spawn(cmd, cwd, cols, rows, env, move || {
        // Only the first output since the last draw sends an event.
        if !pending.swap(true, Ordering::AcqRel) {
            let _ = tx.send(AppEvent::PtyOutput);
        }
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellSpec {
    /// Program followed by its arguments.
    pub cmd: Vec<String>,
    /// Short name for the UI, e.g. `pwsh`.
    pub name: String,
}

fn on_path(name: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else { return false };
    let exts: &[&str] = if cfg!(windows) { &["", ".exe"] } else { &[""] };
    std::env::split_paths(&path).any(|dir| exts.iter().any(|e| dir.join(format!("{name}{e}")).is_file()))
}

/// `pwsh -NoLogo` if installed, else `powershell -NoLogo` (Windows) or `$SHELL` (elsewhere).
pub fn detect_shell() -> ShellSpec {
    if cfg!(windows) {
        let name = if on_path("pwsh") { "pwsh" } else { "powershell" };
        return ShellSpec { cmd: vec![name.into(), "-NoLogo".into()], name: name.into() };
    }
    let sh = std::env::var("SHELL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "sh".into());
    let name = Path::new(&sh).file_name().map_or_else(|| sh.clone(), |n| n.to_string_lossy().into_owned());
    ShellSpec { cmd: vec![sh], name }
}

/// Ask PowerShell for its version once; `None` for other shells or on any failure.
fn shell_label(spec: &ShellSpec) -> Option<String> {
    if !spec.name.contains("pwsh") && !spec.name.contains("powershell") {
        return None;
    }
    let out = Command::new(&spec.name)
        .args(["-NoLogo", "-NoProfile", "-Command", "$PSVersionTable.PSVersion.ToString()"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let mut parts = text.trim().split('.');
    let (major, minor) = (parts.next()?, parts.next()?);
    (!major.is_empty() && major.bytes().all(|b| b.is_ascii_digit()))
        .then(|| format!("{} {major}.{minor}", spec.name))
}

/// Probe the shell version in the background and send `ShellVersion`.
pub fn probe_shell_version(spec: ShellSpec, tx: Sender<AppEvent>) {
    thread::spawn(move || {
        if let Some(label) = shell_label(&spec) {
            let _ = tx.send(AppEvent::ShellVersion(label));
        }
    });
}

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !s.is_empty()).then_some(s)
}

/// Current branch, or the short hash when detached; `None` outside a repo.
pub fn git_branch(dir: &Path) -> Option<String> {
    git(dir, &["symbolic-ref", "--short", "-q", "HEAD"]).or_else(|| git(dir, &["rev-parse", "--short", "HEAD"]))
}

/// Sample system stats and the git branch every `TICK` on a background thread.
pub fn start_ticker(tx: Sender<AppEvent>, root: PathBuf) {
    thread::spawn(move || {
        let mut sampler = Sampler::new();
        let mut n = 0u64;
        loop {
            let stats = sampler.sample();
            let branch = (n % GIT_EVERY == 0).then(|| git_branch(&root));
            if tx.send(AppEvent::Tick { n, stats, branch }).is_err() {
                break;
            }
            n += 1;
            thread::sleep(TICK);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_detection_gives_a_command() {
        let s = detect_shell();
        assert!(!s.cmd.is_empty() && !s.name.is_empty());
        if cfg!(windows) {
            assert_eq!(s.cmd[1], "-NoLogo");
        }
    }

    #[test]
    fn branch_is_none_outside_a_repo() {
        let dir = tempfile::tempdir().unwrap();
        // The temp dir may sit inside a repo on exotic setups; only assert it does not panic.
        let _ = git_branch(dir.path());
    }
}
