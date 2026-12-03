//! Tycoon drawing: the 9×9 ring of squares (7×2 characters each) and, in the middle, whose turn
//! it is, the prompt, every player's cash and the roll log.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

use super::board::{Kind, SQUARE_COUNT, SQUARES, price, ring_xy};
use super::{NAMES, Phase, Tycoon};
use crate::draw;
use crate::pal;

const CELL_W: u16 = 7;
const CELL_H: u16 = 2;
const BOARD_W: u16 = CELL_W * 9 + 2;
const BOARD_H: u16 = CELL_H * 9 + 2;
const PLAYER_COLORS: [Color; 4] = [pal::ACCENT, pal::WARN, pal::DANGER, pal::INFO];
const GROUP_COLORS: [Color; 6] =
    [pal::INFO, pal::ACCENT, pal::WARN, pal::DANGER, pal::TEXT, pal::ACCENT_DIM];

fn name_color(i: usize) -> Color {
    match SQUARES[i].kind {
        Kind::Prop { group, .. } => GROUP_COLORS[group as usize % GROUP_COLORS.len()],
        Kind::Depot => pal::TEXT_2,
        Kind::Utility => pal::MUTED,
        Kind::Tax(_) => pal::WARN,
        Kind::Luck => pal::INFO,
        _ => pal::TEXT,
    }
}

fn houses_text(h: u8) -> String {
    match h {
        0 => String::new(),
        5 => "▲".to_string(),
        n => "▪".repeat(n as usize),
    }
}

impl Tycoon {
    pub(super) fn render(&self, buf: &mut Buffer, area: Rect) {
        if draw::too_small(buf, area, BOARD_W, BOARD_H) {
            return;
        }
        let board = draw::centered(area, BOARD_W, BOARD_H);
        draw::frame(buf, board, None);
        let inner = Rect::new(board.x + 1, board.y + 1, BOARD_W - 2, BOARD_H - 2);
        draw::fill(buf, inner, ' ', Style::new().bg(pal::BG_BAR));
        for i in 0..SQUARE_COUNT {
            self.draw_cell(buf, inner, i);
        }
        let mid = Rect::new(inner.x + CELL_W + 1, inner.y + CELL_H, CELL_W * 7 - 2, CELL_H * 7);
        self.draw_centre(buf, mid);
    }

    fn draw_cell(&self, buf: &mut Buffer, inner: Rect, i: usize) {
        let (cx, cy) = ring_xy(i);
        let (x, y) = (inner.x + cx * CELL_W, inner.y + cy * CELL_H);
        let cell = Rect::new(x, y, CELL_W, CELL_H);
        let bg = Style::new().bg(pal::BG_PANE);
        draw::fill(buf, cell, ' ', bg);
        let sq = SQUARES[i];
        draw::put(buf, cell, x, y, sq.name, bg.fg(name_color(i)));
        let second: (String, Color) = match sq.kind {
            Kind::Start => ("+200".to_string(), pal::MUTED),
            Kind::Lockup => ("visit".to_string(), pal::MUTED),
            Kind::Rest => ("free".to_string(), pal::MUTED),
            Kind::Arrest => ("lock up".to_string(), pal::MUTED),
            Kind::Tax(t) => (format!("pay {t}"), pal::MUTED),
            Kind::Luck => ("?".to_string(), pal::MUTED),
            _ if self.owner[i] < 0 => (format!("${}", price(i)), pal::MUTED),
            _ => (String::new(), pal::MUTED),
        };
        draw::put(buf, cell, x, y + 1, &second.0, bg.fg(second.1));
        if self.owner[i] >= 0 {
            let o = self.owner[i] as usize;
            draw::put(buf, cell, x, y + 1, "●", bg.fg(PLAYER_COLORS[o]));
            draw::put(buf, cell, x + 1, y + 1, &houses_text(self.houses[i]), bg.fg(pal::TEXT_2));
        }
        let here: Vec<usize> =
            (0..self.n()).filter(|&p| !self.out[p] && self.pos[p] as usize == i).collect();
        let slots = [(x + 6, y), (x + 5, y + 1), (x + 6, y + 1)];
        for (k, &p) in here.iter().take(3).enumerate() {
            let more = here.len() > 3 && k == 2;
            let sym = if more {
                "+"
            } else if self.turn as usize == p {
                "◆"
            } else {
                "●"
            };
            let st = bg.fg(PLAYER_COLORS[p]).add_modifier(Modifier::BOLD);
            draw::put(buf, cell, slots[k].0, slots[k].1, sym, st);
        }
    }

    /// The line telling the human what to do now.
    fn prompt(&self) -> (String, Color) {
        let p = self.turn as usize;
        if let Some(w) = self.winner {
            let text = if w == 0 {
                "You win · n for a new game".to_string()
            } else {
                format!("{} wins · n for a new game", NAMES[w as usize])
            };
            return (text, pal::TEXT);
        }
        if p != 0 {
            return (format!("{} is playing…", NAMES[p]), pal::MUTED);
        }
        match self.phase {
            Phase::Roll if self.jail[0] >= 0 => {
                ("space  roll for a double to leave the lockup".to_string(), pal::TEXT_2)
            }
            Phase::Roll => ("space  roll the dice".to_string(), pal::TEXT_2),
            Phase::Buy => {
                let i = self.pos[0] as usize;
                (format!("Buy {} for ${}?  b buy · s pass", SQUARES[i].name, price(i)), pal::TEXT_2)
            }
            Phase::Manage => ("enter  end turn".to_string(), pal::TEXT_2),
        }
    }

    /// Second prompt line while managing: building and trading options.
    fn options(&self) -> String {
        if !(self.human_turn() && self.phase == Phase::Manage) {
            return String::new();
        }
        if let Some(t) = self.trade {
            let i = t.sq as usize;
            let who = NAMES[self.owner[i].max(0) as usize];
            return format!(
                "offer ${} to {who} for {} · ↑↓ amount · y send · t next",
                t.offer, SQUARES[i].name
            );
        }
        let list = self.buildable(0);
        if let Some(&i) = list.get(self.pick as usize % list.len().max(1)) {
            return format!(
                "u build on {} (${}) · tab next · t trade",
                SQUARES[i].name,
                Self::house_cost(i)
            );
        }
        "t  trade for a street".to_string()
    }

    fn draw_centre(&self, buf: &mut Buffer, r: Rect) {
        let p = self.turn as usize;
        let st = |c: Color| Style::new().fg(c);
        let head = if self.winner.is_some() {
            "Game over".to_string()
        } else if p == 0 {
            "Your turn".to_string()
        } else {
            format!("{}'s turn", NAMES[p])
        };
        draw::put(buf, r, r.x, r.y, &head, st(PLAYER_COLORS[p]).add_modifier(Modifier::BOLD));
        let round = format!("round {}", self.round);
        draw::put(
            buf,
            r,
            r.right().saturating_sub(round.len() as u16),
            r.y,
            &round,
            st(pal::MUTED),
        );
        let (a, b) = self.dice;
        let dice = if a == 0 {
            "dice  – –".to_string()
        } else {
            format!("dice  {a} + {b} = {}{}", a + b, if a == b { " · double" } else { "" })
        };
        draw::put(buf, r, r.x, r.y + 1, &dice, st(pal::MUTED));
        let (text, color) = self.prompt();
        draw::put(buf, r, r.x, r.y + 2, &text, st(color));
        draw::put(buf, r, r.x, r.y + 3, &self.options(), st(pal::MUTED));
        let mine: Vec<&str> = self.color_prop(0).iter().map(|&i| SQUARES[i].name).collect();
        let owned = if mine.is_empty() {
            "yours: nothing yet".to_string()
        } else {
            format!("yours: {}", mine.join(" "))
        };
        draw::put(buf, r, r.x, r.y + 4, &owned, st(pal::TEXT_2));
        for q in 0..self.n() {
            let y = r.y + 5 + q as u16;
            let color = if self.out[q] { pal::MUTED } else { PLAYER_COLORS[q] };
            draw::put(buf, r, r.x, y, "●", st(color));
            draw::put(buf, r, r.x + 2, y, &format!("{:<6}", NAMES[q]), st(pal::TEXT_2));
            let cash =
                if self.out[q] { "bankrupt".to_string() } else { format!("${}", self.cash[q]) };
            draw::put(buf, r, r.x + 9, y, &format!("{cash:<9}"), st(pal::TEXT));
            let props = (0..SQUARE_COUNT).filter(|&i| self.owner[i] == q as i8).count();
            let sets = (0..6u8).filter(|&g| self.owns_set(q, g)).count();
            draw::put(
                buf,
                r,
                r.x + 19,
                y,
                &format!("{props} streets · {sets} sets"),
                st(pal::MUTED),
            );
            if self.jail[q] >= 0 && !self.out[q] {
                draw::put(buf, r, r.x + 38, y, "lockup", st(pal::WARN));
            }
        }
        let rows = self.log.len().min(5);
        for (k, e) in self.log[self.log.len() - rows..].iter().rev().enumerate() {
            let y = r.y + 9 + k as u16;
            let name = NAMES[e.p as usize];
            draw::put(buf, r, r.x, y, name, st(PLAYER_COLORS[e.p as usize]));
            draw::put(buf, r, r.x + name.len() as u16, y, &format!(" {}", e.text), st(pal::MUTED));
        }
    }
}
