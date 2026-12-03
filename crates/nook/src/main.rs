//! nook: a terminal workspace for Claude Code.
//!
//! Phase 0 contains only spike tooling: capture hook and statusline payloads,
//! install/uninstall that capture, summarize it, and test an embedded PTY pane.

mod app;
mod capture;
mod config;
mod explorer;
mod glyphs;
mod input;
mod paths;
mod pty;
mod spike;
mod sysstats;
mod theme;
mod ui;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "nook", version, about = "Terminal workspace for Claude Code")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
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
    /// Phase 0 spike tools.
    Spike {
        #[command(subcommand)]
        cmd: SpikeCmd,
    },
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

fn main() {
    let cli = Cli::parse();
    let result = match cli.cmd {
        // Hooks and statusline must never fail loudly: Claude Code would show errors.
        Cmd::Hook { event } => {
            capture::hook(&event);
            Ok(())
        }
        Cmd::Statusline => {
            capture::statusline();
            Ok(())
        }
        Cmd::Spike { cmd } => match cmd {
            SpikeCmd::Install { force_statusline } => spike::settings::install(force_statusline),
            SpikeCmd::Uninstall => spike::settings::uninstall(),
            SpikeCmd::Report { out, session } => spike::report::run(&out, session.as_deref()),
            SpikeCmd::Pty { cmd } => spike::pty::run(cmd),
        },
    };
    if let Err(e) = result {
        eprintln!("nook: {e:#}");
        std::process::exit(1);
    }
}
