//! Drawing the chess board, the move list and the status line.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use shakmaty::{Color, File, Piece, Position, Rank, Role, Square};

use super::{ChessGame, PROMOS, endpoints};
use crate::draw;
use crate::game::Outcome;
use crate::pal;

/// Cell sizes from large to small; the smallest one draws letters instead of glyphs.
const SIZES: [(u16, u16); 4] = [(6, 3), (4, 2), (3, 1), (2, 1)];
const PANEL_W: u16 = 18;

pub fn glyph(color: Color, role: Role) -> char {
    match (color, role) {
        (Color::White, Role::King) => '♔',
        (Color::White, Role::Queen) => '♕',
        (Color::White, Role::Rook) => '♖',
        (Color::White, Role::Bishop) => '♗',
        (Color::White, Role::Knight) => '♘',
        (Color::White, Role::Pawn) => '♙',
        (Color::Black, Role::King) => '♚',
        (Color::Black, Role::Queen) => '♛',
        (Color::Black, Role::Rook) => '♜',
        (Color::Black, Role::Bishop) => '♝',
        (Color::Black, Role::Knight) => '♞',
        (Color::Black, Role::Pawn) => '♟',
    }
}

fn letter(p: Piece) -> char {
    if p.color == Color::White { p.role.upper_char() } else { p.role.char() }
}

fn dims(cw: u16, ch: u16) -> (u16, u16) {
    (8 * cw + 2, 8 * ch + 1)
}

/// Text clipped to `w` characters.
fn put_w(buf: &mut Buffer, area: Rect, x: u16, y: u16, s: &str, st: Style, w: u16) {
    let t: String = s.chars().take(w as usize).collect();
    draw::put(buf, area, x, y, &t, st);
}

fn status_line(g: &ChessGame) -> (String, Style) {
    let calm = Style::new().fg(pal::TEXT_2);
    if let Some((o, why)) = g.over {
        let res = match o {
            Outcome::Won => "you win",
            Outcome::Lost => "bot wins",
            _ => "draw",
        };
        return (format!("{why} · {res} · enter: new game"), Style::new().fg(pal::WARN));
    }
    if g.promo.is_some() {
        let sel = g.promo.map_or(0, |p| p.idx);
        let opts: Vec<String> = PROMOS
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let c = glyph(Color::White, *r);
                if i == sel { format!("[{c}]") } else { format!(" {c} ") }
            })
            .collect();
        return (format!("promote {} q r b n", opts.concat()), Style::new().fg(pal::WARN));
    }
    let check = if g.pos.is_check() { " · check" } else { "" };
    if g.pos.turn() == Color::Black {
        (format!("bot is thinking…{check}"), Style::new().fg(pal::ACCENT_DIM))
    } else {
        (format!("your move{check}"), calm)
    }
}

pub fn draw(g: &ChessGame, buf: &mut Buffer, area: Rect) {
    let fits = |(cw, ch): (u16, u16), extra: u16| {
        let (w, h) = dims(cw, ch);
        w + extra <= area.width && h <= area.height
    };
    let with_panel = SIZES.iter().copied().find(|s| fits(*s, 1 + PANEL_W));
    let (cell, panel) = match with_panel {
        Some(s) => (s, true),
        None => match SIZES.iter().copied().find(|s| fits(*s, 0)) {
            Some(s) => (s, false),
            None => {
                let (w, h) = dims(2, 1);
                draw::too_small(buf, area, w, h);
                return;
            }
        },
    };
    let (cw, ch) = cell;
    let (bw, bh) = dims(cw, ch);
    let status_row = area.height > bh;
    let total_w = bw + if panel { 1 + PANEL_W } else { 0 };
    let total_h = bh + u16::from(status_row);
    let r = draw::centered(area, total_w, total_h);
    draw_board(g, buf, area, r.x, r.y, cw, ch);
    let (text, st) = status_line(g);
    if status_row {
        put_w(buf, area, r.x, r.y + bh, &text, st, total_w);
    }
    if panel {
        draw_panel(g, buf, area, r.x + bw + 1, r.y, bh, (!status_row).then_some((text, st)));
    }
}

fn draw_board(g: &ChessGame, buf: &mut Buffer, area: Rect, ox: u16, oy: u16, cw: u16, ch: u16) {
    let checked =
        if g.pos.is_check() && g.over.is_none() { g.pos.board().king_of(g.pos.turn()) } else { None };
    let targets: Vec<Square> = match (g.sel, g.promo) {
        (Some(s), None) => g.moves_from(s).iter().map(|m| endpoints(m).1).collect(),
        _ => Vec::new(),
    };
    let cursor = g.cursor_square();
    let muted = Style::new().fg(pal::MUTED);
    for row in 0..8u16 {
        let rank = 7 - row as u32;
        let y = oy + row * ch;
        draw::put(buf, area, ox, y + ch / 2, &(rank + 1).to_string(), muted);
        for file in 0..8u16 {
            let sq = Square::from_coords(File::new(file as u32), Rank::new(rank));
            let x = ox + 2 + file * cw;
            let piece = g.pos.board().piece_at(sq);
            let light = sq.is_light();
            let mut bg = if light { pal::LINE } else { pal::BG_BAR };
            let mut fg = match piece {
                Some(p) if p.color == Color::White => pal::TEXT,
                _ => pal::MUTED,
            };
            if g.last.is_some_and(|(a, b)| sq == a || sq == b) {
                bg = pal::ACCENT_DIM;
                fg = pal::TEXT;
            }
            if Some(sq) == g.sel {
                bg = pal::WARN;
                fg = pal::BG_BAR;
            }
            if Some(sq) == checked {
                bg = pal::DANGER;
                fg = pal::BG_BAR;
            }
            if sq == cursor {
                bg = pal::ACCENT;
                fg = pal::BG_BAR;
            }
            let capture_target = piece.is_some() && targets.contains(&sq);
            if capture_target && sq != cursor {
                fg = pal::DANGER;
            }
            draw::fill(buf, Rect::new(x, y, cw, ch), ' ', Style::new().bg(bg));
            let (gx, gy) = (x + (cw - 1) / 2, y + ch / 2);
            let style = Style::new().fg(fg).bg(bg).add_modifier(Modifier::BOLD);
            if let Some(p) = piece {
                let s = if cw >= 3 { glyph(p.color, p.role) } else { letter(p) };
                draw::put(buf, area, gx, gy, &s.to_string(), style);
            } else if targets.contains(&sq) {
                let dot = Style::new().fg(if sq == cursor { pal::BG_BAR } else { pal::ACCENT }).bg(bg);
                draw::put(buf, area, gx, gy, "•", dot);
            }
        }
    }
    let fy = oy + 8 * ch;
    for file in 0..8u16 {
        let c = File::new(file as u32).char().to_string();
        draw::put(buf, area, ox + 2 + file * cw + (cw - 1) / 2, fy, &c, muted);
    }
}

fn draw_panel(
    g: &ChessGame,
    buf: &mut Buffer,
    area: Rect,
    x: u16,
    y: u16,
    h: u16,
    status: Option<(String, Style)>,
) {
    draw::put(buf, area, x, y, "MOVES", Style::new().fg(pal::MUTED));
    let rows = h.saturating_sub(if status.is_some() { 4 } else { 3 }) as usize;
    let lines: Vec<(String, bool)> = g
        .sans
        .chunks(2)
        .enumerate()
        .map(|(i, c)| {
            let text = format!("{:>2}. {:<7}{}", i + 1, c[0], c.get(1).map_or("", |s| s));
            (text, i * 2 + c.len() == g.sans.len())
        })
        .collect();
    let skip = lines.len().saturating_sub(rows);
    for (i, (text, latest)) in lines.iter().skip(skip).enumerate() {
        let st = Style::new().fg(if *latest { pal::TEXT } else { pal::TEXT_2 });
        put_w(buf, area, x, y + 1 + i as u16, text, st, PANEL_W);
    }
    let took = |v: &[Role]| -> String {
        let mut v = v.to_vec();
        v.sort_by_key(|r| std::cmp::Reverse(*r as u8));
        v.iter().map(|r| glyph(Color::Black, *r)).collect()
    };
    let base = y + h - 1;
    let cap = format!("you {}", took(&g.cap_you));
    let cap2 = format!("bot {}", took(&g.cap_bot));
    let tight = status.is_some();
    put_w(buf, area, x, base - 1 - u16::from(tight), &cap, Style::new().fg(pal::TEXT_2), PANEL_W);
    put_w(buf, area, x, base - u16::from(tight), &cap2, Style::new().fg(pal::TEXT_2), PANEL_W);
    if let Some((t, st)) = status {
        put_w(buf, area, x, base, &t, st, PANEL_W);
    }
}
