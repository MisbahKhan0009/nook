//! Pure VT input parser: bytes from the terminal in, [`InputEvent`]s out.
//!
//! Every event keeps the exact bytes it came from so the focused PTY can be fed the same
//! bytes Windows Terminal sent (emoji, bracketed paste and all).

use super::{InputEvent, Key, Mods, MouseButton, MouseEvent, MouseKind};

const ESC: u8 = 0x1b;
const PASTE_START: &[u8] = b"\x1b[200~";
const PASTE_END: &[u8] = b"\x1b[201~";

/// Incremental parser. Incomplete sequences stay pending across `feed` calls.
#[derive(Default)]
pub struct Parser {
    pending: Vec<u8>,
    /// Raw bytes of a paste in progress, starting with the start marker.
    paste: Option<Vec<u8>>,
}

enum Step {
    /// The pending bytes are an incomplete sequence.
    Need,
    Event(usize, InputEvent),
    PasteStart,
}

enum Single {
    Need,
    Bad,
    Key(Key, Mods, usize),
}

impl Parser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn feed(&mut self, bytes: &[u8], out: &mut Vec<InputEvent>) {
        self.pending.extend_from_slice(bytes);
        let mut pos = 0;
        loop {
            if let Some(raw) = self.paste.as_mut() {
                // Rescan from just before the old tail so a split end marker is found.
                let from = raw.len().saturating_sub(PASTE_END.len() - 1).max(PASTE_START.len());
                raw.extend_from_slice(&self.pending[pos..]);
                pos = self.pending.len();
                match find(raw, PASTE_END, from) {
                    Some(end) => {
                        let mut raw = self.paste.take().unwrap_or_default();
                        let rest = raw.split_off(end + PASTE_END.len());
                        let text =
                            String::from_utf8_lossy(&raw[PASTE_START.len()..end]).into_owned();
                        out.push(InputEvent::Paste { text, raw });
                        self.pending = rest;
                        pos = 0;
                        continue;
                    }
                    None => break,
                }
            }
            if pos >= self.pending.len() {
                break;
            }
            match step(&self.pending[pos..]) {
                Step::Need => break,
                Step::Event(n, ev) => {
                    out.push(ev);
                    pos += n;
                }
                Step::PasteStart => {
                    self.paste = Some(PASTE_START.to_vec());
                    pos += PASTE_START.len();
                }
            }
        }
        self.pending.drain(..pos);
    }

    /// Call after a short idle. A lone pending ESC becomes `Key::Esc`; other incomplete bytes
    /// become `Other`. A paste in progress keeps waiting for its end marker.
    pub fn flush(&mut self, out: &mut Vec<InputEvent>) {
        if self.paste.is_some() || self.pending.is_empty() {
            return;
        }
        let raw = std::mem::take(&mut self.pending);
        if raw == [ESC] {
            out.push(InputEvent::Key { key: Key::Esc, mods: Mods::default(), raw });
        } else {
            out.push(InputEvent::Other(raw));
        }
    }

    pub fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if hay.len() < needle.len() {
        return None;
    }
    (from..=hay.len() - needle.len()).find(|&i| &hay[i..i + needle.len()] == needle)
}

fn key_step(b: &[u8], n: usize, key: Key, mods: Mods) -> Step {
    Step::Event(n, InputEvent::Key { key, mods, raw: b[..n].to_vec() })
}

fn other_step(b: &[u8], n: usize) -> Step {
    Step::Event(n, InputEvent::Other(b[..n].to_vec()))
}

fn step(b: &[u8]) -> Step {
    if b[0] != ESC {
        return match decode_single(b) {
            Single::Need => Step::Need,
            Single::Bad => other_step(b, 1),
            Single::Key(k, m, n) => key_step(b, n, k, m),
        };
    }
    if b.len() == 1 {
        return Step::Need;
    }
    match b[1] {
        ESC => key_step(b, 1, Key::Esc, Mods::default()),
        b'[' => parse_csi(b),
        b'O' => parse_ss3(b),
        b']' | b'P' | b'X' | b'^' | b'_' => parse_string(b),
        _ => match decode_single(&b[1..]) {
            Single::Need => Step::Need,
            // ESC then garbage: report the ESC and let the rest parse on its own.
            Single::Bad => key_step(b, 1, Key::Esc, Mods::default()),
            Single::Key(k, mut m, n) => {
                m.alt = true;
                key_step(b, n + 1, k, m)
            }
        },
    }
}

fn decode_single(b: &[u8]) -> Single {
    let c = b[0];
    let none = Mods::default();
    let ctrl = Mods { ctrl: true, ..none };
    match c {
        0x0d => Single::Key(Key::Enter, none, 1),
        0x09 => Single::Key(Key::Tab, none, 1),
        0x7f => Single::Key(Key::Backspace, none, 1),
        0x08 => Single::Key(Key::Backspace, ctrl, 1),
        0x0a => Single::Key(Key::Enter, ctrl, 1),
        0x00 => Single::Key(Key::Char(' '), ctrl, 1),
        0x01..=0x1a => Single::Key(Key::Char((b'a' + c - 1) as char), ctrl, 1),
        0x1c..=0x1f => Single::Key(Key::Char((c + 0x40) as char), ctrl, 1),
        0x20..=0x7e => Single::Key(Key::Char(c as char), none, 1),
        0xc2..=0xdf | 0xe0..=0xef | 0xf0..=0xf4 => {
            let len = match c {
                0xc2..=0xdf => 2,
                0xe0..=0xef => 3,
                _ => 4,
            };
            let avail = b.len().min(len);
            if b[1..avail].iter().any(|x| x & 0xc0 != 0x80) {
                return Single::Bad;
            }
            if b.len() < len {
                return Single::Need;
            }
            match std::str::from_utf8(&b[..len]).ok().and_then(|s| s.chars().next()) {
                Some(ch) => Single::Key(Key::Char(ch), none, len),
                None => Single::Bad,
            }
        }
        _ => Single::Bad,
    }
}

/// xterm modifier parameter: value - 1 is a bitmask (shift 1, alt 2, ctrl 4).
fn mods_from(p: Option<u32>) -> Mods {
    let m = p.unwrap_or(1).saturating_sub(1);
    Mods { shift: m & 1 != 0, alt: m & 2 != 0, ctrl: m & 4 != 0 }
}

fn parse_ss3(b: &[u8]) -> Step {
    if b.len() < 3 {
        return Step::Need;
    }
    let key = match b[2] {
        b'P' => Key::F(1),
        b'Q' => Key::F(2),
        b'R' => Key::F(3),
        b'S' => Key::F(4),
        b'A' => Key::Up,
        b'B' => Key::Down,
        b'C' => Key::Right,
        b'D' => Key::Left,
        b'H' => Key::Home,
        b'F' => Key::End,
        _ => return other_step(b, 3),
    };
    key_step(b, 3, key, Mods::default())
}

/// OSC / DCS / SOS / PM / APC: swallow until BEL or ST (`ESC \`).
fn parse_string(b: &[u8]) -> Step {
    let mut i = 2;
    while i < b.len() {
        match b[i] {
            0x07 => return other_step(b, i + 1),
            ESC => {
                if i + 1 >= b.len() {
                    return Step::Need;
                }
                if b[i + 1] == b'\\' {
                    return other_step(b, i + 2);
                }
            }
            _ => {}
        }
        i += 1;
    }
    Step::Need
}

fn parse_csi(b: &[u8]) -> Step {
    if b.len() < 3 {
        return Step::Need;
    }
    if b[2] == b'M' {
        // Legacy X10 mouse: ESC [ M cb cx cy.
        if b.len() < 6 {
            return Step::Need;
        }
        let cb = b[3].wrapping_sub(32);
        let col = u16::from(b[4].wrapping_sub(32)).saturating_sub(1);
        let row = u16::from(b[5].wrapping_sub(32)).saturating_sub(1);
        let release = cb & 3 == 3 && cb & 64 == 0 && cb & 32 == 0;
        return mouse_step(b, 6, cb.into(), col, row, release);
    }
    let mut i = 2;
    while i < b.len() {
        match b[i] {
            0x20..=0x3f => i += 1,
            0x40..=0x7e => return csi_final(b, i),
            _ => return other_step(b, i),
        }
    }
    Step::Need
}

fn csi_final(b: &[u8], i: usize) -> Step {
    let n = i + 1;
    let fin = b[i];
    let body = &b[2..i];
    let (private, body) = match body.first() {
        Some(&p @ (b'<' | b'>' | b'?' | b'=')) => (Some(p), &body[1..]),
        _ => (None, body),
    };
    if body.iter().any(|c| (0x20..=0x2f).contains(c)) {
        return other_step(b, n);
    }
    let params: Vec<Option<u32>> = if body.is_empty() {
        Vec::new()
    } else {
        body.split(|&c| c == b';')
            .map(|p| std::str::from_utf8(p).ok().and_then(|s| s.parse::<u32>().ok()))
            .collect()
    };
    let p = |k: usize| params.get(k).copied().flatten();
    if private == Some(b'<') && matches!(fin, b'M' | b'm') {
        return match (p(0), p(1), p(2)) {
            (Some(cb), Some(x), Some(y)) => {
                let col = x.saturating_sub(1).min(u16::MAX as u32) as u16;
                let row = y.saturating_sub(1).min(u16::MAX as u32) as u16;
                mouse_step(b, n, cb, col, row, fin == b'm')
            }
            _ => other_step(b, n),
        };
    }
    if private.is_some() {
        return other_step(b, n);
    }
    let mods = mods_from(p(1));
    match fin {
        b'A' => key_step(b, n, Key::Up, mods),
        b'B' => key_step(b, n, Key::Down, mods),
        b'C' => key_step(b, n, Key::Right, mods),
        b'D' => key_step(b, n, Key::Left, mods),
        b'H' => key_step(b, n, Key::Home, mods),
        b'F' => key_step(b, n, Key::End, mods),
        b'Z' => key_step(b, n, Key::BackTab, Mods { shift: true, ..mods }),
        b'I' if params.is_empty() => Step::Event(n, InputEvent::Focus(true)),
        b'O' if params.is_empty() => Step::Event(n, InputEvent::Focus(false)),
        b'~' => {
            let key = match p(0) {
                Some(200) => return Step::PasteStart,
                Some(1 | 7) => Key::Home,
                Some(4 | 8) => Key::End,
                Some(2) => Key::Insert,
                Some(3) => Key::Delete,
                Some(5) => Key::PageUp,
                Some(6) => Key::PageDown,
                Some(c @ 11..=15) => Key::F((c - 10) as u8),
                Some(c @ 17..=21) => Key::F((c - 11) as u8),
                Some(c @ 23..=24) => Key::F((c - 12) as u8),
                _ => return other_step(b, n),
            };
            key_step(b, n, key, mods)
        }
        _ => other_step(b, n),
    }
}

/// Shared by SGR and legacy mouse. `cb` is the button byte with the +32 already removed.
fn mouse_step(b: &[u8], n: usize, cb: u32, col: u16, row: u16, release: bool) -> Step {
    let mods = Mods { shift: cb & 4 != 0, alt: cb & 8 != 0, ctrl: cb & 16 != 0 };
    let button = match cb & 3 {
        0 => Some(MouseButton::Left),
        1 => Some(MouseButton::Middle),
        2 => Some(MouseButton::Right),
        _ => None,
    };
    let kind = if cb & 64 != 0 {
        if cb & 1 == 0 { MouseKind::WheelUp } else { MouseKind::WheelDown }
    } else if cb & 32 != 0 {
        match button {
            Some(btn) => MouseKind::Drag(btn),
            None => MouseKind::Move,
        }
    } else if release {
        MouseKind::Release(button.unwrap_or(MouseButton::Left))
    } else {
        match button {
            Some(btn) => MouseKind::Press(btn),
            None => return other_step(b, n),
        }
    };
    Step::Event(
        n,
        InputEvent::Mouse { ev: MouseEvent { kind, col, row, mods }, raw: b[..n].to_vec() },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(bytes: &[u8]) -> Vec<InputEvent> {
        let mut p = Parser::new();
        let mut out = Vec::new();
        p.feed(bytes, &mut out);
        p.flush(&mut out);
        out
    }

    fn raw_of(ev: &InputEvent) -> Vec<u8> {
        match ev {
            InputEvent::Key { raw, .. }
            | InputEvent::Paste { raw, .. }
            | InputEvent::Mouse { raw, .. } => raw.clone(),
            InputEvent::Focus(true) => b"\x1b[I".to_vec(),
            InputEvent::Focus(false) => b"\x1b[O".to_vec(),
            InputEvent::Other(r) => r.clone(),
            InputEvent::Resize { .. } => Vec::new(),
        }
    }

    fn key(bytes: &[u8]) -> (Key, Mods) {
        let evs = parse(bytes);
        assert_eq!(evs.len(), 1, "{bytes:?} -> {evs:?}");
        match &evs[0] {
            InputEvent::Key { key, mods, raw } => {
                assert_eq!(raw, bytes);
                (*key, *mods)
            }
            other => panic!("not a key: {other:?}"),
        }
    }

    fn mouse(bytes: &[u8]) -> MouseEvent {
        let evs = parse(bytes);
        assert_eq!(evs.len(), 1, "{evs:?}");
        match &evs[0] {
            InputEvent::Mouse { ev, raw } => {
                assert_eq!(raw, bytes);
                *ev
            }
            other => panic!("not a mouse event: {other:?}"),
        }
    }

    const NONE: Mods = Mods { ctrl: false, alt: false, shift: false };
    const CTRL: Mods = Mods { ctrl: true, alt: false, shift: false };
    const ALT: Mods = Mods { ctrl: false, alt: true, shift: false };
    const SHIFT: Mods = Mods { ctrl: false, alt: false, shift: true };

    #[test]
    fn plain_and_control_bytes() {
        assert_eq!(key(b"a"), (Key::Char('a'), NONE));
        assert_eq!(key(b"~"), (Key::Char('~'), NONE));
        assert_eq!(key(b"\r"), (Key::Enter, NONE));
        assert_eq!(key(b"\t"), (Key::Tab, NONE));
        assert_eq!(key(b"\x7f"), (Key::Backspace, NONE));
        assert_eq!(key(b"\x08"), (Key::Backspace, CTRL));
        assert_eq!(key(b"\n"), (Key::Enter, CTRL));
        assert_eq!(key(b"\0"), (Key::Char(' '), CTRL));
        assert_eq!(key(b"\x01"), (Key::Char('a'), CTRL));
        assert_eq!(key(b"\x11"), (Key::Char('q'), CTRL));
        assert_eq!(key(b"\x1a"), (Key::Char('z'), CTRL));
        assert_eq!(key(b"\x1c"), (Key::Char('\\'), CTRL));
        assert_eq!(key(b"\x1d"), (Key::Char(']'), CTRL));
        assert_eq!(key(b"\x1e"), (Key::Char('^'), CTRL));
        assert_eq!(key(b"\x1f"), (Key::Char('_'), CTRL));
    }

    #[test]
    fn arrows_and_navigation() {
        assert_eq!(key(b"\x1b[A"), (Key::Up, NONE));
        assert_eq!(key(b"\x1b[B"), (Key::Down, NONE));
        assert_eq!(key(b"\x1b[C"), (Key::Right, NONE));
        assert_eq!(key(b"\x1b[D"), (Key::Left, NONE));
        assert_eq!(key(b"\x1b[H"), (Key::Home, NONE));
        assert_eq!(key(b"\x1b[F"), (Key::End, NONE));
        assert_eq!(key(b"\x1b[Z"), (Key::BackTab, SHIFT));
    }

    #[test]
    fn tilde_keys() {
        for (seq, k) in [
            (&b"\x1b[1~"[..], Key::Home),
            (b"\x1b[7~", Key::Home),
            (b"\x1b[4~", Key::End),
            (b"\x1b[8~", Key::End),
            (b"\x1b[2~", Key::Insert),
            (b"\x1b[3~", Key::Delete),
            (b"\x1b[5~", Key::PageUp),
            (b"\x1b[6~", Key::PageDown),
            (b"\x1b[11~", Key::F(1)),
            (b"\x1b[15~", Key::F(5)),
            (b"\x1b[17~", Key::F(6)),
            (b"\x1b[21~", Key::F(10)),
            (b"\x1b[23~", Key::F(11)),
            (b"\x1b[24~", Key::F(12)),
        ] {
            assert_eq!(key(seq), (k, NONE), "{seq:?}");
        }
    }

    #[test]
    fn modifiers() {
        assert_eq!(key(b"\x1b[1;5A"), (Key::Up, CTRL));
        assert_eq!(key(b"\x1b[1;2B"), (Key::Down, SHIFT));
        assert_eq!(key(b"\x1b[1;3C"), (Key::Right, ALT));
        assert_eq!(key(b"\x1b[5;2~"), (Key::PageUp, SHIFT));
        assert_eq!(key(b"\x1b[3;5~"), (Key::Delete, CTRL));
        assert_eq!(key(b"\x1b[1;8D"), (Key::Left, Mods { ctrl: true, alt: true, shift: true }));
        assert_eq!(key(b"\x1b[15;5~"), (Key::F(5), CTRL));
    }

    #[test]
    fn ss3_keys() {
        assert_eq!(key(b"\x1bOP"), (Key::F(1), NONE));
        assert_eq!(key(b"\x1bOS"), (Key::F(4), NONE));
        assert_eq!(key(b"\x1bOA"), (Key::Up, NONE));
        assert_eq!(key(b"\x1bOD"), (Key::Left, NONE));
        assert_eq!(key(b"\x1bOH"), (Key::Home, NONE));
        assert_eq!(key(b"\x1bOF"), (Key::End, NONE));
    }

    #[test]
    fn focus_events() {
        assert_eq!(parse(b"\x1b[I"), vec![InputEvent::Focus(true)]);
        assert_eq!(parse(b"\x1b[O"), vec![InputEvent::Focus(false)]);
    }

    #[test]
    fn lone_esc_needs_flush() {
        let mut p = Parser::new();
        let mut out = Vec::new();
        p.feed(b"\x1b", &mut out);
        assert!(out.is_empty());
        assert!(p.has_pending());
        p.flush(&mut out);
        assert!(!p.has_pending());
        assert_eq!(out, vec![InputEvent::Key { key: Key::Esc, mods: NONE, raw: vec![0x1b] }]);
    }

    #[test]
    fn double_esc_is_esc_without_flush() {
        let mut p = Parser::new();
        let mut out = Vec::new();
        p.feed(b"\x1b\x1b", &mut out);
        assert_eq!(out.len(), 1);
        assert!(matches!(out[0], InputEvent::Key { key: Key::Esc, .. }));
        assert!(p.has_pending());
    }

    #[test]
    fn esc_bracket_stays_pending() {
        let mut p = Parser::new();
        let mut out = Vec::new();
        p.feed(b"\x1b[", &mut out);
        assert!(out.is_empty() && p.has_pending());
        p.feed(b"A", &mut out);
        assert_eq!(out.len(), 1);
        assert!(matches!(out[0], InputEvent::Key { key: Key::Up, .. }));
        assert!(!p.has_pending());
    }

    #[test]
    fn flush_turns_incomplete_sequence_into_other() {
        assert_eq!(parse(b"\x1b[1;"), vec![InputEvent::Other(b"\x1b[1;".to_vec())]);
    }

    #[test]
    fn alt_keys() {
        assert_eq!(key(b"\x1b1"), (Key::Char('1'), ALT));
        assert_eq!(key(b"\x1bx"), (Key::Char('x'), ALT));
        assert_eq!(key(b"\x1b\r"), (Key::Enter, ALT));
        assert_eq!(key(b"\x1b\x7f"), (Key::Backspace, ALT));
        assert_eq!(key(b"\x1b\x01"), (Key::Char('a'), Mods { ctrl: true, alt: true, shift: false }));
        assert_eq!(key("\x1b\u{e9}".as_bytes()), (Key::Char('\u{e9}'), ALT));
    }

    #[test]
    fn unicode_text_round_trips() {
        for s in ["🙂", "👍🏽", "🇧🇩", "বাংলায়", "é€"] {
            let evs = parse(s.as_bytes());
            let mut joined = Vec::new();
            let mut chars = String::new();
            for ev in &evs {
                match ev {
                    InputEvent::Key { key: Key::Char(c), mods, raw } => {
                        assert_eq!(*mods, NONE);
                        assert_eq!(raw.as_slice(), c.to_string().as_bytes());
                        chars.push(*c);
                        joined.extend_from_slice(raw);
                    }
                    other => panic!("unexpected {other:?}"),
                }
            }
            assert_eq!(joined, s.as_bytes());
            assert_eq!(chars, s);
        }
        assert_eq!(parse("👍🏽".as_bytes()).len(), 2);
        assert_eq!(parse("🇧🇩".as_bytes()).len(), 2);
    }

    #[test]
    fn split_utf8_waits_for_rest() {
        let bytes = "🙂".as_bytes();
        let mut p = Parser::new();
        let mut out = Vec::new();
        p.feed(&bytes[..2], &mut out);
        assert!(out.is_empty() && p.has_pending());
        p.feed(&bytes[2..], &mut out);
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn invalid_utf8_is_other() {
        assert_eq!(
            parse(b"\xffa"),
            vec![
                InputEvent::Other(vec![0xff]),
                InputEvent::Key { key: Key::Char('a'), mods: NONE, raw: vec![b'a'] },
            ]
        );
        // Lead byte followed by a non-continuation byte.
        let evs = parse(b"\xe2a");
        assert_eq!(evs[0], InputEvent::Other(vec![0xe2]));
        assert_eq!(evs.len(), 2);
    }

    #[test]
    fn paste_split_across_three_feeds() {
        let text = "line one\nline 🙂 two\x1b[31m\r\nend";
        let mut full = b"\x1b[200~".to_vec();
        full.extend_from_slice(text.as_bytes());
        full.extend_from_slice(b"\x1b[201~");
        // Split inside the content (mid-emoji) and inside the end marker.
        let a = full.iter().position(|&b| b == 0xf0).unwrap() + 2;
        let b = full.len() - 3;
        let mut p = Parser::new();
        let mut out = Vec::new();
        p.feed(&full[..a], &mut out);
        assert!(out.is_empty());
        p.flush(&mut out);
        assert!(out.is_empty(), "flush must not cut a paste short");
        p.feed(&full[a..b], &mut out);
        assert!(out.is_empty());
        p.feed(&full[b..], &mut out);
        assert_eq!(out, vec![InputEvent::Paste { text: text.to_string(), raw: full }]);
        assert!(!p.has_pending());
    }

    #[test]
    fn paste_followed_by_more_input() {
        let evs = parse(b"\x1b[200~hi\x1b[201~x");
        assert_eq!(evs.len(), 2);
        assert!(matches!(&evs[0], InputEvent::Paste { text, .. } if text == "hi"));
        assert!(matches!(evs[1], InputEvent::Key { key: Key::Char('x'), .. }));
    }

    #[test]
    fn sgr_mouse() {
        let m = mouse(b"\x1b[<0;10;5M");
        assert_eq!(m.kind, MouseKind::Press(MouseButton::Left));
        assert_eq!((m.col, m.row), (9, 4));
        assert_eq!(mouse(b"\x1b[<0;10;5m").kind, MouseKind::Release(MouseButton::Left));
        assert_eq!(mouse(b"\x1b[<1;1;1M").kind, MouseKind::Press(MouseButton::Middle));
        assert_eq!(mouse(b"\x1b[<2;1;1M").kind, MouseKind::Press(MouseButton::Right));
        assert_eq!(mouse(b"\x1b[<2;1;1m").kind, MouseKind::Release(MouseButton::Right));
        assert_eq!(mouse(b"\x1b[<32;11;5M").kind, MouseKind::Drag(MouseButton::Left));
        assert_eq!(mouse(b"\x1b[<34;11;5M").kind, MouseKind::Drag(MouseButton::Right));
        assert_eq!(mouse(b"\x1b[<35;11;5M").kind, MouseKind::Move);
        assert_eq!(mouse(b"\x1b[<64;3;3M").kind, MouseKind::WheelUp);
        assert_eq!(mouse(b"\x1b[<65;3;3M").kind, MouseKind::WheelDown);
        let m = mouse(b"\x1b[<92;3;3M");
        assert_eq!(m.kind, MouseKind::WheelUp);
        assert_eq!(m.mods, Mods { shift: true, alt: true, ctrl: true });
        assert_eq!(mouse(b"\x1b[<16;3;3M").mods, CTRL);
        assert_eq!(mouse(b"\x1b[<8;3;3M").mods, ALT);
        assert_eq!(mouse(b"\x1b[<4;3;3M").mods, SHIFT);
        assert_eq!(mouse(b"\x1b[<0;300;200M").col, 299);
    }

    #[test]
    fn legacy_mouse() {
        let m = mouse(&[0x1b, b'[', b'M', 32, 32 + 10, 32 + 5]);
        assert_eq!(m.kind, MouseKind::Press(MouseButton::Left));
        assert_eq!((m.col, m.row), (9, 4));
        let m = mouse(&[0x1b, b'[', b'M', 35, 33, 33]);
        assert_eq!(m.kind, MouseKind::Release(MouseButton::Left));
        let m = mouse(&[0x1b, b'[', b'M', 32 + 65, 33, 33]);
        assert_eq!(m.kind, MouseKind::WheelDown);
        // Incomplete legacy report stays pending.
        let mut p = Parser::new();
        let mut out = Vec::new();
        p.feed(&[0x1b, b'[', b'M', 32], &mut out);
        assert!(out.is_empty() && p.has_pending());
    }

    #[test]
    fn unknown_sequences_are_other() {
        assert_eq!(parse(b"\x1b[99X"), vec![InputEvent::Other(b"\x1b[99X".to_vec())]);
        assert_eq!(parse(b"\x1b[?62;4c"), vec![InputEvent::Other(b"\x1b[?62;4c".to_vec())]);
        assert_eq!(parse(b"\x1b[201~"), vec![InputEvent::Other(b"\x1b[201~".to_vec())]);
        assert_eq!(parse(b"\x1bOZ"), vec![InputEvent::Other(b"\x1bOZ".to_vec())]);
    }

    #[test]
    fn osc_and_dcs_until_terminator() {
        let evs = parse(b"\x1b]11;rgb:0000/0000/0000\x07a");
        assert_eq!(evs[0], InputEvent::Other(b"\x1b]11;rgb:0000/0000/0000\x07".to_vec()));
        assert_eq!(evs.len(), 2);
        let evs = parse(b"\x1bP1$r0m\x1b\\");
        assert_eq!(evs, vec![InputEvent::Other(b"\x1bP1$r0m\x1b\\".to_vec())]);
        // Unterminated: pending until flush.
        let mut p = Parser::new();
        let mut out = Vec::new();
        p.feed(b"\x1b]11;abc", &mut out);
        assert!(out.is_empty() && p.has_pending());
    }

    fn mixed_input() -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(b"hello \x1b[A\x1b[1;5C\x1b[5;2~\x1bOP\x1b1");
        v.extend_from_slice("🙂👍🏽🇧🇩 বাংলায়".as_bytes());
        v.extend_from_slice(b"\r\t\x7f\x03\x1b[Z\x1b[I\x1b[O");
        v.extend_from_slice(b"\x1b[<0;10;5M\x1b[<64;3;3M\x1b[<0;10;5m");
        v.extend_from_slice(&[0x1b, b'[', b'M', 32, 40, 40]);
        v.extend_from_slice("\x1b[200~multi\nline 🙂 \x1b[31m paste\x1b[201~".as_bytes());
        v.extend_from_slice(b"\x1b]0;title\x07\x1b[99X\xff end\x1b[3~");
        v
    }

    #[test]
    fn concatenated_raw_equals_input() {
        let input = mixed_input();
        let evs = parse(&input);
        let joined: Vec<u8> = evs.iter().flat_map(raw_of).collect();
        assert_eq!(joined, input);
    }

    #[test]
    fn byte_by_byte_matches_single_feed() {
        let input = mixed_input();
        let whole = parse(&input);
        let mut p = Parser::new();
        let mut out = Vec::new();
        for b in &input {
            p.feed(std::slice::from_ref(b), &mut out);
        }
        p.flush(&mut out);
        assert_eq!(out, whole);
    }

    #[test]
    fn every_split_point_matches_single_feed() {
        let input = mixed_input();
        let whole = parse(&input);
        for cut in 0..=input.len() {
            let mut p = Parser::new();
            let mut out = Vec::new();
            p.feed(&input[..cut], &mut out);
            p.feed(&input[cut..], &mut out);
            p.flush(&mut out);
            assert_eq!(out, whole, "split at {cut}");
        }
    }
}
