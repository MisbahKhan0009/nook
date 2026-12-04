# Window mockups (Part 2)

Mockups for nook as a native Windows app (egui), PLAN.md Part 2, Phase 8. They replace the terminal designs in `design/*.dc.html` as the look to match. The palette is unchanged (PLAN.md section 5).

These are static HTML pages at 1440×900, including the Windows title bar. Open one in a browser, or look at the PNG in `img/`. The values in them (projects, numbers, track names) are placeholders: the app shows real data.

| File | Screen |
|---|---|
| `workspace.html` | Workspace: toolbar with tabs, explorer, Claude pane, side panel, status bar |
| `start.html` | Start page for a bare `nook`: recent workspaces, open folder, GitHub |
| `repos.html` | Clone from GitHub or create a repository (dialog) |
| `agents.html` | Agents: graph, timeline, selected agent, message and stop |
| `background.html` | Background processes Claude started, live output, kill with confirm |
| `review.html` | Diff review, notes to Claude, commit |
| `time.html` | Time per project |
| `fun.html` | Games and music |
| `setup.html` | First-run setup wizard (GitHub step) |
| `settings.html` | Settings, a form over `~/.nook/config.toml` |
| `menus.html` | Command palette, right-click menu, toasts, tooltip |

Shared files: `app.css` (the look) and `icons.js` (line icons). The app draws the same icons with egui's painter.

Rules the mockups follow:

- Everything you can do is a visible control you can click. Keyboard shortcuts stay, and show in tooltips, menus and `kbd` hints.
- Segoe UI for interface text. JetBrains Mono (else Cascadia Mono, else Consolas) for code, the terminal and game boards.
- Flat: 1 px borders, 4 px radius on buttons and inputs only, shadows only on menus, dialogs and toasts. One accent colour.
- Meters, charts and graphs are drawn shapes, not block or braille characters.

The PNGs were rendered with Playwright (Edge) at a 1440×900 viewport.
