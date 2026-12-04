use super::super::testutil::temp_repo;
use super::*;

const SAMPLE: &str = "\
diff --git a/src/a.vue b/src/a.vue
index 111..222 100644
--- a/src/a.vue
+++ b/src/a.vue
@@ -138,4 +138,5 @@ script setup
 keep
-old one
-old two
+new one
+new two
+new three
 tail
diff --git a/old.rs b/new.rs
similarity index 90%
rename from old.rs
rename to new.rs
index 333..444 100644
--- a/old.rs
+++ b/new.rs
@@ -1,2 +1,2 @@
-fn a() {}
+fn b() {}
 // end
diff --git a/fresh.txt b/fresh.txt
new file mode 100644
index 0000000..555
--- /dev/null
+++ b/fresh.txt
@@ -0,0 +1,2 @@
+hello
+world
diff --git a/gone.txt b/gone.txt
deleted file mode 100644
index 666..0000000
--- a/gone.txt
+++ /dev/null
@@ -1 +0,0 @@
-bye
diff --git a/logo.png b/logo.png
index 777..888 100644
Binary files a/logo.png and b/logo.png differ
diff --git a/nl.txt b/nl.txt
index 999..aaa 100644
--- a/nl.txt
+++ b/nl.txt
@@ -1,2 +1,2 @@
 one
-two
\\ No newline at end of file
+three
\\ No newline at end of file
";

#[test]
fn parses_all_file_kinds() {
    let f = parse_unified(SAMPLE);
    assert_eq!(f.len(), 6);
    let a = &f[0];
    assert_eq!((a.path.as_str(), a.status, a.added, a.removed), ("src/a.vue", 'M', 3, 2));
    let h = &a.hunks[0];
    assert_eq!(h.header, "@@ -138,4 +138,5 @@ script setup");
    assert_eq!((h.old_start, h.old_len, h.new_start, h.new_len), (138, 4, 138, 5));
    let nums: Vec<_> = h.lines.iter().map(|l| (l.kind, l.old_no, l.new_no)).collect();
    assert_eq!(nums[0], (LineKind::Context, Some(138), Some(138)));
    assert_eq!(nums[1], (LineKind::Del, Some(139), None));
    assert_eq!(nums[3], (LineKind::Add, None, Some(139)));
    assert_eq!(nums[5], (LineKind::Add, None, Some(141)));
    assert_eq!(nums[6], (LineKind::Context, Some(141), Some(142)));
    assert_eq!(h.lines[1].text, "old one");

    let r = &f[1];
    assert_eq!((r.path.as_str(), r.old_path.as_deref(), r.status), ("new.rs", Some("old.rs"), 'R'));
    assert_eq!((r.added, r.removed), (1, 1));

    assert_eq!((f[2].path.as_str(), f[2].status, f[2].added), ("fresh.txt", 'A', 2));
    assert_eq!((f[3].path.as_str(), f[3].status, f[3].removed), ("gone.txt", 'D', 1));
    assert!(f[4].binary && f[4].hunks.is_empty() && f[4].path == "logo.png");
    let nl = &f[5].hunks[0].lines;
    assert!(!nl[0].no_eol && nl[1].no_eol && nl[2].no_eol);
    assert_eq!(f[5].added, 1);
}

#[test]
fn crlf_content_is_kept_out_of_the_text() {
    let d = "diff --git a/c.txt b/c.txt\n--- a/c.txt\n+++ b/c.txt\n@@ -1,2 +1,2 @@\n a\r\n-b\r\n+B\r\n";
    let f = parse_unified(d);
    let l = &f[0].hunks[0].lines;
    assert_eq!(l.iter().map(|x| x.text.as_str()).collect::<Vec<_>>(), ["a", "b", "B"]);
    assert!(l.iter().all(|x| x.cr));
}

#[test]
fn dashes_inside_a_hunk_are_content_not_headers() {
    let d = "diff --git a/s.sql b/s.sql\n--- a/s.sql\n+++ b/s.sql\n@@ -1,2 +1,1 @@\n--- a comment\n-- x\n+y\n";
    // old side has 2 lines ("-- a comment", "- x"), new side 1
    let f = parse_unified(d);
    assert_eq!(f.len(), 1);
    assert_eq!((f[0].removed, f[0].added), (2, 1));
    assert_eq!(f[0].hunks[0].lines[0].text, "-- a comment");
}

#[test]
fn paths_with_spaces_and_mode_only_changes() {
    let d = "diff --git a/my file.txt b/my file.txt\nindex 1..2 100644\n--- a/my file.txt\t\n+++ b/my file.txt\t\n@@ -1 +1 @@\n-a\n+b\ndiff --git a/run.sh b/run.sh\nold mode 100644\nnew mode 100755\n";
    let f = parse_unified(d);
    assert_eq!(f[0].path, "my file.txt");
    assert_eq!((f[1].path.as_str(), f[1].status, f[1].hunks.len()), ("run.sh", 'M', 0));
    assert!(parse_unified("").is_empty());
}

#[test]
fn hunk_header_without_lengths() {
    let h = parse_hunk_header("@@ -1 +1,3 @@").unwrap();
    assert_eq!((h.old_start, h.old_len, h.new_start, h.new_len), (1, 1, 1, 3));
    assert!(parse_hunk_header("@@ nonsense").is_none());
}

#[test]
fn side_by_side_pairs_runs() {
    let f = parse_unified(SAMPLE);
    let rows = side_by_side(&f[0].hunks[0]);
    // keep | 2 dels vs 3 adds -> 3 rows | tail
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[0].0.unwrap().text, "keep");
    assert_eq!(rows[0].1.unwrap().text, "keep");
    assert_eq!((rows[1].0.unwrap().text.as_str(), rows[1].1.unwrap().text.as_str()), ("old one", "new one"));
    assert_eq!((rows[2].0.unwrap().text.as_str(), rows[2].1.unwrap().text.as_str()), ("old two", "new two"));
    assert!(rows[3].0.is_none() && rows[3].1.unwrap().text == "new three");
    assert_eq!(rows[4].0.unwrap().text, "tail");
}

#[test]
fn load_covers_modified_untracked_deleted_and_whitespace() {
    let Some(r) = temp_repo(&[("m.txt", "a\n  b\nc\n"), ("d.txt", "x\n")]) else { return };
    let p = r.path();
    std::fs::write(p.join("m.txt"), "a\n b\nc\nd\n").unwrap();
    std::fs::remove_file(p.join("d.txt")).unwrap();
    std::fs::write(p.join("u.txt"), "one\r\ntwo").unwrap();
    std::fs::write(p.join("bin.dat"), [0u8, 1, 2, 3]).unwrap();
    let files = load(p, false).unwrap();
    let by = |n: &str| files.iter().find(|f| f.path == n).unwrap_or_else(|| panic!("{n} in {files:?}"));
    assert_eq!((by("m.txt").status, by("m.txt").added, by("m.txt").removed), ('M', 2, 1));
    assert_eq!(by("d.txt").status, 'D');
    let u = by("u.txt");
    assert_eq!((u.status, u.added, u.hunks[0].lines.len()), ('?', 2, 2));
    assert!(u.hunks[0].lines[0].cr && u.hunks[0].lines[1].no_eol);
    assert_eq!(u.hunks[0].header, "@@ -0,0 +1,2 @@");
    assert!(by("bin.dat").binary);
    // -w hides the whitespace-only change, keeps the added line
    let w = load(p, true).unwrap();
    let m = w.iter().find(|f| f.path == "m.txt").unwrap();
    assert_eq!((m.added, m.removed), (1, 0));
}

#[test]
fn load_in_a_repo_without_commits_and_outside_a_repo() {
    if !super::super::git::available() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    super::super::testutil::git_in(d.path(), &["init", "-q"]);
    std::fs::write(d.path().join("a.txt"), "hi\n").unwrap();
    let files = load(d.path(), false).unwrap();
    assert_eq!((files.len(), files[0].status, files[0].added), (1, '?', 1));
    // staged but never committed: diffed against the empty tree
    super::super::testutil::git_in(d.path(), &["add", "a.txt"]);
    let files = load(d.path(), false).unwrap();
    assert_eq!((files[0].status, files[0].added), ('A', 1));
    let plain = tempfile::tempdir().unwrap();
    assert!(load(plain.path(), false).is_err());
}
