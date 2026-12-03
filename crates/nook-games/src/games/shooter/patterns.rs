//! Enemy formations. Positions are local to the formation: x is relative to the field centre,
//! y is rows below the formation's top.

/// One slot in a formation: (x, y, kind). Kind 0 is a grunt, 1 takes two hits, 2 takes three.
pub type Slot = (f64, f64, u8);

/// The formation for `wave` (1-based). Four shapes cycle; later waves add tougher rows.
pub fn formation(wave: u32) -> Vec<Slot> {
    let tough = (wave.saturating_sub(1) / 4).min(2) as u8;
    let mut v = Vec::new();
    match (wave.max(1) - 1) % 4 {
        0 => {
            // block: rows of 8, one more row every four waves
            let rows = 3 + (wave / 4).min(2);
            for r in 0..rows {
                for c in 0..8 {
                    let kind = if r == 0 { tough } else if r == 1 { tough.min(1) } else { 0 };
                    v.push((c as f64 * 5.0 - 17.5, r as f64 * 2.0, kind));
                }
            }
        }
        1 => {
            // V pointing down, wings two deep
            for i in -5i32..=5 {
                let y = (5 - i.abs()) as f64 * 1.5;
                v.push((i as f64 * 4.0, y, tough));
                if i.abs() < 5 {
                    v.push((i as f64 * 4.0, y + 2.0, 0));
                }
            }
        }
        2 => {
            // diamond
            for r in -3i32..=3 {
                let n = 4 - r.abs();
                for c in 0..n {
                    let x = (c as f64 - (n - 1) as f64 / 2.0) * 5.0;
                    let kind = if r == 0 { tough.max(1) } else { 0 };
                    v.push((x, (r + 3) as f64 * 2.0, kind));
                }
            }
        }
        _ => {
            // two staggered lines
            for c in 0..10 {
                v.push((c as f64 * 4.0 - 18.0, 0.0, tough));
                v.push((c as f64 * 4.0 - 16.0, 2.0, if c % 3 == 0 { 1 } else { 0 }));
            }
        }
    }
    v
}

/// Hit points of a kind.
pub fn hp(kind: u8) -> u8 {
    kind.min(2) + 1
}

/// Points for destroying a kind.
pub fn points(kind: u8) -> u64 {
    [10, 20, 40][kind.min(2) as usize]
}
