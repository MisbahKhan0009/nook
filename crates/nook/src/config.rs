//! `~/.nook/config.toml` (PLAN section 10). Every key is optional.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Limits {
    pub five_hour_tokens: u64,
    pub weekly_tokens: u64,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Price {
    pub input: f64,
    pub output: f64,
    pub cache_write: f64,
    pub cache_read: f64,
}

/// The `[prices.usd_per_mtok]` table: model name -> price per million tokens.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Prices {
    pub usd_per_mtok: BTreeMap<String, Price>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Config {
    pub music_dir: Option<String>,
    pub idle_minutes: u32,
    pub auto_compact_pct: u32,
    pub notify: bool,
    /// Wrap Claude's background Bash calls in `nook run` (sets `NOOK_BG_WRAP=1`).
    pub bg_wrapper: bool,
    pub ascii_fallback: bool,
    pub clone_dir: Option<String>,
    pub weekly_reset: String,
    pub limits: Limits,
    pub prices: Prices,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            music_dir: None,
            idle_minutes: 5,
            auto_compact_pct: 80,
            notify: true,
            bg_wrapper: true,
            ascii_fallback: false,
            clone_dir: None,
            weekly_reset: "Mon 06:00".into(),
            limits: Limits::default(),
            prices: Prices::default(),
        }
    }
}

/// Load `~/.nook/config.toml`. A bad file gives defaults plus the error text.
pub fn load() -> (Config, Option<String>) {
    load_from(&crate::paths::nook_dir().join("config.toml"))
}

pub fn load_from(path: &Path) -> (Config, Option<String>) {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Config::default(), None),
        Err(e) => return (Config::default(), Some(format!("{}: {e}", path.display()))),
    };
    match toml::from_str::<Config>(&text) {
        Ok(c) => (c, None),
        Err(e) => (Config::default(), Some(format!("{}: {e}", path.display()))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_is_default_without_error() {
        let dir = tempfile::tempdir().unwrap();
        let (c, err) = load_from(&dir.path().join("nope.toml"));
        assert!(err.is_none());
        assert_eq!(c, Config::default());
        assert_eq!(c.idle_minutes, 5);
        assert_eq!(c.auto_compact_pct, 80);
        assert!(c.notify);
        assert!(!c.ascii_fallback);
        assert_eq!(c.weekly_reset, "Mon 06:00");
        assert_eq!(c.limits.five_hour_tokens, 0);
        assert!(c.prices.usd_per_mtok.is_empty());
    }

    #[test]
    fn partial_file_keeps_other_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.toml");
        std::fs::write(
            &p,
            "ascii_fallback = true\nidle_minutes = 9\n[limits]\nweekly_tokens = 5\n\
             [prices.usd_per_mtok]\n\"opus\" = { input = 1.5 }\n",
        )
        .unwrap();
        let (c, err) = load_from(&p);
        assert!(err.is_none());
        assert!(c.ascii_fallback);
        assert_eq!(c.idle_minutes, 9);
        assert_eq!(c.auto_compact_pct, 80);
        assert_eq!(c.limits.weekly_tokens, 5);
        assert_eq!(c.limits.five_hour_tokens, 0);
        assert_eq!(c.prices.usd_per_mtok["opus"].input, 1.5);
        assert_eq!(c.prices.usd_per_mtok["opus"].output, 0.0);
    }

    #[test]
    fn bad_file_gives_defaults_and_error() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.toml");
        std::fs::write(&p, "idle_minutes = \"lots\"\n[[[").unwrap();
        let (c, err) = load_from(&p);
        assert_eq!(c, Config::default());
        assert!(err.unwrap().contains("config.toml"));
    }
}
