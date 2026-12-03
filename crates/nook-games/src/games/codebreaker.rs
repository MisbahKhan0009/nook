//! Codebreaker (placeholder). The game agent replaces this file (or turns it into
//! `codebreaker/mod.rs` plus submodules). Keep `pub fn meta() -> Meta`.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::draw;
use crate::game::{Game, GameKey, Level, Meta, Outcome};
use crate::pal;

pub fn meta() -> Meta {
    Meta { id: "codebreaker", name: "Codebreaker", mode: "you guess or bot guesses", new, load }
}

fn new(level: Level, _seed: u64) -> Box<dyn Game> {
    Box::new(Placeholder { level })
}

fn load(v: &serde_json::Value) -> Option<Box<dyn Game>> {
    let level = serde_json::from_value(v.get("level")?.clone()).ok()?;
    Some(Box::new(Placeholder { level }))
}

struct Placeholder {
    level: Level,
}

impl Game for Placeholder {
    fn key(&mut self, _k: GameKey) -> bool {
        false
    }

    fn tick(&mut self, _dt_ms: u32) -> bool {
        false
    }

    fn draw(&self, buf: &mut Buffer, area: Rect) {
        if area.is_empty() {
            return;
        }
        let msg = "Codebreaker · not built yet";
        draw::put_centered(buf, area, area.y + area.height / 2, msg, Style::new().fg(pal::MUTED));
    }

    fn status(&self) -> String {
        "–".to_string()
    }

    fn hints(&self) -> Vec<(&'static str, &'static str)> {
        Vec::new()
    }

    fn save(&self) -> serde_json::Value {
        serde_json::json!({ "level": self.level })
    }

    fn level(&self) -> Level {
        self.level
    }

    fn set_level(&mut self, l: Level) {
        self.level = l;
    }

    fn outcome(&self) -> Option<Outcome> {
        None
    }

    fn realtime(&self) -> bool {
        false
    }

    fn moves(&self) -> u32 {
        0
    }

    fn facts(&self) -> Vec<(String, String)> {
        Vec::new()
    }
}
