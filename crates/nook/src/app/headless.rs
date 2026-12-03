//! `nook dev snapshot`: render a screen into a `TestBackend` (no PTY, no input thread, no
//! terminal) and write it as HTML for comparison with `design/` in a browser.

use std::path::{Path, PathBuf};
use std::sync::mpsc;

use anyhow::{Context, Result, bail};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;

use super::keys::Focus;
use super::palette::Palette;
use super::tabs::Tab;
use super::{App, session, view};
use crate::ui::buffer_to_html;

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Screen {
    Workspace,
    Explorer,
    Palette,
    Shell,
    Agents,
}

/// Render `screen` at `cols`x`rows` for the project at `path`.
pub fn render(screen: Screen, cols: u16, rows: u16, path: &Path) -> Result<Buffer> {
    let root = std::path::absolute(path)?;
    if !root.is_dir() {
        bail!("{} is not a directory", path.display());
    }
    let (tx, _rx) = mpsc::channel();
    let mut app = App::new(root.clone(), Vec::new(), tx, true);
    app.git_branch = session::git_branch(&root);
    match screen {
        Screen::Workspace => {}
        Screen::Explorer => {
            app.focus = Focus::Explorer;
            // The first row is a directory when the project has any: open it.
            app.explorer.enter();
        }
        Screen::Palette => app.palette = Some(Palette::default()),
        Screen::Shell => app.tab = Tab::Shell,
        Screen::Agents => app.tab = Tab::Agents,
    }
    let mut term = Terminal::new(TestBackend::new(cols, rows))?;
    term.draw(|f| {
        view::draw(&mut app, f.buffer_mut());
    })?;
    Ok(term.backend().buffer().clone())
}

pub fn write_snapshot(screen: Screen, cols: u16, rows: u16, path: &Path, out: &PathBuf) -> Result<()> {
    let buf = render(screen, cols, rows, path)?;
    let html = buffer_to_html(&buf, &format!("nook snapshot: {screen:?} {cols}x{rows}"));
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    std::fs::write(out, html).with_context(|| format!("writing {}", out.display()))?;
    println!("wrote {}", out.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(buf: &Buffer) -> Vec<String> {
        (0..buf.area.height).map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect()).collect()
    }

    fn project() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("src")).unwrap();
        std::fs::write(d.path().join("README.md"), "x").unwrap();
        d
    }

    const SCREENS: [Screen; 5] =
        [Screen::Workspace, Screen::Explorer, Screen::Palette, Screen::Shell, Screen::Agents];

    #[test]
    fn every_screen_renders_at_both_sizes() {
        let d = project();
        for (cols, rows) in [(184, 45), (120, 34)] {
            for s in SCREENS {
                let buf = render(s, cols, rows, d.path()).unwrap();
                let t = text(&buf);
                let all = t.join("\n");
                assert!(t[0].contains("◆ nook"), "{s:?} {cols}: {}", t[0]);
                assert!(t[0].contains("claude") && t[0].contains("fun"));
                assert!(t[(rows - 1) as usize].contains("^P palette") || matches!(s, Screen::Palette | Screen::Explorer), "{s:?}");
                assert!(all.contains("EXPLORER"), "{s:?}");
                assert_eq!(all.contains("USAGE"), cols >= 150, "{s:?} {cols}");
                match s {
                    Screen::Workspace => assert!(all.contains("CLAUDE CODE") && all.contains(" CLAUDE ")),
                    Screen::Explorer => assert!(all.contains("▾ src") && all.contains("↑↓ move")),
                    Screen::Palette => assert!(all.contains("> ") && all.contains("Go to claude")),
                    Screen::Shell => assert!(all.contains("SHELL") && all.contains(" SHELL ")),
                    Screen::Agents => assert!(all.contains("no agents yet · Phase 3")),
                }
            }
        }
    }

    #[test]
    fn narrow_widths_hide_panels() {
        let d = project();
        let all = text(&render(Screen::Workspace, 99, 30, d.path()).unwrap()).join("\n");
        assert!(!all.contains("EXPLORER") && !all.contains("USAGE"));
        let all = text(&render(Screen::Workspace, 149, 40, d.path()).unwrap()).join("\n");
        assert!(all.contains("EXPLORER") && !all.contains("USAGE"));
    }

    #[test]
    fn rejects_a_missing_dir() {
        assert!(render(Screen::Workspace, 120, 34, Path::new("no/such/dir/anywhere")).is_err());
    }
}
