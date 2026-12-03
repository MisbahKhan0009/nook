//! Right-hand side panel. Phase 1 draws the section frames only; Phase 2 fills
//! them with real data, so the bodies show `–` until then.
#![allow(dead_code)]

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::draw::{fill, put, st, truncate};
use super::headers::{section_header, vline};
use crate::glyphs::{Glyph, g};
use crate::theme::*;

#[derive(Clone, Debug, Default)]
pub struct SidePanelModel {
    pub git_branch: Option<String>,
}

/// `area` includes the panel's own left border column (the first column).
pub fn side_panel(buf: &mut Buffer, area: Rect, m: &SidePanelModel) {
    let area = area.intersection(buf.area);
    if area.width < 3 || area.is_empty() {
        return;
    }
    fill(buf, area, BG_PANE);
    vline(buf, area.x, area.top(), area.bottom());
    let content = Rect { x: area.x + 1, width: area.width - 1, ..area };

    let pace = format!("{} = pace", g(Glyph::PaceMark));
    let branch = m.git_branch.as_deref().map(|b| truncate(b, content.width.saturating_sub(14)));
    let sections: [(&str, Option<(&str, ratatui::style::Color)>); 5] = [
        ("Usage", None),
        ("Limits", Some((pace.as_str(), MUTED))),
        ("Todos", Some(("–", MUTED))),
        ("Git", Some(match branch.as_deref() {
            Some(b) => (b, TEXT),
            None => ("–", MUTED),
        })),
        ("Connections", Some(("/mcp", MUTED))),
    ];

    let mut y = content.y;
    for (title, right) in sections {
        // Header + body must fit; the blank spacer row is optional.
        if y + 2 > content.bottom() {
            break;
        }
        section_header(buf, Rect { y, height: 1, ..content }, title, right);
        put(buf, content.x + 2, y + 1, "–", st(MUTED, BG_PANE), content.right());
        y += 3;
    }
}
