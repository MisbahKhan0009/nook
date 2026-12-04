//! Open a file in an external editor. nook is not an editor.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

/// Split a command line on spaces, honoring single and double quotes.
/// Backslashes stay literal so Windows paths survive.
pub fn split_command(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut any = false;
    for ch in s.chars() {
        match (quote, ch) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') => {
                quote = Some(ch);
                any = true;
            }
            (None, c) if c.is_whitespace() => {
                if any || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            (None, c) => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// First match for `name` on PATH (tries `.exe`, `.cmd`, `.bat` on Windows).
fn which(name: &str) -> Option<PathBuf> {
    let exts: &[&str] = if cfg!(windows) { &[".exe", ".cmd", ".bat"] } else { &[""] };
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        for ext in exts {
            let p = dir.join(format!("{name}{ext}"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Run `program args... path` detached, without waiting on it.
fn spawn_detached(program: &Path, args: &[String], path: &Path, console: bool) -> Result<()> {
    let is_script = program
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"));
    let mut cmd = if cfg!(windows) && is_script {
        // .cmd shims (code.cmd) can't be started directly by CreateProcess.
        let mut c = Command::new("cmd");
        c.arg("/C").arg(program);
        c
    } else {
        Command::new(program)
    };
    cmd.args(args).arg(path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // A TUI editor from $EDITOR needs its own console; scripts and GUIs must not flash one.
        cmd.creation_flags(if console && !is_script { 0x0000_0010 } else { 0x0800_0000 });
    }
    #[cfg(not(windows))]
    let _ = console;
    let mut child = cmd.spawn().with_context(|| format!("starting {}", program.display()))?;
    // Reap it in the background so it never lingers as a zombie.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// `$EDITOR` (shell-split), else `code` on PATH, else notepad (Windows) / xdg-open.
pub fn open_in_editor(path: &Path) -> Result<()> {
    if let Ok(ed) = std::env::var("EDITOR") {
        let parts = split_command(&ed);
        if let Some((prog, args)) = parts.split_first() {
            let prog = which(prog).unwrap_or_else(|| PathBuf::from(prog));
            return spawn_detached(&prog, args, path, true);
        }
    }
    if let Some(code) = which("code") {
        return spawn_detached(&code, &[], path, false);
    }
    if cfg!(windows) {
        return spawn_detached(Path::new("notepad"), &[], path, false);
    }
    if let Some(open) = which("xdg-open") {
        return spawn_detached(&open, &[], path, false);
    }
    bail!("no editor found: set $EDITOR or install VS Code")
}
