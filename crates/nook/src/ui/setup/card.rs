//! The card of the current step: a main column and, on wide screens and when the step has
//! an `Accounts` block, a side column (the design's "Connected" panel).

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::blocks::{Cx, flow};
use super::{Block, StepCard};
use crate::theme::*;
use crate::ui::boxes::boxed;
use crate::ui::draw::{bold, st};
use crate::ui::glyph_ext::{Ext, x as gx};

/// Side column width, border included (the design's 420 px).
const SIDE_W: u16 = 52;
/// Below this card width the side column folds into the main one.
const TWO_COL_MIN: u16 = 100;

fn has_side(card: &StepCard) -> bool {
    card.blocks.iter().any(|b| matches!(b, Block::Accounts { .. }))
}

/// Lay the card out inside `rect` (whose height may be generous) and return the height it needs.
fn layout(buf: &mut Buffer, clip: Rect, rect: Rect, card: &StepCard, spin: usize) -> u16 {
    let two = rect.width >= TWO_COL_MIN && has_side(card);
    let pad = if rect.width >= 60 { 3 } else { 1 };
    let side_w = if two { SIDE_W } else { 0 };
    let main_w = rect.width.saturating_sub(side_w);
    let mut cx = Cx { buf, clip, spin };

    let x = rect.x + 1 + pad;
    let w = main_w.saturating_sub(2 + 2 * pad + u16::from(two));
    let is_side = |b: &&Block| two && matches!(b, Block::Accounts { .. } | Block::Input { .. });
    let main: Vec<&Block> = card.blocks.iter().filter(|b| !is_side(b)).collect();
    let mut y = rect.y + 2;
    cx.put(x, y, w, &card.title, bold(st(TEXT, BG_BAR)));
    y += 1;
    if !card.lead.is_empty() {
        y = cx.para(x, y, w, &card.lead, st(TEXT_2, BG_BAR));
    }
    if !main.is_empty() {
        y = flow(&mut cx, x, y + 1, w, &main);
    }
    let mut end = y;

    if two {
        let side: Vec<&Block> = card.blocks.iter().filter(is_side).collect();
        let sx = rect.right() - 1 - side_w + 1 + pad;
        let sw = side_w.saturating_sub(2 + 2 * pad);
        let sy = flow(&mut cx, sx, rect.y + 2, sw, &side);
        end = end.max(sy);
        let sep = rect.right() - 1 - side_w;
        for yy in rect.y + 1..(end + 1).max(rect.y + 2) {
            crate::ui::boxes::put_in(cx.buf, clip, sep, yy, gx(Ext::V), st(LINE, BG_BAR));
        }
    }
    end + 2 - rect.y
}

/// Draw the card in `rect` (its top-left and width are fixed; the height is capped by
/// `rect.height`). Returns the rectangle actually used.
pub fn draw_card(buf: &mut Buffer, clip: Rect, rect: Rect, card: &StepCard, spin: usize) -> Rect {
    let area = Rect::new(0, 0, rect.width.max(1), 400);
    let mut scratch = Buffer::empty(area);
    let need = layout(&mut scratch, area, Rect { x: 0, y: 0, ..rect }, card, spin);
    let rect = Rect { height: need.min(rect.height), ..rect };
    if !boxed(buf, clip, rect, LINE, BG_BAR, false) {
        return Rect::default();
    }
    let inner = Rect { x: rect.x + 1, y: rect.y + 1, width: rect.width - 2, height: rect.height - 2 };
    layout(buf, inner, rect, card, spin);
    rect
}
