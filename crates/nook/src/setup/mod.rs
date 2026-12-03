//! `nook setup` and `nook uninstall`: wire nook's hooks and statusLine into
//! Claude Code's `~/.claude/settings.json`.

pub mod settings;

use anyhow::Result;

use crate::paths;
use settings::{EVENTS, StatusLineOutcome};

pub fn setup() -> Result<()> {
    let path = paths::claude_settings();
    let r = settings::install_at(&path, &paths::statusline_prev(), &paths::self_command())?;
    if !r.changed {
        println!("already set up: {}", path.display());
    } else {
        if let Some(b) = &r.backup {
            println!("backup: {}", b.display());
        }
        println!("hooks: {} events added to {}", EVENTS.len(), path.display());
    }
    match &r.statusline {
        StatusLineOutcome::Installed => println!("statusLine: nook"),
        StatusLineOutcome::Replaced(_) => println!(
            "statusLine: nook, chaining your old one (saved to {})",
            paths::statusline_prev().display()
        ),
        StatusLineOutcome::KeptUser => {
            println!("statusLine: yours is not a command nook can chain, left alone (no limits data)")
        }
    }
    println!("restart Claude Code to pick this up; nook only records panes it starts itself");
    Ok(())
}

pub fn uninstall() -> Result<()> {
    let path = paths::claude_settings();
    let r = settings::uninstall_at(&path, &paths::statusline_prev())?;
    if !r.changed {
        println!("nothing to remove in {}", path.display());
        return Ok(());
    }
    println!("removed nook hooks and statusLine from {}", path.display());
    if r.restored_statusline {
        println!("statusLine: your previous one is back");
    }
    println!("data in {} is kept", paths::nook_dir().display());
    Ok(())
}
