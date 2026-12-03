//! Chess: you (white) against a bot. Rules come from `shakmaty`; the bot is in `bot.rs`, the
//! board and move list drawing in `view.rs`. The bot thinks on a `Thinker` polled from `tick`.
//!
//! Keys: arrows move the cursor, Enter/Space selects a piece and then a target square, Backspace
//! cancels, `q r b n` (or Left/Right + Enter) picks a promotion piece, Enter starts a new game
//! when the game is over. Castle by moving the king two squares.

mod bot;
#[cfg(test)]
mod tests;
mod view;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use shakmaty::fen::Fen;
use shakmaty::san::SanPlus;
use shakmaty::uci::UciMove;
use shakmaty::{CastlingMode, Chess, Color, EnPassantMode, File, Move, Position, Role, Square};

use crate::game::{Game, GameKey, Level, Meta, Outcome};
use crate::thinker::Thinker;

const MAX_PLIES: usize = 3000;

pub fn meta() -> Meta {
    Meta { id: "chess", name: "Chess", mode: "you vs bot", new, load }
}

fn new(level: Level, seed: u64) -> Box<dyn Game> {
    Box::new(ChessGame::fresh(level, seed))
}

fn load(v: &serde_json::Value) -> Option<Box<dyn Game>> {
    let mut g = ChessGame::from_save(v)?;
    g.start_thinking();
    Some(Box::new(g))
}

/// Where a move starts and ends on the board (a castle ends on the king's square).
pub(super) fn endpoints(m: &Move) -> (Square, Square) {
    match *m {
        Move::Castle { king, rook } => {
            let file = if rook.file() > king.file() { File::G } else { File::C };
            (king, Square::from_coords(file, king.rank()))
        }
        _ => (m.from().unwrap_or(m.to()), m.to()),
    }
}

#[derive(Clone, Copy)]
pub(super) struct Promo {
    pub from: Square,
    pub to: Square,
    pub idx: usize,
}

pub(super) const PROMOS: [Role; 4] = [Role::Queen, Role::Rook, Role::Bishop, Role::Knight];

pub(super) struct ChessGame {
    start_fen: String,
    pub pos: Chess,
    ucis: Vec<String>,
    pub sans: Vec<String>,
    hashes: Vec<u64>,
    pub last: Option<(Square, Square)>,
    /// Pieces you captured / pieces the bot captured.
    pub cap_you: Vec<Role>,
    pub cap_bot: Vec<Role>,
    level: Level,
    seed: u64,
    pub cursor: (u8, u8),
    pub sel: Option<Square>,
    pub promo: Option<Promo>,
    pub over: Option<(Outcome, &'static str)>,
    thinker: Option<Thinker<Option<Move>>>,
    /// Test hook: `(max depth, ms)` replacing the level's limits.
    #[cfg(test)]
    cap: Option<(i32, u64)>,
}

impl ChessGame {
    fn fresh(level: Level, seed: u64) -> ChessGame {
        Self::from_position(level, seed, Chess::default())
    }

    fn from_position(level: Level, seed: u64, pos: Chess) -> ChessGame {
        let mut g = ChessGame {
            start_fen: fen_of(&pos),
            hashes: vec![bot::hash(&pos)],
            pos,
            ucis: Vec::new(),
            sans: Vec::new(),
            last: None,
            cap_you: Vec::new(),
            cap_bot: Vec::new(),
            level,
            seed,
            cursor: (4, 1),
            sel: None,
            promo: None,
            over: None,
            thinker: None,
            #[cfg(test)]
            cap: None,
        };
        g.over = g.judge();
        g
    }

    fn from_save(v: &serde_json::Value) -> Option<ChessGame> {
        let level: Level = serde_json::from_value(v.get("level")?.clone()).ok()?;
        let seed = v.get("seed")?.as_u64()?;
        let start: Fen = v.get("start")?.as_str()?.parse().ok()?;
        let start: Chess = start.into_position(CastlingMode::Standard).ok()?;
        let list = v.get("moves")?.as_array()?;
        if list.len() > MAX_PLIES {
            return None;
        }
        let mut g = Self::from_position(level, seed, start);
        for item in list {
            if g.over.is_some() {
                return None;
            }
            let uci: UciMove = item.as_str()?.parse().ok()?;
            let m = uci.to_move(&g.pos).ok()?;
            g.apply(m);
        }
        if let Some(f) = v.get("fen") {
            if f.as_str()? != fen_of(&g.pos) {
                return None;
            }
        }
        Some(g)
    }

    /// Outcome of the current position, with the reason.
    fn judge(&self) -> Option<(Outcome, &'static str)> {
        match self.pos.outcome().known() {
            Some(k) => {
                return Some(match k.winner() {
                    Some(Color::White) => (Outcome::Won, "checkmate"),
                    Some(Color::Black) => (Outcome::Lost, "checkmate"),
                    None if self.pos.legal_moves().is_empty() => (Outcome::Draw, "stalemate"),
                    None => (Outcome::Draw, "insufficient material"),
                });
            }
            None => {}
        }
        let now = self.hashes.last()?;
        if self.hashes.iter().filter(|h| *h == now).count() >= 3 {
            return Some((Outcome::Draw, "threefold repetition"));
        }
        (self.pos.halfmoves() >= 100).then_some((Outcome::Draw, "fifty-move rule"))
    }

    /// Play a legal move for whoever is to move.
    fn apply(&mut self, m: Move) {
        let you = self.pos.turn() == Color::White;
        if let Some(r) = m.capture() {
            if you { &mut self.cap_you } else { &mut self.cap_bot }.push(r);
        }
        self.sans.push(SanPlus::from_move(self.pos.clone(), m).to_string());
        self.ucis.push(UciMove::from_standard(m).to_string());
        self.last = Some(endpoints(&m));
        self.pos.play_unchecked(m);
        self.hashes.push(bot::hash(&self.pos));
        self.sel = None;
        self.promo = None;
        self.over = self.judge();
    }

    fn bot_to_move(&self) -> bool {
        self.over.is_none() && self.pos.turn() == Color::Black
    }

    fn start_thinking(&mut self) {
        if !self.bot_to_move() || self.thinker.is_some() {
            return;
        }
        #[allow(unused_mut)]
        let mut lim = bot::limits(self.level);
        #[cfg(test)]
        if let Some((d, ms)) = self.cap {
            lim.max_depth = d;
            lim.ms = ms;
        }
        let pos = self.pos.clone();
        let hashes = self.hashes.clone();
        let seed = self.seed ^ (self.ucis.len() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.thinker =
            Some(Thinker::spawn(move |cancel| bot::best_move(&pos, &hashes, lim, seed, cancel)));
    }

    fn restart(&mut self) {
        let seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        *self = Self::fresh(self.level, seed);
    }

    /// Legal moves that start on `from` (castles count as the king's two-square move).
    pub fn moves_from(&self, from: Square) -> Vec<Move> {
        self.pos.legal_moves().into_iter().filter(|m| endpoints(m).0 == from).collect()
    }

    fn cursor_square(&self) -> Square {
        Square::from_coords(File::new(self.cursor.0 as u32), shakmaty::Rank::new(self.cursor.1 as u32))
    }

    fn choose(&mut self) -> bool {
        let at = self.cursor_square();
        let mine = |g: &ChessGame, sq| g.pos.board().color_at(sq) == Some(Color::White);
        let Some(from) = self.sel else {
            if mine(self, at) && !self.moves_from(at).is_empty() {
                self.sel = Some(at);
                return true;
            }
            return false;
        };
        if at == from {
            self.sel = None;
            return true;
        }
        let hits: Vec<Move> =
            self.moves_from(from).into_iter().filter(|m| endpoints(m).1 == at).collect();
        match hits.len() {
            0 if mine(self, at) && !self.moves_from(at).is_empty() => {
                self.sel = Some(at);
                true
            }
            0 => false,
            1 => {
                self.apply(hits[0]);
                self.start_thinking();
                true
            }
            _ => {
                self.promo = Some(Promo { from, to: at, idx: 0 });
                true
            }
        }
    }

    fn promote(&mut self, role: Role) -> bool {
        let Some(p) = self.promo else { return false };
        let found = self
            .moves_from(p.from)
            .into_iter()
            .find(|m| endpoints(m).1 == p.to && m.promotion() == Some(role));
        let Some(m) = found else { return false };
        self.apply(m);
        self.start_thinking();
        true
    }

    fn promo_key(&mut self, k: GameKey) -> bool {
        let Some(mut p) = self.promo else { return false };
        match k {
            GameKey::Left => p.idx = (p.idx + 3) % 4,
            GameKey::Right | GameKey::Tab => p.idx = (p.idx + 1) % 4,
            GameKey::Enter | GameKey::Space => return self.promote(PROMOS[p.idx]),
            GameKey::Char(c) => match "qrbn".find(c) {
                Some(i) => return self.promote(PROMOS[i]),
                None => return false,
            },
            GameKey::Backspace => {
                self.promo = None;
                return true;
            }
            _ => return false,
        }
        self.promo = Some(p);
        true
    }

    fn material(&self) -> i32 {
        let sum = |v: &[Role]| v.iter().map(|r| bot::value(*r)).sum::<i32>();
        sum(&self.cap_you) - sum(&self.cap_bot)
    }
}

fn fen_of(pos: &Chess) -> String {
    Fen::from_position(pos, EnPassantMode::Legal).to_string()
}

impl Game for ChessGame {
    fn key(&mut self, k: GameKey) -> bool {
        if self.over.is_some() {
            if matches!(k, GameKey::Enter | GameKey::Space) {
                self.restart();
                return true;
            }
            return false;
        }
        if self.promo.is_some() {
            return self.promo_key(k);
        }
        let (cx, cy) = self.cursor;
        let next = match k {
            GameKey::Left => (cx.saturating_sub(1), cy),
            GameKey::Right => ((cx + 1).min(7), cy),
            GameKey::Up => (cx, (cy + 1).min(7)),
            GameKey::Down => (cx, cy.saturating_sub(1)),
            GameKey::Enter | GameKey::Space if !self.bot_to_move() => return self.choose(),
            GameKey::Backspace if self.sel.is_some() => {
                self.sel = None;
                return true;
            }
            _ => return false,
        };
        let moved = next != self.cursor;
        self.cursor = next;
        moved
    }

    fn tick(&mut self, _dt_ms: u32) -> bool {
        if !self.bot_to_move() {
            return false;
        }
        let Some(t) = self.thinker.as_mut() else {
            self.start_thinking();
            return false;
        };
        let Some(result) = t.try_take() else { return false };
        self.thinker = None;
        match result {
            Some(m) if self.pos.is_legal(m) => {
                self.apply(m);
                true
            }
            _ => false,
        }
    }

    fn draw(&self, buf: &mut Buffer, area: Rect) {
        view::draw(self, buf, area);
    }

    fn status(&self) -> String {
        match self.over {
            Some((Outcome::Won, _)) => "won".to_string(),
            Some((Outcome::Lost, _)) => "lost".to_string(),
            Some(_) => "draw".to_string(),
            None if self.ucis.is_empty() => "–".to_string(),
            None => format!("◐ move {}", self.pos.fullmoves()),
        }
    }

    fn hints(&self) -> Vec<(&'static str, &'static str)> {
        if self.over.is_some() {
            vec![("enter", "new game")]
        } else if self.promo.is_some() {
            vec![("q r b n", "promote to"), ("←→ enter", "choose"), ("bksp", "cancel")]
        } else {
            vec![("↑↓←→", "cursor"), ("enter", "select / move"), ("bksp", "deselect")]
        }
    }

    fn save(&self) -> serde_json::Value {
        serde_json::json!({
            "start": self.start_fen,
            "fen": fen_of(&self.pos),
            "moves": self.ucis,
            "level": self.level,
            "seed": self.seed,
        })
    }

    fn level(&self) -> Level {
        self.level
    }

    /// Applies from the bot's next move.
    fn set_level(&mut self, l: Level) {
        self.level = l;
    }

    fn outcome(&self) -> Option<Outcome> {
        self.over.map(|(o, _)| o)
    }

    fn realtime(&self) -> bool {
        false
    }

    fn moves(&self) -> u32 {
        self.ucis.len() as u32
    }

    fn facts(&self) -> Vec<(String, String)> {
        let glyphs = |v: &[Role]| -> String {
            let mut v = v.to_vec();
            v.sort_by_key(|r| std::cmp::Reverse(*r as u8));
            let s: String = v.iter().map(|r| view::glyph(Color::Black, *r)).collect();
            if s.is_empty() { "–".to_string() } else { s }
        };
        let mat = self.material();
        let diff = match mat {
            0 => "even".to_string(),
            n if n > 0 => format!("you +{}", n / 100),
            n => format!("bot +{}", -n / 100),
        };
        let mut facts = vec![
            ("move".to_string(), self.pos.fullmoves().to_string()),
            ("material".to_string(), diff),
            ("you took".to_string(), glyphs(&self.cap_you)),
            ("bot took".to_string(), glyphs(&self.cap_bot)),
        ];
        if self.over.is_none() && self.pos.is_check() {
            facts.push(("check".to_string(), if self.bot_to_move() { "bot" } else { "you" }.to_string()));
        }
        facts
    }
}
