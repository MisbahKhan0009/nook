# Manual test checklist

Hands-on checks that unit tests and headless snapshots cannot cover. Run them in Windows Terminal with PowerShell 7, from a release build (`cargo build --release`, then `target\release\nook.exe`). Mark each line pass or fail with a date.

## Phase 1: shell of the app

Start: `target\release\nook.exe` in a project folder.

| # | Check | Expected | Result |
|---|---|---|---|
| 1 | Start | Top bar, explorer, CLAUDE CODE pane with Claude's welcome, side panel with `–` values, bottom bar `CLAUDE` badge | |
| 2 | Type `hello` and Enter | Text appears in Claude's input box, Claude answers | |
| 3 | Paste 3 lines (Ctrl+V or right click) | One paste, all 3 lines in Claude's box, nothing sent early | |
| 4 | Type `বাংলা 😀` | Same as plain `claude`: no broken box borders | |
| 5 | Mouse wheel and Shift+PgUp/PgDn over the Claude pane | Claude's own transcript scrolls | |
| 6 | Shift+Tab, arrows, Esc in Claude | Work as in plain `claude` | |
| 7 | Ctrl+P | Palette opens over the pane; type to filter, Enter runs, Esc closes | |
| 8 | Alt+5 (or Ctrl+Space) | Shell tab with `pwsh`; `ls` works; Alt+1 goes back to Claude | |
| 9 | Click the explorer, arrows, Enter on a folder and a file | Folder folds; file opens in `$EDITOR`, `code` or Notepad | |
| 10 | Alt+. | Side panel hides and shows | |
| 11 | Resize the window narrow then wide | Panels hide below 150 / 100 columns, Claude reflows | |
| 12 | `nook dev glyphs` | Every glyph draws in one cell; if not, set `ascii_fallback = true` in `~/.nook/config.toml` | |
| 13 | Ctrl+Q | nook and its `claude` child both exit, terminal is restored | |
| 14 | RAM: `Get-Process nook \| Select WorkingSet64,PrivateMemorySize64` while idle | Working set ≤ 25 MB | |

## Phase 2: ingest and side panel

First run `target\release\nook.exe setup` (backs up `~/.claude/settings.json` to `settings.json.nook-bak`, adds nook's hooks and statusLine). Undo with `nook uninstall`.

| # | Check | Expected | Result |
|---|---|---|---|
| 1 | Start nook, send one prompt | Pane header shows `<model> · session <time>`; USAGE shows context, in / out · cost | |
| 2 | Limits | 5-hour and weekly bars with `┃` pace mark, `resets …`, pace text; burn graph after a few prompts | |
| 3 | Prompt chip | `tok · $ · s` chip at the right end of your prompt's row once Claude finishes; never over Claude's text | |
| 4 | Edit a file through Claude | GIT section lists it with `+/-` within ~5 s | |
| 5 | Connections | `mcp` row lists your servers (● connected, ○ not) within ~30 s; `hooks n ok` | |
| 6 | Plain `claude` outside nook | Unchanged; nothing written to `~/.nook/sessions` | |
| 7 | `nook uninstall` | `settings.json` back to the original | |

## Phase 3: agents and background

Needs `nook setup` (Phase 2). Background wrapping can be turned off with `bg_wrapper = false` in `~/.nook/config.toml`.

| # | Check | Expected | Result |
|---|---|---|---|
| 1 | Ask Claude to run two agents in parallel | `agents ●2` badge; Alt+2 shows cards running then done, timeline lanes, detail with live log and tokens | |
| 2 | Tab / arrows on the agents tab, `v` | Selection moves; list mode toggles | |
| 3 | `x` on a running background agent, `y` | Claude's input shows `Stop background task <id> … with TaskStop.`; Enter stops it | |
| 4 | `i`, type a message, Enter | Claude receives `Send this message to agent <id> with SendMessage: …` | |
| 5 | Ask Claude to start `npm run dev` (or any long command) in the background | Approval prompt (if any) shows `nook.exe run … -- '<your command>'` readably; the bg tab shows it within a second, output streams, port shown | |
| 6 | Auto mode | The wrapped background command is not denied (if it is, set `bg_wrapper = false` and note it here) | |
| 7 | Bg keys: `f`, `/` + `n`, `a` type + Enter, `s`, `c`, `k` + `y` | Follow toggles; search highlights; typed line reaches the process; output pasted into Claude (not sent); clipboard has the output; process tree killed | |
| 8 | Alt+` from the Claude tab | Peek overlay opens and closes | |
| 9 | Claude stops a background task itself (TaskStop) | The process and its children end; bg shows it stopped | |

## Phase 4: review and notifications

| # | Check | Expected | Result |
|---|---|---|---|
| 1 | Alt+4 with uncommitted changes | Files with +/-, diff with hunk headers, green added rows; `review ●n` badge | |
| 2 | `]` `[`, `j` `k`, `u`, `w` | Hunk jumps, cursor moves, split view, whitespace hidden | |
| 3 | `x` then `y` on a hunk | Only that hunk is reverted in the file | |
| 4 | `n` note, Enter, then `S` | Note listed; Claude receives one "Review notes:" prompt | |
| 5 | `d` | Claude drafts a message; it appears in the commit box | |
| 6 | `a` on two files, `c`, Ctrl+Enter | Only those two files committed, as you, no co-author line; commit hooks run | |
| 7 | `P` | `git push` runs; result shown | |
| 8 | Claude finishes while nook is focused | Toast top right, gone after 6 s | |
| 9 | Claude asks for approval while another window is focused | Windows toast "Claude needs approval" (from Windows PowerShell); nothing in `~/.nook/notify.log` | |
| 10 | Click `notify` in the bottom bar | Toggles; no toasts while off | |

## Phase 5: launcher, repos, time

| # | Check | Expected | Result |
|---|---|---|---|
| 1 | Run bare `nook` | Launcher: recent workspaces with branch and dirty marker, Open folder and GitHub repos cards | |
| 2 | Type to filter, `1`-`9`, `Del` | List filters; number opens that workspace; Del forgets it (gone from `~/.nook/recent.json`) | |
| 3 | Paste a folder path, then a github.com URL | Path opens; URL clones into `clone_dir` (or `~/projects`) with live status, then opens | |
| 4 | Ctrl+O in the launcher | Folder browser: drives, → into, ← up, typing filters, Enter opens | |
| 5 | Ctrl+G | Owners from every `gh` account and its orgs; repos listed (cached on the second open); ✓ on ones already on this PC | |
| 6 | Enter on a repo not on this PC | `gh repo clone` progress, then nook opens it | |
| 7 | Ctrl+N, fill the form, Ctrl+Enter | Repo created on GitHub, cloned and opened; gh errors shown inline | |
| 8 | Tab to owners, `r`; then `a` | Refresh runs; `a` explains `gh auth login` | |
| 9 | Inside a workspace (explorer focused): Ctrl+R, pick another workspace | It opens in a new Windows Terminal tab; this Claude session keeps running | |
| 10 | Work for 15 min, then Ctrl+P → time | Today timeline and week bars show that time; Claude minutes counted as Claude active | |
| 11 | `d` `w` `m`, ← →, `e` | Views switch; ranges move; CSV written to `~/.nook/time-<range>.csv` | |

## Phase 6: fun tab and music

| # | Check | Expected | Result |
|---|---|---|---|
| 1 | Alt+6 | Game list (ARCADE, BOARD, PUZZLE) with save text; music box; nothing ticking until a game is opened | |
| 2 | Enter on Ludo, `space`, `1`-`4` | Dice, token moves, bots move about every half second, log beside the board | |
| 3 | `esc`, switch tab, come back | Game paused and saved; `◐ move N` in the list; board restored exactly | |
| 4 | Snake / Blocks / Asteroids | Smooth at 30 fps; CPU drops to idle when you leave the tab | |
| 5 | Chess and Go on hard | Input stays responsive while the bot thinks; bot moves within ~2 s | |
| 6 | Typing race | Letters, including n, d, p, m, go to the race, not to nook | |
| 7 | `n` on a game with a save, then `y` | Asks first; new game replaces the save | |
| 8 | `d` | Bot level cycles easy, normal, hard; shown in the header | |
| 9 | Play music in Spotify or a browser | Music box shows the title, app, position; `space` `,` `.` control it; bottom bar shows `♪ <title>` | |
| 10 | Set `music_dir`, press `m` | Local folder plays with a moving visualizer; `s` shuffle, `r` repeat | |
| 11 | Look at every game once | Boards fit at your usual window size; glyphs render in your font | |

## Phase 7: setup and uninstall (run these yourself; nothing here was run on this PC)

| # | Check | Expected | Result |
|---|---|---|---|
| 1 | `nook setup --dry-run` | Prints each step's exact changes; nothing written | |
| 2 | First bare `nook` | Wizard opens once; `esc` on step 1 goes to the launcher; never shows again | |
| 3 | Wizard, Claude step, enter twice | Plan shown, then hooks + status line added; `~/.claude/settings.json.nook-bak` kept | |
| 4 | GitHub step, `a` | Browser opens at github.com/login/device; the code shows; `c` copies it; account appears after approval | |
| 5 | Shell step | Starship installed via winget only after you confirm; profile block between `# >>> nook >>>` markers; new pwsh shows the two-line prompt; scheme `nook` listed in Windows Terminal | |
| 6 | Explorer step | Right-click a folder → Show more options → Open with nook opens a WT tab there | |
| 7 | PATH step | New terminal: `nook` runs from any folder | |
| 8 | `nook uninstall` | Everything above removed; profile otherwise byte-identical; Starship left installed with a note | |
