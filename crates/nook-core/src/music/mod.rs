//! Music: the Windows media session (source A) or a local folder (source B).
//!
//! `Music` is UI-agnostic: the Fun tab and the bottom bar read [`NowPlaying`] snapshots and call
//! the control methods. Nothing is loaded or played until the user acts: the media session worker
//! starts on the first `poll`, the audio device only opens when the user plays a local track.

mod levels;
mod local;
mod queue;
mod session;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use local::{Player, RodioPlayer};
use queue::{Queue, scan_folder, title_of};
use session::{SessionBackend, SessionHandle, SessionInfo};

/// Restart the current track instead of going back when it has played this long.
const RESTART_AFTER_MS: u64 = 3000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Source {
    #[default]
    Session,
    Local,
}

/// Everything the UI needs to draw the Music box and the bottom bar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NowPlaying {
    pub source: Source,
    /// "spotify", "local", or "nothing playing".
    pub app_label: String,
    pub title: String,
    pub artist: String,
    pub position_ms: Option<u64>,
    pub duration_ms: Option<u64>,
    pub playing: bool,
    /// 0..=7 per bar; empty when not available (always empty for the media session).
    pub levels: Vec<u8>,
    /// Local folder, `None` when `music_dir` is not set.
    pub folder: Option<String>,
    /// Local source only: "set music_dir in config", "no music files in ...", errors.
    pub message: Option<String>,
    pub shuffle: bool,
    pub repeat: bool,
}

type SessionFactory = Box<dyn FnMut() -> Box<dyn SessionBackend>>;
type PlayerFactory = Box<dyn FnMut() -> Result<Box<dyn Player>, String>>;

pub struct Music {
    source: Source,
    music_dir: Option<String>,
    session_factory: SessionFactory,
    session: Option<Box<dyn SessionBackend>>,
    session_info: SessionInfo,
    player_factory: PlayerFactory,
    player: Option<Box<dyn Player>>,
    queue: Option<Queue>,
    /// A track has been started (it may be paused).
    started: bool,
    message: Option<String>,
    seed: u64,
}

impl Music {
    /// Real backends, created lazily.
    pub fn new(music_dir: Option<String>) -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64);
        Self::with_backends(
            music_dir,
            seed,
            Box::new(|| Box::new(SessionHandle::spawn())),
            Box::new(|| RodioPlayer::open().map(|p| Box::new(p) as Box<dyn Player>)),
        )
    }

    /// Backends supplied by the caller (tests pass fakes).
    fn with_backends(
        music_dir: Option<String>,
        seed: u64,
        session_factory: SessionFactory,
        player_factory: PlayerFactory,
    ) -> Self {
        Self {
            source: Source::Session,
            music_dir: music_dir.filter(|d| !d.trim().is_empty()),
            session_factory,
            session: None,
            session_info: SessionInfo::default(),
            player_factory,
            player: None,
            queue: None,
            started: false,
            message: None,
            seed,
        }
    }

    #[allow(dead_code)] // the app reads `NowPlaying::source`; kept for callers and tests
    pub fn source(&self) -> Source {
        self.source
    }

    /// Cheap. Call about 4x/s while the Fun tab is visible, about 1x/s otherwise.
    pub fn poll(&mut self) {
        match self.source {
            Source::Session => {
                let backend = self.session.get_or_insert_with(|| (self.session_factory)());
                backend.refresh();
                self.session_info = backend.info();
            }
            Source::Local => {
                if self.started && self.player.as_ref().is_some_and(|p| p.is_finished()) {
                    self.advance_after_end();
                }
            }
        }
    }

    pub fn snapshot(&self) -> NowPlaying {
        match self.source {
            Source::Session => self.session_snapshot(),
            Source::Local => self.local_snapshot(),
        }
    }

    /// `♪ <title>` text for the bottom bar, only while something plays.
    #[allow(dead_code)] // the app derives the bar title from its cached snapshot
    pub fn bottom_title(&self) -> Option<String> {
        let np = self.snapshot();
        (np.playing && !np.title.is_empty()).then_some(np.title)
    }

    pub fn toggle_source(&mut self) {
        match self.source {
            Source::Session => {
                self.source = Source::Local;
                self.ensure_queue();
            }
            Source::Local => {
                self.source = Source::Session;
                if let Some(p) = self.player.as_mut().filter(|_| self.started) {
                    p.pause();
                }
            }
        }
    }

    pub fn play_pause(&mut self) {
        match self.source {
            Source::Session => self.with_session(|s| s.toggle()),
            Source::Local => self.local_play_pause(),
        }
    }

    pub fn next(&mut self) {
        match self.source {
            Source::Session => self.with_session(|s| s.next()),
            Source::Local => {
                if self.queue_ready() {
                    let more = self.queue.as_mut().is_some_and(|q| q.advance());
                    if more { self.play_current() } else { self.finish_queue() }
                }
            }
        }
    }

    pub fn prev(&mut self) {
        match self.source {
            Source::Session => self.with_session(|s| s.prev()),
            Source::Local => {
                if !self.queue_ready() {
                    return;
                }
                let elapsed = self.player.as_ref().map_or(0, |p| p.position_ms());
                if !(self.started && elapsed > RESTART_AFTER_MS) {
                    if let Some(q) = self.queue.as_mut() {
                        q.back();
                    }
                }
                self.play_current();
            }
        }
    }

    pub fn toggle_shuffle(&mut self) {
        if self.queue_ready() {
            if let Some(q) = self.queue.as_mut() {
                q.set_shuffle(!q.shuffle());
            }
        }
    }

    pub fn toggle_repeat(&mut self) {
        if let Some(q) = self.queue.as_mut() {
            q.repeat = !q.repeat;
        }
    }

    // ---- internals ----

    fn with_session(&mut self, f: impl FnOnce(&mut dyn SessionBackend)) {
        let backend = self.session.get_or_insert_with(|| (self.session_factory)());
        f(backend.as_mut());
        backend.refresh();
    }

    fn session_snapshot(&self) -> NowPlaying {
        let i = &self.session_info;
        NowPlaying {
            source: Source::Session,
            app_label: if i.has_session { i.app_label.clone() } else { "nothing playing".into() },
            title: i.title.clone(),
            artist: i.artist.clone(),
            position_ms: i.position_ms,
            duration_ms: i.duration_ms,
            playing: i.has_session && i.playing,
            folder: self.music_dir.clone(),
            ..NowPlaying::default()
        }
    }

    fn local_snapshot(&self) -> NowPlaying {
        let mut np = NowPlaying {
            source: Source::Local,
            app_label: "local".into(),
            folder: self.music_dir.clone(),
            message: self.message.clone(),
            ..NowPlaying::default()
        };
        if self.music_dir.is_none() {
            np.message = Some("set music_dir in config".into());
            return np;
        }
        if let Some(q) = &self.queue {
            np.title = q.current().map(title_of).unwrap_or_default();
            np.shuffle = q.shuffle();
            np.repeat = q.repeat;
        }
        if let (true, Some(p)) = (self.started, &self.player) {
            np.position_ms = Some(p.position_ms());
            np.duration_ms = p.duration_ms();
            np.playing = !p.is_paused();
            np.levels = p.levels();
        }
        np
    }

    /// Scan the folder once, the first time local is selected.
    fn ensure_queue(&mut self) {
        if self.queue.is_some() {
            return;
        }
        let Some(dir) = self.music_dir.clone() else { return };
        match scan_folder(Path::new(&dir)) {
            Ok(files) if files.is_empty() => self.message = Some(format!("no music files in {dir}")),
            Ok(files) => {
                self.queue = Some(Queue::new(files, self.seed));
                self.message = None;
            }
            Err(e) => self.message = Some(format!("can't read {dir}: {e}")),
        }
    }

    fn queue_ready(&mut self) -> bool {
        self.ensure_queue();
        self.queue.as_ref().is_some_and(|q| !q.is_empty())
    }

    fn local_play_pause(&mut self) {
        if !self.queue_ready() {
            return;
        }
        match (self.started, self.player.as_mut()) {
            (true, Some(p)) if p.is_paused() => p.resume(),
            (true, Some(p)) => p.pause(),
            _ => self.play_current(),
        }
    }

    /// Start the queue's current track, opening the audio device on first use.
    fn play_current(&mut self) {
        let Some(path) = self.queue.as_ref().and_then(|q| q.current()).map(PathBuf::from) else { return };
        if self.player.is_none() {
            match (self.player_factory)() {
                Ok(p) => self.player = Some(p),
                Err(e) => {
                    self.message = Some(e);
                    return;
                }
            }
        }
        let Some(p) = self.player.as_mut() else { return };
        match p.play_file(&path) {
            Ok(()) => {
                self.started = true;
                self.message = None;
            }
            Err(e) => {
                self.started = false;
                self.message = Some(format!("can't play {}: {e}", title_of(&path)));
            }
        }
    }

    fn advance_after_end(&mut self) {
        if self.queue.as_mut().is_some_and(|q| q.advance()) {
            self.play_current();
        } else {
            self.finish_queue();
        }
    }

    /// End of queue without repeat: stop and go back to the first track, ready to play again.
    fn finish_queue(&mut self) {
        if let Some(p) = self.player.as_mut() {
            p.stop();
        }
        self.started = false;
        if let Some(q) = self.queue.as_mut() {
            q.rewind();
        }
    }

    /// Current queue order as titles (for tests and debugging).
    #[cfg(test)]
    fn current_title(&self) -> Option<String> {
        self.queue.as_ref().and_then(|q| q.current()).map(title_of)
    }
}
