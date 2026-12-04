//! `nook dev bench-games`: play one move against the hardest Chess and Go bots in this process
//! and sample its working set while they think, for the RAM budget in PLAN section 9.

use std::time::{Duration, Instant};

use nook_games::{GameKey, Level, find};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};

fn working_set(sys: &mut System, pid: Pid) -> u64 {
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, ProcessRefreshKind::nothing().with_memory());
    sys.process(pid).map(|p| p.memory()).unwrap_or(0)
}

fn mb(b: u64) -> f64 {
    (b as f64 / 1_048_576.0 * 10.0).round() / 10.0
}

/// Print, per game: working set before, peak while the bot thinks, and the think time.
pub fn run() -> anyhow::Result<()> {
    let pid = sysinfo::get_current_pid().map_err(anyhow::Error::msg)?;
    let mut sys = System::new_with_specifics(RefreshKind::nothing()).map_err(|e| anyhow::anyhow!("{e}"))?;
    // Chess: e2-e4 from the start cursor (e2). Go: a stone at the start cursor.
    let cases: [(&str, &[GameKey]); 2] =
        [("chess", &[GameKey::Enter, GameKey::Up, GameKey::Up, GameKey::Enter]), ("go", &[GameKey::Enter])];
    for (id, keys) in cases {
        let meta = find(id).ok_or_else(|| anyhow::anyhow!("no game {id}"))?;
        let before = working_set(&mut sys, pid);
        let mut game = (meta.new)(Level::Hard, 1);
        for k in keys {
            game.key(*k);
        }
        let played = game.moves();
        let (start, mut peak) = (Instant::now(), before);
        while game.moves() == played && start.elapsed() < Duration::from_secs(10) {
            game.tick(50);
            peak = peak.max(working_set(&mut sys, pid));
            std::thread::sleep(Duration::from_millis(50));
        }
        let answered = game.moves() > played;
        println!(
            "{id:<6} before {:>5.1} MB  peak {:>5.1} MB  (+{:.1})  bot {} in {:.1} s",
            mb(before),
            mb(peak),
            mb(peak.saturating_sub(before)),
            if answered { "moved" } else { "did not move" },
            start.elapsed().as_secs_f64()
        );
    }
    Ok(())
}
