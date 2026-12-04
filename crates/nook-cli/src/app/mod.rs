//! The nook workspace: state, event loop and actions.
//!
//! One `mpsc` channel carries everything that can change the screen (input, PTY output,
//! the 2 s tick). The loop blocks on it, so an idle nook uses no CPU, and draws at most
//! every 33 ms.

mod agents_keys;
mod agents_model;
mod bg_keys;
mod bg_model;
mod bg_worker;
mod chips;
pub(crate) mod clip;
mod dispatch;
mod fun_keys;
mod fun_model;
mod fun_store;
mod fun_view;
pub mod headless;
mod keys;
mod layout;
mod mouse;
mod notify_glue;
mod overlay;
mod palette;
mod review_keys;
mod review_model;
mod review_worker;
mod session;
mod side_model;
mod tab_views;
mod tabs;
pub mod terminal;
mod track;
mod view;
mod workers;

#[cfg(test)]
mod tab_tests;
#[cfg(test)]
mod review_tests;
#[cfg(test)]
mod fun_tests;
#[cfg(test)]
mod fun_files_tests;

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use ratatui::layout::Rect;

use self::agents_model::AgentsUi;
use self::bg_model::BgUi;
use self::keys::{ExplorerKey, Focus};
use self::layout::{Layout, MIN_EXPLORER, MIN_SIDE};
use self::palette::Palette;
use self::session::ShellSpec;
use self::tabs::Tab;
use self::terminal::Term;
use crate::config::{self, Config};
use crate::explorer::{Explorer, open_in_editor};
use crate::bg::store::{BgProc, LogEntry};
use crate::input::{self, InputEvent};
use crate::pty::PtyPane;
use crate::review::diff::FileDiff;
use crate::sysstats::Stats;
use crate::glyphs;
use crate::ingest::SessionState;
use crate::ui::gitinfo::GitInfo;
use crate::ui::mcp::McpServer;

/// Longest gap between two draws while events keep arriving.
const FRAME: Duration = Duration::from_millis(33);
/// How long a transient bottom-bar message stays.
const MESSAGE_FOR: Duration = Duration::from_secs(4);
/// Sweep animation step: 4 fps.
const ANIM_STEP: Duration = Duration::from_millis(250);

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
    /// This pane's background processes changed.
    Bg(Vec<BgProc>),
    /// New output of one process (`reset`: it replaces what was kept).
    BgLog { id: String, reset: bool, entries: Vec<LogEntry> },
    /// The diff since the last commit (or git's error text).
    Review(Result<Vec<FileDiff>, String>),
    /// A revert, commit or push finished.
    ReviewDone(review_worker::ReviewDone),
    /// A worker of the launcher, repos or time overlay reported.
    Screen(crate::screens::ScreenEvent),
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
    /// The background-process overlay (Alt+`) is open.
    peek: bool,
    agents_ui: AgentsUi,
    agents_sel: usize,
    bg_ui: BgUi,
    review: review_model::ReviewUi,
    /// The Fun tab: nothing exists until the tab is first opened.
    fun: Option<fun_model::FunUi>,
    /// Games folder override (tests); `None` is `~/.nook/games`.
    fun_dir: Option<PathBuf>,
    notify: notify_glue::NotifyUi,
    /// The launcher, folder browser, repos or time screen, drawn over everything.
    overlay: Option<crate::screens::Host>,
    /// Time tracking for this workspace (off until `run` switches it on).
    track: track::Track,
    /// Sweep animation frame (4 fps while the Agents tab is visible and an agent runs).
    anim_frame: u8,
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
            peek: false,
            agents_ui: AgentsUi::default(),
            agents_sel: 0,
            bg_ui: BgUi::default(),
            review: review_model::ReviewUi::default(),
            fun: None,
            fun_dir: None,
            notify: notify_glue::NotifyUi::default(),
            overlay: None,
            track: track::Track::off(),
            anim_frame: 0,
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
        let panels = !self.tab.full_screen();
        self.layout = layout::compute(area.width, area.height, self.show_explorer && panels, self.show_side && panels);
        if self.layout.explorer.is_none() && self.focus == Focus::Explorer {
            self.focus = Focus::Pane;
        }
        // Full-screen tabs use another layout: keep the PTYs at their own size meanwhile.
        if !self.tab.is_pty() {
            return;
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
        self.notify.reset_baseline();
        self.track.reset_baseline();
        let mut env = vec![("NOOK_PANE_ID".to_string(), id)];
        if self.cfg.bg_wrapper {
            env.push(("NOOK_BG_WRAP".to_string(), "1".to_string()));
        }
        match self.spawn(&cmd, &env) {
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
        let from = self.tab;
        if tab != from {
            self.prev_tab = from;
            if from == Tab::Fun {
                self.fun_leave();
            }
        }
        self.tab = tab;
        self.focus = Focus::Pane;
        self.peek = false;
        // The shell starts the first time it is opened.
        if tab == Tab::Shell && self.shell_pane.is_none() && self.shell_err.is_none() {
            self.spawn_shell();
        }
        if tab == Tab::Review {
            self.start_review_load();
        }
        if tab == Tab::Fun && from != Tab::Fun {
            self.fun_open();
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
        // When the sweep animation steps next; `None` unless the Agents tab shows a running agent.
        let mut next_anim: Option<Instant> = None;
        while !self.quit {
            let now = Instant::now();
            next_anim = match (self.animating(), next_anim) {
                (false, _) => None,
                (true, None) => Some(now + ANIM_STEP),
                (true, t) => t,
            };
            // Dirty: wake when the next draw is due. Clean: sleep until a message or toast expires
            // or a reload is due.
            let mut wait = if dirty {
                Some(last_draw.map_or(Duration::ZERO, |t| (t + FRAME).saturating_duration_since(now)))
            } else {
                self.next_timer().map(|t| t.saturating_duration_since(now))
            };
            if let Some(t) = next_anim {
                let d = t.saturating_duration_since(now);
                wait = Some(wait.map_or(d, |w| w.min(d)));
            }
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
            if next_anim.is_some_and(|t| Instant::now() >= t) {
                self.anim_frame = self.anim_frame.wrapping_add(1);
                next_anim = Some(Instant::now() + ANIM_STEP);
                dirty = true;
            }
            if self.on_timers(Instant::now()) {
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
    crate::recent::touch(&crate::paths::recent_file(), &root);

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
    app.notify.enabled = cfg.notify;
    app.track = track::Track::new(
        &app.project,
        &root.display().to_string(),
        i64::from(cfg.idle_minutes) * 60,
        crate::paths::time_file(),
    );
    app.cfg = cfg;
    app.live.start(&tx, &root);
    app.spawn_claude();
    // Loaded at start so the review badge is right before the tab is ever opened.
    app.start_review_load();

    let input_tx = tx.clone();
    let _input = input::start(move |ev| {
        let _ = input_tx.send(AppEvent::Input(ev));
    })?;
    session::start_ticker(tx.clone(), root);
    session::probe_shell_version(app.shell.clone(), tx);
    // `_input` drops before `_guard`, so input modes go off before the screen is restored.
    let res = app.event_loop(&mut term, &rx);
    app.fun_leave();
    app.track.flush(chrono::Utc::now().timestamp());
    res
}
