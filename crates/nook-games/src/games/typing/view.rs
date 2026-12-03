//! Drawing for the typing race: two progress bars, then the text with errors highlighted.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use super::text::wrap;
use super::{Typing, accuracy};
use crate::draw;
use crate::game::Outcome;
use crate::pal;

const MIN_W: u16 = 44;

pub(super) fn draw(g: &Typing, buf: &mut Buffer, area: Rect) {
    if draw::too_small(buf, area, MIN_W, 12) {
        return;
    }
    let tw = (area.width as usize - 4).min(72);
    let chars: Vec<char> = g.text.chars().collect();
    let lines = wrap(&chars, tw);
    let h = lines.len() as u16 + 8;
    if draw::too_small(buf, area, MIN_W, h) {
        return;
    }
    let outer = draw::centered(area, tw as u16 + 4, h);
    draw::frame(buf, outer, Some("typing race"));
    let (x0, mut y) = (outer.x + 2, outer.y + 1);
    let len = chars.len().max(1);
    let bar_w = (tw.saturating_sub(30)).max(8);
    let you = format!("{} wpm · acc {}%", g.live_wpm(), accuracy(g.keys, g.errors));
    bar(buf, outer, (x0, y), "you", g.correct() as f64 / len as f64, bar_w, &you, pal::ACCENT);
    let bot = format!("{} wpm", g.bot_live_wpm());
    bar(buf, outer, (x0, y + 1), "bot", g.bot.pos as f64 / len as f64, bar_w, &bot, pal::INFO);
    y += 3;
    let typed: Vec<char> = g.typed.chars().collect();
    for &(s, e) in &lines {
        for i in s..e {
            let st = if i < typed.len() {
                if typed[i] == chars[i] {
                    Style::new().fg(pal::TEXT)
                } else {
                    Style::new().fg(pal::DANGER).bg(pal::LINE).add_modifier(Modifier::UNDERLINED)
                }
            } else if i == typed.len() && g.result.is_none() {
                Style::new().fg(pal::BG_BAR).bg(pal::ACCENT)
            } else {
                Style::new().fg(pal::MUTED)
            };
            let c = if chars[i] == ' ' && i < typed.len() && typed[i] != ' ' { '·' } else { chars[i] };
            let mut tmp = [0u8; 4];
            draw::put(buf, outer, x0 + (i - s) as u16, y, c.encode_utf8(&mut tmp), st);
        }
        y += 1;
    }
    y += 1;
    let (msg, color) = match g.result {
        Some(Outcome::Won) => (format!("you win · {} wpm · enter for a new text", g.you_wpm), pal::ACCENT),
        Some(_) => (format!("bot wins · {} wpm · enter for a new text", g.bot_wpm), pal::WARN),
        None if !g.started => ("start typing to begin the race".to_string(), pal::MUTED),
        None => (format!("wrong keys stay on the line · {} typed", g.typed.chars().count()), pal::MUTED),
    };
    draw::put(buf, outer, x0, y, &msg, Style::new().fg(color));
}

#[allow(clippy::too_many_arguments)]
fn bar(buf: &mut Buffer, clip: Rect, at: (u16, u16), name: &str, frac: f64, w: usize, info: &str, color: ratatui::style::Color) {
    let filled = ((frac.clamp(0.0, 1.0) * w as f64).round() as usize).min(w);
    draw::put(buf, clip, at.0, at.1, name, Style::new().fg(pal::MUTED));
    draw::put(buf, clip, at.0 + 4, at.1, &"█".repeat(filled), Style::new().fg(color));
    draw::put(buf, clip, at.0 + 4 + filled as u16, at.1, &"░".repeat(w - filled), Style::new().fg(pal::LINE));
    let tail = format!(" {:>3}%  {info}", (frac.clamp(0.0, 1.0) * 100.0).round() as u32);
    draw::put(buf, clip, at.0 + 4 + w as u16, at.1, &tail, Style::new().fg(pal::TEXT_2));
}
