//! Agents tab keys, and the helpers that type into Claude's pane.

use super::agents_model::{message_text, selected, stop_text, transcript_path};
use super::tabs::Tab;
use super::App;
use crate::ingest::agents::AgentStatus;
use crate::input::{Key, Mods};

/// Bytes that put `text` in Claude's input: a bracketed paste when it asked for one, else the
/// text with newlines as carriage returns. Never includes Enter.
pub fn paste_bytes(text: &str, bracketed: bool) -> Vec<u8> {
    if bracketed {
        format!("\x1b[200~{text}\x1b[201~").into_bytes()
    } else {
        text.replace("\r\n", "\r").replace('\n', "\r").into_bytes()
    }
}

/// Pasted text for a one-line box: control characters become spaces.
pub fn one_line(text: &str) -> String {
    text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

impl App {
    /// Write raw bytes to a running Claude pane; false when there is none.
    pub(super) fn claude_write(&mut self, bytes: &[u8]) -> bool {
        let Some(p) = self.claude.as_mut() else { return false };
        if p.exited().is_some() {
            return false;
        }
        p.write(bytes);
        true
    }

    /// Type `text` into Claude's input without submitting it.
    pub(super) fn type_into_claude(&mut self, text: &str) -> bool {
        let Some(p) = self.claude.as_mut() else { return false };
        if p.exited().is_some() {
            return false;
        }
        p.write(&paste_bytes(text, p.bracketed_paste()));
        true
    }

    fn agent_count(&self) -> usize {
        self.live.session.as_ref().map_or(0, |s| s.agents.agents.len())
    }

    /// (id, name, background, status) of the selected agent.
    fn selected_agent(&self) -> Option<(Option<String>, String, bool, AgentStatus)> {
        let st = self.live.session.as_ref()?;
        let a = selected(&st.agents, self.agents_sel)?;
        Some((a.id.clone(), a.name.clone(), a.background, a.status))
    }

    pub(super) fn agents_key(&mut self, key: Key, m: Mods) {
        if m.ctrl || m.alt {
            return;
        }
        if self.agents_ui.confirm_stop {
            self.agents_ui.confirm_stop = false;
            if matches!(key, Key::Char('y' | 'Y')) {
                self.stop_selected_agent();
            }
            return;
        }
        if self.agents_ui.input_focused {
            return self.agents_input_key(key);
        }
        let n = self.agent_count();
        match key {
            Key::Tab | Key::Down | Key::Right if n > 0 => self.agents_sel = (self.agents_sel + 1) % n,
            Key::BackTab | Key::Up | Key::Left if n > 0 => self.agents_sel = (self.agents_sel + n - 1) % n,
            Key::Char('v') => self.agents_ui.list_mode = !self.agents_ui.list_mode,
            Key::Char('f') => self.agents_ui.following = !self.agents_ui.following,
            Key::Char('i' | 'm') => {
                if n > 0 {
                    self.agents_ui.input_focused = true;
                } else {
                    self.flash("no agent to message");
                }
            }
            Key::Char('x') => match self.selected_agent() {
                Some((_, _, _, AgentStatus::Running)) => self.agents_ui.confirm_stop = true,
                Some(_) => self.flash("that agent is not running"),
                None => self.flash("no agent selected"),
            },
            Key::Enter => self.open_agent_transcript(),
            Key::Esc => self.go_tab(Tab::Claude),
            _ => {}
        }
    }

    fn agents_input_key(&mut self, key: Key) {
        match key {
            Key::Esc => self.agents_ui.input_focused = false,
            Key::Backspace => {
                self.agents_ui.input.pop();
            }
            Key::Char(c) if !c.is_control() => self.agents_ui.input.push(c),
            Key::Enter => self.send_agent_message(),
            _ => {}
        }
    }

    /// Text pasted while the message box has the keyboard.
    pub(super) fn agents_paste(&mut self, text: &str) {
        if self.agents_ui.input_focused {
            self.agents_ui.input.push_str(&one_line(text));
        }
    }

    fn open_agent_transcript(&mut self) {
        let path = self
            .live
            .session
            .as_ref()
            .and_then(|st| transcript_path(st, selected(&st.agents, self.agents_sel)?));
        match path {
            Some(p) if p.is_file() => self.open_file(&p),
            Some(_) => self.flash("transcript file not found yet"),
            None => self.flash("transcript path unknown"),
        }
    }

    /// After the in-app confirm: ask Claude to stop a background agent, or interrupt Claude.
    fn stop_selected_agent(&mut self) {
        let Some((id, name, background, status)) = self.selected_agent() else {
            return self.flash("no agent selected");
        };
        if status != AgentStatus::Running {
            return self.flash("that agent is not running");
        }
        if !background {
            let sent = self.claude_write(&[0x1b]);
            return self.flash(if sent { "sent Esc to Claude" } else { "Claude is not running" });
        }
        let Some(id) = id else { return self.flash("agent id not known yet") };
        if self.type_into_claude(&stop_text(&id, &name)) {
            self.go_tab(Tab::Claude);
            self.flash("press Enter in Claude to stop it");
        } else {
            self.flash("Claude is not running");
        }
    }

    /// Enter in the message box: type the line into Claude and submit it.
    fn send_agent_message(&mut self) {
        let text = self.agents_ui.input.trim().to_string();
        if text.is_empty() {
            return;
        }
        let Some((Some(id), name, _, _)) = self.selected_agent() else {
            return self.flash("agent id not known yet");
        };
        if self.type_into_claude(&message_text(&id, &text)) && self.claude_write(b"\r") {
            self.agents_ui.input.clear();
            self.flash(format!("message sent to {name}"));
        } else {
            self.flash("Claude is not running");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paste_bytes_brackets_or_uses_carriage_returns() {
        assert_eq!(paste_bytes("a\nb", true), b"\x1b[200~a\nb\x1b[201~");
        assert_eq!(paste_bytes("a\r\nb\nc", false), b"a\rb\rc");
        assert!(!paste_bytes("x", true).ends_with(b"\r"));
    }

    #[test]
    fn one_line_strips_control_characters() {
        assert_eq!(one_line("a\nb\tc"), "a b c");
    }
}
