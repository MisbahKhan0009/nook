//! `gh auth login --web` as a streaming process. A trait so tests feed canned lines and never
//! start `gh`; the real runner pipes stdin (so gh never waits on a console) and reads both
//! output streams line by line.

use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

use crate::github::create::login_args;
use crate::github::gh::pump;

/// Device codes expire after 15 minutes; stop waiting a little after that.
const MAX_WAIT: Duration = Duration::from_secs(16 * 60);

pub trait Login: Send + Sync {
    /// Run the login, calling `on_line` for each output line. `cancel` set to true stops it.
    /// Returns the exit status.
    fn run(&self, on_line: &mut dyn FnMut(&str), cancel: &AtomicBool) -> Result<i32>;
}

/// The real `gh`.
pub struct RealLogin;

impl Login for RealLogin {
    fn run(&self, on_line: &mut dyn FnMut(&str), cancel: &AtomicBool) -> Result<i32> {
        let mut cmd = Command::new("gh");
        cmd.args(login_args()).env("NO_COLOR", "1");
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut child = cmd.spawn().context("cannot start gh (is the GitHub CLI installed?)")?;
        let mut stdin = child.stdin.take().context("no stdin")?;
        let (tx, rx) = mpsc::channel();
        let so = child.stdout.take().context("no stdout")?;
        let se = child.stderr.take().context("no stderr")?;
        let (tx2, tx3) = (tx.clone(), tx);
        let readers = [std::thread::spawn(move || pump(so, &tx2)), std::thread::spawn(move || pump(se, &tx3))];
        let start = Instant::now();
        let mut pressed = false;
        loop {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(line) => {
                    on_line(&line);
                    // gh asks "Press Enter to open github.com" right after the code line.
                    if !pressed && line.contains("one-time code") {
                        pressed = true;
                        let _ = stdin.write_all(b"\n");
                        let _ = stdin.flush();
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            if cancel.load(Ordering::SeqCst) || start.elapsed() > MAX_WAIT {
                let _ = child.kill();
                let _ = child.wait();
                for r in readers {
                    let _ = r.join();
                }
                if cancel.load(Ordering::SeqCst) {
                    bail!("cancelled");
                }
                bail!("timed out waiting for approval");
            }
        }
        for r in readers {
            let _ = r.join();
        }
        drop(stdin);
        Ok(child.wait()?.code().unwrap_or(-1))
    }
}

/// Never signs in: headless snapshots.
pub struct NoLogin;

impl Login for NoLogin {
    fn run(&self, _: &mut dyn FnMut(&str), _: &AtomicBool) -> Result<i32> {
        bail!("gh is not available here")
    }
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::sync::Mutex;

    /// Prints `lines`, then exits with `status`.
    pub struct FakeLogin {
        pub lines: Vec<String>,
        pub status: i32,
        pub runs: Mutex<u32>,
    }

    impl FakeLogin {
        pub fn new(lines: &[&str], status: i32) -> Self {
            FakeLogin { lines: lines.iter().map(|l| l.to_string()).collect(), status, runs: Mutex::new(0) }
        }
    }

    impl Login for FakeLogin {
        fn run(&self, on_line: &mut dyn FnMut(&str), _: &AtomicBool) -> Result<i32> {
            *self.runs.lock().unwrap() += 1;
            for l in &self.lines {
                on_line(l);
            }
            Ok(self.status)
        }
    }
}
