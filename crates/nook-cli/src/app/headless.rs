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
use crate::ingest::{SessionState, reader};
use crate::screens::{FixtureScreen, Host};
use crate::ui::buffer_to_html;
use crate::ui::gitinfo;

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Screen {
    Workspace,
    Explorer,
    Palette,
    Shell,
    Agents,
    Bg,
    Review,
    Fun,
    Launcher,
    Folders,
    Repos,
    Time,
    Setup,
}

/// Render `screen` at `cols`x`rows` for the project at `path`.
/// With `fixtures`, the side panel shows that captured session (real values, fixed clock).
pub fn render(screen: Screen, cols: u16, rows: u16, path: &Path, fixtures: Option<&Path>) -> Result<Buffer> {
    if screen == Screen::Setup {
        return render_setup(cols, rows);
    }
    let root = std::path::absolute(path)?;
    if !root.is_dir() {
        bail!("{} is not a directory", path.display());
    }
    let (tx, _rx) = mpsc::channel();
    let mut app = App::new(root.clone(), Vec::new(), tx, true);
    app.git_branch = session::git_branch(&root);
    if let Some(dir) = fixtures {
        let st = reader::from_fixture_dir(dir);
        app.live.now = fixture_now(&st);
        app.live.git = gitinfo::read(&root);
        app.live.session = Some(st);
        let bg = dir.join("bg");
        if bg.is_dir() {
            app.live.load_bg_dir(&bg);
        }
    }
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
        Screen::Bg => app.tab = Tab::Bg,
        Screen::Review => {
            app.tab = Tab::Review;
            // Real diff of `path`, loaded here instead of in a worker.
            app.review_ensure_state();
            let loaded = crate::review::diff::load(&root, false).map_err(|e| format!("{e:#}"));
            app.on_review_loaded(loaded);
            app.review.reset_cursor();
        }
        Screen::Fun => app.fun_snapshot(),
        Screen::Launcher => app.overlay = Some(Host::fixture(FixtureScreen::Launcher)),
        Screen::Folders => app.overlay = Some(Host::fixture(FixtureScreen::Folders)),
        Screen::Repos => app.overlay = Some(Host::fixture(FixtureScreen::Repos)),
        Screen::Time => app.overlay = Some(Host::fixture(FixtureScreen::Time)),
        Screen::Setup => unreachable!("rendered before the app is built"),
    }
    let mut term = Terminal::new(TestBackend::new(cols, rows))?;
    term.draw(|f| {
        view::draw(&mut app, f.buffer_mut());
    })?;
    Ok(term.backend().buffer().clone())
}

/// The setup wizard's GitHub step with fixed data (no app, no machine access).
fn render_setup(cols: u16, rows: u16) -> Result<Buffer> {
    let view = crate::wizard::fixture::snapshot_github().view();
    let mut term = Terminal::new(TestBackend::new(cols, rows))?;
    term.draw(|f| {
        let area = f.area();
        crate::ui::setup_screen(f.buffer_mut(), area, &view);
    })?;
    Ok(term.backend().buffer().clone())
}

/// The latest timestamp the fixture state carries (unix s), so pace and burn render as captured.
fn fixture_now(st: &SessionState) -> Option<i64> {
    let ms = |v: Option<i64>| v.map(|t| t / 1000);
    [
        st.burn.iter().map(|b| b.0).max(),
        ms(st.last_stop_ms),
        ms(st.prompts.iter().map(|p| p.started_ms).max()),
        ms(st.last_hook_failure.as_ref().map(|f| f.ts_ms)),
    ]
    .into_iter()
    .flatten()
    .max()
}

pub fn write_snapshot(
    screen: Screen,
    cols: u16,
    rows: u16,
    path: &Path,
    fixtures: Option<&Path>,
    out: &PathBuf,
) -> Result<()> {
    let buf = render(screen, cols, rows, path, fixtures)?;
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

    const SCREENS: [Screen; 7] = [
        Screen::Workspace,
        Screen::Explorer,
        Screen::Palette,
        Screen::Shell,
        Screen::Agents,
        Screen::Bg,
        Screen::Review,
    ];

    #[test]
    fn every_screen_renders_at_both_sizes() {
        // Other tests flip the global ASCII glyph switch; hold the shared lock.
        let _l = crate::ui::ASCII_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let d = project();
        for (cols, rows) in [(184, 45), (120, 34)] {
            for s in SCREENS {
                let buf = render(s, cols, rows, d.path(), None).unwrap();
                let t = text(&buf);
                let all = t.join("\n");
                assert!(t[0].contains("◆ nook"), "{s:?} {cols}: {}", t[0]);
                assert!(t[0].contains("claude") && t[0].contains("fun"));
                assert!(t[(rows - 1) as usize].contains("^P palette") || matches!(s, Screen::Palette | Screen::Explorer | Screen::Agents | Screen::Bg | Screen::Review), "{s:?}");
                // Agents and bg are full-screen tabs: no explorer or side panel.
                let panels = !matches!(s, Screen::Agents | Screen::Bg | Screen::Review);
                assert_eq!(all.contains("EXPLORER"), panels, "{s:?}");
                assert_eq!(all.contains("USAGE"), panels && cols >= 150, "{s:?} {cols}");
                match s {
                    Screen::Workspace => assert!(all.contains("CLAUDE CODE") && all.contains(" CLAUDE ")),
                    Screen::Explorer => assert!(all.contains("▾ src") && all.contains("↑↓ move")),
                    Screen::Palette => assert!(all.contains("> ") && all.contains("Go to claude")),
                    Screen::Shell => assert!(all.contains("SHELL") && all.contains(" SHELL ")),
                    Screen::Agents => assert!(all.contains("AGENTS") && all.contains("no agents yet")),
                    Screen::Bg => assert!(all.contains("BG") && all.contains("Output appears here")),
                    Screen::Review => assert!(all.contains("REVIEW") && all.contains("Nothing to review"), "{all}"),
                    Screen::Fun => unreachable!("tested apart"),
                    Screen::Launcher | Screen::Folders | Screen::Repos | Screen::Time | Screen::Setup => unreachable!("tested apart"),
                }
            }
        }
    }

    #[test]
    fn overlay_screens_render_fixture_data_at_both_sizes() {
        let _l = crate::ui::ASCII_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let d = project();
        for (cols, rows) in [(184, 45), (120, 34)] {
            for (s, want, bar) in [
                (Screen::Launcher, "demo-app", " LAUNCH "),
                (Screen::Folders, "OPEN FOLDER", " OPEN "),
                (Screen::Repos, "demo-app", " REPOS "),
                (Screen::Time, "BY PROJECT", " TIME "),
            ] {
                let t = text(&render(s, cols, rows, d.path(), None).unwrap());
                let all = t.join("
");
                assert!(t[0].contains("◆ nook"), "{s:?} {cols}: {}", t[0]);
                assert!(all.contains(want), "{s:?} {cols}x{rows}: {want}
{all}");
                assert!(t[(rows - 1) as usize].contains(bar), "{s:?}: {}", t[(rows - 1) as usize]);
                // Drawn over the whole workspace: no tab bar, explorer or side panel.
                assert!(!all.contains("EXPLORER") && !all.contains("USAGE"), "{s:?}");
            }
        }
    }

    #[test]
    fn setup_snapshot_shows_the_github_step_of_the_design() {
        let _l = crate::ui::ASCII_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::glyphs::set_ascii(false);
        let d = project();
        let t = text(&render(Screen::Setup, 184, 45, d.path(), None).unwrap());
        let all = t.join("
");
        for want in [
            "Connect your GitHub accounts",
            "github.com/login/device",
            "F 3 K D - 8 2 Q A",
            "waiting for approval",
            "copy code",
            "reopen browser",
            "alice",
            r"D:\projects\",
            "step 3 of 6",
            "⣾ waiting for approval",
        ] {
            assert!(all.contains(want), "{want}
{all}");
        }
        assert!(!all.contains("MisbahKhan0009"), "generic names only");
    }

    #[test]
    fn narrow_widths_hide_panels() {
        let d = project();
        let all = text(&render(Screen::Workspace, 99, 30, d.path(), None).unwrap()).join("\n");
        assert!(!all.contains("EXPLORER") && !all.contains("USAGE"));
        let all = text(&render(Screen::Workspace, 149, 40, d.path(), None).unwrap()).join("\n");
        assert!(all.contains("EXPLORER") && !all.contains("USAGE"));
    }

    #[test]
    fn fixtures_fill_the_side_panel() {
        let d = project();
        let fx = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("nook-core").join("tests").join("fixtures");
        let all = text(&render(Screen::Workspace, 184, 45, d.path(), Some(&fx)).unwrap()).join("
");
        assert!(all.contains("opus 5.5") && all.contains("session 2m"), "{all}");
        assert!(all.contains("0 / 1.00M"), "{all}");
    }

    #[test]
    fn rejects_a_missing_dir() {
        assert!(render(Screen::Workspace, 120, 34, Path::new("no/such/dir/anywhere"), None).is_err());
    }
}
