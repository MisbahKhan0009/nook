//! Grid maths and the per-row paint plan: which background rectangles and which text runs
//! make up a row of a `vt100::Screen`. No egui painting here, so it is unit tested.

use nook_core::palette::{BG_PANE, Rgb};

use super::colors::{Palette, blend};

/// Cell size in points and the font size it came from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metrics {
    pub cw: f32,
    pub ch: f32,
    pub size: f32,
}

/// Columns and rows that fit in `w` x `h` points (at least 1x1).
pub fn dims(w: f32, h: f32, m: &Metrics) -> (u16, u16) {
    let n = |len: f32, cell: f32| ((len / cell).floor().max(1.0) as u32).min(u32::from(u16::MAX)) as u16;
    (n(w, m.cw), n(h, m.ch))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    pub fg: Rgb,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextRun {
    pub col: u16,
    pub text: String,
    pub style: Style,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BgRun {
    pub col: u16,
    pub len: u16,
    pub color: Rgb,
}

/// A block element (U+2580 to U+259F), drawn as rectangles because fonts disagree on these glyphs.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockRun {
    pub col: u16,
    pub ch: char,
    pub fg: Rgb,
}

#[derive(Debug, Default, PartialEq)]
pub struct RowPlan {
    pub bgs: Vec<BgRun>,
    pub texts: Vec<TextRun>,
    pub blocks: Vec<BlockRun>,
}

pub fn is_block(ch: char) -> bool {
    ('\u{2580}'..='\u{259F}').contains(&ch)
}

/// The filled part of a block element as `(x0, y0, x1, y1)` fractions of the cell, and the
/// share of the foreground colour for the shade characters (1.0 for solid blocks).
pub fn block_shape(ch: char) -> (Vec<[f32; 4]>, f32) {
    let n = ch as u32;
    let solid = |r: Vec<[f32; 4]>| (r, 1.0);
    match n {
        0x2580 => solid(vec![[0.0, 0.0, 1.0, 0.5]]),
        0x2581..=0x2588 => solid(vec![[0.0, 1.0 - (n - 0x2580) as f32 / 8.0, 1.0, 1.0]]),
        0x2589..=0x258F => solid(vec![[0.0, 0.0, (0x2590 - n) as f32 / 8.0, 1.0]]),
        0x2590 => solid(vec![[0.5, 0.0, 1.0, 1.0]]),
        0x2591 => (vec![[0.0, 0.0, 1.0, 1.0]], 0.25),
        0x2592 => (vec![[0.0, 0.0, 1.0, 1.0]], 0.5),
        0x2593 => (vec![[0.0, 0.0, 1.0, 1.0]], 0.75),
        0x2594 => solid(vec![[0.0, 0.0, 1.0, 0.125]]),
        0x2595 => solid(vec![[0.875, 0.0, 1.0, 1.0]]),
        _ => {
            // Quadrants U+2596 to U+259F as bits: upper-left, upper-right, lower-left, lower-right.
            let bits: [u8; 10] = [0b0010, 0b0001, 0b1000, 0b1011, 0b1001, 0b1110, 0b1101, 0b0100, 0b0110, 0b0111];
            let b = bits.get((n - 0x2596) as usize).copied().unwrap_or(0);
            let quad = [(0, [0.0, 0.0, 0.5, 0.5]), (1, [0.5, 0.0, 1.0, 0.5]), (2, [0.0, 0.5, 0.5, 1.0]), (3, [0.5, 0.5, 1.0, 1.0])];
            solid(quad.iter().filter(|(i, _)| b & (8 >> i) != 0).map(|(_, r)| *r).collect())
        }
    }
}

/// Resolved colours of a cell: `(fg, bg)` after inverse and dim.
pub fn cell_colors(cell: &vt100::Cell, pal: &Palette) -> (Rgb, Rgb) {
    let (mut fg, mut bg) = (pal.fg(cell.fgcolor()), pal.bg(cell.bgcolor()));
    if cell.inverse() {
        std::mem::swap(&mut fg, &mut bg);
    }
    if cell.dim() {
        fg = blend(fg, bg, 0.4);
    }
    (fg, bg)
}

pub fn cell_style(cell: &vt100::Cell, pal: &Palette) -> Style {
    Style { fg: cell_colors(cell, pal).0, bold: cell.bold(), italic: cell.italic(), underline: cell.underline() }
}

/// Glyphs that sit on the grid in a monospace font, so a run of them can be one text item.
fn joinable(ch: char) -> bool {
    ch == ' ' || ch.is_ascii_graphic() || ('\u{2500}'..='\u{257F}').contains(&ch)
}

pub fn row_plan(screen: &vt100::Screen, pal: &Palette, row: u16, cols: u16) -> RowPlan {
    let mut plan = RowPlan::default();
    let mut open: Option<TextRun> = None;
    let flush = |plan: &mut RowPlan, open: &mut Option<TextRun>| {
        if let Some(run) = open.take() {
            if !run.text.trim().is_empty() || run.style.underline {
                plan.texts.push(run);
            }
        }
    };
    for col in 0..cols {
        let Some(cell) = screen.cell(row, col) else { continue };
        let (_, bg) = cell_colors(cell, pal);
        if bg != BG_PANE {
            match plan.bgs.last_mut() {
                Some(last) if last.color == bg && last.col + last.len == col => last.len += 1,
                _ => plan.bgs.push(BgRun { col, len: 1, color: bg }),
            }
        }
        if cell.is_wide_continuation() {
            continue;
        }
        let text = if cell.has_contents() { cell.contents() } else { " " };
        let mut chars = text.chars();
        let single = chars.next().filter(|_| chars.next().is_none());
        let style = cell_style(cell, pal);
        if let Some(ch) = single.filter(|c| is_block(*c) && !cell.is_wide()) {
            flush(&mut plan, &mut open);
            plan.blocks.push(BlockRun { col, ch, fg: style.fg });
            continue;
        }
        match single.filter(|c| joinable(*c) && !cell.is_wide()) {
            Some(ch) => match open.as_mut() {
                Some(run) if run.style == style && usize::from(col) == usize::from(run.col) + run.text.chars().count() => {
                    run.text.push(ch);
                }
                _ => {
                    flush(&mut plan, &mut open);
                    open = Some(TextRun { col, text: ch.to_string(), style });
                }
            },
            None => {
                flush(&mut plan, &mut open);
                plan.texts.push(TextRun { col, text: text.to_string(), style });
            }
        }
    }
    flush(&mut plan, &mut open);
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use nook_core::palette::{ACCENT, TEXT};

    fn screen(rows: u16, cols: u16, feed: &str) -> vt100::Parser {
        let mut p = vt100::Parser::new(rows, cols, 0);
        p.process(feed.as_bytes());
        p
    }

    #[test]
    fn dims_floor_and_never_zero() {
        let m = Metrics { cw: 7.0, ch: 20.0, size: 13.0 };
        assert_eq!(dims(700.0, 405.0, &m), (100, 20));
        assert_eq!(dims(6.0, 5.0, &m), (1, 1));
        assert_eq!(dims(699.9, 419.0, &m), (99, 20));
    }

    #[test]
    fn plain_text_is_one_run_with_default_colours() {
        let p = screen(2, 10, "hello");
        let plan = row_plan(p.screen(), &Palette::new(), 0, 10);
        assert!(plan.bgs.is_empty());
        assert_eq!(plan.texts.len(), 1);
        assert_eq!(plan.texts[0].text.trim_end(), "hello");
        assert_eq!((plan.texts[0].col, plan.texts[0].style.fg), (0, TEXT));
    }

    #[test]
    fn style_changes_split_runs_and_keep_columns() {
        // green "ab", then bold "cd" at columns 2..4.
        let p = screen(1, 10, "\x1b[32mab\x1b[0m\x1b[1mcd");
        let plan = row_plan(p.screen(), &Palette::new(), 0, 10);
        let runs: Vec<_> = plan.texts.iter().map(|r| (r.col, r.text.trim_end().to_string(), r.style.bold)).collect();
        assert_eq!(runs, vec![(0, "ab".to_string(), false), (2, "cd".to_string(), true)]);
        assert_eq!(plan.texts[0].style.fg, ACCENT);
    }

    #[test]
    fn background_runs_and_inverse() {
        let p = screen(1, 10, "\x1b[44mab\x1b[0m \x1b[7mxy");
        let plan = row_plan(p.screen(), &Palette::new(), 0, 10);
        assert_eq!(plan.bgs.len(), 2);
        assert_eq!((plan.bgs[0].col, plan.bgs[0].len), (0, 2));
        assert_eq!((plan.bgs[1].col, plan.bgs[1].len, plan.bgs[1].color), (3, 2, TEXT));
        // Inverse text takes the pane colour.
        assert_eq!(plan.texts.last().unwrap().style.fg, BG_PANE);
    }

    #[test]
    fn wide_chars_take_two_cells_and_stand_alone() {
        let p = screen(1, 10, "a\u{4e2d}b");
        let plan = row_plan(p.screen(), &Palette::new(), 0, 10);
        let runs: Vec<_> = plan.texts.iter().map(|r| (r.col, r.text.trim_end().to_string())).collect();
        assert_eq!(runs, vec![(0, "a".to_string()), (1, "\u{4e2d}".to_string()), (3, "b".to_string())]);
    }

    #[test]
    fn symbols_are_placed_by_column() {
        let p = screen(1, 10, "a\u{25cf}b");
        let plan = row_plan(p.screen(), &Palette::new(), 0, 10);
        assert_eq!(plan.texts.iter().map(|r| r.col).collect::<Vec<_>>(), vec![0, 1, 2]);
    }

    #[test]
    fn block_elements_are_rectangles_not_text() {
        let p = screen(1, 10, "a\u{2588}\u{259B}");
        let plan = row_plan(p.screen(), &Palette::new(), 0, 10);
        assert_eq!(plan.blocks.iter().map(|b| (b.col, b.ch)).collect::<Vec<_>>(), vec![(1, '\u{2588}'), (2, '\u{259B}')]);
        assert_eq!(plan.texts.len(), 1);
        assert_eq!(block_shape('\u{2588}').0, vec![[0.0, 0.0, 1.0, 1.0]]);
        assert_eq!(block_shape('\u{2584}').0, vec![[0.0, 0.5, 1.0, 1.0]]);
        assert_eq!(block_shape('\u{258C}').0, vec![[0.0, 0.0, 0.5, 1.0]]);
        // Upper-left + upper-right + lower-left.
        assert_eq!(block_shape('\u{259B}').0.len(), 3);
        assert_eq!(block_shape('\u{2592}').1, 0.5);
    }

    #[test]
    fn blank_rows_make_no_text() {
        let p = screen(1, 10, "");
        assert!(row_plan(p.screen(), &Palette::new(), 0, 10).texts.is_empty());
    }
}
