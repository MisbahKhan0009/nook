//! nook: a terminal workspace for Claude Code.
//!
//! `nook [PATH] [-- CLAUDE_ARGS...]` opens the workspace (Phase 1); bare `nook` runs the launcher
//! first (Phase 5). The `hook`, `statusline` and `spike` subcommands are the Phase 0 tooling; `dev` is hidden and renders screens
//! headless for design comparison.

mod app;
mod bench;
mod bg;
mod capture;
mod config;
mod explorer;
mod folders;
mod github;
mod glyphs;
mod ingest;
mod input;
mod install;
mod music;
mod notify;
mod paths;
mod pty;
mod recent;
mod review;
mod screens;
mod setup;
mod spike;
mod sysstats;
mod theme;
mod timelog;
mod ui;
mod wizard;

use std::path::PathBuf;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "nook",
    version,
    about = "Terminal workspace for Claude Code",
    // `nook hook Stop` is a subcommand; `nook C:\x` is a path. Not both at once.
    args_conflicts_with_subcommands = true
)]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
    /// Project folder to open (default: the current directory).
    path: Option<PathBuf>,
    /// Arguments passed to `claude`, after `--`.
    #[arg(last = true)]
    claude_args: Vec<String>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Called by Claude Code hooks. Reads the hook JSON on stdin and records it.
    Hook {
        /// Hook event name, e.g. PreToolUse.
        event: String,
    },
    /// Called by Claude Code's statusLine. Records the JSON and prints a short line.
    Statusline,
    /// Set nook up on this PC: Claude Code hooks, GitHub, shell and prompt, Explorer menu, PATH.
    /// Opens the setup wizard (at the step, if given); --dry-run and --yes skip the screen.
    Setup {
        /// Only this step.
        #[arg(value_enum)]
        step: Option<install::steps::StepId>,
        /// Print the plan and change nothing.
        #[arg(long)]
        dry_run: bool,
        /// Apply without asking.
        #[arg(long, short = 'y')]
        yes: bool,
        /// Folder for new GitHub clones (default: ~/projects), used when the config has none.
        #[arg(long)]
        clone_dir: Option<String>,
    },
    /// Undo what `nook setup` recorded in ~/.nook/installed.json, newest change first.
    Uninstall {
        /// Print the plan and change nothing.
        #[arg(long)]
        dry_run: bool,
        /// Undo without asking.
        #[arg(long, short = 'y')]
        yes: bool,
    },
    /// Run a command as a tracked background process (used by the PreToolUse hook).
    Run {
        /// Pane that started it.
        #[arg(long)]
        pane: Option<String>,
        /// Who started it: an agent id, or main.
        #[arg(long, default_value = "main")]
        by: String,
        /// The command, after `--`.
        #[arg(last = true)]
        cmd: Vec<String>,
    },
    /// Phase 0 spike tools.
    Spike {
        #[command(subcommand)]
        cmd: SpikeCmd,
    },
    /// Developer tools.
    #[command(hide = true)]
    Dev {
        #[command(subcommand)]
        cmd: DevCmd,
    },
}

#[derive(Subcommand)]
enum DevCmd {
    /// Render a screen headless to an HTML file (exact cell colors).
    Snapshot {
        #[arg(long, value_enum, default_value = "workspace")]
        screen: app::headless::Screen,
        #[arg(long, default_value_t = 184)]
        cols: u16,
        #[arg(long, default_value_t = 45)]
        rows: u16,
        /// Project folder to show (default: the current directory).
        #[arg(long, default_value = ".")]
        path: PathBuf,
        /// Feed a directory of captured fixtures through the ingest reducers.
        #[arg(long)]
        fixtures: Option<PathBuf>,
        #[arg(long)]
        out: PathBuf,
    },
    /// Print every glyph with its ASCII fallback, for the terminal font check.
    Glyphs,
    /// Play one move against the hardest Chess and Go bots and sample RAM while they think.
    BenchGames,
}

#[derive(Subcommand)]
enum SpikeCmd {
    /// Add nook's capture hooks and statusLine to ~/.claude/settings.json (backs it up first).
    Install {
        /// Replace an existing statusLine (it is saved and restored on uninstall).
        #[arg(long)]
        force_statusline: bool,
    },
    /// Remove nook's entries from ~/.claude/settings.json.
    Uninstall,
    /// Summarize captured payloads into a markdown findings file.
    Report {
        /// Output file.
        #[arg(long, default_value = "docs/phase0-findings.md")]
        out: String,
        /// Only use captures whose session_id starts with this (other sessions are ignored).
        #[arg(long)]
        session: Option<String>,
    },
    /// Run a command (default: claude) inside an embedded terminal pane.
    Pty {
        /// Command and arguments to run. Defaults to `claude`.
        #[arg(trailing_var_arg = true)]
        cmd: Vec<String>,
    },
}

/// Bare `nook`: the setup wizard first on a PC nook has never seen, then the launcher on its
/// own terminal, then the workspace it picked (if any).
fn launch() -> anyhow::Result<()> {
    let seen = wizard::first_run::Paths::real();
    if wizard::first_run::needed(&seen) {
        let (cfg, _) = config::load();
        if wizard::run::run(None, cfg.ascii_fallback, &seen)? == wizard::run::Exit::Quit {
            return Ok(());
        }
    }
    let (cfg, _) = config::load();
    match screens::standalone::run(&cfg)? {
        Some(dir) => app::run(dir, Vec::new()),
        None => Ok(()),
    }
}

/// `nook setup` on the real machine. Only the user runs this.
fn run_setup(step: Option<install::steps::StepId>, dry_run: bool, yes: bool, clone_dir: Option<String>) -> anyhow::Result<()> {
    use install::system::System;
    let sys = install::real::RealSystem;
    let clone_dir = clone_dir.or_else(|| Some(sys.home().join("projects").to_string_lossy().into_owned()));
    let opts = install::steps::Options { clone_dir };
    let flags = install::cli::Flags { dry_run, yes };
    if let install::cli::SetupMode::Wizard(at) = install::cli::setup_mode(step, &flags) {
        let (cfg, _) = config::load();
        let seen = wizard::first_run::Paths::real();
        return match wizard::run::run(at, cfg.ascii_fallback, &seen)? {
            wizard::run::Exit::Finished => launch(),
            _ => Ok(()),
        };
    }
    install::cli::setup(&sys, step, &opts, &flags, &mut install::cli::ask_stdin, &mut std::io::stdout())
}

/// `nook uninstall` on the real machine. Only the user runs this.
fn run_uninstall(dry_run: bool, yes: bool) -> anyhow::Result<()> {
    let flags = install::cli::Flags { dry_run, yes };
    install::cli::uninstall(&install::real::RealSystem, &flags, &mut install::cli::ask_stdin, &mut std::io::stdout())
}

fn main() {
    let cli = Cli::parse();
    let result = match cli.cmd {
        None => match cli.path {
            // Bare `nook`: pick a workspace first.
            None if cli.claude_args.is_empty() => launch(),
            path => app::run(path.unwrap_or_else(|| PathBuf::from(".")), cli.claude_args),
        },
        // Hooks and statusline must never fail loudly: Claude Code would show errors.
        Some(Cmd::Hook { event }) => {
            capture::hook(&event);
            Ok(())
        }
        Some(Cmd::Statusline) => {
            capture::statusline();
            Ok(())
        }
        Some(Cmd::Run { pane, by, cmd }) => match bg::run::run_cli(pane, by, cmd) {
            Ok(code) => std::process::exit(code),
            Err(e) => Err(e),
        },
        Some(Cmd::Setup { step, dry_run, yes, clone_dir }) => run_setup(step, dry_run, yes, clone_dir),
        Some(Cmd::Uninstall { dry_run, yes }) => run_uninstall(dry_run, yes),
        Some(Cmd::Spike { cmd }) => match cmd {
            SpikeCmd::Install { force_statusline } => spike::settings::install(force_statusline),
            SpikeCmd::Uninstall => spike::settings::uninstall(),
            SpikeCmd::Report { out, session } => spike::report::run(&out, session.as_deref()),
            SpikeCmd::Pty { cmd } => spike::pty::run(cmd),
        },
        Some(Cmd::Dev { cmd }) => match cmd {
            DevCmd::Snapshot { screen, cols, rows, path, fixtures, out } => {
                app::headless::write_snapshot(screen, cols, rows, &path, fixtures.as_deref(), &out)
            }
            DevCmd::Glyphs => {
                glyphs::print_check();
                Ok(())
            }
            DevCmd::BenchGames => bench::run(),
        },
    };
    if let Err(e) = result {
        eprintln!("nook: {e:#}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use app::headless::Screen;

    fn parse(args: &[&str]) -> Cli {
        Cli::try_parse_from(std::iter::once("nook").chain(args.iter().copied())).unwrap()
    }

    #[test]
    fn bare_nook_opens_the_workspace() {
        let c = parse(&[]);
        assert!(c.cmd.is_none() && c.path.is_none() && c.claude_args.is_empty());
    }

    #[test]
    fn path_and_claude_args() {
        let c = parse(&["C:\\x"]);
        assert_eq!(c.path.unwrap(), PathBuf::from("C:\\x"));
        let c = parse(&[".", "--", "--model", "opus"]);
        assert_eq!(c.path.unwrap(), PathBuf::from("."));
        assert_eq!(c.claude_args, vec!["--model", "opus"]);
        let c = parse(&["--", "--resume"]);
        assert!(c.path.is_none());
        assert_eq!(c.claude_args, vec!["--resume"]);
    }

    #[test]
    fn existing_subcommands_still_parse() {
        match parse(&["hook", "Stop"]).cmd {
            Some(Cmd::Hook { event }) => assert_eq!(event, "Stop"),
            _ => panic!("expected hook"),
        }
        assert!(matches!(parse(&["statusline"]).cmd, Some(Cmd::Statusline)));
        assert!(matches!(parse(&["setup"]).cmd, Some(Cmd::Setup { step: None, dry_run: false, yes: false, .. })));
        match parse(&["run", "--pane", "p1", "--by", "a7", "--", "npm run dev -- --port 3000"]).cmd {
            Some(Cmd::Run { pane, by, cmd }) => {
                assert_eq!((pane.as_deref(), by.as_str()), (Some("p1"), "a7"));
                assert_eq!(cmd, vec!["npm run dev -- --port 3000"]);
            }
            _ => panic!("expected run"),
        }
        assert!(matches!(parse(&["uninstall"]).cmd, Some(Cmd::Uninstall { dry_run: false, yes: false })));
        assert!(matches!(
            parse(&["spike", "install", "--force-statusline"]).cmd,
            Some(Cmd::Spike { cmd: SpikeCmd::Install { force_statusline: true } })
        ));
        assert!(matches!(parse(&["spike", "pty", "cmd", "/c", "ver"]).cmd, Some(Cmd::Spike { cmd: SpikeCmd::Pty { .. } })));
    }

    #[test]
    fn setup_and_uninstall_options() {
        use install::steps::StepId;
        match parse(&["setup", "--dry-run"]).cmd {
            Some(Cmd::Setup { step, dry_run, yes, clone_dir }) => {
                assert_eq!((step, dry_run, yes, clone_dir), (None, true, false, None));
            }
            _ => panic!("expected setup"),
        }
        let steps = [
            ("claude", StepId::Claude),
            ("github", StepId::Github),
            ("shell", StepId::Shell),
            ("explorer", StepId::Explorer),
            ("path", StepId::Path),
        ];
        for (arg, id) in steps {
            match parse(&["setup", arg, "--yes"]).cmd {
                Some(Cmd::Setup { step, yes, .. }) => assert_eq!((step, yes), (Some(id), true)),
                _ => panic!("expected setup {arg}"),
            }
        }
        match parse(&["setup", "github", "--clone-dir", "D:\\code", "-y", "--dry-run"]).cmd {
            Some(Cmd::Setup { step, dry_run, yes, clone_dir }) => {
                assert_eq!((step, dry_run, yes), (Some(StepId::Github), true, true));
                assert_eq!(clone_dir.as_deref(), Some("D:\\code"));
            }
            _ => panic!("expected setup github"),
        }
        assert!(Cli::try_parse_from(["nook", "setup", "nonsense"]).is_err());
        assert!(matches!(
            parse(&["uninstall", "--dry-run", "--yes"]).cmd,
            Some(Cmd::Uninstall { dry_run: true, yes: true })
        ));
    }

    #[test]
    fn dev_snapshot_options() {
        match parse(&["dev", "snapshot", "--out", "x.html"]).cmd {
            Some(Cmd::Dev { cmd: DevCmd::Snapshot { screen, cols, rows, path, fixtures, out } }) => {
                assert_eq!((screen, cols, rows), (Screen::Workspace, 184, 45));
                assert_eq!(fixtures, None);
                assert_eq!(path, PathBuf::from("."));
                assert_eq!(out, PathBuf::from("x.html"));
            }
            _ => panic!("expected snapshot"),
        }
        let full = ["dev", "snapshot", "--screen", "palette", "--cols", "120", "--rows", "34", "--path", "d", "--out", "o"];
        match parse(&full).cmd {
            Some(Cmd::Dev { cmd: DevCmd::Snapshot { screen, cols, rows, path, .. } }) => {
                assert_eq!((screen, cols, rows), (Screen::Palette, 120, 34));
                assert_eq!(path, PathBuf::from("d"));
            }
            _ => panic!("expected snapshot"),
        }
        assert!(matches!(parse(&["dev", "glyphs"]).cmd, Some(Cmd::Dev { cmd: DevCmd::Glyphs })));
    }

    #[test]
    fn dev_is_hidden_from_help() {
        use clap::CommandFactory;
        let help = Cli::command().render_help().to_string();
        assert!(!help.contains("Developer tools") && help.contains("spike"));
    }
}
