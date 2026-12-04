//! Install backend tests. Only `FakeSystem` and temp dirs: nothing here touches the real
//! registry, profile, PATH, Windows Terminal folders or `~/.nook`.

use std::path::Path;

use serde_json::{Value, json};

use super::cli::{self, Flags};
use super::fake::FakeSystem;
use super::profile;
use super::record::Record;
use super::steps::fragment::{fragment_path, scheme};
use super::steps::{Options, Status, StepId, build, explorer, github, path as path_step, shell};
use super::system::{System, record_path};

const YES: Flags = Flags { dry_run: false, yes: true };
const DRY: Flags = Flags { dry_run: true, yes: false };

fn opts() -> Options {
    Options { clone_dir: Some("D:\\code".into()) }
}

fn fake(dir: &Path) -> FakeSystem {
    FakeSystem::new(dir)
}

fn no_ask(_: &str) -> bool {
    panic!("must not ask");
}

fn setup(sys: &FakeSystem, step: Option<StepId>, flags: &Flags) -> String {
    let mut out = Vec::new();
    cli::setup(sys, step, &opts(), flags, &mut no_ask, &mut out).unwrap();
    String::from_utf8(out).unwrap()
}

fn uninstall(sys: &FakeSystem, flags: &Flags) -> String {
    let mut out = Vec::new();
    cli::uninstall(sys, flags, &mut no_ask, &mut out).unwrap();
    String::from_utf8(out).unwrap()
}

fn record(sys: &FakeSystem) -> Record {
    Record::load(sys, &record_path(sys)).unwrap()
}

/// apply, apply again (nothing changes), uninstall: the machine is exactly as before.
fn round_trip(sys: &FakeSystem, step: StepId) {
    let before = sys.snapshot();
    setup(sys, Some(step), &YES);
    assert_ne!(sys.snapshot(), before, "{step:?} changed nothing");
    let after = sys.snapshot();
    sys.clear_log();
    setup(sys, Some(step), &YES);
    assert_eq!(sys.snapshot(), after, "{step:?} second apply changed something");
    assert!(sys.writes().is_empty(), "{step:?} second apply wrote: {:?}", sys.writes());
    assert_eq!(build(step, &opts()).check(sys), Status::Done);
    uninstall(sys, &YES);
    assert_eq!(sys.snapshot(), before, "{step:?} uninstall left changes behind");
}

// ---- PATH ----

#[test]
fn path_round_trip_keeps_other_entries() {
    let d = tempfile::tempdir().unwrap();
    for original in ["C:\\a;C:\\b", "C:\\a;%USERPROFILE%\\bin;", ""] {
        let sys = fake(d.path()).with_path(original);
        round_trip(&sys, StepId::Path);
    }
}

#[test]
fn path_matches_case_insensitively_and_never_duplicates() {
    let d = tempfile::tempdir().unwrap();
    let sys = fake(d.path());
    let dir = path_step::exe_dir(&sys);
    let sys = sys.with_path(&format!("C:\\a;{};C:\\b", dir.to_uppercase()));
    assert_eq!(build(StepId::Path, &opts()).check(&sys), Status::Done);
    setup(&sys, Some(StepId::Path), &YES);
    assert!(sys.writes().is_empty());
    assert!(record(&sys).is_empty());
}

#[test]
fn path_uninstall_skips_an_entry_the_user_already_removed() {
    let d = tempfile::tempdir().unwrap();
    let sys = fake(d.path()).with_path("C:\\a");
    setup(&sys, Some(StepId::Path), &YES);
    sys.set_user_path("C:\\a").unwrap();
    let out = uninstall(&sys, &YES);
    assert!(out.contains("was not on your user PATH"), "{out}");
    assert_eq!(sys.get_user_path().as_deref(), Some("C:\\a"));
}

// ---- Explorer ----

#[test]
fn explorer_round_trip_with_wt() {
    let d = tempfile::tempdir().unwrap();
    let sys = fake(d.path()).with_which("wt").with_reg("Software\\Classes\\Directory\\shell\\other", "", "keep");
    round_trip(&sys, StepId::Explorer);
}

#[test]
fn explorer_keys_and_commands() {
    let d = tempfile::tempdir().unwrap();
    let sys = fake(d.path()).with_which("wt");
    setup(&sys, Some(StepId::Explorer), &YES);
    let exe = sys.current_exe().to_string_lossy().into_owned();
    for k in explorer::KEYS {
        assert_eq!(sys.get_string(k, "").as_deref(), Some("Open with nook"));
        assert_eq!(sys.get_string(k, "Icon"), Some(format!("\"{exe}\",0")));
        assert_eq!(sys.get_string(&format!("{k}\\command"), ""), Some(format!("wt.exe -d \"%V\" \"{exe}\" .")));
    }
    assert!(explorer::KEYS[0].ends_with(r"Directory\shell\nook"));
    assert!(explorer::KEYS[1].ends_with(r"Directory\Background\shell\nook"));
}

#[test]
fn explorer_falls_back_to_pwsh_without_wt() {
    let d = tempfile::tempdir().unwrap();
    let sys = fake(d.path());
    setup(&sys, Some(StepId::Explorer), &YES);
    let exe = sys.current_exe().to_string_lossy().into_owned();
    let cmd = sys.get_string(&format!("{}\\command", explorer::KEYS[1]), "").unwrap();
    assert_eq!(cmd, format!("pwsh -NoExit -Command \"& '{exe}' .\""));
    let plan = build(StepId::Explorer, &opts()).plan(&sys).join("\n");
    assert!(plan.contains("add HKCU\\Software\\Classes\\Directory\\shell\\nook"), "{plan}");
    assert!(plan.contains("Windows Terminal (wt.exe) not found"));
}

#[test]
fn explorer_uninstall_with_keys_already_gone_is_a_message() {
    let d = tempfile::tempdir().unwrap();
    let sys = fake(d.path());
    setup(&sys, Some(StepId::Explorer), &YES);
    for k in explorer::KEYS {
        sys.delete_tree(k).unwrap();
    }
    let out = uninstall(&sys, &YES);
    assert!(out.contains("was already gone"), "{out}");
    assert!(!sys.exists(&record_path(&sys)));
}

// ---- Shell ----

fn shell_sys(dir: &Path) -> FakeSystem {
    fake(dir).with_which("starship").with_font("JetBrains Mono Regular (TrueType)")
}

#[test]
fn shell_round_trip_keeps_a_crlf_profile_byte_identical() {
    let d = tempfile::tempdir().unwrap();
    for original in ["# mine\r\nSet-Alias g git\r\n", "# no final newline\r\nfoo", "line\nunix\n"] {
        let probe = shell_sys(d.path());
        let sys = shell_sys(d.path()).with_file(&probe.profile_path(), original.as_bytes());
        round_trip(&sys, StepId::Shell);
        assert_eq!(sys.file(&sys.profile_path()).unwrap(), original.as_bytes());
    }
}

#[test]
fn shell_creates_a_missing_profile_and_removes_it_again() {
    let d = tempfile::tempdir().unwrap();
    let sys = shell_sys(d.path());
    round_trip(&sys, StepId::Shell);
    assert!(!sys.exists(&sys.profile_path()));
}

#[test]
fn shell_profile_block_and_backup() {
    let d = tempfile::tempdir().unwrap();
    let probe = shell_sys(d.path());
    let p = probe.profile_path();
    let sys = shell_sys(d.path()).with_file(&p, b"old\r\n");
    setup(&sys, Some(StepId::Shell), &YES);
    setup(&sys, Some(StepId::Shell), &YES);
    let text = String::from_utf8(sys.file(&p).unwrap()).unwrap();
    assert_eq!(text.matches(profile::START).count(), 1);
    assert!(text.starts_with("old\r\n# >>> nook >>>\r\n"));
    assert!(text.contains("$env:STARSHIP_CONFIG = \""));
    assert!(text.contains("nook-starship.toml"));
    assert!(text.contains("Invoke-Expression (&starship init powershell)"));
    let bak = super::system::backup_path(&p);
    assert_eq!(sys.file(&bak).unwrap(), b"old\r\n");
    let r = record(&sys);
    let e = r.entries.iter().find(|e| e.target == p.to_string_lossy()).unwrap();
    assert_eq!(e.backup.as_deref(), Some(bak.to_string_lossy().as_ref()));
}

#[test]
fn shell_writes_the_starship_config_from_the_asset() {
    let d = tempfile::tempdir().unwrap();
    let sys = shell_sys(d.path());
    setup(&sys, Some(StepId::Shell), &YES);
    let cfg = shell::starship_config_path(&sys);
    assert!(cfg.ends_with(".config\\nook-starship.toml"));
    assert_eq!(sys.file(&cfg).unwrap(), shell::STARSHIP_TOML.as_bytes());
}

#[test]
fn winget_is_planned_only_when_starship_is_missing_and_run_only_on_apply() {
    let d = tempfile::tempdir().unwrap();
    // Starship present: not planned, not run.
    let with = shell_sys(d.path());
    let plan = build(StepId::Shell, &opts()).plan(&with).join("\n");
    assert!(plan.contains("Starship is already installed") && !plan.contains("winget"), "{plan}");
    setup(&with, Some(StepId::Shell), &YES);
    assert!(!with.log().iter().any(|l| l.contains("winget")));

    // Starship missing: planned in the dry run, but only run on apply.
    let without = fake(d.path()).script("winget install", 0, "ok");
    let out = setup(&without, Some(StepId::Shell), &DRY);
    assert!(out.contains("winget install --id Starship.Starship -e --accept-source-agreements --accept-package-agreements"));
    assert!(without.log().is_empty(), "dry run did something: {:?}", without.log());
    setup(&without, Some(StepId::Shell), &YES);
    let runs: Vec<_> = without.log().into_iter().filter(|l| l.starts_with("run winget")).collect();
    assert_eq!(runs, ["run winget install --id Starship.Starship -e --accept-source-agreements --accept-package-agreements"]);
    assert!(record(&without).entries.iter().any(|e| e.kind == super::record::Kind::Command));
}

#[test]
fn a_failed_winget_changes_nothing_and_records_nothing() {
    let d = tempfile::tempdir().unwrap();
    let sys = fake(d.path()).script("winget", 1, "");
    let mut out = Vec::new();
    let err = cli::setup(&sys, Some(StepId::Shell), &opts(), &YES, &mut no_ask, &mut out).unwrap_err();
    assert!(format!("{err:#}").contains("winget"), "{err:#}");
    assert!(sys.writes().is_empty());
    assert!(record(&sys).is_empty());
}

#[test]
fn fragment_is_valid_json_with_the_palette() {
    let d = tempfile::tempdir().unwrap();
    let sys = shell_sys(d.path());
    setup(&sys, Some(StepId::Shell), &YES);
    let path = fragment_path(&sys);
    assert!(path.ends_with("Microsoft\\Windows Terminal\\Fragments\\nook\\nook.json"));
    let v: Value = serde_json::from_slice(&sys.file(&path).unwrap()).unwrap();
    assert_eq!(v, scheme());
    let s = &v["schemes"][0];
    assert_eq!(s["name"], "nook");
    assert_eq!(s["background"], "#1a1f29");
    assert_eq!(s["foreground"], "#d3d8df");
    assert_eq!(s["green"], "#7ab86b");
    assert_eq!(s["red"], "#d97a6c");
    assert_eq!(s["yellow"], "#d4a35a");
    assert_eq!(s["blue"], "#8fa3bf");
    for k in ["black", "red", "green", "yellow", "blue", "purple", "cyan", "white", "brightBlack", "brightWhite"] {
        let c = s[k].as_str().unwrap_or_else(|| panic!("missing {k}"));
        assert!(c.len() == 7 && c.starts_with('#'), "{k}={c}");
    }
}

#[test]
fn font_check_reports_only() {
    let d = tempfile::tempdir().unwrap();
    let missing = fake(d.path()).with_which("starship");
    assert!(!shell::font_installed(&missing));
    let out = setup(&missing, Some(StepId::Shell), &DRY);
    assert!(out.contains("JetBrains Mono not found"), "{out}");
    assert!(!missing.log().iter().any(|l| l.contains("font")));
    assert!(shell::font_installed(&shell_sys(d.path())));
}

// ---- GitHub ----

const ACCOUNTS: &str = r#"{"hosts":{"github.com":[{"login":"octo","active":true}]}}"#;

#[test]
fn github_reads_accounts_through_system_run() {
    let d = tempfile::tempdir().unwrap();
    let sys = fake(d.path()).script("gh --version", 0, "gh 2").script("gh auth status --json hosts", 0, ACCOUNTS);
    let acc = github::gh_accounts(&sys).unwrap();
    assert_eq!(acc.len(), 1);
    assert_eq!(acc[0].login, "octo");
    assert!(fake(d.path()).run("gh", &[]).is_err());
    assert!(github::gh_accounts(&fake(d.path())).is_none());
    let (cmd, args) = github::login_command();
    assert_eq!(cmd, "gh");
    assert_eq!(args, crate::github::create::login_args());
    assert_eq!(github::parse_device_code("! First copy your one-time code: ABCD-1234").as_deref(), Some("ABCD-1234"));
}

#[test]
fn github_clone_dir_round_trip_preserves_other_keys() {
    let d = tempfile::tempdir().unwrap();
    let probe = fake(d.path());
    let cfg = super::system::config_path(&probe);
    for original in ["idle_minutes = 9\r\n[limits]\r\nweekly_tokens = 5\r\n", "notify = false\n# note"] {
        let sys = fake(d.path())
            .script("gh --version", 0, "gh 2")
            .script("gh auth status --json hosts", 0, ACCOUNTS)
            .with_file(&cfg, original.as_bytes());
        round_trip(&sys, StepId::Github);
        assert_eq!(sys.file(&cfg).unwrap(), original.as_bytes());
    }
    // A new config is created with the line first (valid TOML), then deleted again.
    let sys = fake(d.path());
    setup(&sys, Some(StepId::Github), &YES);
    assert_eq!(github::configured_clone_dir(&sys).as_deref(), Some("D:\\code"));
    uninstall(&sys, &YES);
    assert!(!sys.exists(&cfg));
}

#[test]
fn github_keeps_an_existing_clone_dir() {
    let d = tempfile::tempdir().unwrap();
    let probe = fake(d.path());
    let cfg = super::system::config_path(&probe);
    let sys = fake(d.path()).with_file(&cfg, b"clone_dir = \"E:\\\\mine\"\n");
    setup(&sys, Some(StepId::Github), &YES);
    assert!(sys.writes().is_empty());
    assert_eq!(github::configured_clone_dir(&sys).as_deref(), Some("E:\\mine"));
}

// ---- Claude (the Phase 2 merge runs on the real file system inside the temp dir) ----

#[test]
fn claude_round_trip_in_a_temp_home() {
    let d = tempfile::tempdir().unwrap();
    let sys = fake(d.path()).script("claude --version", 0, "2.1.0 (Claude Code)\n");
    let settings = d.path().join(".claude").join("settings.json");
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    let original = serde_json::to_string_pretty(&json!({"theme": "dark", "env": {"A": "1"}})).unwrap() + "\n";
    std::fs::write(&settings, &original).unwrap();

    assert_eq!(build(StepId::Claude, &opts()).check(&sys), Status::Todo);
    setup(&sys, Some(StepId::Claude), &YES);
    let installed = std::fs::read_to_string(&settings).unwrap();
    assert!(installed.contains("hooks") && installed.contains("statusLine") && installed.contains("\"theme\""));
    assert_eq!(build(StepId::Claude, &opts()).check(&sys), Status::Done);
    let again = std::fs::read_to_string(&settings).unwrap();
    setup(&sys, Some(StepId::Claude), &YES);
    assert_eq!(std::fs::read_to_string(&settings).unwrap(), again);
    assert_eq!(record(&sys).entries.len(), 1);

    uninstall(&sys, &YES);
    assert_eq!(std::fs::read_to_string(&settings).unwrap(), original);
    assert!(settings.with_extension("json.nook-bak").exists());
    assert!(record(&sys).is_empty());
}

#[test]
fn claude_missing_is_reported_in_the_plan() {
    let d = tempfile::tempdir().unwrap();
    let sys = fake(d.path());
    let plan = build(StepId::Claude, &opts()).plan(&sys).join("\n");
    assert!(plan.contains("`claude` not found"), "{plan}");
}

// ---- Record, uninstall, dry run ----

#[test]
fn uninstall_without_a_record_is_a_no_op() {
    let d = tempfile::tempdir().unwrap();
    let sys = fake(d.path()).with_path("C:\\a");
    let before = sys.snapshot();
    let out = uninstall(&sys, &YES);
    assert!(out.contains("nothing to uninstall"), "{out}");
    assert_eq!(sys.snapshot(), before);
    assert!(sys.writes().is_empty());
}

#[test]
fn dry_run_writes_nothing_for_setup_and_uninstall() {
    let d = tempfile::tempdir().unwrap();
    let sys = fake(d.path()).with_path("C:\\a");
    let out = setup(&sys, None, &DRY);
    assert!(out.contains("dry run"), "{out}");
    for title in ["Claude Code", "GitHub accounts", "Shell and prompt", "Explorer menu", "PATH"] {
        assert!(out.contains(title), "{title} missing from plan");
    }
    assert!(sys.writes().is_empty(), "{:?}", sys.writes());

    setup(&sys, Some(StepId::Explorer), &YES);
    sys.clear_log();
    let out = uninstall(&sys, &DRY);
    assert!(out.contains("delete HKCU\\Software\\Classes\\Directory\\shell\\nook"), "{out}");
    assert!(sys.writes().is_empty());
    assert_eq!(record(&sys).entries.len(), 2);
}

#[test]
fn bare_setup_without_yes_only_prints_the_plan() {
    let d = tempfile::tempdir().unwrap();
    let sys = fake(d.path());
    let out = setup(&sys, None, &Flags { dry_run: false, yes: false });
    assert!(out.contains("nothing was changed"), "{out}");
    assert!(sys.writes().is_empty());
}

#[test]
fn a_named_step_asks_first() {
    let d = tempfile::tempdir().unwrap();
    let sys = fake(d.path());
    let mut asked = Vec::new();
    let mut no = |p: &str| {
        asked.push(p.to_string());
        false
    };
    let mut out = Vec::new();
    cli::setup(&sys, Some(StepId::Explorer), &opts(), &Flags { dry_run: false, yes: false }, &mut no, &mut out).unwrap();
    assert_eq!(asked.len(), 1);
    assert!(sys.writes().is_empty());
    assert!(String::from_utf8(out).unwrap().contains("cancelled"));
}

#[test]
fn full_setup_then_uninstall_restores_everything_in_reverse() {
    let d = tempfile::tempdir().unwrap();
    let probe = shell_sys(d.path());
    let sys = shell_sys(d.path())
        .with_which("wt")
        .with_path("C:\\a")
        .with_file(&probe.profile_path(), b"# mine\r\n")
        .script("gh --version", 0, "gh 2")
        .script("gh auth status --json hosts", 0, ACCOUNTS)
        .script("claude --version", 0, "2.1.0");
    let before = sys.snapshot();
    setup(&sys, None, &YES);
    let steps: Vec<_> = record(&sys).entries.iter().map(|e| e.step.clone()).collect();
    for s in ["claude", "github", "shell", "explorer", "path"] {
        assert!(steps.iter().any(|x| x == s), "{s} not recorded: {steps:?}");
    }
    uninstall(&sys, &YES);
    assert_eq!(sys.snapshot(), before);
}
