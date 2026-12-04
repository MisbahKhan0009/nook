//! Step 2: GitHub. Reads the signed-in `gh` accounts (the Phase 5 code, through `System::run`)
//! and writes `clone_dir` to `~/.nook/config.toml`. The device login itself is driven by the
//! wizard UI: it runs [`login_command`] and reads the code with [`parse_device_code`].

use anyhow::{Result, bail};

use super::{Status, Step, StepId};
use crate::github::accounts::{self, Account};
use crate::github::create::login_args;
use crate::github::gh::{Gh, Output};
pub use crate::github::create::parse_device_code;
use crate::install::record::{Entry, Kind, Record};
use crate::install::system::{System, config_path, read_text};

pub struct Github {
    /// Folder for new clones; written only when the config has no `clone_dir` yet.
    pub clone_dir: Option<String>,
}

/// `gh` over `System::run`, so the Phase 5 account code runs against the fake in tests.
pub struct SysGh<'a>(pub &'a dyn System);

impl Gh for SysGh<'_> {
    fn run(&self, args: &[&str], env: &[(&str, &str)]) -> Result<Output> {
        if !env.is_empty() {
            bail!("extra environment is not supported by the install runner");
        }
        let o = self.0.run("gh", args)?;
        Ok(Output { status: o.status, stdout: o.stdout, stderr: o.stderr })
    }
}

/// The program and arguments for adding an account (the UI runs this in a PTY).
pub fn login_command() -> (String, Vec<String>) {
    ("gh".into(), login_args())
}

/// Signed-in accounts, or `None` when `gh` is not installed.
pub fn gh_accounts(sys: &dyn System) -> Option<Vec<Account>> {
    sys.run("gh", &["--version"]).ok().filter(|o| o.status == 0)?;
    Some(accounts::accounts(&SysGh(sys)).unwrap_or_default())
}

/// The `clone_dir` in the config, if set.
pub fn configured_clone_dir(sys: &dyn System) -> Option<String> {
    let text = read_text(sys, &config_path(sys))?;
    let table: toml::Table = toml::from_str(&text).ok()?;
    table.get("clone_dir")?.as_str().map(str::to_string)
}

/// The exact line nook adds. Top-level keys must come before any `[table]`, so it goes first.
pub fn clone_dir_line(dir: &str) -> String {
    format!("clone_dir = {}", toml::Value::String(dir.to_string()))
}

impl Step for Github {
    fn id(&self) -> StepId {
        StepId::Github
    }

    fn title(&self) -> &'static str {
        "GitHub accounts"
    }

    fn check(&self, sys: &dyn System) -> Status {
        let acc = gh_accounts(sys);
        let dir = configured_clone_dir(sys);
        let mut missing = Vec::new();
        match &acc {
            None => missing.push("`gh` is not installed"),
            Some(a) if a.is_empty() => missing.push("no GitHub account signed in"),
            _ => {}
        }
        if dir.is_none() {
            missing.push("no clone folder set");
        }
        match (missing.len(), acc.is_some() || dir.is_some()) {
            (0, _) => Status::Done,
            (_, false) => Status::Todo,
            _ => Status::Partial(missing.join(", ")),
        }
    }

    fn plan(&self, sys: &dyn System) -> Vec<String> {
        let mut v = Vec::new();
        match gh_accounts(sys) {
            None => v.push("`gh` not found: install it from https://cli.github.com".into()),
            Some(a) if a.is_empty() => v.push("no account yet: sign in with `gh auth login --web` (the wizard does this)".into()),
            Some(a) => {
                let names: Vec<_> = a.iter().map(|x| x.login.as_str()).collect();
                v.push(format!("signed in as {}", names.join(", ")));
            }
        }
        match (configured_clone_dir(sys), &self.clone_dir) {
            (Some(d), _) => v.push(format!("clone folder already set: {d}")),
            (None, Some(d)) => v.push(format!("set {} in {}", clone_dir_line(d), config_path(sys).display())),
            (None, None) => v.push("no clone folder chosen; nothing to write".into()),
        }
        v
    }

    fn apply(&self, sys: &dyn System, rec: &mut Record) -> Result<Vec<String>> {
        let Some(dir) = &self.clone_dir else { return Ok(Vec::new()) };
        if configured_clone_dir(sys).is_some() {
            return Ok(Vec::new());
        }
        let path = config_path(sys);
        let old = read_text(sys, &path).unwrap_or_default();
        let line = clone_dir_line(dir);
        // Keep the file's own line ending.
        let eol = if old.contains("\r\n") { "\r\n" } else { "\n" };
        sys.write(&path, format!("{line}{eol}{old}").as_bytes())?;
        rec.push(Entry::new("github", Kind::FileBlock, &path.to_string_lossy()).detail(&format!("{line}{eol}")));
        Ok(vec![format!("clone folder: {dir}")])
    }
}
