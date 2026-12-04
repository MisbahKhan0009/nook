//! `nook setup` and `nook uninstall`: print the plan, ask, apply. Everything goes through a
//! `System`, a confirm callback and an output writer, so tests drive it without a terminal.

use std::io::Write;

use anyhow::{Result, bail};

use super::record::Record;
use super::steps::{self, Options, Status, Step, StepId};
use super::system::{System, record_path};
use super::undo;

pub struct Flags {
    pub dry_run: bool,
    pub yes: bool,
}

fn status_text(s: &Status) -> String {
    match s {
        Status::Done => "done".into(),
        Status::Todo => "to do".into(),
        Status::Partial(why) => format!("partly done: {why}"),
    }
}

/// What `nook setup` does for these flags: the full-screen wizard unless the user asked for a
/// script-friendly run (`--dry-run` prints the plans, `--yes` applies without a screen).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupMode {
    /// Open the wizard, at this step when one was named.
    Wizard(Option<StepId>),
    /// Print plans (and apply with `--yes`) through [`setup`].
    Plain,
}

pub fn setup_mode(step: Option<StepId>, flags: &Flags) -> SetupMode {
    if flags.dry_run || flags.yes { SetupMode::Plain } else { SetupMode::Wizard(step) }
}

/// `nook setup [step]` without the wizard. With no step and no `--yes` it only prints the plan;
/// with a step it asks `[y/N]` unless `--yes`.
pub fn setup(
    sys: &dyn System,
    step: Option<StepId>,
    opts: &Options,
    flags: &Flags,
    confirm: &mut dyn FnMut(&str) -> bool,
    out: &mut dyn Write,
) -> Result<()> {
    let list: Vec<Box<dyn Step>> = match step {
        Some(id) => vec![steps::build(id, opts)],
        None => steps::all(opts),
    };
    let mut todo = Vec::new();
    for s in &list {
        let status = s.check(sys);
        writeln!(out, "{}  [{}]", s.title(), status_text(&status))?;
        for line in s.plan(sys) {
            writeln!(out, "  - {line}")?;
        }
        if status != Status::Done {
            todo.push(s);
        }
    }
    if flags.dry_run {
        writeln!(out, "dry run: nothing was changed")?;
        return Ok(());
    }
    if todo.is_empty() {
        writeln!(out, "nothing to do")?;
        return Ok(());
    }
    if step.is_none() && !flags.yes {
        writeln!(out, "nothing was changed. Run `nook setup --yes` to apply all of this, or `nook setup <step>`.")?;
        return Ok(());
    }
    if !flags.yes && !confirm("Apply these changes? [y/N] ") {
        writeln!(out, "cancelled: nothing was changed")?;
        return Ok(());
    }
    let path = record_path(sys);
    let mut rec = Record::load(sys, &path)?;
    for s in todo {
        let result = s.apply(sys, &mut rec);
        // Keep the record of whatever was done, even when a later part failed.
        if !rec.is_empty() {
            rec.save(sys, &path)?;
        }
        match result {
            Ok(lines) => lines.iter().try_for_each(|l| writeln!(out, "{l}"))?,
            Err(e) => bail!("{} failed: {e:#}", s.title()),
        }
    }
    Ok(())
}

/// `nook uninstall`: reverse the record, newest change first.
pub fn uninstall(
    sys: &dyn System,
    flags: &Flags,
    confirm: &mut dyn FnMut(&str) -> bool,
    out: &mut dyn Write,
) -> Result<()> {
    let path = record_path(sys);
    let mut rec = Record::load(sys, &path)?;
    if rec.is_empty() {
        writeln!(out, "nothing to uninstall: {} has no recorded changes", path.display())?;
        return Ok(());
    }
    writeln!(out, "nook will undo, newest first:")?;
    for e in rec.entries.iter().rev() {
        writeln!(out, "  - {}", undo::describe(e))?;
    }
    if flags.dry_run {
        writeln!(out, "dry run: nothing was changed")?;
        return Ok(());
    }
    if !flags.yes && !confirm("Undo these changes? [y/N] ") {
        writeln!(out, "cancelled: nothing was changed")?;
        return Ok(());
    }
    let mut failed = 0;
    for e in rec.entries.clone().iter().rev() {
        match undo::undo_entry(sys, e) {
            Ok(msg) => {
                writeln!(out, "{msg}")?;
                rec.entries.retain(|x| x != e);
            }
            Err(err) => {
                failed += 1;
                writeln!(out, "could not undo ({}): {err:#}", undo::describe(e))?;
            }
        }
    }
    if rec.is_empty() {
        sys.remove(&path)?;
    } else {
        rec.save(sys, &path)?;
    }
    if failed > 0 {
        bail!("{failed} change(s) could not be undone and stay in {}", path.display());
    }
    writeln!(out, "done. Your data in {} is kept.", sys.home().join(".nook").display())?;
    Ok(())
}

/// Ask on stdin; anything but y or yes is no.
pub fn ask_stdin(prompt: &str) -> bool {
    use std::io::{BufRead, stdin};
    print!("{prompt}");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    stdin().lock().read_line(&mut line).is_ok() && matches!(line.trim().to_lowercase().as_str(), "y" | "yes")
}
