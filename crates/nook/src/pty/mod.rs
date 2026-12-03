//! A program running in a pseudo terminal, drawn as a ratatui widget.
//!
//! `PtyPane` owns the PTY, the child process and a `vt100` parser. A reader thread feeds
//! output into the parser, answers terminal queries (ConPTY waits for a cursor reply
//! before it passes anything through, see `queries`) and calls `on_output` so the UI
//! knows to redraw. Generalised from the Phase 0 spike in `spike/pty.rs`.
#![allow(dead_code)]

mod encode;
mod queries;

use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::Widget;
use tui_term::widget::{Cursor, PseudoTerminal};
use vt100::{MouseProtocolEncoding, MouseProtocolMode};

pub const SCROLLBACK: usize = 5_000;

/// Lines per wheel notch on the main screen.
const WHEEL_LINES: i32 = 3;

/// Mouse events a pane can forward. Buttons: 0 left, 1 middle, 2 right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PtyMouse {
    Press(u8),
    Release(u8),
    Drag(u8),
    Move,
    WheelUp,
    WheelDown,
}

/// Collects the window title (OSC 0/2) while the parser runs.
#[derive(Default)]
struct TitleCb {
    title: String,
}

impl vt100::Callbacks for TitleCb {
    fn set_window_title(&mut self, _: &mut vt100::Screen, title: &[u8]) {
        self.title = String::from_utf8_lossy(title).into_owned();
    }
}

type Parser = Arc<Mutex<vt100::Parser<TitleCb>>>;
type Writer = Arc<Mutex<Box<dyn Write + Send>>>;

/// A poisoned lock only means a thread panicked mid-draw; the screen is still usable.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

const NO_EXIT: i64 = -1;

pub struct PtyPane {
    parser: Parser,
    writer: Writer,
    master: Box<dyn MasterPty + Send>,
    child: Arc<Mutex<Box<dyn Child + Send + Sync>>>,
    ended: Arc<AtomicBool>,
    /// Exit code, or `NO_EXIT` while the child runs.
    exit: Arc<AtomicI64>,
    size: (u16, u16),
}

impl PtyPane {
    /// Spawn `cmd` (program + args) in a new PTY of `cols`x`rows`. Sets TERM and COLORTERM
    /// plus `env`. On Windows, if the direct spawn fails, retries as `cmd /c <cmd...>`
    /// (npm installs `claude` as `claude.cmd`). `on_output` runs on the reader thread
    /// after every processed chunk and once more when output ends (also from a watcher
    /// thread on Windows, where EOF only comes when the pane is dropped).
    pub fn spawn(
        cmd: &[String],
        cwd: &Path,
        cols: u16,
        rows: u16,
        env: &[(String, String)],
        on_output: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self> {
        anyhow::ensure!(!cmd.is_empty(), "empty command");
        let (cols, rows) = (cols.max(1), rows.max(1));
        let pair = native_pty_system()
            .openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })
            .context("opening a pseudo terminal")?;

        let build = |args: &[String]| {
            let mut c = CommandBuilder::new(&args[0]);
            c.args(&args[1..]);
            c.cwd(cwd);
            c.env("TERM", "xterm-256color");
            c.env("COLORTERM", "truecolor");
            for (k, v) in env {
                c.env(k, v);
            }
            c
        };
        let child = match pair.slave.spawn_command(build(cmd)) {
            Ok(c) => c,
            Err(first) if cfg!(windows) => {
                let mut wrapped = vec!["cmd".to_string(), "/c".to_string()];
                wrapped.extend_from_slice(cmd);
                pair.slave
                    .spawn_command(build(&wrapped))
                    .with_context(|| format!("could not start {cmd:?} (direct attempt: {first})"))?
            }
            Err(e) => return Err(e).with_context(|| format!("could not start {cmd:?}")),
        };
        drop(pair.slave);

        let parser: Parser =
            Arc::new(Mutex::new(vt100::Parser::new_with_callbacks(rows, cols, SCROLLBACK, TitleCb::default())));
        let writer: Writer = Arc::new(Mutex::new(pair.master.take_writer().context("opening PTY writer")?));
        let ended = Arc::new(AtomicBool::new(false));
        let exit = Arc::new(AtomicI64::new(NO_EXIT));
        let child = Arc::new(Mutex::new(child));
        let on_output: Arc<dyn Fn() + Send + Sync> = Arc::new(on_output);

        let mut reader = pair.master.try_clone_reader().context("opening PTY reader")?;
        {
            let (parser, writer, ended, on_output) = (parser.clone(), writer.clone(), ended.clone(), on_output.clone());
            thread::spawn(move || {
                let mut scanner = queries::Scanner::new();
                let mut buf = [0u8; 16 * 1024];
                loop {
                    let n = match reader.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => n,
                    };
                    let cursor = {
                        let mut p = lock(&parser);
                        p.process(&buf[..n]);
                        p.screen().cursor_position()
                    };
                    // Parser lock is released: replying and redrawing must not hold it.
                    for q in scanner.scan(&buf[..n]) {
                        write_all(&writer, &queries::reply(q, cursor));
                    }
                    on_output();
                }
                ended.store(true, Ordering::Release);
                on_output();
            });
        }
        // ConPTY keeps the output pipe open until the pseudo console is closed, so on Windows
        // the reader never sees EOF after the child exits. This watcher notices the exit,
        // gives trailing output a moment to arrive, then reports "ended" the same way.
        {
            let (child, ended, exit) = (child.clone(), ended.clone(), exit.clone());
            thread::spawn(move || {
                while !ended.load(Ordering::Acquire) {
                    thread::sleep(Duration::from_millis(100));
                    let status = lock(&child).try_wait();
                    if let Ok(Some(status)) = status {
                        exit.store(i64::from(status.exit_code()), Ordering::Release);
                        thread::sleep(Duration::from_millis(300));
                        if !ended.swap(true, Ordering::AcqRel) {
                            on_output();
                        }
                        break;
                    }
                }
            });
        }

        Ok(Self { parser, writer, master: pair.master, child, ended, exit, size: (cols, rows) })
    }

    /// Send bytes to the child. Errors after exit are ignored.
    pub fn write(&self, bytes: &[u8]) {
        write_all(&self.writer, bytes);
    }

    /// Resize the PTY and the parser. No-op if unchanged; resets scroll.
    pub fn resize(&mut self, cols: u16, rows: u16) {
        let (cols, rows) = (cols.max(1), rows.max(1));
        if (cols, rows) == self.size {
            return;
        }
        let _ = self.master.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
        let mut p = lock(&self.parser);
        p.screen_mut().set_scrollback(0);
        p.screen_mut().set_size(rows, cols);
        self.size = (cols, rows);
    }

    /// `(cols, rows)`.
    pub fn size(&self) -> (u16, u16) {
        self.size
    }

    /// Draw the screen into `area`. The widget's own cursor is hidden: the app places the
    /// real one using [`cursor`](Self::cursor).
    pub fn render(&self, area: Rect, buf: &mut Buffer) {
        let p = lock(&self.parser);
        PseudoTerminal::new(p.screen()).cursor(Cursor::default().visibility(false)).render(area, buf);
    }

    /// Text of every visible row (as drawn, scrollback included), for matching on screen.
    pub fn screen_rows(&self) -> Vec<String> {
        let p = lock(&self.parser);
        let s = p.screen();
        let (_, cols) = s.size();
        s.rows(0, cols).collect()
    }

    /// Absolute cursor position inside `area`, when the program shows its cursor and we
    /// are not scrolled back.
    pub fn cursor(&self, area: Rect) -> Option<(u16, u16)> {
        let p = lock(&self.parser);
        let s = p.screen();
        if s.hide_cursor() || s.scrollback() != 0 {
            return None;
        }
        let (row, col) = s.cursor_position();
        (col < area.width && row < area.height).then(|| (area.x + col, area.y + row))
    }

    /// `Some(exit code)` once the child has ended.
    pub fn exited(&mut self) -> Option<u32> {
        if self.exit.load(Ordering::Acquire) == NO_EXIT {
            if let Ok(Some(status)) = lock(&self.child).try_wait() {
                self.exit.store(i64::from(status.exit_code()), Ordering::Release);
            }
        }
        u32::try_from(self.exit.load(Ordering::Acquire)).ok()
    }

    /// The reader hit EOF, or (Windows) the child exited and trailing output had time to land.
    pub fn output_ended(&self) -> bool {
        self.ended.load(Ordering::Acquire)
    }

    /// OSC 0/2 window title, or "".
    pub fn title(&self) -> String {
        lock(&self.parser).callbacks().title.clone()
    }

    pub fn alternate_screen(&self) -> bool {
        lock(&self.parser).screen().alternate_screen()
    }

    /// The program enabled a mouse protocol mode.
    pub fn wants_mouse(&self) -> bool {
        lock(&self.parser).screen().mouse_protocol_mode() != MouseProtocolMode::None
    }

    /// The program enabled bracketed paste (DECSET 2004).
    pub fn bracketed_paste(&self) -> bool {
        lock(&self.parser).screen().bracketed_paste()
    }

    /// Forward a mouse event (`col`,`row` 0-based, relative to the pane) if the program
    /// wants it, in the program's encoding (SGR, else X10). Events the enabled mode
    /// doesn't cover (drag without button-motion mode, release in X10 mode...) are not
    /// sent. Returns whether bytes were written.
    pub fn send_mouse(&self, kind: PtyMouse, col: u16, row: u16, shift: bool, alt: bool, ctrl: bool) -> bool {
        let (mode, enc) = {
            let p = lock(&self.parser);
            (p.screen().mouse_protocol_mode(), p.screen().mouse_protocol_encoding())
        };
        if !mode_covers(mode, kind) {
            return false;
        }
        let sgr = enc == MouseProtocolEncoding::Sgr;
        match encode::encode_mouse(kind, col, row, shift, alt, ctrl, sgr) {
            Some(bytes) => {
                self.write(&bytes);
                true
            }
            None => false,
        }
    }

    /// Wheel over the pane. Alternate screen with mouse: one wheel event. Alternate screen
    /// without mouse: three arrow keys. Main screen: scroll the history by 3 lines.
    pub fn wheel(&mut self, up: bool, col: u16, row: u16) {
        let (alt, mouse) = (self.alternate_screen(), self.wants_mouse());
        if alt && mouse {
            let kind = if up { PtyMouse::WheelUp } else { PtyMouse::WheelDown };
            self.send_mouse(kind, col, row, false, false, false);
        } else if alt {
            let key: &[u8] = if up { b"\x1b[A" } else { b"\x1b[B" };
            for _ in 0..3 {
                self.write(key);
            }
        } else {
            self.scroll_lines(if up { WHEEL_LINES } else { -WHEEL_LINES });
        }
    }

    /// Shift+PgUp/PgDn. Alternate screen: `raw` goes to the program unchanged (it has no
    /// history of ours). Main screen: scroll by a page minus one line.
    pub fn page(&mut self, up: bool, raw: &[u8]) {
        if self.alternate_screen() {
            self.write(raw);
        } else {
            let step = i32::from(self.size.1.saturating_sub(1).max(1));
            self.scroll_lines(if up { step } else { -step });
        }
    }

    /// Positive scrolls back into history. Clamped to what exists.
    pub fn scroll_lines(&mut self, delta: i32) {
        let mut p = lock(&self.parser);
        let now = i64::try_from(p.screen().scrollback()).unwrap_or(0);
        let next = (now + i64::from(delta)).clamp(0, SCROLLBACK as i64);
        p.screen_mut().set_scrollback(next as usize);
    }

    /// Lines scrolled back; 0 is live.
    pub fn scrolled(&self) -> usize {
        lock(&self.parser).screen().scrollback()
    }

    pub fn kill(&mut self) {
        let _ = lock(&self.child).kill();
    }

    /// Visible text, for tests.
    #[cfg(test)]
    fn contents(&self) -> String {
        lock(&self.parser).screen().contents()
    }
}

impl Drop for PtyPane {
    fn drop(&mut self) {
        self.kill();
    }
}

fn write_all(writer: &Writer, bytes: &[u8]) {
    let mut w = lock(writer);
    let _ = w.write_all(bytes);
    let _ = w.flush();
}

/// Whether the program's enabled mode asks for this kind of event.
fn mode_covers(mode: MouseProtocolMode, kind: PtyMouse) -> bool {
    match mode {
        MouseProtocolMode::None => false,
        // X10 mode reports presses only (wheel counts as a press of buttons 4/5).
        MouseProtocolMode::Press => matches!(kind, PtyMouse::Press(_) | PtyMouse::WheelUp | PtyMouse::WheelDown),
        MouseProtocolMode::PressRelease => !matches!(kind, PtyMouse::Drag(_) | PtyMouse::Move),
        MouseProtocolMode::ButtonMotion => !matches!(kind, PtyMouse::Move),
        MouseProtocolMode::AnyMotion => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::time::{Duration, Instant};

    fn wait(mut cond: impl FnMut() -> bool, secs: u64) -> bool {
        let end = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < end {
            if cond() {
                return true;
            }
            thread::sleep(Duration::from_millis(20));
        }
        cond()
    }

    #[test]
    fn spawn_echo_hello() {
        let cmd: Vec<String> = if cfg!(windows) {
            vec!["cmd".into(), "/c".into(), "echo hello".into()]
        } else {
            vec!["sh".into(), "-c".into(), "echo hello".into()]
        };
        let calls = Arc::new(AtomicUsize::new(0));
        let c2 = calls.clone();
        let cwd = std::env::current_dir().unwrap();
        let mut pane = PtyPane::spawn(&cmd, &cwd, 40, 5, &[], move || {
            c2.fetch_add(1, Ordering::SeqCst);
        })
        .expect("spawn");
        assert_eq!(pane.size(), (40, 5));
        assert!(wait(|| pane.output_ended(), 5), "no EOF in 5 s; screen: {:?}", pane.contents());
        assert!(pane.contents().contains("hello"), "screen: {:?}", pane.contents());
        assert!(wait(|| pane.exited().is_some(), 5));
        assert_eq!(pane.exited(), Some(0));
        assert!(calls.load(Ordering::SeqCst) >= 2, "on_output should run per chunk and at EOF");
    }

    /// Feed a box drawn the way Claude Code drew it (Bengali + emoji, plain text on row 1).
    /// Returns the columns of the top-right corner and of the closing bar on row 1.
    fn box_columns() -> (u16, u16) {
        let mut parser = vt100::Parser::new(5, 80, 0);
        let text = "আমি বাংলায় কথা বলি 🙂👍🏽🇧🇩";
        let mut feed = String::new();
        feed.push_str("\x1b[1;3H┌");
        feed.push_str(&"─".repeat(28));
        feed.push_str("┐\x1b[2;3H│ ");
        feed.push_str(text);
        feed.push_str(" │\x1b[3;3H└");
        feed.push_str(&"─".repeat(28));
        feed.push('┘');
        parser.process(feed.as_bytes());
        let screen = parser.screen();
        let find = |row: u16, glyph: &str, last: bool| {
            let cols = (0..80).filter(|c| screen.cell(row, *c).is_some_and(|cell| cell.contents() == glyph));
            if last { cols.last() } else { cols.min() }.unwrap_or_else(|| panic!("{glyph} not on row {row}"))
        };
        (find(0, "┐", true), find(1, "│", true))
    }

    #[test]
    #[ignore = "vt100 per-codepoint width, see docs/phase0-findings.md"]
    fn unicode_box_aligns() {
        let (corner, bar) = box_columns();
        assert_eq!(bar, corner, "closing │ should sit under ┐");
    }

    /// Pins today's vt100 0.16 behaviour so an upgrade that changes it is noticed.
    #[test]
    fn unicode_box_misaligned_today() {
        let (corner, bar) = box_columns();
        assert_eq!(corner, 31);
        assert_eq!(bar, 29, "vt100 width handling changed: revisit docs/phase0-findings.md");
    }

    #[test]
    fn mouse_mode_filter() {
        use MouseProtocolMode as M;
        assert!(!mode_covers(M::None, PtyMouse::Press(0)));
        assert!(mode_covers(M::Press, PtyMouse::WheelUp));
        assert!(!mode_covers(M::Press, PtyMouse::Release(0)));
        assert!(mode_covers(M::PressRelease, PtyMouse::Release(0)));
        assert!(!mode_covers(M::PressRelease, PtyMouse::Drag(0)));
        assert!(mode_covers(M::ButtonMotion, PtyMouse::Drag(0)));
        assert!(!mode_covers(M::ButtonMotion, PtyMouse::Move));
        assert!(mode_covers(M::AnyMotion, PtyMouse::Move));
    }
}
