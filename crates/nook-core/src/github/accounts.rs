//! Connected GitHub accounts from `gh auth status`, and per-process token env.

use std::collections::BTreeMap;

use anyhow::{Result, bail};
use serde::Deserialize;

use super::gh::Gh;

/// One signed-in account on github.com.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub login: String,
    pub active: bool,
}

#[derive(Deserialize)]
struct Hosts {
    hosts: BTreeMap<String, Vec<Host>>,
}

#[derive(Deserialize)]
struct Host {
    login: String,
    #[serde(default)]
    active: bool,
}

/// Parse `gh auth status --json hosts` output (github.com entries only).
fn parse_json(s: &str) -> Option<Vec<Account>> {
    let h: Hosts = serde_json::from_str(s).ok()?;
    let list = h.hosts.get("github.com")?;
    Some(list.iter().map(|a| Account { login: a.login.clone(), active: a.active }).collect())
}

/// Parse the text form: `Logged in to github.com account <login> (keyring)` lines, each
/// followed by `- Active account: true|false`.
fn parse_text(s: &str) -> Vec<Account> {
    let mut out: Vec<Account> = Vec::new();
    for line in s.lines() {
        let line = line.trim().trim_start_matches(['✓', 'X', '✗']).trim();
        if let Some(rest) = line.strip_prefix("Logged in to github.com account ") {
            let login = rest.split_whitespace().next().unwrap_or("");
            if !login.is_empty() {
                out.push(Account { login: login.to_string(), active: false });
            }
        } else if let Some(v) = line.strip_prefix("- Active account:") {
            if let Some(last) = out.last_mut() {
                last.active = v.trim() == "true";
            }
        }
    }
    out
}

/// Accounts signed in to github.com. Empty when none. Uses JSON, falls back to the text form.
pub fn accounts(gh: &dyn Gh) -> Result<Vec<Account>> {
    let json = gh.run(&["auth", "status", "--json", "hosts"], &[])?;
    if json.ok() {
        if let Some(list) = parse_json(&json.stdout) {
            return Ok(list);
        }
    }
    // Older gh has no --json; text goes to stdout (new) or stderr (old). Exit 1 = not signed in.
    let text = gh.run(&["auth", "status", "--hostname", "github.com"], &[])?;
    Ok(parse_text(&format!("{}\n{}", text.stdout, text.stderr)))
}

/// `GH_TOKEN` env for one call as `login`. Keep it only as long as that call; never log it.
pub fn token_env(gh: &dyn Gh, login: &str) -> Result<Vec<(String, String)>> {
    let out = gh.run(&["auth", "token", "--hostname", "github.com", "--user", login], &[])?;
    let token = out.stdout.trim();
    if !out.ok() || token.is_empty() {
        bail!("no token for account {login}");
    }
    Ok(vec![("GH_TOKEN".to_string(), token.to_string())])
}

/// Borrow an owned env list as the `&[(&str, &str)]` the runner takes.
pub fn env_refs(env: &[(String, String)]) -> Vec<(&str, &str)> {
    env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::gh::fake::FakeGh;

    const JSON: &str = r#"{"hosts":{"github.com":[{"state":"success","active":true,"host":"github.com","login":"alice","tokenSource":"keyring","scopes":"repo","gitProtocol":"https"},{"state":"success","active":false,"host":"github.com","login":"bob","tokenSource":"keyring","scopes":"repo","gitProtocol":"https"}]}}"#;
    const TEXT: &str = "github.com\n  ✓ Logged in to github.com account alice (keyring)\n  - Active account: true\n  - Git operations protocol: https\n  - Token: gho_****\n\n  ✓ Logged in to github.com account bob (keyring)\n  - Active account: false\n";

    fn expected() -> Vec<Account> {
        vec![
            Account { login: "alice".into(), active: true },
            Account { login: "bob".into(), active: false },
        ]
    }

    #[test]
    fn accounts_from_json() {
        let gh = FakeGh::new().on("auth status --json hosts", 0, JSON);
        assert_eq!(accounts(&gh).unwrap(), expected());
    }

    #[test]
    fn accounts_fall_back_to_text() {
        let gh = FakeGh::new()
            .on_err("auth status --json", "unknown flag: --json")
            .on("auth status --hostname", 0, TEXT);
        assert_eq!(accounts(&gh).unwrap(), expected());
    }

    #[test]
    fn signed_out_is_empty() {
        let gh = FakeGh::new()
            .on("auth status --json", 1, "")
            .on_err("auth status --hostname", "You are not logged into any GitHub hosts.");
        assert!(accounts(&gh).unwrap().is_empty());
    }

    #[test]
    fn token_env_is_gh_token() {
        let gh = FakeGh::new().on("auth token", 0, "gho_fake\n");
        let env = token_env(&gh, "alice").unwrap();
        assert_eq!(env, [("GH_TOKEN".to_string(), "gho_fake".to_string())]);
        assert_eq!(gh.call_log()[0].0, "auth token --hostname github.com --user alice");
    }

    #[test]
    fn token_env_errors_without_leaking() {
        let gh = FakeGh::new().on_err("auth token", "no oauth token found");
        let e = token_env(&gh, "alice").unwrap_err().to_string();
        assert_eq!(e, "no token for account alice");
    }
}
