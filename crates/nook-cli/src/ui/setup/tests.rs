use std::sync::MutexGuard;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::*;
use crate::glyphs;
use crate::ui::ASCII_LOCK;

fn lock() -> MutexGuard<'static, ()> {
    let g = ASCII_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    glyphs::set_ascii(false);
    g
}

fn s(x: &str) -> String {
    x.to_string()
}

fn steps(current: usize) -> Vec<StepRow> {
    let names = ["welcome", "claude code", "github accounts", "shell and prompt", "explorer menu", "done"];
    names
        .iter()
        .enumerate()
        .map(|(i, n)| StepRow {
            name: s(n),
            status: if i < current { s("done") } else { String::new() },
            state: match i {
                _ if i < current => StepState::Done,
                _ if i == current => StepState::Current,
                _ => StepState::Todo,
            },
        })
        .collect()
}

fn github() -> SetupView {
    SetupView {
        steps: steps(2),
        current: 2,
        spin: 0,
        can_skip: true,
        primary: s("continue"),
        card: StepCard {
            title: s("Connect your GitHub accounts"),
            lead: s("So you can clone any of your repos, or create a new one, without leaving nook. \
                     Add as many accounts as you use."),
            blocks: vec![
                Block::Numbered {
                    n: 1,
                    text: s("Your browser opened"),
                    value: Some(s("github.com/login/device")),
                    emphasis: false,
                },
                Block::Numbered { n: 2, text: s("Enter this code and approve"), value: Some(s("F3KD-82QA")), emphasis: true },
                Block::Waiting { text: s("waiting for approval") },
                Block::KeyRow { keys: vec![(s("c"), s("copy code")), (s("o"), s("reopen browser"))] },
                Block::Table {
                    title: s("Permissions asked"),
                    rows: vec![
                        (s("repo"), s("list, clone and create your repositories"), Tone::Accent),
                        (s("read:org"), s("see repositories of your organizations"), Tone::Accent),
                        (s("workflow"), s("push changes to GitHub Actions files"), Tone::Accent),
                        (s("not asked"), s("delete_repo, admin, billing"), Tone::Muted),
                    ],
                },
                Block::Note {
                    text: s("Sign-in runs through the GitHub CLI. Tokens stay in Windows Credential Manager, \
                             never in nook's files."),
                },
                Block::Accounts {
                    rows: vec![
                        AccountRow {
                            login: s("MisbahKhan0009"),
                            active: true,
                            line1: s("personal · 64 repos"),
                            line2: s("orgs: BigMatrixLab (18 repos)"),
                            pending: None,
                        },
                        AccountRow {
                            login: s("second account"),
                            active: false,
                            line1: s("code F3KD-82QA"),
                            line2: String::new(),
                            pending: Some(s("signing in")),
                        },
                    ],
                },
                Block::Input { label: s("Where new clones go"), value: s("D:\\projects\\"), cursor: 12 },
            ],
        },
    }
}

fn checks_view() -> SetupView {
    let row = |checked, label: &str, detail: &str, state| CheckRow { checked, label: s(label), detail: s(detail), state };
    SetupView {
        steps: steps(3),
        current: 3,
        can_skip: true,
        primary: s("apply"),
        card: StepCard {
            title: s("Shell and prompt"),
            lead: s("Pick what nook sets up for PowerShell."),
            blocks: vec![Block::Checks {
                rows: vec![
                    row(true, "Starship prompt", "winget install Starship.Starship", CheckState::Done),
                    row(true, "PowerShell profile", "adds 2 lines", CheckState::Todo),
                    row(false, "Windows Terminal scheme", "nook", CheckState::Failed(s("settings.json not found"))),
                    row(true, "Add nook to PATH", "", CheckState::Todo),
                ],
                cursor: 1,
            }],
        },
        ..Default::default()
    }
}

fn plan_view() -> SetupView {
    SetupView {
        steps: steps(4),
        current: 4,
        primary: s("apply"),
        card: StepCard {
            title: s("Explorer menu"),
            lead: s("Add Open with nook to the right-click menu of folders."),
            blocks: vec![Block::Plan {
                lines: vec![
                    s("create HKCU\\Software\\Classes\\Directory\\shell\\nook"),
                    s("create HKCU\\Software\\Classes\\Directory\\Background\\shell\\nook"),
                ],
            }],
        },
        ..Default::default()
    }
}

fn render(w: u16, h: u16, v: &SetupView) -> Buffer {
    let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
    setup_screen(&mut buf, Rect::new(0, 0, w, h), v);
    buf
}

fn row_text(buf: &Buffer, y: u16) -> String {
    (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect()
}

fn find(buf: &Buffer, needle: &str) -> Option<(u16, u16)> {
    (0..buf.area.height).find_map(|y| {
        let t: Vec<&str> = (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect();
        let line = t.concat();
        // Map byte offset back to a column (all symbols are single-cell here).
        line.find(needle).map(|b| (line[..b].chars().count() as u16, y))
    })
}

fn all_text(buf: &Buffer) -> String {
    (0..buf.area.height).map(|y| row_text(buf, y)).collect::<Vec<_>>().join("\n")
}

fn fg(buf: &Buffer, needle: &str) -> Color {
    let (x, y) = find(buf, needle).unwrap_or_else(|| panic!("missing {needle:?}"));
    buf[(x, y)].fg
}

#[test]
fn github_step_matches_design() {
    let _g = lock();
    let buf = render(184, 43, &github());
    let text = all_text(&buf);
    for want in [
        "█▄ █ █▀█ █▀█ █▄▀",
        "█ ▀█ █▄█ █▄█ █ █",
        "a quiet place for Claude Code · setup",
        "✓ welcome",
        "● github accounts",
        "○ shell and prompt",
        "Connect your GitHub accounts",
        "github.com/login/device",
        "F 3 K D - 8 2 Q A",
        "⣾",
        "waiting for approval",
        "copy code",
        "PERMISSIONS ASKED",
        "not asked",
        "CONNECTED",
        "MisbahKhan0009",
        "✓ active",
        "signing in",
        "add another account",
        "WHERE NEW CLONES GO",
        "D:\\projects\\",
        "step 3 of 6 · everything can be changed later with nook setup",
        "esc back",
        "s skip for now",
        "enter  continue",
    ] {
        assert!(text.contains(want), "missing {want:?}\n{text}");
    }
    // Measured colours.
    assert_eq!(fg(&buf, "█▄ █"), ACCENT);
    assert_eq!(fg(&buf, "● github"), ACCENT);
    assert_eq!(fg(&buf, "✓ welcome"), TEXT_2);
    assert_eq!(fg(&buf, "○ shell"), MUTED);
    assert_eq!(fg(&buf, "a quiet"), MUTED);
    assert_eq!(fg(&buf, "Connect your"), TEXT);
    assert_eq!(fg(&buf, "github.com/login"), ACCENT);
    assert_eq!(fg(&buf, "F 3 K D"), TEXT);
    assert_eq!(fg(&buf, "✓ active"), ACCENT);
    assert_eq!(fg(&buf, "nook setup"), TEXT);
    assert_eq!(fg(&buf, "repo "), ACCENT);
    assert_eq!(fg(&buf, "not asked"), MUTED);
    let (bx, by) = find(&buf, "enter  continue").unwrap();
    assert_eq!(buf[(bx, by)].bg, ACCENT);
    assert_eq!(buf[(bx + 2, by)].fg, BG_BAR);
    let (ex, ey) = find(&buf, "esc back").unwrap();
    assert_eq!(buf[(ex, ey)].bg, LINE);
    // Card background and border, code box border.
    let (tx, ty) = find(&buf, "Connect your").unwrap();
    assert_eq!(buf[(tx, ty)].bg, BG_BAR);
    assert_eq!(buf[(0, 20)].bg, BG_PANE);
    let (cx, cy) = find(&buf, "F 3 K D").unwrap();
    assert_eq!(buf[(cx - 4, cy)].fg, ACCENT, "code box border");
    // Card is 130 wide and centred: a border at column 27.
    assert_eq!(buf[(27, ty - 2)].fg, LINE);
    // Two columns: the accounts panel is to the right of the main column.
    let (ax, _) = find(&buf, "MisbahKhan0009").unwrap();
    assert!(ax > 27 + 70, "side column at {ax}");
    // Footer is the last row; nothing outside the buffer.
    assert!(row_text(&buf, 42).contains("enter  continue"));
}

#[test]
fn code_box_has_waiting_and_keys_beside_it() {
    let _g = lock();
    let buf = render(184, 43, &github());
    let (_, cy) = find(&buf, "F 3 K D").unwrap();
    let (_, wy) = find(&buf, "waiting for approval").unwrap();
    let (_, ky) = find(&buf, "copy code").unwrap();
    assert_eq!(wy + 1, cy, "waiting on the row above the code");
    assert_eq!(ky, cy, "keys on the code row");
}

#[test]
fn checks_card() {
    let _g = lock();
    let buf = render(140, 40, &checks_view());
    let text = all_text(&buf);
    for want in ["[✓] Starship prompt", "[ ] Windows Terminal scheme", "✓ done", "✗ settings.json not found", "apply"] {
        assert!(text.contains(want), "missing {want:?}\n{text}");
    }
    let (px, py) = find(&buf, "PowerShell profile").unwrap();
    assert_eq!(buf[(px, py)].bg, LINE, "cursor row highlighted");
    assert_eq!(buf[(px - 6, py)].fg, ACCENT, "cursor marker");
    let (sx, sy) = find(&buf, "Starship prompt").unwrap();
    assert_eq!(buf[(sx, sy)].bg, BG_BAR);
    assert_eq!(fg(&buf, "✗ settings"), DANGER);
    assert!(!text.contains("CONNECTED"));
}

#[test]
fn plan_card() {
    let _g = lock();
    let buf = render(140, 40, &plan_view());
    let text = all_text(&buf);
    assert!(text.contains("EXACT CHANGES"));
    assert!(text.contains("▸ create HKCU\\Software\\Classes\\Directory\\shell\\nook"));
    let (x, y) = find(&buf, "create HKCU").unwrap();
    assert_eq!(buf[(x, y)].bg, BG_PANE);
    assert_eq!(buf[(x, y)].fg, TEXT_2);
    // No skip button without can_skip; no back button on... step 5, back is there.
    assert!(!text.contains("skip for now"));
    assert!(text.contains("esc back"));
}

#[test]
fn narrow_hides_the_rail() {
    let _g = lock();
    let buf = render(80, 40, &github());
    let text = all_text(&buf);
    assert!(!text.contains("○ shell and prompt"));
    assert!(row_text(&buf, 0).contains("step 3 of 6"));
    assert!(text.contains("Connect your GitHub accounts"));
    // The side column folds into the main one.
    assert!(text.contains("MisbahKhan0009"));
    assert!(text.contains("enter  continue"));
    let wide = render(184, 43, &github());
    assert!(!row_text(&wide, 0).contains("step 3 of 6"));
}

#[test]
fn hints() {
    let v = github();
    let h = setup_hints(&v);
    assert_eq!(h.iter().map(|(k, _)| *k).collect::<Vec<_>>(), ["esc", "s", "enter"]);
    assert_eq!(h[2].1, "continue");
    let first = SetupView { current: 0, ..github() };
    assert_eq!(setup_hints(&first)[0].0, "s");
}

#[test]
fn never_panics_at_any_size() {
    let _g = lock();
    for v in [github(), checks_view(), plan_view(), SetupView::default()] {
        for w in (0..=60).chain([99, 100, 101, 130, 184, 300]) {
            for h in (0..=50).chain([100]) {
                render(w, h, &v);
            }
        }
    }
}

#[test]
fn offset_area_is_clipped() {
    let _g = lock();
    let mut buf = Buffer::empty(Rect::new(0, 0, 60, 20));
    setup_screen(&mut buf, Rect::new(30, 10, 100, 50), &github());
    setup_screen(&mut buf, Rect::new(200, 200, 10, 10), &github());
}

#[test]
fn ascii_fallback_has_no_wide_glyphs() {
    let _g = lock();
    glyphs::set_ascii(true);
    let v = github();
    let text = all_text(&render(184, 43, &v));
    glyphs::set_ascii(false);
    for bad in ['✓', '●', '○', '✗', '█', '▀', '▄', '⣾', '▌', '▸', '─', '│', '┌'] {
        assert!(!text.contains(bad), "{bad:?} left in ASCII mode\n{text}");
    }
    assert!(text.contains("v welcome"));
    assert!(text.contains("* github accounts"));
    assert!(text.contains("o shell and prompt"));
    assert!(text.contains("signing in"));
}

#[test]
fn spinner_frames() {
    let _g = lock();
    assert_eq!(spinner(0), "⣾");
    assert_eq!(spinner(8), "⣾");
    assert_ne!(spinner(1), spinner(0));
    glyphs::set_ascii(true);
    assert_eq!(spinner(0), "|");
    glyphs::set_ascii(false);
}

#[test]
fn failed_and_skipped_steps_in_the_rail() {
    let _g = lock();
    let mut v = checks_view();
    v.steps[1].state = StepState::Failed;
    v.steps[1].status = s("not found");
    v.steps[0].state = StepState::Skipped;
    let buf = render(184, 43, &v);
    let text = all_text(&buf);
    assert!(text.contains("✗ claude code"));
    assert!(text.contains("- welcome"));
    assert_eq!(fg(&buf, "✗ claude code"), DANGER);
    assert_eq!(fg(&buf, "not found"), DANGER);
}

const STARSHIP: &str = include_str!("../../../../../assets/starship.toml");

#[test]
fn starship_theme_is_valid_toml_in_the_palette() {
    let t: toml::Table = STARSHIP.parse().expect("starship.toml parses");
    let format = t["format"].as_str().unwrap();
    for m in ["$directory", "$git_branch", "$git_status", "$fill", "$cmd_duration", "$status", "$time", "$character"] {
        assert!(format.contains(m), "format lacks {m}");
    }
    assert_eq!(format.matches("$line_break").count(), 1, "two lines");
    let ch = t["character"].as_table().unwrap();
    assert!(ch["success_symbol"].as_str().unwrap().contains("#7AB86B"));
    assert!(ch["error_symbol"].as_str().unwrap().contains("#D97A6C"));
    assert!(t["status"]["format"].as_str().unwrap().contains("exit $status"));
    assert_eq!(t["time"]["time_format"].as_str(), Some("%H:%M"));
    assert_eq!(t["status"]["disabled"].as_bool(), Some(false));
    assert_eq!(t["time"]["disabled"].as_bool(), Some(false));
    assert!(t["fill"].is_table());
    // Every colour is a palette colour.
    let palette: Vec<String> =
        [ACCENT, MUTED, TEXT_2, WARN, DANGER, TEXT, ACCENT_DIM].iter().map(|c| hex(*c).to_uppercase()).collect();
    for (i, _) in STARSHIP.match_indices('#') {
        let h = &STARSHIP[i..i + 7];
        if h[1..].chars().all(|c| c.is_ascii_hexdigit()) {
            assert!(palette.contains(&h.to_uppercase()), "{h} is not in the palette");
        }
    }
    assert!(!STARSHIP.contains('\r'), "LF line endings");
    assert!(STARSHIP.contains("STARSHIP_CONFIG"));
}
