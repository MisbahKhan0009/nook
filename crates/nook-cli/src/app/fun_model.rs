//! State of the Fun tab: the game list, the one loaded game, focus, saves, records and the
//! tick policy. Pure data and logic (time comes in as arguments), so tests need no terminal.
//! Keys live in `fun_keys`, drawing data in `fun_view`.

use std::time::{Duration, Instant};

use nook_games::{Game, GameKey, Level, Meta, Outcome};

use super::fun_store::{FunStore, Index, IndexEntry, Record, Records, SaveFile};
use crate::music::{Music, NowPlaying};

/// Real-time games tick at most 30 times a second.
pub const REALTIME_STEP: Duration = Duration::from_millis(33);
/// Turn-based games tick 10 times a second (bot moves).
pub const TURN_STEP: Duration = Duration::from_millis(100);
/// One tick never advances a game by more than this.
pub const MAX_DT: Duration = Duration::from_millis(100);
/// Real-time games are written to disk this often while played.
pub const AUTOSAVE: Duration = Duration::from_secs(5);

/// A music key of the list focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MusicCmd {
    Source,
    PlayPause,
    Prev,
    Next,
    Shuffle,
    Repeat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FunFocus {
    List,
    Board,
}

/// The loaded game with what the host tracks about it.
pub struct Active {
    pub game: Box<dyn Game>,
    pub seed: u64,
    pub started_ms: i64,
    pub played_ms: u64,
    /// `moves()` at the last write; `None` until the game was written once.
    pub saved_moves: Option<u32>,
    pub outcome_seen: bool,
    pub last_save: Instant,
    /// Changed since the last write.
    pub dirty: bool,
}

pub struct FunUi {
    pub store: FunStore,
    pub metas: Vec<Meta>,
    /// Registry indexes in list order (grouped).
    pub order: Vec<usize>,
    /// Position in `order`.
    pub selected: usize,
    pub index: Index,
    pub records: Records,
    pub active: Option<Active>,
    pub focus: FunFocus,
    pub confirm_new: bool,
    /// Level for the next new game.
    pub level: Level,
    /// Seed source for new games.
    pub seed: u64,
    pub last_tick: Option<Instant>,
    pub next_tick: Option<Instant>,
    /// Created with the tab, never before.
    pub music: Option<Music>,
    /// Last music snapshot (the bottom bar and the box read this).
    pub np: NowPlaying,
    /// Headless snapshots: `np` is fixed and the music is never polled or controlled.
    pub np_fixed: bool,
    pub music_next: Option<Instant>,
    /// The last music key routed (tests read it; headless runs never act on it).
    pub last_music: Option<MusicCmd>,
    /// A failed write, shown once by the app.
    pub error: Option<String>,
}

/// List group of a game id (the design's ARCADE, BOARD, PUZZLE).
pub fn group_of(id: &str) -> u8 {
    match id {
        "territory" | "blocks" | "snake" | "g2048" | "shooter" | "asteroids" | "sokoban" | "typing" | "cycles" => 0,
        "nonograms" => 2,
        _ => 1,
    }
}

pub fn group_name(group: u8) -> &'static str {
    ["ARCADE", "BOARD", "PUZZLE"][usize::from(group.min(2))]
}

impl FunUi {
    pub fn new(store: FunStore, music: Music) -> Self {
        let metas = nook_games::registry();
        let mut order: Vec<usize> = (0..metas.len()).collect();
        order.sort_by_key(|&i| (group_of(metas[i].id), i));
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64);
        let (index, records) = (store.load_index(), store.load_records());
        Self {
            store,
            metas,
            order,
            selected: 0,
            index,
            records,
            active: None,
            focus: FunFocus::List,
            confirm_new: false,
            level: Level::Normal,
            seed,
            last_tick: None,
            next_tick: None,
            music: Some(music),
            np: NowPlaying::default(),
            np_fixed: false,
            music_next: None,
            last_music: None,
            error: None,
        }
    }

    pub fn meta(&self) -> &Meta {
        &self.metas[self.order[self.selected]]
    }

    /// The tab was opened: list focus, the selected game shown from its save.
    pub fn open(&mut self) {
        self.index = self.store.load_index();
        self.records = self.store.load_records();
        self.focus = FunFocus::List;
        self.confirm_new = false;
        self.disarm();
        self.load_display();
    }

    /// Leaving the tab: write the game, drop it, keep the list data.
    pub fn leave(&mut self, now: Instant) {
        self.save_active(now);
        self.active = None;
        self.focus = FunFocus::List;
        self.confirm_new = false;
        self.disarm();
    }

    /// Show the selected game from its save (paused); nothing when it has none.
    fn load_display(&mut self) {
        self.active = None;
        let (id, load) = (self.meta().id, self.meta().load);
        let Some(save) = self.store.load_save(id) else { return };
        let Some(game) = load(&save.state) else { return };
        self.level = game.level();
        self.active = Some(Active {
            outcome_seen: game.outcome().is_some(),
            saved_moves: Some(game.moves()),
            game,
            seed: save.seed,
            started_ms: save.started_ms,
            played_ms: save.played_ms,
            last_save: Instant::now(),
            dirty: false,
        });
    }

    /// Move the selection (clamped); the old game is written and dropped, the new one loaded.
    pub fn select_delta(&mut self, delta: isize, now: Instant) {
        let target = self.selected.saturating_add_signed(delta).min(self.order.len() - 1);
        self.confirm_new = false;
        if target == self.selected {
            return;
        }
        self.save_active(now);
        self.selected = target;
        self.load_display();
    }

    /// Enter: play the saved game or start a new one; the board gets the keys.
    pub fn enter(&mut self, now: Instant, wall_ms: i64) {
        if self.active.is_none() {
            self.start_new(now, wall_ms);
        }
        self.focus = FunFocus::Board;
        self.arm(now);
    }

    /// `n`: starts at once when there is no save, else asks first. True when it asked.
    pub fn new_game(&mut self, now: Instant, wall_ms: i64) -> bool {
        if self.active.is_some() {
            self.confirm_new = true;
            return true;
        }
        self.enter(now, wall_ms);
        false
    }

    /// The answer to the "replaces the save" question: `y` confirms, anything else cancels.
    pub fn answer_new(&mut self, yes: bool, now: Instant, wall_ms: i64) {
        self.confirm_new = false;
        if yes {
            self.start_new(now, wall_ms);
            self.focus = FunFocus::Board;
            self.arm(now);
        }
    }

    fn next_seed(&mut self) -> u64 {
        self.seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.seed
    }

    /// Replace the game (and its save) with a new one at the current level.
    pub fn start_new(&mut self, now: Instant, wall_ms: i64) {
        let seed = self.next_seed();
        let game = (self.meta().new)(self.level, seed);
        self.active = Some(Active {
            game,
            seed,
            started_ms: wall_ms,
            played_ms: 0,
            saved_moves: None,
            outcome_seen: false,
            last_save: now,
            dirty: true,
        });
        self.disarm();
        self.persist(now);
    }

    /// `d`: the next bot level, applied to the game and written.
    pub fn cycle_level(&mut self, now: Instant) {
        match self.active.as_mut() {
            Some(a) => {
                let next = a.game.level().next();
                a.game.set_level(next);
                self.level = a.game.level();
                a.dirty = true;
                self.persist(now);
            }
            None => self.level = self.level.next(),
        }
    }

    /// Board focus ends: pause, write.
    pub fn pause(&mut self, now: Instant) {
        self.focus = FunFocus::List;
        self.save_active(now);
        self.disarm();
    }

    /// A key for the game. True when it changed the game.
    pub fn game_key(&mut self, k: GameKey, now: Instant) -> bool {
        if self.focus != FunFocus::Board {
            return false;
        }
        let Some(a) = self.active.as_mut() else { return false };
        let changed = a.game.key(k);
        a.dirty |= changed;
        self.after_change(now);
        self.arm(now);
        changed
    }

    // ---- ticking ----

    fn step(&self) -> Duration {
        match &self.active {
            Some(a) if a.game.realtime() => REALTIME_STEP,
            _ => TURN_STEP,
        }
    }

    fn disarm(&mut self) {
        (self.last_tick, self.next_tick) = (None, None);
    }

    /// Start the tick clock when the board has focus and the game is not over.
    fn arm(&mut self, now: Instant) {
        let live = self.focus == FunFocus::Board && self.active.as_ref().is_some_and(|a| a.game.outcome().is_none());
        if !live {
            self.disarm();
        } else if self.next_tick.is_none() {
            self.next_tick = Some(now + self.step());
            self.last_tick = Some(now);
        }
    }

    /// When the next game tick is due; `None` while the list has focus, nothing runs or the
    /// game is over. The caller adds "the tab is visible".
    pub fn next_tick(&self) -> Option<Instant> {
        if self.focus == FunFocus::Board { self.next_tick } else { None }
    }

    /// Run the tick that is due at `now`. True when the screen needs a redraw.
    pub fn tick(&mut self, now: Instant) -> bool {
        if self.focus != FunFocus::Board || self.next_tick.is_none_or(|t| now < t) {
            return false;
        }
        let step = self.step();
        let Some(a) = self.active.as_mut() else { return false };
        let dt = self.last_tick.map_or(step, |t| now.saturating_duration_since(t)).min(MAX_DT);
        let dt_ms = dt.as_millis() as u32;
        let changed = a.game.tick(dt_ms);
        a.played_ms += u64::from(dt_ms);
        a.dirty = true;
        self.last_tick = Some(now);
        self.next_tick = Some(now + step);
        self.after_change(now);
        self.arm(now);
        changed
    }

    // ---- saving ----

    /// Outcome records, and the writes the game's progress calls for.
    fn after_change(&mut self, now: Instant) {
        let Some(a) = self.active.as_mut() else { return };
        let outcome = a.game.outcome();
        let first = outcome.filter(|_| !a.outcome_seen);
        a.outcome_seen = outcome.is_some();
        let write = first.is_some()
            || if a.game.realtime() {
                a.dirty && now.saturating_duration_since(a.last_save) >= AUTOSAVE
            } else {
                a.saved_moves != Some(a.game.moves())
            };
        if let Some(o) = first {
            self.record(o);
        }
        if write {
            self.persist(now);
        }
    }

    fn record(&mut self, o: Outcome) {
        let id = self.meta().id.to_string();
        let r: &mut Record = self.records.entry(id).or_default();
        match o {
            Outcome::Won => r.won += 1,
            Outcome::Lost => r.lost += 1,
            Outcome::Draw => r.draw += 1,
            Outcome::Score(n) => r.best = r.best.max(n),
        }
        if let Err(e) = self.store.write_records(&self.records) {
            self.error = Some(format!("could not save records: {e}"));
        }
    }

    /// Write the loaded game and its index line.
    pub fn persist(&mut self, now: Instant) {
        let id = self.meta().id;
        let Some(a) = self.active.as_mut() else { return };
        let save = SaveFile {
            seed: a.seed,
            level: a.game.level(),
            started_ms: a.started_ms,
            played_ms: a.played_ms,
            state: a.game.save(),
        };
        a.saved_moves = Some(a.game.moves());
        a.last_save = now;
        a.dirty = false;
        let entry = IndexEntry { status: a.game.status(), started_ms: a.started_ms, played_ms: a.played_ms };
        self.index.insert(id.to_string(), entry);
        let res = self.store.write_save(id, &save).and_then(|()| self.store.write_index(&self.index));
        if let Err(e) = res {
            self.error = Some(format!("could not save the game: {e}"));
        }
    }

    fn save_active(&mut self, now: Instant) {
        if self.active.as_ref().is_some_and(|a| a.dirty) {
            self.persist(now);
        }
    }
}
