//! Owners (accounts and their orgs) and the repos of an owner, via `gh`.

use anyhow::{Result, bail};
use chrono::{DateTime, Datelike, Utc};
use serde::{Deserialize, Serialize};

use super::accounts::{Account, env_refs, token_env};
use super::gh::Gh;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OwnerKind {
    User,
    Org,
}

/// Someone whose repos can be listed or created under. `account` is the signed-in login whose
/// token is used for calls about this owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Owner {
    pub login: String,
    pub kind: OwnerKind,
    pub account: String,
}

/// One repository, trimmed to what the picker shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Repo {
    pub owner: String,
    pub name: String,
    pub description: String,
    pub language: Option<String>,
    pub private: bool,
    /// ISO 8601, as gh prints it.
    pub updated_at: String,
    pub default_branch: Option<String>,
    pub url: String,
}

/// Each account login plus the orgs it belongs to. A failing org lookup keeps the user entry.
pub fn owners(gh: &dyn Gh, accounts: &[Account]) -> Vec<Owner> {
    let mut out: Vec<Owner> = Vec::new();
    let mut add = |login: &str, kind, account: &str| {
        if !out.iter().any(|o| o.login.eq_ignore_ascii_case(login)) {
            out.push(Owner { login: login.to_string(), kind, account: account.to_string() });
        }
    };
    for a in accounts {
        add(&a.login, OwnerKind::User, &a.login);
    }
    for a in accounts {
        let Ok(env) = token_env(gh, &a.login) else { continue };
        let args = ["api", "--paginate", "user/orgs", "--jq", ".[].login"];
        let Ok(res) = gh.run(&args, &env_refs(&env)) else { continue };
        if !res.ok() {
            continue;
        }
        for login in res.stdout.lines().map(str::trim).filter(|l| !l.is_empty()) {
            add(login, OwnerKind::Org, &a.login);
        }
    }
    out
}

#[derive(Deserialize)]
struct Raw {
    name: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default, rename = "primaryLanguage")]
    primary_language: Option<Named>,
    #[serde(default)]
    visibility: String,
    #[serde(default, rename = "updatedAt")]
    updated_at: String,
    #[serde(default, rename = "defaultBranchRef")]
    default_branch_ref: Option<Named>,
    url: String,
}

#[derive(Deserialize)]
struct Named {
    #[serde(default)]
    name: String,
}

/// Parse `gh repo list --json …` output into repos of `owner`, newest update first.
pub fn parse_list(owner: &str, json: &str) -> Result<Vec<Repo>> {
    let raw: Vec<Raw> = serde_json::from_str(json)?;
    let non_empty = |n: Named| Some(n.name).filter(|s| !s.is_empty());
    let mut repos: Vec<Repo> = raw
        .into_iter()
        .map(|r| Repo {
            owner: owner.to_string(),
            name: r.name,
            description: r.description.unwrap_or_default(),
            language: r.primary_language.and_then(non_empty),
            private: !r.visibility.eq_ignore_ascii_case("public"),
            updated_at: r.updated_at,
            default_branch: r.default_branch_ref.and_then(non_empty),
            url: r.url,
        })
        .collect();
    repos.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    Ok(repos)
}

/// Repos of `owner`, listed with `account`'s token.
pub fn list(gh: &dyn Gh, owner: &str, account: &str) -> Result<Vec<Repo>> {
    let env = token_env(gh, account)?;
    let fields = "name,description,primaryLanguage,visibility,updatedAt,defaultBranchRef,url";
    let args = ["repo", "list", owner, "--limit", "1000", "--json", fields];
    let res = gh.run(&args, &env_refs(&env))?;
    if !res.ok() {
        bail!("{}", res.message());
    }
    parse_list(owner, &res.stdout)
}

/// Age label for the list: `now`, `5m`, `3h`, `2d`, then a date like `Nov 28`.
pub fn updated_label(iso: &str, now: DateTime<Utc>) -> String {
    let Ok(t) = DateTime::parse_from_rfc3339(iso) else { return String::new() };
    let t = t.with_timezone(&Utc);
    let secs = (now - t).num_seconds().max(0);
    match secs {
        0..60 => "now".into(),
        60..3600 => format!("{}m", secs / 60),
        3600..86_400 => format!("{}h", secs / 3600),
        86_400..2_592_000 => format!("{}d", secs / 86_400),
        _ => {
            let month = t.format("%b");
            if t.year() == now.year() { format!("{month} {}", t.day()) } else { format!("{month} {} {}", t.day(), t.year()) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::gh::fake::FakeGh;

    const LIST: &str = r#"[
      {"defaultBranchRef":{"name":""},"description":"","name":"empty","primaryLanguage":null,"updatedAt":"2026-09-30T20:14:35Z","url":"https://github.com/alice/empty","visibility":"PRIVATE"},
      {"defaultBranchRef":{"name":"main"},"description":"A tool","name":"tool","primaryLanguage":{"name":"Rust"},"updatedAt":"2026-10-06T21:59:42Z","url":"https://github.com/alice/tool","visibility":"PUBLIC"}
    ]"#;

    fn accts() -> Vec<Account> {
        vec![Account { login: "alice".into(), active: true }, Account { login: "bob".into(), active: false }]
    }

    #[test]
    fn parse_list_maps_fields_and_sorts() {
        let r = parse_list("alice", LIST).unwrap();
        assert_eq!(r[0].name, "tool");
        assert_eq!(r[0].language.as_deref(), Some("Rust"));
        assert_eq!(r[0].default_branch.as_deref(), Some("main"));
        assert!(!r[0].private);
        assert_eq!(r[1].name, "empty");
        assert_eq!(r[1].language, None);
        assert_eq!(r[1].default_branch, None);
        assert_eq!(r[1].description, "");
        assert!(r[1].private);
    }

    #[test]
    fn list_uses_account_token_and_args() {
        let gh = FakeGh::new().on("auth token", 0, "tok\n").on("repo list", 0, LIST);
        let r = list(&gh, "acme", "alice").unwrap();
        assert_eq!(r[0].owner, "acme");
        let log = gh.call_log();
        assert!(log[1].0.starts_with("repo list acme --limit 1000 --json name,description"));
        assert_eq!(log[1].1, [("GH_TOKEN".to_string(), "tok".to_string())]);
    }

    #[test]
    fn list_surfaces_gh_error() {
        let gh = FakeGh::new().on("auth token", 0, "tok").on_err("repo list", "Could not resolve to an Organization");
        assert_eq!(list(&gh, "nope", "alice").unwrap_err().to_string(), "Could not resolve to an Organization");
    }

    #[test]
    fn owners_are_logins_plus_orgs() {
        let gh = FakeGh::new().on("auth token", 0, "tok").on("api", 0, "acme\nlabs\n");
        let o = owners(&gh, &accts());
        let names: Vec<_> = o.iter().map(|o| (o.login.as_str(), o.kind, o.account.as_str())).collect();
        assert_eq!(
            names,
            [
                ("alice", OwnerKind::User, "alice"),
                ("bob", OwnerKind::User, "bob"),
                ("acme", OwnerKind::Org, "alice"),
                ("labs", OwnerKind::Org, "alice"),
            ]
        );
    }

    #[test]
    fn owners_survive_org_failure() {
        let gh = FakeGh::new().on_err("auth token", "boom");
        assert_eq!(owners(&gh, &accts()).len(), 2);
    }

    #[test]
    fn labels() {
        let now: DateTime<Utc> = "2026-12-04T12:00:00Z".parse().unwrap();
        let l = |s| updated_label(s, now);
        assert_eq!(l("2026-12-04T11:59:40Z"), "now");
        assert_eq!(l("2026-12-04T11:55:00Z"), "5m");
        assert_eq!(l("2026-12-04T09:00:00Z"), "3h");
        assert_eq!(l("2026-12-02T12:00:00Z"), "2d");
        assert_eq!(l("2026-11-28T12:00:00Z"), "6d");
        assert_eq!(l("2026-10-06T21:59:42Z"), "Oct 6");
        assert_eq!(l("2025-03-09T00:00:00Z"), "Mar 9 2025");
        assert_eq!(l("garbage"), "");
    }
}
