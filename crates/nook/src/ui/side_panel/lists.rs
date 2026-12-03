//! Todos, Git and Connections sections.

use super::model::{GitFileView, SidePanelModel, TodoStatus};
use super::row::{Row, Section, Seg, dash, seg, segs_width};
use crate::glyphs::{Glyph, g};
use crate::theme::*;
use crate::ui::draw::{truncate, width};

/// `done / total` header and one row per todo, at most `max` rows (the active one stays in view).
pub fn todos(m: &SidePanelModel, iw: u16, max: usize) -> Section {
    let list = m.todos.as_deref().filter(|l| !l.is_empty());
    let Some(list) = list else {
        return Section { title: "Todos", right: vec![dash()], body: vec![Row::left(vec![dash()])] };
    };
    let done = list.iter().filter(|t| t.status == TodoStatus::Done).count();
    let shown = list.len().min(max.max(1));
    let first = list.iter().position(|t| t.status != TodoStatus::Done).unwrap_or(0);
    let start = first.min(list.len() - shown);
    let text_w = iw.saturating_sub(2);
    let body = list[start..start + shown]
        .iter()
        .map(|t| {
            let (glyph, gc, tc) = match t.status {
                TodoStatus::Done => (Glyph::Check, ACCENT, MUTED),
                TodoStatus::Active => (Glyph::TriRight, ACCENT, TEXT),
                TodoStatus::Pending => (Glyph::Circle, MUTED, TEXT_2),
            };
            Row::left(vec![seg(g(glyph), gc), seg(format!(" {}", truncate(&t.text, text_w)), tc)])
        })
        .collect();
    Section { title: "Todos", right: vec![seg(format!("{done} / {}", list.len()), MUTED)], body }
}

/// `branch ↑a ↓b` header and the changed files, at most `max` rows.
pub fn git(m: &SidePanelModel, iw: u16, max: usize) -> Section {
    let Some(gv) = &m.git else {
        let right = match &m.git_branch {
            Some(b) => vec![seg(truncate(b, iw.saturating_sub(8)), TEXT)],
            None => vec![dash()],
        };
        return Section { title: "Git", right, body: vec![Row::left(vec![dash()])] };
    };
    let ab = vec![
        seg(format!(" {}{}", g(Glyph::Up), gv.ahead), if gv.ahead > 0 { ACCENT } else { MUTED }),
        seg(format!(" {}{}", g(Glyph::Down), gv.behind), MUTED),
    ];
    let bw = iw.saturating_sub(3 + 1 + segs_width(&ab));
    let mut right = vec![seg(truncate(&gv.branch, bw), TEXT)];
    right.extend(ab);
    let body = if gv.files.is_empty() {
        vec![Row::left(vec![seg("no changes", MUTED)])]
    } else {
        gv.files.iter().take(max.max(1)).map(|f| file_row(f, iw)).collect()
    };
    Section { title: "Git", right, body }
}

fn file_row(f: &GitFileView, iw: u16) -> Row {
    let color = match f.status {
        'M' => WARN,
        'A' => ACCENT,
        'D' => DANGER,
        '?' => MUTED,
        _ => INFO,
    };
    let mut right: Vec<Seg> = Vec::new();
    if let Some(a) = f.added.filter(|&a| a > 0) {
        right.push(seg(format!("+{a}"), ACCENT));
    }
    if let Some(r) = f.removed.filter(|&r| r > 0) {
        if !right.is_empty() {
            right.push(seg(" ", MUTED));
        }
        right.push(seg(format!("-{r}"), DANGER));
    }
    let rw = segs_width(&right);
    let path_w = iw.saturating_sub(2 + rw + u16::from(rw > 0));
    Row::lr(vec![seg(f.status.to_string(), color), seg(format!(" {}", truncate_left(&f.path, path_w)), TEXT)], right)
}

/// Cut `path` to `max` cells from the left (`…/dir/file.rs`), keeping the file name.
pub fn truncate_left(path: &str, max: u16) -> String {
    if width(path) <= max {
        return path.to_string();
    }
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    if width(name) >= max {
        return truncate(name, max);
    }
    let mut tail: Vec<char> = Vec::new();
    let mut used = 1u16; // the leading `…`
    for ch in path.chars().rev() {
        let cw = width(ch.encode_utf8(&mut [0; 4]));
        if used + cw > max {
            break;
        }
        used += cw;
        tail.push(ch);
    }
    tail.reverse();
    format!("…{}", tail.into_iter().collect::<String>())
}

/// `mcp` and `hooks` rows plus the last hook failure.
pub fn connections(m: &SidePanelModel, iw: u16) -> Section {
    let mut body = Vec::new();
    let mcp_right = match &m.mcp {
        None => vec![dash()],
        Some(list) if list.is_empty() => vec![seg("none", MUTED)],
        Some(list) => mcp_segs(list, iw.saturating_sub(5)),
    };
    body.push(Row::lr(vec![seg("mcp", MUTED)], mcp_right));

    let mut hooks: Vec<Seg> = Vec::new();
    if let Some(ok) = m.hooks_ok {
        hooks.push(seg(format!("{ok} ok"), ACCENT));
    }
    if m.hooks_failed > 0 {
        if !hooks.is_empty() {
            hooks.push(seg("  ", MUTED));
        }
        hooks.push(seg(format!("{} failed", m.hooks_failed), DANGER));
    }
    if hooks.is_empty() {
        hooks.push(dash());
    }
    body.push(Row::lr(vec![seg("hooks", MUTED)], hooks));
    if let Some(f) = m.hook_failure.as_deref().filter(|f| !f.is_empty()) {
        body.push(Row::left(vec![seg(truncate(f, iw), DANGER)]));
    }
    Section { title: "Connections", right: vec![seg("/mcp", MUTED)], body }
}

/// `● github  ● figma  ○ slack`, ending in `+n` when the rest does not fit in `avail` cells.
fn mcp_segs(list: &[super::model::McpView], avail: u16) -> Vec<Seg> {
    let mut out: Vec<Seg> = Vec::new();
    let mut used = 0u16;
    for (i, s) in list.iter().enumerate() {
        let sep = if out.is_empty() { 0 } else { 2 };
        let entry = width(&s.name) + 2;
        let left = list.len() - i - 1;
        let reserve = if left > 0 { 3 + digits(left) } else { 0 };
        if used + sep + entry + reserve > avail {
            let more = list.len() - i;
            let sep = if out.is_empty() { "" } else { "  " };
            out.push(seg(format!("{sep}+{more}"), MUTED));
            return out;
        }
        if sep > 0 {
            out.push(seg("  ", MUTED));
        }
        let (glyph, gc, tc) = if s.ok { (Glyph::Dot, ACCENT, TEXT) } else { (Glyph::Circle, MUTED, MUTED) };
        out.push(seg(g(glyph), gc));
        out.push(seg(format!(" {}", s.name), tc));
        used += sep + entry;
    }
    out
}

fn digits(n: usize) -> u16 {
    n.to_string().len() as u16
}
