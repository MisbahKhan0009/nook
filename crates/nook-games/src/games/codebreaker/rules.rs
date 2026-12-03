//! Code rules: scoring a guess and Knuth's minimax guesser.

pub const PEGS: usize = 4;
pub const MAX_GUESSES: usize = 10;
pub type Code = [u8; PEGS];
/// (right colour in the right place, right colour in the wrong place)
pub type Feedback = (u8, u8);

/// Score `guess` against `secret`. Handles repeated colours: every secret peg is matched at
/// most once, exact matches first.
pub fn score(secret: &Code, guess: &Code) -> Feedback {
    let mut exact = 0u8;
    let (mut hs, mut hg) = ([0u8; 8], [0u8; 8]);
    for i in 0..PEGS {
        if secret[i] == guess[i] {
            exact += 1;
        }
        hs[(secret[i] & 7) as usize] += 1;
        hg[(guess[i] & 7) as usize] += 1;
    }
    let common: u8 = (0..8).map(|c| hs[c].min(hg[c])).sum();
    (exact, common - exact)
}

/// Every code over `colours` colours, in lexicographic order. Without `dups` all pegs differ.
pub fn all_codes(colours: u8, dups: bool) -> Vec<Code> {
    let mut out = Vec::new();
    let n = colours as u32;
    for v in 0..n.pow(PEGS as u32) {
        let mut code = [0u8; PEGS];
        let mut rest = v;
        for p in (0..PEGS).rev() {
            code[p] = (rest % n) as u8;
            rest /= n;
        }
        if dups || (0..PEGS).all(|i| !code[..i].contains(&code[i])) {
            out.push(code);
        }
    }
    out
}

fn bucket(f: Feedback) -> usize {
    f.0 as usize * 5 + f.1 as usize
}

/// Knuth's minimax guess: the code (from `all`) whose worst-case answer leaves the fewest
/// candidates; ties prefer a code that could still be the secret, then the lowest code. The
/// very first guess (all candidates alive) is the classic 1122.
pub fn knuth_guess(cands: &[Code], all: &[Code]) -> Code {
    if cands.len() <= 2 {
        return cands.first().copied().unwrap_or([0; PEGS]);
    }
    if cands.len() == all.len() && all.len() == 1296 {
        return [0, 0, 1, 1];
    }
    let mut best: Option<(usize, bool, Code)> = None;
    for &g in all {
        let mut parts = [0u16; 25];
        let mut worst = 0usize;
        for c in cands {
            let b = bucket(score(c, &g));
            parts[b] += 1;
            worst = worst.max(parts[b] as usize);
            if best.is_some_and(|(bw, _, _)| worst > bw) {
                break; // cannot beat the best so far
            }
        }
        let alive = cands.binary_search(&g).is_ok();
        let better = match best {
            None => true,
            Some((bw, balive, _)) => worst < bw || (worst == bw && alive && !balive),
        };
        if better {
            best = Some((worst, alive, g));
        }
    }
    best.map_or([0; PEGS], |b| b.2)
}

/// Keep only codes that would have produced the same feedback for `guess`.
pub fn narrow(cands: &mut Vec<Code>, guess: &Code, fb: Feedback) {
    cands.retain(|c| score(c, guess) == fb);
}
