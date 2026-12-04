//! Terminal query replies.
//!
//! Programs inside the pane (and ConPTY itself) ask the terminal questions and wait for
//! the answer. The reader thread feeds every chunk through a [`Scanner`] and writes
//! [`reply`] back for each query found. The scanner keeps its state between chunks, so
//! a query split across two reads is still found.
//!
//! Deliberately unanswered: kitty keyboard (`CSI ? u`) and `OSC 7501;?`, so programs fall
//! back to plain input. `CSI ? 6n` (DECXCPR) is ignored too: nothing we run asks for it.

/// A query we know how to answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Query {
    /// `CSI 6n`: cursor position report.
    CursorPosition,
    /// `CSI 5n`: device status ("OK").
    DeviceStatus,
    /// `CSI c` / `CSI 0c`: primary device attributes.
    PrimaryDA,
    /// `CSI > q` / `CSI > 0 q`: terminal name and version.
    XtVersion,
    /// `OSC 10;?`: default foreground colour.
    FgColor,
    /// `OSC 11;?`: default background colour.
    BgColor,
}

#[derive(Debug)]
enum State {
    Ground,
    Esc,
    Csi(Vec<u8>),
    /// `overflow` is set once the body outgrew `MAX_OSC`; it can no longer match a query.
    Osc { buf: Vec<u8>, overflow: bool },
    OscEsc { buf: Vec<u8>, overflow: bool },
}

const MAX_CSI: usize = 16;
const MAX_OSC: usize = 32;

/// Streaming query finder. Feed it every chunk, in order.
#[derive(Debug)]
pub struct Scanner {
    state: State,
}

impl Default for Scanner {
    fn default() -> Self {
        Self::new()
    }
}

impl Scanner {
    pub fn new() -> Self {
        Self { state: State::Ground }
    }

    /// Returns the queries completed by `bytes`, in order.
    pub fn scan(&mut self, bytes: &[u8]) -> Vec<Query> {
        let mut found = Vec::new();
        for &b in bytes {
            self.step(b, &mut found);
        }
        found
    }

    fn step(&mut self, b: u8, found: &mut Vec<Query>) {
        // CAN and SUB abort any sequence.
        if b == 0x18 || b == 0x1a {
            self.state = State::Ground;
            return;
        }
        match std::mem::replace(&mut self.state, State::Ground) {
            State::Ground => {
                if b == 0x1b {
                    self.state = State::Esc;
                }
            }
            State::Esc => match b {
                b'[' => self.state = State::Csi(Vec::new()),
                b']' => self.state = State::Osc { buf: Vec::new(), overflow: false },
                0x1b => self.state = State::Esc,
                _ => {}
            },
            State::Csi(mut buf) => match b {
                0x20..=0x3f => {
                    // Too long to be one of ours: drop back to ground.
                    if buf.len() < MAX_CSI {
                        buf.push(b);
                        self.state = State::Csi(buf);
                    }
                }
                0x40..=0x7e => {
                    if let Some(q) = csi_query(&buf, b) {
                        found.push(q);
                    }
                }
                0x1b => self.state = State::Esc,
                _ => {}
            },
            State::Osc { mut buf, mut overflow } => match b {
                0x07 => finish_osc(&buf, overflow, found),
                0x1b => self.state = State::OscEsc { buf, overflow },
                _ => {
                    if buf.len() < MAX_OSC {
                        buf.push(b);
                    } else {
                        overflow = true;
                    }
                    self.state = State::Osc { buf, overflow };
                }
            },
            State::OscEsc { buf, overflow } => match b {
                b'\\' => finish_osc(&buf, overflow, found),
                0x1b => self.state = State::Esc,
                // ESC then something else: the OSC was cut off, this starts a new sequence.
                b'[' => self.state = State::Csi(Vec::new()),
                b']' => self.state = State::Osc { buf: Vec::new(), overflow: false },
                _ => {}
            },
        }
    }
}

fn csi_query(params: &[u8], fin: u8) -> Option<Query> {
    match (params, fin) {
        (b"6", b'n') => Some(Query::CursorPosition),
        (b"5", b'n') => Some(Query::DeviceStatus),
        (b"" | b"0", b'c') => Some(Query::PrimaryDA),
        (b">" | b">0", b'q') => Some(Query::XtVersion),
        _ => None,
    }
}

fn finish_osc(buf: &[u8], overflow: bool, found: &mut Vec<Query>) {
    if overflow {
        return;
    }
    match buf {
        b"10;?" => found.push(Query::FgColor),
        b"11;?" => found.push(Query::BgColor),
        _ => {}
    }
}

/// Bytes to write back to the program. `cursor` is the parser cursor, 0-based (row, col).
pub fn reply(q: Query, cursor: (u16, u16)) -> Vec<u8> {
    match q {
        Query::CursorPosition => format!("\x1b[{};{}R", cursor.0 + 1, cursor.1 + 1).into_bytes(),
        Query::DeviceStatus => b"\x1b[0n".to_vec(),
        Query::PrimaryDA => b"\x1b[?62;22c".to_vec(),
        Query::XtVersion => format!("\x1bP>|nook {}\x1b\\", env!("CARGO_PKG_VERSION")).into_bytes(),
        // Palette: text d3d8df, background 1a1f29 (PLAN.md section 5).
        Query::FgColor => b"\x1b]10;rgb:d3d3/d8d8/dfdf\x1b\\".to_vec(),
        Query::BgColor => b"\x1b]11;rgb:1a1a/1f1f/2929\x1b\\".to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan_all(input: &[u8]) -> Vec<Query> {
        Scanner::new().scan(input)
    }

    /// Same input fed one byte at a time must give the same answer.
    fn scan_split(input: &[u8]) -> Vec<Query> {
        let mut s = Scanner::new();
        input.iter().flat_map(|b| s.scan(&[*b])).collect()
    }

    fn check(input: &[u8], want: &[Query]) {
        assert_eq!(scan_all(input), want, "whole: {input:?}");
        assert_eq!(scan_split(input), want, "split: {input:?}");
    }

    #[test]
    fn each_query() {
        check(b"\x1b[6n", &[Query::CursorPosition]);
        check(b"\x1b[5n", &[Query::DeviceStatus]);
        check(b"\x1b[c", &[Query::PrimaryDA]);
        check(b"\x1b[0c", &[Query::PrimaryDA]);
        check(b"\x1b[>0q", &[Query::XtVersion]);
        check(b"\x1b[>q", &[Query::XtVersion]);
        check(b"\x1b]10;?\x07", &[Query::FgColor]);
        check(b"\x1b]10;?\x1b\\", &[Query::FgColor]);
        check(b"\x1b]11;?\x07", &[Query::BgColor]);
        check(b"\x1b]11;?\x1b\\", &[Query::BgColor]);
    }

    #[test]
    fn mixed_with_output() {
        check(
            b"hello \x1b[1;31mred\x1b[0m\x1b[6n world\x1b]0;title\x07\x1b[>0q\x1b[?u\x1b]11;?\x07 end",
            &[Query::CursorPosition, Query::XtVersion, Query::BgColor],
        );
        check(b"\x1b[6n\x1b[6n", &[Query::CursorPosition, Query::CursorPosition]);
    }

    #[test]
    fn split_across_chunks() {
        let mut s = Scanner::new();
        assert!(s.scan(b"abc\x1b").is_empty());
        assert!(s.scan(b"[").is_empty());
        assert_eq!(s.scan(b"6n tail"), vec![Query::CursorPosition]);
        assert!(s.scan(b"\x1b]1").is_empty());
        assert!(s.scan(b"1;?\x1b").is_empty());
        assert_eq!(s.scan(b"\\"), vec![Query::BgColor]);
    }

    #[test]
    fn no_false_positives() {
        check(b"\x1b[16n", &[]);
        check(b"\x1b[;6n", &[]);
        check(b"plain text 6n and [6n and c", &[]);
        check(b"6n", &[]);
        check(b"\x1b[?6n", &[]); // DECXCPR: ignored on purpose
        check(b"\x1b[?u", &[]); // kitty keyboard: unanswered on purpose
        check(b"\x1b]7501;?\x07", &[]);
        check(b"\x1b]110;?\x07", &[]);
        check(b"\x1b]10;rgb:ffff/ffff/ffff\x07", &[]);
        check(b"\x1b[1;2c", &[]);
        check(b"\x1b[>1q", &[]);
        check(b"\x1b[ q", &[]);
    }

    #[test]
    fn aborted_and_overlong_sequences_recover() {
        // CAN aborts the CSI, a later query still works.
        check(b"\x1b[6\x18\x1b[6n", &[Query::CursorPosition]);
        // A new ESC inside a CSI restarts parsing.
        check(b"\x1b[6\x1b[5n", &[Query::DeviceStatus]);
        // An overlong OSC (a hyperlink, say) never matches and doesn't break what follows.
        let mut long = b"\x1b]10;?".to_vec();
        long.extend(std::iter::repeat_n(b'x', 100));
        long.extend_from_slice(b"\x07\x1b[6n");
        check(&long, &[Query::CursorPosition]);
    }

    #[test]
    fn replies() {
        assert_eq!(reply(Query::CursorPosition, (0, 0)), b"\x1b[1;1R");
        assert_eq!(reply(Query::CursorPosition, (4, 9)), b"\x1b[5;10R");
        assert_eq!(reply(Query::DeviceStatus, (0, 0)), b"\x1b[0n");
        assert_eq!(reply(Query::PrimaryDA, (0, 0)), b"\x1b[?62;22c");
        assert_eq!(
            reply(Query::XtVersion, (0, 0)),
            format!("\x1bP>|nook {}\x1b\\", env!("CARGO_PKG_VERSION")).into_bytes()
        );
        assert_eq!(reply(Query::FgColor, (0, 0)), b"\x1b]10;rgb:d3d3/d8d8/dfdf\x1b\\");
        assert_eq!(reply(Query::BgColor, (0, 0)), b"\x1b]11;rgb:1a1a/1f1f/2929\x1b\\");
    }
}
