//! The six center tabs and their static text.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Claude,
    Agents,
    Bg,
    Review,
    Shell,
    Fun,
}

impl Tab {
    pub const ALL: [Tab; 6] = [Tab::Claude, Tab::Agents, Tab::Bg, Tab::Review, Tab::Shell, Tab::Fun];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(i: usize) -> Tab {
        Self::ALL[i.min(Self::ALL.len() - 1)]
    }

    /// Top-bar label.
    pub fn label(self) -> &'static str {
        ["claude", "agents", "bg", "review", "shell", "fun"][self.index()]
    }

    /// Bottom-bar mode badge.
    pub fn mode(self) -> &'static str {
        ["CLAUDE", "AGENTS", "BG", "REVIEW", "SHELL", "FUN"][self.index()]
    }

    /// Pane header title (drawn uppercase).
    pub fn header(self) -> &'static str {
        ["Claude Code", "Agents", "Background", "Review", "Shell", "Fun"][self.index()]
    }

    /// Tabs that host a PTY.
    pub fn is_pty(self) -> bool {
        matches!(self, Tab::Claude | Tab::Shell)
    }

    /// Tabs with their own key handler (not a PTY).
    pub fn has_keys(self) -> bool {
        matches!(self, Tab::Agents | Tab::Bg)
    }

    /// Tabs drawn over the whole body like their designs: no explorer, side panel or pane header.
    pub fn full_screen(self) -> bool {
        matches!(self, Tab::Agents | Tab::Bg)
    }

    /// Text for tabs that arrive in a later phase.
    pub fn empty_state(self) -> Option<&'static str> {
        match self {
            Tab::Review => Some("nothing to review yet · Phase 4"),
            Tab::Fun => Some("games arrive in Phase 6"),
            Tab::Claude | Tab::Shell | Tab::Agents | Tab::Bg => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexes_round_trip() {
        for (i, t) in Tab::ALL.iter().enumerate() {
            assert_eq!(t.index(), i);
            assert_eq!(Tab::from_index(i), *t);
        }
        assert_eq!(Tab::from_index(99), Tab::Fun);
        assert_eq!(Tab::Bg.label(), "bg");
        assert_eq!(Tab::Review.mode(), "REVIEW");
        assert!(Tab::Shell.is_pty() && !Tab::Fun.is_pty());
    }
}
