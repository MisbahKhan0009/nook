//! The registry: all 22 games in the order of PLAN section 8.6.

use crate::game::Meta;

pub mod asteroids;
pub mod blocks;
pub mod chess;
pub mod checkers;
pub mod codebreaker;
pub mod connect4;
pub mod cycles;
pub mod g2048;
pub mod gomoku;
pub mod go;
pub mod ladders;
pub mod ludo;
pub mod mancala;
pub mod nonograms;
pub mod reversi;
pub mod seabattle;
pub mod shooter;
pub mod snake;
pub mod sokoban;
pub mod territory;
pub mod tycoon;
pub mod typing;

/// All games, in list order.
pub fn registry() -> Vec<Meta> {
    vec![
        territory::meta(),
        blocks::meta(),
        snake::meta(),
        g2048::meta(),
        shooter::meta(),
        asteroids::meta(),
        sokoban::meta(),
        typing::meta(),
        cycles::meta(),
        ludo::meta(),
        tycoon::meta(),
        chess::meta(),
        checkers::meta(),
        connect4::meta(),
        reversi::meta(),
        ladders::meta(),
        seabattle::meta(),
        gomoku::meta(),
        mancala::meta(),
        go::meta(),
        codebreaker::meta(),
        nonograms::meta(),
    ]
}

/// Look a game up by id.
pub fn find(id: &str) -> Option<Meta> {
    registry().into_iter().find(|m| m.id == id)
}
