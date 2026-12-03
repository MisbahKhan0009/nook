//! Weighted A* push solver. Test-only: it proves levels are solvable. It prunes pushes onto
//! dead squares (cells no box can leave towards a goal) and guides the search with the sum of
//! per-box push distances.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashSet, VecDeque};

use super::rules::{Board, DIRS, reach, solved};

/// Push distance from each cell to the nearest goal, ignoring other boxes (`MAX` = dead).
fn goal_dist(b: &Board) -> Vec<usize> {
    let mut dist = vec![usize::MAX; b.w * b.h];
    let mut queue = VecDeque::new();
    for (i, &g) in b.goal.iter().enumerate() {
        if g {
            dist[i] = 0;
            queue.push_back(i);
        }
    }
    while let Some(x) = queue.pop_front() {
        for d in 0..DIRS.len() {
            // A box came from `y` to `x` by a push in direction `d`; the player stood at `y - d`.
            let (Some(y), Some(p)) = (
                b.next(x, d ^ 1),
                b.next(x, d ^ 1).and_then(|y| b.next(y, d ^ 1)),
            ) else {
                continue;
            };
            if !b.wall[y] && !b.wall[p] && dist[y] == usize::MAX {
                dist[y] = dist[x] + 1;
                queue.push_back(y);
            }
        }
    }
    dist
}

/// Number of pushes of a found solution (not necessarily the fewest), or `None` if no solution
/// was found within `cap` expanded states.
pub fn solve(b: &Board, cap: usize) -> Option<usize> {
    let dist = goal_dist(b);
    let h = |boxes: &[usize]| {
        boxes
            .iter()
            .map(|&c| dist[c])
            .fold(0usize, |a, d| a.saturating_add(d))
    };
    let mut seen: HashSet<(Vec<usize>, usize)> = HashSet::new();
    let mut heap = BinaryHeap::new();
    let mut nodes: Vec<(Vec<usize>, usize, usize)> = Vec::new();
    let mut start = b.boxes.clone();
    start.sort_unstable();
    if h(&start) >= usize::MAX / 2 {
        return None;
    }
    heap.push(Reverse((2 * h(&start), 0usize)));
    nodes.push((start, b.player, 0));
    while let Some(Reverse((_, id))) = heap.pop() {
        let (boxes, player, depth) = nodes[id].clone();
        if solved(b, &boxes) {
            return Some(depth);
        }
        let region = reach(b, &boxes, player);
        let norm = region.iter().position(|&r| r).unwrap_or(0);
        if !seen.insert((boxes.clone(), norm)) {
            continue;
        }
        if seen.len() > cap {
            return None;
        }
        for (k, &bx) in boxes.iter().enumerate() {
            for d in 0..DIRS.len() {
                let (Some(from), Some(to)) = (b.next(bx, d ^ 1), b.next(bx, d)) else {
                    continue;
                };
                if !region[from] || b.wall[to] || boxes.contains(&to) || dist[to] == usize::MAX {
                    continue;
                }
                let mut nb = boxes.clone();
                nb[k] = to;
                nb.sort_unstable();
                nodes.push((nb.clone(), bx, depth + 1));
                heap.push(Reverse((depth + 1 + 2 * h(&nb), nodes.len() - 1)));
            }
        }
    }
    None
}
