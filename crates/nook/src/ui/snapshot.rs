//! Render a ratatui `Buffer` to a standalone HTML page with exact cell colors,
//! so a screen can be compared with `design/` in a browser (`nook dev snapshot`).
#![allow(dead_code)]

use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::theme::{BG_PANE, TEXT, hex};

/// Standard xterm 16 colors.
const ANSI16: [(u8, u8, u8); 16] = [
    (0x00, 0x00, 0x00),
    (0xcd, 0x00, 0x00),
    (0x00, 0xcd, 0x00),
    (0xcd, 0xcd, 0x00),
    (0x00, 0x00, 0xee),
    (0xcd, 0x00, 0xcd),
    (0x00, 0xcd, 0xcd),
    (0xe5, 0xe5, 0xe5),
    (0x7f, 0x7f, 0x7f),
    (0xff, 0x00, 0x00),
    (0x00, 0xff, 0x00),
    (0xff, 0xff, 0x00),
    (0x5c, 0x5c, 0xff),
    (0xff, 0x00, 0xff),
    (0x00, 0xff, 0xff),
    (0xff, 0xff, 0xff),
];

fn indexed(i: u8) -> (u8, u8, u8) {
    match i {
        0..=15 => ANSI16[i as usize],
        16..=231 => {
            let n = i - 16;
            let lvl = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            (lvl(n / 36), lvl((n / 6) % 6), lvl(n % 6))
        }
        232..=255 => {
            let v = 8 + 10 * (i - 232);
            (v, v, v)
        }
    }
}

/// Resolve any ratatui color to `#rrggbb`. `Reset` becomes `default`.
fn css(c: Color, default: Color) -> String {
    let rgb = |(r, g, b): (u8, u8, u8)| format!("#{r:02x}{g:02x}{b:02x}");
    match c {
        Color::Reset => hex(default),
        Color::Rgb(..) => hex(c),
        Color::Indexed(i) => rgb(indexed(i)),
        Color::Black => rgb(ANSI16[0]),
        Color::Red => rgb(ANSI16[1]),
        Color::Green => rgb(ANSI16[2]),
        Color::Yellow => rgb(ANSI16[3]),
        Color::Blue => rgb(ANSI16[4]),
        Color::Magenta => rgb(ANSI16[5]),
        Color::Cyan => rgb(ANSI16[6]),
        Color::Gray => rgb(ANSI16[7]),
        Color::DarkGray => rgb(ANSI16[8]),
        Color::LightRed => rgb(ANSI16[9]),
        Color::LightGreen => rgb(ANSI16[10]),
        Color::LightYellow => rgb(ANSI16[11]),
        Color::LightBlue => rgb(ANSI16[12]),
        Color::LightMagenta => rgb(ANSI16[13]),
        Color::LightCyan => rgb(ANSI16[14]),
        Color::White => rgb(ANSI16[15]),
    }
}

fn escape(s: &str, out: &mut String) {
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            // Outside the web font's subsets (box drawing, blocks, arrows): a fallback font
            // would draw it at another width, so pin it to one cell.
            c if (c as u32) > 0x24f && c.width() == Some(1) => {
                out.push_str("<span class=\"c\">");
                out.push(c);
                out.push_str("</span>");
            }
            c => out.push(c),
        }
    }
}

#[derive(PartialEq, Clone)]
struct RunStyle {
    fg: String,
    bg: String,
    bold: bool,
    dim: bool,
    underline: bool,
}

fn flush(out: &mut String, style: &Option<RunStyle>, text: &str, cells: u16) {
    let Some(s) = style else { return };
    if cells == 0 {
        return;
    }
    // Spans are inline-blocks of the full row height (CSS), so backgrounds meet between rows.
    out.push_str(&format!("<span style=\"color:{};background:{}", s.fg, s.bg));
    if s.bold {
        out.push_str(";font-weight:700");
    }
    if s.dim {
        out.push_str(";opacity:.6");
    }
    if s.underline {
        out.push_str(";text-decoration:underline");
    }
    out.push_str("\">");
    escape(text, out);
    out.push_str("</span>");
}

/// A standalone HTML page showing `buf` as 13 px / 20 px JetBrains Mono cells.
pub fn buffer_to_html(buf: &Buffer, title: &str) -> String {
    let area = buf.area;
    let mut body = String::new();
    for y in area.top()..area.bottom() {
        body.push_str("<div style=\"height:20px;line-height:20px;white-space:pre\">");
        let mut cur: Option<RunStyle> = None;
        let mut text = String::new();
        let mut cells = 0u16;
        let mut x = area.left();
        while x < area.right() {
            let cell = &buf[(x, y)];
            let sym = cell.symbol();
            let w = UnicodeWidthStr::width(sym).max(1) as u16;
            let mods = cell.modifier;
            let (mut fg, mut bg) = (css(cell.fg, TEXT), css(cell.bg, BG_PANE));
            if mods.contains(Modifier::REVERSED) {
                std::mem::swap(&mut fg, &mut bg);
            }
            let style = RunStyle {
                fg,
                bg,
                bold: mods.contains(Modifier::BOLD),
                dim: mods.contains(Modifier::DIM),
                underline: mods.contains(Modifier::UNDERLINED),
            };
            if cur.as_ref() != Some(&style) {
                flush(&mut body, &cur, &text, cells);
                text.clear();
                cells = 0;
                cur = Some(style);
            }
            text.push_str(if sym.is_empty() { " " } else { sym });
            // A wide char covers the next cell too: skip it.
            cells += w;
            x += w;
        }
        flush(&mut body, &cur, &text, cells);
        // No newline between rows: inside <pre> it would add an empty line.
        body.push_str("</div>");
    }
    let mut t = String::new();
    escape(title, &mut t);
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <title>{t}</title>\n\
         <link rel=\"preconnect\" href=\"https://fonts.googleapis.com\">\n\
         <link href=\"https://fonts.googleapis.com/css2?family=JetBrains+Mono:wght@400;500;700&amp;display=swap\" rel=\"stylesheet\">\n\
         <style>\n\
         body{{margin:0;background:#0f1218}}\n\
         pre{{margin:0;font-family:'JetBrains Mono',monospace;font-size:13px;line-height:20px;\
         letter-spacing:0;font-variant-ligatures:none;color:{};background:{}}}\n\
         pre span{{display:inline-block;height:20px;vertical-align:top}}\n\
         .c{{width:1ch}}\n\
         </style>\n</head>\n<body>\n<pre style=\"width:{}ch\">{}</pre>\n</body>\n</html>\n",
        hex(TEXT),
        hex(BG_PANE),
        area.width,
        body
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{ACCENT, BG_BAR};
    use ratatui::layout::Rect;
    use ratatui::style::Style;

    #[test]
    fn runs_escape_and_wide_chars() {
        let mut b = Buffer::empty(Rect::new(0, 0, 8, 2));
        b.set_string(0, 0, "a<b", Style::new().fg(ACCENT).bg(BG_BAR).add_modifier(Modifier::BOLD));
        b.set_string(3, 0, "世", Style::new().fg(Color::Indexed(196)));
        b.set_string(0, 1, "x", Style::new().add_modifier(Modifier::REVERSED));
        b.set_string(2, 1, "─", Style::new());
        let html = buffer_to_html(&b, "t & t");
        assert!(html.contains("<title>t &amp; t</title>"));
        assert!(html.contains("color:#7ab86b;background:#14181f;font-weight:700\">a&lt;b</span>"));
        // Wide char: one span, 2 cells, xterm cube red.
        assert!(html.contains("<span style=\"color:#ff0000"));
        assert!(html.contains(">世</span>"));
        // Reversed Reset/Reset swaps TEXT and BG_PANE.
        assert!(html.contains("color:#1a1f29;background:#d3d8df"));
        assert!(html.contains("JetBrains+Mono:wght@400;500;700&amp;display=swap"));
        assert!(html.contains("font-size:13px;line-height:20px"));
        assert_eq!(html.matches("<div style=\"height:20px;line-height:20px;white-space:pre\">").count(), 2);
        assert!(html.contains("<span class=\"c\">─</span>"));
    }

    #[test]
    fn indexed_colors() {
        assert_eq!(indexed(1), (0xcd, 0, 0));
        assert_eq!(indexed(16), (0, 0, 0));
        assert_eq!(indexed(231), (255, 255, 255));
        assert_eq!(indexed(232), (8, 8, 8));
        assert_eq!(indexed(255), (238, 238, 238));
    }
}
