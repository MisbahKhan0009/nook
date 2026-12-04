//! Maps the ingested session state and the git/mcp readers to the side panel model.

use chrono::{DateTime, FixedOffset, Timelike};

use crate::config::Config;
use crate::ingest::pace::{self, FIVE_HOUR_SECS, WEEK_SECS};
use crate::ingest::{Limit, SessionState, burn};
use crate::ui::gitinfo::GitInfo;
use crate::ui::mcp::McpServer;
use crate::ui::{
    BurnView, ContextView, GitFileView, GitView, LimitView, McpView, SidePanelModel, TodoStatus, TodoView,
};

const BURN_BUCKET_SECS: i64 = 900;
const BURN_BUCKETS: usize = 20;

fn hhmm(ts: i64, tz: FixedOffset) -> Option<String> {
    let d: DateTime<FixedOffset> = DateTime::from_timestamp(ts, 0)?.with_timezone(&tz);
    Some(format!("{:02}:{:02}", d.hour(), d.minute()))
}

fn context(st: &SessionState, cfg: &Config) -> Option<ContextView> {
    let size = st.ctx_size.filter(|s| *s > 0)?;
    let used = st.ctx_used_tokens.or_else(|| st.ctx_used_pct.map(|p| (p / 100.0 * size as f64).round() as u64))?;
    let pct = st.ctx_used_pct.unwrap_or(used as f64 / size as f64 * 100.0);
    let split = st.split.as_ref().map(|s| (s.sys, s.files, s.chat));
    Some(ContextView { used, size, pct, split, compact_pct: cfg.auto_compact_pct })
}

/// Official limit with pace, else a config-based estimate, else `None` (`–`).
fn limit(
    label: &str,
    official: Option<&Limit>,
    window: i64,
    cfg_tokens: u64,
    st: &SessionState,
    now: i64,
    tz: FixedOffset,
) -> Option<LimitView> {
    if let Some(l) = official {
        let p = pace::pace(l, window, now);
        return Some(LimitView {
            label: label.into(),
            used_pct: l.used_pct,
            pace_pct: Some(p.elapsed_pct),
            reset_label: pace::reset_label(l.resets_at, window, now, tz),
            pace_text: Some(pace::pace_text(&p, now, tz)),
            over: p.over,
            est: false,
        });
    }
    if cfg_tokens == 0 {
        return None;
    }
    let used: u64 = st.burn.iter().filter(|(t, _)| *t >= now - window && *t <= now).map(|b| b.1).sum();
    Some(LimitView {
        label: label.into(),
        used_pct: used as f64 / cfg_tokens as f64 * 100.0,
        pace_pct: None,
        reset_label: "est".into(),
        pace_text: None,
        over: false,
        est: true,
    })
}

fn burn_view(st: &SessionState, now: i64, tz: FixedOffset) -> Option<BurnView> {
    let start = now - FIVE_HOUR_SECS;
    if !st.burn.iter().any(|(t, _)| *t >= start && *t <= now) {
        return None;
    }
    Some(BurnView {
        buckets: burn::buckets(&st.burn, now, BURN_BUCKET_SECS, BURN_BUCKETS),
        start_label: hhmm(start, tz).unwrap_or_default(),
    })
}

fn hook_failure(st: &SessionState, tz: FixedOffset) -> Option<String> {
    let f = st.last_hook_failure.as_ref()?;
    let mut s = f.name.clone();
    if let Some(c) = f.exit_code {
        s.push_str(&format!(" · exit {c}"));
    }
    if let Some(t) = hhmm(f.ts_ms / 1000, tz) {
        s.push_str(&format!(" · {t}"));
    }
    Some(s)
}

/// Build the side panel model. `now` is unix seconds.
pub fn build(
    state: Option<&SessionState>,
    git: Option<&GitInfo>,
    branch_fallback: Option<&str>,
    mcp: Option<&[McpServer]>,
    cfg: &Config,
    now: i64,
    tz: FixedOffset,
) -> SidePanelModel {
    let mut m = SidePanelModel {
        git: git.map(|g| GitView {
            branch: g.branch.clone(),
            ahead: g.ahead,
            behind: g.behind,
            files: g
                .files
                .iter()
                .map(|f| GitFileView { status: f.status, path: f.path.clone(), added: f.added, removed: f.removed })
                .collect(),
        }),
        git_branch: branch_fallback.map(str::to_string),
        mcp: mcp.map(|l| l.iter().map(|s| McpView { name: s.name.clone(), ok: s.ok }).collect()),
        ..Default::default()
    };
    let Some(st) = state else { return m };
    m.context = context(st, cfg);
    m.tokens_in = st.total_in;
    m.tokens_out = st.total_out;
    m.cost_usd = st.cost_usd;
    m.five_hour = limit("5-hour", st.five_hour.as_ref(), FIVE_HOUR_SECS, cfg.limits.five_hour_tokens, st, now, tz);
    m.weekly = limit("weekly", st.seven_day.as_ref(), WEEK_SECS, cfg.limits.weekly_tokens, st, now, tz);
    m.burn = burn_view(st, now, tz);
    m.todos = st.todos.as_ref().map(|t| {
        t.iter()
            .map(|x| TodoView {
                text: x.content.clone(),
                status: match x.status.as_str() {
                    "completed" => TodoStatus::Done,
                    "in_progress" => TodoStatus::Active,
                    _ => TodoStatus::Pending,
                },
            })
            .collect()
    });
    m.hooks_ok = Some(st.hooks_ok);
    m.hooks_failed = st.hooks_failed;
    m.hook_failure = hook_failure(st, tz);
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ingest::reader::from_fixture_dir;
    use crate::ingest::state::{ContextSplit, HookFailure, Todo};

    fn utc() -> FixedOffset {
        FixedOffset::east_opt(0).unwrap()
    }

    #[test]
    fn hand_made_state_maps() {
        let now = 1_800_000_000;
        let st = SessionState {
            ctx_size: Some(200_000),
            ctx_used_pct: Some(50.0),
            split: Some(ContextSplit { sys: 10, files: 20, chat: 30 }),
            total_in: Some(5),
            total_out: Some(7),
            cost_usd: Some(1.5),
            five_hour: Some(Limit { used_pct: 40.0, resets_at: now + 3600 }),
            burn: vec![(now - 100, 500), (now - 6 * 3600, 9)],
            todos: Some(vec![
                Todo { content: "a".into(), status: "completed".into() },
                Todo { content: "b".into(), status: "in_progress".into() },
                Todo { content: "c".into(), status: "pending".into() },
            ]),
            hooks_ok: 3,
            hooks_failed: 1,
            last_hook_failure: Some(HookFailure { name: "Pre".into(), exit_code: Some(2), ts_ms: now * 1000 }),
            ..Default::default()
        };
        let m = build(Some(&st), None, Some("main"), None, &Config::default(), now, utc());
        let c = m.context.unwrap();
        assert_eq!((c.used, c.size, c.pct, c.split, c.compact_pct), (100_000, 200_000, 50.0, Some((10, 20, 30)), 80));
        assert_eq!((m.tokens_in, m.tokens_out, m.cost_usd), (Some(5), Some(7), Some(1.5)));
        let f = m.five_hour.unwrap();
        assert!(!f.est && f.pace_pct.is_some() && f.pace_text.is_some());
        assert!(f.reset_label.starts_with("resets "));
        assert!(m.weekly.is_none(), "no official value, no configured limit");
        assert_eq!(m.burn.as_ref().unwrap().buckets.iter().sum::<u64>(), 500);
        let t = m.todos.unwrap();
        assert_eq!((t[0].status, t[1].status, t[2].status), (TodoStatus::Done, TodoStatus::Active, TodoStatus::Pending));
        assert_eq!((m.hooks_ok, m.hooks_failed), (Some(3), 1));
        assert!(m.hook_failure.unwrap().starts_with("Pre · exit 2 · "));
        assert_eq!(m.git_branch.as_deref(), Some("main"));
    }

    #[test]
    fn missing_data_stays_none() {
        let m = build(Some(&SessionState::default()), None, None, None, &Config::default(), 0, utc());
        assert!(m.context.is_none() && m.five_hour.is_none() && m.burn.is_none() && m.todos.is_none());
        assert_eq!(m.hooks_ok, Some(0));
        assert!(build(None, None, None, None, &Config::default(), 0, utc()).hooks_ok.is_none());
    }

    #[test]
    fn configured_limit_is_an_estimate() {
        let mut cfg = Config::default();
        cfg.limits.five_hour_tokens = 1000;
        let st = SessionState { burn: vec![(95, 250)], ..Default::default() };
        let l = build(Some(&st), None, None, None, &cfg, 100, utc()).five_hour.unwrap();
        assert!(l.est && (l.used_pct - 25.0).abs() < 1e-9 && l.pace_text.is_none());
    }

    #[test]
    fn fixtures_map_to_real_values() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("nook-core").join("tests").join("fixtures");
        let st = from_fixture_dir(&dir);
        let now = st.five_hour.as_ref().unwrap().resets_at - 3600;
        let m = build(Some(&st), None, None, None, &Config::default(), now, utc());
        assert_eq!(m.context.unwrap().size, 1_000_000);
        assert_eq!(m.five_hour.unwrap().used_pct, 3.0);
        assert_eq!(m.weekly.unwrap().used_pct, 35.0);
        assert!((m.cost_usd.unwrap() - 0.666_487_895).abs() < 1e-6);
    }
}
