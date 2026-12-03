//! Puzzle sources: a bundled set of small original pictures (drawn for nook) and a random
//! generator. Every puzzle handed out has exactly one solution, checked by the solver.

use super::solver::{self, Solutions};
use crate::game::Level;
use crate::rng::Rng;

/// (name, picture) with `#` filled and `.` empty. All of these are original to nook.
pub const BUNDLED: &[(&str, &[&str])] = &[
    ("heart", &[".#.#.", "#####", "#####", ".###.", "..#.."]),
    ("arrow", &["..#..", ".###.", "#####", "..#..", "..#.."]),
    ("house", &["..#..", ".###.", "#####", "#.#.#", "#####"]),
    ("smile", &[".#.#.", ".....", "#...#", ".###.", "....."]),
    ("cup", &["#####", "#...#", "#...#", ".###.", "..#.."]),
    ("key", &[".###.", "#...#", ".###.", "..#..", "..##."]),
    ("tree", &["..#..", ".###.", "..#..", ".###.", "#####"]),
    ("cat", &["#...#", "##.##", "#####", "#.#.#", ".###."]),
    (
        "pine",
        &[
            "....##....",
            "...####...",
            "..######..",
            ".########.",
            "...####...",
            "..######..",
            ".########.",
            "##########",
            "....##....",
            "....##....",
        ],
    ),
    (
        "sail",
        &[
            "......#...",
            ".....##...",
            "....###...",
            "...####...",
            "..#####...",
            ".######...",
            "..........",
            "#########.",
            ".#######..",
            "..#####...",
        ],
    ),
    (
        "cat face",
        &[
            "#........#",
            "##......##",
            "###....###",
            "#.######.#",
            "#.#.##.#.#",
            "#.######.#",
            "##..##..##",
            ".##.##.##.",
            "..######..",
            "...####...",
        ],
    ),
    (
        "lamp",
        &[
            "....##....",
            "...####...",
            "...#..#...",
            "...####...",
            "...#..#...",
            "..######..",
            "..#....#..",
            "..#.##.#..",
            "..#.##.#..",
            ".########.",
        ],
    ),
    (
        "big heart",
        &[
            "...####...####.",
            "..######.######",
            ".##############",
            ".##############",
            ".##############",
            "..############.",
            "...##########..",
            "....########...",
            ".....######....",
            "......####.....",
            ".......##......",
            "...............",
            "...............",
            "...............",
            "...............",
        ],
    ),
    (
        "castle",
        &[
            "##.##.##.##.##.",
            "##.##.##.##.##.",
            "###############",
            ".#############.",
            ".#...#####...#.",
            ".#...#####...#.",
            ".#...#####...#.",
            ".#...##.##...#.",
            ".#...##.##...#.",
            ".#############.",
            ".#############.",
            ".#...#####...#.",
            ".#...#####...#.",
            ".#...#####...#.",
            "###############",
        ],
    ),
    (
        "ship",
        &[
            ".......#.......",
            "......##.......",
            ".....###...#...",
            "....####..##...",
            "...#####.###...",
            "..######.####..",
            ".#######.###...",
            "#########......",
            ".......#.......",
            "###############",
            ".#############.",
            "..###########..",
            "...##.#.#.##...",
            "...............",
            "..............#",
        ],
    ),
];

/// A puzzle: its size, its hidden picture and a name for the header.
#[derive(Clone, Debug)]
pub struct Puzzle {
    pub w: usize,
    pub h: usize,
    pub sol: Vec<bool>,
    pub name: String,
}

pub fn from_art(name: &str, rows: &[&str]) -> Puzzle {
    let h = rows.len();
    let w = rows.first().map_or(0, |r| r.len());
    let sol = rows
        .iter()
        .flat_map(|r| r.chars().map(|c| c == '#'))
        .collect();
    Puzzle {
        w,
        h,
        sol,
        name: name.to_string(),
    }
}

/// (size, fill density) for a level.
pub fn spec(level: Level) -> (usize, f64) {
    match level {
        Level::Easy => (5, 0.6),
        Level::Normal => (10, 0.6),
        Level::Hard => (15, 0.58),
    }
}

/// Search budget when judging a puzzle; generated pictures that need more are thrown away.
const BUDGET: usize = 300;

#[cfg(test)]
pub fn is_unique(p: &Puzzle) -> bool {
    let c = solver::clues(&p.sol, p.w, p.h);
    matches!(solver::solve(&c, p.w, p.h, BUDGET * 4), Solutions::One(_))
}

/// A random picture with the given fill density and a single solution, trying `tries` times.
pub fn generate(rng: &mut Rng, size: usize, density: f64, tries: usize) -> Option<Puzzle> {
    for _ in 0..tries {
        let sol: Vec<bool> = (0..size * size).map(|_| rng.chance(density)).collect();
        let c = solver::clues(&sol, size, size);
        // No blank lines: they make the puzzle dull and give the picture away.
        if c.rows.iter().chain(&c.cols).any(|l| l.is_empty()) {
            continue;
        }
        if let Solutions::One(_) = solver::solve(&c, size, size, BUDGET) {
            return Some(Puzzle {
                w: size,
                h: size,
                sol,
                name: "random".to_string(),
            });
        }
    }
    None
}

/// A puzzle for `level`: about one in three is a bundled picture of the right size, the rest
/// are generated (falling back to a bundled picture if generation keeps failing).
pub fn pick(level: Level, rng: &mut Rng) -> Puzzle {
    let (size, density) = spec(level);
    let bundled: Vec<&(&str, &[&str])> = BUNDLED.iter().filter(|b| b.1.len() == size).collect();
    let choose = |rng: &mut Rng| {
        let (name, art) = bundled[rng.range(0, bundled.len() as i64) as usize];
        from_art(name, art)
    };
    if rng.chance(0.34) {
        return choose(rng);
    }
    generate(rng, size, density, 400).unwrap_or_else(|| choose(rng))
}
