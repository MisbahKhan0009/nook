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
| 2026-12-04 | 7 | same, final release build (exe 6.2 MB, icon embedded) | `nook` workspace, Claude idle, 20 samples over 20 s | 22.5 | Working set (max 23.0); private 9.3 |
| 2026-12-04 | 7 | same | bare `nook` on first run (setup wizard, no keys pressed), 12 samples over 12 s | 11.8 | Working set; private 2.8. No marker or record written |
| 2026-12-04 | 7 | `nook dev bench-games` | hardest Chess / Go bot answering one move | +0.9 / +12.7 | Peaks 9.4 MB / 22.2 MB in the bench process |

Windows trims the working set of an idle process, so the working set drops below the startup value after a while; private bytes (committed memory) stayed at 2.7 to 2.8 MB throughout. All well under the 25 MB workspace budget.

## Final table (Phase 7 build)

| Scenario (PLAN section 9) | Budget | Measured | How |
|---|---|---|---|
| Launcher | ≤ 12 MB | 11.1 MB (launcher, Phase 5), 11.8 MB (first-run wizard, Phase 7) | Windows Terminal, working set |
| Workspace idle, side panel on | ≤ 25 MB | 22.5 MB (private 9.3) | Windows Terminal, working set |
| 5 agents + 3 background processes | ≤ 35 MB | not measured | needs a live Claude session running agents |
| Fun tab, Go/Chess bot thinking | ≤ 45 MB | est 35.2 MB | workspace 22.5 + Go bot +12.7 from `nook dev bench-games`; not measured in a live Fun tab |
| Local music playing | ≤ 40 MB | not measured | no `music_dir` or music files on this machine |

## Part 2: Windows app (`nook.exe`, Phase 9)

Windows 11, AMD Radeon integrated GPU, release builds, the `nook.exe` process only (the `claude` child is not included). Started with `--exit-after 40`, sampled at about 25 s, median of 3 samples 3 s apart.

| Date | Phase | Build | Scenario | Working set MB | Private MB | Notes |
|---|---|---|---|---|---|---|
| 2026-12-04 | 9 | eframe + `wgpu` | empty window (`--cmd none`) | 318.3 | 359.5 | Rejected |
| 2026-12-04 | 9 | eframe + `wgpu` | Claude idle | 297.5 | 355.1 | |
| 2026-12-04 | 9 | eframe + `glow` | empty window | 94.2 | 95.9 | A rerun gave 105.6 / 101.6; `atio6axx.dll` (AMD OpenGL driver) is 60 MB of it. Rejected |
| 2026-12-04 | 9 | eframe + `glow` | Claude idle | 98.2 | 97.2 | |
| 2026-12-04 | 9 | probe: egui 0.34 + `egui_software_backend` | 1440×900, 40 lines of text | 34.8 | 19.3 | Throwaway probe, CPU time flat |
| 2026-12-04 | 9 | CPU renderer, own winit loop (exe 2.9 MB) | empty window | 41.4 | 27.7 | Repeated by hand: 41.4 / 27.7 |
| 2026-12-04 | 9 | same | Claude idle | 47.8 | 33.8 | CPU 31 ms over 6 s |

Frame time (`--bench-frames 100`, a pwsh screen full of text): 1440×900 full redraw 5.75 ms, unchanged screen 0.83 ms, present 1.25 ms; 2560×1440 full redraw 18.8 ms.

App budgets (PLAN Part 2): empty window or start page ≤ 45 MB, workspace with Claude idle ≤ 60 MB, agents + background ≤ 70 MB, Fun with a bot thinking ≤ 80 MB, local music ≤ 75 MB; full redraw at 1440×900 under 8 ms.
