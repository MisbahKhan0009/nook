//! Step 3: shell and prompt. Starship (winget, only when missing and only on apply), nook's
//! Starship config, one marked block in the PowerShell 7 `$PROFILE`, the Windows Terminal
//! colour scheme fragment, and a JetBrains Mono check (report only, nothing is installed).

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use super::fragment::{fragment_path, fragment_text};
use super::{Status, Step, StepId, write_tracked};
use crate::install::profile;
use crate::install::record::{Entry, Kind, Record};
use crate::install::system::{System, backup_once, read_text};

pub const STARSHIP_TOML: &str = include_str!("../../../../../assets/starship.toml");
const WINGET_ARGS: [&str; 6] =
    ["install", "--id", "Starship.Starship", "-e", "--accept-source-agreements", "--accept-package-agreements"];
const FONT_URL: &str = "https://www.jetbrains.com/lp/mono/";

/// Which parts of the step to do (the wizard's checkboxes). All of them by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parts {
    /// `winget install` Starship when it is missing.
    pub starship: bool,
    /// nook's Starship config and the `$PROFILE` block.
    pub prompt: bool,
    /// The Windows Terminal colour scheme fragment.
    pub scheme: bool,
}

impl Default for Parts {
    fn default() -> Self {
        Parts { starship: true, prompt: true, scheme: true }
    }
}

#[derive(Default)]
pub struct Shell {
    pub parts: Parts,
}

/// `~/.config/nook-starship.toml`
pub fn starship_config_path(sys: &dyn System) -> PathBuf {
    sys.home().join(".config").join("nook-starship.toml")
}

pub fn winget_command() -> String {
    format!("winget {}", WINGET_ARGS.join(" "))
}

/// On PATH, or at winget's install location (this process's PATH is stale right after winget).
pub fn starship_installed(sys: &dyn System) -> bool {
    sys.which("starship").is_some() || sys.exists(Path::new(r"C:\Program Files\starship\bin\starship.exe"))
}

/// JetBrains Mono among the installed font names (any style).
pub fn font_installed(sys: &dyn System) -> bool {
    sys.installed_fonts().iter().any(|f| f.to_lowercase().contains("jetbrains mono"))
}

fn profile_text(sys: &dyn System) -> Result<String> {
    let p = sys.profile_path();
    match sys.read(&p) {
        Ok(b) => String::from_utf8(b).map_err(|_| anyhow::anyhow!("{} is not UTF-8 text; not touching it", p.display())),
        Err(_) => Ok(String::new()),
    }
}

pub fn config_current(sys: &dyn System) -> bool {
    read_text(sys, &starship_config_path(sys)).as_deref() == Some(STARSHIP_TOML)
}

pub fn fragment_current(sys: &dyn System) -> bool {
    read_text(sys, &fragment_path(sys)).as_deref() == Some(fragment_text().as_str())
}

pub fn profile_done(sys: &dyn System) -> bool {
    profile_text(sys).is_ok_and(|t| profile::has_block(&t))
}

impl Step for Shell {
    fn id(&self) -> StepId {
        StepId::Shell
    }

    fn title(&self) -> &'static str {
        "Shell and prompt"
    }

    fn check(&self, sys: &dyn System) -> Status {
        let parts = [
            (starship_installed(sys), "Starship is not installed"),
            (config_current(sys), "Starship config is not in place"),
            (profile_done(sys), "PowerShell profile has no nook block"),
            (fragment_current(sys), "Windows Terminal scheme is not installed"),
        ];
        let missing: Vec<_> = parts.iter().filter(|(ok, _)| !ok).map(|(_, m)| *m).collect();
        match missing.len() {
            0 => Status::Done,
            n if n == parts.len() => Status::Todo,
            _ => Status::Partial(missing.join(", ")),
        }
    }

    fn plan(&self, sys: &dyn System) -> Vec<String> {
        let mut v = Vec::new();
        let p = self.parts;
        if starship_installed(sys) {
            v.push("Starship is already installed".into());
        } else if p.starship {
            v.push(format!("run `{}` (installs Starship; asks your confirmation first)", winget_command()));
        }
        let cfg = starship_config_path(sys);
        if p.prompt && !config_current(sys) {
            v.push(format!("write {} (nook's Starship theme)", cfg.display()));
        }
        let profile_path = sys.profile_path();
        if p.prompt && !profile_done(sys) {
            if sys.exists(&profile_path) {
                v.push(format!("back up {} to Microsoft.PowerShell_profile.ps1.nook-bak (once)", profile_path.display()));
            }
            v.push(format!(
                "add one block to {}: set STARSHIP_CONFIG to {} and run `starship init powershell`",
                profile_path.display(),
                cfg.display()
            ));
        }
        if p.scheme && !fragment_current(sys) {
            v.push(format!("write {} (Windows Terminal colour scheme `nook`)", fragment_path(sys).display()));
        }
        if font_installed(sys) {
            v.push("JetBrains Mono is installed".into());
        } else {
            v.push(format!("JetBrains Mono not found (not installed by nook): get it at {FONT_URL}"));
        }
        v
    }

    fn apply(&self, sys: &dyn System, rec: &mut Record) -> Result<Vec<String>> {
        let mut out = Vec::new();
        let p = self.parts;
        if p.starship && !starship_installed(sys) {
            let o = sys.run("winget", &WINGET_ARGS)?;
            if o.status != 0 {
                bail!("`{}` failed: {}", winget_command(), if o.stderr.trim().is_empty() { o.stdout.trim() } else { o.stderr.trim() });
            }
            rec.push(Entry::new("shell", Kind::Command, &winget_command()));
            out.push("Starship installed with winget (open a new terminal to see the prompt)".into());
        }
        let cfg = starship_config_path(sys);
        if p.prompt && write_tracked(sys, rec, StepId::Shell, &cfg, STARSHIP_TOML.as_bytes())? {
            out.push(format!("wrote {}", cfg.display()));
        }
        if p.prompt {
            if let Some(line) = self.apply_profile(sys, rec, &cfg)? {
                out.push(line);
            }
        }
        let frag = fragment_path(sys);
        if p.scheme && write_tracked(sys, rec, StepId::Shell, &frag, fragment_text().as_bytes())? {
            out.push(format!("wrote {} (pick the `nook` colour scheme in Windows Terminal)", frag.display()));
        }
        if !font_installed(sys) {
            out.push(format!("JetBrains Mono is missing: get it at {FONT_URL}"));
        }
        Ok(out)
    }
}

impl Shell {
    fn apply_profile(&self, sys: &dyn System, rec: &mut Record, cfg: &Path) -> Result<Option<String>> {
        let path = sys.profile_path();
        let old = profile_text(sys)?;
        if profile::has_block(&old) {
            return Ok(None);
        }
        let backup = backup_once(sys, &path)?;
        let (new, lead) = profile::add_block(&old, &cfg.to_string_lossy());
        sys.write(&path, new.as_bytes())?;
        let mut e = Entry::new("shell", Kind::FileBlock, &path.to_string_lossy()).backup(backup.as_deref());
        if lead {
            e = e.detail("lead-eol");
        }
        rec.push(e);
        Ok(Some(format!("profile: nook block added to {}", path.display())))
    }
}
