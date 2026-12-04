//! The wizard against `FakeSystem`, a fake `gh` login and temp folders. Nothing here touches
//! the real registry, profile, PATH, `gh` or `~/.nook`.

use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tempfile::TempDir;

use super::login::fake::FakeLogin;
use super::*;
use crate::app::clip;
use crate::input::{Key, Mods};
use crate::install::cli::{Flags, SetupMode, setup_mode};
use crate::install::fake::FakeSystem;
use crate::install::record::Record;
use crate::install::steps::StepId;
use crate::install::system::{config_path, record_path};
use crate::ui::{Block, StepState, Tone};

const CODE_LINES: [&str; 2] =
    ["! First copy your one-time code: F3KD-82QA", "- Press Enter to open github.com in your browser..."];
const ALICE: &str = r#"{"hosts":{"github.com":[{"state":"success","active":true,"host":"github.com","login":"alice"}]}}"#;

struct H {
    w: Wizard,
    rx: Receiver<WizEvent>,
    sys: Arc<FakeSystem>,
    raw: Arc<Mutex<Vec<String>>>,
    urls: Arc<Mutex<Vec<String>>>,
    _dir: TempDir,
}

/// A wizard on a fake machine whose home is a temp folder; `fake` adds scripted commands.
fn harness(start: Option<StepId>, login: FakeLogin, fake: impl FnOnce(FakeSystem) -> FakeSystem) -> H {
    let dir = tempfile::tempdir().unwrap();
    let sys = Arc::new(fake(FakeSystem::new(dir.path())));
    let (tx, rx) = mpsc::channel();
    let (raw, urls) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Vec::new())));
    let (r2, u2) = (raw.clone(), urls.clone());
    let env = WizEnv {
        sys: sys.clone(),
        login: Arc::new(login),
        notify: Arc::new(move |e| {
            let _ = tx.send(e);
        }),
        write_raw: Arc::new(move |s| r2.lock().unwrap().push(s.to_string())),
        open_url: Arc::new(move |u| u2.lock().unwrap().push(u.to_string())),
        default_clone_dir: r"D:\projects".into(),
    };
    H { w: Wizard::new(env, start), rx, sys, raw, urls, _dir: dir }
}

fn plain() -> FakeLogin {
    FakeLogin::new(&[], 0)
}

fn key(h: &mut H, k: Key) -> Outcome {
    h.w.key(k, Mods::default())
}

fn typed(h: &mut H, text: &str) {
    for c in text.chars() {
        key(h, Key::Char(c));
    }
}

/// Feed worker events to the wizard until `done` is true (5 s at most).
fn wait(h: &mut H, what: &str, done: impl Fn(&Wizard) -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !done(&h.w) {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        if let Ok(ev) = h.rx.recv_timeout(Duration::from_millis(20)) {
            h.w.on_event(ev);
        }
    }
}

fn plan_lines(h: &H) -> Vec<String> {
    match &h.w.phase {
        Phase::Confirm(l) => l.clone(),
        other => panic!("expected a plan, got {other:?}"),
    }
}

fn has_row(v: &crate::ui::SetupView, key: &str, tone: Tone) -> bool {
    v.card.blocks.iter().any(|b| matches!(b, Block::Table { rows, .. } if rows.iter().any(|(k, _, t)| k == key && *t == tone)))
}

#[test]
fn navigation_enter_skip_esc_and_no_way_back_from_step_one() {
    let mut h = harness(None, plain(), |f| f);
    assert_eq!(h.w.step(), WELCOME);
    // Nothing is before the welcome step: esc leaves the wizard and the step does not move.
    assert_eq!(key(&mut h, Key::Esc), Outcome::Close);
    assert_eq!(h.w.step(), WELCOME);
    assert!(!h.w.view().can_skip, "the welcome step cannot be skipped");

    assert_eq!(key(&mut h, Key::Enter), Outcome::None);
    assert_eq!(h.w.step(), CLAUDE);
    assert!(h.w.view().can_skip);
    key(&mut h, Key::Char('s'));
    assert_eq!(h.w.step(), GITHUB);
    assert_eq!(h.w.rows[CLAUDE].state, StepState::Skipped);
    assert_eq!(h.w.rows[GITHUB].state, StepState::Current);

    key(&mut h, Key::Esc);
    assert_eq!(h.w.step(), CLAUDE);
    assert_eq!(h.w.rows[CLAUDE].state, StepState::Current);
    assert_eq!(h.w.rows[GITHUB].state, StepState::Todo);

    for _ in 0..4 {
        key(&mut h, Key::Char('s'));
    }
    assert_eq!(h.w.step(), DONE);
    key(&mut h, Key::Char('s'));
    assert_eq!(h.w.step(), DONE, "no skip on the last step");
    assert_eq!(h.w.view().primary, "open nook");
    assert_eq!(key(&mut h, Key::Enter), Outcome::Finished);
    let mut mods = Mods::default();
    mods.ctrl = true;
    assert_eq!(h.w.key(Key::Char('q'), mods), Outcome::Quit);
}

#[test]
fn setup_at_a_step_starts_there() {
    for (id, at) in [(StepId::Claude, CLAUDE), (StepId::Github, GITHUB), (StepId::Shell, SHELL), (StepId::Explorer, EXPLORER), (StepId::Path, EXPLORER)] {
        let h = harness(Some(id), plain(), |f| f);
        assert_eq!((h.w.step(), h.w.rows[at].state), (at, StepState::Current));
    }
}

#[test]
fn first_enter_shows_the_exact_plan_second_applies_and_records() {
    let mut h = harness(Some(StepId::Explorer), plain(), |f| f.with_which("wt"));
    assert_eq!(h.w.view().primary, "review changes");
    key(&mut h, Key::Enter);
    let plan = plan_lines(&h).join("\n");
    assert!(plan.contains(r"Software\Classes\Directory\shell\nook"), "{plan}");
    assert!(plan.contains("user PATH"), "{plan}");
    assert_eq!(h.w.view().primary, "apply");
    assert!(h.w.view().card.blocks.iter().any(|b| matches!(b, Block::Plan { .. })));
    assert!(h.sys.writes().is_empty(), "the first enter changes nothing: {:?}", h.sys.writes());
    assert!(h.sys.file(&record_path(&*h.sys)).is_none());

    // esc cancels the plan; enter shows it again.
    key(&mut h, Key::Esc);
    assert!(matches!(h.w.phase, Phase::Edit));
    key(&mut h, Key::Enter);

    key(&mut h, Key::Enter);
    assert!(matches!(h.w.phase, Phase::Applying));
    assert!(h.w.busy());
    wait(&mut h, "the apply", |w| matches!(w.phase, Phase::Result { .. }));
    assert!(matches!(&h.w.phase, Phase::Result { error: None, .. }));
    let writes = h.sys.writes().join("\n");
    assert!(writes.contains("reg set") && writes.contains("set user path"), "{writes}");
    let rec = Record::load(&*h.sys, &record_path(&*h.sys)).unwrap();
    let steps: Vec<_> = rec.entries.iter().map(|e| e.step.as_str()).collect();
    assert!(steps.contains(&"explorer") && steps.contains(&"path"), "{steps:?}");
    assert!(h.w.items.iter().all(|i| i.state == CheckState::Done), "items are re-read after applying");

    key(&mut h, Key::Enter);
    assert_eq!(h.w.step(), DONE);
    assert_eq!(h.w.rows[EXPLORER].state, StepState::Done);
    // The last step lists what the record holds.
    let v = h.w.view();
    assert!(has_row(&v, "explorer", Tone::Accent) && has_row(&v, "path", Tone::Accent));
}

#[test]
fn space_unchecks_an_item_and_the_plan_follows() {
    let mut h = harness(Some(StepId::Explorer), plain(), |f| f);
    key(&mut h, Key::Down);
    key(&mut h, Key::Char(' '));
    assert!(!h.w.items[1].checked);
    key(&mut h, Key::Enter);
    let plan = plan_lines(&h).join("\n");
    assert!(plan.contains("Directory") && !plan.contains("user PATH"), "{plan}");
    // With everything unchecked, enter just continues.
    key(&mut h, Key::Esc);
    key(&mut h, Key::Up);
    key(&mut h, Key::Char(' '));
    key(&mut h, Key::Enter);
    assert_eq!(h.w.step(), DONE);
    assert_eq!(h.w.rows[EXPLORER].state, StepState::Skipped);
    assert!(h.sys.writes().is_empty());
}

#[test]
fn an_apply_error_is_shown_inline_and_the_wizard_continues() {
    let mut h = harness(Some(StepId::Shell), plain(), |f| f.script("winget install", 1, "boom"));
    key(&mut h, Key::Enter);
    let plan = plan_lines(&h).join("\n");
    assert!(plan.contains("winget install --id Starship.Starship -e"), "{plan}");
    key(&mut h, Key::Enter);
    wait(&mut h, "the apply", |w| matches!(w.phase, Phase::Result { .. }));
    let Phase::Result { error: Some(e), .. } = &h.w.phase else { panic!("expected an error") };
    assert!(e.contains("winget") && e.contains("boom"), "{e}");
    assert_eq!(h.w.rows[SHELL].state, StepState::Failed);
    let v = h.w.view();
    assert!(has_row(&v, "failed", Tone::Danger));
    assert_eq!(h.w.rows[SHELL].status, "failed");

    // r goes back to the choices to try again.
    key(&mut h, Key::Char('r'));
    assert!(matches!(h.w.phase, Phase::Edit));
    assert_eq!(h.w.rows[SHELL].state, StepState::Current);
    key(&mut h, Key::Enter);
    key(&mut h, Key::Enter);
    wait(&mut h, "the second apply", |w| matches!(w.phase, Phase::Result { .. }));

    // enter moves on; the failure stays in the rail.
    key(&mut h, Key::Enter);
    assert_eq!(h.w.step(), EXPLORER);
    assert_eq!(h.w.rows[SHELL].state, StepState::Failed);
}

#[test]
fn shell_checkboxes_choose_the_parts() {
    let mut h = harness(Some(StepId::Shell), plain(), |f| f.with_which("starship"));
    // Starship is installed: only the prompt and the scheme are offered.
    assert_eq!(h.w.items[0].state, CheckState::Done);
    key(&mut h, Key::Down);
    key(&mut h, Key::Down);
    key(&mut h, Key::Char(' '));
    key(&mut h, Key::Enter);
    let plan = plan_lines(&h).join("\n");
    assert!(plan.contains("nook-starship.toml") && plan.contains("$PROFILE") || plan.contains("PowerShell_profile"), "{plan}");
    assert!(!plan.contains("Windows Terminal colour scheme"), "{plan}");
    assert!(!plan.contains("winget"), "{plan}");
    // Font check is info, never a checkbox.
    assert!(has_row(&h.w.view(), "font", Tone::Warn));
}

#[test]
fn github_login_parses_the_code_copies_it_and_refreshes_accounts() {
    let login = FakeLogin::new(&CODE_LINES, 0);
    let mut h = harness(Some(StepId::Github), login, |f| f.script("gh --version", 0, "gh version 2").script("gh auth status --json hosts", 0, ALICE));
    wait(&mut h, "the accounts", |w| matches!(&w.gh, GhInfo::List(a) if a.len() == 1) && !w.overview.is_empty());
    let reads = |h: &H| h.sys.log().iter().filter(|l| l.starts_with("run gh auth status --json hosts")).count();
    let before = reads(&h);
    let v = h.w.view();
    assert!(v.card.blocks.iter().any(|b| matches!(b, Block::Accounts { rows } if rows[0].login == "alice" && rows[0].active)));

    key(&mut h, Key::Char('c'));
    assert!(h.raw.lock().unwrap().is_empty(), "nothing to copy before the code arrives");
    key(&mut h, Key::Char('a'));
    wait(&mut h, "the code", |w| matches!(&w.login, LoginState::Running { code: Some(_), .. }));
    let v = h.w.view();
    assert!(v.card.blocks.iter().any(|b| matches!(b, Block::Numbered { value: Some(c), emphasis: true, .. } if c == "F3KD-82QA")));
    assert!(v.card.blocks.iter().any(|b| matches!(b, Block::Waiting { text } if text == "waiting for approval")));
    assert!(v.card.blocks.iter().any(|b| matches!(b, Block::Numbered { value: Some(u), .. } if u == "github.com/login/device")));
    assert!(v.card.blocks.iter().any(|b| matches!(b, Block::Accounts { rows } if rows.iter().any(|r| r.pending.is_some()))));

    key(&mut h, Key::Char('c'));
    assert_eq!(*h.raw.lock().unwrap(), vec![clip::osc52("F3KD-82QA")]);
    assert_eq!(h.raw.lock().unwrap()[0], "\x1b]52;c;RjNLRC04MlFB\x07");
    key(&mut h, Key::Char('o'));
    assert_eq!(*h.urls.lock().unwrap(), vec!["https://github.com/login/device".to_string()]);

    // Exit 0: the sign-in is over and the accounts are read again.
    wait(&mut h, "the sign-in to finish", |w| matches!(w.login, LoginState::Idle) && matches!(w.gh, GhInfo::Loading));
    wait(&mut h, "the refreshed accounts", |w| matches!(w.gh, GhInfo::List(_)));
    assert_eq!(reads(&h), before + 1, "{:?}", h.sys.log());
    // `a` again while idle starts another sign-in (add another account).
    key(&mut h, Key::Char('a'));
    assert!(matches!(h.w.login, LoginState::Running { id: 2, .. }));
}

#[test]
fn a_failed_login_is_shown_and_can_be_retried() {
    let mut h = harness(Some(StepId::Github), FakeLogin::new(&["error: boom"], 1), |f| f);
    key(&mut h, Key::Char('a'));
    wait(&mut h, "the failure", |w| matches!(w.login, LoginState::Failed(_)));
    assert!(has_row(&h.w.view(), "failed", Tone::Danger));
    key(&mut h, Key::Char('a'));
    assert!(matches!(h.w.login, LoginState::Running { .. }));
}

#[test]
fn clone_folder_field_edits_when_focused_and_is_saved_to_the_config() {
    let mut h = harness(Some(StepId::Github), plain(), |f| f);
    assert_eq!(h.w.clone_dir, r"D:\projects");
    // Not focused: `a` is the sign-in key, not text.
    key(&mut h, Key::Tab);
    assert!(h.w.focus_input);
    typed(&mut h, r"\x");
    assert_eq!(h.w.clone_dir, r"D:\projects\x");
    key(&mut h, Key::Left);
    key(&mut h, Key::Backspace);
    typed(&mut h, "a");
    assert_eq!(h.w.clone_dir, r"D:\projectsax");
    assert!(matches!(h.w.login, LoginState::Idle), "typing `a` must not start a sign-in");
    h.w.paste(r"b");
    assert_eq!(h.w.clone_dir, r"D:\projectsabx");
    key(&mut h, Key::Home);
    key(&mut h, Key::Delete);
    assert_eq!(h.w.clone_dir, r":\projectsabx");
    key(&mut h, Key::Enter);
    assert!(!h.w.focus_input);
    h.w.clone_dir = r"D:\code".into();
    assert!(h.w.view().card.blocks.iter().any(|b| matches!(b, Block::Input { value, .. } if value == r"D:\code")));

    key(&mut h, Key::Enter);
    let plan = plan_lines(&h).join("\n");
    assert!(plan.contains("clone_dir") && plan.contains("config.toml"), "{plan}");
    assert!(h.sys.file(&config_path(&*h.sys)).is_none());
    key(&mut h, Key::Enter);
    wait(&mut h, "the apply", |w| matches!(w.phase, Phase::Result { .. }));
    let cfg = String::from_utf8(h.sys.file(&config_path(&*h.sys)).unwrap()).unwrap();
    assert!(cfg.starts_with("clone_dir = "), "{cfg}");
    let rec = Record::load(&*h.sys, &record_path(&*h.sys)).unwrap();
    assert!(rec.entries.iter().any(|e| e.step == "github"));
    // Now set: the field is shown but not editable.
    assert!(h.w.clone_locked);
    key(&mut h, Key::Esc);
    key(&mut h, Key::Enter);
    key(&mut h, Key::Tab);
    assert!(!h.w.focus_input);
}

#[test]
fn claude_step_plans_with_the_real_hooks_merge() {
    let mut h = harness(Some(StepId::Claude), plain(), |f| f.script("claude --version", 0, "2.1.0 (Claude Code)\n"));
    assert_eq!(h.w.claude.as_deref(), Some("2.1.0 (Claude Code)"));
    key(&mut h, Key::Enter);
    let plan = plan_lines(&h).join("\n");
    assert!(plan.contains("add nook hooks") && plan.contains("statusLine"), "{plan}");
    let settings = h._dir.path().join(".claude").join("settings.json");
    assert!(!settings.exists(), "the plan must not write settings.json");
    key(&mut h, Key::Enter);
    wait(&mut h, "the apply", |w| matches!(w.phase, Phase::Result { .. }));
    assert!(settings.exists());
    assert!(matches!(&h.w.phase, Phase::Result { error: None, .. }));
    assert!(h.w.items[0].state == CheckState::Done);
}

#[test]
fn welcome_lists_what_each_step_may_change() {
    let mut h = harness(None, plain(), |f| f);
    wait(&mut h, "the overview", |w| !w.overview.is_empty());
    let titles: Vec<_> = h.w.overview.iter().map(|(t, _)| t.as_str()).collect();
    assert_eq!(titles, ["Claude Code", "GitHub accounts", "Shell and prompt", "Explorer menu", "PATH"]);
    let v = h.w.view();
    assert!(v.card.blocks.iter().any(|b| matches!(b, Block::Note { text } if text.contains("Nothing happens without your confirmation"))));
}

#[test]
fn first_run_shows_once() {
    let dir = tempfile::tempdir().unwrap();
    let p = first_run::Paths {
        installed: dir.path().join("nook").join("installed.json"),
        config: dir.path().join("nook").join("config.toml"),
        seen: dir.path().join("nook").join("setup-seen"),
    };
    assert!(first_run::needed(&p));
    first_run::mark_seen(&p);
    assert!(p.seen.exists());
    assert!(!first_run::needed(&p), "closing the wizard in any way means it never opens by itself again");
    std::fs::remove_file(&p.seen).unwrap();
    assert!(first_run::needed(&p));
    std::fs::write(&p.config, "").unwrap();
    assert!(!first_run::needed(&p), "a config means nook was used before");
    std::fs::remove_file(&p.config).unwrap();
    std::fs::write(&p.installed, "{}").unwrap();
    assert!(!first_run::needed(&p), "a record means setup ran before");
}

#[test]
fn setup_opens_the_wizard_unless_dry_run_or_yes() {
    let f = |dry_run, yes| Flags { dry_run, yes };
    assert_eq!(setup_mode(None, &f(false, false)), SetupMode::Wizard(None));
    assert_eq!(setup_mode(Some(StepId::Github), &f(false, false)), SetupMode::Wizard(Some(StepId::Github)));
    assert_eq!(setup_mode(None, &f(true, false)), SetupMode::Plain);
    assert_eq!(setup_mode(None, &f(false, true)), SetupMode::Plain);
    assert_eq!(setup_mode(Some(StepId::Shell), &f(true, true)), SetupMode::Plain);
}

#[test]
fn the_fixture_view_is_the_design_github_step() {
    let v = fixture::snapshot_github().view();
    assert_eq!(v.current, GITHUB);
    assert_eq!(v.spin, 0);
    assert_eq!(v.steps.len(), 6);
    assert!(v.card.blocks.iter().any(|b| matches!(b, Block::Numbered { value: Some(c), emphasis: true, .. } if c == "F3KD-82QA")));
    assert!(v.card.blocks.iter().any(|b| matches!(b, Block::Input { value, .. } if value == r"D:\projects\")));
}
