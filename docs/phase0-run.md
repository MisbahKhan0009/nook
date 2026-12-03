# Phase 0, part B: run on Windows

About 20 minutes. Everything here is reversible with `nook spike uninstall`.

## 1. Build

Prerequisites (once):

```powershell
winget install Rustlang.Rustup
# rustup asks for the Visual Studio C++ build tools if they are missing: accept.
```

Build:

```powershell
cd path\to\nook
cargo build --release
.\target\release\nook.exe --version
cargo test
```

If the build fails, paste the first error to Claude Code in this repo and fix it before going on (this code was compiled and tested on Linux only so far).

## 2. Install the capture

Use the release exe: its full path is written into Claude Code's settings, so don't run `cargo clean` until you uninstall.

```powershell
.\target\release\nook.exe spike install
```

- It backs up `%USERPROFILE%\.claude\settings.json` to `settings.json.nook-bak` first.
- If you already have a `statusLine` (for example ccusage), it is left alone and statusline data is not captured. To capture it, run `spike install --force-statusline`; yours is saved and restored on uninstall.
- Restart any running Claude Code sessions.

Quick check: start `claude` anywhere. The status line at the bottom should read `nook spike · <model>`. If hooks show errors, see Troubleshooting.

## 3. Scripted session

Use a throwaway folder so nothing private is captured:

```powershell
mkdir $env:TEMP\nook-spike; cd $env:TEMP\nook-spike
git init
"# spike" | Out-File README.md
claude
```

Paste this prompt:

```
This is a test session for a tool I'm building. Do these in order:
1. Make a todo list with the steps below and keep it updated as you go.
2. Read README.md.
3. Create notes.txt with three lines, then edit the second line.
4. Run `echo NOOK_REWRITE_TEST` with Bash and tell me exactly what it printed.
5. Start `ping -n 30 127.0.0.1` in the background, check its output once, then stop it.
6. Launch two subagents in parallel: one lists the files here and summarizes them, the other counts the lines in notes.txt. Wait for both and report.
7. Run `git status`.
```

Approve permission prompts when asked (that captures the Notification event). When it finishes:

1. Type `/compact` (captures PreCompact).
2. Type `/exit` (captures SessionEnd).

For step 4: if Claude reports `rewritten-by-nook`, hooks can rewrite commands, which the background view needs. If it reports `NOOK_REWRITE_TEST`, they can't, and nook uses the fallback.

## 4. Report

```powershell
cd path\to\nook
.\target\release\nook.exe spike report
```

Read `docs/phase0-findings.md`. It only lists key names, types and counts, but check the paths in it before committing.

Then copy one or two captured lines per event from `%USERPROFILE%\.nook\spike\*.jsonl` into `crates/nook/tests/fixtures/` as test data. Replace prompts, file contents and command output with short placeholders.

## 5. Embedded terminal check

```powershell
cd $env:TEMP\nook-spike
path\to\nook\target\release\nook.exe spike pty
```

Claude Code starts inside nook's pane. Check each item and write the results under "Notes from the manual checks" in the findings file:

- [ ] colors and bold look right
- [ ] the input box and the cursor are in the right place
- [ ] spinners and streaming text update smoothly
- [ ] a permission prompt can be answered with arrow keys and Enter
- [ ] Shift+Tab (plan mode), Esc (interrupt), Ctrl+C work
- [ ] pasting multi-line text works
- [ ] resizing the window reflows correctly
- [ ] Shift+PgUp / Shift+PgDn scroll back through history
- [ ] Bengali or emoji text doesn't break the layout

The header shows nook's RAM. Record the idle value and the value while Claude is streaming in `docs/perf.md`. A second opinion from PowerShell:

```powershell
Get-Process nook | Sort-Object StartTime | Select-Object -First 1 Name, @{n='MB';e={[math]::Round($_.WorkingSet64/1MB,1)}}
```

Exit with Ctrl+Q.

If several boxes fail in ways that look like rendering bugs (garbled lines, misplaced cursor), note it: Phase 1 then switches the parser from `vt100` to `alacritty_terminal`.

## 6. Clean up

```powershell
.\target\release\nook.exe spike uninstall
```

Check that `%USERPROFILE%\.claude\settings.json` matches the backup (`fc.exe settings.json settings.json.nook-bak`). The backup stays in place, delete it once you're happy.

## 7. Commit

Tick the Part B boxes in PLAN.md, fill in section 6 with the real field names, add a progress log line, commit (as yourself) and push.

You can also open Claude Code in this repo and say: "Phase 0 part B is captured. Read docs/phase0-findings.md, update PLAN.md section 6 and the checkboxes, add fixtures, and commit."

## Troubleshooting

- **Hook errors about the path:** Claude Code may run hooks through Git Bash or cmd. nook writes the exe path with forward slashes in quotes, which both accept. If it still fails, open settings.json and try the path with backslashes, then report it so `paths::self_command` gets fixed.
- **`spike pty` says it can't start claude:** it tries `claude`, then `cmd /c claude`. You can pass the full path: `nook spike pty -- C:\path\to\claude.exe`.
- **Nothing captured:** check that `%USERPROFILE%\.nook\spike\` exists after a prompt, and that you restarted Claude Code after installing.
