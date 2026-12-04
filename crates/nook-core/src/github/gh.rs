//! The `gh` runner: a trait so tests can inject canned output, plus the real process runner.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

/// How long one `gh` call may run before it is killed.
const TIMEOUT: Duration = Duration::from_secs(60);

/// What a `gh` run produced. `status` is -1 when the process had no exit code.
#[derive(Debug, Clone, Default)]
pub struct Output {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
}

impl Output {
    pub fn ok(&self) -> bool {
        self.status == 0
    }

    /// stderr, or stdout when gh said nothing on stderr; for showing gh's own error.
    pub fn message(&self) -> String {
        let err = self.stderr.trim();
        if err.is_empty() { self.stdout.trim().to_string() } else { err.to_string() }
    }
}

/// Runs `gh` with arguments and extra environment variables.
pub trait Gh {
    fn run(&self, args: &[&str], env: &[(&str, &str)]) -> Result<Output>;
}

/// The real runner: no console window, stdin null, 60 s timeout.
pub struct RealGh;

fn command(args: &[String], cwd: Option<&Path>, env: &[(&str, &str)]) -> Command {
    let mut cmd = Command::new("gh");
    cmd.args(args).envs(env.iter().copied());
    cmd.env("GH_PROMPT_DISABLED", "1").env("NO_COLOR", "1");
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

fn drain(mut r: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = r.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    })
}

impl Gh for RealGh {
    fn run(&self, args: &[&str], env: &[(&str, &str)]) -> Result<Output> {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        let mut child = command(&args, None, env).spawn().context("cannot start gh")?;
        let out = drain(child.stdout.take().context("no stdout")?);
        let err = drain(child.stderr.take().context("no stderr")?);
        let start = Instant::now();
        let status = loop {
            if let Some(s) = child.try_wait()? {
                break s;
            }
            if start.elapsed() > TIMEOUT {
                let _ = child.kill();
                let _ = child.wait();
                bail!("gh timed out after {} s", TIMEOUT.as_secs());
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        Ok(Output {
            status: status.code().unwrap_or(-1),
            stdout: out.join().unwrap_or_default(),
            stderr: err.join().unwrap_or_default(),
        })
    }
}

/// Split a byte stream into lines on `\r` and `\n` (gh progress rewrites one line with `\r`).
pub fn pump(mut r: impl Read, tx: &mpsc::Sender<String>) {
    let (mut buf, mut line) = ([0u8; 1024], Vec::new());
    let flush = |line: &mut Vec<u8>| {
        if !line.is_empty() {
            let _ = tx.send(String::from_utf8_lossy(line).into_owned());
            line.clear();
        }
    };
    while let Ok(n) = r.read(&mut buf) {
        if n == 0 {
            break;
        }
        for &b in &buf[..n] {
            if b == b'\r' || b == b'\n' { flush(&mut line) } else { line.push(b) }
        }
    }
    flush(&mut line);
}

/// Run `gh args` in `cwd`, calling `on_line` for every output line (stdout and stderr, split on
/// `\r` and `\n`) as it arrives. No timeout (a clone can be long). Returns the exit status.
pub fn run_streaming(
    args: &[String],
    cwd: &Path,
    env: &[(&str, &str)],
    mut on_line: impl FnMut(&str),
) -> Result<i32> {
    let mut child = command(args, Some(cwd), env).spawn().context("cannot start gh")?;
    let (tx, rx) = mpsc::channel();
    let so = child.stdout.take().context("no stdout")?;
    let se = child.stderr.take().context("no stderr")?;
    let (tx2, tx3) = (tx.clone(), tx);
    let readers = [
        std::thread::spawn(move || pump(so, &tx2)),
        std::thread::spawn(move || pump(se, &tx3)),
    ];
    for line in rx {
        on_line(&line);
    }
    for r in readers {
        let _ = r.join();
    }
    Ok(child.wait()?.code().unwrap_or(-1))
}

#[cfg(any(test, feature = "test-support"))]
pub mod fake {
    use super::*;
    use std::sync::Mutex;

    /// One recorded call: joined args and the env pairs.
    pub type Call = (String, Vec<(String, String)>);

    /// Canned runner: the first rule whose key the joined args start with answers.
    #[derive(Default)]
    pub struct FakeGh {
        rules: Vec<(String, Output)>,
        calls: Mutex<Vec<Call>>,
    }

    impl FakeGh {
        pub fn new() -> Self {
            Self::default()
        }

        pub fn on(mut self, prefix: &str, status: i32, stdout: &str) -> Self {
            let out = Output { status, stdout: stdout.into(), stderr: String::new() };
            self.rules.push((prefix.into(), out));
            self
        }

        pub fn on_err(mut self, prefix: &str, stderr: &str) -> Self {
            let out = Output { status: 1, stdout: String::new(), stderr: stderr.into() };
            self.rules.push((prefix.into(), out));
            self
        }

        pub fn call_log(&self) -> Vec<Call> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl Gh for FakeGh {
        fn run(&self, args: &[&str], env: &[(&str, &str)]) -> Result<Output> {
            let joined = args.join(" ");
            let env = env.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            self.calls.lock().unwrap().push((joined.clone(), env));
            match self.rules.iter().find(|(p, _)| joined.starts_with(p.as_str())) {
                Some((_, out)) => Ok(out.clone()),
                None => bail!("fake gh: no canned output for `{joined}`"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pump_splits_on_cr_and_lf() {
        let (tx, rx) = mpsc::channel();
        pump(&b"Cloning into 'x'...\nReceiving 10%\rReceiving 50%\r\nDone"[..], &tx);
        drop(tx);
        let lines: Vec<String> = rx.iter().collect();
        assert_eq!(lines, ["Cloning into 'x'...", "Receiving 10%", "Receiving 50%", "Done"]);
    }

    #[test]
    fn message_prefers_stderr() {
        let o = Output { status: 1, stdout: "out".into(), stderr: " bad \n".into() };
        assert_eq!(o.message(), "bad");
        let o = Output { status: 1, stdout: " out\n".into(), stderr: String::new() };
        assert_eq!(o.message(), "out");
    }
}
