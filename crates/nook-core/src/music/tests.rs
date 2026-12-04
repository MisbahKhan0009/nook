//! Controller tests with fake backends: no audio device, no real media session.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use super::levels::{BARS, LevelRing, quantise};
use super::queue::{Queue, scan_folder};
use super::session::short_app_label;
use super::*;

#[derive(Default)]
struct Log {
    session: Vec<&'static str>,
    player: Vec<String>,
    info: SessionInfo,
    paused: bool,
    finished: bool,
    position_ms: u64,
    fail_open: bool,
}

type Shared = Rc<RefCell<Log>>;

struct FakeSession(Shared);

impl SessionBackend for FakeSession {
    fn refresh(&mut self) {
        self.0.borrow_mut().session.push("refresh");
    }
    fn info(&self) -> SessionInfo {
        self.0.borrow().info.clone()
    }
    fn toggle(&mut self) {
        self.0.borrow_mut().session.push("toggle");
    }
    fn next(&mut self) {
        self.0.borrow_mut().session.push("next");
    }
    fn prev(&mut self) {
        self.0.borrow_mut().session.push("prev");
    }
}

struct FakePlayer(Shared);

impl Player for FakePlayer {
    fn play_file(&mut self, path: &Path) -> Result<(), String> {
        let mut l = self.0.borrow_mut();
        l.player.push(format!("play {}", title_of(path)));
        l.paused = false;
        l.finished = false;
        l.position_ms = 0;
        Ok(())
    }
    fn pause(&mut self) {
        self.0.borrow_mut().paused = true;
    }
    fn resume(&mut self) {
        self.0.borrow_mut().paused = false;
    }
    fn stop(&mut self) {
        self.0.borrow_mut().player.push("stop".into());
    }
    fn is_paused(&self) -> bool {
        self.0.borrow().paused
    }
    fn is_finished(&self) -> bool {
        self.0.borrow().finished
    }
    fn position_ms(&self) -> u64 {
        self.0.borrow().position_ms
    }
    fn duration_ms(&self) -> Option<u64> {
        Some(200_000)
    }
    fn levels(&self) -> Vec<u8> {
        vec![3; BARS]
    }
}

fn music_with(dir: Option<String>) -> (Music, Shared) {
    let log: Shared = Rc::default();
    let (a, b) = (log.clone(), log.clone());
    let m = Music::with_backends(
        dir,
        7,
        Box::new(move || Box::new(FakeSession(a.clone()))),
        Box::new(move || {
            if b.borrow().fail_open {
                Err("no audio output".into())
            } else {
                Ok(Box::new(FakePlayer(b.clone())))
            }
        }),
    );
    (m, log)
}

fn folder(names: &[&str]) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    for n in names {
        std::fs::write(d.path().join(n), b"x").unwrap();
    }
    d
}

fn local(names: &[&str]) -> (Music, Shared, tempfile::TempDir) {
    let d = folder(names);
    let (mut m, log) = music_with(Some(d.path().to_string_lossy().into_owned()));
    m.toggle_source();
    (m, log, d)
}

#[test]
fn nothing_is_created_until_used() {
    let (m, log) = music_with(None);
    assert!(m.session.is_none() && m.player.is_none());
    assert!(log.borrow().session.is_empty());
    assert_eq!(m.snapshot().app_label, "nothing playing");
}

#[test]
fn session_snapshot_and_bottom_title() {
    let (mut m, log) = music_with(None);
    log.borrow_mut().info = SessionInfo {
        has_session: true,
        app_label: "spotify".into(),
        title: "Night Drive".into(),
        artist: "Kito".into(),
        position_ms: Some(84_000),
        duration_ms: Some(232_000),
        playing: true,
    };
    m.poll();
    let np = m.snapshot();
    assert_eq!(np.source, Source::Session);
    assert_eq!(np.app_label, "spotify");
    assert_eq!((np.title.as_str(), np.artist.as_str()), ("Night Drive", "Kito"));
    assert_eq!((np.position_ms, np.duration_ms, np.playing), (Some(84_000), Some(232_000), true));
    assert!(np.levels.is_empty());
    assert_eq!(m.bottom_title().as_deref(), Some("Night Drive"));
    log.borrow_mut().info.playing = false;
    m.poll();
    assert_eq!(m.bottom_title(), None);
}

#[test]
fn no_session_says_nothing_playing() {
    let (mut m, _log) = music_with(None);
    m.poll();
    let np = m.snapshot();
    assert_eq!((np.app_label.as_str(), np.title.as_str(), np.playing), ("nothing playing", "", false));
    assert_eq!(m.bottom_title(), None);
}

#[test]
fn session_controls_route_to_session_only() {
    let (mut m, log) = music_with(None);
    m.play_pause();
    m.next();
    m.prev();
    let l = log.borrow();
    let calls: Vec<_> = l.session.iter().copied().filter(|c| *c != "refresh").collect();
    assert_eq!(calls, ["toggle", "next", "prev"]);
    assert!(l.player.is_empty());
}

#[test]
fn toggle_source_flips_and_pauses_local_on_return() {
    let (mut m, log, _d) = local(&["a.mp3", "b.mp3"]);
    assert_eq!(m.source(), Source::Local);
    m.play_pause();
    assert!(!log.borrow().paused);
    m.toggle_source();
    assert_eq!(m.source(), Source::Session);
    assert!(log.borrow().paused, "local is paused when switching back");
    m.play_pause();
    assert!(log.borrow().session.contains(&"toggle"));
    assert_eq!(log.borrow().player, ["play a"], "local not touched by session controls");
}

#[test]
fn local_controls_route_to_player() {
    let (mut m, log, _d) = local(&["a.mp3", "b.mp3", "c.flac"]);
    m.play_pause();
    assert_eq!(log.borrow().player, ["play a"]);
    m.play_pause();
    assert!(log.borrow().paused);
    assert!(!m.snapshot().playing);
    m.play_pause();
    assert!(!log.borrow().paused);
    m.next();
    assert_eq!(m.current_title().as_deref(), Some("b"));
    log.borrow_mut().position_ms = 10_000;
    m.prev(); // played > 3 s: restart
    assert_eq!(m.current_title().as_deref(), Some("b"));
    log.borrow_mut().position_ms = 500;
    m.prev(); // early: go back
    assert_eq!(m.current_title().as_deref(), Some("a"));
    assert!(log.borrow().session.is_empty());
}

#[test]
fn local_snapshot_fields() {
    let (mut m, log, d) = local(&["Night Drive.mp3"]);
    let np = m.snapshot();
    assert_eq!((np.app_label.as_str(), np.title.as_str(), np.playing), ("local", "Night Drive", false));
    assert_eq!(np.position_ms, None);
    m.play_pause();
    log.borrow_mut().position_ms = 84_000;
    let np = m.snapshot();
    assert_eq!((np.position_ms, np.duration_ms, np.playing), (Some(84_000), Some(200_000), true));
    assert_eq!(np.levels, vec![3; BARS]);
    assert_eq!(np.folder.as_deref(), Some(d.path().to_string_lossy().as_ref()));
    assert_eq!(m.bottom_title().as_deref(), Some("Night Drive"));
}

#[test]
fn no_music_dir_and_empty_folder_messages() {
    let (mut m, log) = music_with(None);
    m.toggle_source();
    m.play_pause();
    let np = m.snapshot();
    assert_eq!(np.folder, None);
    assert_eq!(np.message.as_deref(), Some("set music_dir in config"));
    assert!(log.borrow().player.is_empty());

    let (m, _log, d) = local(&["notes.txt", "cover.jpg"]);
    let np = m.snapshot();
    assert!(np.message.unwrap().starts_with("no music files in"));
    assert!(np.folder.unwrap().contains(&*d.path().to_string_lossy()));
}

#[test]
fn missing_audio_device_is_a_message_not_a_panic() {
    let (mut m, log, _d) = local(&["a.mp3"]);
    log.borrow_mut().fail_open = true;
    m.play_pause();
    let np = m.snapshot();
    assert!(!np.playing);
    assert_eq!(np.message.as_deref(), Some("no audio output"));
}

#[test]
fn auto_advance_and_repeat_at_end_of_queue() {
    let (mut m, log, _d) = local(&["a.mp3", "b.mp3"]);
    m.play_pause();
    log.borrow_mut().finished = true;
    m.poll();
    assert_eq!(log.borrow().player, ["play a", "play b"]);
    log.borrow_mut().finished = true;
    m.poll(); // end of queue, repeat off: stops and rewinds
    assert!(!m.snapshot().playing);
    assert_eq!(m.current_title().as_deref(), Some("a"));
    assert_eq!(log.borrow().player.last().map(String::as_str), Some("stop"));

    m.toggle_repeat();
    m.play_pause();
    m.next();
    assert_eq!(m.current_title().as_deref(), Some("b"));
    m.next(); // wraps
    assert_eq!(m.current_title().as_deref(), Some("a"));
    assert!(m.snapshot().repeat);
}

#[test]
fn scan_filters_extensions_and_sorts() {
    let d = folder(&["b.MP3", "a.flac", "C.wav", "d.ogg", "e.txt", "f.jpg", "noext"]);
    std::fs::create_dir(d.path().join("sub.mp3")).unwrap();
    let names: Vec<_> = scan_folder(d.path())
        .unwrap()
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["a.flac", "b.MP3", "C.wav", "d.ogg"]);
    assert!(scan_folder(&d.path().join("missing")).is_err());
}

fn tracks(n: usize) -> Vec<PathBuf> {
    (0..n).map(|i| PathBuf::from(format!("{i:02}.mp3"))).collect()
}

fn drain(q: &mut Queue) -> Vec<String> {
    let mut out = vec![q.current().unwrap().to_string_lossy().into_owned()];
    while q.advance() {
        out.push(q.current().unwrap().to_string_lossy().into_owned());
    }
    out
}

#[test]
fn queue_sequential_and_seeded_shuffle() {
    let mut q = Queue::new(tracks(8), 42);
    let seq = drain(&mut q);
    assert_eq!(seq, tracks(8).iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>());

    q.rewind();
    q.set_shuffle(true);
    let a = drain(&mut q);
    assert_eq!(a[0], "00.mp3", "current track leads the shuffle");
    let mut sorted = a.clone();
    sorted.sort();
    assert_eq!(sorted, seq, "shuffle is a permutation");
    assert_ne!(a, seq);

    let mut q2 = Queue::new(tracks(8), 42);
    q2.set_shuffle(true);
    assert_eq!(drain(&mut q2), a, "same seed, same order");
    let mut q3 = Queue::new(tracks(8), 43);
    q3.set_shuffle(true);
    assert_ne!(drain(&mut q3), a, "different seed, different order");
}

#[test]
fn queue_repeat_and_shuffle_off_keeps_current() {
    let mut q = Queue::new(tracks(3), 1);
    q.set_shuffle(true);
    q.advance();
    let cur = q.current().unwrap().to_path_buf();
    q.set_shuffle(false);
    assert_eq!(q.current().unwrap(), cur);
    q.rewind();
    q.back();
    assert_eq!(q.current().unwrap(), Path::new("00.mp3"));
    q.repeat = true;
    q.back();
    assert_eq!(q.current().unwrap(), Path::new("02.mp3"));
    assert!(q.advance());
    assert_eq!(q.current().unwrap(), Path::new("00.mp3"));
}

#[test]
fn levels_quantise_from_synthetic_buffer() {
    assert!(quantise(&[], BARS).is_empty());
    assert_eq!(quantise(&[0.0; 2200], BARS), vec![0; BARS]);
    assert_eq!(quantise(&[1.0, -1.0].repeat(1100), BARS), vec![7; BARS]);
    assert_eq!(quantise(&[-2.0; 220], BARS), vec![7; BARS], "clamped");

    // Rising ramp: levels never decrease, start low, end at the top.
    let ramp: Vec<f32> = (0..2200).map(|i| i as f32 / 2199.0).collect();
    let l = quantise(&ramp, BARS);
    assert_eq!(l.len(), BARS);
    assert!(l.windows(2).all(|w| w[0] <= w[1]));
    assert!(l[0] <= 2 && l[BARS - 1] == 7);
    assert!(l.iter().all(|&v| v <= 7));

    // A single loud spike lights only its own bar.
    let mut buf = vec![0.0f32; 2200];
    buf[1100] = 1.0;
    let l = quantise(&buf, BARS);
    assert_eq!(l.iter().filter(|&&v| v > 0).count(), 1);
    assert_eq!(l[11], 7);
}

#[test]
fn level_ring_keeps_latest_samples_in_order() {
    let ring = LevelRing::new();
    assert_eq!(ring.levels(), vec![0; BARS]);
    for i in 0..5000 {
        ring.push(i as f32);
    }
    let snap = ring.snapshot();
    assert_eq!(snap.len(), 4800);
    assert_eq!((snap[0], snap[4799]), (200.0, 4999.0), "oldest first, wrapped");
    assert_eq!(ring.levels(), vec![7; BARS]);
}

#[test]
fn app_labels_are_short_and_lowercase() {
    assert_eq!(short_app_label("Spotify.exe"), "spotify");
    assert_eq!(short_app_label("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "spotify");
    assert_eq!(short_app_label("chrome.exe"), "chrome");
    assert_eq!(short_app_label("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"), "zunemusic");
    assert_eq!(short_app_label(""), "");
}
