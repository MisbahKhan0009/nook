//! The repos screen and clones from the launcher, with a canned `gh` (`FakeTools`): list,
//! cache, search, clone status lines, local repos, and the create form's validation.

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use super::tests::{CTRL, ctrl, env, lock, press, typed};
use super::tools::fake::FakeTools;
use super::*;
use crate::github::cache;
use crate::github::gh::fake::FakeGh;
use crate::github::repos::{Owner, OwnerKind, Repo};
use crate::ui::ReposFocus;

const ACCOUNTS: &str = r#"{"hosts":{"github.com":[{"state":"success","active":true,"host":"github.com","login":"alice"}]}}"#;
const ALICE: &str = r#"[
 {"name":"tool","description":"A tool","primaryLanguage":{"name":"Rust"},"visibility":"PUBLIC","updatedAt":"2026-12-02T10:00:00Z","defaultBranchRef":{"name":"main"},"url":"https://github.com/alice/tool"},
 {"name":"notes","description":"","primaryLanguage":null,"visibility":"PRIVATE","updatedAt":"2026-12-03T09:00:00Z","defaultBranchRef":{"name":"main"},"url":"https://github.com/alice/notes"}]"#;
const ACME: &str = r#"[{"name":"site","description":"Company site","primaryLanguage":{"name":"TypeScript"},"visibility":"PRIVATE","updatedAt":"2026-12-01T08:00:00Z","defaultBranchRef":{"name":"main"},"url":"https://github.com/acme/site"}]"#;

fn gh() -> FakeGh {
    FakeGh::new()
        .on("auth status --json hosts", 0, ACCOUNTS)
        .on("auth token", 0, "tok\n")
        .on("api --paginate user/orgs", 0, "acme\n")
        .on("repo list alice", 0, ALICE)
        .on("repo list acme", 0, ACME)
}

fn tools(gh: FakeGh, lines: &[&str], status: i32) -> Arc<FakeTools> {
    let mut t = FakeTools::new(gh);
    t.lines = lines.iter().map(|s| s.to_string()).collect();
    t.status = status;
    Arc::new(t)
}

/// Wait for the refresh and the local scan that `Host::new(.., Repos)` starts.
fn ready(h: &mut Host, rx: &Receiver<ScreenEvent>) {
    let (mut repos, mut locals) = (false, false);
    while !(repos && locals) {
        let ev = rx.recv_timeout(Duration::from_secs(10)).expect("worker event");
        match ev {
            ScreenEvent::Repos(_) => repos = true,
            ScreenEvent::Locals(_) => locals = true,
            _ => {}
        }
        h.on_event(ev);
    }
}

fn repos_host(t: &Arc<FakeTools>, dir: &Path, screen: Screen) -> (Host, Receiver<ScreenEvent>) {
    let (mut e, rx) = env(dir);
    e.tools = t.clone();
    let mut h = Host::new(e, screen);
    if screen == Screen::Repos {
        ready(&mut h, &rx);
    }
    (h, rx)
}

fn rows(h: &Host) -> Vec<String> {
    h.repos_view(&h.env).rows.iter().map(|r| r.name.clone()).collect()
}

fn run_to_end(h: &mut Host, rx: &Receiver<ScreenEvent>) -> (Vec<String>, Outcome) {
    let (mut lines, mut out) = (Vec::new(), Outcome::None);
    while h.job.is_some() {
        let ev = rx.recv_timeout(Duration::from_secs(10)).expect("job event");
        if let ScreenEvent::Progress { line, .. } = &ev {
            lines.push(line.clone());
        }
        let o = h.on_event(ev);
        if o != Outcome::None {
            out = o;
        }
    }
    (lines, out)
}

#[test]
fn refresh_lists_owners_repos_and_saves_the_cache() {
    let _l = lock();
    let d = tempfile::tempdir().unwrap();
    let t = tools(gh(), &[], 0);
    let (h, _rx) = repos_host(&t, d.path(), Screen::Repos);
    let v = h.repos_view(&h.env);
    assert_eq!(v.owners, [("alice".to_string(), 2, true), ("acme".to_string(), 1, false)]);
    assert_eq!(rows(&h), ["notes", "tool"], "newest update first");
    assert_eq!(v.count_text, "2 · recently updated first");
    assert!(!v.loading && v.error.is_none());
    assert_eq!((v.rows[0].private, v.rows[0].updated.as_str()), (true, "3h"));
    assert_eq!((v.rows[1].lang.as_str(), v.rows[1].updated.as_str()), ("Rust", "1d"));
    assert_eq!(h.repos.top_note(), "github · 1 account");
    let saved = cache::load(&d.path().join("repos-cache.json"));
    assert_eq!(saved.owners.len(), 2);
    assert_eq!(saved.repos["acme"][0].name, "site");
    // Every call for a repo list carried that account's token.
    let calls = t.gh.call_log();
    assert!(calls.iter().any(|(a, env)| a.starts_with("repo list alice") && env[0] == ("GH_TOKEN".into(), "tok".into())));
}

#[test]
fn owners_r_refreshes_and_a_explains_gh_login() {
    let _l = lock();
    let d = tempfile::tempdir().unwrap();
    let t = tools(gh(), &[], 0);
    let (mut h, rx) = repos_host(&t, d.path(), Screen::Repos);
    h.repos.focus = ReposFocus::Owners;
    let before = t.gh.call_log().len();
    h.key(Key::Char('r'), Mods::default());
    assert!(h.repos_view(&h.env).loading);
    let ev = rx.recv_timeout(Duration::from_secs(10)).expect("refresh event");
    h.on_event(ev);
    assert!(t.gh.call_log().len() > before, "r ran gh again");
    assert!(!h.repos_view(&h.env).loading);
    h.key(Key::Char('a'), Mods::default());
    assert!(h.repos_view(&h.env).error.unwrap().contains("gh auth login"));
}

#[test]
fn the_cache_shows_at_once_while_the_refresh_runs() {
    let d = tempfile::tempdir().unwrap();
    let repo = Repo {
        owner: "alice".into(),
        name: "cached".into(),
        description: String::new(),
        language: None,
        private: false,
        updated_at: "2026-12-01T00:00:00Z".into(),
        default_branch: None,
        url: "https://github.com/alice/cached".into(),
    };
    let owner = Owner { login: "alice".into(), kind: OwnerKind::User, account: "alice".into() };
    let c = cache::Cache { fetched_ms: 1, owners: vec![owner], repos: [("alice".to_string(), vec![repo])].into() };
    cache::save(&d.path().join("repos-cache.json"), &c).unwrap();
    let t = tools(gh(), &[], 0);
    let (mut e, rx) = env(d.path());
    e.tools = t;
    let mut h = Host::new(e, Screen::Repos);
    assert_eq!(rows(&h), ["cached"]);
    assert!(h.repos_view(&h.env).loading);
    ready(&mut h, &rx);
    assert_eq!(rows(&h), ["notes", "tool"]);
}

#[test]
fn a_failing_owner_keeps_its_cached_repos() {
    let d = tempfile::tempdir().unwrap();
    let t = tools(gh(), &[], 0);
    drop(repos_host(&t, d.path(), Screen::Repos));
    let broken = FakeGh::new()
        .on("auth status --json hosts", 0, ACCOUNTS)
        .on("auth token", 0, "tok\n")
        .on("api --paginate user/orgs", 0, "acme\n")
        .on("repo list alice", 0, ALICE)
        .on_err("repo list acme", "HTTP 502");
    let (h, _rx) = repos_host(&tools(broken, &[], 0), d.path(), Screen::Repos);
    assert_eq!(h.repos.cache.repos["acme"][0].name, "site");
}

#[test]
fn signed_out_shows_an_error_not_an_empty_success() {
    let d = tempfile::tempdir().unwrap();
    let out = FakeGh::new().on("auth status --json", 1, "").on_err("auth status --hostname", "not logged in");
    let (h, _rx) = repos_host(&tools(out, &[], 0), d.path(), Screen::Repos);
    let v = h.repos_view(&h.env);
    assert!(v.error.as_deref().is_some_and(|e| e.contains("not connected")), "{:?}", v.error);
    assert!(v.owners.is_empty() && v.rows.is_empty() && !v.loading);
    assert_eq!(h.repos.top_note(), "github · not connected");
}

#[test]
fn tab_switches_owner_and_search_filters_the_list() {
    let d = tempfile::tempdir().unwrap();
    let (mut h, _rx) = repos_host(&tools(gh(), &[], 0), d.path(), Screen::Repos);
    press(&mut h, Key::Tab);
    assert_eq!(rows(&h), ["site"]);
    press(&mut h, Key::BackTab);
    typed(&mut h, "NO");
    assert_eq!(rows(&h), ["notes"]);
    assert_eq!(press(&mut h, Key::Esc), Outcome::None, "first Esc clears the search");
    assert_eq!(rows(&h).len(), 2);
    // Search matches the description too.
    typed(&mut h, "a tool");
    assert_eq!(rows(&h), ["tool"]);
}

#[test]
fn enter_clones_with_live_status_lines_then_opens() {
    let d = tempfile::tempdir().unwrap();
    let t = tools(gh(), &["Cloning into 'tool'...", "Receiving objects: 100% (9/9)"], 0);
    let (mut h, rx) = repos_host(&t, d.path(), Screen::Repos);
    press(&mut h, Key::Down);
    assert_eq!(h.repos_view(&h.env).selected.unwrap().action_label, "clone and open in nook");
    assert_eq!(press(&mut h, Key::Enter), Outcome::None);
    assert_eq!(h.repos_view(&h.env).progress.as_deref(), Some("cloning alice/tool…"));
    let (lines, out) = run_to_end(&mut h, &rx);
    let dest = d.path().join("clones").join("tool");
    assert_eq!(lines, ["Cloning into 'tool'...", "Receiving objects: 100% (9/9)"]);
    assert_eq!(out, Outcome::Open(dest.clone()));
    let log = t.stream_log();
    assert_eq!(log.len(), 1);
    assert_eq!(&log[0].0[..3], ["repo", "clone", "alice/tool"]);
    assert!(log[0].0[3].ends_with("tool") && log[0].1 == d.path().join("clones"));
    assert!(d.path().join("clones").is_dir(), "the clone folder is created");
    assert!(h.repos_view(&h.env).progress.is_none());
}

#[test]
fn a_failed_clone_shows_gh_s_last_line_and_stays_put() {
    let d = tempfile::tempdir().unwrap();
    let t = tools(gh(), &["Cloning into 'notes'...", "fatal: repository not found"], 1);
    let (mut h, rx) = repos_host(&t, d.path(), Screen::Repos);
    assert_eq!(press(&mut h, Key::Enter), Outcome::None);
    let (_, out) = run_to_end(&mut h, &rx);
    assert_eq!(out, Outcome::None);
    assert_eq!(h.repos_view(&h.env).error.as_deref(), Some("fatal: repository not found"));
    assert_eq!(h.screen(), Screen::Repos);
    // Moving on clears it, and another clone can start.
    press(&mut h, Key::Tab);
    assert!(h.repos_view(&h.env).error.is_none());
}

#[test]
fn enter_on_a_repo_that_is_on_this_pc_opens_it_without_cloning() {
    let d = tempfile::tempdir().unwrap();
    let t = tools(gh(), &[], 0);
    let (mut h, _rx) = repos_host(&t, d.path(), Screen::Repos);
    let local = d.path().join("somewhere").join("notes");
    h.repos.locals.insert("alice/notes".into(), local.clone());
    let v = h.repos_view(&h.env);
    assert!(v.rows[0].local && !v.rows[1].local);
    let sel = v.selected.unwrap();
    assert_eq!((sel.action_label.as_str(), sel.status.0.as_str()), ("open in nook", "on this PC"));
    assert_eq!(press(&mut h, Key::Enter), Outcome::Open(local));
    assert!(t.stream_log().is_empty());
}

#[test]
fn create_validates_the_name_inline_and_runs_nothing() {
    let d = tempfile::tempdir().unwrap();
    let t = tools(gh(), &[], 0);
    let (mut h, _rx) = repos_host(&t, d.path(), Screen::Repos);
    ctrl(&mut h, 'n');
    assert_eq!(h.repos.focus, ReposFocus::Form);
    h.key(Key::Enter, CTRL);
    let msg = |h: &Host| h.repos_view(&h.env).form.error;
    assert_eq!(msg(&h).as_deref(), Some("Name is required"));
    typed(&mut h, "bad name");
    assert!(msg(&h).is_none(), "typing clears the error");
    h.key(Key::Enter, CTRL);
    assert_eq!(msg(&h).as_deref(), Some("Use letters, digits, '.', '-' and '_' only"));
    assert!(h.job.is_none() && t.stream_log().is_empty());
    // Still on the form, still in this screen.
    assert_eq!((h.screen(), h.repos.focus), (Screen::Repos, ReposFocus::Form));
}

#[test]
fn create_runs_gh_in_the_clone_folder_then_opens_the_new_repo() {
    let d = tempfile::tempdir().unwrap();
    let t = tools(gh(), &["✓ Created repository alice/new-repo on GitHub", "Cloning into 'new-repo'..."], 0);
    let (mut h, rx) = repos_host(&t, d.path(), Screen::Repos);
    ctrl(&mut h, 'n');
    typed(&mut h, "new-repo");
    press(&mut h, Key::Tab);
    typed(&mut h, "A thing");
    h.key(Key::Enter, CTRL);
    assert_eq!(h.repos_view(&h.env).progress.as_deref(), Some("creating alice/new-repo…"));
    let (lines, out) = run_to_end(&mut h, &rx);
    assert_eq!(lines.len(), 2);
    assert_eq!(out, Outcome::Open(d.path().join("clones").join("new-repo")));
    let log = t.stream_log();
    let want = ["repo", "create", "alice/new-repo", "--private", "--description", "A thing", "--add-readme", "--clone"];
    assert_eq!((log[0].0.as_slice(), &log[0].1), (&want.map(String::from)[..], &d.path().join("clones")));
}

#[test]
fn the_form_fields_cycle_and_feed_the_create_command() {
    let d = tempfile::tempdir().unwrap();
    let t = tools(gh(), &[], 0);
    let (mut h, rx) = repos_host(&t, d.path(), Screen::Repos);
    ctrl(&mut h, 'n');
    typed(&mut h, "x");
    press(&mut h, Key::BackTab); // owner
    press(&mut h, Key::Right); // acme
    for _ in 0..3 {
        press(&mut h, Key::Tab);
    }
    press(&mut h, Key::Char(' ')); // visibility: public
    press(&mut h, Key::Tab);
    press(&mut h, Key::Char(' ')); // README off
    press(&mut h, Key::Right); // .gitignore: Node
    press(&mut h, Key::Tab);
    press(&mut h, Key::Right); // license: mit
    let f = h.repos_view(&h.env).form;
    assert_eq!((f.owner.as_str(), f.private, f.readme), ("acme", false, false));
    assert_eq!((f.gitignore.as_deref(), f.license.as_deref()), (Some("Node"), Some("mit")));
    assert_eq!(press(&mut h, Key::Enter), Outcome::None, "Enter on the last field creates");
    run_to_end(&mut h, &rx);
    let args = &t.stream_log()[0].0;
    let want = ["repo", "create", "acme/x", "--public", "--gitignore", "Node", "--license", "mit", "--clone"];
    assert_eq!(args.as_slice(), &want.map(String::from)[..]);
    // The token used was alice's (the account that owns the acme membership).
    assert!(t.gh.call_log().iter().any(|(a, _)| a.starts_with("auth token") && a.ends_with("alice")));
}

#[test]
fn a_gh_error_on_create_shows_in_the_form() {
    let d = tempfile::tempdir().unwrap();
    let t = tools(gh(), &["GraphQL: Name already exists on this account (createRepository)"], 1);
    let (mut h, rx) = repos_host(&t, d.path(), Screen::Repos);
    ctrl(&mut h, 'n');
    typed(&mut h, "tool");
    h.key(Key::Enter, CTRL);
    let (_, out) = run_to_end(&mut h, &rx);
    assert_eq!(out, Outcome::None);
    let e = h.repos_view(&h.env).form.error.unwrap();
    assert!(e.contains("Name already exists"), "{e}");
}

#[test]
fn a_pasted_github_url_clones_into_the_clone_folder_and_opens() {
    let d = tempfile::tempdir().unwrap();
    let t = tools(gh(), &["Cloning into 'tool'..."], 0);
    let (mut h, rx) = repos_host(&t, d.path(), Screen::Launcher);
    assert_eq!(h.paste("https://github.com/Alice/tool.git\n"), Outcome::None);
    let v = h.launcher_view();
    assert_eq!(v.message, Some(("cloning alice/tool…".to_string(), false)));
    // A second one while it runs is refused, not queued.
    h.paste("https://github.com/alice/other");
    assert!(h.launcher.message.as_ref().is_some_and(|m| m.1 && m.0.contains("already running")));
    let (lines, out) = run_to_end(&mut h, &rx);
    assert_eq!(lines, ["Cloning into 'tool'..."]);
    assert_eq!(out, Outcome::Open(d.path().join("clones").join("tool")));
    assert_eq!(t.stream_log().len(), 1);
}

#[test]
fn a_url_for_a_repo_already_cloned_just_opens_it() {
    let d = tempfile::tempdir().unwrap();
    let t = tools(gh(), &[], 0);
    let (mut h, _rx) = repos_host(&t, d.path(), Screen::Launcher);
    let dest = d.path().join("clones").join("tool");
    std::fs::create_dir_all(dest.join(".git")).unwrap();
    assert_eq!(h.paste("https://github.com/alice/tool"), Outcome::Open(dest));
    assert!(t.stream_log().is_empty());
}

#[test]
fn stale_job_events_are_ignored() {
    let d = tempfile::tempdir().unwrap();
    let (mut h, _rx) = repos_host(&tools(gh(), &[], 0), d.path(), Screen::Launcher);
    let out = h.on_event(ScreenEvent::Done { job: 99, result: Ok(d.path().to_path_buf()) });
    assert_eq!(out, Outcome::None);
    h.on_event(ScreenEvent::Progress { job: 99, line: "x".into() });
    assert!(h.progress.is_none());
}
