//! Running git for the review backend: no console window, stdin null (or a pipe), never a prompt.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result};

/// What a git run produced.
pub struct Out {
    pub ok: bool,
    pub stdout: Vec<u8>,
    pub stderr: String,
}

impl Out {
    pub fn stdout_str(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    /// stderr, or stdout when git said nothing on stderr (hooks often print there).
    pub fn message(&self) -> String {
        let err = self.stderr.trim();
        if err.is_empty() { self.stdout_str().trim().to_string() } else { err.to_string() }
    }

    /// stdout and stderr together, for showing a command's output.
    pub fn combined(&self) -> String {
        let (o, e) = (self.stdout_str(), self.stderr.trim());
        let both = if e.is_empty() { o } else { format!("{}\n{e}", o.trim_end()) };
        both.trim().to_string()
    }
}

/// Run `git -C repo args`, feeding `stdin` when given. Err only when git cannot be started.
pub fn run(repo: &Path, args: &[&str], stdin: Option<&[u8]>) -> Result<Out> {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(repo).args(args);
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    cmd.stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() });
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().context("cannot run git (is it installed and on PATH?)")?;
    if let (Some(data), Some(mut pipe)) = (stdin, child.stdin.take()) {
        // A broken pipe means git exited early; its own error is read below.
        let _ = pipe.write_all(data);
    }
    let out = child.wait_with_output().context("waiting for git")?;
    Ok(Out {
        ok: out.status.success(),
        stdout: out.stdout,
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    })
}

/// Like `run`, but a failing git becomes an error carrying its message.
pub fn run_ok(repo: &Path, args: &[&str], stdin: Option<&[u8]>) -> Result<Out> {
    let out = run(repo, args, stdin)?;
    if !out.ok {
        anyhow::bail!("git {}: {}", args.first().unwrap_or(&""), out.message());
    }
    Ok(out)
}

/// The top folder of the work tree containing `repo`.
pub fn toplevel(repo: &Path) -> Result<PathBuf> {
    let out = run_ok(repo, &["rev-parse", "--show-toplevel"], None)?;
    Ok(PathBuf::from(out.stdout_str().trim()))
}

/// Whether git is installed (tests skip when it is not).
#[cfg(test)]
pub fn available() -> bool {
    Command::new("git").arg("--version").output().is_ok()
}
