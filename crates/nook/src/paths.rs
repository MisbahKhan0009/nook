use std::path::PathBuf;

/// `~/.nook`
pub fn nook_dir() -> PathBuf {
    home().join(".nook")
}

/// `~/.nook/spike`, where Phase 0 captures go.
pub fn spike_dir() -> PathBuf {
    nook_dir().join("spike")
}

/// `~/.claude/settings.json`
pub fn claude_settings() -> PathBuf {
    home().join(".claude").join("settings.json")
}

fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

/// The command string Claude Code should run to reach this exe, with forward
/// slashes so it works whether the hook runs through Git Bash or cmd.
pub fn self_command() -> String {
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.canonicalize().ok().or(Some(p)))
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "nook".into());
    // canonicalize on Windows yields a \\?\ prefix; strip it.
    let exe = exe.strip_prefix(r"\\?\").unwrap_or(&exe).replace('\\', "/");
    format!("\"{exe}\"")
}
