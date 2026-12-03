//! Embedded terminal spike: run `claude` (or any command) inside a PTY pane.
//!
//! Proves the core of nook works on this machine: ConPTY spawn, vt100 parsing,
//! drawing with tui-term, key/paste forwarding and resize. The header shows
//! nook's own memory and the last frame time. Ctrl+Q quits.

use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use crossterm::event::{
    self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers,
};
use crossterm::execute;
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen};
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Terminal;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use tui_term::widget::PseudoTerminal;

const BG_BAR: Color = Color::Rgb(0x14, 0x18, 0x1f);
const ACCENT: Color = Color::Rgb(0x7a, 0xb8, 0x6b);
const MUTED: Color = Color::Rgb(0x85, 0x8d, 0x9a);
const TEXT: Color = Color::Rgb(0xd3, 0xd8, 0xdf);

const SCROLLBACK: usize = 5_000;

pub fn run(cmd: Vec<String>) -> Result<()> {
    let cmd = if cmd.is_empty() { vec!["claude".to_string()] } else { cmd };

    let (cols, rows) = crossterm::terminal::size().context("not running in a terminal")?;
    let pane_rows = rows.saturating_sub(1).max(1);

    let pty_system = native_pty_system();
    let pair = pty_system
        .openpty(PtySize { rows: pane_rows, cols, pixel_width: 0, pixel_height: 0 })
        .context("opening a pseudo terminal")?;

    let mut child = spawn(&*pair.slave, &cmd)?;
    drop(pair.slave);

    let parser = Arc::new(Mutex::new(vt100::Parser::new(pane_rows, cols, SCROLLBACK)));
    let dirty = Arc::new(AtomicBool::new(true));
    let exited = Arc::new(AtomicBool::new(false));

    let writer = Arc::new(Mutex::new(pair.master.take_writer()?));

    // Reader thread: PTY output -> parser.
    {
        let mut reader = pair.master.try_clone_reader()?;
        let parser = parser.clone();
        let dirty = dirty.clone();
        let exited = exited.clone();
        let writer = writer.clone();
        thread::spawn(move || {
            let mut buf = [0u8; 16 * 1024];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let mut cursor = None;
                        if let Ok(mut p) = parser.lock() {
                            p.process(&buf[..n]);
                            cursor = Some(p.screen().cursor_position());
                        }
                        // ConPTY (and some programs) ask "where is the cursor?" with
                        // CSI 6n and wait for the reply; without it nothing is drawn.
                        if let Some((row, col)) = cursor
                            && buf[..n].windows(4).any(|w| w == b"\x1b[6n")
                            && let Ok(mut w) = writer.lock()
                        {
                            let _ = write!(w, "\x1b[{};{}R", row + 1, col + 1);
                            let _ = w.flush();
                        }
                        dirty.store(true, Ordering::Release);
                    }
                }
            }
            exited.store(true, Ordering::Release);
            dirty.store(true, Ordering::Release);
        });
    }
    let send = |bytes: &[&[u8]]| {
        if let Ok(mut w) = writer.lock() {
            for b in bytes {
                let _ = w.write_all(b);
            }
            let _ = w.flush();
        }
    };

    enable_raw_mode()?;
    let mut stdout = std::io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableBracketedPaste)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(stdout))?;

    let result = (|| -> Result<()> {
        let mut sys = System::new().context("reading system info")?;
        let pid = Pid::from_u32(std::process::id());
        let mut mem_mb = 0.0f64;
        let mut last_mem = Instant::now() - Duration::from_secs(10);
        let mut frame_ms = 0.0f64;
        let mut scroll: usize = 0;

        loop {
            if last_mem.elapsed() >= Duration::from_secs(2) {
                sys.refresh_processes_specifics(
                    ProcessesToUpdate::Some(&[pid]),
                    true,
                    ProcessRefreshKind::nothing().with_memory(),
                );
                if let Some(p) = sys.process(pid) {
                    mem_mb = p.memory() as f64 / (1024.0 * 1024.0);
                }
                last_mem = Instant::now();
                dirty.store(true, Ordering::Release);
            }

            if dirty.swap(false, Ordering::AcqRel) {
                let start = Instant::now();
                let done = exited.load(Ordering::Acquire);
                let mut p = parser.lock().expect("parser lock");
                p.screen_mut().set_scrollback(scroll);
                terminal.draw(|f| {
                    let [head, body] = Layout::vertical([Constraint::Length(1), Constraint::Min(1)]).areas(f.area());
                    let status = if done { "  process exited · Ctrl+Q to quit" } else { "" };
                    let scrolled = if scroll > 0 { format!("  scrolled {scroll}") } else { String::new() };
                    let header = Line::from(vec![
                        Span::styled(" ◆ nook", Style::new().fg(ACCENT)),
                        Span::styled(" spike · pty", Style::new().fg(MUTED)),
                        Span::styled(format!("  ram {mem_mb:.1} MB"), Style::new().fg(TEXT)),
                        Span::styled(format!("  frame {frame_ms:.1} ms"), Style::new().fg(MUTED)),
                        Span::styled(scrolled, Style::new().fg(MUTED)),
                        Span::styled(status, Style::new().fg(MUTED)),
                        Span::styled("  Ctrl+Q quit · Shift+PgUp/PgDn scroll", Style::new().fg(MUTED)),
                    ]);
                    f.render_widget(Paragraph::new(header).style(Style::new().bg(BG_BAR)), head);
                    f.render_widget(PseudoTerminal::new(p.screen()), body);
                })?;
                drop(p);
                frame_ms = start.elapsed().as_secs_f64() * 1000.0;
            }

            if !event::poll(Duration::from_millis(30))? {
                continue;
            }
            match event::read()? {
                Event::Key(k) if k.kind != KeyEventKind::Release => {
                    if k.code == KeyCode::Char('q') && k.modifiers.contains(KeyModifiers::CONTROL) {
                        break;
                    }
                    if k.modifiers.contains(KeyModifiers::SHIFT) && matches!(k.code, KeyCode::PageUp | KeyCode::PageDown) {
                        let step = (pane_rows as usize).max(1);
                        scroll = if k.code == KeyCode::PageUp { scroll + step } else { scroll.saturating_sub(step) };
                        scroll = scroll.min(SCROLLBACK);
                        dirty.store(true, Ordering::Release);
                        continue;
                    }
                    if scroll != 0 {
                        scroll = 0;
                        dirty.store(true, Ordering::Release);
                    }
                    if let Some(bytes) = key_bytes(&k) {
                        send(&[&bytes]);
                    }
                }
                Event::Paste(s) => {
                    send(&[b"\x1b[200~", s.as_bytes(), b"\x1b[201~"]);
                }
                Event::Resize(c, r) => {
                    let pr = r.saturating_sub(1).max(1);
                    let _ = pair.master.resize(PtySize { rows: pr, cols: c, pixel_width: 0, pixel_height: 0 });
                    if let Ok(mut p) = parser.lock() {
                        p.screen_mut().set_size(pr, c);
                    }
                    dirty.store(true, Ordering::Release);
                }
                _ => {}
            }
        }
        Ok(())
    })();

    let _ = execute!(terminal.backend_mut(), DisableBracketedPaste, LeaveAlternateScreen);
    let _ = disable_raw_mode();
    let _ = terminal.show_cursor();
    let _ = child.kill();
    result
}

fn spawn(slave: &dyn portable_pty::SlavePty, cmd: &[String]) -> Result<Box<dyn portable_pty::Child + Send + Sync>> {
    let cwd = std::env::current_dir()?;
    let build = |args: &[String]| {
        let mut c = CommandBuilder::new(&args[0]);
        c.args(&args[1..]);
        c.cwd(&cwd);
        c.env("TERM", "xterm-256color");
        c.env("COLORTERM", "truecolor");
        c
    };
    match slave.spawn_command(build(cmd)) {
        Ok(c) => Ok(c),
        // npm installs `claude` as claude.cmd on Windows, which needs cmd.exe to launch.
        Err(first) if cfg!(windows) => {
            let mut wrapped = vec!["cmd".to_string(), "/c".to_string()];
            wrapped.extend_from_slice(cmd);
            slave
                .spawn_command(build(&wrapped))
                .with_context(|| format!("could not start {:?} (direct attempt: {first})", cmd))
        }
        Err(e) => Err(e).with_context(|| format!("could not start {:?}", cmd)),
    }
}

/// Translate a key press into the bytes a terminal program expects.
pub fn key_bytes(k: &KeyEvent) -> Option<Vec<u8>> {
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    let alt = k.modifiers.contains(KeyModifiers::ALT);
    let mut out = Vec::new();
    if alt {
        out.push(0x1b);
    }
    match k.code {
        KeyCode::Char(c) if ctrl => {
            let b = match c {
                'a'..='z' => (c as u8) - b'a' + 1,
                'A'..='Z' => (c as u8) - b'A' + 1,
                ' ' | '@' | '2' => 0,
                '[' | '3' => 0x1b,
                '\\' | '4' => 0x1c,
                ']' | '5' => 0x1d,
                '^' | '6' => 0x1e,
                '_' | '7' | '/' => 0x1f,
                _ => return None,
            };
            out.push(b);
        }
        KeyCode::Char(c) => {
            let mut buf = [0u8; 4];
            out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
        }
        KeyCode::Enter => out.push(b'\r'),
        KeyCode::Backspace => out.push(0x7f),
        KeyCode::Tab => out.push(b'\t'),
        KeyCode::BackTab => out.extend_from_slice(b"\x1b[Z"),
        KeyCode::Esc => out.push(0x1b),
        KeyCode::Up => out.extend_from_slice(b"\x1b[A"),
        KeyCode::Down => out.extend_from_slice(b"\x1b[B"),
        KeyCode::Right => out.extend_from_slice(b"\x1b[C"),
        KeyCode::Left => out.extend_from_slice(b"\x1b[D"),
        KeyCode::Home => out.extend_from_slice(b"\x1b[H"),
        KeyCode::End => out.extend_from_slice(b"\x1b[F"),
        KeyCode::PageUp => out.extend_from_slice(b"\x1b[5~"),
        KeyCode::PageDown => out.extend_from_slice(b"\x1b[6~"),
        KeyCode::Delete => out.extend_from_slice(b"\x1b[3~"),
        KeyCode::Insert => out.extend_from_slice(b"\x1b[2~"),
        KeyCode::F(n) => {
            let seq: &[u8] = match n {
                1 => b"\x1bOP",
                2 => b"\x1bOQ",
                3 => b"\x1bOR",
                4 => b"\x1bOS",
                5 => b"\x1b[15~",
                6 => b"\x1b[17~",
                7 => b"\x1b[18~",
                8 => b"\x1b[19~",
                9 => b"\x1b[20~",
                10 => b"\x1b[21~",
                11 => b"\x1b[23~",
                12 => b"\x1b[24~",
                _ => return None,
            };
            out.extend_from_slice(seq);
        }
        _ => return None,
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode, m: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, m)
    }

    #[test]
    fn keys_translate() {
        assert_eq!(key_bytes(&key(KeyCode::Char('a'), KeyModifiers::NONE)).unwrap(), b"a");
        assert_eq!(key_bytes(&key(KeyCode::Char('c'), KeyModifiers::CONTROL)).unwrap(), vec![3]);
        assert_eq!(key_bytes(&key(KeyCode::Enter, KeyModifiers::NONE)).unwrap(), b"\r");
        assert_eq!(key_bytes(&key(KeyCode::BackTab, KeyModifiers::SHIFT)).unwrap(), b"\x1b[Z");
        assert_eq!(key_bytes(&key(KeyCode::Char('x'), KeyModifiers::ALT)).unwrap(), b"\x1bx");
        assert_eq!(key_bytes(&key(KeyCode::Char('ব'), KeyModifiers::NONE)).unwrap(), "ব".as_bytes());
    }
}
