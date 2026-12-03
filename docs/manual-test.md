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
