//! Drawing the Codebreaker board: ten guess rows, the code being entered, the palette.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use super::rules::{Code, MAX_GUESSES, PEGS};
use super::{Codebreaker, Mode, Phase};
use crate::draw;
use crate::game::Outcome;
use crate::pal;

/// Each colour is a palette colour plus its own shape, so pegs stay apart without colour.
const GLYPHS: [&str; 8] = ["●", "■", "▲", "◆", "★", "▼", "♥", "♠"];
const COLOURS: [Color; 8] = [
    pal::ACCENT,
    pal::WARN,
    pal::DANGER,
    pal::INFO,
    pal::TEXT,
    pal::ACCENT_DIM,
    pal::MUTED,
    pal::TEXT_2,
];

fn style(fg: Color) -> Style {
    Style::new().fg(fg).bg(pal::BG_BAR)
}

fn peg(buf: &mut Buffer, r: Rect, x: u16, y: u16, c: Option<u8>, bg: Color) {
    let (sym, fg) = match c {
        Some(c) => (GLYPHS[(c & 7) as usize], COLOURS[(c & 7) as usize]),
        None => ("·", pal::LINE),
    };
    draw::put(buf, r, x, y, sym, Style::new().fg(fg).bg(bg));
}

fn code_row(buf: &mut Buffer, r: Rect, x: u16, y: u16, code: &Code) {
    for (i, &c) in code.iter().enumerate() {
        peg(buf, r, x + i as u16 * 2, y, Some(c), pal::BG_BAR);
    }
}

pub fn draw(g: &Codebreaker, buf: &mut Buffer, area: Rect) {
    let (ow, oh) = (40, MAX_GUESSES as u16 + 6);
    if draw::too_small(buf, area, ow, oh) {
        return;
    }
    let outer = draw::centered(area, ow, oh);
    let title = if g.mode == Mode::You {
        "codebreaker · you guess"
    } else {
        "codebreaker · bot guesses"
    };
    draw::frame(buf, outer, Some(title));
    let inner = Rect::new(outer.x + 1, outer.y + 1, outer.width - 2, outer.height - 2);
    draw::fill(buf, inner, ' ', Style::new().bg(pal::BG_BAR));
    let x0 = inner.x + 2;

    for row in 0..MAX_GUESSES {
        let y = inner.y + row as u16;
        draw::put(
            buf,
            inner,
            x0,
            y,
            &format!("{:>2}", row + 1),
            style(pal::MUTED),
        );
        match g.guesses.get(row) {
            Some((code, fb)) => {
                code_row(buf, inner, x0 + 4, y, code);
                let (b, w) = (fb.0 as usize, fb.1 as usize);
                for i in 0..PEGS {
                    let (sym, col) = if i < b {
                        ("●", pal::TEXT)
                    } else if i < b + w {
                        ("○", pal::TEXT_2)
                    } else {
                        ("·", pal::LINE)
                    };
                    draw::put(buf, inner, x0 + 14 + i as u16, y, sym, style(col));
                }
            }
            None => {
                for i in 0..PEGS as u16 {
                    peg(buf, inner, x0 + 4 + i * 2, y, None, pal::BG_BAR);
                }
            }
        }
    }

    let yi = inner.y + MAX_GUESSES as u16 + 1;
    let editing = g.phase == Phase::Setup || (g.mode == Mode::You && g.phase == Phase::Play);
    if editing {
        draw::put(buf, inner, x0, yi, "▸", style(pal::ACCENT));
        for i in 0..PEGS {
            let bg = if i == g.pos { pal::SELECT } else { pal::BG_BAR };
            let x = x0 + 4 + i as u16 * 2;
            draw::put(buf, inner, x, yi, " ", Style::new().bg(bg));
            peg(buf, inner, x, yi, g.cur[i], bg);
        }
    } else if g.phase == Phase::Done || g.mode == Mode::Bot {
        let label = if g.mode == Mode::Bot { "you" } else { "code" };
        draw::put(buf, inner, x0, yi, label, style(pal::MUTED));
        code_row(buf, inner, x0 + 4, yi, &g.secret);
    }

    let yp = yi + 1;
    for c in 0..g.colours {
        let x = x0 + c as u16 * 5;
        draw::put(buf, inner, x, yp, &format!("{}", c + 1), style(pal::MUTED));
        peg(buf, inner, x + 1, yp, Some(c), pal::BG_BAR);
    }

    let ym = yp + 1;
    if g.mode == Mode::You && g.phase == Phase::Play && g.revealed.iter().any(|r| *r) {
        draw::put(buf, inner, x0, ym, "hint", style(pal::WARN));
        for i in 0..PEGS {
            let c = g.revealed[i].then_some(g.secret[i]);
            peg(buf, inner, x0 + 6 + i as u16 * 2, ym, c, pal::BG_BAR);
        }
        let left = format!("{} left (h)", g.hints_left);
        draw::put(buf, inner, x0 + 16, ym, &left, style(pal::MUTED));
    } else {
        let (msg, color) = message(g);
        draw::put(buf, inner, x0, ym, &msg, style(color));
    }
}

fn message(g: &Codebreaker) -> (String, Color) {
    match (g.mode, g.phase, g.result) {
        (Mode::You, _, Some(Outcome::Won)) => (
            format!("cracked in {} · enter: new round", g.guesses.len()),
            pal::ACCENT,
        ),
        (Mode::You, _, Some(_)) => ("out of guesses · enter: new round".to_string(), pal::DANGER),
        (Mode::Bot, _, Some(_)) => (
            format!("bot cracked it in {} · enter: again", g.guesses.len()),
            pal::ACCENT,
        ),
        (Mode::Bot, Phase::Setup, _) => ("set your code, enter locks it".to_string(), pal::MUTED),
        (Mode::Bot, _, _) => (
            format!("bot thinking · {} possible", g.cands.len()),
            pal::INFO,
        ),
        (Mode::You, _, _) if g.hints_left > 0 => {
            (format!("{} hint(s) left (h)", g.hints_left), pal::MUTED)
        }
        _ => ("● right place  ○ wrong place".to_string(), pal::MUTED),
    }
}
