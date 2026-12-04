//! Time tracking (PLAN 8.7): spans of active time per project, stored as JSON lines.

#![allow(dead_code)]

pub mod csv;
pub mod stats;
pub mod store;
pub mod tracker;

use serde::{Deserialize, Serialize};

/// Who was active in a span: Claude (hook events) or only the user (key presses).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Claude,
    You,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Claude => "claude",
            Kind::You => "you",
        }
    }
}

/// A stretch of active time. `start` and `end` are unix seconds, UTC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    pub project: String,
    pub path: String,
    pub start: i64,
    pub end: i64,
    pub kind: Kind,
}

impl Span {
    pub fn secs(&self) -> i64 {
        (self.end - self.start).max(0)
    }
}
