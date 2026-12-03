//! The folder browser screen: keys over `folders::Browser`, and its view.

use std::path::PathBuf;

use ratatui::layout::Rect;

use super::{Host, Outcome, clean};
use crate::folders::Browser;
use crate::input::{Key, Mods};
use crate::ui::FolderView;

#[derive(Default)]
pub(super) struct Folders {
    pub browser: Option<Browser>,
    /// First visible entry, kept between draws so the list does not jump while moving up.
    scroll: usize,
}

impl Folders {
    /// The view for a body of `body`, updating the scroll so the selection stays visible.
    pub fn view(&mut self, body: Rect) -> FolderView {
        let Some(b) = &self.browser else { return FolderView::default() };
        let visible = b.visible();
        // The overlay's list height, as `ui::folder_browser` lays it out.
        let h = (body.height * 7 / 10).max(14).min(body.height);
        let cap = usize::from(h.saturating_sub(7)).max(1);
        if b.sel < self.scroll {
            self.scroll = b.sel;
        } else if b.sel >= self.scroll + cap {
            self.scroll = b.sel + 1 - cap;
        }
        self.scroll = self.scroll.min(visible.len().saturating_sub(1));
        FolderView {
            label: b.current_label(),
            entries: visible.iter().enumerate().map(|(i, e)| (e.name.clone(), i == b.sel)).collect(),
            filter: b.filter.clone(),
            scroll: self.scroll,
        }
    }
}

impl Host {
    /// Start in the clone folder, or home.
    pub(super) fn enter_folders(&mut self) {
        let start = if self.env.clone_dir.is_dir() {
            self.env.clone_dir.clone()
        } else {
            dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
        };
        self.folders.browser = Some(Browser::new(&start));
        self.folders.scroll = 0;
    }

    pub(super) fn folders_key(&mut self, key: Key, mods: Mods) -> Outcome {
        if mods.ctrl || mods.alt {
            return Outcome::None;
        }
        let Some(b) = self.folders.browser.as_mut() else { return self.back_out() };
        match key {
            Key::Esc => return self.back_out(),
            Key::Up => b.move_sel(-1),
            Key::Down => b.move_sel(1),
            Key::PageUp => b.move_sel(-10),
            Key::PageDown => b.move_sel(10),
            Key::Right => {
                b.enter();
            }
            Key::Left => b.up(),
            Key::Backspace if !b.filter.is_empty() => {
                let mut f = b.filter.clone();
                f.pop();
                b.set_filter(&f);
            }
            Key::Backspace => b.up(),
            Key::Char(c) if !c.is_control() => {
                let f = format!("{}{c}", b.filter);
                b.set_filter(&f);
            }
            Key::Enter => return self.folders_open(),
            _ => {}
        }
        Outcome::None
    }

    /// Enter opens the highlighted folder after typing a filter, else the folder being
    /// browsed ("open here"). On the drives list it goes into the drive.
    fn folders_open(&mut self) -> Outcome {
        let Some(b) = self.folders.browser.as_mut() else { return Outcome::None };
        if b.in_drives() {
            b.enter();
            return Outcome::None;
        }
        if !b.filter.is_empty()
            && let Some(p) = b.selected_path()
        {
            return Outcome::Open(p);
        }
        Outcome::Open(b.dir.clone())
    }

    pub(super) fn folders_paste(&mut self, text: &str) {
        if let Some(b) = self.folders.browser.as_mut() {
            let f = format!("{}{}", b.filter, clean(text));
            b.set_filter(&f);
        }
    }
}
