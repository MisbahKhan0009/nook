//! Aggregates for the Time screen. Everything comes from spans; local days use the given
//! fixed offset so tests do not depend on the machine's time zone.

use std::collections::HashMap;

use chrono::{DateTime, Datelike, Duration, FixedOffset, NaiveDate};

use super::{Kind, Span};

const DAY: i64 = 86_400;

/// Seconds per kind and project for one local day.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DayTotal {
    pub claude_s: i64,
    pub you_s: i64,
    /// Seconds per project, largest first.
    pub by_project: Vec<(String, i64)>,
}

impl DayTotal {
    pub fn total(&self) -> i64 {
        self.claude_s + self.you_s
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WeekSummary {
    pub total: i64,
    pub claude: i64,
    pub you: i64,
    /// Change against the previous week in percent; `None` when last week had no data.
    pub vs_last_week_pct: Option<f32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonthSummary {
    pub total: i64,
    /// Total over the elapsed days of the month (through `today`, or the whole month if past).
    pub daily_avg: i64,
    pub longest_day: Option<(NaiveDate, i64)>,
    pub top_project: Option<String>,
}

/// Unix second of local midnight starting `day`.
pub fn day_start(day: NaiveDate, tz: FixedOffset) -> i64 {
    day.and_hms_opt(0, 0, 0).map_or(0, |d| d.and_utc().timestamp()) - i64::from(tz.local_minus_utc())
}

/// The local date of a unix second.
pub fn local_date(ts: i64, tz: FixedOffset) -> NaiveDate {
    DateTime::from_timestamp(ts, 0).unwrap_or_default().with_timezone(&tz).date_naive()
}

/// Monday of the week containing `day`.
pub fn week_start_of(day: NaiveDate) -> NaiveDate {
    day - Duration::days(i64::from(day.weekday().num_days_from_monday()))
}

fn overlap(s: &Span, a: i64, b: i64) -> i64 {
    (s.end.min(b) - s.start.max(a)).max(0)
}

/// Seconds `(claude, you)` inside `[a, b)`.
fn kind_totals(spans: &[Span], a: i64, b: i64) -> (i64, i64) {
    let (mut c, mut y) = (0, 0);
    for s in spans {
        match s.kind {
            Kind::Claude => c += overlap(s, a, b),
            Kind::You => y += overlap(s, a, b),
        }
    }
    (c, y)
}

fn sorted_projects(map: HashMap<String, i64>) -> Vec<(String, i64)> {
    let mut v: Vec<_> = map.into_iter().filter(|(_, s)| *s > 0).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    v
}

fn project_secs(spans: &[Span], a: i64, b: i64) -> Vec<(String, i64)> {
    let mut map: HashMap<String, i64> = HashMap::new();
    for s in spans {
        *map.entry(s.project.clone()).or_default() += overlap(s, a, b);
    }
    sorted_projects(map)
}

/// Pieces of spans on one local day as `(start_min, end_min, kind, project)`, by start time.
/// Minutes count from local midnight (0..=1440).
pub fn day_timeline(spans: &[Span], day: NaiveDate, tz: FixedOffset) -> Vec<(u32, u32, Kind, String)> {
    let a = day_start(day, tz);
    let b = a + DAY;
    let mut out: Vec<_> = spans
        .iter()
        .filter(|s| overlap(s, a, b) > 0)
        .map(|s| {
            let start = (s.start.max(a) - a) as u32 / 60;
            let end = ((s.end.min(b) - a) as u32).div_ceil(60);
            (start, end, s.kind, s.project.clone())
        })
        .collect();
    out.sort_by_key(|t| (t.0, t.1));
    out
}

/// Totals for the seven days from `week_start` (Monday first).
pub fn by_day(spans: &[Span], week_start: NaiveDate, tz: FixedOffset) -> [DayTotal; 7] {
    std::array::from_fn(|i| {
        let a = day_start(week_start + Duration::days(i as i64), tz);
        let (claude_s, you_s) = kind_totals(spans, a, a + DAY);
        DayTotal { claude_s, you_s, by_project: project_secs(spans, a, a + DAY) }
    })
}

/// Seconds and share (0..=1) per project in `[from, to)`, largest first.
pub fn by_project(spans: &[Span], from: i64, to: i64) -> Vec<(String, i64, f32)> {
    let list = project_secs(spans, from, to);
    let total: i64 = list.iter().map(|p| p.1).sum();
    list.into_iter().map(|(n, s)| (n, s, s as f32 / total as f32)).collect()
}

pub fn week_summary(spans: &[Span], week_start: NaiveDate, tz: FixedOffset) -> WeekSummary {
    let a = day_start(week_start, tz);
    let (claude, you) = kind_totals(spans, a, a + 7 * DAY);
    let (lc, ly) = kind_totals(spans, a - 7 * DAY, a);
    let (total, last) = (claude + you, lc + ly);
    let vs_last_week_pct = (last > 0).then(|| (total - last) as f32 / last as f32 * 100.0);
    WeekSummary { total, claude, you, vs_last_week_pct }
}

/// `weeks` rows of seven days (Monday first), the last row being the week of `end_day`.
/// Days after `end_day` are `None`; earlier days hold their seconds (0 when empty).
pub fn heatmap(spans: &[Span], end_day: NaiveDate, weeks: usize, tz: FixedOffset) -> Vec<[Option<i64>; 7]> {
    let last_monday = week_start_of(end_day);
    (0..weeks)
        .map(|w| {
            let monday = last_monday - Duration::weeks((weeks - 1 - w) as i64);
            std::array::from_fn(|i| {
                let day = monday + Duration::days(i as i64);
                if day > end_day {
                    return None;
                }
                let a = day_start(day, tz);
                let (c, y) = kind_totals(spans, a, a + DAY);
                Some(c + y)
            })
        })
        .collect()
}

/// Summary of the month containing `month`, with days counted up to `today`.
pub fn month_summary(spans: &[Span], month: NaiveDate, today: NaiveDate, tz: FixedOffset) -> MonthSummary {
    let first = month.with_day(1).unwrap_or(month);
    let next = first.checked_add_months(chrono::Months::new(1)).unwrap_or(first);
    let end = next.min(today + Duration::days(1));
    let elapsed = (end - first).num_days().max(0);
    let (a, b) = (day_start(first, tz), day_start(next, tz));
    let (c, y) = kind_totals(spans, a, b);
    let total = c + y;
    let mut longest_day: Option<(NaiveDate, i64)> = None;
    for i in 0..(next - first).num_days() {
        let day = first + Duration::days(i);
        let s = day_start(day, tz);
        let (c, y) = kind_totals(spans, s, s + DAY);
        if c + y > longest_day.map_or(0, |l| l.1) {
            longest_day = Some((day, c + y));
        }
    }
    MonthSummary {
        total,
        daily_avg: if elapsed > 0 { total / elapsed } else { 0 },
        longest_day,
        top_project: project_secs(spans, a, b).into_iter().next().map(|p| p.0),
    }
}

/// `31h 40m`, `5h 12m`, `0m`. Seconds are dropped.
pub fn fmt_hm(secs: i64) -> String {
    let mins = secs.max(0) / 60;
    if mins >= 60 { format!("{}h {}m", mins / 60, mins % 60) } else { format!("{mins}m") }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tz() -> FixedOffset {
        FixedOffset::east_opt(2 * 3600).unwrap()
    }

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    /// Span from local `day` `h:m` for `mins` minutes.
    fn sp(project: &str, kind: Kind, day: NaiveDate, h: i64, m: i64, mins: i64) -> Span {
        let start = day_start(day, tz()) + h * 3600 + m * 60;
        Span { project: project.into(), path: String::new(), start, end: start + mins * 60, kind }
    }

    // Monday 2026-11-30 .. Sunday 2026-12-06.
    const MON: (i32, u32, u32) = (2026, 11, 30);

    fn mon() -> NaiveDate {
        d(MON.0, MON.1, MON.2)
    }

    #[test]
    fn fmt_hm_cases() {
        assert_eq!(fmt_hm(31 * 3600 + 40 * 60 + 59), "31h 40m");
        assert_eq!(fmt_hm(5 * 3600 + 12 * 60), "5h 12m");
        assert_eq!(fmt_hm(3600), "1h 0m");
        assert_eq!(fmt_hm(59), "0m");
        assert_eq!(fmt_hm(0), "0m");
        assert_eq!(fmt_hm(-5), "0m");
        assert_eq!(fmt_hm(45 * 60), "45m");
    }

    #[test]
    fn week_start_is_monday() {
        assert_eq!(week_start_of(d(2026, 12, 4)), mon());
        assert_eq!(week_start_of(mon()), mon());
        assert_eq!(week_start_of(d(2026, 12, 6)), mon());
    }

    #[test]
    fn timeline_uses_local_minutes_and_clips_midnight() {
        let day = d(2026, 12, 1);
        let spans = vec![
            sp("b", Kind::You, day, 14, 0, 30),
            sp("a", Kind::Claude, day, 9, 15, 45),
            // starts 23:30 on Nov 30, ends 00:30 on Dec 1 local
            sp("c", Kind::You, d(2026, 11, 30), 23, 30, 60),
            // runs past the end of the day
            sp("d", Kind::Claude, day, 23, 50, 30),
            sp("other", Kind::You, d(2026, 12, 3), 10, 0, 10),
        ];
        let t = day_timeline(&spans, day, tz());
        assert_eq!(
            t,
            vec![
                (0, 30, Kind::You, "c".into()),
                (555, 600, Kind::Claude, "a".into()),
                (840, 870, Kind::You, "b".into()),
                (1430, 1440, Kind::Claude, "d".into()),
            ]
        );
    }

    #[test]
    fn by_day_splits_across_local_midnight() {
        let spans = vec![
            sp("a", Kind::You, mon(), 23, 0, 120), // 1h Mon, 1h Tue
            sp("b", Kind::Claude, mon(), 8, 0, 30),
            sp("a", Kind::Claude, d(2026, 12, 6), 10, 0, 60), // Sunday
        ];
        let w = by_day(&spans, mon(), tz());
        assert_eq!((w[0].you_s, w[0].claude_s), (3600, 1800));
        assert_eq!(w[0].by_project, vec![("a".to_string(), 3600), ("b".to_string(), 1800)]);
        assert_eq!((w[1].you_s, w[1].claude_s), (3600, 0));
        assert_eq!(w[2], DayTotal::default());
        assert_eq!(w[6].claude_s, 3600);
        assert_eq!(w[6].total(), 3600);
    }

    #[test]
    fn by_project_sorted_with_shares() {
        let day = mon();
        let spans = vec![
            sp("small", Kind::You, day, 9, 0, 30),
            sp("big", Kind::You, day, 10, 0, 60),
            sp("big", Kind::Claude, day, 12, 0, 30),
            sp("tied", Kind::You, day, 14, 0, 30),
        ];
        let a = day_start(day, tz());
        let r = by_project(&spans, a, a + DAY);
        let names: Vec<_> = r.iter().map(|p| p.0.as_str()).collect();
        assert_eq!(names, ["big", "small", "tied"]);
        assert_eq!(r[0].1, 5400);
        assert!((r[0].2 - 0.6).abs() < 1e-6);
        assert!((r.iter().map(|p| p.2).sum::<f32>() - 1.0).abs() < 1e-5);
        assert!(by_project(&spans, 0, 10).is_empty());
    }

    #[test]
    fn week_summary_compares_with_last_week() {
        let last_mon = mon() - Duration::days(7);
        let spans = vec![
            sp("a", Kind::You, last_mon, 9, 0, 60),
            sp("a", Kind::You, mon(), 9, 0, 60),
            sp("a", Kind::Claude, d(2026, 12, 2), 9, 0, 30),
        ];
        let w = week_summary(&spans, mon(), tz());
        assert_eq!((w.total, w.claude, w.you), (5400, 1800, 3600));
        assert!((w.vs_last_week_pct.unwrap() - 50.0).abs() < 1e-4);
        // no data before: no percentage
        let w = week_summary(&spans, last_mon, tz());
        assert_eq!(w.total, 3600);
        assert_eq!(w.vs_last_week_pct, None);
        // drop
        let spans = vec![sp("a", Kind::You, last_mon, 9, 0, 120), sp("a", Kind::You, mon(), 9, 0, 60)];
        assert!((week_summary(&spans, mon(), tz()).vs_last_week_pct.unwrap() + 50.0).abs() < 1e-4);
    }

    #[test]
    fn heatmap_rows_are_weeks_and_future_is_none() {
        let end = d(2026, 12, 2); // Wednesday
        let spans = vec![sp("a", Kind::You, mon(), 9, 0, 60), sp("a", Kind::You, d(2026, 11, 3), 9, 0, 30)];
        let h = heatmap(&spans, end, 4, tz());
        assert_eq!(h.len(), 4);
        // rows start Monday: 2026-11-09, 16, 23, 30
        assert_eq!(h[3], [Some(3600), Some(0), Some(0), None, None, None, None]);
        assert_eq!(h[0][0], Some(0));
        // Nov 3 is before the first row (Nov 9): not shown
        assert!(h.iter().flatten().flatten().all(|s| *s != 1800));
        let h = heatmap(&spans, d(2026, 11, 8), 1, tz()); // Sunday: whole week shown
        assert_eq!(h[0][1], Some(1800)); // Tue Nov 3
        assert!(h[0].iter().all(Option::is_some));
    }

    #[test]
    fn month_summary_values() {
        let spans = vec![
            sp("a", Kind::You, d(2026, 12, 1), 9, 0, 120),
            sp("b", Kind::Claude, d(2026, 12, 2), 9, 0, 60),
            sp("a", Kind::Claude, d(2026, 12, 2), 11, 0, 90),
            sp("z", Kind::You, d(2026, 11, 30), 9, 0, 600), // other month
        ];
        let m = month_summary(&spans, d(2026, 12, 15), d(2026, 12, 4), tz());
        assert_eq!(m.total, 270 * 60);
        assert_eq!(m.daily_avg, 270 * 60 / 4);
        assert_eq!(m.longest_day, Some((d(2026, 12, 2), 150 * 60)));
        assert_eq!(m.top_project.as_deref(), Some("a"));
        // a finished month averages over all its days
        let m = month_summary(&spans, d(2026, 11, 1), d(2026, 12, 4), tz());
        assert_eq!(m.total, 600 * 60);
        assert_eq!(m.daily_avg, 600 * 60 / 30);
    }

    #[test]
    fn empty_inputs() {
        let m = month_summary(&[], d(2026, 12, 1), d(2026, 12, 4), tz());
        assert_eq!((m.total, m.daily_avg, m.longest_day, m.top_project), (0, 0, None, None));
        let m = month_summary(&[], d(2027, 1, 1), d(2026, 12, 4), tz()); // future month
        assert_eq!(m.daily_avg, 0);
        assert!(by_project(&[], 0, 100).is_empty());
        assert_eq!(week_summary(&[], mon(), tz()).total, 0);
        assert!(day_timeline(&[], mon(), tz()).is_empty());
    }
}
