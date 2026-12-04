//! Right-hand side panel: Usage, Limits, Todos, Git and Connections, filled from a
//! display model. Unknown values show `–`; nothing is invented.
#![allow(dead_code)]

mod limits;
mod lists;
mod model;
mod row;
mod usage;

#[cfg(test)]
mod tests;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

pub use model::{
    BurnView, ContextView, GitFileView, GitView, LimitView, McpView, SidePanelModel, TodoStatus, TodoView,
};
use row::{Row, Section, draw_header, draw_row};

use super::draw::fill;
use super::headers::vline;
use crate::theme::*;

/// All sections; without `pad` the blank rows inside bodies are dropped too.
fn build(m: &SidePanelModel, iw: u16, todo_max: usize, git_max: usize, pad: bool) -> Vec<Section> {
    let mut secs = vec![
        usage::section(m, iw),
        limits::section(m, iw),
        lists::todos(m, iw, todo_max),
        lists::git(m, iw, git_max),
        lists::connections(m, iw),
    ];
    if !pad {
        secs.iter_mut().for_each(|s| s.body.retain(|r| !r.is_blank()));
    }
    secs
}

/// Total rows: a header plus the body, with one blank row above and below when `pad`.
fn total(secs: &[Section], pad: bool) -> usize {
    secs.iter().map(|s| 1 + s.body.len() + if pad { 2 } else { 0 }).sum()
}

/// Sections that fit in `avail` rows. Lists shrink first (the longer one, down to one row), then
/// the blank padding rows go. `None` when even that does not fit.
fn fit_sections(m: &SidePanelModel, iw: u16, avail: usize, pad: bool) -> Option<Vec<Section>> {
    let todo_len = m.todos.as_ref().map_or(0, Vec::len);
    let git_len = m.git.as_ref().map_or(0, |g| g.files.len());
    let (mut t, mut f) = (todo_len.max(1), git_len.max(1));
    loop {
        let secs = build(m, iw, t, f, pad);
        if total(&secs, pad) <= avail {
            return Some(secs);
        }
        if t > 1 && t >= f {
            t -= 1;
        } else if f > 1 {
            f -= 1;
        } else {
            return None;
        }
    }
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
    let iw = content.width.saturating_sub(4);
    let (x0, x1) = (content.x + 2, content.right().saturating_sub(2));
    let avail = content.height as usize;

    let (secs, pad) = match fit_sections(m, iw, avail, true) {
        Some(s) => (s, true),
        None => match fit_sections(m, iw, avail, false) {
            Some(s) => (s, false),
            // Too short even without padding: draw what fits, clipped at the bottom.
            None => (build(m, iw, 1, 1, false), false),
        },
    };

    let mut y = content.y;
    for s in &secs {
        // Header plus at least the first body row must fit.
        if y + 2 > content.bottom() {
            break;
        }
        draw_header(buf, content, y, s.title, &s.right);
        y += 1;
        let blank = Row::blank();
        let mut rows: Vec<&Row> = s.body.iter().collect();
        if pad {
            rows.insert(0, &blank);
            rows.push(&blank);
        }
        for r in rows {
            if y >= content.bottom() {
                break;
            }
            draw_row(buf, y, x0, x1, r);
            y += 1;
        }
    }
}
