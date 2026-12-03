//! Fixed data for `nook dev snapshot --screen launcher|folders|repos|time`: generic names,
//! a fixed clock, no files, no `gh`, no threads. Nothing here touches the real home.

use std::collections::BTreeMap;
use std::path::PathBuf;

use chrono::{Datelike, Duration, NaiveDate};

use super::{Env, Host, Screen};
use crate::folders::{Browser, Entry};
use crate::github::cache::Cache;
use crate::github::repos::{Owner, OwnerKind, Repo};
use crate::recent::{GitMark, Recent};
use crate::timelog::stats::day_start;
use crate::timelog::{Kind, Span};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FixtureScreen {
    Launcher,
    Folders,
    Repos,
    Time,
}

/// Thursday 2026-12-03, 15:30 UTC.
fn fixed_now() -> i64 {
    NaiveDate::from_ymd_opt(2026, 12, 3).and_then(|d| d.and_hms_opt(15, 30, 0)).map_or(0, |t| t.and_utc().timestamp())
}

impl Host {
    /// A host showing fixture data at a fixed clock.
    pub fn fixture(which: FixtureScreen) -> Host {
        let mut env = Env::inert();
        env.now = Some(fixed_now());
        env.clone_dir = PathBuf::from("projects");
        let screen = match which {
            FixtureScreen::Launcher | FixtureScreen::Folders => Screen::Launcher,
            FixtureScreen::Repos => Screen::Repos,
            FixtureScreen::Time => Screen::Time,
        };
        let mut h = Host::bare(env, screen);
        match which {
            FixtureScreen::Launcher => launcher(&mut h),
            FixtureScreen::Folders => {
                launcher(&mut h);
                folders(&mut h);
            }
            FixtureScreen::Repos => repos(&mut h),
            FixtureScreen::Time => h.time.spans = spans(fixed_now()),
        }
        h
    }
}

fn launcher(h: &mut Host) {
    let home = dirs::home_dir().unwrap_or_default();
    let now_ms = fixed_now() * 1000;
    let rows = [
        ("demo-app", "dev", "main", 2, false, 30_000),
        ("acme-site", "work/acme", "main", 0, true, 2 * 3_600_000),
        ("notes", "dev", "main", 0, false, 30 * 3_600_000),
        ("design-kit", "work/acme", "dev", 0, false, 3 * 86_400_000),
        ("scripts", "dev", "main", 0, false, 9 * 86_400_000),
    ];
    for (name, dir, branch, ahead, dirty, ago) in rows {
        let path = home.join(dir).join(name);
        h.launcher.recent.push(Recent { path: path.clone(), name: name.into(), last_opened_ms: now_ms - ago });
        let mark = GitMark { branch: Some(branch.into()), ahead, dirty };
        h.launcher.marks.insert(path, Some(mark));
    }
    h.launcher.repos_line = Some("12 repos · 2 accounts".into());
    h.launcher.folder_line = "~/projects/".into();
}

fn folders(h: &mut Host) {
    let mut b = Browser::new(std::path::Path::new("."));
    b.dir = PathBuf::from(if cfg!(windows) { "D:\\projects" } else { "/projects" });
    b.entries = ["acme-site", "demo-app", "design-kit", "notes", "scripts"]
        .map(|n| Entry { name: n.into(), is_dir: true })
        .to_vec();
    b.sel = 1;
    h.folders.browser = Some(b);
    h.back = true;
    h.screen = Screen::Folders;
}

fn repo(owner: &str, name: &str, desc: &str, lang: &str, private: bool, updated: &str) -> Repo {
    Repo {
        owner: owner.into(),
        name: name.into(),
        description: desc.into(),
        language: Some(lang.into()),
        private,
        updated_at: updated.into(),
        default_branch: Some("main".into()),
        url: format!("https://github.com/{owner}/{name}"),
    }
}

fn repos(h: &mut Host) {
    let owners = vec![
        Owner { login: "alice".into(), kind: OwnerKind::User, account: "alice".into() },
        Owner { login: "acme".into(), kind: OwnerKind::Org, account: "alice".into() },
    ];
    let mut by_owner = BTreeMap::new();
    by_owner.insert(
        "alice".to_string(),
        vec![
            repo("alice", "demo-app", "A small demo application", "TypeScript", false, "2026-12-03T15:10:00Z"),
            repo("alice", "notes", "Plain-text notes", "Markdown", true, "2026-12-03T09:40:00Z"),
            repo("alice", "scripts", "Helper scripts", "Shell", false, "2026-11-28T12:00:00Z"),
            repo("alice", "dotfiles", "Shell and editor config", "Lua", false, "2026-11-02T08:00:00Z"),
        ],
    );
    by_owner.insert(
        "acme".to_string(),
        vec![repo("acme", "acme-site", "Company website", "TypeScript", true, "2026-12-02T10:00:00Z")],
    );
    h.repos.cache = Cache { fetched_ms: 0, owners, repos: by_owner };
    h.repos.accounts = Some(1);
    h.repos.sel = 1;
    h.repos.locals.insert("alice/demo-app".into(), PathBuf::from("projects").join("demo-app"));
}

/// Five weeks of deterministic spans for three projects, none after `now`.
fn spans(now: i64) -> Vec<Span> {
    let today = chrono::DateTime::from_timestamp(now, 0).unwrap_or_default().date_naive();
    let tz = chrono::FixedOffset::east_opt(0).expect("UTC offset");
    let names = ["demo-app", "acme-site", "notes"];
    let mut out = Vec::new();
    for back in 0..35i64 {
        let day = today - Duration::days(back);
        if day.weekday().num_days_from_monday() >= 5 && back % 3 != 0 {
            continue;
        }
        for (p, name) in names.iter().enumerate() {
            let start = day_start(day, tz) + (9 + 3 * p as i64) * 3600 + (back % 4) * 900;
            let len = ((back * 13 + p as i64 * 29) % 80 + 40) * 60;
            let end = (start + len).min(now);
            if end <= start + 120 {
                continue;
            }
            let mid = start + (end - start) * 3 / 5;
            for (a, b, kind) in [(start, mid, Kind::Claude), (mid, end, Kind::You)] {
                out.push(Span { project: (*name).into(), path: format!("projects/{name}"), start: a, end: b, kind });
            }
        }
    }
    out
}
