//! Review notes: a comment on a diff line, kept per repo until it is sent to Claude.

use serde::{Deserialize, Serialize};

use super::state::ReviewState;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub path: String,
    /// Line number in the new file.
    pub line: u32,
    pub text: String,
    pub sent: bool,
    pub created_ms: i64,
}

impl ReviewState {
    pub fn notes(&self) -> &[Note] {
        &self.data.notes
    }

    /// Add a note (empty text is ignored); returns its index.
    pub fn add_note(&mut self, path: &str, line: u32, text: &str) -> Option<usize> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        let created_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let note = Note { path: path.to_string(), line, text: text.to_string(), sent: false, created_ms };
        self.data.notes.push(note);
        let _ = self.save();
        Some(self.data.notes.len() - 1)
    }

    pub fn remove_note(&mut self, index: usize) -> bool {
        if index >= self.data.notes.len() {
            return false;
        }
        self.data.notes.remove(index);
        let _ = self.save();
        true
    }

    /// Notes not sent yet.
    pub fn queued(&self) -> Vec<&Note> {
        self.data.notes.iter().filter(|n| !n.sent).collect()
    }

    /// Mark every queued note as sent; returns how many.
    pub fn mark_sent(&mut self) -> usize {
        let mut n = 0;
        for note in self.data.notes.iter_mut().filter(|n| !n.sent) {
            note.sent = true;
            n += 1;
        }
        if n > 0 {
            let _ = self.save();
        }
        n
    }
}

/// The prompt typed into Claude: one line per note, `path:line text`. Empty when there are none.
pub fn notes_prompt<'a>(notes: impl IntoIterator<Item = &'a Note>) -> String {
    let lines: Vec<String> = notes
        .into_iter()
        .map(|n| format!("- {}:{} {}", n.path, n.line, n.text.split_whitespace().collect::<Vec<_>>().join(" ")))
        .collect();
    if lines.is_empty() {
        return String::new();
    }
    format!("Review notes:\n{}", lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_send_and_prompt() {
        let repo = tempfile::tempdir().unwrap();
        let store = tempfile::tempdir().unwrap();
        let mut st = ReviewState::open(store.path(), repo.path());
        assert_eq!(st.add_note("src/a.vue", 143, "  "), None);
        st.add_note("src/a.vue", 143, "move 7 and 30 into a\nDEADLINES   constant");
        st.add_note("src/b.rs", 9, "rename");
        assert_eq!(st.queued().len(), 2);
        assert_eq!(
            notes_prompt(st.queued()),
            "Review notes:\n- src/a.vue:143 move 7 and 30 into a DEADLINES constant\n- src/b.rs:9 rename"
        );
        // survives a reload
        let mut st = ReviewState::open(store.path(), repo.path());
        assert_eq!(st.notes().len(), 2);
        assert!(st.remove_note(1));
        assert!(!st.remove_note(5));
        assert_eq!(st.mark_sent(), 1);
        assert!(st.queued().is_empty());
        assert!(st.notes()[0].sent);
        assert_eq!(notes_prompt(st.queued()), "");
        assert_eq!(ReviewState::open(store.path(), repo.path()).notes().len(), 1);
    }
}
