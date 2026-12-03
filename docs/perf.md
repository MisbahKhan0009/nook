# Performance log

nook process only (private working set). The `claude` CLI is a separate process and is not counted. Budgets are in PLAN.md section 9.

| Date | Phase | Machine | Scenario | RAM (MB) | Notes |
|---|---|---|---|---|---|
| 2026-12-03 | 0 | Linux cloud sandbox (debug build) | `spike pty` running a short bash command | 6.5 | Sanity check only, not the Windows number |
| 2026-12-04 | 0 | Windows 11, Windows Terminal 120×40 (release build) | `spike pty` with `claude`, just started | 9.4 to 9.9 | Header (working set), three separate starts |
| 2026-12-04 | 0 | same | `spike pty`, Claude streaming a long answer | 2.3 | Header; PowerShell sampling every 1 s agrees: working set max 2.3, private bytes 2.7 to 2.8 |
| 2026-12-04 | 0 | same | `spike pty`, idle after the answer | 1.2 | Header; sampled working set min 1.5 |
| 2026-12-04 | 1 | Windows 11, Windows Terminal (release build) | `nook` workspace with `claude` started, idle, 10 samples over 5 s | 21.0 | Working set; private bytes 7.9; CPU time flat (0.44 to 0.45 s) |

Windows trims the working set of an idle process, so the working set drops below the startup value after a while; private bytes (committed memory) stayed at 2.7 to 2.8 MB throughout. All well under the 25 MB workspace budget.
