//! Original practice sentences for the typing race (written for nook, no quoted passages).

use crate::game::Level;
use crate::rng::Rng;

pub(super) const SENTENCES: [&str; 32] = [
    "The terminal glowed softly while the build ran in the background.",
    "A good commit message says why, not only what.",
    "She kept her notes in a plain text file and never lost a thing.",
    "Small tools that do one job well are easy to trust.",
    "The cat watched the cursor blink as if it might run away.",
    "Rain tapped the window while the tests finally turned green.",
    "He renamed the variable three times before it made sense.",
    "Every folder on the desk held a different unfinished idea.",
    "The fastest way to learn a codebase is to fix one small bug.",
    "A quiet morning and a fresh branch make a fine start.",
    "They shipped the feature on Friday and slept well for once.",
    "Slow is smooth, and smooth is fast when the keys cooperate.",
    "The old laptop hummed, but it still compiled everything on time.",
    "Write the test first, then let the failure show you the way.",
    "A short walk can untangle a problem that an hour of staring cannot.",
    "The map was wrong, so they followed the river instead.",
    "Coffee cooled beside the keyboard, forgotten for the third time.",
    "Good defaults save more time than any clever option.",
    "She counted the lines of output and smiled at how few there were.",
    "The garden needed water, and the code needed a rest.",
    "Patience is mostly a habit of reading the error message twice.",
    "The lighthouse lamp turned slowly over the empty harbour.",
    "Keep the loop simple and the names honest.",
    "He typed with two fingers at first and with ten by spring.",
    "A clean desk, a clear plan, and the afternoon was theirs.",
    "The bridge held because someone had checked every bolt.",
    "Clouds drifted over the hills while the logs scrolled by.",
    "Practice a little each day and the speed arrives on its own.",
    "The kettle whistled just as the last test passed.",
    "Nothing beats the quiet of a well named function.",
    "They traded stories on the long train ride to the coast.",
    "Measure first, change one thing, and measure again.",
];

/// A fresh text for the level: 2, 3 or 4 sentences.
pub(super) fn pick(level: Level, rng: &mut Rng) -> String {
    let n = match level {
        Level::Easy => 2,
        Level::Normal => 3,
        Level::Hard => 4,
    };
    let mut idx: Vec<usize> = (0..SENTENCES.len()).collect();
    rng.shuffle(&mut idx);
    idx.iter().take(n).map(|&i| SENTENCES[i]).collect::<Vec<_>>().join(" ")
}

/// Split `text` into display lines of at most `width` characters, breaking at spaces. Returns
/// `(start, end)` character indices; the space after a line stays at the end of that line.
pub(super) fn wrap(text: &[char], width: usize) -> Vec<(usize, usize)> {
    let width = width.max(1);
    let mut lines = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let hard_end = (start + width).min(text.len());
        let mut end = hard_end;
        if hard_end < text.len() {
            if let Some(sp) = text[start..hard_end].iter().rposition(|&c| c == ' ') {
                end = start + sp + 1;
            }
        }
        lines.push((start, end));
        start = end;
    }
    lines
}
