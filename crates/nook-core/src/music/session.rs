//! Source A: the Windows media session (System Media Transport Controls).
//!
//! WinRT calls run on a dedicated MTA worker thread; [`SessionHandle`] talks to it over a
//! channel and only ever reads the last published [`SessionInfo`], so the UI never blocks.

/// What the current media session reports. Default = no session.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionInfo {
    pub has_session: bool,
    pub app_label: String,
    pub title: String,
    pub artist: String,
    pub position_ms: Option<u64>,
    pub duration_ms: Option<u64>,
    pub playing: bool,
}

/// The media-session side of the controller. Control calls are fire-and-forget.
pub trait SessionBackend {
    /// Ask for fresh data; must not block. Read the result with [`SessionBackend::info`].
    fn refresh(&mut self);
    fn info(&self) -> SessionInfo;
    fn toggle(&mut self);
    fn next(&mut self);
    fn prev(&mut self);
}

/// Short lowercase app name from an AppUserModelId: `Spotify.exe` -> `spotify`,
/// `SpotifyAB.SpotifyMusic_zpd...!Spotify` -> `spotify`.
pub fn short_app_label(id: &str) -> String {
    let id = id.rsplit('!').next().unwrap_or(id).to_lowercase();
    match id.strip_suffix(".exe") {
        Some(stem) => stem.rsplit(['\\', '/']).next().unwrap_or(stem).to_string(),
        None => id.rsplit('.').next().unwrap_or(&id).to_string(),
    }
}

#[cfg(windows)]
pub use win::SessionHandle;

#[cfg(not(windows))]
pub struct SessionHandle;

#[cfg(not(windows))]
impl SessionHandle {
    pub fn spawn() -> Self {
        SessionHandle
    }
}

#[cfg(not(windows))]
impl SessionBackend for SessionHandle {
    fn refresh(&mut self) {}
    fn info(&self) -> SessionInfo {
        SessionInfo::default()
    }
    fn toggle(&mut self) {}
    fn next(&mut self) {}
    fn prev(&mut self) {}
}

#[cfg(windows)]
mod win {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::sync::{Arc, Mutex};
    use std::time::{SystemTime, UNIX_EPOCH};

    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    };
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

    use super::{SessionBackend, SessionInfo, short_app_label};

    enum Cmd {
        Refresh,
        Toggle,
        Next,
        Prev,
    }

    pub struct SessionHandle {
        tx: Sender<Cmd>,
        shared: Arc<Mutex<SessionInfo>>,
        pending: Arc<AtomicBool>,
    }

    impl SessionHandle {
        /// Start the worker thread. Nothing is queried until the first `refresh`.
        pub fn spawn() -> Self {
            let (tx, rx) = channel();
            let shared = Arc::new(Mutex::new(SessionInfo::default()));
            let pending = Arc::new(AtomicBool::new(false));
            let (s, p) = (shared.clone(), pending.clone());
            let _ = std::thread::Builder::new().name("nook-media".into()).spawn(move || worker(rx, s, p));
            Self { tx, shared, pending }
        }
    }

    impl SessionBackend for SessionHandle {
        fn refresh(&mut self) {
            // Coalesce: at most one refresh waits in the queue.
            if !self.pending.swap(true, Ordering::AcqRel) {
                let _ = self.tx.send(Cmd::Refresh);
            }
        }
        fn info(&self) -> SessionInfo {
            self.shared.lock().map(|g| g.clone()).unwrap_or_default()
        }
        fn toggle(&mut self) {
            let _ = self.tx.send(Cmd::Toggle);
        }
        fn next(&mut self) {
            let _ = self.tx.send(Cmd::Next);
        }
        fn prev(&mut self) {
            let _ = self.tx.send(Cmd::Prev);
        }
    }

    fn worker(rx: Receiver<Cmd>, shared: Arc<Mutex<SessionInfo>>, pending: Arc<AtomicBool>) {
        // SAFETY: plain COM init on a thread we own; it lives as long as the thread.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let manager = Manager::RequestAsync().and_then(|op| op.join()).ok();
        while let Ok(cmd) = rx.recv() {
            let session = manager.as_ref().and_then(|m| m.GetCurrentSession().ok());
            match cmd {
                Cmd::Refresh => pending.store(false, Ordering::Release),
                Cmd::Toggle => drop(session.as_ref().and_then(|s| s.TryTogglePlayPauseAsync().ok())),
                Cmd::Next => drop(session.as_ref().and_then(|s| s.TrySkipNextAsync().ok())),
                Cmd::Prev => drop(session.as_ref().and_then(|s| s.TrySkipPreviousAsync().ok())),
            }
            let info = session.as_ref().and_then(read).unwrap_or_default();
            if let Ok(mut g) = shared.lock() {
                *g = info;
            }
        }
    }

    fn read(s: &Session) -> Option<SessionInfo> {
        let props = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
        let title = props.Title().map(|t| t.to_string_lossy()).unwrap_or_default();
        let artist = props.Artist().map(|t| t.to_string_lossy()).unwrap_or_default();
        let app = s.SourceAppUserModelId().map(|t| t.to_string_lossy()).unwrap_or_default();
        let playing = s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|st| st == Status::Playing);
        let (mut position_ms, mut duration_ms) = (None, None);
        if let Ok(t) = s.GetTimelineProperties() {
            let ms = |d: i64| (d.max(0) / 10_000) as u64;
            let start = t.StartTime().map(|x| x.duration).unwrap_or(0);
            let end = t.EndTime().map(|x| x.duration).unwrap_or(0);
            let pos = t.Position().map(|x| x.duration).unwrap_or(0);
            if end > start {
                let mut p = ms(pos - start);
                if playing {
                    p += age_ms(t.LastUpdatedTime().map(|x| x.universal_time).unwrap_or(0));
                }
                duration_ms = Some(ms(end - start));
                position_ms = Some(p.min(ms(end - start)));
            }
        }
        Some(SessionInfo {
            has_session: true,
            app_label: short_app_label(&app),
            title,
            artist,
            position_ms,
            duration_ms,
            playing,
        })
    }

    /// Milliseconds since the timeline was last updated (extrapolates the position while
    /// playing). `last` is a Windows FILETIME-style tick count (100 ns since 1601).
    fn age_ms(last: i64) -> u64 {
        const EPOCH_DIFF_SECS: i64 = 11_644_473_600;
        if last <= 0 {
            return 0;
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
        let age = now - (last / 10_000 - EPOCH_DIFF_SECS * 1000);
        if (0..86_400_000).contains(&age) { age as u64 } else { 0 }
    }
}
