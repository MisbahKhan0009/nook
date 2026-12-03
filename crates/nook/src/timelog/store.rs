//! The span log: one JSON line per span, appended with a single write.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use super::Span;

/// Append one span. Several nook windows may do this at once: the line goes out in one write.
pub fn append(file: &Path, span: &Span) -> std::io::Result<()> {
    let mut line = serde_json::to_string(span).map_err(std::io::Error::other)?;
    line.push('\n');
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut f = OpenOptions::new().create(true).append(true).open(file)?;
    f.write_all(line.as_bytes())
}

/// Spans overlapping `[from, to)`, clipped to it, in file order. Broken lines are skipped.
pub fn load(file: &Path, from: i64, to: i64) -> Vec<Span> {
    let Ok(bytes) = fs::read(file) else {
        return Vec::new();
    };
    String::from_utf8_lossy(&bytes)
        .lines()
        .filter_map(|l| serde_json::from_str::<Span>(l.trim()).ok())
        .filter(|s| s.end > s.start && s.end > from && s.start < to)
        .map(|mut s| {
            s.start = s.start.max(from);
            s.end = s.end.min(to);
            s
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::Kind;
    use super::*;

    fn span(p: &str, start: i64, end: i64, kind: Kind) -> Span {
        Span { project: p.into(), path: format!("C:\\dev\\{p}"), start, end, kind }
    }

    #[test]
    fn append_then_load_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("deep").join("time.jsonl");
        let a = span("a", 100, 200, Kind::You);
        let b = span("b", 300, 400, Kind::Claude);
        append(&f, &a).unwrap();
        append(&f, &b).unwrap();
        assert_eq!(load(&f, 0, 1000), vec![a, b]);
        let text = fs::read_to_string(&f).unwrap();
        assert_eq!(text.lines().count(), 2);
        assert!(text.contains(r#""kind":"claude""#) && text.contains(r#""start":100"#));
    }

    #[test]
    fn load_clips_and_filters_by_range() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("t.jsonl");
        append(&f, &span("a", 0, 100, Kind::You)).unwrap();
        append(&f, &span("b", 150, 250, Kind::You)).unwrap();
        append(&f, &span("c", 300, 400, Kind::You)).unwrap();
        let got = load(&f, 50, 200);
        assert_eq!(got.len(), 2);
        assert_eq!((got[0].start, got[0].end), (50, 100));
        assert_eq!((got[1].start, got[1].end), (150, 200));
        assert!(load(&f, 100, 150).is_empty()); // touching only
    }

    #[test]
    fn broken_lines_and_missing_file_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("t.jsonl");
        assert!(load(&f, 0, 10).is_empty());
        append(&f, &span("a", 1, 5, Kind::You)).unwrap();
        let mut text = fs::read_to_string(&f).unwrap();
        text.push_str("garbage\n{\"project\":\"x\"}\n\n");
        fs::write(&f, text).unwrap();
        append(&f, &span("b", 6, 9, Kind::Claude)).unwrap();
        assert_eq!(load(&f, 0, 100).len(), 2);
    }

    #[test]
    fn zero_length_spans_are_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("t.jsonl");
        append(&f, &span("a", 5, 5, Kind::You)).unwrap();
        assert!(load(&f, 0, 10).is_empty());
    }
}
