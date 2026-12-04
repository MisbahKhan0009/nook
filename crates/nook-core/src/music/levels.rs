//! Visualizer taps: a `Source` wrapper that records the last ~50 ms of decoded samples into a
//! lock-free ring, and the pure quantiser that turns a sample buffer into bar levels.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::time::Duration;

use rodio::source::SeekError;
use rodio::{ChannelCount, Sample, SampleRate, Source};

/// Number of visualizer bars (matches the design's 22-character strip).
pub const BARS: usize = 22;
/// Highest bar level (levels are 0..=MAX_LEVEL).
pub const MAX_LEVEL: u8 = 7;
/// Ring size: 50 ms of 48 kHz stereo.
const RING: usize = 4800;

/// Single-writer (audio thread), single-reader (UI thread) ring of the latest samples.
pub struct LevelRing {
    slots: Vec<AtomicU32>,
    head: AtomicUsize,
}

impl LevelRing {
    pub fn new() -> Self {
        Self {
            slots: (0..RING).map(|_| AtomicU32::new(0)).collect(),
            head: AtomicUsize::new(0),
        }
    }

    pub fn push(&self, sample: f32) {
        let i = self.head.load(Ordering::Relaxed);
        self.slots[i % RING].store(sample.to_bits(), Ordering::Relaxed);
        self.head.store(i.wrapping_add(1), Ordering::Release);
    }

    /// The last `RING` samples, oldest first.
    pub fn snapshot(&self) -> Vec<f32> {
        let head = self.head.load(Ordering::Acquire);
        (0..RING)
            .map(|k| f32::from_bits(self.slots[head.wrapping_add(k) % RING].load(Ordering::Relaxed)))
            .collect()
    }

    /// Bar levels for the current window.
    pub fn levels(&self) -> Vec<u8> {
        quantise(&self.snapshot(), BARS)
    }
}

impl Default for LevelRing {
    fn default() -> Self {
        Self::new()
    }
}

/// Split `samples` into `bars` equal slices, take each slice's peak and map it to 0..=7.
/// A square root curve keeps quiet passages visible. Empty input gives an empty vec.
pub fn quantise(samples: &[f32], bars: usize) -> Vec<u8> {
    if samples.is_empty() || bars == 0 {
        return Vec::new();
    }
    (0..bars)
        .map(|b| {
            let lo = b * samples.len() / bars;
            let hi = ((b + 1) * samples.len() / bars).max(lo + 1).min(samples.len());
            let peak = samples[lo..hi].iter().fold(0f32, |m, s| m.max(s.abs())).min(1.0);
            (peak.sqrt() * f32::from(MAX_LEVEL)).round() as u8
        })
        .collect()
}

/// Pass-through source that mirrors every sample into a [`LevelRing`].
pub struct Tap<S> {
    inner: S,
    ring: Arc<LevelRing>,
}

impl<S> Tap<S> {
    pub fn new(inner: S, ring: Arc<LevelRing>) -> Self {
        Self { inner, ring }
    }
}

impl<S: Source> Iterator for Tap<S> {
    type Item = Sample;

    fn next(&mut self) -> Option<Sample> {
        let s = self.inner.next()?;
        self.ring.push(s as f32);
        Some(s)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl<S: Source> Source for Tap<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }
    fn channels(&self) -> ChannelCount {
        self.inner.channels()
    }
    fn sample_rate(&self) -> SampleRate {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        self.inner.try_seek(pos)
    }
}
