//! Draws the whole workspace into a ratatui `Buffer`. Shared by the real terminal loop and
//! the headless snapshot, so both show exactly the same thing.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::{App, chips, side_model};
use super::keys::Focus;
use super::tabs::Tab;
use crate::glyphs;
use crate::pty_view::PtyView;
use crate::theme::*;
use crate::ui::draw::{fill, put, st, truncate, width};
use crate::ui::{
    BottomBarModel, TabItem, TopBarModel, bottom_bar_hits, pane_header, side_panel, toasts, top_bar_spans,
};

const ENDED: &str = "session ended · enter to restart · ctrl+r launcher";

/// Draw everything and return where the terminal cursor should go (None = hidden).
pub fn draw(app: &mut App, buf: &mut Buffer) -> Option<(u16, u16)> {
    let area = buf.area;
    app.relayout(area);
    if let Some(host) = app.overlay.as_mut() {
        host.draw(buf, area);
        return None;
    }
    let l = app.layout;
    fill(buf, area, BG_PANE);

    let top = TopBarModel {
        project: app.project.clone(),
        tabs: Tab::ALL.iter().map(|t| TabItem { label: t.label().into(), badge: app.badge(*t) }).collect(),
        active: app.tab.index(),
        stats: app.stats.clone(),
        // Fun's note (music title, save folder) belongs to the bottom bar, as in the design.
        note: Some(app.tab_header_right(app.tab))
            .filter(|n| app.tab.full_screen() && app.tab != Tab::Fun && !n.is_empty()),
        clock: chrono::Local::now().format("%H:%M").to_string(),
    };
    let spans = (app.tab == Tab::Review).then(|| review_spans(app));
    app.tab_hits = top_bar_spans(buf, l.top, &top, spans.as_deref());

    if let Some(r) = l.explorer {
        let focused = app.focus == Focus::Explorer && app.palette.is_none();
        app.explorer.render(buf, r, focused);
    }
    draw_center(app, buf);
    if let Some(r) = l.side {
        let tz = *chrono::Local::now().offset();
        let now = app.live.now.unwrap_or_else(|| chrono::Utc::now().timestamp());
        let model = side_model::build(
            app.live.session.as_ref(),
            app.live.git.as_ref(),
            app.git_branch.as_deref(),
            app.live.mcp.as_deref(),
            &app.cfg,
            now,
            tz,
        );
        side_panel(buf, r, &model);
    }
    let notify = matches!(app.tab, Tab::Claude | Tab::Shell).then_some(app.notify.enabled);
    app.notify.bar_hit = bottom_bar_hits(buf, l.bottom, &bottom_model(app), notify);
    if app.peek {
        crate::ui::peek_overlay(buf, l.center, &app.bg_view());
    }

    let (views, ids) = app.notify.views(std::time::Instant::now());
    let body = Rect { x: 0, y: area.y + 1, width: area.width, height: area.height.saturating_sub(2) };
    app.notify.hits = toasts(buf, body, &views).into_iter().zip(ids).collect();

    if let Some(p) = app.palette.as_mut() {
        return Some(p.render(buf, area));
    }
    if app.focus == Focus::Pane && app.tab.is_pty() {
        let content = l.content;
        let pane = app.pane_mut()?;
        return if pane.exited().is_none() { pane.cursor(content) } else { None };
    }
    None
}

fn draw_center(app: &mut App, buf: &mut Buffer) {
    let l = app.layout;
    fill(buf, l.center, BG_PANE);
    // Agents and bg draw their own headers over the whole body, like their designs.
    match app.tab {
        Tab::Agents => return crate::ui::agents_screen(buf, l.center, &app.agents_view()),
        Tab::Bg => return crate::ui::bg_screen(buf, l.center, &app.bg_view()),
        Tab::Review => return crate::ui::review_screen(buf, l.center, &app.review.view()),
        Tab::Fun => return app.draw_fun(buf),
        _ => {}
    }
    let right = match app.tab {
        Tab::Claude => {
            let st = app.live.session.as_ref();
            crate::ui::fmt::session_header(st.and_then(|s| s.model.as_deref()), st.and_then(|s| s.duration_ms))
        }
        Tab::Shell => app.shell_label.clone(),
        Tab::Agents | Tab::Bg | Tab::Review | Tab::Fun => app.tab_header_right(app.tab),
    };
    let focused = app.focus == Focus::Pane;
    pane_header(buf, l.header, app.tab.header(), &right, focused);
    let content = l.content;
    let is_claude = app.tab == Tab::Claude;
    let prompts = app.live.session.as_ref().map(|s| s.prompts.as_slice()).filter(|p| !p.is_empty());
    let (pane, err) = match app.tab {
        Tab::Claude => (&mut app.claude, &app.claude_err),
        _ => (&mut app.shell_pane, &app.shell_err),
    };
    match (pane, err) {
        (Some(p), _) => {
            if p.exited().is_none() {
                p.render(content, buf);
                if let Some(st) = prompts.filter(|_| is_claude) {
                    chips::overlay(buf, content, &p.screen_rows(), st);
                }
            } else {
                centered(buf, content, 0, ENDED, MUTED);
            }
        }
        (None, Some(e)) => {
            let first = e.lines().next().unwrap_or("");
            centered(buf, content, -1, &format!("could not start: {first}"), DANGER);
            centered(buf, content, 1, "enter to retry", MUTED);
        }
        // Headless snapshots, or the instant before a lazy spawn: the empty pane.
        (None, None) => {}
    }
}

/// `text` in the middle of `area`, `dy` rows off center.
fn centered(buf: &mut Buffer, area: Rect, dy: i32, text: &str, fg: Color) {
    if area.is_empty() {
        return;
    }
    let text = truncate(text, area.width);
    let y = (i32::from(area.y) + i32::from(area.height / 2) + dy).clamp(i32::from(area.y), i32::from(area.bottom()) - 1);
    let x = area.x + area.width.saturating_sub(width(&text)) / 2;
    put(buf, x, y as u16, &text, st(fg, BG_PANE), area.right());
}

/// Top-bar right side on the Review tab: `<branch> ← <n> files · +a -b`.
fn review_spans(app: &App) -> Vec<(String, Color)> {
    let (n, a, r) = app.review.totals();
    let branch = app.git_branch.as_deref().unwrap_or("HEAD");
    let arrow = if glyphs::is_ascii() { "<-" } else { "←" };
    let on = |v: u32, c: Color| if v > 0 { c } else { MUTED };
    vec![
        (format!("{branch} {arrow} {n} files · "), MUTED),
        (format!("+{a}"), on(a, ACCENT)),
        (" ".into(), MUTED),
        (format!("-{r}"), on(r, DANGER)),
    ]
}

fn bottom_model(app: &mut App) -> BottomBarModel {
    let h = |k: &str, l: &str| (k.to_string(), l.to_string());
    let pty_focused = app.pty_focused();
    let ascii = glyphs::is_ascii();
    let tab_bar = app.tab_bar().filter(|_| app.palette.is_none() && app.focus == Focus::Pane);
    let hints = if let Some((hints, _)) = &tab_bar {
        hints.clone()
    } else if app.palette.is_none() && app.focus == Focus::Explorer {
        let (ud, lr) = if ascii { ("up/dn", "lt/rt") } else { ("↑↓", "←→") };
        vec![h(ud, "move"), h("enter", "open"), h(lr, "fold"), h("esc", "back")]
    } else if pty_focused {
        vec![h("^P", "palette"), h("^`", "shell"), h("alt+1-6", "tabs"), h("^Q", "quit")]
    } else {
        vec![
            h("^P", "palette"),
            h("^R", "recent"),
            h("^O", "open folder"),
            h("^G", "clone"),
            h("^B", "sidebar"),
            h("^`", "shell"),
        ]
    };
    let mut right = Vec::new();
    if let Some(q) = app.prompt() {
        right.push((q, WARN));
    }
    if let Some((msg, _)) = &app.message {
        right.push((msg.clone(), WARN));
    }
    if let Some(m) = app.bar_music() {
        right.push((m, MUTED));
    }
    if let Some((_, note)) = &tab_bar {
        right.push(((*note).to_string(), MUTED));
    } else {
        right.push((
            match &app.git_branch {
                Some(b) => format!("{} · {b}", app.shell_label),
                None => app.shell_label.clone(),
            },
            MUTED,
        ));
    }
    BottomBarModel { mode: app.tab.mode().into(), hints, right }
}
