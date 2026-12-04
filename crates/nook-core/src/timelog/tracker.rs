//! Turns key presses and Claude hook events of one workspace into spans (PLAN 8.7).
//!
//! Minute granularity: a minute is active if it had any key or hook. Consecutive active
//! minutes of the same kind merge into one span; a kind change closes it and opens another.
//! A minute with any hook is `Claude`, otherwise `You`. Idle for `idle_secs` closes the span.
//! Closed spans are queued and handed out by `tick` / `flush` (one per call) or `drain`.

use std::collections::VecDeque;

use super::{Kind, Span};

struct Open {
    start_min: i64,
    last_min: i64,
    kind: Kind,
}

pub struct Tracker {
    project: String,
    path: String,
    idle_secs: i64,
    /// The minute (unix seconds / 60) the flags below belong to.
    cur_min: Option<i64>,
    key: bool,
    hook: bool,
    last_event: i64,
    open: Option<Open>,
    done: VecDeque<Span>,
}

impl Tracker {
    pub fn new(project: impl Into<String>, path: impl Into<String>, idle_secs: i64) -> Self {
        Tracker {
            project: project.into(),
            path: path.into(),
            idle_secs: idle_secs.max(1),
            cur_min: None,
            key: false,
            hook: false,
            last_event: i64::MIN,
            open: None,
            done: VecDeque::new(),
        }
    }

    /// The user pressed a key in this window.
    pub fn key(&mut self, now: i64) {
        self.mark(now, false);
    }

    /// A Claude hook event arrived for this project.
    pub fn hook(&mut self, now: i64) {
        self.mark(now, true);
    }

    /// Call about once a second. Returns a closed span when there is one (call again for more).
    pub fn tick(&mut self, now: i64) -> Option<Span> {
        self.roll(now);
        let active = self.cur_min.is_some() || self.open.is_some();
        if active && now - self.last_event >= self.idle_secs {
            self.close_all();
        }
        self.done.pop_front()
    }

    /// Close everything at exit; returns the first queued span (see `drain` for the rest).
    pub fn flush(&mut self, now: i64) -> Option<Span> {
        self.roll(now);
        self.close_all();
        self.done.pop_front()
    }

    /// Take every queued closed span.
    pub fn drain(&mut self) -> Vec<Span> {
        self.done.drain(..).collect()
    }

    fn mark(&mut self, now: i64, hook: bool) {
        self.roll(now);
        self.cur_min = Some(now.div_euclid(60));
        self.last_event = now;
        if hook {
            self.hook = true;
        } else {
            self.key = true;
        }
    }

    /// Finish the pending minute when `now` has moved past it.
    fn roll(&mut self, now: i64) {
        if let Some(c) = self.cur_min
            && c < now.div_euclid(60)
        {
            self.finish_minute();
        }
    }

    fn finish_minute(&mut self) {
        let Some(c) = self.cur_min.take() else {
            return;
        };
        let kind = if self.hook { Kind::Claude } else { Kind::You };
        self.key = false;
        self.hook = false;
        let gap_secs = |o: &Open| (c - o.last_min - 1) * 60;
        match &mut self.open {
            Some(o) if o.kind == kind && gap_secs(o) < self.idle_secs => o.last_min = c,
            _ => {
                self.close_open();
                self.open = Some(Open { start_min: c, last_min: c, kind });
            }
        }
    }

    fn close_all(&mut self) {
        self.finish_minute();
        self.close_open();
    }

    fn close_open(&mut self) {
        if let Some(o) = self.open.take() {
            self.done.push_back(Span {
                project: self.project.clone(),
                path: self.path.clone(),
                start: o.start_min * 60,
                end: (o.last_min + 1) * 60,
                kind: o.kind,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: i64 = 1_800_000_000 - 1_800_000_000 % 60; // a minute boundary

    fn t() -> Tracker {
        Tracker::new("fund-hub", "C:\\dev\\fund-hub", 300)
    }

    #[test]
    fn nothing_happens_without_events() {
        let mut tr = t();
        assert!(tr.tick(T0).is_none());
        assert!(tr.flush(T0 + 1000).is_none());
    }

    #[test]
    fn consecutive_minutes_merge_and_idle_closes() {
        let mut tr = t();
        for m in 0..3 {
            tr.key(T0 + m * 60 + 10);
            assert!(tr.tick(T0 + m * 60 + 11).is_none());
        }
        // last event at T0+130; idle after 300 s
        assert!(tr.tick(T0 + 130 + 299).is_none());
        let s = tr.tick(T0 + 130 + 300).unwrap();
        assert_eq!((s.start, s.end, s.kind), (T0, T0 + 180, Kind::You));
        assert_eq!((s.project.as_str(), s.path.as_str()), ("fund-hub", "C:\\dev\\fund-hub"));
        assert!(tr.tick(T0 + 1000).is_none());
    }

    #[test]
    fn single_key_is_one_minute() {
        let mut tr = t();
        tr.key(T0 + 59);
        let s = tr.flush(T0 + 60).unwrap();
        assert_eq!((s.start, s.end), (T0, T0 + 60));
    }

    #[test]
    fn many_keys_in_one_minute_count_once() {
        let mut tr = t();
        for i in 0..30 {
            tr.key(T0 + i);
        }
        assert_eq!(tr.flush(T0 + 40).unwrap().secs(), 60);
        assert!(tr.drain().is_empty());
    }

    #[test]
    fn hook_makes_the_minute_claude_even_with_keys() {
        let mut tr = t();
        tr.key(T0 + 5);
        tr.hook(T0 + 20);
        tr.key(T0 + 30);
        let s = tr.flush(T0 + 60).unwrap();
        assert_eq!(s.kind, Kind::Claude);
    }

    #[test]
    fn kind_switch_closes_and_opens() {
        let mut tr = t();
        tr.key(T0 + 5);
        tr.key(T0 + 65);
        tr.hook(T0 + 125);
        tr.hook(T0 + 185);
        tr.key(T0 + 245);
        let first = tr.tick(T0 + 250).unwrap(); // minutes 0-1 closed when minute 2 finished
        assert_eq!((first.start, first.end, first.kind), (T0, T0 + 120, Kind::You));
        let second = tr.tick(T0 + 251);
        assert!(second.is_none()); // claude span (minutes 2-3) closes when minute 4 finishes
        let rest = {
            let a = tr.flush(T0 + 300);
            let mut v: Vec<Span> = a.into_iter().collect();
            v.extend(tr.drain());
            v
        };
        assert_eq!(rest.len(), 2);
        assert_eq!((rest[0].start, rest[0].end, rest[0].kind), (T0 + 120, T0 + 240, Kind::Claude));
        assert_eq!((rest[1].start, rest[1].end, rest[1].kind), (T0 + 240, T0 + 300, Kind::You));
    }

    #[test]
    fn short_gap_inside_idle_is_bridged() {
        let mut tr = t();
        tr.key(T0 + 5); // minute 0
        tr.key(T0 + 185); // minute 3: minutes 1 and 2 empty (120 s < 300)
        let s = tr.flush(T0 + 200).unwrap();
        assert_eq!((s.start, s.end), (T0, T0 + 240));
        assert!(tr.drain().is_empty());
    }

    #[test]
    fn long_gap_makes_two_spans() {
        let mut tr = t();
        tr.key(T0 + 5);
        tr.key(T0 + 5 + 3600); // no tick in between: the gap is still detected
        let mut all: Vec<Span> = tr.flush(T0 + 3700).into_iter().collect();
        all.extend(tr.drain());
        assert_eq!(all.len(), 2);
        assert_eq!((all[0].start, all[0].end), (T0, T0 + 60));
        assert_eq!((all[1].start, all[1].end), (T0 + 3600, T0 + 3660));
    }

    #[test]
    fn activity_resumes_after_idle_close() {
        let mut tr = t();
        tr.key(T0 + 5);
        assert!(tr.tick(T0 + 400).is_some());
        tr.key(T0 + 500);
        let s = tr.flush(T0 + 510).unwrap();
        assert_eq!(s.start, (T0 + 500) / 60 * 60);
    }

    #[test]
    fn flush_closes_the_current_minute() {
        let mut tr = t();
        tr.hook(T0 + 10);
        tr.hook(T0 + 70);
        let s = tr.flush(T0 + 80).unwrap();
        assert_eq!((s.start, s.end, s.kind), (T0, T0 + 120, Kind::Claude));
        assert!(tr.flush(T0 + 90).is_none());
    }

    #[test]
    fn spans_run_straight_through_midnight() {
        // Spans are absolute UTC; splitting by local day is the stats' job.
        let mid = T0 - T0 % 86_400 + 86_400;
        let mut tr = t();
        tr.key(mid - 90);
        tr.key(mid - 30);
        tr.key(mid + 30);
        let s = tr.flush(mid + 40).unwrap();
        assert!(s.start < mid && s.end > mid);
        assert_eq!(s.secs(), 180);
    }
}
