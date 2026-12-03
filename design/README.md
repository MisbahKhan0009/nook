# Design reference

Approved screens for nook, exported from the Claude design canvas:
https://claude.ai/artifact/DPfmCa9irXZiWpTN3P5FAR (private to the owner)

These `.dc.html` files are design markup, not app code. They need the canvas runtime to render, so read them as specs: layout, exact colors, glyphs, labels and sizes are all in the inline styles. Example values in them (projects, numbers, track names) are placeholders; the app must show real data.

| File | Screen |
|---|---|
| `Main.dc.html` | Workspace: explorer, Claude pane, side panel (usage, limits, todos, git, connections) |
| `Launcher.dc.html` | Launcher: recent workspaces, open folder, your GitHub repos |
| `Repos.dc.html` | Clone from connected GitHub accounts, or create a new repo |
| `Setup.dc.html` | Install wizard (GitHub accounts step shown) |
| `ContextMenu.dc.html` | Windows Explorer "Open with nook" |
| `Agents.dc.html` | Agents: graph, timeline, selected agent log |
| `Background.dc.html` | Background processes Claude started, live output |
| `Review.dc.html` | Diff review and commit |
| `Notify.dc.html` | Windows notifications |
| `Fun.dc.html` | Games and music |
| `Time.dc.html` | Time per project |
| `Prompt.dc.html` | PowerShell prompt theme |
| `canvas.json` | Canvas layout and the palette note |

Base size: 1440×900 px, JetBrains Mono 13 px, line height 20 px.
