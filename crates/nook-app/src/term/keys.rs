//! egui input events to the bytes a terminal program expects. Pure, so it is unit tested.

use egui::{Event, Key, Modifiers};

/// Bytes for this frame's events. `app_cursor` is DECCKM (arrows send `ESC O x`), `bracketed`
/// is DECSET 2004 (paste is wrapped).
pub fn encode(events: &[Event], app_cursor: bool, bracketed: bool) -> Vec<u8> {
    // Alt+letter arrives both as a key event and as text: send it once, as ESC + char.
    let mut alt_chars: Vec<char> = events
        .iter()
        .filter_map(|e| match e {
            Event::Key { key, pressed: true, modifiers, .. } if modifiers.alt && !modifiers.ctrl => {
                alnum(*key, modifiers.shift)
            }
            _ => None,
        })
        .collect();
    let mut out = Vec::new();
    for ev in events {
        match ev {
            Event::Text(t) => {
                for ch in t.chars().filter(|c| !c.is_control()) {
                    if let Some(i) = alt_chars.iter().position(|c| *c == ch) {
                        alt_chars.remove(i);
                    } else {
                        push_char(&mut out, ch);
                    }
                }
            }
            Event::Copy => out.push(0x03),
            Event::Cut => out.push(0x18),
            Event::Paste(t) => out.extend(paste_bytes(t, bracketed)),
            Event::Key { key, pressed: true, modifiers, .. } => out.extend(key_bytes(*key, *modifiers, app_cursor)),
            _ => {}
        }
    }
    out
}

/// Pasted text with line breaks as CR, wrapped when the program asked for bracketed paste.
pub fn paste_bytes(text: &str, bracketed: bool) -> Vec<u8> {
    let norm = text.replace("\r\n", "\r").replace('\n', "\r");
    let mut out = Vec::with_capacity(norm.len() + 12);
    if bracketed {
        out.extend_from_slice(b"\x1b[200~");
    }
    out.extend_from_slice(norm.as_bytes());
    if bracketed {
        out.extend_from_slice(b"\x1b[201~");
    }
    out
}

fn push_char(out: &mut Vec<u8>, ch: char) {
    let mut buf = [0u8; 4];
    out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
}

/// `a`..`z` / `0`..`9` for a letter or digit key (upper case when `shift`).
fn alnum(key: Key, shift: bool) -> Option<char> {
    let name = format!("{key:?}");
    let ch = match name.as_str() {
        n if n.len() == 1 => n.chars().next().filter(char::is_ascii_alphabetic)?,
        n if n.len() == 4 && n.starts_with("Num") => return n.chars().nth(3).filter(char::is_ascii_digit),
        _ => return None,
    };
    Some(if shift { ch.to_ascii_uppercase() } else { ch.to_ascii_lowercase() })
}

/// xterm modifier parameter: 1 + shift + 2 alt + 4 ctrl.
fn mod_param(m: Modifiers) -> u8 {
    1 + u8::from(m.shift) + 2 * u8::from(m.alt) + 4 * u8::from(m.ctrl)
}

fn any_mod(m: Modifiers) -> bool {
    m.shift || m.alt || m.ctrl
}

/// `ESC [ 1 ; m X` with modifiers, `ESC [ X` (or `ESC O X` in application mode) without.
fn cursor_key(fin: u8, m: Modifiers, app: bool) -> Vec<u8> {
    if any_mod(m) {
        format!("\x1b[1;{}{}", mod_param(m), fin as char).into_bytes()
    } else if app {
        vec![0x1b, b'O', fin]
    } else {
        vec![0x1b, b'[', fin]
    }
}

/// `ESC [ n ~`, with `; m` when modifiers are held.
fn tilde_key(n: u8, m: Modifiers) -> Vec<u8> {
    if any_mod(m) { format!("\x1b[{n};{}~", mod_param(m)).into_bytes() } else { format!("\x1b[{n}~").into_bytes() }
}

fn f_key(n: u8, m: Modifiers) -> Vec<u8> {
    match n {
        1..=4 => {
            let fin = b"PQRS"[usize::from(n) - 1];
            if any_mod(m) { format!("\x1b[1;{}{}", mod_param(m), fin as char).into_bytes() } else { vec![0x1b, b'O', fin] }
        }
        _ => {
            let code = [15, 17, 18, 19, 20, 21, 23, 24][usize::from(n) - 5];
            tilde_key(code, m)
        }
    }
}

/// Bytes for a key press that is not plain text. Empty when the key sends nothing.
fn key_bytes(key: Key, m: Modifiers, app: bool) -> Vec<u8> {
    let esc = |mut v: Vec<u8>| {
        if m.alt {
            v.insert(0, 0x1b);
        }
        v
    };
    match key {
        Key::Enter => esc(vec![b'\r']),
        Key::Backspace => esc(vec![if m.ctrl { 0x08 } else { 0x7f }]),
        Key::Tab if m.shift => b"\x1b[Z".to_vec(),
        Key::Tab => esc(vec![b'\t']),
        Key::Escape => vec![0x1b],
        Key::ArrowUp => cursor_key(b'A', m, app),
        Key::ArrowDown => cursor_key(b'B', m, app),
        Key::ArrowRight => cursor_key(b'C', m, app),
        Key::ArrowLeft => cursor_key(b'D', m, app),
        Key::Home => cursor_key(b'H', m, app),
        Key::End => cursor_key(b'F', m, app),
        Key::PageUp => tilde_key(5, m),
        Key::PageDown => tilde_key(6, m),
        Key::Insert => tilde_key(2, m),
        Key::Delete => tilde_key(3, m),
        Key::F1 => f_key(1, m),
        Key::F2 => f_key(2, m),
        Key::F3 => f_key(3, m),
        Key::F4 => f_key(4, m),
        Key::F5 => f_key(5, m),
        Key::F6 => f_key(6, m),
        Key::F7 => f_key(7, m),
        Key::F8 => f_key(8, m),
        Key::F9 => f_key(9, m),
        Key::F10 => f_key(10, m),
        Key::F11 => f_key(11, m),
        Key::F12 => f_key(12, m),
        Key::Space if m.ctrl => esc(vec![0]),
        // Plain and shifted space arrive as text.
        Key::Space if !m.alt => Vec::new(),
        Key::Space => vec![0x1b, b' '],
        Key::OpenBracket if m.ctrl => esc(vec![0x1b]),
        Key::Backslash if m.ctrl => esc(vec![0x1c]),
        Key::CloseBracket if m.ctrl => esc(vec![0x1d]),
        _ => match alnum(key, m.shift) {
            Some(c) if m.ctrl && c.is_ascii_alphabetic() => esc(vec![c.to_ascii_lowercase() as u8 - b'a' + 1]),
            Some(c) if m.alt && !m.ctrl => {
                let mut v = vec![0x1b];
                push_char(&mut v, c);
                v
            }
            _ => Vec::new(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Modifiers = Modifiers::NONE;

    fn key(key: Key, modifiers: Modifiers) -> Event {
        Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
    }

    fn one(k: Key, m: Modifiers) -> Vec<u8> {
        encode(&[key(k, m)], false, false)
    }

    fn ctrl() -> Modifiers {
        Modifiers { ctrl: true, command: true, ..Modifiers::NONE }
    }

    fn alt() -> Modifiers {
        Modifiers { alt: true, ..Modifiers::NONE }
    }

    #[test]
    fn text_and_basic_keys() {
        assert_eq!(encode(&[Event::Text("hi \u{e9}".into())], false, false), "hi \u{e9}".as_bytes());
        assert_eq!(one(Key::Enter, NONE), b"\r");
        assert_eq!(one(Key::Backspace, NONE), b"\x7f");
        assert_eq!(one(Key::Tab, NONE), b"\t");
        assert_eq!(one(Key::Tab, Modifiers::SHIFT), b"\x1b[Z");
        assert_eq!(one(Key::Escape, NONE), b"\x1b");
    }

    #[test]
    fn released_keys_send_nothing() {
        let up = Event::Key { key: Key::Enter, physical_key: None, pressed: false, repeat: false, modifiers: NONE };
        assert!(encode(&[up], false, false).is_empty());
    }

    #[test]
    fn arrows_follow_application_cursor_mode() {
        assert_eq!(encode(&[key(Key::ArrowUp, NONE)], false, false), b"\x1b[A");
        assert_eq!(encode(&[key(Key::ArrowUp, NONE)], true, false), b"\x1bOA");
        assert_eq!(encode(&[key(Key::ArrowLeft, NONE)], true, false), b"\x1bOD");
        assert_eq!(encode(&[key(Key::Home, NONE)], false, false), b"\x1b[H");
        assert_eq!(encode(&[key(Key::End, NONE)], true, false), b"\x1bOF");
        assert_eq!(one(Key::ArrowRight, ctrl()), b"\x1b[1;5C");
    }

    #[test]
    fn editing_and_function_keys() {
        assert_eq!(one(Key::PageUp, NONE), b"\x1b[5~");
        assert_eq!(one(Key::PageDown, NONE), b"\x1b[6~");
        assert_eq!(one(Key::Insert, NONE), b"\x1b[2~");
        assert_eq!(one(Key::Delete, NONE), b"\x1b[3~");
        assert_eq!(one(Key::F1, NONE), b"\x1bOP");
        assert_eq!(one(Key::F4, NONE), b"\x1bOS");
        assert_eq!(one(Key::F5, NONE), b"\x1b[15~");
        assert_eq!(one(Key::F10, NONE), b"\x1b[21~");
        assert_eq!(one(Key::F12, NONE), b"\x1b[24~");
        assert_eq!(one(Key::F5, Modifiers::SHIFT), b"\x1b[15;2~");
    }

    #[test]
    fn ctrl_and_alt() {
        assert_eq!(one(Key::A, ctrl()), [0x01]);
        assert_eq!(one(Key::Z, ctrl()), [0x1a]);
        assert_eq!(one(Key::Space, ctrl()), [0x00]);
        assert_eq!(one(Key::OpenBracket, ctrl()), [0x1b]);
        assert_eq!(one(Key::B, alt()), b"\x1bb");
        assert_eq!(one(Key::Num1, alt()), b"\x1b1");
        assert_eq!(one(Key::Enter, alt()), b"\x1b\r");
    }

    #[test]
    fn alt_letter_is_not_sent_twice() {
        let evs = [key(Key::F, alt()), Event::Text("f".into())];
        assert_eq!(encode(&evs, false, false), b"\x1bf");
        let evs = [Event::Text("f".into()), key(Key::F, alt())];
        assert_eq!(encode(&evs, false, false), b"\x1bf");
    }

    #[test]
    fn copy_cut_paste() {
        assert_eq!(encode(&[Event::Copy], false, false), [0x03]);
        assert_eq!(encode(&[Event::Cut], false, false), [0x18]);
        assert_eq!(encode(&[Event::Paste("a\r\nb\nc".into())], false, false), b"a\rb\rc");
        assert_eq!(encode(&[Event::Paste("x".into())], false, true), b"\x1b[200~x\x1b[201~");
    }
}
