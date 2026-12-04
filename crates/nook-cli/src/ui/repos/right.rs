//! Right column: the selected repo and its action, then the new-repository form.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::{
    FIELD_ABOUT, FIELD_NAME, FIELD_OWNER, FIELD_START_WITH, FIELD_VISIBILITY, FormView, ReposFocus,
    ReposView, SelectedView,
};
use crate::glyphs::{Glyph, g};
use crate::theme::*;
use crate::ui::boxes::{boxed, hrule, put_in, put_to, wrap};
use crate::ui::draw::{bold, fill, st, truncate};
use crate::ui::screen_bar::rule_header;

/// Label column width (`visibility`, `start with`) plus a gap.
const LABEL_W: u16 = 12;

/// Draw into `area`; its first column is the border and stays untouched.
pub(super) fn draw_right(buf: &mut Buffer, area: Rect, v: &ReposView) {
    if area.width < 24 || area.height < 4 {
        return;
    }
    let (x0, x1) = (area.x + 1, area.right());
    let (ix, end) = (area.x + 3, area.right() - 2);

    // Progress line pinned to the bottom, with a rule above it.
    let mut limit = area.bottom();
    if let Some(p) = &v.progress {
        let lines = wrap(p, end - ix);
        let n = lines.len().clamp(1, 2) as u16;
        if area.height > n + 8 {
            limit = area.bottom() - n - 1;
            hrule(buf, area, x0, x1, limit);
            for (i, l) in lines.iter().take(n as usize).enumerate() {
                put_in(buf, area, ix, limit + 1 + i as u16, l, st(ACCENT, BG_PANE));
            }
        }
    }
    let clip = Rect { height: limit - area.y, ..area };

    let sel_right = v.selected.as_ref().map(|_| ("enter", ACCENT));
    rule_header(buf, clip, (x0, x1), area.y, "Selected", MUTED, sel_right);
    let mut y = area.y + 3;
    y = draw_selected(buf, clip, (ix, end), y, v.selected.as_ref());
    y += 1;

    rule_header(buf, clip, (x0, x1), y, "New repository", TEXT, Some(("^N", MUTED)));
    y += 3;
    draw_form(buf, clip, (ix, end), y, &v.form, v.focus == ReposFocus::Form);
}

fn draw_selected(buf: &mut Buffer, clip: Rect, (ix, end): (u16, u16), mut y: u16, s: Option<&SelectedView>) -> u16 {
    let Some(s) = s else {
        put_in(buf, clip, ix, y, "Nothing selected.", st(MUTED, BG_PANE));
        return y + 1;
    };
    let name = truncate(&s.full_name, end - ix);
    put_to(buf, clip, ix, y, &name, bold(st(TEXT, BG_PANE)), end);
    y += 1;
    let vx = ix + LABEL_W;
    let (text, tone) = &s.status;
    for (key, val, fg) in
        [("branch", &s.branch, TEXT), ("clone to", &s.clone_to, TEXT), ("status", text, tone.color())]
    {
        put_in(buf, clip, ix, y, key, st(MUTED, BG_PANE));
        put_to(buf, clip, vx, y, &truncate(val, end.saturating_sub(vx)), st(fg, BG_PANE), end);
        y += 1;
    }
    y += 1;
    let btn = Rect { x: ix - 1, y, width: end - ix + 2, height: 1 };
    if btn.intersection(clip) == btn {
        fill(buf, btn, ACCENT);
        let label = truncate(&format!("enter  {}", s.action_label), btn.width.saturating_sub(2));
        put_to(buf, clip, btn.x + 1, y, &label, bold(st(BG_BAR, ACCENT)), btn.right());
    }
    y + 1
}

/// A form field's spans, as (text, color) pieces.
type Spans = Vec<(String, Color)>;

fn field_spans(f: &FormView, i: usize, focused: bool) -> Spans {
    let s = |t: &str, c: Color| (t.to_string(), c);
    let mark = |on: bool| if on { s(g(Glyph::Check), ACCENT) } else { s(g(Glyph::Circle), MUTED) };
    match i {
        FIELD_OWNER => vec![(format!("{} {}", f.owner, g(Glyph::TriDown)), TEXT)],
        FIELD_NAME if f.name.is_empty() && !focused => vec![s("repository name", MUTED)],
        FIELD_NAME if focused => vec![(f.name.clone(), TEXT), s(g(Glyph::BarLeft), ACCENT)],
        FIELD_NAME => vec![(f.name.clone(), TEXT)],
        FIELD_ABOUT if f.about.is_empty() => vec![s("optional description", MUTED)],
        FIELD_ABOUT => vec![(f.about.clone(), TEXT)],
        FIELD_VISIBILITY => {
            let (a, b) = if f.private { (ACCENT, MUTED) } else { (MUTED, ACCENT) };
            vec![
                s(if f.private { g(Glyph::Dot) } else { g(Glyph::Circle) }, a),
                s(" private   ", if f.private { TEXT } else { MUTED }),
                s(if f.private { g(Glyph::Circle) } else { g(Glyph::Dot) }, b),
                s(" public", if f.private { MUTED } else { TEXT }),
            ]
        }
        FIELD_START_WITH => {
            let gi = f.gitignore.as_deref();
            vec![
                mark(f.readme),
                s(" README  ", TEXT),
                mark(gi.is_some()),
                (format!(" .gitignore{}", gi.map(|t| format!(": {t}")).unwrap_or_default()), TEXT),
            ]
        }
        _ => vec![(format!("{} {}", f.license.as_deref().unwrap_or("none"), g(Glyph::TriDown)), TEXT_2)],
    }
}

const LABELS: [&str; 6] = ["owner", "name", "about", "visibility", "start with", "license"];

fn draw_form(buf: &mut Buffer, clip: Rect, (ix, end): (u16, u16), mut y: u16, f: &FormView, on: bool) {
    let fx = ix + LABEL_W;
    let fw = end.saturating_sub(fx);
    if fw < 8 {
        return;
    }
    let note = wrap(&f.note, end - ix);
    let err = f.error.as_deref().map(|e| wrap(e, end - ix)).unwrap_or_default();
    let extra = note.len() as u16 + err.len().min(3) as u16 + u16::from(!err.is_empty());
    // Boxed fields when the form fits that way (3 rows per input, boxed button).
    let avail = clip.bottom().saturating_sub(y);
    let boxed_mode = avail >= 9 + 3 + 1 + 3 + 1 + extra;

    for (i, label) in LABELS.iter().enumerate() {
        let focused = on && f.field == i;
        let spans = field_spans(f, i, focused);
        let is_input = i <= FIELD_ABOUT;
        let h = if is_input && boxed_mode { 3 } else { 1 };
        let text_y = if h == 3 { y + 1 } else { y };
        let lfg = if focused { TEXT } else { MUTED };
        put_in(buf, clip, ix, text_y, label, st(lfg, BG_PANE));
        if focused {
            put_in(buf, clip, ix - 1, text_y, g(Glyph::BarLeft), st(ACCENT, BG_PANE));
        }
        let mut x = fx;
        if is_input && h == 3 {
            let r = Rect { x: fx, y, width: fw, height: 3 };
            boxed(buf, clip, r, if focused { ACCENT } else { SELECT }, BG_PANE, false);
            x = fx + 2;
        } else if is_input {
            fill(buf, Rect { x: fx, y, width: fw, height: 1 }.intersection(clip), BG_BAR);
            x = fx + 1;
        }
        let bg = if is_input && h == 1 { BG_BAR } else { BG_PANE };
        for (t, c) in spans {
            let room = end.saturating_sub(if h == 3 { 2 } else { 0 });
            x = put_to(buf, clip, x, text_y, &t, st(c, bg), room);
        }
        y += h;
    }

    // Create button.
    y += 1;
    let label = "  create, clone and open";
    if boxed_mode {
        let r = Rect { x: ix, y, width: end - ix, height: 3 };
        if boxed(buf, clip, r, SELECT, BG_PANE, false) {
            let x = put_to(buf, clip, ix + 2, y + 1, "^enter", st(ACCENT, BG_PANE), end - 2);
            put_to(buf, clip, x, y + 1, label, st(TEXT, BG_PANE), end - 2);
        }
        y += 3;
    } else {
        fill(buf, Rect { x: ix, y, width: end - ix, height: 1 }.intersection(clip), BG_BAR);
        let x = put_to(buf, clip, ix + 1, y, "^enter", st(ACCENT, BG_BAR), end);
        put_to(buf, clip, x, y, label, st(TEXT, BG_BAR), end);
        y += 1;
    }
    for l in err.iter().take(3) {
        put_in(buf, clip, ix, y, l, st(DANGER, BG_PANE));
        y += 1;
    }
    y += 1;
    for l in &note {
        put_in(buf, clip, ix, y, l, st(MUTED, BG_PANE));
        y += 1;
    }
}
