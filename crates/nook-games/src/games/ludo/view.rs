//! Ludo drawing: the 15×15 cross board (2 characters per cell) and the turn panel beside it.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

use super::rules::{HOME, NAMES, is_safe, ring_index};
use super::{Ludo, Phase};
use crate::draw;
use crate::pal;

const BOARD_W: u16 = 32;
const BOARD_H: u16 = 17;
const PANEL_W: u16 = 28;
const GAP: u16 = 3;

pub const COLORS: [Color; 4] = [pal::ACCENT, pal::WARN, pal::DANGER, pal::INFO];

/// The ring clockwise from player 0's start square, as (column, row) on the 15×15 grid.
const RING: [(u8, u8); 52] = [
    (1, 6),
    (2, 6),
    (3, 6),
    (4, 6),
    (5, 6),
    (6, 5),
    (6, 4),
    (6, 3),
    (6, 2),
    (6, 1),
    (6, 0),
    (7, 0),
    (8, 0),
    (8, 1),
    (8, 2),
    (8, 3),
    (8, 4),
    (8, 5),
    (9, 6),
    (10, 6),
    (11, 6),
    (12, 6),
    (13, 6),
    (14, 6),
    (14, 7),
    (14, 8),
    (13, 8),
    (12, 8),
    (11, 8),
    (10, 8),
    (9, 8),
    (8, 9),
    (8, 10),
    (8, 11),
    (8, 12),
    (8, 13),
    (8, 14),
    (7, 14),
    (6, 14),
    (6, 13),
    (6, 12),
    (6, 11),
    (6, 10),
    (6, 9),
    (5, 8),
    (4, 8),
    (3, 8),
    (2, 8),
    (1, 8),
    (0, 8),
    (0, 7),
    (0, 6),
];

/// Corner of each player's 6×6 yard.
const YARD: [(u8, u8); 4] = [(0, 0), (9, 0), (9, 9), (0, 9)];

/// Cell of a home column square: `k` 0..=4 for positions 51..=55, 5 for the home cell.
fn column_cell(p: usize, k: u8) -> (u8, u8) {
    match p {
        0 => (1 + k, 7),
        1 => (7, 1 + k),
        2 => (13 - k, 7),
        _ => (7, 13 - k),
    }
}

/// Grid cell of a token of player `p` at `pos`. `t` picks the yard spot.
pub fn cell_of(p: usize, t: usize, pos: i8) -> (u8, u8) {
    if pos < 0 {
        let (x, y) = YARD[p];
        return (x + 2 + (t as u8 % 2) * 2, y + 2 + (t as u8 / 2) * 2);
    }
    match ring_index(p, pos) {
        Some(r) => RING[r],
        None => column_cell(p, (pos - 51) as u8),
    }
}

fn pips(n: u8) -> [[bool; 3]; 3] {
    let on = |a: &[(usize, usize)]| {
        let mut g = [[false; 3]; 3];
        for &(r, c) in a {
            g[r][c] = true;
        }
        g
    };
    match n {
        1 => on(&[(1, 1)]),
        2 => on(&[(0, 0), (2, 2)]),
        3 => on(&[(0, 0), (1, 1), (2, 2)]),
        4 => on(&[(0, 0), (0, 2), (2, 0), (2, 2)]),
        5 => on(&[(0, 0), (0, 2), (1, 1), (2, 0), (2, 2)]),
        6 => on(&[(0, 0), (0, 2), (1, 0), (1, 2), (2, 0), (2, 2)]),
        _ => [[false; 3]; 3],
    }
}

/// One drawn board cell: two characters with their own styles.
#[derive(Clone, Copy)]
struct Glyph {
    s: [(&'static str, Style); 2],
}

fn plain(text: &'static str, st: Style) -> Glyph {
    Glyph { s: [(text, st), ("", st)] }
}

impl Ludo {
    pub(super) fn render(&self, buf: &mut Buffer, area: Rect) {
        let total_w = BOARD_W + GAP + PANEL_W;
        if draw::too_small(buf, area, total_w, BOARD_H) {
            return;
        }
        let whole = draw::centered(area, total_w, BOARD_H);
        let board = Rect::new(whole.x, whole.y, BOARD_W, BOARD_H);
        draw::frame(buf, board, None);
        let inner = Rect::new(board.x + 1, board.y + 1, BOARD_W - 2, BOARD_H - 2);
        draw::fill(buf, inner, ' ', Style::new().bg(pal::BG_BAR));
        self.draw_cells(buf, inner);
        let panel = Rect::new(board.right() + GAP, whole.y, PANEL_W, BOARD_H);
        self.draw_panel(buf, panel);
    }

    fn draw_cells(&self, buf: &mut Buffer, inner: Rect) {
        let mut grid: [[Option<Glyph>; 15]; 15] = [[None; 15]; 15];
        let bg = |c: Color| Style::new().bg(c);
        // Yards and the centre.
        for (p, &(yx, yy)) in YARD.iter().enumerate() {
            for dy in 0..6 {
                for dx in 0..6 {
                    grid[(yy + dy) as usize][(yx + dx) as usize] =
                        Some(plain("  ", bg(pal::BG_PANE)));
                }
            }
            for t in 0..4 {
                let (x, y) = cell_of(p, t, -1);
                let spot = Style::new().fg(COLORS[p]).bg(pal::BG_PANE);
                grid[y as usize][x as usize] = Some(plain("○ ", spot));
            }
        }
        for y in 6..9 {
            for x in 6..9 {
                grid[y][x] = Some(plain("  ", bg(pal::BG_PANE)));
            }
        }
        grid[7][7] = Some(plain("⌂ ", Style::new().fg(pal::TEXT_2).bg(pal::BG_PANE)));
        // The ring: start squares, stars, home columns.
        for (i, &(x, y)) in RING.iter().enumerate() {
            let st = Style::new().fg(pal::MUTED).bg(pal::LINE);
            let g = match i {
                _ if i % 13 == 0 => plain("░░", Style::new().fg(COLORS[i / 13]).bg(pal::LINE)),
                _ if is_safe(i) => plain("✦ ", st),
                _ => plain("  ", st),
            };
            grid[y as usize][x as usize] = Some(g);
        }
        for (p, &color) in COLORS.iter().enumerate() {
            for k in 0..6 {
                let (x, y) = column_cell(p, k);
                grid[y as usize][x as usize] =
                    Some(plain("▒▒", Style::new().fg(color).bg(pal::LINE)));
            }
        }
        self.place_tokens(&mut grid);
        for (y, row) in grid.iter().enumerate() {
            for (x, g) in row.iter().enumerate() {
                let Some(g) = g else { continue };
                let (cx, cy) = (inner.x + x as u16 * 2, inner.y + y as u16);
                draw::put(buf, inner, cx, cy, g.s[0].0, g.s[0].1);
                if !g.s[1].0.is_empty() {
                    draw::put(buf, inner, cx + 1, cy, g.s[1].0, g.s[1].1);
                }
            }
        }
    }

    fn place_tokens(&self, grid: &mut [[Option<Glyph>; 15]; 15]) {
        let opts = self.human_options();
        let mut here: Vec<Vec<(usize, usize)>> = vec![Vec::new(); 225];
        for p in 0..4 {
            for t in 0..4 {
                let (x, y) = cell_of(p, t, self.tokens[p][t]);
                here[y as usize * 15 + x as usize].push((p, t));
            }
        }
        for (i, toks) in here.iter().enumerate().filter(|(_, v)| !v.is_empty()) {
            let style = |p: usize, t: usize| {
                let mut st = Style::new().fg(pal::BG_BAR).bg(COLORS[p]);
                if p == 0 && opts.contains(&t) {
                    st = st.add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
                }
                st
            };
            let digit = |t: usize| ["1", "2", "3", "4"][t];
            let (p0, t0) = toks[0];
            let at_home = self.tokens[p0][t0] == HOME;
            let g = if at_home {
                let n = toks.iter().filter(|&&(p, _)| p == p0).count();
                let label = ["✓", "✓✓", "✓✓✓", "✓✓✓✓"][n - 1];
                plain(label, Style::new().fg(pal::BG_BAR).bg(COLORS[p0]))
            } else if let Some(&(p1, t1)) = toks.iter().find(|&&(p, _)| p != p0) {
                Glyph { s: [(digit(t0), style(p0, t0)), (digit(t1), style(p1, t1))] }
            } else {
                let more = toks.len() > 1;
                Glyph {
                    s: [(digit(t0), style(p0, t0)), (if more { "+" } else { " " }, style(p0, t0))],
                }
            };
            grid[i / 15][i % 15] = Some(g);
        }
    }

    fn draw_panel(&self, buf: &mut Buffer, r: Rect) {
        let turn = self.turn as usize;
        let color = COLORS[turn];
        let head = match self.winner {
            Some(0) => "You won".to_string(),
            Some(w) => format!("{} won", NAMES[w as usize]),
            None if turn == 0 => "Your turn".to_string(),
            None => format!("{}'s turn", NAMES[turn]),
        };
        let st = |c: Color| Style::new().fg(c);
        draw::put(buf, r, r.x, r.y, &head, st(color).add_modifier(Modifier::BOLD));
        // The die.
        let edge = if self.die > 0 { color } else { pal::SELECT };
        let die = Rect::new(r.x, r.y + 2, 9, 5);
        let b = st(edge);
        draw::put(buf, r, die.x, die.y, "┌───────┐", b);
        draw::put(buf, r, die.x, die.bottom() - 1, "└───────┘", b);
        let face = pips(self.die);
        for (ri, row) in face.iter().enumerate() {
            let y = die.y + 1 + ri as u16;
            draw::put(buf, r, die.x, y, "│", b);
            draw::put(buf, r, die.right() - 1, y, "│", b);
            for (ci, &on) in row.iter().enumerate() {
                if on {
                    draw::put(buf, r, die.x + 2 + ci as u16 * 2, y, "●", st(pal::TEXT));
                }
            }
        }
        let opts = self.human_options();
        let (line, lc) = if self.winner.is_some() {
            ("press n for a new game".to_string(), pal::MUTED)
        } else if self.die > 0 {
            (format!("{} rolled {}", NAMES[turn], self.die), color)
        } else if turn == 0 {
            ("press space to roll".to_string(), pal::TEXT_2)
        } else {
            (format!("{} is rolling…", NAMES[turn]), pal::MUTED)
        };
        draw::put(buf, r, r.x, r.y + 7, &line, st(lc));
        if self.phase == Phase::Pick && !opts.is_empty() {
            let nums: Vec<String> = opts.iter().map(|t| (t + 1).to_string()).collect();
            let list = match nums.len() {
                1 => nums[0].clone(),
                n => format!("{} or {}", nums[..n - 1].join(", "), nums[n - 1]),
            };
            draw::put(buf, r, r.x, r.y + 8, &format!("Pick a token: {list}"), st(pal::TEXT_2));
        }
        let shown = self.log.len().min(6);
        for (i, e) in self.log[self.log.len() - shown..].iter().rev().enumerate() {
            let y = r.y + 10 + i as u16;
            let name = NAMES[e.p as usize];
            draw::put(buf, r, r.x, y, name, st(COLORS[e.p as usize]));
            let x = r.x + name.chars().count() as u16;
            draw::put(buf, r, x, y, &format!(" {}", e.text), st(pal::MUTED));
        }
    }
}
