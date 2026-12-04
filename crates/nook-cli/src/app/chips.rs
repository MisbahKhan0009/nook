//! Finds the screen rows of submitted prompts so a cost chip can be drawn beside them.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::ingest::PromptCost;
use crate::ui::{chip_width, draw_chip};

/// Characters of a prompt head that must match.
const PREFIX: usize = 20;

fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// For each head, the index of the last row that starts with `> ` or `❯ ` followed by
/// the head's first ~20 characters (whitespace collapsed); `None` when not on screen.
pub fn find_rows(rows: &[String], heads: &[&str]) -> Vec<Option<usize>> {
    let rows: Vec<String> = rows.iter().map(|r| collapse(r)).collect();
    heads
        .iter()
        .map(|h| {
            let h = collapse(h);
            let want: String = h.chars().take(PREFIX).collect();
            if want.is_empty() {
                return None;
            }
            rows.iter().rposition(|r| {
                let rest = r.strip_prefix("> ").or_else(|| r.strip_prefix("❯ "));
                // A wrapped or truncated row may be shorter than `want`: accept a prefix of it.
                rest.is_some_and(|t| !t.is_empty() && (t.starts_with(&want) || want.starts_with(t)))
            })
        })
        .collect()
}

/// Draw a chip at the right edge of each visible prompt row, only over blank cells.
/// `rows` is the PTY screen text, one entry per row of `content`.
pub fn overlay(buf: &mut Buffer, content: Rect, rows: &[String], prompts: &[PromptCost]) {
    let shown: Vec<&PromptCost> = prompts.iter().filter(|p| p.done || p.tokens > 0).collect();
    if shown.is_empty() || content.is_empty() {
        return;
    }
    let heads: Vec<&str> = shown.iter().map(|p| p.head.as_str()).collect();
    let right = content.right().saturating_sub(1);
    for (p, row) in shown.iter().zip(find_rows(rows, &heads)) {
        let Some(row) = row.filter(|r| *r < usize::from(content.height)) else { continue };
        let y = content.y + row as u16;
        let w = chip_width(p.tokens, p.cost_usd, p.secs);
        if right < content.x + w {
            continue;
        }
        let blank = (right - w..right).all(|x| buf[(x, y)].symbol().trim().is_empty());
        if blank {
            draw_chip(buf, right, y, p.tokens, p.cost_usd, p.secs);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn finds_prompt_rows() {
        let r = rows(&["", "  ❯ fix the login   bug please", "answer text", "> add tests for x"]);
        let got = find_rows(&r, &["fix the login bug please and more", "add tests for x", "missing prompt"]);
        assert_eq!(got, vec![Some(1), Some(3), None]);
    }

    #[test]
    fn ignores_non_prompt_rows_and_empty_heads() {
        let r = rows(&["fix the login bug", "> "]);
        assert_eq!(find_rows(&r, &["fix the login bug", ""]), vec![None, None]);
    }

    #[test]
    fn chip_only_over_blank_cells() {
        let area = Rect::new(0, 0, 60, 3);
        let mut buf = Buffer::empty(area);
        let r = rows(&["> hello there friend", "> hello there friend", ""]);
        buf.set_string(40, 1, "busy", ratatui::style::Style::default());
        let p = PromptCost { head: "hello there friend".into(), tokens: 1200, done: true, ..Default::default() };
        // Both rows match the head; only the last match (row 1) is considered, and it is busy.
        overlay(&mut buf, area, &r, std::slice::from_ref(&p));
        assert!((0..60).all(|x| buf[(x, 0)].symbol() == " "));
        assert_eq!(buf[(40, 1)].symbol(), "b");
        let r = rows(&["> hello there friend", "", ""]);
        overlay(&mut buf, area, &r, &[p]);
        let line: String = (0..60).map(|x| buf[(x, 0)].symbol().to_string()).collect();
        assert!(line.contains("1.2k tok"), "{line}");
    }

    #[test]
    fn picks_the_last_match() {
        let r = rows(&["> run it again", "x", "> run it again"]);
        assert_eq!(find_rows(&r, &["run it again"]), vec![Some(2)]);
    }
}
