# nook: build plan

A VS Code-style workspace for Claude Code that lives inside the terminal. Native Windows, default PowerShell, one small Rust binary. It is built around Claude Code only: no code editor, no extensions, just what you need to drive Claude, watch it, review its work, and take a break while it runs.

**Change of direction (2026-12-04):** nook becomes a native Windows app built with egui. Phases 0 to 7 below built the terminal version; Part 2 in section 7 (Phases 8 to 14) replaces its UI and keeps its backends.

This file is the single source of truth. Update it (checkboxes, decisions, findings) as work lands, and push it with the code.

Design reference: the 10 screens in `design/` (exported from the Claude design canvas). Open `design/README.md` for what each file shows. Copy the look exactly: colors, spacing, glyphs, labels.

---

## 0. Ground rules for whoever builds this

1. **Plan first.** Before starting a phase, re-read that phase here, refine its steps if needed, commit the refined plan, then build.
2. **Commits are authored by Misbah only.** Never add Claude as author or co-author, and never add a `Co-Authored-By` trailer. Set this once in Claude Code settings: `"includeCoAuthoredBy": false` (and in newer versions, `"attribution": { "commit": "" }` if that key exists). Use `git config user.name "Misbah Khan"` and `git config user.email "96840923+MisbahKhan0009@users.noreply.github.com"`.
3. **Keep GitHub in sync.** Push at the end of every phase at least. Tick checkboxes in this file in the same commit as the work.
4. **Do not fake data.** Every number on screen must come from a real source listed in section 6. If a source is not available, show `–` or label the value `est`. Never ship hard-coded demo numbers.
5. **No Material look.** Flat, terminal-native, box-drawing characters, one accent color. Follow `design/`.
6. **RAM is a feature.** Measure after every phase (section 9). A regression over budget blocks the phase.
7. **Verify Claude Code behavior, don't assume it.** Hook payloads and statusline JSON change between Claude Code versions. Phase 0 exists to capture the real payloads on this machine. Write what you find into section 6.

---

## 1. What we are building

| Screen | Design file | Summary |
|---|---|---|
| Workspace | `Main.dc.html` | File tree, Claude Code pane, side panel (usage, limits, todos, git, connections), top bar stats, bottom key bar |
| Launcher | `Launcher.dc.html` | Recent workspaces, open folder, your GitHub repos |
| Repos | `Repos.dc.html` | Pick a repo from any connected GitHub account to clone and open, or create a new repo, all inside nook |
| Setup | `Setup.dc.html` | First-run install wizard: Claude Code check, GitHub accounts, shell and prompt, Explorer menu |
| Explorer menu | `ContextMenu.dc.html` | "Open with nook" on folders in Windows Explorer |
| Agents | `Agents.dc.html` | Agent graph, per-agent timeline, selected agent task + live log, message an agent |
| Background | `Background.dc.html` | Every background command Claude runs, live output, follow, attach, send to Claude, copy, kill |
| Review | `Review.dc.html` | File-by-file diff review, approve, revert hunk, notes to Claude, commit (authored by user) |
| Notifications | `Notify.dc.html` | Windows toast when Claude finishes or needs approval |
| Fun | `Fun.dc.html` | 22 games vs coded bots, autosave, music (local folder + Windows media control) |
| Time | `Time.dc.html` | Time per project: day / week / month, heatmap, today timeline, CSV export |
| Prompt | `Prompt.dc.html` | PowerShell prompt theme matching nook (Starship) |

Command: `nook` (launcher) or `nook .` / `nook <path>` (open workspace).

---

## 2. Stack

| Concern | Choice | Why |
|---|---|---|
| Language | Rust (stable, 2021 edition) | Small, fast, low RAM, single exe |
| TUI | `ratatui` + `crossterm` | Mature, works in Windows Terminal and conhost |
| Embedded Claude Code | `portable-pty` (ConPTY on Windows) + `vt100` parser + `tui-term` widget | Runs the real `claude` CLI inside a pane. Phase 0 decision: keep `vt100` (colors, cursor, prompts, resize all correct; the failures were input, scroll and Unicode width, see `docs/phase0-findings.md`). Revisit only if a Unicode-width fixture can't be fixed in `vt100`. |
| File watching | `notify` | Hook event files, git changes, file tree |
| Git | shell out to `git` (and `gh` for clone) | Avoids libgit2 size; git is already installed |
| System stats | `sysinfo` (only CPU, memory, networks, own process refreshed) | Refresh every 2 s, nothing else |
| Storage | `rusqlite` (feature `bundled`) for time tracking; JSON files (`serde_json`) for everything else | Simple, inspectable |
| Notifications | `tauri-winrt-notification` (or `winrt-notification`) | Native Windows toasts |
| Media control | `windows` crate, `Windows.Media.Control` (GlobalSystemMediaTransportControlsSessionManager) | Now playing + play/pause/next for Spotify, YouTube in browser, anything that registers with Windows |
| Local audio | `rodio` with `symphonia` (mp3, flac, ogg, wav) | Decode and play local folder |
| Visualizer | `rustfft` on decoded samples (local) or optional WASAPI loopback via `cpal` | Off by default for media-control playback (saves CPU) |
| Chess move gen | `shakmaty` | Correct rules; we write the search |
| Config | TOML (`toml` + `serde`) at `~/.nook/config.toml` | Human-editable |
| CLI args | `clap` (derive) | Subcommands for hooks |

Release profile in `Cargo.toml`:

```toml
[profile.release]
opt-level = 3
lto = "fat"
codegen-units = 1
panic = "abort"
strip = true
```

---

## 3. Architecture

```
nook.exe
├── nook [path]              → TUI app (launcher or workspace)
├── nook hook <event>        → called by Claude Code hooks, reads JSON on stdin, appends one line to the session event log, exits fast (< 30 ms)
├── nook statusline          → called by Claude Code statusLine, stores the JSON snapshot, prints a short status line back
├── nook run --id <id> -- …  → wrapper for background commands: spawns child, tees output to a log, records pid/exit
├── nook setup               → installs hooks/statusline into Claude Code settings (with backup), Starship + PowerShell profile, Windows Terminal scheme
└── nook uninstall           → removes everything nook added, restores backups
```

Data flow:

```
Claude Code (inside nook's PTY pane)
  ├─ hooks ──────────► nook hook <event> ──► ~/.nook/sessions/<session_id>/events.jsonl
  ├─ statusLine ─────► nook statusline   ──► ~/.nook/sessions/<session_id>/status.json
  └─ transcript ─────► ~/.claude/projects/<encoded-path>/<session_id>.jsonl   (read only)

nook UI
  ├─ watches events.jsonl + status.json + transcript (notify, tail from last offset)
  ├─ reduces them into AppState (agents, todos, bg processes, usage, cost per prompt)
  └─ renders at most 30 fps, only when state changed (dirty flag), else sleeps on events
```

Rules:
- One process for the UI. No background services. Hook and statusline subcommands are short-lived.
- The UI never polls files in a tight loop: use `notify`, plus a 2 s tick for stats and clocks.
- Rendering is event-driven. Idle CPU must be ~0%.
- Each tab is a module with `fn handle_key`, `fn render`, `fn on_event`. Hidden tabs do not render and games pause.

Repo layout:

```
nook/
├── Cargo.toml                 (workspace)
├── crates/
│   ├── nook/                  (binary: app, tabs, ui theme, setup)
│   │   └── src/
│   │       ├── main.rs
│   │       ├── app.rs         (AppState, event loop)
│   │       ├── theme.rs       (palette + styles, section 5)
│   │       ├── pty.rs         (ConPTY + parser)
│   │       ├── ingest/        (hooks, statusline, transcript readers)
│   │       ├── tabs/          (claude, agents, bg, review, shell, fun)
│   │       ├── panels/        (explorer, usage, limits, todos, git, connections)
│   │       ├── launcher.rs
│   │       ├── time.rs
│   │       ├── notify.rs
│   │       ├── media.rs
│   │       └── setup.rs
│   └── nook-games/            (library: Game trait, 22 games, bots, save/load)
├── design/                    (reference screens, do not ship)
├── assets/                    (starship.toml, windows-terminal-scheme.json, profile snippet)
├── PLAN.md
├── CLAUDE.md
└── README.md
```

---

## 4. Layout and keys (from the designs)

Window grid at 1440×900 px equivalent in Windows Terminal, font JetBrains Mono 13, line height 20 px. In cells, the app must work from 120×34 upward and scale to any larger size.

- Top bar, 1 row: `◆ nook`, project name, tabs `claude · agents ●N · bg ●N · review ●N · shell · fun`, then right side `cpu · ram · nook <own RAM> · net ↓↑ · clock`.
- Left: explorer, 34 cols, collapsible with `Ctrl+B`.
- Center: active tab.
- Right: side panel, 40 cols, sections Usage, Limits, Todos, Git, Connections. Collapsible with `Ctrl+.`.
- Bottom bar, 1 row: mode badge (`CLAUDE`, `AGENTS`, `BG`, `REVIEW`, `FUN`, `TIME`, `LAUNCH`) on accent background, then shortcuts, then right side info (notify state, shell, branch, now playing).

Global keys:

| Key | Action |
|---|---|
| `Ctrl+P` | Command palette (all actions, including `time`, `setup`, `theme`) |
| `Ctrl+R` | Launcher / recent workspaces |
| `Ctrl+O` | Open folder |
| `Ctrl+G` | Your GitHub repos (clone and open) |
| `Ctrl+N` (in launcher/repos) | New repository |
| `Ctrl+B` | Toggle explorer |
| `` Ctrl+` `` / `Ctrl+Space` | Shell tab (both arrive as the same NUL byte) |
| `` Alt+` `` | Peek background processes from any tab |
| `Alt+1..6` | Switch tab |
| `Esc` | Back to Claude tab |

Focus rule: when the Claude tab is focused, every key goes to the PTY except nook's global chords. Pick chords that Claude Code does not use. Document any clash found in Phase 1.

Badges: `●N` in accent for running counts, amber for items needing review.

---

## 5. Theme (exact)

Palette sampled from the reference Pinterest pin. Put these in `theme.rs` as constants and use nothing else.

| Token | Hex | Use |
|---|---|---|
| `BG_BAR` | `#14181F` | top bar, bottom bar, inset boxes (diff, output, inputs) |
| `BG_PANE` | `#1A1F29` | panes |
| `LINE` | `#262D38` | borders, section headers, selected row background |
| `SELECT` | `#323944` | input borders, meter tracks |
| `TEXT` | `#D3D8DF` | primary text |
| `TEXT_2` | `#BBC1CB` | secondary text |
| `MUTED` | `#858D9A` | labels, hints (never on `LINE` backgrounds: use `TEXT_2` there for contrast) |
| `ACCENT` | `#7AB86B` | the only bright color: active tab, running, added lines, success |
| `ACCENT_DIM` | `#4B6650` | graph connectors, thinking, system context |
| `WARN` | `#D4A35A` | warnings, modified, over pace |
| `DANGER` | `#D97A6C` | removed lines, errors, failed, kill |
| `INFO` | `#8FA3BF` | only for a 4th series in charts and the blue Ludo player |

Glyphs used: `◆ ● ○ ✓ ✗ ▸ ▾ ▌ ┃ ━ █ ▕ ⣀⣠⣤⣴⣶⣾ ▁▂▃▄▅▆▇ ⎿ ⎇ ↑ ↓ ⌂ ✦ ▰ ▱`. Braille and block characters rely on font fallback in Windows Terminal; test in Phase 1 and add a `ascii_fallback = true` config switch.

Uppercase section headers (`USAGE`, `LIMITS`…) are small, letter-spaced, `MUTED`; the active pane's header is `ACCENT`.

`setup` writes a matching Windows Terminal color scheme (`assets/windows-terminal-scheme.json`) named `nook`.

---

## 6. Where every number comes from

Confirmed on Windows 11 with Claude Code 2.1.325 in Phase 0 (2026-12-04); details and payload key lists in `docs/phase0-findings.md`, sample payloads in `crates/nook/tests/fixtures/`. Payloads change between Claude Code versions: read every field defensively.

| Shown | Source | Notes |
|---|---|---|
| Model, session duration | statusLine JSON `model.display_name` (`model.id` for price lookup), `cost.total_duration_ms` | Confirmed |
| Session cost | statusLine JSON `cost.total_cost_usd` | Confirmed. Also there: `cost.total_api_duration_ms`, `cost.total_lines_added`, `cost.total_lines_removed` |
| Tokens in / out | transcript JSONL `message.usage` on `type: "assistant"` entries (`input_tokens`, `output_tokens`, `cache_creation_input_tokens`, `cache_read_input_tokens`, `cache_creation.ephemeral_5m_input_tokens` / `ephemeral_1h_input_tokens`, `output_tokens_details.thinking_tokens`) summed. Session totals also in statusLine `context_window.total_input_tokens` / `total_output_tokens` | Confirmed |
| Context used / max | statusLine JSON `context_window.used_percentage`, `context_window.context_window_size`, `context_window.current_usage.*` (`remaining_percentage` also there) | Confirmed, official: no `est` needed. `used_percentage` and `current_usage` are `null` before the first reply: show `–` |
| Context split sys / files / chat | estimate from transcript: first-turn cached prefix ≈ system+tools; tool results of Read/Grep/Glob ≈ files; the rest ≈ chat | Always label as approximate in a tooltip line |
| Auto-compact marker | configurable, default 80% of window | `PreCompact` hook (`trigger`: `manual` / auto) marks when it happened |
| 5-hour and weekly limit % | statusLine JSON `rate_limits.five_hour.used_percentage` + `rate_limits.five_hour.resets_at`, `rate_limits.seven_day.used_percentage` + `rate_limits.seven_day.resets_at` (`resets_at` = Unix seconds) | Confirmed, official: use these and the real reset times. Fall back to the config estimate (label `est`) only when `rate_limits` is missing |
| Pace marker | elapsed share of the window (time) | Pure math |
| "x% under/over pace", "runs out ~time" | linear projection of current burn rate | Pure math on the above |
| Burn graph | tokens per 15 min bucket in the current 5-hour window | |
| Cost per prompt (tokens, $, seconds) | transcript: group entries between user prompts, sum usage, price table in config; duration from timestamps | Price table must be editable in config |
| Todos | hook `PostToolUse` where `tool_name` is a todo tool (`TodoWrite`: `tool_input.todos[]`) | **Not available in Claude Code 2.1.325**: no todo tool exists there, so the section shows `–`. Keep the `TodoWrite` reader for builds that have it |
| Agents | hook `PreToolUse`/`PostToolUse` with `tool_name == "Agent"`: `tool_input.description`, `prompt`, `subagent_type`, `model`. A subagent's own tool calls carry `agent_id` + `agent_type` at the top level of `PreToolUse`/`PostToolUse` (absent for the main agent). `SubagentStop`: `agent_id`, `agent_type`, `agent_transcript_path`, `last_assistant_message`. Subagents end with a `SubagentHandback` tool call (`tool_input.message`). `Stop`/`SubagentStop` list running work in `background_tasks[]` (`id`, `type: "subagent"`, `status`, `agent_type`, `description`) | Confirmed |
| Agent tokens, model | subagent transcripts `~/.claude/projects/<encoded cwd>/<session_id>/subagents/agent-<agent_id>.jsonl` (+ `.meta.json`): `message.usage` + `message.model` | Confirmed location; main transcript has only `isSidechain: false` entries |
| Background processes | hook `PreToolUse` on `Bash` with `tool_input.run_in_background == true`: rewrite the command through `nook run --id …` with `hookSpecificOutput.updatedInput`. `PostToolUse.tool_response.backgroundTaskId` gives Claude's task id; Claude's own output file is `%TEMP%\claude\<hash>\<session_id>\tasks\<task_id>.output`; Claude stops it with `TaskStop` (`tool_input.task_id`) | Confirmed: input rewrite works, so the wrapper is the main path. Fallback (child processes via `sysinfo` + Claude's `.output` file) only if a future version drops `updatedInput`. "Attach & type" only works with the wrapper |
| Needs approval / finished (toasts) | hook `Notification` (`notification_type: "permission_prompt"`, `message`), hook `Stop` | Confirmed |
| Git branch, ahead/behind, changes | `git status --porcelain=v2 --branch`, `git diff --numstat HEAD` | Re-run on file change, debounced 500 ms |
| MCP servers | `claude mcp list` (run on demand and every 5 min, cached) | |
| Hooks ok / failed | nook's own hook wrapper logs + hook error lines found in the transcript | |
| CPU, RAM, net | `sysinfo` | |
| nook RAM | own process working set via `sysinfo` | |
| Now playing | Windows media session API | |
| Time per project | section 8.7 | |

---

## 7. Phases

Each phase ends with: checkboxes ticked, RAM measured and noted, commit, push.

### Phase 0: Spikes (no UI polish)

Goal: learn exactly what this machine's Claude Code gives us, and prove the embedded pane works, before writing real features. Everything in this phase is throwaway-quality but committed, because later phases reuse the captured payloads as test fixtures.

Part A, built in the cloud session (compiles on Linux and Windows):
- [x] Cargo workspace, release profile, `crates/nook` binary with `clap` subcommands.
- [x] `nook hook <event>`: reads stdin, appends `{"ts", "event", "payload"}` as one line to `~/.nook/spike/<event>.jsonl`, prints nothing, always exits 0 (a spike must never block Claude).
- [x] `nook statusline`: appends the raw JSON to `~/.nook/spike/statusline.jsonl` and prints `nook spike · <model>` so the status line shows it is working.
- [x] `nook spike install`: merges hooks for `PreToolUse`, `PostToolUse`, `UserPromptSubmit`, `Notification`, `Stop`, `SubagentStop`, `SessionStart`, `SessionEnd`, `PreCompact` and a `statusLine` into `~/.claude/settings.json`. Backs up to `settings.json.nook-bak` first, never removes user entries, marks its own entries so they can be found. Refuses to replace an existing user `statusLine` unless `--force-statusline`.
- [x] `nook spike uninstall`: removes only nook's entries, restores the user's previous `statusLine` if it saved one.
- [x] `nook spike report`: reads the captured files and writes `docs/phase0-findings.md`: events seen with counts, union of JSON key paths per event, statusline key paths, and checks for the specific questions below.
- [x] `nook spike pty [-- cmd args]`: ratatui screen that runs `claude` (or any command) in a PTY via `portable-pty`, parses with `vt100`, draws with `tui-term`, forwards keys, handles resize, and shows its own RAM and frame time in a 1-line header. `Ctrl+Q` quits.
- [x] Unit tests for the settings merge and uninstall.
- Note: built, tested (8 tests) and smoke-tested on Linux. Release binary 1.4 MB, `spike pty` 6.5 MB RAM on Linux. Windows compile not yet verified (the cloud sandbox can't download the Windows std library), so part B starts with the first Windows build.

Part B, run on Misbah's Windows PC (see `docs/phase0-run.md`):
- [x] Build: `cargo build --release`.
- [x] `nook spike install`, then run the scripted Claude session in `docs/phase0-run.md` (reads, edits, a background command, todos, two subagents in parallel, one permission prompt).
- [x] `nook spike report` and commit `docs/phase0-findings.md` plus a trimmed fixture set in `crates/nook/tests/fixtures/` (strip any private file contents).
- [x] Answer in the findings file: (1) which statusline fields exist (cost, context, any rate-limit or reset fields)? (2) the todo tool name and its input shape, (3) the subagent tool name, its input, and how a subagent's own tool calls are identified (agent id on hook payloads, or only sidechain transcript entries), (4) does `Bash` input carry `run_in_background`, and can a `PreToolUse` hook rewrite `tool_input` (test with `hookSpecificOutput.updatedInput`)? (5) transcript path and the usage fields per assistant message.
- [x] `nook spike pty` with `claude` inside: check colors, input box, spinners, permission prompt, scrolling, resize, paste. Note anything broken. Decision: keep `vt100` or switch to `alacritty_terminal`.
- [x] Record RAM of `nook spike pty` (nook process only, idle and while Claude streams) in `docs/perf.md`.
- [x] `nook spike uninstall`, confirm `~/.claude/settings.json` is back to the original.
- [x] Update section 6 of this plan with the real field names, tick boxes, push.

- Note: Windows build needed no fixes. `spike pty` needed one: answer ConPTY's `CSI 6n` cursor query, or the pane stays blank. `spike report` got `--session <id>` so other Claude sessions running during the capture stay out. Checklist: 6 pass, paste partial, scrollback and Bengali/emoji fail (input, scroll and width issues, not colors); follow-ups listed in `docs/phase0-findings.md`. Todo tool: none in Claude Code 2.1.325. RAM 1.2 to 9.9 MB.

### Phase 1: Shell of the app

Refined plan (2026-12-04):
- **Input** (`src/input/`): nook reads the terminal itself instead of crossterm events. Windows: console input in VT mode (`ENABLE_VIRTUAL_TERMINAL_INPUT`), `ReadConsoleInputW` key chars (surrogate pairs joined) plus resize records; other OS: raw stdin. A VT input parser turns bytes into `InputEvent`s (key, paste, mouse, resize, focus), each carrying the exact raw bytes, so the focused PTY gets what Windows Terminal sent (fixes paste and emoji from Phase 0). nook enables bracketed paste, SGR mouse and focus events on its own terminal.
- **PTY pane** (`src/pty/`): one reusable pane for Claude and the shell tab. Answers terminal queries (`CSI 6n`, DA1, XTVERSION, OSC 10/11 colors), resize, exit state, title. Scrolling: on the alternate screen (Claude) the wheel and Shift+PgUp/PgDn go to the program (SGR mouse wheel when it asked for mouse, else PgUp/PgDn); on the main screen nook's own scrollback.
- **Chords** (documented clash, PLAN 4): Claude Code uses Ctrl+R, Ctrl+O, Ctrl+B, Ctrl+G. While a PTY has focus those keys go to it; nook's versions work on every other focus and from the palette. Always nook's: Ctrl+P palette, Ctrl+Q quit, Alt+1..6 tabs, Ctrl+` / Ctrl+Space shell. Ctrl+. can't be sent by a VT terminal: side panel toggles from the palette and Alt+.
- **Layout**: top bar, explorer (34 cols), center tab, side panel (40 cols, Phase 2 fills it, `–` until then), bottom bar with mode badge. 1-cell borders are drawn as `│` in `LINE`; section headers as `LINE` rows. Works from 120×34; side panel hides below 150 cols, explorer below 100.
- **Explorer**: lazy tree, dirs first, `.git` hidden, git markers from `git status --porcelain=v2`, selected row `▌` accent on `LINE`, Enter opens in `$EDITOR`, else `code`, else `notepad`.
- **Dev tools** (hidden): `nook dev snapshot` renders any screen at any size to HTML (exact cell colors) for comparison with `design/` in a browser; `nook dev glyphs` prints every glyph for the font check. `ascii_fallback` in `~/.nook/config.toml`.

- [x] Phase 0 follow-ups for the PTY pane (`docs/phase0-findings.md`, "Phase 1 follow-ups"): raw VT input passthrough (paste, emoji), scroll via Claude's own scrolling (mouse wheel, PgUp/PgDn), answer terminal queries, Unicode-width fixture test.
- [x] Theme constants, layout grid, top bar, bottom bar, mode badges.
- [x] Claude tab with embedded PTY, input forwarding, resize, scrollback (mouse wheel + `Shift+PgUp/PgDn`).
- [x] Explorer: tree, expand/collapse, git markers `M A D ?`, selected row style, open file in `$EDITOR` or `notepad` on Enter (nook is not an editor).
- [x] Shell tab: second PTY running `pwsh`.
- [x] Global keys, command palette skeleton.
- [x] Glyph fallback check.
- Note: built and unit-tested (103 tests); screens compared with `design/` through `nook dev snapshot`. Smoke run in Windows Terminal: starts, spawns `claude`, 21 MB working set, 7.9 MB private, idle CPU ~0. Hands-on checks (typing, paste, emoji, wheel, shell tab, resize, glyph font) are in `docs/manual-test.md` and still need a person at the keyboard.

### Phase 2: Ingest + side panel

Refined plan (2026-12-04):
- **Pane id**: nook starts `claude` with `NOOK_PANE_ID=<id>` in its environment. Hooks and the statusLine inherit it, so each nook window reads only its own session. Without the variable `nook hook` and `nook statusline` record nothing (plain `claude` runs stay untouched) and exit fast.
- **Store** (`~/.nook/sessions/<id>/`): `events.jsonl` (one `{"ts","event","payload"}` line per hook, written in a single write call so parallel hooks cannot interleave; readers skip broken lines), `status.json` (latest statusLine JSON, written to a temp file then renamed: fixes the Phase 0 race), `statusline.jsonl` (append, for cost deltas). Session dirs older than 7 days are removed when nook starts.
- **statusLine output**: `nook setup` saves the user's previous `statusLine`; `nook statusline` runs it with the same stdin (1 s timeout) and prints its output, so the user keeps their own line. With none saved it prints `◆ nook · <model>`.
- **Setup** (`nook setup`, `nook uninstall`): the Phase 0 settings merge, generalized to take a settings path; backup to `settings.json.nook-bak`; tagged entries; refuses to touch a statusLine it cannot chain. Tested only on temp files. Not run on this machine's settings by the build: the user runs it.
- **Ingest** (`src/ingest/`): a reader thread polls the session dir and the transcript every 500 ms (file size and mtime; no watcher threads), reads new bytes from stored offsets, and sends reduced updates to the app. Transcript path comes from any hook payload's `transcript_path`. Reducers are pure and tested on the Phase 0 fixtures.
- **Usage**: context used/max/% from `context_window` (official). Split sys/files/chat is an estimate (`est` in the legend): sys = first reply's prompt tokens, files = Read/Grep/Glob tool results (chars / 4), chat = the rest; reset on `compact_boundary`. Compact marker at `auto_compact_pct` (config, 80). `in / out · cost` from `context_window.total_*_tokens` and `cost.total_cost_usd`.
- **Limits**: `rate_limits.five_hour` / `seven_day` (official). Pace point = elapsed share of the window. Text: `▼ n% under pace · lasts past reset` or `▲ n% over pace · runs out <Day> ~HH:MM` from a linear projection. Fill `ACCENT`, `WARN` over pace, `DANGER` above 95%. Missing `rate_limits`: config token limits labelled `est`, or `–` when those are 0. Burn graph: transcript output+input tokens per 15 min over the 5-hour window, 20 braille buckets, labels `start · burn / 15 min · now`.
- **Todos**: `TodoWrite` reader (`tool_input.todos[]`); Claude Code 2.1.325 has no todo tool, so this shows `–`.
- **Git**: `git status --porcelain=v2 --branch` (branch, ahead/behind) + `git diff --numstat HEAD` (+/-), every 5 s and after Edit/Write hooks, off the UI thread.
- **Connections**: `claude mcp list` in a background thread at start and every 5 min (`●` connected, `○` other). Hooks row from transcript `attachment` entries: `hook_success` with exit 0 = ok, other hook attachment types or a non-zero exit = failed; the last failure shown as `<hookName> · exit n · HH:MM`.
- **Claude pane header**: right side `<model> · session <duration>` from the statusLine.
- **Cost per prompt**: per prompt (UserPromptSubmit to Stop): tokens = input + cache writes + output from the transcript (cache reads left out), cost = statusLine `cost.total_cost_usd` delta, seconds = Stop minus prompt time. Drawn as a chip at the right of the prompt's own row in the PTY view, only when those cells are blank; never over Claude's text.
- **Top bar**: cpu/ram/nook/net already sampled every 2 s (Phase 1); check against the design.
- **Dev**: `nook dev snapshot --fixtures <dir>` feeds committed fixture payloads through the real reducers for design comparison (real captured data, not invented numbers).
- Agents: E (ingest, store, hook/statusline, setup), F (side panel sections, git and mcp readers, chip widget) in parallel, then G (wiring into the app). Opus reviews each batch.

- [x] `nook setup` installs hooks and statusLine into `~/.claude/settings.json` (merge, never overwrite; backup to `settings.json.nook-bak`; tag nook entries so uninstall removes only them).
- [x] Event tailer + transcript tailer → AppState reducers. Unit tests with the Phase 0 sample payloads committed under `crates/nook/tests/fixtures/`.
- [x] Usage section: context bar split, legend, compact marker, in/out/cost.
- [x] Limits section: 5-hour and weekly bars with pace marker, pace text, burn graph, `est` labels when estimated.
- [x] Todos, Git, Connections sections.
- [x] Cost per prompt chip on each user prompt line (overlay row under the PTY, or a gutter, whatever reads cleanly without fighting Claude Code's own rendering).
- [x] Top bar system stats.
- Note: 178 tests; reducers run on a sanitized real transcript (`tests/fixtures/transcript.jsonl`); `nook dev snapshot --fixtures` shows the captured session in the panel. `nook setup` was built and tested on temp files only: it has not been run on this machine, so live data appears once the user runs it. RAM 21.3 MB in Windows Terminal; `nook hook` 19 to 45 ms per call (budget 30, first calls slower). Chips and live panel need the manual checks in `docs/manual-test.md`.

### Phase 3: Agents + background

Refined plan (2026-12-04):
- **Agent tracking** (`src/ingest/agents.rs`): `PreToolUse` with `tool_name == "Agent"` creates a card keyed by `tool_use_id` (name = `description`, type, model, task = `prompt`, parent = the payload's `agent_id` when an agent spawns an agent). The subagent's id comes from `<transcript dir>/<session>/subagents/agent-<id>.meta.json` (`toolUseId`); its own tool calls carry `agent_id`. States: queued (no activity yet), running (meta or tool calls seen), done (`SubagentStop`, `PostToolUse` of the Agent call, or meta `finished`), failed (error result). Per agent: tool calls, current action (`Grep "deadline" server/`), live log (time, tool, short argument, result line), tokens and model from `agent-<id>.jsonl` usage, start and end time. The main agent is its own lane. Progress bar: the agent's own todos when it has them, else an indeterminate sweep (4 fps, only while the tab is visible).
- **Timeline**: one lane per agent, x = wall time from the first agent start to now; tool category colors: read (Read, Grep, Glob, WebFetch, WebSearch, ToolSearch) `TEXT_2`, edit (Edit, Write, MultiEdit, NotebookEdit) `ACCENT`, shell (Bash, PowerShell, TaskStop) `WARN`, thinking (between calls while running) `ACCENT_DIM`, nothing `BG_BAR`.
- **Stop / message an agent**: Claude Code has no external control API. `x` (after an in-app confirm) types a prompt into Claude's pane asking it to stop that background task with `TaskStop` (`task_id` = agent id); for a foreground agent it sends Esc (interrupts the turn). The message box types `Send this to agent <id> with SendMessage: <text>`. Both are typed, never submitted silently: the line shows in Claude's input first and Enter is sent only from the message box. Documented in the README.
- **Background wrapper** (`nook run`): with `NOOK_PANE_ID` set, the `PreToolUse` hook rewrites a `Bash` call with `run_in_background: true` via `updatedInput` to `"<nook>" run --pane <id> --by <agent_id|main> -- '<command>'` (POSIX single-quoted, readable: Claude Code checks permission rules and shows the approval prompt against the rewritten command, so the user must see the real one; no `permissionDecision` is returned, so nook never skips a prompt). Only when `NOOK_BG_WRAP=1` (set by the app from config `bg_wrapper`, default on). Allow rules like `Bash(npm run dev:*)` stop matching the wrapped form; auto mode may deny a changed call: both to check by hand. `nook run` runs the command in the same kind of shell (`CLAUDE_CODE_GIT_BASH_PATH`, else `bash` on PATH, else `cmd /C`) inside a Windows job object (kill on close, so `TaskStop` or kill ends the whole tree), tees stdout and stderr to its own stdout (Claude still sees output) and to `~/.nook/bg/<id>.log` with a timestamp per line, writes `~/.nook/bg/<id>.json` (pane, cmd, by, pid, cwd, start, end, exit code, port seen in output) at start and end, and forwards lines appended to `~/.nook/bg/<id>.in` to the child's stdin (attach & type). Logs older than 7 days are removed at nook start.
- **Bg tab**: the pane's processes (shown within 200 ms: the app polls `~/.nook/bg/*.json` every 150 ms, cheap), list with state (running, exit 0, exit n), by and start, runtime, port; output with timestamps, follow (`f`), search (`/`), attach & type (`a`), send output to Claude (`s`: pastes the last 50 lines as a bracketed paste, not submitted), copy (`c`: OSC 52 to Windows Terminal), kill (`k`, in-app confirm, kills the job tree by pid).
- **Peek**: `` Alt+` `` (Ctrl+` and Ctrl+Space both arrive as NUL in a VT terminal and stay the shell toggle) shows a bg overlay from any tab; also in the palette.
- **Badges and bars**: `agents ●n` (running agents) and `bg ●n` (running processes, `DANGER` when one failed) on the tabs; top-bar right text per tab (`agents 42.6k tok` and `2 running · 1 failed`); agent cost is not shown (no official per-agent cost; never invented).
- Agents: H (agent tracking in `ingest`), I (`nook run`, hook rewrite, bg store), J (agents and bg screens, peek, badges in `ui`) in parallel, then K wires them into `app`.

- [x] Agents tab: graph (main node, connectors, agent cards with status styles: running solid accent, done dim, queued dashed), timeline lanes colored by activity (read, edit, shell, thinking), selected agent panel (model, time, tokens, tool calls, task text, live log), `x` stop agent (send interrupt or message via PTY, whatever Claude Code supports; document), message an agent.
- [x] Background: `nook run` wrapper (spawn, tee to `~/.nook/bg/<id>.log`, record pid, exit code, start time, which agent started it), list, live output with follow, search `/`, attach & type (wrapper only), send output to Claude (paste last N lines into the PTY as a prompt), copy, kill (confirm in-app, never a modal dialog).
- [x] `` Ctrl+` `` peek overlay.
- [x] Badges on tabs.
- Note: 283 tests; agents tracked from the real Phase 0 capture (sanitized fixtures); `nook dev snapshot --screen agents|bg --fixtures` match the designs' layout. `nook run` checked by hand: Git Bash picked (the WSL `bash` stubs are skipped), exit code passed through, stdout/stderr split, port seen. Not yet seen with a live Claude: the hook rewrite and its permission prompt, stop/message typed into Claude, OSC 52 copy, Alt+` peek. RAM 21.6 MB.

### Phase 4: Review + notifications
Refined plan (2026-12-04):
- **Diff source** (`src/review/`): `git diff HEAD` per file ("since last commit", as the design's footer says), with `-w` when whitespace is hidden; untracked files show as all-added. Parsed into files, hunks and lines with old/new numbers. Full-screen tab like the design: changed files (○ / ✓, +/-), notes, send button; diff with hunk headers, `+` rows on the design's green tint, `-` rows in `DANGER`; unified or split (`u`); commit box at the bottom.
- **Reviewed state**: per file content hash in `~/.nook/review/<repo-hash>.json`; a file that changes again goes back to ○. `a` approves the file, `]` / `[` next / previous hunk, ↑↓ files.
- **Revert hunk** (`x`): builds a one-hunk patch, `git apply -R --check` first, then asks in-app (`y` / `n`), then `git apply -R`. Untracked files are never deleted this way.
- **Notes**: `n` on a diff line opens a note input; notes are kept per repo until sent; `S` sends all queued notes as one prompt typed into Claude's pane (`file:line` + text each) and submitted, since that is the user's explicit action; notes then show as sent.
- **Commit box**: `d` asks Claude for a draft by typing a request into its pane; the reply (`last_assistant_message` from the next `Stop`) fills the box; the user edits it. `Ctrl+Enter` commits only the reviewed files with the user's own git identity (no `-c user.*`, any `Co-Authored-By` lines removed); `Ctrl+Shift+Enter` commits and runs `git push` (only on that explicit key). Hook failures (e.g. commitlint) are shown, never skipped.
- **Notifications**: on `Stop` ("Claude finished" + first line of the last message) and `Notification` with `permission_prompt` ("Claude needs approval" + message). nook draws the design's toast in its own window (top right, 6 s, stacked). When nook's terminal is not focused (focus events), it also raises a plain Windows toast through PowerShell's WinRT API under PowerShell's app id: no app registration, so it cannot be styled like the design and clicking it cannot focus Windows Terminal (that needs a registered app id: Phase 7 setup can offer it). Toggle: `notify` in config, the bottom-bar item `◉ notify when done or waiting` (click) and the palette.
- **Top bar on review**: `branch ← n files · +a -b`. Badge `review ●n` (amber) = files not yet reviewed.
- Agents: L (review backend: diff, state, revert, notes, commit), M (review screen + toast widget in `ui`), N (notifications backend) in parallel, then O wires them into `app`.

- [x] Review tab: changed files list with reviewed state, unified/split diff, hide whitespace, approve file, revert hunk (`git apply -R` on that hunk, ask first), notes on lines, send notes to Claude in one prompt.
- [x] Commit box: Claude drafts the message (ask via PTY or reuse last summary), user edits, `Ctrl+Enter` commits reviewed files with the user's git identity, `Ctrl+Shift+Enter` commits and pushes. Never add co-author trailers.
- [x] Notifications: toast on `Stop` (finished) and `Notification` (needs approval / waiting), include project name and one line; click focuses Windows Terminal (best effort). Toggle in bottom bar / config.
- Note: 373 tests (diff parser, temp-repo revert/commit/push, key routing, toast transitions); `nook dev snapshot --screen review` on this repo matches the design. Ctrl+Shift+Enter reaches nook as Ctrl+Enter in Windows Terminal, so push is `P` after a commit. Native toast spawn checked (`manual_toast`); its look and the focus rule still need a person. RAM 21.7 MB.

### Phase 5: Launcher, recent, time tracking
Refined plan (2026-12-04):
- **Launcher**: bare `nook` (no path) opens the launcher; `nook .` or `nook <path>` opens a workspace directly. Filter input (type to filter recent; a pasted path opens it; a pasted git URL clones it into `clone_dir`), recent list (number keys 1-9, `Del` forgets, branch and dirty marker read in the background), Open folder and Your GitHub repos cards. From inside a workspace `Ctrl+R` shows the launcher; picking another workspace opens it in a new Windows Terminal tab (`wt -w 0 nt -d <dir> nook <dir>`), so the current Claude session keeps running.
- **Recent** (`~/.nook/recent.json`): path, name, last opened; updated when a workspace opens; max 50.
- **Open folder** (`Ctrl+O`): keyboard folder browser (drives, ↑↓, → into, ← up, Enter opens, typing filters), starting at `clone_dir` or home.
- **Repos** (`Ctrl+G`, 8.9): all through `gh` (installed and signed in here). Accounts from `gh auth status`, per-account calls with `GH_TOKEN` from `gh auth token --user <login>` for that one process, owners = logins + `gh api user/orgs`, repos via `gh repo list` cached in `~/.nook/repos-cache.json` and refreshed in the background. Local markers from recent workspaces and folders in `clone_dir` with a matching `origin`. Enter clones (`gh repo clone` with live status) or opens; `Ctrl+N` create form (`gh repo create … --clone`), gh errors inline. `a` add account runs `gh auth login --web` in a PTY overlay and shows the one-time code (first-run polish of this belongs to the Phase 7 wizard). Tests never call `gh` or the network: the runner is injectable.
- **Time tracking** (8.7): a minute counts for a project when the user pressed a key in that nook window or a Claude hook event arrived; kind `claude` if any hook event fell in that minute, else `you`; idle 5 min (config) ends a span. Stored as append-only JSON lines in `~/.nook/time.jsonl` (`{"project","path","start","end","kind"}`, UTC), not SQLite: no C toolchain is needed to build nook, and the data stays small (one line per span). Several nook windows append safely (single write per line).
- **Time screen** (`Ctrl+P` → time): day / week / month (`d w m`), ←→ previous / next, week: total with change vs last week, Claude active vs you only, stacked bars by day, share by project; today timeline; last 4 weeks heatmap; month summary (total, daily average, longest day, top project); `e` exports CSV to `~/.nook/time-<range>.csv`. Numbers come only from the log; empty ranges show `–`.
- Agents: P (recent, time log + aggregates, folder browser model), G (gh: accounts, owners, repos, cache, local markers, clone, create, auth login command), Q (launcher, folder browser, repos and time screens in `ui`) in parallel, then R wires them into `app` and `main`.

- [x] Launcher screen, filter input, recent list (`~/.nook/recent.json`, number keys 1-9, `Del` forgets), open folder browser.
- [x] Repos screen (8.9): owners from all connected accounts, repo list with search, local-clone markers, clone and open, create new repo and open. No URL typing, no folder dialogs.
- [x] Time tracking (8.7) + Time screen (day/week/month, stacked day bars, project share bars, today timeline, 4-week heatmap, month summary, CSV export).
- Note: 543 tests (launcher keys on a temp recent file, repos with a fake `gh` incl. clone and create output, time model and CSV, tracker to a temp log); `nook dev snapshot --screen launcher|folders|repos|time` checked against the designs. Deviations: `a` on the repos owners column explains `gh auth login` instead of running it in an overlay (the device login moves to the Phase 7 wizard); folder listing is synchronous; pasted git URLs clone only from github.com. Not yet seen live: a real `wt` new tab from Ctrl+R, a real `gh repo clone`/`create`, and the time log over a working day. RAM 24.2 MB workspace (budget 25), 11.1 MB launcher (budget 12).

### Phase 6: Fun tab
Refined plan (2026-12-04):
- **Crate** `crates/nook-games` (ratatui, serde, serde_json, shakmaty; no `rand`: an own seeded xorshift so games and bots are deterministic in tests and the seed is saved). nook's palette is copied into `nook_games::pal`, and a nook test checks it still matches `theme.rs`.
- **API**: `Game` trait: `key(GameKey) -> bool`, `tick(dt_ms) -> bool` (real-time movement, and bot turns in turn-based games), `draw(&self, buf, area)`, `status()` (list text like `◐ move 22`, `best 41.2k`), `hints()`, `save() -> serde_json::Value`, `level`/`set_level` (easy, normal, hard), `outcome()` (win, loss, draw, score). `GameKey` is the crate's own key enum; nook maps its keys to it. `Meta { id, name, mode, new(level, seed), load(value) }` in one registry. Heavy bots (Chess, Go) think on a background thread and the game polls the result in `tick`, so input never blocks.
- **Ownership**: the core agent writes the crate, the trait, the registry with all 22 entries, a placeholder module per game ("not built yet") and Snake as the reference game. Then six game agents in parallel, each replacing only its own modules: (A) Ludo, Snakes and Ladders, Property tycoon; (B) Chess, Checkers, Reversi; (C) Connect Four, Gomoku, Mancala, Go 9×9; (D) Blocks, 2048, Space shooter, Asteroids; (E) Territory, Light cycles, Typing race, Sea Battle; (F) Sokoban, Codebreaker, Nonograms. A seventh agent builds `music/` in nook at the same time. Last, one agent wires the Fun tab.
- **Fun tab** (`Fun.dc.html`): game list left (name + save text, `22 · ◐ saved` header), board centre with a `<game> · <mode>` header and `bots: <level> · autosaved move N`, right panel "This game" (started, played, per-game facts, record W·L) and the Music box. Saves `~/.nook/games/<id>.json` after every move (every 5 s in real-time games), records in `~/.nook/games/records.json`. `n` new game (replaces save, asks first), `d` cycles bot level, `p` pause, `↑↓` games, `Esc` back to Claude. Games load when the tab opens and drop when it closes; real-time games tick at most 30 fps and only while the tab is visible; leaving the tab pauses them.
- **Music** (8.8): source A is the Windows media session through WinRT (`windows` crate, `GlobalSystemMediaTransportControlsSessionManager`): title, artist, position, play/pause/next/prev. Source B is a local folder player (`music_dir` in config) with `rodio` (pure Rust decoders), shuffle and repeat; `m` switches source. Visualizer only for local playback, from the decoded samples (levels, no FFT). Nothing plays and nothing is loaded until the user starts it. Bottom bar shows `♪ <title>`. Tests never play audio or query the real media session (both behind traits).
- **Checks**: unit tests per game (rules, win detection, save/load round trip, bot returns a legal move within its time cap), headless snapshot of the Fun tab with Ludo, RAM with Chess and Go thinking (≤ 45 MB) and local music playing (≤ 40 MB) if a music file is available; otherwise say not measured.

- [x] `nook-games` crate: `Game` trait, registry, save/load, pause when hidden, 30 fps cap only while visible.
- [x] All 22 games and their bots (section 8.6). Build in this order so the tab is useful early: Ludo, Chess, Connect Four, Snake, Blocks (Tetris-style), 2048, then the rest.
- [x] Game list with save state text (`◐ move 22`, `best 41.2k`), game info panel (started, played time, record), new game (`n`, replaces save), bot level (`d`).
- [x] Music: media session now playing + controls; local folder player (`m` toggles source, folder set in config); optional visualizer.
- Note: 953 tests (633 nook + 320 nook-games: rules, wins, save/load round trips, bot legality and time caps, Knuth over all 1296 codes, every Sokoban level solved, unique nonograms). Fun tab keys: the list has focus first (`↑↓`, `enter` play, `n`, `d`, music `m` `space` `,` `.` `s` `r`); on the board every key goes to the game and `esc` pauses back to the list, so typing-race letters and game arrows never clash with nook keys. Sokoban levels, typing texts, nonograms and tycoon names are original. Not verified: playing each game by hand, the real Windows media session, local playback and its visualizer. RAM: workspace 21.8 MB; Go bot thinking +12.5 MB (est 36.7 MB with the workspace); music not measured (no music folder here).

### Phase 7: Setup wizard, Explorer menu, PowerShell, packaging
Refined plan (2026-12-04):
- **One install backend** (`install/`): every change goes through a `System` trait (registry under HKCU, files, environment, running a command) so tests use a fake system and temp dirs. Each step has `check()` (already done?), `plan()` (the exact list of changes, shown to the user before anything happens), `apply()` and `undo()`; every applied change is appended to `~/.nook/installed.json` (what, where, backup path), and `nook uninstall` replays that file backwards, so it removes exactly what nook added and nothing else.
- **Steps**: Claude Code (the existing `setup::install_at` hooks + statusLine with its one-time backup; `claude --version` check), GitHub (the `gh` accounts from Phase 5; `a` runs `gh auth login --web --git-protocol https` with stdin piped, shows the one-time code it prints, and waits; "Where new clones go" writes `clone_dir` to the config), shell and prompt (Starship via `winget install --id Starship.Starship -e` only after the user confirms the exact command; `assets/starship.toml` copied to `~/.config/nook-starship.toml`; one marked block in `$PROFILE` that sets `STARSHIP_CONFIG` and runs `starship init`, profile backed up first; a Windows Terminal colour scheme as a JSON fragment in `%LOCALAPPDATA%\Microsoft\Windows Terminal\Fragments\nook\` so the user's `settings.json` is never edited; JetBrains Mono detected from the installed font list, with a link if missing), Explorer menu (8.11 v1 keys under `HKCU\Software\Classes`), PATH (the folder of `nook.exe` added to the user `Path` in `HKCU\Environment`, then `WM_SETTINGCHANGE` broadcast).
- **Wizard** (`Setup.dc.html`): full-screen, block-letter wordmark, step rail ✓ ● ○, one card per step, `enter` continue, `s` skip, `esc` back. Shown on first run of bare `nook` (no `~/.nook/installed.json` and no config) and by `nook setup [claude|github|shell|explorer|path]`; `nook setup --dry-run` prints the plan only.
- **Icon**: a small ◆ icon embedded with `embed-resource` if the Windows SDK resource compiler is found at build time; otherwise the build skips it and the menu uses the exe's default icon.
- **Safety while building**: the backend and the wizard are tested only against the fake system and temp dirs. `nook setup` and `nook uninstall` are not run on this machine by the agents; the user runs them.
- **Agents**: S1 install backend + `nook setup/uninstall` CLI, S2 wizard UI + `assets/starship.toml` in parallel; then S3 wires the wizard (first run, GitHub login flow, step screens), README. Last: release build and the final RAM table.

- [x] Setup wizard (8.10) shown on first run and by `nook setup`, steps: welcome, Claude Code, GitHub accounts, shell and prompt, Explorer menu, done.
- [x] Explorer "Open with nook" (8.11).
- [x] `assets/starship.toml` matching `Prompt.dc.html`: two-line prompt, `╭─ ◆ <folder> <dir> ⎇ <branch> ↑n ●n` right side runtime, duration, clock, `╰─❯` green, red after failure.
- [x] `nook setup` installs Starship (via `winget install Starship.Starship` if missing, ask first), adds init line to `$PROFILE` (backup first), installs Windows Terminal scheme + JetBrains Mono check, adds `nook` to PATH.
- [x] `nook uninstall` reverses all of it.
- [x] README with install, keys, screenshots.
- [x] Release build, final RAM table.
- Note: 968 tests (648 nook + 320 nook-games). The install backend runs every change through a `System` trait and is tested only on a fake system and temp folders (round trips byte-identical, idempotent, dry run writes nothing); `nook setup` and `nook uninstall` were never run on this machine, so the registry, PATH, profile, winget, Windows Terminal fragment and the real `gh auth login` flow still need the user (`docs/manual-test.md`). The Explorer entry is v1 (classic menu, "Show more options" on Windows 11); the v2 compact-menu handler (sparse MSIX + certificate) is not built. Icon embedded with `embed-resource`. First bare `nook` opens the wizard once (`~/.nook/setup-seen`). Final RAM: workspace 22.5 MB, launcher/wizard 11.1 to 11.8 MB, Go bot est 35.2 MB; agents and music scenarios not measured.

### Part 2: native Windows app (Phases 8 to 14)

Decided with the user on 2026-12-04: nook stops being a terminal app and becomes a normal Windows desktop app. It must work with the mouse (every action clickable), keep the keyboard shortcuts, and stay lightweight.

Decisions:
- **Toolkit: egui**, drawn on the CPU. No browser engine, all Rust, so the backends from Phases 0 to 7 carry over. Phase 9 measured the GPU renderers and dropped them (see the Phase 9 note): the window uses egui 0.34 with the `egui_software_backend` rasteriser, `softbuffer` to present, and its own small `winit` loop (`nook-app/src/shell`), no `eframe`.
- **Replace the terminal UI.** The ratatui views, the VT input reader and the headless snapshot go once the window covers them (Phase 14). The hook, statusline, `run`, setup and uninstall commands stay.
- **Mockups first.** New window mockups in `design/app/`, approved by the user before any app code. They replace `design/*.dc.html` as the look to match; the palette (section 5) stays.
- **Claude Code still runs in a terminal pane.** It is a terminal program, so the window embeds a terminal widget: the existing `portable-pty` + `vt100` pane, painted as a cell grid by egui. Everything around it becomes normal UI: clickable tabs, tree, lists, buttons, splitters, menus, tooltips, scrollbars.
- **Two executables.** `nook.exe` is the window (Windows subsystem, no console). `nook-cli.exe` is a console program for `hook`, `statusline`, `run`, `setup`, `uninstall` and `dev`: Claude Code pipes JSON through hooks, and `run` must own a console for its child. Setup points the hooks at `nook-cli.exe`.
- **One window per workspace**, like VS Code. Open recent, open folder and clone open another `nook.exe` window.
- **Fonts**: UI text in Segoe UI and code in JetBrains Mono when installed, else Cascadia Mono, else Consolas, all loaded from `C:\Windows\Fonts` at start (nothing embedded, so the exe stays small). Charts, meters and sparklines are drawn as shapes, not braille or block characters.
- **Idle CPU ~0%**: egui repaints only on input or when a worker (PTY output, file watch, 2 s stats tick) asks for it.
- **RAM budgets (set in Phase 9 from measurements)**: start page or empty window ≤ 45 MB working set; workspace with Claude idle ≤ 60 MB; agents + background running ≤ 70 MB; Fun with a bot thinking ≤ 80 MB; local music ≤ 75 MB. A full redraw at 1440×900 must stay under 8 ms. Private bytes are recorded next to the working set.

Crates after the split:

```
crates/
├── nook-core/    library: config, paths, ingest, bg store + job, github, review (git, diff, apply, notes, commit),
│                 timelog, recent, folders, music, notify, install, pty + vt100 screen, sysstats, explorer model
├── nook-games/   unchanged; boards still draw into a ratatui Buffer, shown by the app's cell-grid widget
├── nook-cli/     nook-cli.exe: hook, statusline, run, setup, uninstall, dev
└── nook-app/     nook.exe: the window
```

### Phase 8: Window mockups
- [x] `design/app/app.css`: the shared look (palette, Segoe UI 13 px for UI, mono 13 px for code, flat controls, 1 px `LINE` borders, 4 px radius on buttons and inputs only, no shadows except menus and toasts).
- [x] One static HTML mockup per screen at 1440×900 in `design/app/`, each with a PNG in `design/app/img/` (rendered by Playwright, Edge): workspace (title bar, tab strip, explorer, Claude pane, side panel, status bar), start page (recent, open folder, GitHub), repos dialog (clone or create), agents, background, review, fun, time, setup wizard, settings (a form over `config.toml`), toasts and the right-click menus.
- [x] Every control in the mockups is something you can click; the keyboard shortcut shows in its tooltip or menu.
- [x] `design/app/README.md` lists the screens.
- [x] User approves the mockups before Phase 9 starts (approved 2026-12-04).

### Phase 9: Spike and core split
Refined plan (2026-12-04):
- **Split first** (one agent): new library crate `crates/nook-core` with the backends moved as they are (`git mv`): `bg`, `capture`, `config`, `folders`, `github`, `ingest`, `install`, `music`, `notify`, `paths`, `pty`, `recent`, `review`, `setup`, `sysstats`, `timelog`, plus a `palette` module (the section 5 colours as RGB, used by `install` and by the TUI `theme`). `pty` loses its ratatui drawing (that moves to the TUI as an extension trait) and gains `with_screen(|&vt100::Screen|)`. The TUI crate re-exports the moved modules at its root, so its own code keeps compiling unchanged. `explorer` and `spike` stay in the TUI for now.
- **Binary names**: `crates/nook` becomes `crates/nook-cli` and builds `nook-cli.exe` (the TUI lives there until Phase 14, plus `hook`, `statusline`, `run`, `setup`, `uninstall`, `dev`). The window is `crates/nook-app`, building `nook.exe`. CI builds and uploads both.
- **Spike** (`crates/nook-app`, eframe 0.38, no default features: renderer, `persistence`, `clipboard`): one window, dark title bar and caption colour through DWM, a drawn ◆ icon, size and position saved by eframe. It runs Claude Code (or `--cmd <program>`) in a terminal widget filling the window.
- **Terminal widget** (`nook-app/src/term/`): paints `vt100::Screen` as a cell grid (background runs as rectangles, text per row in one layout job, bold, inverse, underline, wide characters, cursor); keys from egui events to bytes (arrows and application cursor mode, Enter, Backspace, Tab, Shift+Tab, Esc, Home/End, PgUp/PgDn, Delete, F1 to F12, Ctrl+letter, Alt as ESC prefix); Ctrl+C sends `0x03`; paste with bracketed paste; mouse wheel scrolls the scrollback; resize follows the window. The PTY reader thread wakes egui with `request_repaint`, nothing redraws otherwise.
- **Fonts**: Segoe UI for interface text, mono from JetBrains Mono (system or per-user fonts), else Cascadia Mono, else Consolas, Segoe UI Symbol as fallback for glyphs, all read from the Windows font folders at start.
- **Own-frame screenshot**: `nook --shot <png> --shot-after <s>` saves the window's own rendered frame (egui screenshot command, a small PNG writer) and exits, so screens can be checked without capturing the desktop.
- **Measure**: release builds with `glow` and with `wgpu`; working set of an empty window (`--cmd` none) and of Claude idle in the window; pick the lighter renderer, write the budgets here and in `docs/perf.md`.

- [x] `nook-core` crate, TUI renamed to `nook-cli`, all tests still pass, CI builds both exes.
- [x] egui window with dark title bar (DWM), icon, saved size and position.
- [x] Terminal widget: `vt100` screen painted as a cell grid, Claude Code running in it, keys, paste, wheel scrollback, resize with the window.
- [x] RAM of an empty window and of the window with Claude idle, `glow` vs `wgpu`; pick one, set the app budgets in this section and `docs/perf.md`.
- Note: measured on this PC (AMD Radeon integrated GPU), release, working set / private: `wgpu` empty 318 / 360 MB, Claude idle 298 / 355 MB; `glow` empty 94 / 96 MB, Claude idle 98 / 97 MB, most of it the AMD OpenGL driver. A CPU probe (egui + `egui_software_backend`) was 35 / 19 MB, so the window renders on the CPU: empty 41.4 / 27.7 MB, Claude idle 47.8 / 33.8 MB, exe 2.9 MB, idle CPU ~0. Full redraw at 1440×900 5.75 ms, unchanged screen 0.83 ms, 2560×1440 full redraw 18.8 ms. Fonts on this PC: Consolas (no JetBrains Mono or Cascadia Mono installed) with Segoe UI Symbol fallback; block elements are drawn as rectangles. Dark title bar confirmed (DWM reports dark mode on); the caption colour cannot be read back. Not verified by hand: typing, paste, wheel, resize, DPI change, the icon. Open for Phase 10: symbol fallback glyphs sit 2 to 3 px low; `claude` started from inside another Claude Code session inherits `CLAUDE_CODE_*` variables (clear them when spawning); a folder opened as `C:\...` vs `c:/...` gets Claude's trust prompt again, so pass the path as Claude has it.

### Phase 10: Workspace window
- [ ] Tab strip with badges, explorer tree (click, double-click opens the editor, right-click menu), Claude and shell panes, side panel with resizable splitter and collapsible sections, status bar with clickable items, command palette (Ctrl+P), in-app toasts plus Windows toasts when unfocused.
- [ ] Terminal: mouse wheel scrollback, drag to select, copy on Ctrl+C with a selection, paste with Ctrl+V and right-click, clickable links.

### Phase 11: Agents, background, review
- [ ] The three screens from the mockups, clickable rows and buttons (stop, message, kill, follow, copy, revert hunk, commit, push), confirm dialogs for destructive actions.

### Phase 12: Start page, repos, time, settings
- [ ] Start page for bare `nook`, Windows folder picker, repos dialog, time screen with drawn charts and CSV export, settings page writing `config.toml`.

### Phase 13: Fun and music
- [ ] Game list and boards in the cell-grid widget, click a cell to move in board games, music controls as buttons.

### Phase 14: Setup, cleanup, packaging
- [ ] Setup wizard in the window, first run on a fresh machine.
- [ ] Remove the terminal UI code and its dependencies.
- [ ] CI builds both exes and uploads them as one zip; README, screenshots, final RAM table, manual checks.

---

## 8. Feature details

### 8.1 Claude pane
- Spawn `claude` with the project folder as cwd. Pass through args from `nook . -- <claude args>`.
- Keep Claude Code's own UI intact. nook adds information around it, never on top of it.
- On exit of `claude`, show "session ended, Enter to restart, Ctrl+R for launcher".

### 8.2 Usage meter (interesting version)
- Context bar: three segments (sys `ACCENT_DIM`, files `ACCENT`, chat `TEXT_2`), empty `SELECT`, a `WARN` `▕` at the auto-compact point. Legend line under it.
- Limit bars: fill color `ACCENT`, or `WARN` when over pace, or `DANGER` above 95%. A `TEXT` `┃` at the pace point. Text line: `▼ 17% under pace · lasts past reset` or `▲ 11% over pace · runs out Sun ~18:00`.
- Burn graph: braille sparkline, 20 buckets.

### 8.3 Agents visualization
- Graph auto-lays out up to 6 agents in a row, wraps beyond. Nested agents (an agent spawning agents) indent under their parent.
- Progress bar `▰▱` is based on the agent's own todos if it has them, else indeterminate (animated sweep, 4 fps).
- Timeline: one lane per agent, x = wall time since the first agent started, segment color by tool category.

### 8.4 Background processes
- Must show a process within 200 ms of Claude starting it. "Nothing runs hidden" is the promise.
- Logs kept 7 days, then deleted (configurable).

### 8.5 Review
- Reviewed state stored per file hash in `~/.nook/review/<repo-hash>.json`, reset when the file changes again.

### 8.6 Games (22) and bots
All bots are coded. No AI calls in the fun tab. Each game saves to `~/.nook/games/<id>.json` after every move or every 5 s in real-time games. Only `n` (new game) replaces a save.

| # | Game | Mode | Bot |
|---|---|---|---|
| 1 | Territory (Paper.io-style) | you vs 3 bots | bots trace short loops, return home when your head is near their trail, flood-fill to capture |
| 2 | Blocks (Tetris-style) | solo | SRS rotation, 7-bag, ghost piece, hold |
| 3 | Snake | solo | |
| 4 | 2048 | solo | |
| 5 | Space shooter | solo | wave patterns |
| 6 | Asteroids | solo | half-block rendering for 2× vertical resolution |
| 7 | Sokoban | solo | 50 bundled public-domain levels (check licenses, record sources) |
| 8 | Typing race | you vs bot | bot types at a chosen WPM with realistic variance and typos |
| 9 | Light cycles (Tron) | you vs 1-3 bots | flood-fill space evaluation, avoid dead ends |
| 10 | Ludo | you vs 3 bots | priority: capture > enter home > leave yard on 6 > safe square > advance furthest at risk |
| 11 | Property tycoon (Monopoly-like) | you vs 1-3 bots | buy if cash after purchase > reserve; complete colour sets; build evenly; simple trade acceptance by value. Use original names, no trademarked board names |
| 12 | Chess | you vs bot | `shakmaty` move gen, alpha-beta with iterative deepening, piece-square tables, levels by depth/time |
| 13 | Checkers | you vs bot | minimax depth 6-8, forced captures |
| 14 | Connect Four | you vs bot | minimax with alpha-beta depth 7, center preference |
| 15 | Reversi | you vs bot | minimax with mobility + corner + stability heuristic |
| 16 | Snakes and Ladders | you vs 1-3 bots | dice only |
| 17 | Sea Battle | you vs bot | hunt/target with probability density map |
| 18 | Gomoku | you vs bot | threat-space search (open fours/threes), shallow minimax |
| 19 | Mancala (Kalah) | you vs bot | minimax depth 8 |
| 20 | Go 9×9 | you vs bot | light MCTS with random playouts, time-capped (1-2 s per move, background thread) |
| 21 | Codebreaker (Mastermind-like) | you guess or bot guesses | Knuth's minimax algorithm |
| 22 | Nonograms | solo | bundled puzzles + generator, solver verifies unique solution |

Bot levels: easy / normal / hard, mostly by search depth or added randomness.

### 8.7 Time tracking
- A project is active for a minute if, in that minute, the user pressed a key in nook while that workspace was open, or Claude emitted any hook event for that project.
- Idle 5 minutes (configurable) ends the span.
- Split "Claude active" (hook events in the minute) vs "you only".
- Store spans in `~/.nook/time.db` (SQLite): `spans(project, start_utc, end_utc, kind)`.
- Day view: today timeline. Week view: the design. Month view: heatmap + per-project totals.
- Export CSV.

### 8.8 Music
- Source A: Windows media session. Show title, artist, position; play/pause/next/prev.
- Source B: local folder (`music_dir` in config), shuffle, repeat, simple queue.
- Visualizer: only for local playback by default. Optional WASAPI loopback for any audio, off by default, note its CPU cost.
- Bottom bar shows `♪ <title>` when something plays.

### 8.9 GitHub accounts and repos
- Auth goes through the GitHub CLI (`gh`), which already supports several accounts, device login and stores tokens in Windows Credential Manager. nook never stores tokens itself.
- Setup installs `gh` if missing (`winget install GitHub.cli`, ask first) and runs `gh auth login --hostname github.com --git-protocol https --web --scopes repo,read:org,workflow` inside a PTY. nook reads the one-time code from gh's output, shows it large, copies it on `c`, opens the browser, and waits.
- "Add another account" runs the same login again. Accounts: `gh auth status --json hosts` (fall back to parsing text on older gh). Per-account calls use `GH_TOKEN` from `gh auth token --user <login>` for that one process only, so the active gh account doesn't flip.
- Owners list = each account login + its orgs (`gh api user/orgs`). Repos: `gh repo list <owner> --limit 1000 --json name,description,primaryLanguage,visibility,updatedAt,defaultBranchRef,url`. Cache to `~/.nook/repos-cache.json`, refresh in the background when the screen opens and on `r`.
- Local markers: a repo counts as on this PC if a recent workspace or a folder in the clone directory has a matching `origin` remote. Enter on such a repo opens it instead of cloning.
- Clone: `gh repo clone <owner>/<name> <clone_dir>\<name>` with live progress in a status line, then open the workspace and start Claude Code.
- Create: form with owner, name (validated), description, private/public, README, .gitignore template, license. `gh repo create <owner>/<name> --private|--public --description … --add-readme --gitignore <t> --license <l> --clone` into the clone directory, then open. Errors from gh are shown inline, never as a modal.
- Clone directory is chosen in setup (default `%USERPROFILE%\projects`) and stored in config as `clone_dir`.

### 8.10 Setup wizard
- Full-screen TUI, design `Setup.dc.html`: block-letter `nook` wordmark in accent, step rail with ✓ ● ○, one card per step, `enter` continue, `s` skip, `esc` back. Every step can be redone later with `nook setup <step>`.
- Steps:
  1. Welcome: what nook will change on this PC (list), nothing happens without confirmation.
  2. Claude Code: check `claude` is on PATH and signed in (`claude --version`); offer the install command if missing. Install the hooks and statusLine (the real ones, not the spike's), with backup.
  3. GitHub accounts: 8.9.
  4. Shell and prompt: Starship + PowerShell profile + Windows Terminal scheme + font check, each a checkbox (Phase 7 items below).
  5. Explorer menu: 8.11, checkbox.
  6. Done: summary of what changed, `nook uninstall` reminder, `enter` opens the launcher.
- Every change is recorded in `~/.nook/installed.json` so `nook uninstall` can reverse exactly what was done.

### 8.11 Explorer "Open with nook"
- v1 (no admin rights): registry keys under `HKCU\Software\Classes`:
  - `Directory\shell\nook` (right-click a folder) and `Directory\Background\shell\nook` (right-click empty space inside a folder).
  - Value `(Default)` = `Open with nook`, `Icon` = path to `nook.exe` (embed a small ◆ icon resource with `winres` or `embed-resource`).
  - `command\(Default)` = `wt.exe -d "%V" "<path to nook.exe>" .` (falls back to `pwsh -NoExit -Command nook .` when Windows Terminal is missing).
- On Windows 11 these classic entries appear under "Show more options". Getting the item into the compact top menu (as in the design) needs a packaged COM `IExplorerCommand` handler registered through a sparse MSIX package with a signing certificate. That is v2: do it after v1 works, as a separate optional step in setup, and document the certificate step clearly.
- Uninstall removes the keys.

---

## 9. RAM and performance budget

Be honest in the README: the `claude` CLI itself is a Node.js process and uses its own memory (commonly a few hundred MB). nook's budget is for nook only.

| State | nook budget (working set) |
|---|---|
| Launcher | ≤ 12 MB |
| Workspace idle, side panel on | ≤ 25 MB |
| 5 agents + 3 background processes | ≤ 35 MB |
| Fun tab, Go/Chess bot thinking | ≤ 45 MB |
| Local music playing | ≤ 40 MB |
| Idle CPU | ~0% (no redraw without change) |
| Hook subcommand run time | < 30 ms |

Measure with Task Manager (Details, Memory (private working set)) or `Get-Process nook | Select WorkingSet64` and record a table per phase in `docs/perf.md`.

Techniques: event-driven redraw, bounded scrollback (default 5,000 lines), tail files from stored offsets, no full-transcript re-parse, games and music load only when opened and drop when closed.

---

## 10. Config (`~/.nook/config.toml`)

```toml
music_dir = "D:\\Music"
idle_minutes = 5
auto_compact_pct = 80
notify = true
bg_wrapper = true       # wrap background Bash in `nook run` (sets NOOK_BG_WRAP=1)
ascii_fallback = false
clone_dir = "C:\\Users\\you\\projects"
weekly_reset = "Mon 06:00"

[limits]            # only used when Claude Code does not report limits
five_hour_tokens = 0   # 0 = unknown, show tokens only
weekly_tokens = 0

[prices.usd_per_mtok]   # keep current with Anthropic pricing
"opus" = { input = 0.0, output = 0.0, cache_write = 0.0, cache_read = 0.0 }
"sonnet" = { input = 0.0, output = 0.0, cache_write = 0.0, cache_read = 0.0 }
"haiku" = { input = 0.0, output = 0.0, cache_write = 0.0, cache_read = 0.0 }
```

Prices are placeholders: fill them from Anthropic's pricing page during Phase 2 and note the date. Prefer the statusLine's own cost value whenever it exists.

---

## 11. Testing

- Reducers: fixture-driven unit tests from real Phase 0 payloads.
- Games: rules tests (legal moves, win detection, save/load round-trip) and a bot sanity test per game (bot never makes an illegal move over 1,000 random positions).
- Setup: test settings.json merge on sample files (existing hooks preserved, nook entries removable).
- Manual checklist per phase in `docs/manual-test.md`.

---

## 12. Out of scope (for now)

- Editing code inside nook (opens your editor instead).
- macOS/Linux packaging (keep code portable, but only Windows is tested).
- AI opponents in games.

---

## 13. Progress log

| Date | Phase | Note |
|---|---|---|
| 2026-12-03 | Plan | Designs approved, plan written |
| 2026-12-03 | 0 | Phase 0 refined: part A (tools) in cloud, part B (capture) on Windows |
| 2026-12-03 | 0 | Part A done: capture hooks, statusline, install/uninstall, report, PTY spike. Run guide in docs/phase0-run.md |
| 2026-12-03 | Plan | Added GitHub account repo picker + create repo, setup wizard, Explorer "Open with nook" (designs + 8.9 to 8.11) |
| 2026-12-04 | 0 | Part B done on Windows 11 (Claude Code 2.1.325): captured payloads, findings, fixtures, section 6 filled in. Official rate limits and context % exist; no todo tool; hook input rewrite works. PTY: fixed blank pane (CSI 6n), keep `vt100`. RAM ≤ 9.9 MB |
| 2026-12-04 | 1 | App shell: own VT input reader, PTY pane (Claude + pwsh), layout, bars, explorer with git markers, palette, dev snapshot. WT smoke run 21 MB. Manual checks pending |
| 2026-12-04 | 2 | Ingest per pane (NOOK_PANE_ID), atomic status, setup/uninstall with statusLine chaining, reducers, side panel (usage, limits + pace + burn, todos, git, connections), pane header, prompt chips. RAM 21.3 MB. `nook setup` not yet run by the user |
| 2026-12-04 | 3 | Agents tab (graph, timeline, detail, stop/message via Claude), `nook run` wrapper with job object and readable hook rewrite (no permission bypass), bg tab, Alt+` peek, badges. RAM 21.6 MB |
| 2026-12-04 | 4 | Review tab (diff, reviewed state, revert hunk, notes to Claude, commit reviewed files, P push), in-app toasts + native toast when unfocused. RAM 21.7 MB |
| 2026-12-04 | 5 | Launcher on bare `nook`, recent list, folder browser, repos via `gh` (owners, cache, clone, create), Ctrl+R/O/G overlays opening other workspaces in a new WT tab, time tracking to `time.jsonl` and the time screen with CSV export. RAM 24.2 MB, launcher 11.1 MB |
| 2026-12-04 | 6 | `nook-games` crate with all 22 games and coded bots, Fun tab (list, board, this game, records, autosave), music (Windows media session + local folder player with visualizer). RAM 21.8 MB idle, Go thinking est 36.7 MB |
| 2026-12-04 | 7 | Install backend (plan, record, exact undo), `nook setup`/`uninstall`, full-screen setup wizard with GitHub device login, Explorer menu v1, Starship theme + profile block, WT scheme fragment, PATH, icon, README with screenshots. Final RAM 22.5 MB workspace. Not run on this PC |
| 2026-12-04 | CI | GitHub Actions builds nook.exe on Windows (artifact `nook-windows-x64`), runs the tests, attaches the exe to a release on `v*` tags |
| 2026-12-04 | Plan | Change of direction: native Windows app with egui, terminal UI to be replaced, mockups first. Part 2 (Phases 8 to 14) added to section 7 |
| 2026-12-04 | 8 | Window mockups for 11 screens in `design/app/` (HTML + PNG), shared `app.css` and line icons. Waiting for approval |
| 2026-12-04 | 9 | `nook-core` split, TUI renamed `nook-cli`, `nook.exe` window: egui on the CPU (GPU renderers measured 94 to 360 MB on this AMD iGPU), terminal widget running Claude. RAM 41.4 MB empty, 47.8 MB Claude idle. 1002 tests |
