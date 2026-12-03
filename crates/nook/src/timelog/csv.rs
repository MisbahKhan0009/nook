//! CSV export of spans.

use chrono::{DateTime, FixedOffset};

use super::Span;

/// `project,path,start_local,end_local,minutes,kind`, one row per span, local times.
pub fn to_csv(spans: &[Span], tz: FixedOffset) -> String {
    let mut out = String::from("project,path,start_local,end_local,minutes,kind\n");
    for s in spans {
        let row = [
            field(&s.project),
            field(&s.path),
            local(s.start, tz),
            local(s.end, tz),
            ((s.end - s.start).max(0) + 30).div_euclid(60).to_string(),
            s.kind.as_str().to_string(),
        ];
        out.push_str(&row.join(","));
        out.push('\n');
    }
    out
}

fn local(ts: i64, tz: FixedOffset) -> String {
    let dt = DateTime::from_timestamp(ts, 0).unwrap_or_default().with_timezone(&tz);
    dt.format("%Y-%m-%d %H:%M").to_string()
}

/// Quote when the value holds a comma, quote or line break; double inner quotes.
fn field(v: &str) -> String {
    if v.contains([',', '"', '\n', '\r']) { format!("\"{}\"", v.replace('"', "\"\"")) } else { v.to_string() }
}

#[cfg(test)]
mod tests {
    use super::super::Kind;
    use super::*;

    fn tz() -> FixedOffset {
        FixedOffset::east_opt(3600).unwrap()
    }

    #[test]
    fn header_only_when_empty() {
        assert_eq!(to_csv(&[], tz()), "project,path,start_local,end_local,minutes,kind\n");
    }

    #[test]
    fn rows_use_local_time_and_minutes() {
        // 2026-12-04 09:00 UTC = 10:00 local
        let start = 1_796_374_800;
        let s = Span { project: "fund-hub".into(), path: "C:\\dev\\fund-hub".into(), start, end: start + 5400, kind: Kind::Claude };
        let csv = to_csv(&[s], tz());
        let row = csv.lines().nth(1).unwrap();
        assert_eq!(row, "fund-hub,C:\\dev\\fund-hub,2026-12-04 10:00,2026-12-04 11:30,90,claude");
    }

    #[test]
    fn quotes_commas_quotes_and_newlines() {
        let s = Span {
            project: "a,b".into(),
            path: "say \"hi\"\nthere".into(),
            start: 0,
            end: 60,
            kind: Kind::You,
        };
        let csv = to_csv(&[s], tz());
        assert!(csv.contains("\"a,b\",\"say \"\"hi\"\"\nthere\",1970-01-01 01:00"));
        assert!(csv.ends_with(",1,you\n"));
    }

    #[test]
    fn plain_values_are_not_quoted() {
        assert_eq!(field("plain path"), "plain path");
        assert_eq!(field(""), "");
        assert_eq!(field("x\ry"), "\"x\ry\"");
    }
}
