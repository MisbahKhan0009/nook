//! Command palette (Ctrl+P): command list, subsequence filter, key handling and drawing.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::tabs::Tab;
use crate::glyphs;
use crate::input::{Key, Mods};
use crate::theme::*;
use crate::ui::draw::{fill, put, st, truncate, width};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Go(Tab),
    ToggleExplorer,
    ToggleSide,
    FocusExplorer,
    RefreshExplorer,
    RestartClaude,
    Recent,
    OpenFolder,
    Clone,
    Time,
    Setup,
    Peek,
    ToggleNotify,
    Quit,
}

pub struct Item {
    pub cmd: Command,
    pub label: &'static str,
    /// Key hint, or "later" for commands that arrive in a later phase.
    pub hint: &'static str,
}

const fn item(cmd: Command, label: &'static str, hint: &'static str) -> Item {
    Item { cmd, label, hint }
}

pub const ITEMS: [Item; 19] = [
    item(Command::Go(Tab::Claude), "Go to claude", "alt+1"),
    item(Command::Go(Tab::Agents), "Go to agents", "alt+2"),
    item(Command::Go(Tab::Bg), "Go to bg", "alt+3"),
    item(Command::Go(Tab::Review), "Go to review", "alt+4"),
    item(Command::Go(Tab::Shell), "Go to shell", "alt+5"),
    item(Command::Go(Tab::Fun), "Go to fun", "alt+6"),
    item(Command::ToggleExplorer, "Toggle explorer", "^B"),
    item(Command::ToggleSide, "Toggle side panel", "alt+."),
    item(Command::FocusExplorer, "Focus explorer", ""),
    item(Command::RefreshExplorer, "Refresh explorer", ""),
    item(Command::RestartClaude, "Restart Claude", ""),
    item(Command::Peek, "Peek background processes", "alt+`"),
    item(Command::ToggleNotify, "Toggle notifications", ""),
    item(Command::Recent, "Launcher (recent workspaces)", "^R"),
    item(Command::OpenFolder, "Open folder", "^O"),
    item(Command::Clone, "GitHub repos (clone or new)", "^G"),
    item(Command::Time, "Time (day, week, month)", ""),
    item(Command::Setup, "Setup", "later"),
    item(Command::Quit, "Quit nook", "^Q"),
];

/// Case-insensitive subsequence match; an empty filter matches everything.
pub fn matches(filter: &str, label: &str) -> bool {
    let mut hay = label.chars().flat_map(char::to_lowercase);
    filter.chars().flat_map(char::to_lowercase).all(|f| hay.any(|c| c == f))
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    None,
    Close,
    Run(Command),
}

#[derive(Default)]
pub struct Palette {
    pub filter: String,
    pub selected: usize,
    offset: usize,
}

const MAX_H: u16 = 18;

impl Palette {
    pub fn filtered(&self) -> Vec<&'static Item> {
        ITEMS.iter().filter(|i| matches(&self.filter, i.label)).collect()
    }

    pub fn key(&mut self, key: Key, mods: Mods) -> Outcome {
        let n = self.filtered().len();
        match key {
            Key::Esc => Outcome::Close,
            Key::Enter => match self.filtered().get(self.selected) {
                Some(i) => Outcome::Run(i.cmd),
                None => Outcome::None,
            },
            Key::Up if n > 0 => {
                self.selected = (self.selected + n - 1) % n;
                Outcome::None
            }
            Key::Down if n > 0 => {
                self.selected = (self.selected + 1) % n;
                Outcome::None
            }
            Key::Backspace if !mods.ctrl && !mods.alt => {
                self.filter.pop();
                self.selected = 0;
                Outcome::None
            }
            Key::Char(c) if !mods.ctrl && !mods.alt => {
                self.filter.push(c);
                self.selected = 0;
                Outcome::None
            }
            _ => Outcome::None,
        }
    }

    pub fn paste(&mut self, text: &str) {
        self.filter.extend(text.chars().filter(|c| !c.is_control()));
        self.selected = 0;
    }

    /// The box inside a `w`x`h` screen. Its top is fixed so it does not jump while filtering.
    fn frame(&self, w: u16, h: u16) -> Rect {
        let bw = 72.min(w.saturating_sub(6)).max(w.min(10));
        let rows = (self.filtered().len().max(1) as u16 + 3).min(MAX_H).min(h.saturating_sub(2));
        let top = (h.saturating_sub(MAX_H.min(h.saturating_sub(2))) / 2).max(1.min(h));
        Rect { x: w.saturating_sub(bw) / 2, y: top, width: bw, height: rows }
    }

    /// Draw over `area`; returns the cursor position (end of the filter).
    pub fn render(&mut self, buf: &mut Buffer, area: Rect) -> (u16, u16) {
        let r = self.frame(area.width, area.height);
        let r = Rect { x: area.x + r.x, y: area.y + r.y, ..r };
        if r.width < 6 || r.height < 3 {
            return (r.x, r.y);
        }
        fill(buf, r, BG_BAR);
        let border = st(SELECT, BG_BAR);
        let (tl, tr, bl, br, h, v) =
            if glyphs::is_ascii() { ("+", "+", "+", "+", "-", "|") } else { ("┌", "┐", "└", "┘", "─", "│") };
        let (x1, y1) = (r.right() - 1, r.bottom() - 1);
        for x in r.x + 1..x1 {
            put(buf, x, r.y, h, border, r.right());
            put(buf, x, y1, h, border, r.right());
        }
        for y in r.y + 1..y1 {
            put(buf, r.x, y, v, border, r.right());
            put(buf, x1, y, v, border, r.right());
        }
        put(buf, r.x, r.y, tl, border, r.right());
        put(buf, x1, r.y, tr, border, r.right());
        put(buf, r.x, y1, bl, border, r.right());
        put(buf, x1, y1, br, border, r.right());

        let (inner_l, inner_r, iy) = (r.x + 1, x1, r.y + 1);
        let tx = put(buf, inner_l + 1, iy, "> ", st(MUTED, BG_BAR), inner_r);
        let filter = truncate(&self.filter, inner_r.saturating_sub(tx + 1));
        let cx = put(buf, tx, iy, &filter, st(TEXT, BG_BAR), inner_r);

        let items = self.filtered();
        let cap = (r.height - 3) as usize;
        self.selected = self.selected.min(items.len().saturating_sub(1));
        if self.selected < self.offset {
            self.offset = self.selected;
        } else if cap > 0 && self.selected >= self.offset + cap {
            self.offset = self.selected + 1 - cap;
        }
        if items.is_empty() {
            put(buf, inner_l + 1, iy + 1, "no matches", st(MUTED, BG_BAR), inner_r);
        }
        for (i, it) in items.iter().skip(self.offset).take(cap).enumerate() {
            let y = iy + 1 + i as u16;
            let sel = self.offset + i == self.selected;
            let bg = if sel { LINE } else { BG_BAR };
            if sel {
                fill(buf, Rect { x: inner_l, y, width: inner_r - inner_l, height: 1 }, LINE);
            }
            let hint_w = width(it.hint);
            let label = truncate(it.label, (inner_r - inner_l).saturating_sub(hint_w + 4));
            put(buf, inner_l + 1, y, &label, st(if sel { TEXT } else { TEXT_2 }, bg), inner_r);
            if hint_w > 0 && inner_r >= hint_w + 2 {
                // MUTED is not allowed on LINE: the selected row uses TEXT_2.
                let fg = if sel { TEXT_2 } else { MUTED };
                put(buf, inner_r - hint_w - 1, y, it.hint, st(fg, bg), inner_r);
            }
        }
        (cx.min(inner_r.saturating_sub(1)), iy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Mods = Mods { ctrl: false, alt: false, shift: false };

    fn type_str(p: &mut Palette, s: &str) {
        for c in s.chars() {
            p.key(Key::Char(c), NONE);
        }
    }

    fn row(buf: &Buffer, y: u16) -> String {
        (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect()
    }

    #[test]
    fn subsequence_filter_is_case_insensitive() {
        assert!(matches("", "anything"));
        assert!(matches("QUIT", "Quit nook"));
        assert!(matches("qn", "Quit nook"));
        assert!(!matches("zq", "Quit nook"));
        assert!(!matches("nq", "Quit nook"));
        let mut p = Palette::default();
        type_str(&mut p, "shell");
        let labels: Vec<_> = p.filtered().iter().map(|i| i.label).collect();
        assert_eq!(labels, vec!["Go to shell"]);
        p.filter = "zzz".into();
        assert!(p.filtered().is_empty());
        p.filter.clear();
        assert_eq!(p.filtered().len(), ITEMS.len());
    }

    #[test]
    fn selection_wraps_enter_runs_esc_closes() {
        let mut p = Palette::default();
        assert_eq!(p.key(Key::Enter, NONE), Outcome::Run(Command::Go(Tab::Claude)));
        assert_eq!(p.key(Key::Up, NONE), Outcome::None);
        assert_eq!(p.selected, ITEMS.len() - 1);
        assert_eq!(p.key(Key::Enter, NONE), Outcome::Run(Command::Quit));
        assert_eq!(p.key(Key::Down, NONE), Outcome::None);
        assert_eq!(p.selected, 0);
        type_str(&mut p, "fun");
        assert_eq!(p.key(Key::Enter, NONE), Outcome::Run(Command::Go(Tab::Fun)));
        p.key(Key::Backspace, NONE);
        assert_eq!(p.filter, "fu");
        type_str(&mut p, "zzz");
        assert_eq!(p.key(Key::Enter, NONE), Outcome::None);
        assert_eq!(p.key(Key::Esc, NONE), Outcome::Close);
    }

    #[test]
    fn render_draws_box_rows_and_cursor() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 120, 34));
        let mut p = Palette::default();
        type_str(&mut p, "go");
        let (cx, cy) = { let a = buf.area; p.render(&mut buf, a) };
        assert!(row(&buf, cy).contains("> go"), "{}", row(&buf, cy));
        assert!(row(&buf, cy + 1).contains("Go to claude"));
        assert!(row(&buf, cy + 1).contains("alt+1"));
        assert!(row(&buf, cy - 1).contains('┌'));
        assert_eq!(buf[(cx, cy)].symbol(), " ");
        // Selected row: LINE background, TEXT label, no MUTED on LINE.
        let sel = (0..120).find(|&x| buf[(x, cy + 1)].symbol() == "G").unwrap();
        assert_eq!(buf[(sel, cy + 1)].bg, LINE);
        assert_eq!(buf[(sel, cy + 1)].fg, TEXT);
        for x in 0..120 {
            if buf[(x, cy + 1)].bg == LINE {
                assert_ne!(buf[(x, cy + 1)].fg, MUTED);
            }
        }
        assert_eq!(buf[(cx, cy - 1)].fg, SELECT);
    }

    #[test]
    fn long_list_scrolls_to_selection() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 120, 34));
        let mut p = Palette { selected: ITEMS.len() - 1, ..Palette::default() };
        { let a = buf.area; p.render(&mut buf, a) };
        let all: String = (0..34).map(|y| row(&buf, y)).collect();
        assert!(all.contains("Quit nook"));
    }
}
