//! Piece shapes and Super Rotation System (SRS) wall kicks. Coordinates are x right, y down.

use ratatui::style::Color;

use crate::pal;

/// Piece kinds in index order: I J L O S T Z.
pub const KINDS: u8 = 7;

pub fn color(kind: u8) -> Color {
    match kind {
        0 => pal::INFO,
        1 => pal::ACCENT_DIM,
        2 => pal::WARN,
        3 => pal::TEXT_2,
        4 => pal::ACCENT,
        5 => pal::MUTED,
        _ => pal::DANGER,
    }
}

/// Size of the (square) rotation box.
fn box_size(kind: u8) -> i32 {
    if kind == 0 { 4 } else { 3 }
}

/// Spawn orientation, inside the rotation box.
fn base(kind: u8) -> [(i32, i32); 4] {
    match kind {
        0 => [(0, 1), (1, 1), (2, 1), (3, 1)],
        1 => [(0, 0), (0, 1), (1, 1), (2, 1)],
        2 => [(2, 0), (0, 1), (1, 1), (2, 1)],
        3 => [(1, 0), (2, 0), (1, 1), (2, 1)],
        4 => [(1, 0), (2, 0), (0, 1), (1, 1)],
        5 => [(1, 0), (0, 1), (1, 1), (2, 1)],
        _ => [(0, 0), (1, 0), (1, 1), (2, 1)],
    }
}

/// The four cells of `kind` in rotation state `rot` (0..4, clockwise), relative to the box.
pub fn cells(kind: u8, rot: u8) -> [(i32, i32); 4] {
    let kind = kind.min(KINDS - 1);
    let mut c = base(kind);
    if kind == 3 {
        return c; // the square looks the same in every state
    }
    let n = box_size(kind);
    for _ in 0..rot % 4 {
        for p in c.iter_mut() {
            *p = (n - 1 - p.1, p.0);
        }
    }
    c
}

type Kicks = [[(i32, i32); 5]; 4];

// SRS tables are written y-up as in the guideline; `kicks` flips them to y-down.
// Index = the state we rotate from. Clockwise goes 0>1, 1>2, 2>3, 3>0.
const JLSTZ_CW: Kicks = [
    [(0, 0), (-1, 0), (-1, 1), (0, -2), (-1, -2)],
    [(0, 0), (1, 0), (1, -1), (0, 2), (1, 2)],
    [(0, 0), (1, 0), (1, 1), (0, -2), (1, -2)],
    [(0, 0), (-1, 0), (-1, -1), (0, 2), (-1, 2)],
];
// Counter-clockwise goes 0>3, 1>0, 2>1, 3>2.
const JLSTZ_CCW: Kicks = [
    [(0, 0), (1, 0), (1, 1), (0, -2), (1, -2)],
    [(0, 0), (1, 0), (1, -1), (0, 2), (1, 2)],
    [(0, 0), (-1, 0), (-1, 1), (0, -2), (-1, -2)],
    [(0, 0), (-1, 0), (-1, -1), (0, 2), (-1, 2)],
];
const I_CW: Kicks = [
    [(0, 0), (-2, 0), (1, 0), (-2, -1), (1, 2)],
    [(0, 0), (-1, 0), (2, 0), (-1, 2), (2, -1)],
    [(0, 0), (2, 0), (-1, 0), (2, 1), (-1, -2)],
    [(0, 0), (1, 0), (-2, 0), (1, -2), (-2, 1)],
];
const I_CCW: Kicks = [
    [(0, 0), (-1, 0), (2, 0), (-1, 2), (2, -1)],
    [(0, 0), (2, 0), (-1, 0), (2, 1), (-1, -2)],
    [(0, 0), (1, 0), (-2, 0), (1, -2), (-2, 1)],
    [(0, 0), (-2, 0), (1, 0), (-2, -1), (1, 2)],
];

/// The five offsets to try, in order, when rotating from state `rot` (y down).
pub fn kicks(kind: u8, rot: u8, cw: bool) -> [(i32, i32); 5] {
    if kind == 3 {
        return [(0, 0); 5];
    }
    let table = match (kind == 0, cw) {
        (true, true) => &I_CW,
        (true, false) => &I_CCW,
        (false, true) => &JLSTZ_CW,
        (false, false) => &JLSTZ_CCW,
    };
    table[(rot % 4) as usize].map(|(x, y)| (x, -y))
}
