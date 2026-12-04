//! Local folder scan and the play queue (order, shuffle, repeat).

use std::path::{Path, PathBuf};

const EXTENSIONS: [&str; 5] = ["mp3", "flac", "wav", "ogg", "oga"];

/// Audio files directly inside `dir` (not recursive), sorted by file name, case-insensitive.
pub fn scan_folder(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file() && is_audio(p))
        .collect();
    files.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    Ok(files)
}

fn is_audio(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Track title from the file name (no extension).
pub fn title_of(p: &Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Tracks plus a play order. `pos` indexes `order`.
pub struct Queue {
    tracks: Vec<PathBuf>,
    order: Vec<usize>,
    pos: usize,
    shuffle: bool,
    pub repeat: bool,
    seed: u64,
}

impl Queue {
    pub fn new(tracks: Vec<PathBuf>, seed: u64) -> Self {
        let order = (0..tracks.len()).collect();
        Self { tracks, order, pos: 0, shuffle: false, repeat: false, seed }
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }

    #[allow(dead_code)] // used by tests
    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn current(&self) -> Option<&Path> {
        self.order.get(self.pos).map(|&i| self.tracks[i].as_path())
    }

    /// Turn shuffle on or off. The current track stays current and leads the new order.
    pub fn set_shuffle(&mut self, on: bool) {
        if self.shuffle == on || self.tracks.is_empty() {
            self.shuffle = on;
            return;
        }
        let cur = self.order[self.pos];
        self.shuffle = on;
        if on {
            let mut rest: Vec<usize> = (0..self.tracks.len()).filter(|&i| i != cur).collect();
            self.seed = xorshift(self.seed);
            let mut s = self.seed;
            for i in (1..rest.len()).rev() {
                s = xorshift(s);
                rest.swap(i, (s % (i as u64 + 1)) as usize);
            }
            self.order = std::iter::once(cur).chain(rest).collect();
            self.pos = 0;
        } else {
            self.order = (0..self.tracks.len()).collect();
            self.pos = cur;
        }
    }

    /// Move to the next track. At the end: wraps when `repeat`, else returns false and stays.
    pub fn advance(&mut self) -> bool {
        if self.order.is_empty() {
            return false;
        }
        if self.pos + 1 < self.order.len() {
            self.pos += 1;
            true
        } else if self.repeat {
            self.pos = 0;
            true
        } else {
            false
        }
    }

    /// Move to the previous track (wraps when `repeat`; otherwise stays on the first).
    pub fn back(&mut self) {
        if self.pos > 0 {
            self.pos -= 1;
        } else if self.repeat && !self.order.is_empty() {
            self.pos = self.order.len() - 1;
        }
    }

    /// Back to the first track in the order.
    pub fn rewind(&mut self) {
        self.pos = 0;
    }
}

fn xorshift(mut x: u64) -> u64 {
    x ^= x.rotate_left(7) | 1;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    x
}
