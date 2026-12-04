# Performance log

nook process only (private working set). The `claude` CLI is a separate process and is not counted. Budgets are in PLAN.md section 9.

| Date | Phase | Machine | Scenario | RAM (MB) | Notes |
|---|---|---|---|---|---|
| 2026-12-03 | 0 | Linux cloud sandbox (debug build) | `spike pty` running a short bash command | 6.5 | Sanity check only, not the Windows number |
| 2026-12-04 | 0 | Windows 11, Windows Terminal 120×40 (release build) | `spike pty` with `claude`, just started | 9.4 to 9.9 | Header (working set), three separate starts |
| 2026-12-04 | 0 | same | `spike pty`, Claude streaming a long answer | 2.3 | Header; PowerShell sampling every 1 s agrees: working set max 2.3, private bytes 2.7 to 2.8 |
| 2026-12-04 | 0 | same | `spike pty`, idle after the answer | 1.2 | Header; sampled working set min 1.5 |
| 2026-12-04 | 1 | Windows 11, Windows Terminal (release build) | `nook` workspace with `claude` started, idle, 10 samples over 5 s | 21.0 | Working set; private bytes 7.9; CPU time flat (0.44 to 0.45 s) |
| 2026-12-04 | 2 | same | `nook` workspace, Claude idle, side panel workers running, 10 samples over 5 s | 21.3 | Working set; private 8.2; 15 threads. `nook hook Stop` 19.2 to 44.8 ms over 10 runs |
| 2026-12-04 | 3 | same | `nook` workspace, Claude idle, side panel + bg poller (150 ms) running, 10 samples over 5 s | 21.6 | Working set; private 8.5; 16 to 17 threads; CPU 0.02 s over 5 s |
| 2026-12-04 | 4 | same | `nook` workspace, Claude idle, review diff loaded in the background, 10 samples over 5 s | 21.7 | Working set; private 8.6; 16 to 17 threads; CPU 0.03 s over 5 s |
| 2026-12-04 | 5 | same | `nook` workspace, Claude idle, recent touched, time tracker on, 23 samples over 23 s | 24.2 | Working set (max 24.4); private 9.3. Under the 25 MB budget but close: watch it in Phase 6 |
| 2026-12-04 | 5 | same | bare `nook` (launcher only, recent rows with git marks), 12 samples over 12 s | 11.1 | Working set; private 2.1. Budget 12 MB |
| 2026-12-04 | 6 | same | `nook` workspace, Claude idle, Fun tab not opened (exe 6.1 MB with games and music), 20 samples over 20 s | 21.8 | Working set (max 22.4); private 9.4. Working set varies run to run; private bytes are the steadier number |
| 2026-12-04 | 6 | `nook dev bench-games` (release, in-process) | hardest Chess bot answering e2-e4; hardest Go bot answering one stone | +1.0 / +12.5 | Peak working set 9.4 MB (Chess) and 22.0 MB (Go) in the bench process. Workspace + Go thinking est 36.7 MB (budget 45). Not measured in a live Fun tab |
| 2026-12-04 | 6 | – | local music playing | – | Not measured: no `music_dir` set and no music files on this machine |

Windows trims the working set of an idle process, so the working set drops below the startup value after a while; private bytes (committed memory) stayed at 2.7 to 2.8 MB throughout. All well under the 25 MB workspace budget.
