//! Worker threads of the screens: git marks of recent rows, the GitHub refresh, local-clone
//! detection, and clone / create with live status lines. Each reports through `Env::notify`.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use super::{Env, Fresh, Host, Job, JobKind, Screen, ScreenEvent, Tools};
use crate::github::cache::{self, Cache};
use crate::github::create::{self, CreateForm};
use crate::github::local;
use crate::github::{accounts, repos};
use crate::recent;

/// Percentage lines closer together than this are dropped (git rewrites one line many times).
const LINE_EVERY: Duration = Duration::from_millis(80);

impl Host {
    /// Register the clone or create that is about to start.
    pub(super) fn begin_job(&mut self, kind: JobKind, from: Screen) -> u64 {
        let id = self.next_job;
        self.next_job += 1;
        self.job = Some(Job { id, kind, from });
        id
    }
}

/// Read the branch and dirty state of each recent workspace, one event per path.
pub(super) fn spawn_marks(env: &Env, paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    let notify = env.notify.clone();
    thread::spawn(move || {
        for path in paths {
            let mark = recent::git_mark(&path);
            notify(ScreenEvent::Mark { path, mark });
        }
    });
}

/// Refresh accounts, owners and repos from GitHub and save the cache.
pub(super) fn spawn_repos(env: &Env) {
    let (tools, notify, file) = (env.tools.clone(), env.notify.clone(), env.cache_file.clone());
    thread::spawn(move || notify(ScreenEvent::Repos(fetch(tools.as_ref(), &file))));
}

pub(super) fn fetch(tools: &dyn Tools, cache_file: &Path) -> Result<Fresh, String> {
    let gh = tools.gh();
    let accounts = accounts::accounts(gh).map_err(|e| format!("{e:#}"))?;
    if accounts.is_empty() {
        return Err("GitHub is not connected. Run `gh auth login` in the shell tab.".into());
    }
    let owners = repos::owners(gh, &accounts);
    let old = cache::load(cache_file);
    let mut lists = BTreeMap::new();
    let mut first_err = None;
    for o in &owners {
        match repos::list(gh, &o.login, &o.account) {
            Ok(l) => {
                lists.insert(o.login.clone(), l);
            }
            Err(e) => {
                first_err.get_or_insert_with(|| format!("{}: {e:#}", o.login));
                // Keep what the last good fetch had for this owner.
                if let Some(l) = old.repos.get(&o.login) {
                    lists.insert(o.login.clone(), l.clone());
                }
            }
        }
    }
    if lists.is_empty()
        && let Some(e) = first_err
    {
        return Err(e.lines().next().unwrap_or("could not list repos").to_string());
    }
    let fetched_ms = chrono::Utc::now().timestamp_millis().max(0) as u64;
    let cache = Cache { fetched_ms, owners, repos: lists };
    if !cache_file.as_os_str().is_empty() {
        let _ = cache::save(cache_file, &cache);
    }
    Ok(Fresh { cache, accounts: accounts.len() })
}

/// Find the repos already on this PC: recent workspaces and folders in the clone folder
/// whose `origin` is a GitHub repo.
pub(super) fn spawn_locals(env: &Env) {
    if env.recent_file.as_os_str().is_empty() && env.clone_dir.as_os_str().is_empty() {
        return;
    }
    let (notify, recent_file, clone_dir) = (env.notify.clone(), env.recent_file.clone(), env.clone_dir.clone());
    thread::spawn(move || {
        let recent: Vec<PathBuf> = recent::load(&recent_file).into_iter().map(|r| r.path).collect();
        let mut found: HashMap<String, PathBuf> = HashMap::new();
        for dir in local::candidates(&recent, &clone_dir) {
            if let Some(key) = local::origin_url(&dir).and_then(|u| local::normalize(&u)) {
                found.entry(key).or_insert(dir);
            }
        }
        notify(ScreenEvent::Locals(found));
    });
}

/// `gh repo clone owner/name <clone_dir>/<name>`, reporting lines as they arrive.
pub(super) fn spawn_clone(env: &Env, job: u64, owner: String, name: String, account: Option<String>) {
    let dest = env.clone_dir.join(&name);
    let args = create::clone_args(&owner, &name, &dest);
    spawn_stream(env, job, args, account, dest);
}

/// `gh repo create … --clone` in the clone folder; the new repo lands in `<clone_dir>/<name>`.
pub(super) fn spawn_create(env: &Env, job: u64, form: CreateForm, account: String) {
    let dest = env.clone_dir.join(&form.name);
    spawn_stream(env, job, create::create_args(&form), Some(account), dest);
}

fn spawn_stream(env: &Env, job: u64, args: Vec<String>, account: Option<String>, dest: PathBuf) {
    let (tools, notify, dir) = (env.tools.clone(), env.notify.clone(), env.clone_dir.clone());
    thread::spawn(move || {
        let result = stream(tools.as_ref(), &args, &dir, account.as_deref(), &dest, &mut |line| {
            notify(ScreenEvent::Progress { job, line: line.to_string() });
        });
        notify(ScreenEvent::Done { job, result });
    });
}

/// Run one streamed gh command; `Ok(dest)` when it exits 0, else gh's last line.
pub(super) fn stream(
    tools: &dyn Tools,
    args: &[String],
    cwd: &Path,
    account: Option<&str>,
    dest: &Path,
    on_line: &mut dyn FnMut(&str),
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(cwd).map_err(|e| format!("cannot create {}: {e}", cwd.display()))?;
    let env = account.and_then(|a| accounts::token_env(tools.gh(), a).ok()).unwrap_or_default();
    let env = accounts::env_refs(&env);
    let (mut last, mut sent) = (String::new(), None::<Instant>);
    let status = tools
        .stream(args, cwd, &env, &mut |l| {
            let l = l.trim();
            if l.is_empty() {
                return;
            }
            last = l.to_string();
            if !l.contains('%') || sent.is_none_or(|t| t.elapsed() >= LINE_EVERY) {
                if l.contains('%') {
                    sent = Some(Instant::now());
                }
                on_line(l);
            }
        })
        .map_err(|e| format!("{e:#}"))?;
    if status == 0 {
        Ok(dest.to_path_buf())
    } else if last.is_empty() {
        Err(format!("gh exited with status {status}"))
    } else {
        Err(last)
    }
}
