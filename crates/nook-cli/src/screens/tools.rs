//! What the screens run outside the process: `gh` calls and streamed `gh` commands.
//! A trait so tests inject canned output and never touch the real `gh` or the network.

use std::path::Path;

use anyhow::{Result, bail};

use crate::github::gh::{Gh, RealGh, run_streaming};

pub trait Tools: Send + Sync {
    /// One-shot `gh` calls (accounts, owners, repo lists).
    fn gh(&self) -> &dyn Gh;

    /// Run `gh args` in `cwd`, calling `on_line` for every output line. Returns the exit status.
    fn stream(&self, args: &[String], cwd: &Path, env: &[(&str, &str)], on_line: &mut dyn FnMut(&str)) -> Result<i32>;
}

/// The real `gh`.
pub struct RealTools;

impl Tools for RealTools {
    fn gh(&self) -> &dyn Gh {
        &RealGh
    }

    fn stream(&self, args: &[String], cwd: &Path, env: &[(&str, &str)], on_line: &mut dyn FnMut(&str)) -> Result<i32> {
        run_streaming(args, cwd, env, |l| on_line(l))
    }
}

/// Runs nothing: headless snapshots and inert hosts.
pub struct NoTools;

impl Gh for NoTools {
    fn run(&self, _: &[&str], _: &[(&str, &str)]) -> Result<crate::github::gh::Output> {
        bail!("gh is not available here")
    }
}

impl Tools for NoTools {
    fn gh(&self) -> &dyn Gh {
        self
    }

    fn stream(&self, _: &[String], _: &Path, _: &[(&str, &str)], _: &mut dyn FnMut(&str)) -> Result<i32> {
        bail!("gh is not available here")
    }
}

#[cfg(test)]
pub mod fake {
    use std::path::PathBuf;
    use std::sync::Mutex;

    use super::*;
    use crate::github::gh::fake::FakeGh;

    /// Canned `gh` plus a scripted stream: `lines` are fed to `on_line`, then `status` returned.
    pub struct FakeTools {
        pub gh: FakeGh,
        pub lines: Vec<String>,
        pub status: i32,
        pub streams: Mutex<Vec<(Vec<String>, PathBuf)>>,
    }

    impl FakeTools {
        pub fn new(gh: FakeGh) -> Self {
            FakeTools { gh, lines: Vec::new(), status: 0, streams: Mutex::new(Vec::new()) }
        }

        pub fn stream_log(&self) -> Vec<(Vec<String>, PathBuf)> {
            self.streams.lock().unwrap().clone()
        }
    }

    impl Tools for FakeTools {
        fn gh(&self) -> &dyn Gh {
            &self.gh
        }

        fn stream(&self, args: &[String], cwd: &Path, _: &[(&str, &str)], on_line: &mut dyn FnMut(&str)) -> Result<i32> {
            self.streams.lock().unwrap().push((args.to_vec(), cwd.to_path_buf()));
            for l in &self.lines {
                on_line(l);
            }
            Ok(self.status)
        }
    }
}
