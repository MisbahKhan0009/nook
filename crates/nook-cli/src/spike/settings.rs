//! Phase 0 `nook spike install/uninstall`. The merge logic lives in `setup::settings`;
//! this keeps the spike commands (and their `--force-statusline` flag) working.

use anyhow::Result;

use crate::paths;
use crate::setup::settings::{self, EVENTS, StatusLineOutcome};

pub fn install(force_statusline: bool) -> Result<()> {
    let path = paths::claude_settings();
    let prev = paths::spike_dir().join("prev_statusline.json");
    let r = settings::install_with(&path, &prev, &paths::self_command(), force_statusline)?;
    if let Some(b) = &r.backup {
        println!("backup: {}", b.display());
    }
    println!("installed capture hooks for {} events in {}", EVENTS.len(), path.display());
    match r.statusline {
        StatusLineOutcome::Installed => println!("statusLine: nook capture installed"),
        StatusLineOutcome::Replaced(_) => println!("statusLine: replaced yours (saved, restored on uninstall)"),
        StatusLineOutcome::KeptUser => println!(
            "statusLine: you already have one, left it alone. Rerun with --force-statusline to capture statusline data."
        ),
    }
    println!("captures go to {}", paths::spike_dir().display());
    println!("restart Claude Code so it picks up the new settings");
    Ok(())
}

pub fn uninstall() -> Result<()> {
    let path = paths::claude_settings();
    settings::uninstall_at(&path, &paths::spike_dir().join("prev_statusline.json"))?;
    println!("removed nook entries from {}", path.display());
    println!("captured data is kept in {}", paths::spike_dir().display());
    Ok(())
}
