# nook

nook is a terminal workspace for Claude Code on Windows. Claude Code runs untouched in a PTY pane. nook adds the panels around it:

- usage and limits, with pace
- an agents view and a background processes view
- review and commit
- a launcher and your GitHub repos
- time tracking
- a fun tab with 22 games against coded bots, plus music controls

nook is written in Rust with ratatui. It runs on Windows 11 only, in PowerShell 7 and Windows Terminal.

## Status

nook is built phase by phase. The plan is in [PLAN.md](PLAN.md); the screens it follows are in [design/](design/).

Phases 0 to 7 are built and covered by automated tests. `nook setup` and `nook uninstall` are tested against a fake system and temp folders, not yet on a real machine.

Still needs hands-on checking (see [docs/manual-test.md](docs/manual-test.md)):

- Typing, paste, emoji, mouse wheel, shell tab, resize and glyph font in the Claude pane.
- Live side panel, prompt chips and limits with a real Claude session.
- The `nook run` hook rewrite and its approval prompt, stop and message for agents, copy to clipboard, the peek overlay.
- Native Windows toasts, and the focus rule for them.
- A real new Windows Terminal tab from the launcher, real `gh repo clone` and `gh repo create`, the time log over a working day.
- Playing each game by hand, the Windows media session, local music playback and its visualizer.
- Starship, the PowerShell profile block, the Explorer menu and the PATH change from `nook setup`.

Until someone ticks those, treat them as unverified.

## Requirements

- Windows 11, Windows Terminal, PowerShell 7.
- Claude Code CLI (`claude` on PATH).
- Rust stable, to build from source.
- Optional: `gh` (GitHub CLI) for the repos screen.
- Optional: Starship. `nook setup` installs it with winget if you agree.
- Recommended font: JetBrains Mono. Run `nook dev glyphs` to check your font.

## Install

GitHub Actions builds `nook.exe` on every push ([.github/workflows/build.yml](.github/workflows/build.yml)). Download it from the `nook-windows-x64` artifact of a run on the Actions tab, or from a release: pushing a tag like `v0.1.0` attaches the exe to a GitHub release.

Or build from source:

```powershell
cargo build --release
```

The exe is `target\release\nook.exe`.

Then run the setup wizard (the first bare `nook` also opens it, once):

```powershell
target\release\nook.exe setup
```

The steps are:

| Step | What it does |
|---|---|
| `claude` | Checks `claude --version`. Backs up `~/.claude/settings.json` once, adds nook's hooks and a status line. |
| `github` | Shows your `gh` accounts, can sign in with `gh auth login --web`, sets where new clones go (`clone_dir`). |
| `shell` | Starship via winget (after you confirm), the nook prompt theme, a marked block in your PowerShell profile (backed up first), a Windows Terminal colour scheme named `nook`, a JetBrains Mono check. |
| `explorer` | Adds "Open with nook" to the folder right-click menu (per-user registry keys). |
| `path` | Adds the folder of `nook.exe` to your user PATH. |

nook shows the exact changes of each step before it applies them. Nothing changes without your confirmation.

```powershell
nook setup --dry-run      # print the plan, change nothing
nook setup shell          # run one step
nook setup --yes          # apply everything without asking
```

Live usage data appears only after `nook setup` installs the hooks and the status line. If you already had a status line, nook keeps it: it runs yours and prints its output (chained).

## Use

```powershell
nook                      # launcher: recent workspaces, open folder, GitHub repos
nook .                    # open the workspace for this folder
nook C:\code\my-app       # open the workspace for a path
nook . -- --resume        # pass arguments to claude after --
```

Plain `claude` outside nook is unchanged and records nothing.

### Keys

| Key | Action |
|---|---|
| `Ctrl+P` | Command palette (all actions, including time and setup) |
| `Ctrl+Q` | Quit nook and its `claude` child |
| `Alt+1` to `Alt+6` | Tabs: claude, agents, bg, review, shell, fun |
| `` Ctrl+` `` or `Ctrl+Space` | Shell tab (both arrive as the same byte) |
| `` Alt+` `` | Peek at background processes from any tab |
| `Alt+.` | Show or hide the side panel |
| `Ctrl+R` | Launcher: open another workspace in a new Windows Terminal tab |
| `Ctrl+O` | Open a folder |
| `Ctrl+G` | Your GitHub repos (clone and open) |
| `Ctrl+N` | New repository (in the launcher and repos screens) |
| `Ctrl+B` | Show or hide the explorer |
| `Esc` | Back to the Claude tab |

Chords. Claude Code uses `Ctrl+R`, `Ctrl+O`, `Ctrl+B` and `Ctrl+G` itself. While the Claude pane (or the shell pane) has focus, those keys go to it. nook's versions work from any other focus, or from the palette. `Ctrl+P`, `Ctrl+Q`, `Alt+1` to `Alt+6` and `` Ctrl+` ``/`Ctrl+Space` are always nook's. `Ctrl+.` cannot be sent by a terminal, so use `Alt+.`.

Keys inside each screen:

| Screen | Keys |
|---|---|
| Agents | `Tab` and arrows select, `v` toggles the list mode, `x` then `y` stops a background agent, `i` messages an agent |
| Bg | `f` follow, `/` search then `n` next, `a` type to the process, `s` paste output into Claude (not sent), `c` copy output, `k` then `y` kill the process tree |
| Review | `]` `[` jump hunks, `j` `k` move, `u` split view, `w` hide whitespace, `x` then `y` revert a hunk, `n` note, `S` send notes to Claude, `d` draft a commit message, `a` mark a file, `c` commit, `Ctrl+Enter` confirm, `P` push after a commit |
| Launcher | Type to filter, `1` to `9` open, `Del` forget a workspace, `Ctrl+O` folders, `Ctrl+G` repos |
| Repos | `Tab` to owners, `Enter` clone or open, `r` refresh, `a` explains `gh auth login`, `Ctrl+N` new repo |
| Time | `d` `w` `m` day, week, month, arrows move the range, `e` export CSV |
| Fun | List has focus first: arrows, `Enter` play, `n` new game (asks first), `d` bot level, music `m` `space` `,` `.` `s` `r`. On a board every key goes to the game; `Esc` pauses back to the list |

`Ctrl+Shift+Enter` reaches nook as `Ctrl+Enter` in Windows Terminal, so push is `P` after a commit.

## How it works

Background commands. When Claude starts a background Bash command, a hook rewrites it to `nook run ... -- '<your command>'`. The approval prompt shows that readable command. This does not bypass permissions: Claude still asks as usual. The bg tab lists the process within a second, streams its output and shows its port. Set `bg_wrapper = false` to turn the wrapper off.

Stop and message. nook has no private channel to an agent. `x` types `Stop background task <id> ... with TaskStop.` into Claude's input, and `i` types `Send this message to agent <id> with SendMessage: ...`. You press Enter in Claude to send it.

Notifications. When Claude finishes or needs approval, nook shows a toast in the top right for 6 seconds. When the terminal is not focused, it also raises a Windows toast through PowerShell. Click `notify` in the bottom bar, or set `notify = false`, to turn them off.

## Data and privacy

- Everything stays on your PC, in `~/.nook/` and `~/.claude/`.
- nook never stores tokens. `gh` keeps them in Windows Credential Manager.
- Numbers come from official sources: Claude Code's status line (context, cost, 5-hour and weekly limits with real reset times), hook payloads, transcripts, git and the system. Where nook has to estimate, the value is labelled `est`. Where there is no source, it shows `–`.
- Todos show `–` on Claude Code 2.1.325: that build has no todo tool.

## Memory

nook's own memory, measured on Windows 11 in Windows Terminal (release build). Full log in [docs/perf.md](docs/perf.md).

| Scenario | Measured | Budget |
|---|---|---|
| Workspace, Claude idle | 22.5 MB working set, 9.3 MB private | 25 MB |
| Bare `nook` (launcher or first-run wizard) | 11.1 to 11.8 MB | 12 MB |
| Hardest Go bot thinking | +12.7 MB in a bench process, est 35.2 MB with the workspace | 45 MB |
| Five agents and three background processes | not measured | 35 MB |

Music playback has not been measured. The Go figure was not measured in a live Fun tab.

These numbers are for nook only. `claude` is a Node.js process and uses its own memory on top.

## Configuration

`~/.nook/config.toml`. Every key is optional. A bad file falls back to defaults and shows the error.

| Key | Default | Meaning |
|---|---|---|
| `music_dir` | none | Folder for the local music player |
| `idle_minutes` | `5` | Idle time that ends a time-tracking span |
| `auto_compact_pct` | `80` | Where the auto-compact marker sits on the context bar |
| `notify` | `true` | Toasts when Claude finishes or needs approval |
| `bg_wrapper` | `true` | Wrap background Bash commands in `nook run` |
| `ascii_fallback` | `false` | ASCII instead of box and braille glyphs |
| `clone_dir` | none (setup uses `~/Projects`) | Where new GitHub clones go |
| `weekly_reset` | `"Mon 06:00"` | Weekly limit reset, used when Claude reports none |
| `[limits] five_hour_tokens`, `weekly_tokens` | `0` | Token limits, only used when Claude Code reports none (shown as `est`) |
| `[prices.usd_per_mtok]` | empty | Per-model price table (`input`, `output`, `cache_write`, `cache_read`) |

```toml
music_dir = "D:\\Music"
bg_wrapper = true

[limits]
five_hour_tokens = 0
weekly_tokens = 0
```

## Screenshots

| | |
|---|---|
| ![Workspace](docs/img/workspace.png) | Workspace: explorer, Claude pane, side panel |
| ![Agents](docs/img/agents.png) | Agents: graph, timeline, live log |
| ![Review](docs/img/review.png) | Review: diff, notes, commit |
| ![Launcher](docs/img/launcher.png) | Launcher: recent workspaces |
| ![Repos](docs/img/repos.png) | GitHub repos: clone or create |
| ![Time](docs/img/time.png) | Time per project |
| ![Fun](docs/img/fun.png) | Fun tab: games and music |
| ![Setup](docs/img/setup.png) | Setup wizard |

## Uninstall

```powershell
nook uninstall --dry-run   # print the plan, change nothing
nook uninstall             # undo, newest change first
```

`nook uninstall` reverses exactly what `nook setup` recorded in `~/.nook/installed.json`, and nothing else. Your own status line is restored. Then delete `~/.nook/` if you want the data gone too.

## Development

```powershell
cargo test --workspace
nook dev snapshot --screen workspace --out x.html
nook dev glyphs
nook dev bench-games
```

- `snapshot` renders a screen headless to an HTML file with exact cell colours. Screens: `workspace`, `explorer`, `palette`, `shell`, `agents`, `bg`, `review`, `fun`, `launcher`, `folders`, `repos`, `time`. Options: `--cols`, `--rows`, `--path`, `--fixtures`.
- `glyphs` prints every glyph with its ASCII fallback.
- `bench-games` plays one move against the hardest Chess and Go bots and samples RAM.

## License

License: not chosen yet.
