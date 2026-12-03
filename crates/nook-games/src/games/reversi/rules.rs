//! Reversi on two bitboards. Bit `y * 8 + x`, `y = 0` is the top row. You are black (`you`,
//! moves first), the bot is white (`bot`). Helpers take `(me, opp)` so both sides share code.

pub const YOU: i8 = 1;
pub const BOT: i8 = -1;
/// A pass in the move history.
pub const PASS: u8 = 64;

const NOT_A: u64 = 0xFEFE_FEFE_FEFE_FEFE;
const NOT_H: u64 = 0x7F7F_7F7F_7F7F_7F7F;
pub const CORNERS: u64 = 0x8100_0000_0000_0081;

fn shift(b: u64, d: usize) -> u64 {
    match d {
        0 => (b << 1) & NOT_A,
        1 => (b >> 1) & NOT_H,
        2 => b << 8,
        3 => b >> 8,
        4 => (b << 9) & NOT_A,
        5 => (b << 7) & NOT_H,
        6 => (b >> 7) & NOT_A,
        _ => (b >> 9) & NOT_H,
    }
}

/// Bitboard of squares where `me` may play.
pub fn legal(me: u64, opp: u64) -> u64 {
    let empty = !(me | opp);
    let mut out = 0;
    for d in 0..8 {
        let mut t = shift(me, d) & opp;
        for _ in 0..5 {
            t |= shift(t, d) & opp;
        }
        out |= shift(t, d) & empty;
    }
    out
}

/// Discs flipped when `me` plays square `sq` (0 if it flips nothing).
pub fn flips(me: u64, opp: u64, sq: u8) -> u64 {
    let bit = 1u64 << sq;
    let mut out = 0;
    for d in 0..8 {
        let mut run = 0;
        let mut cur = shift(bit, d);
        while cur & opp != 0 {
            run |= cur;
            cur = shift(cur, d);
        }
        if cur & me != 0 {
            out |= run;
        }
    }
    out
}

/// Play `sq` for `me`; returns the new `(me, opp)`. The move must be legal.
pub fn play(me: u64, opp: u64, sq: u8) -> (u64, u64) {
    let f = flips(me, opp, sq);
    (me | f | (1u64 << sq), opp & !f)
}

/// `d3` style name: file `a..h`, row `1..8` from the top.
pub fn name(sq: u8) -> String {
    if sq == PASS {
        return "pass".to_string();
    }
    format!("{}{}", (b'a' + sq % 8) as char, sq / 8 + 1)
}

pub fn parse_square(s: &str) -> Option<u8> {
    if s == "pass" {
        return Some(PASS);
    }
    let b = s.as_bytes();
    if b.len() != 2 || !(b'a'..=b'h').contains(&b[0]) || !(b'1'..=b'8').contains(&b[1]) {
        return None;
    }
    Some((b[1] - b'1') * 8 + (b[0] - b'a'))
}

pub fn start() -> (u64, u64) {
    let sq = |x: u32, y: u32| 1u64 << (y * 8 + x);
    (sq(4, 3) | sq(3, 4), sq(3, 3) | sq(4, 4))
}

pub fn count(b: u64) -> i32 {
    b.count_ones() as i32
}
