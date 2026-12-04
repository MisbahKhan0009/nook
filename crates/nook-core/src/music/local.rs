//! Source B playback: rodio over the default output device.

use std::fs::File;
use std::path::Path;
use std::sync::Arc;

use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Source};

use super::levels::{LevelRing, Tap};

/// The local-file side of the controller. One track at a time.
pub trait Player {
    fn play_file(&mut self, path: &Path) -> Result<(), String>;
    fn pause(&mut self);
    fn resume(&mut self);
    fn stop(&mut self);
    fn is_paused(&self) -> bool;
    /// True once the current track has played to its end (or nothing is loaded).
    fn is_finished(&self) -> bool;
    fn position_ms(&self) -> u64;
    fn duration_ms(&self) -> Option<u64>;
    /// 0..=7 bars for the last ~50 ms, empty when not available.
    fn levels(&self) -> Vec<u8>;
}

pub struct RodioPlayer {
    sink: MixerDeviceSink,
    player: Option<rodio::Player>,
    ring: Arc<LevelRing>,
    duration_ms: Option<u64>,
}

impl RodioPlayer {
    /// Opens the default output device. Errors (no device) come back as text, never a panic.
    pub fn open() -> Result<Self, String> {
        let mut sink = DeviceSinkBuilder::open_default_sink().map_err(|e| format!("no audio output: {e}"))?;
        sink.log_on_drop(false); // would print into the TUI otherwise
        Ok(Self { sink, player: None, ring: Arc::new(LevelRing::new()), duration_ms: None })
    }
}

impl Player for RodioPlayer {
    fn play_file(&mut self, path: &Path) -> Result<(), String> {
        let file = File::open(path).map_err(|e| e.to_string())?;
        let dec = Decoder::try_from(file).map_err(|e| e.to_string())?;
        self.duration_ms = dec.total_duration().map(|d| d.as_millis() as u64);
        self.ring = Arc::new(LevelRing::new());
        let player = rodio::Player::connect_new(self.sink.mixer());
        player.append(Tap::new(dec, self.ring.clone()));
        self.player = Some(player); // dropping the previous one stops it
        Ok(())
    }
    fn pause(&mut self) {
        if let Some(p) = &self.player {
            p.pause();
        }
    }
    fn resume(&mut self) {
        if let Some(p) = &self.player {
            p.play();
        }
    }
    fn stop(&mut self) {
        self.player = None;
    }
    fn is_paused(&self) -> bool {
        self.player.as_ref().is_some_and(|p| p.is_paused())
    }
    fn is_finished(&self) -> bool {
        self.player.as_ref().is_none_or(|p| p.empty())
    }
    fn position_ms(&self) -> u64 {
        self.player.as_ref().map_or(0, |p| p.get_pos().as_millis() as u64)
    }
    fn duration_ms(&self) -> Option<u64> {
        self.duration_ms
    }
    fn levels(&self) -> Vec<u8> {
        if self.player.is_some() && !self.is_paused() { self.ring.levels() } else { Vec::new() }
    }
}
