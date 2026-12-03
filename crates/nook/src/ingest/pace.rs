//! Pace of a rate-limit window: used share versus elapsed share, and a linear
//! projection of when the limit runs out. Pure; times are unix seconds.

use chrono::{DateTime, FixedOffset, Timelike};

use super::state::Limit;

pub const FIVE_HOUR_SECS: i64 = 5 * 3600;
pub const WEEK_SECS: i64 = 7 * 24 * 3600;

#[derive(Clone, Debug, PartialEq)]
pub struct Pace {
    /// Share of the window already elapsed, 0..=100.
    pub elapsed_pct: f64,
    /// used - elapsed, in percentage points. Positive = ahead of a linear burn.
    pub diff_pct: f64,
    pub over: bool,
    /// Unix s when the limit is reached at the current rate; None if it lasts past the reset.
    pub runs_out_at: Option<i64>,
}

pub fn pace(l: &Limit, window_secs: i64, now: i64) -> Pace {
    let window = window_secs.max(1);
    let elapsed = (window - (l.resets_at - now)).clamp(0, window);
    let elapsed_pct = elapsed as f64 / window as f64 * 100.0;
    let diff_pct = l.used_pct - elapsed_pct;
    let runs_out_at = if l.used_pct >= 100.0 {
        Some(now)
    } else if elapsed > 0 && l.used_pct > 0.0 {
        let secs_to_full = (100.0 - l.used_pct) / (l.used_pct / elapsed as f64);
        let at = now + secs_to_full as i64;
        (at < l.resets_at).then_some(at)
    } else {
        None
    };
    Pace { elapsed_pct, diff_pct, over: diff_pct > 0.0, runs_out_at }
}

fn local(ts: i64, tz: FixedOffset) -> Option<DateTime<FixedOffset>> {
    DateTime::from_timestamp(ts, 0).map(|d| d.with_timezone(&tz))
}

fn same_day(a: i64, b: i64, tz: FixedOffset) -> bool {
    matches!((local(a, tz), local(b, tz)), (Some(x), Some(y)) if x.date_naive() == y.date_naive())
}

fn hhmm(d: &DateTime<FixedOffset>) -> String {
    format!("{:02}:{:02}", d.hour(), d.minute())
}

/// `▼ 17% under pace · lasts past reset` or `▲ 11% over pace · runs out Sun ~18:00`.
/// The projected time is rounded to 10 minutes; the weekday is left out when it is today.
pub fn pace_text(p: &Pace, now: i64, tz: FixedOffset) -> String {
    let pct = p.diff_pct.abs().round() as i64;
    if pct == 0 && p.runs_out_at.is_none() {
        return "● on pace · lasts past reset".into();
    }
    let head = if p.over { format!("▲ {pct}% over pace") } else { format!("▼ {pct}% under pace") };
    let rounded = p.runs_out_at.and_then(|at| local((at + 300).div_euclid(600) * 600, tz).map(|d| (at, d)));
    let tail = match rounded {
        Some((at, d)) if same_day(at, now, tz) => format!("runs out ~{}", hhmm(&d)),
        Some((_, d)) => format!("runs out {} ~{}", d.format("%a"), hhmm(&d)),
        None => "lasts past reset".into(),
    };
    format!("{head} · {tail}")
}

/// `resets 22:00`, or `resets Mon` for a window longer than a day when the reset is not today.
pub fn reset_label(resets_at: i64, window_secs: i64, now: i64, tz: FixedOffset) -> String {
    let Some(d) = local(resets_at, tz) else { return "resets –".into() };
    if window_secs > 24 * 3600 && !same_day(resets_at, now, tz) {
        format!("resets {}", d.format("%a"))
    } else {
        format!("resets {}", hhmm(&d))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};

    fn t(d: u32, h: u32, m: u32) -> i64 {
        Utc.with_ymd_and_hms(2026, 12, d, h, m, 0).unwrap().timestamp()
    }

    fn utc() -> FixedOffset {
        FixedOffset::east_opt(0).unwrap()
    }

    #[test]
    fn under_pace_lasts_past_reset() {
        // Thu 3 Dec, 19:00; window ends 22:00 so 2h of 5h (40%) has passed; 23% used.
        let l = Limit { used_pct: 23.0, resets_at: t(3, 22, 0) };
        let p = pace(&l, FIVE_HOUR_SECS, t(3, 19, 0));
        assert!((p.elapsed_pct - 40.0).abs() < 1e-9);
        assert!(!p.over);
        assert_eq!(p.runs_out_at, None);
        assert_eq!(pace_text(&p, t(3, 19, 0), utc()), "▼ 17% under pace · lasts past reset");
        assert_eq!(reset_label(l.resets_at, FIVE_HOUR_SECS, t(3, 19, 0), utc()), "resets 22:00");
    }

    #[test]
    fn over_pace_runs_out_today_and_later() {
        // 40% elapsed, 60% used: 1.5%/min of... rate = 60/2h, 40% left = 80 min.
        let l = Limit { used_pct: 60.0, resets_at: t(3, 22, 0) };
        let p = pace(&l, FIVE_HOUR_SECS, t(3, 19, 0));
        assert!(p.over);
        assert_eq!(p.runs_out_at, Some(t(3, 20, 20)));
        assert_eq!(pace_text(&p, t(3, 19, 0), utc()), "▲ 20% over pace · runs out ~20:20");

        // Weekly: Mon 7 Dec 06:00 reset; now Thu 3 Dec 19:00 = 85h of 168h elapsed.
        let w = Limit { used_pct: 62.0, resets_at: t(7, 6, 0) };
        let p = pace(&w, WEEK_SECS, t(3, 19, 0));
        assert_eq!(p.diff_pct.round() as i64, 11);
        let at = p.runs_out_at.unwrap();
        assert_eq!(at, t(3, 19, 0) + (38.0 / 62.0 * 85.0 * 3600.0) as i64);
        assert_eq!(pace_text(&p, t(3, 19, 0), utc()), "▲ 11% over pace · runs out Sat ~23:10");
        assert_eq!(reset_label(w.resets_at, WEEK_SECS, t(3, 19, 0), utc()), "resets Mon");
    }

    #[test]
    fn timezone_shifts_labels() {
        let tz = FixedOffset::east_opt(5 * 3600 + 1800).unwrap();
        assert_eq!(reset_label(t(3, 22, 0), FIVE_HOUR_SECS, t(3, 19, 0), tz), "resets 03:30");
        // 19:00 UTC is 00:30 Fri local; a weekly reset at 22:00 UTC Thu is 03:30 Fri: same local day.
        assert_eq!(reset_label(t(3, 22, 0), WEEK_SECS, t(3, 19, 0), tz), "resets 03:30");
    }

    #[test]
    fn edge_cases() {
        let now = t(3, 19, 0);
        // Window not started / nothing used: no projection.
        let p = pace(&Limit { used_pct: 0.0, resets_at: now + FIVE_HOUR_SECS }, FIVE_HOUR_SECS, now);
        assert_eq!((p.elapsed_pct, p.runs_out_at), (0.0, None));
        // Already at the limit.
        let p = pace(&Limit { used_pct: 100.0, resets_at: now + 3600 }, FIVE_HOUR_SECS, now);
        assert_eq!(p.runs_out_at, Some(now));
        // Reset already passed: clamps to a full window.
        let p = pace(&Limit { used_pct: 10.0, resets_at: now - 100 }, FIVE_HOUR_SECS, now);
        assert_eq!(p.elapsed_pct, 100.0);
        assert_eq!(pace_text(&p, now, utc()), "▼ 90% under pace · lasts past reset");
    }
}
