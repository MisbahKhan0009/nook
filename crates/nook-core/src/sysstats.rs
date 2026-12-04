//! Cheap system stats for the top bar. Refreshes only CPU usage, memory,
//! networks and our own process (PLAN section 9: nothing else).
#![allow(dead_code)]

use std::time::Instant;

use sysinfo::{
    MemoryRefreshKind, Networks, Pid, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System,
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stats {
    pub cpu_pct: Option<f32>,
    pub ram_used: u64,
    pub ram_total: u64,
    pub own_bytes: u64,
    pub net_down_bps: Option<f64>,
    pub net_up_bps: Option<f64>,
}

pub struct Sampler {
    sys: Option<System>,
    nets: Option<Networks>,
    pid: Option<Pid>,
    last: Option<Instant>,
}

impl Sampler {
    pub fn new() -> Self {
        let sys = System::new_with_specifics(RefreshKind::nothing()).ok();
        let nets = Networks::new_with_refreshed_list().ok();
        let pid = sysinfo::get_current_pid().ok();
        Self { sys, nets, pid, last: None }
    }

    /// Refresh and read. CPU and net are `None` on the first call (they are deltas).
    pub fn sample(&mut self) -> Stats {
        let mut out = Stats::default();
        let first = self.last.is_none();
        let now = Instant::now();
        let secs = self.last.map(|t| now.duration_since(t).as_secs_f64());
        if let Some(sys) = self.sys.as_mut() {
            sys.refresh_cpu_usage();
            sys.refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());
            if !first {
                out.cpu_pct = Some(sys.global_cpu_usage());
            }
            out.ram_used = sys.used_memory();
            out.ram_total = sys.total_memory();
            if let Some(pid) = self.pid {
                sys.refresh_processes_specifics(
                    ProcessesToUpdate::Some(&[pid]),
                    true,
                    ProcessRefreshKind::nothing().with_memory(),
                );
                out.own_bytes = sys.process(pid).map(|p| p.memory()).unwrap_or(0);
            }
        }
        if let Some(nets) = self.nets.as_mut() {
            nets.refresh(true);
            if let Some(secs) = secs.filter(|s| *s > 0.0) {
                let (rx, tx) = nets
                    .iter()
                    .fold((0u64, 0u64), |(r, t), (_, n)| (r + n.received(), t + n.transmitted()));
                out.net_down_bps = Some(rx as f64 / secs);
                out.net_up_bps = Some(tx as f64 / secs);
            }
        }
        self.last = Some(now);
        out
    }
}

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
const MIB: f64 = 1024.0 * 1024.0;

/// "7.9/16G"
pub fn fmt_ram(used: u64, total: u64) -> String {
    format!("{:.1}/{:.0}G", used as f64 / GIB, total as f64 / GIB)
}

/// "14MB", one decimal under 10: "9.6MB"
pub fn fmt_mb(bytes: u64) -> String {
    let mb = bytes as f64 / MIB;
    if mb < 10.0 { format!("{mb:.1}MB") } else { format!("{mb:.0}MB") }
}

/// Bytes per second: "0", "512", "18.4k", "1.2M".
pub fn fmt_rate(bps: f64) -> String {
    if bps < 1.0 {
        "0".into()
    } else if bps < 1000.0 {
        format!("{bps:.0}")
    } else if bps < 1_000_000.0 {
        format!("{:.1}k", bps / 1000.0)
    } else {
        format!("{:.1}M", bps / 1_000_000.0)
    }
}

/// "21%", or "–" while unknown.
pub fn fmt_pct(p: Option<f32>) -> String {
    match p {
        Some(v) => format!("{v:.0}%"),
        None => "–".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatters() {
        assert_eq!(fmt_ram((7.9 * GIB) as u64, (16.0 * GIB) as u64), "7.9/16G");
        assert_eq!(fmt_mb(14 * 1024 * 1024), "14MB");
        assert_eq!(fmt_mb((9.6 * MIB) as u64), "9.6MB");
        assert_eq!(fmt_rate(0.0), "0");
        assert_eq!(fmt_rate(512.0), "512");
        assert_eq!(fmt_rate(18_400.0), "18.4k");
        assert_eq!(fmt_rate(1_200_000.0), "1.2M");
        assert_eq!(fmt_pct(Some(20.6)), "21%");
        assert_eq!(fmt_pct(None), "–");
    }

    #[test]
    fn first_sample_has_no_deltas() {
        let mut s = Sampler::new();
        let a = s.sample();
        assert!(a.cpu_pct.is_none());
        assert!(a.net_down_bps.is_none());
        assert!(a.ram_total > 0);
        let b = s.sample();
        assert!(b.cpu_pct.is_some());
    }
}
