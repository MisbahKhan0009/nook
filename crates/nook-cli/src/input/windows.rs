//! Windows console input: VT input mode plus `ReadConsoleInputW`.
//!
//! In VT input mode Windows Terminal's xterm sequences arrive as key records whose
//! `UnicodeChar` units are the bytes' characters. Astral characters (emoji) arrive as two
//! UTF-16 units in two records, so a decoder joins the surrogate pairs before the bytes go
//! to the VT parser.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Result, bail};
use windows_sys::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows_sys::Win32::System::Console::{
    CONSOLE_SCREEN_BUFFER_INFO, ENABLE_EXTENDED_FLAGS, ENABLE_MOUSE_INPUT,
    ENABLE_VIRTUAL_TERMINAL_INPUT, ENABLE_WINDOW_INPUT, GetConsoleMode, GetConsoleScreenBufferInfo,
    GetStdHandle, INPUT_RECORD, KEY_EVENT, ReadConsoleInputW, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
    SetConsoleMode, WINDOW_BUFFER_SIZE_EVENT,
};
use windows_sys::Win32::System::Threading::WaitForSingleObject;

use super::vt::Parser;
use super::{Callback, InputEvent};

const FLUSH_AFTER_MS: u32 = 25;
/// Idle wake-up so the thread notices `stop` without a blocking read to cancel.
const IDLE_POLL_MS: u32 = 100;
const VK_SPACE: u16 = 0x20;
const CTRL_PRESSED: u32 = 0x0004 | 0x0008;

/// Console state to restore on drop.
pub struct Sys {
    stop: Arc<AtomicBool>,
    stdin: usize,
    saved_mode: u32,
    restored: bool,
}

pub fn start(mut on_event: Callback) -> Result<Sys> {
    // SAFETY: plain Win32 calls on the process's own standard handles.
    let stdin = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
    if stdin.is_null() || stdin as isize == -1 {
        bail!("no console input handle");
    }
    let mut saved_mode = 0u32;
    if unsafe { GetConsoleMode(stdin, &mut saved_mode) } == 0 {
        bail!("stdin is not a console");
    }
    // No LINE / ECHO / PROCESSED input, QuickEdit off (EXTENDED_FLAGS without QUICK_EDIT).
    let mode = ENABLE_VIRTUAL_TERMINAL_INPUT
        | ENABLE_WINDOW_INPUT
        | ENABLE_MOUSE_INPUT
        | ENABLE_EXTENDED_FLAGS;
    if unsafe { SetConsoleMode(stdin, mode) } == 0 {
        bail!("could not set console input mode");
    }

    let stop = Arc::new(AtomicBool::new(false));
    let thread_stop = Arc::clone(&stop);
    let handle = stdin as usize;
    let mut last_size = console_size();
    let spawned = std::thread::Builder::new().name("nook-input".into()).spawn(move || {
        let mut parser = Parser::new();
        let mut decoder = Utf16Decoder::default();
        let mut events = Vec::new();
        let mut bytes = Vec::new();
        // SAFETY: zeroed INPUT_RECORDs are valid plain-old-data.
        let mut records: [INPUT_RECORD; 128] = unsafe { std::mem::zeroed() };
        loop {
            if thread_stop.load(Ordering::Acquire) {
                break;
            }
            let timeout = if parser.has_pending() { FLUSH_AFTER_MS } else { IDLE_POLL_MS };
            let h = handle as *mut std::ffi::c_void;
            // SAFETY: `h` is the console input handle, valid for the process lifetime.
            let wait = unsafe { WaitForSingleObject(h, timeout) };
            if thread_stop.load(Ordering::Acquire) {
                break;
            }
            match wait {
                WAIT_TIMEOUT => {
                    parser.flush(&mut events);
                    drain(&mut events, &mut on_event);
                    continue;
                }
                WAIT_OBJECT_0 => {}
                _ => break,
            }
            let mut read = 0u32;
            // SAFETY: the buffer holds 128 records and `read` receives the count written.
            let ok = unsafe { ReadConsoleInputW(h, records.as_mut_ptr(), 128, &mut read) };
            if ok == 0 {
                break;
            }
            for rec in &records[..read as usize] {
                match u32::from(rec.EventType) {
                    KEY_EVENT => {
                        // SAFETY: EventType says the KeyEvent union member is active.
                        let k = unsafe { rec.Event.KeyEvent };
                        if k.bKeyDown == 0 {
                            continue;
                        }
                        // SAFETY: UnicodeChar is the active member for ReadConsoleInputW.
                        let unit = unsafe { k.uChar.UnicodeChar };
                        let repeat = k.wRepeatCount.max(1);
                        if unit != 0 {
                            for _ in 0..repeat {
                                decoder.push(unit, &mut bytes);
                            }
                        } else if k.wVirtualKeyCode == VK_SPACE
                            && k.dwControlKeyState & CTRL_PRESSED != 0
                        {
                            // Ctrl+Space carries no character; VT terminals send NUL.
                            bytes.push(0);
                        }
                    }
                    WINDOW_BUFFER_SIZE_EVENT => {
                        // Feed what we have first so the resize lands in order.
                        parser.feed(&std::mem::take(&mut bytes), &mut events);
                        let size = console_size();
                        if size != last_size {
                            last_size = size;
                            if let Some((cols, rows)) = size {
                                events.push(InputEvent::Resize { cols, rows });
                            }
                        }
                    }
                    _ => {}
                }
            }
            parser.feed(&std::mem::take(&mut bytes), &mut events);
            drain(&mut events, &mut on_event);
        }
    });
    if let Err(e) = spawned {
        // SAFETY: restoring the mode saved above.
        unsafe { SetConsoleMode(stdin, saved_mode) };
        bail!("could not start the input thread: {e}");
    }
    Ok(Sys { stop, stdin: handle, saved_mode, restored: false })
}

fn drain(events: &mut Vec<InputEvent>, on_event: &mut Callback) {
    for ev in events.drain(..) {
        on_event(ev);
    }
}

/// Visible window size (not the scrollback buffer size).
fn console_size() -> Option<(u16, u16)> {
    // SAFETY: zeroed CONSOLE_SCREEN_BUFFER_INFO is valid plain-old-data.
    let mut info: CONSOLE_SCREEN_BUFFER_INFO = unsafe { std::mem::zeroed() };
    let out = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    if unsafe { GetConsoleScreenBufferInfo(out, &mut info) } == 0 {
        return None;
    }
    let w = info.srWindow;
    let cols = i32::from(w.Right) - i32::from(w.Left) + 1;
    let rows = i32::from(w.Bottom) - i32::from(w.Top) + 1;
    Some((cols.clamp(1, i32::from(u16::MAX)) as u16, rows.clamp(1, i32::from(u16::MAX)) as u16))
}

impl Sys {
    fn restore(&mut self) {
        if self.restored {
            return;
        }
        self.restored = true;
        self.stop.store(true, Ordering::Release);
        // SAFETY: restoring the mode saved in `start`.
        unsafe { SetConsoleMode(self.stdin as *mut std::ffi::c_void, self.saved_mode) };
    }
}

impl Drop for Sys {
    fn drop(&mut self) {
        self.restore();
    }
}

/// Joins UTF-16 units (surrogate pairs may span records and batches) into UTF-8 bytes.
#[derive(Default)]
struct Utf16Decoder {
    high: Option<u16>,
}

impl Utf16Decoder {
    fn push(&mut self, unit: u16, out: &mut Vec<u8>) {
        if let Some(high) = self.high.take() {
            if (0xdc00..=0xdfff).contains(&unit) {
                let cp = 0x10000 + ((u32::from(high) - 0xd800) << 10) + (u32::from(unit) - 0xdc00);
                push_char(char::from_u32(cp).unwrap_or('\u{fffd}'), out);
                return;
            }
            // High surrogate that never got its partner.
            push_char('\u{fffd}', out);
        }
        match unit {
            0xd800..=0xdbff => self.high = Some(unit),
            0xdc00..=0xdfff => push_char('\u{fffd}', out),
            _ => push_char(char::from_u32(u32::from(unit)).unwrap_or('\u{fffd}'), out),
        }
    }
}

fn push_char(c: char, out: &mut Vec<u8>) {
    let mut buf = [0u8; 4];
    out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(units: &[&[u16]]) -> Vec<u8> {
        let mut d = Utf16Decoder::default();
        let mut out = Vec::new();
        for batch in units {
            for &u in *batch {
                d.push(u, &mut out);
            }
        }
        out
    }

    #[test]
    fn ascii_and_bmp() {
        assert_eq!(decode(&[&[0x61, 0x1b, 0x9ac]]), "a\u{1b}\u{9ac}".as_bytes());
    }

    #[test]
    fn surrogate_pair_in_one_call() {
        let units: Vec<u16> = "🙂".encode_utf16().collect();
        assert_eq!(decode(&[&units]), "🙂".as_bytes());
    }

    #[test]
    fn surrogate_pair_split_across_calls() {
        let units: Vec<u16> = "👍🏽🇧🇩".encode_utf16().collect();
        for cut in 0..=units.len() {
            assert_eq!(decode(&[&units[..cut], &units[cut..]]), "👍🏽🇧🇩".as_bytes(), "{cut}");
        }
    }

    #[test]
    fn lone_low_surrogate_is_replacement() {
        assert_eq!(decode(&[&[0xdc00, 0x61]]), "\u{fffd}a".as_bytes());
    }

    #[test]
    fn lone_high_surrogate_is_replacement() {
        assert_eq!(decode(&[&[0xd83d, 0x61]]), "\u{fffd}a".as_bytes());
        assert_eq!(decode(&[&[0xd83d, 0xd83d, 0xde42]]), "\u{fffd}🙂".as_bytes());
    }

    #[test]
    fn high_surrogate_stays_pending_without_output() {
        assert!(decode(&[&[0xd83d]]).is_empty());
    }

    #[test]
    fn decoded_bytes_reach_the_parser_as_chars() {
        let units: Vec<u16> = "🙂".encode_utf16().collect();
        let bytes = decode(&[&units[..1], &units[1..]]);
        let mut p = Parser::new();
        let mut out = Vec::new();
        p.feed(&bytes, &mut out);
        assert_eq!(out.len(), 1);
    }
}
