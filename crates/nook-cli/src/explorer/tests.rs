use std::fs;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::editor::split_command;
use super::git::{counts, parse_porcelain_v2};
use super::*;

fn names(e: &Explorer) -> Vec<String> {
    e.rows.iter().map(|r| format!("{}{}", "  ".repeat(r.depth), r.entry.name)).collect()
}

fn fixture() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    for dir in ["b_dir", "A_dir", ".git", "node_modules"] {
        fs::create_dir(p.join(dir)).unwrap();
    }
    fs::write(p.join("A_dir/inner.txt"), "x").unwrap();
    fs::write(p.join("node_modules/dep.js"), "x").unwrap();
    for f in ["z.txt", "Apple.txt", ".hidden"] {
        fs::write(p.join(f), "x").unwrap();
    }
    d
}

#[test]
fn ordering_hides_git_shows_dotfiles_and_does_not_auto_expand() {
    let d = fixture();
    let e = Explorer::new(d.path().to_path_buf());
    assert_eq!(
        names(&e),
        ["A_dir", "b_dir", "node_modules", ".hidden", "Apple.txt", "z.txt"]
    );
}

#[test]
fn expand_collapse_left_right_enter() {
    let d = fixture();
    let mut e = Explorer::new(d.path().to_path_buf());
    // Right on a closed dir expands it.
    e.right();
    assert_eq!(names(&e)[..3], ["A_dir", "  inner.txt", "b_dir"]);
    // Right on an open dir steps into it; enter on the file returns it.
    e.right();
    assert_eq!(e.selected_path(), Some(d.path().join("A_dir/inner.txt").as_path()));
    assert_eq!(e.enter(), Some(d.path().join("A_dir/inner.txt")));
    // Left on a file jumps to the parent; left again collapses.
    e.left();
    assert_eq!(e.selected_path(), Some(d.path().join("A_dir").as_path()));
    e.left();
    assert_eq!(names(&e)[..2], ["A_dir", "b_dir"]);
    // Enter on a dir toggles and returns nothing.
    assert_eq!(e.enter(), None);
    assert_eq!(names(&e)[1], "  inner.txt");
    // Selection survives a refresh, including newly created files.
    e.down();
    fs::write(d.path().join("A_dir/another.txt"), "x").unwrap();
    e.refresh();
    assert_eq!(e.selected_path(), Some(d.path().join("A_dir/inner.txt").as_path()));
    assert!(names(&e).contains(&"  another.txt".to_string()));
}

#[test]
fn navigation_clamps_and_clicks_work() {
    let d = fixture();
    let mut e = Explorer::new(d.path().to_path_buf());
    e.up();
    assert_eq!(e.selected, 0);
    e.page_down(100);
    assert_eq!(e.selected, e.rows.len() - 1);
    e.down();
    assert_eq!(e.selected, e.rows.len() - 1);
    e.page_up(2);
    assert_eq!(e.selected, e.rows.len() - 3);
    // Click selects; clicking again on a file returns it; on a dir toggles.
    assert_eq!(e.click(0), None);
    assert_eq!(e.selected, 0);
    assert_eq!(e.click(0), None);
    assert!(e.rows[0].open);
    assert_eq!(e.click(99), None);
    let last = e.rows.len() - 1;
    assert_eq!(e.click(last), None);
    assert_eq!(e.click(last), Some(d.path().join("z.txt")));
}

#[test]
fn render_keeps_selection_visible_and_wheel_scrolls() {
    let d = tempfile::tempdir().unwrap();
    for i in 0..30 {
        fs::write(d.path().join(format!("f{i:02}.txt")), "x").unwrap();
    }
    let mut e = Explorer::new(d.path().to_path_buf());
    let area = Rect::new(0, 0, 34, 12); // 10 list rows
    let mut buf = Buffer::empty(area);
    e.page_down(20);
    e.render(&mut buf, area, true);
    assert_eq!(e.offset, 11);
    e.scroll(-5);
    e.render(&mut buf, area, true);
    assert_eq!(e.offset, 6);
    assert_eq!(e.selected, 20, "wheel scroll does not move the selection");
    e.scroll(1000);
    assert_eq!(e.offset, 20);
}

#[test]
fn render_draws_header_selection_markers_and_footer() {
    let d = fixture();
    let mut e = Explorer::new(d.path().to_path_buf());
    e.markers.insert("z.txt".into(), 'M');
    e.repo = true;
    let area = Rect::new(0, 0, 34, 12);
    let mut buf = Buffer::empty(area);
    e.render(&mut buf, area, true);
    let text = |y: u16| (0..34).map(|x| buf[(x, y)].symbol()).collect::<String>();
    assert!(text(0).contains("EXPLORER"));
    assert!(text(0).trim_end().ends_with(&format!(
        "{}  │",
        d.path().file_name().unwrap().to_string_lossy()
    )));
    assert_eq!(buf[(0, 1)].symbol(), "▌");
    assert_eq!(buf[(0, 1)].fg, ACCENT);
    assert_eq!(buf[(5, 1)].bg, LINE);
    assert!(text(1).contains("▸ A_dir"));
    assert!(text(6).contains("  z.txt"));
    assert_eq!(buf[(31, 6)].symbol(), "M");
    assert_eq!(buf[(31, 6)].fg, WARN);
    assert_eq!(buf[(33, 3)].symbol(), "│");
    assert!(text(11).starts_with("  1 changed · 0 new"));
    // Dir glyph on a row that is not selected is MUTED, name TEXT_2.
    assert_eq!(buf[(2, 2)].fg, MUTED);
    assert_eq!(buf[(4, 2)].fg, TEXT_2);
}

#[test]
fn porcelain_v2_parsing() {
    let out = "1 .M N... 100644 100644 100644 aaa bbb src/a file.rs\0\
               1 A. N... 000000 100644 100644 000 bbb new.rs\0\
               1 .D N... 100644 100644 000000 aaa bbb gone.rs\0\
               2 R. N... 100644 100644 100644 aaa bbb R100 renamed to.rs\0old name.rs\0\
               u UU N... 100644 100644 100644 100644 a b c conflict.rs\0\
               ? with space/untracked file.txt\0";
    let m = parse_porcelain_v2(out, "");
    assert_eq!(m["src/a file.rs"], 'M');
    assert_eq!(m["new.rs"], 'A');
    assert_eq!(m["gone.rs"], 'D');
    assert_eq!(m["renamed to.rs"], 'R');
    assert!(!m.contains_key("old name.rs"));
    assert_eq!(m["conflict.rs"], 'U');
    assert_eq!(m["with space/untracked file.txt"], '?');
    assert_eq!(m.len(), 6);
    // changed = M D R U, new = A and ?
    assert_eq!(counts(&m), (4, 2));
}

#[test]
fn porcelain_prefix_filters_and_strips() {
    let out = "1 .M N... 1 1 1 a b crates/nook/x.rs\0? other/y.rs\0";
    let m = parse_porcelain_v2(out, "crates/nook/");
    assert_eq!(m.len(), 1);
    assert_eq!(m["x.rs"], 'M');
}

#[test]
fn real_git_repo_markers() {
    let d = tempfile::tempdir().unwrap();
    let ok = std::process::Command::new("git")
        .arg("-C")
        .arg(d.path())
        .arg("init")
        .arg("-q")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !ok {
        return; // git not installed here
    }
    fs::create_dir(d.path().join("sub dir")).unwrap();
    fs::write(d.path().join("sub dir/a b.txt"), "x").unwrap();
    let mut e = Explorer::new(d.path().to_path_buf());
    assert!(e.is_repo());
    assert_eq!(e.changed_counts(), (0, 1));
    e.right();
    let r = e.rows.iter().find(|r| r.entry.name == "a b.txt").unwrap().clone();
    assert_eq!(e.marker_of(&r), Some('?'));
    // Outside a repo there are no markers.
    let plain = tempfile::tempdir_in(std::env::temp_dir()).unwrap();
    let e2 = Explorer::new(plain.path().to_path_buf());
    if !e2.is_repo() {
        assert_eq!(e2.changed_counts(), (0, 0));
        assert_eq!(e2.footer(), "not a git repo");
    }
}

#[test]
fn command_splitting() {
    assert_eq!(split_command("code --wait"), ["code", "--wait"]);
    assert_eq!(
        split_command(r#""C:\Program Files\Vim\vim.exe" -p 'a b'"#),
        [r"C:\Program Files\Vim\vim.exe", "-p", "a b"]
    );
    assert!(split_command("   ").is_empty());
}
