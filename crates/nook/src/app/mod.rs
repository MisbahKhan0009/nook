//! The nook workspace: state, event loop and actions.
//!
//! One `mpsc` channel carries everything that can change the screen (input, PTY output,
//! the 2 s tick). The loop blocks on it, so an idle nook uses no CPU, and draws at most
//! every 33 ms.

mod chips;
pub mod headless;
mod keys;
mod layout;
mod mouse;
mod palette;
mod session;
mod side_model;
mod tabs;
mod terminal;
mod view;
mod workers;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use ratatui::layout::Rect;

use self::keys::{Action, ExplorerKey, Focus};
use self::layout::{Layout, MIN_EXPLORER, MIN_SIDE};
use self::palette::{Command, Outcome, Palette};
use self::session::{GIT_EVERY, ShellSpec};
use self::tabs::Tab;
use self::terminal::Term;
use crate::config::{self, Config};
use crate::explorer::{Explorer, open_in_editor};
use crate::input::{self, InputEvent, Key};
use crate::pty::PtyPane;
use crate::sysstats::Stats;
use crate::glyphs;
use crate::ingest::SessionState;
use crate::ui::gitinfo::GitInfo;
use crate::ui::mcp::McpServer;

/// Longest gap between two draws while events keep arriving.
const FRAME: Duration = Duration::from_millis(33);
/// How long a transient bottom-bar message stays.
const MESSAGE_FOR: Duration = Duration::from_secs(4);

pub enum AppEvent {
    Input(InputEvent),
    /// New PTY output. Coalesced: at most one is queued between draws.
    PtyOutput,
    Tick {
        n: u64,
        stats: Stats,
        /// `Some` only on ticks that re-read the branch (`Some(None)` = not a repo).
        branch: Option<Option<String>>,
    },
    ShellVersion(String),
    Session(Box<SessionState>),
    Git(Option<GitInfo>),
    Mcp(Vec<McpServer>),
}

pub struct App {
    root: PathBuf,
    project: String,
    claude_args: Vec<String>,
    shell: ShellSpec,
    /// `pwsh 7.4` once probed, else just the shell name.
    shell_label: String,
    tab: Tab,
    prev_tab: Tab,
    focus: Focus,
    show_explorer: bool,
    show_side: bool,
    explorer: Explorer,
    claude: Option<PtyPane>,
    claude_err: Option<String>,
    shell_pane: Option<PtyPane>,
    shell_err: Option<String>,
    palette: Option<Palette>,
    message: Option<(String, Instant)>,
    stats: Option<Stats>,
    git_branch: Option<String>,
    cfg: Config,
    live: workers::Live,
    layout: Layout,
    /// Tab hit boxes from the last draw.
    tab_hits: Vec<(Rect, usize)>,
    tx: Sender<AppEvent>,
    pending: Arc<AtomicBool>,
    /// Headless snapshots never spawn processes.
    headless: bool,
    quit: bool,
}

impl App {
    fn new(root: PathBuf, claude_args: Vec<String>, tx: Sender<AppEvent>, headless: bool) -> Self {
        let project = root.file_name().map_or_else(|| root.display().to_string(), |n| n.to_string_lossy().into_owned());
        let shell = session::detect_shell();
        App {
            project,
            claude_args,
            shell_label: shell.name.clone(),
            shell,
            tab: Tab::Claude,
            prev_tab: Tab::Claude,
            focus: Focus::Pane,
            show_explorer: true,
            show_side: true,
            explorer: Explorer::new(root.clone()),
            claude: None,
            claude_err: None,
            shell_pane: None,
            shell_err: None,
            palette: None,
            message: None,
            stats: None,
            git_branch: None,
            cfg: Config::default(),
            live: workers::Live::default(),
            layout: Layout::default(),
            tab_hits: Vec::new(),
            tx,
            pending: Arc::new(AtomicBool::new(false)),
            headless,
            quit: false,
            root,
        }
    }

    /// Show `msg` in the bottom bar for a few seconds.
    fn flash(&mut self, msg: impl Into<String>) {
        self.message = Some((msg.into(), Instant::now() + MESSAGE_FOR));
    }

    /// The PTY of the current tab, if it has one.
    fn pane_mut(&mut self) -> Option<&mut PtyPane> {
        match self.tab {
            Tab::Claude => self.claude.as_mut(),
            Tab::Shell => self.shell_pane.as_mut(),
            _ => None,
        }
    }

    fn pty_running(&mut self) -> bool {
        self.pane_mut().is_some_and(|p| p.exited().is_none())
    }

    /// A running PTY has the keyboard (the clash rule in `keys.rs` hinges on this).
    fn pty_focused(&mut self) -> bool {
        self.focus == Focus::Pane && self.tab.is_pty() && self.pty_running()
    }

    /// Recompute the layout for `area` and resize every PTY to the content area.
    fn relayout(&mut self, area: Rect) {
        self.layout = layout::compute(area.width, area.height, self.show_explorer, self.show_side);
        if self.layout.explorer.is_none() && self.focus == Focus::Explorer {
            self.focus = Focus::Pane;
        }
        let c = self.layout.content;
        for p in [self.claude.as_mut(), self.shell_pane.as_mut()].into_iter().flatten() {
            p.resize(c.width, c.height);
        }
    }

    fn spawn(&mut self, cmd: &[String], env: &[(String, String)]) -> std::result::Result<PtyPane, String> {
        let c = self.layout.content;
        session::spawn_pty(cmd, &self.root, c.width, c.height, env, &self.tx, &self.pending)
            .map_err(|e| format!("{e:#}"))
    }

    fn spawn_claude(&mut self) {
        if self.headless {
            return;
        }
        let mut cmd = vec!["claude".to_string()];
        cmd.extend(self.claude_args.iter().cloned());
        // Drop the old child first so it is killed before the new one starts.
        self.claude = None;
        // Each Claude start gets its own pane id, so its hooks write to a fresh session dir.
        let id = self.live.new_session(&self.tx);
        match self.spawn(&cmd, &[("NOOK_PANE_ID".to_string(), id)]) {
            Ok(p) => (self.claude, self.claude_err) = (Some(p), None),
            Err(e) => self.claude_err = Some(e),
        }
    }

    fn spawn_shell(&mut self) {
        if self.headless {
            return;
        }
        let cmd = self.shell.cmd.clone();
        self.shell_pane = None;
        match self.spawn(&cmd, &[]) {
            Ok(p) => (self.shell_pane, self.shell_err) = (Some(p), None),
            Err(e) => self.shell_err = Some(e),
        }
    }

    fn go_tab(&mut self, tab: Tab) {
        if tab != self.tab {
            self.prev_tab = self.tab;
        }
        self.tab = tab;
        self.focus = Focus::Pane;
        // The shell starts the first time it is opened.
        if tab == Tab::Shell && self.shell_pane.is_none() && self.shell_err.is_none() {
            self.spawn_shell();
        }
    }

    fn toggle_shell(&mut self) {
        if self.tab == Tab::Shell {
            let back = if self.prev_tab == Tab::Shell { Tab::Claude } else { self.prev_tab };
            self.go_tab(back);
        } else {
            self.go_tab(Tab::Shell);
        }
    }

    fn toggle_explorer(&mut self) {
        self.show_explorer = !self.show_explorer;
        if !self.show_explorer && self.focus == Focus::Explorer {
            self.focus = Focus::Pane;
        }
        if self.show_explorer && self.layout.width() < MIN_EXPLORER {
            self.flash(format!("explorer needs {MIN_EXPLORER} columns"));
        }
    }

    fn toggle_side(&mut self) {
        self.show_side = !self.show_side;
        if self.show_side && self.layout.width() < MIN_SIDE {
            self.flash(format!("side panel needs {MIN_SIDE} columns"));
        }
    }

    fn focus_explorer(&mut self) {
        self.show_explorer = true;
        if self.layout.width() < MIN_EXPLORER {
            self.flash(format!("explorer needs {MIN_EXPLORER} columns"));
        } else {
            self.focus = Focus::Explorer;
        }
    }

    fn restart_current(&mut self) {
        match self.tab {
            Tab::Claude => self.spawn_claude(),
            Tab::Shell => self.spawn_shell(),
            _ => {}
        }
    }

    fn open_file(&mut self, path: &Path) {
        if let Err(e) = open_in_editor(path) {
            self.flash(format!("{e:#}").lines().next().unwrap_or("could not open file").to_string());
        }
    }

    fn explorer_key(&mut self, k: ExplorerKey) {
        let page = usize::from(self.layout.explorer.map_or(10, |r| r.height.saturating_sub(3))).max(1);
        match k {
            ExplorerKey::Up => self.explorer.up(),
            ExplorerKey::Down => self.explorer.down(),
            ExplorerKey::PageUp => self.explorer.page_up(page),
            ExplorerKey::PageDown => self.explorer.page_down(page),
            ExplorerKey::Left => self.explorer.left(),
            ExplorerKey::Right => self.explorer.right(),
            ExplorerKey::Refresh => self.explorer.refresh(),
            ExplorerKey::Enter => {
                if let Some(path) = self.explorer.enter() {
                    self.open_file(&path);
                }
            }
        }
    }

    fn run_command(&mut self, cmd: Command) {
        match cmd {
            Command::Go(t) => self.go_tab(t),
            Command::ToggleExplorer => self.toggle_explorer(),
            Command::ToggleSide => self.toggle_side(),
            Command::FocusExplorer => self.focus_explorer(),
            Command::RefreshExplorer => self.explorer.refresh(),
            Command::RestartClaude => {
                self.go_tab(Tab::Claude);
                self.spawn_claude();
            }
            Command::Recent | Command::OpenFolder | Command::Clone => self.flash("launcher arrives in Phase 5"),
            Command::TimePerProject => self.flash("time per project arrives in Phase 5"),
            Command::Setup => self.flash("setup arrives in Phase 7"),
            Command::Quit => self.quit = true,
        }
    }

    /// The pane with the keyboard, jumped back to the live screen first.
    fn live_pane(&mut self) -> Option<&mut PtyPane> {
        let p = self.pane_mut()?;
        if p.scrolled() > 0 {
            p.scroll_lines(i32::MIN / 2);
        }
        Some(p)
    }

    fn run_action(&mut self, action: Action, ev: &InputEvent) {
        match action {
            Action::Ignore => {}
            Action::Palette => self.palette = Some(Palette::default()),
            Action::Quit => self.quit = true,
            Action::GoTab(t) => self.go_tab(t),
            Action::ToggleShell => self.toggle_shell(),
            Action::ToggleSide => self.toggle_side(),
            Action::ToggleExplorer => self.toggle_explorer(),
            Action::Recent => self.run_command(Command::Recent),
            Action::OpenFolder => self.run_command(Command::OpenFolder),
            Action::Clone => self.run_command(Command::Clone),
            Action::FocusPane => self.focus = Focus::Pane,
            Action::Restart => self.restart_current(),
            Action::Explorer(k) => self.explorer_key(k),
            Action::Mouse => {
                if let InputEvent::Mouse { ev, .. } = ev {
                    self.on_mouse(*ev);
                }
            }
            Action::ToPty => {
                if let (InputEvent::Key { raw, .. } | InputEvent::Other(raw), Some(p)) = (ev, self.live_pane()) {
                    p.write(raw);
                }
            }
            Action::PtyPaste => {
                if let (InputEvent::Paste { text, raw }, Some(p)) = (ev, self.live_pane()) {
                    if p.bracketed_paste() {
                        p.write(raw);
                    } else {
                        p.write(text.replace("\r\n", "\r").replace('\n', "\r").as_bytes());
                    }
                }
            }
            Action::PtyPage(up) => {
                if let (InputEvent::Key { raw, .. }, Some(p)) = (ev, self.pane_mut()) {
                    p.page(up, raw);
                }
            }
        }
    }

    /// While the palette is open it takes every key; Ctrl+P closes it and Ctrl+Q quits.
    fn palette_input(&mut self, ev: &InputEvent) {
        let Some(p) = self.palette.as_mut() else { return };
        match ev {
            InputEvent::Key { key, mods, .. } => {
                if mods.ctrl && !mods.alt {
                    match key {
                        Key::Char('p' | 'P') => self.palette = None,
                        Key::Char('q' | 'Q') => self.quit = true,
                        _ => {}
                    }
                    return;
                }
                match p.key(*key, *mods) {
                    Outcome::None => {}
                    Outcome::Close => self.palette = None,
                    Outcome::Run(cmd) => {
                        self.palette = None;
                        self.run_command(cmd);
                    }
                }
            }
            InputEvent::Paste { text, .. } => p.paste(text),
            _ => {}
        }
    }

    fn on_input(&mut self, ev: InputEvent) {
        if let InputEvent::Resize { cols, rows } = ev {
            self.relayout(Rect::new(0, 0, cols, rows));
        } else if self.palette.is_some() {
            self.palette_input(&ev);
        } else {
            let running = self.pty_running();
            let action = keys::route(&ev, self.focus, self.tab, running);
            self.run_action(action, &ev);
        }
    }

    fn on_event(&mut self, ev: AppEvent) {
        match ev {
            AppEvent::Input(i) => self.on_input(i),
            AppEvent::PtyOutput => self.pending.store(false, Ordering::Release),
            AppEvent::Tick { n, stats, branch } => {
                self.stats = Some(stats);
                if let Some(b) = branch {
                    self.git_branch = b;
                }
                if n > 0 && n % GIT_EVERY == 0 {
                    self.explorer.refresh_git();
                }
            }
            AppEvent::ShellVersion(label) => self.shell_label = label,
            AppEvent::Session(st) => self.live.on_session(*st),
            AppEvent::Git(g) => self.live.git = g,
            AppEvent::Mcp(m) => self.live.mcp = Some(m),
        }
    }

    fn draw(&mut self, term: &mut Term) -> Result<()> {
        term.draw(|f| {
            if let Some(pos) = view::draw(self, f.buffer_mut()) {
                f.set_cursor_position(pos);
            }
        })?;
        Ok(())
    }

    fn event_loop(&mut self, term: &mut Term, rx: &Receiver<AppEvent>) -> Result<()> {
        let mut dirty = true;
        let mut last_draw: Option<Instant> = None;
        while !self.quit {
            let now = Instant::now();
            // Dirty: wake when the next draw is due. Clean: sleep until the message expires.
            let wait = if dirty {
                Some(last_draw.map_or(Duration::ZERO, |t| (t + FRAME).saturating_duration_since(now)))
            } else {
                self.message.as_ref().map(|(_, t)| t.saturating_duration_since(now))
            };
            let first = match wait {
                Some(d) => match rx.recv_timeout(d) {
                    Ok(e) => Some(e),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => break,
                },
                None => match rx.recv() {
                    Ok(e) => Some(e),
                    Err(_) => break,
                },
            };
            if let Some(e) = first {
                self.on_event(e);
                while let Ok(e) = rx.try_recv() {
                    self.on_event(e);
                    if self.quit {
                        break;
                    }
                }
                dirty = true;
            }
            if self.message.as_ref().is_some_and(|(_, t)| Instant::now() >= *t) {
                self.message = None;
                dirty = true;
            }
            if self.quit {
                break;
            }
            if dirty && last_draw.is_none_or(|t| t.elapsed() >= FRAME) {
                self.draw(term)?;
                dirty = false;
                last_draw = Some(Instant::now());
            }
        }
        Ok(())
    }
}

/// `nook [PATH] [-- CLAUDE_ARGS...]`: run the workspace until the user quits.
pub fn run(path: PathBuf, claude_args: Vec<String>) -> Result<()> {
    let root = std::path::absolute(&path)?;
    if !root.is_dir() {
        bail!("{} is not a directory", path.display());
    }
    let (cfg, cfg_err): (Config, Option<String>) = config::load();
    glyphs::set_ascii(cfg.ascii_fallback);

    let (tx, rx) = mpsc::channel();
    terminal::install_panic_hook();
    let (mut term, _guard) = terminal::enter()?;
    let mut app = App::new(root.clone(), claude_args, tx.clone(), false);
    if let Some(e) = cfg_err {
        app.flash(format!("config: {}", e.lines().next().unwrap_or("could not read config")));
    }
    let size = term.size()?;
    app.relayout(Rect::new(0, 0, size.width, size.height));
    app.git_branch = session::git_branch(&root);
    app.cfg = cfg;
    app.live.start(&tx, &root);
    app.spawn_claude();

    let input_tx = tx.clone();
    let _input = input::start(move |ev| {
        let _ = input_tx.send(AppEvent::Input(ev));
    })?;
    session::start_ticker(tx.clone(), root);
    session::probe_shell_version(app.shell.clone(), tx);
    // `_input` drops before `_guard`, so input modes go off before the screen is restored.
    app.event_loop(&mut term, &rx)
}
