//! Dev fallback for non-Windows: raw stdin into the VT parser.
//!
//! The caller already put the terminal in raw mode. A second thread polls the terminal size
//! because there is no resize record to wait on.

use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;

use super::vt::Parser;
use super::{Callback, InputEvent};

/// Stops the resize poller on drop; the stdin reader is blocked in `read` and just ends
/// with the process.
pub struct Sys {
    stop: Arc<AtomicBool>,
}

pub fn start(on_event: Callback) -> Result<Sys> {
    let stop = Arc::new(AtomicBool::new(false));
    let shared = Arc::new(Mutex::new(on_event));

    let reader_cb = Arc::clone(&shared);
    let reader_stop = Arc::clone(&stop);
    std::thread::Builder::new().name("nook-input".into()).spawn(move || {
        let mut parser = Parser::new();
        let mut buf = [0u8; 4096];
        let mut events = Vec::new();
        let mut stdin = std::io::stdin();
        while !reader_stop.load(Ordering::Acquire) {
            let n = match stdin.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            parser.feed(&buf[..n], &mut events);
            // A chunk that ends in a lone ESC is the Escape key, not a split sequence.
            if buf[n - 1] == 0x1b {
                parser.flush(&mut events);
            }
            if reader_stop.load(Ordering::Acquire) {
                break;
            }
            if let Ok(mut cb) = reader_cb.lock() {
                for ev in events.drain(..) {
                    cb(ev);
                }
            }
            events.clear();
        }
    })?;

    let poll_stop = Arc::clone(&stop);
    std::thread::Builder::new().name("nook-resize".into()).spawn(move || {
        let mut last = crossterm::terminal::size().ok();
        while !poll_stop.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(250));
            let now = crossterm::terminal::size().ok();
            if now != last {
                last = now;
                if let (Some((cols, rows)), Ok(mut cb)) = (now, shared.lock()) {
                    cb(InputEvent::Resize { cols, rows });
                }
            }
        }
    })?;

    Ok(Sys { stop })
}

impl Drop for Sys {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}
