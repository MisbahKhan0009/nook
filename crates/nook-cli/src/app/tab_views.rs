//! What the Agents and Bg tabs, the peek overlay, the tab badges and their bar text show.

use super::tabs::Tab;
use super::{agents_model, bg_model, App};
use crate::ingest::agents::AgentsState;
use crate::ui::fmt::tokens;
use crate::ui::{BadgeKind, BgView, AgentsView, agents_hints, bg_hints, review_hints};

impl App {
    pub(super) fn now_ms(&self) -> i64 {
        self.live.now.map_or_else(|| chrono::Utc::now().timestamp_millis(), |s| s * 1000)
    }

    /// The sweep needs frames: the Agents tab is showing and an agent runs.
    pub(super) fn animating(&self) -> bool {
        self.tab == Tab::Agents && self.agents_state().is_some_and(|a| a.running() > 0)
    }

    fn agents_state(&self) -> Option<&AgentsState> {
        self.live.session.as_ref().map(|s| &s.agents)
    }

    pub(super) fn agents_view(&self) -> AgentsView {
        let empty = AgentsState::default();
        let st = self.agents_state().unwrap_or(&empty);
        agents_model::build(st, self.agents_sel, self.now_ms(), self.anim_frame, &self.agents_ui)
    }

    pub(super) fn bg_view(&self) -> BgView {
        let empty = AgentsState::default();
        let agents = self.agents_state().unwrap_or(&empty);
        bg_model::build(&self.live.bg, &self.live.bg_alive, &self.bg_ui, &self.live.bg_lines, agents, self.now_ms())
    }

    /// Tab badge: running agents, running processes (red when one failed).
    pub(super) fn badge(&self, tab: Tab) -> Option<(u32, BadgeKind)> {
        match tab {
            Tab::Agents => {
                let n = self.agents_state()?.running() as u32;
                (n > 0).then_some((n, BadgeKind::Running))
            }
            Tab::Bg => {
                let (running, failed) = bg_model::counts(&self.live.bg, &self.live.bg_alive);
                if failed > 0 {
                    Some((running.max(failed) as u32, BadgeKind::Failed))
                } else {
                    (running > 0).then_some((running as u32, BadgeKind::Running))
                }
            }
            Tab::Review => {
                let n = self.review.unreviewed() as u32;
                (n > 0).then_some((n, BadgeKind::Review))
            }
            _ => None,
        }
    }

    /// Right side of the pane header for the Agents and Bg tabs.
    pub(super) fn tab_header_right(&self, tab: Tab) -> String {
        match tab {
            Tab::Agents => match self.agents_state().map(AgentsState::tokens).filter(|t| *t > 0) {
                Some(t) => format!("agents {} tok", tokens(t)),
                None => String::new(),
            },
            Tab::Bg => {
                let (running, failed) = bg_model::counts(&self.live.bg, &self.live.bg_alive);
                format!("{running} running · {failed} failed")
            }
            Tab::Fun => self.fun_header_note(),
            _ => String::new(),
        }
    }

    /// The question waiting for `y` / `n`, if any.
    pub(super) fn prompt(&self) -> Option<String> {
        if self.agents_ui.confirm_stop && self.tab == Tab::Agents {
            let name = super::agents_model::selected(self.agents_state()?, self.agents_sel)?.name.clone();
            return Some(format!("stop agent {name}? y yes · n no"));
        }
        if self.bg_ui.confirm_kill && self.tab == Tab::Bg {
            let i = bg_model::selected_index(&self.live.bg, &self.bg_ui);
            return Some(format!("kill {}? y yes · n no", self.live.bg.get(i)?.cmd.lines().next()?));
        }
        if self.tab == Tab::Review {
            return self.review.confirm_text();
        }
        None
    }

    /// Bottom-bar hints and right-hand note for the Agents and Bg tabs.
    pub(super) fn tab_bar(&self) -> Option<(Vec<(String, String)>, &'static str)> {
        let h = |k: &str, l: &str| (k.to_string(), l.to_string());
        let own = |v: Vec<(&str, &str)>| v.into_iter().map(|(k, l)| h(k, l)).collect::<Vec<_>>();
        match self.tab {
            Tab::Agents => {
                let (hints, note) = if self.agents_ui.confirm_stop {
                    (vec![h("y", "stop"), h("n", "cancel")], "tracked from hooks")
                } else if self.agents_ui.input_focused {
                    (vec![h("enter", "send to agent"), h("esc", "leave box")], "tracked from hooks")
                } else {
                    (own(agents_hints()), "tracked from hooks")
                };
                Some((hints, note))
            }
            Tab::Bg => {
                let ui = &self.bg_ui;
                let hints = if ui.confirm_kill {
                    vec![h("y", "kill"), h("n", "cancel")]
                } else if ui.attach.is_some() {
                    vec![h("enter", "send line"), h("esc", "leave")]
                } else if ui.search_typing {
                    vec![h("enter", "keep"), h("esc", "clear")]
                } else {
                    own(bg_hints())
                };
                Some((hints, "logs kept in ~/.nook/bg/"))
            }
            Tab::Review => {
                let ui = &self.review;
                let hints = if ui.confirm.is_some() {
                    vec![h("y", "revert"), h("n", "cancel")]
                } else if ui.note_input.is_some() {
                    vec![h("enter", "save note"), h("esc", "cancel")]
                } else if ui.commit_focus {
                    vec![h("ctrl+enter", "commit"), h("enter", "new line"), h("esc", "leave box")]
                } else {
                    review_hints().into_iter().map(|(k, l)| h(k, l)).collect()
                };
                Some((hints, "since last commit · git diff HEAD"))
            }
            Tab::Fun => Some((self.fun.as_ref()?.hints(), crate::ui::fun::SAVES_NOTE)),
            _ => None,
        }
    }
}
