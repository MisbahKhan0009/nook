# nook

Terminal workspace for Claude Code on Windows (Rust, ratatui). Read `PLAN.md` before doing anything; it is the source of truth.

## Rules
- Work phase by phase from `PLAN.md`. Refine the phase plan and commit it before building it. Tick checkboxes and add a progress log line in the same commit as the work.
- Commits are authored by Misbah Khan `<96840923+MisbahKhan0009@users.noreply.github.com>`. Never add Claude as author or co-author, and never add a `Co-Authored-By` trailer.
- Push to GitHub at the end of every phase.
- Match `design/` exactly (palette in PLAN.md section 5). No Material look.
- Never show made-up numbers. Use the sources in PLAN.md section 6, label estimates `est`.
- Measure RAM after each phase (PLAN.md section 9) and record it in `docs/perf.md`.
- Target platform: native Windows, PowerShell 7, Windows Terminal.
