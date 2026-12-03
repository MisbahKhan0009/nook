use std::path::PathBuf;

/// `~/.nook`
pub fn nook_dir() -> PathBuf {
    home().join(".nook")
}

/// `~/.nook/spike`, where Phase 0 captures go.
pub fn spike_dir() -> PathBuf {
    nook_dir().join("spike")
}

/// `~/.nook/sessions`, one folder per nook pane.
pub fn sessions_dir() -> PathBuf {
    nook_dir().join("sessions")
}

/// `~/.nook/sessions/<id>`
pub fn session_dir(id: &str) -> PathBuf {
    sessions_dir().join(id)
}

/// `~/.nook/review`: reviewed-file hashes and notes, one json per repo.
pub fn review_dir() -> PathBuf {
    nook_dir().join("review")
}

/// `~/.nook/bg`: meta, log and input files of background processes (`nook run`).
pub fn bg_dir() -> PathBuf {
    nook_dir().join("bg")
}

/// `~/.nook/recent.json`: recently opened workspaces.
#[allow(dead_code)]
pub fn recent_file() -> PathBuf {
    nook_dir().join("recent.json")
}

/// `~/.nook/repos-cache.json`: owners and repos from the last GitHub fetch.
#[allow(dead_code)]
pub fn repos_cache_file() -> PathBuf {
    nook_dir().join("repos-cache.json")
}

/// `~/.nook/time.jsonl`: the time-tracking span log.
#[allow(dead_code)]
pub fn time_file() -> PathBuf {
    nook_dir().join("time.jsonl")
}

/// `~/.nook/statusline-prev.json`: the user's own statusLine, saved by `nook setup`.
pub fn statusline_prev() -> PathBuf {
    nook_dir().join("statusline-prev.json")
}

/// The pane id from `NOOK_PANE_ID`, if it is safe to use as a folder name.
pub fn pane_id_from_env() -> Option<String> {
    valid_pane_id(&std::env::var("NOOK_PANE_ID").ok()?)
}

/// 1..=64 chars of `[A-Za-z0-9_-]`; anything else could escape the sessions folder.
pub fn valid_pane_id(id: &str) -> Option<String> {
    let ok = (1..=64).contains(&id.len())
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    ok.then(|| id.to_string())
}

/// A fresh pane id: hex of the process id and the clock in nanoseconds.
#[allow(dead_code)]
pub fn new_pane_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{:x}-{:x}", std::process::id(), nanos)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pane_id_validation() {
        assert!(valid_pane_id("a1b2-C_3").is_some());
        assert!(valid_pane_id("").is_none());
        assert!(valid_pane_id("..").is_none());
        assert!(valid_pane_id("a/b").is_none());
        assert!(valid_pane_id("a\\b").is_none());
        assert!(valid_pane_id(&"a".repeat(65)).is_none());
        assert!(valid_pane_id(&"a".repeat(64)).is_some());
        assert!(valid_pane_id(&new_pane_id()).is_some());
    }
}
