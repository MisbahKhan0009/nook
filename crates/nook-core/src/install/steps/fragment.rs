//! The Windows Terminal colour scheme `nook`, as a JSON fragment (so the user's own
//! `settings.json` is never edited). Colours come from the PLAN section 5 palette.

use std::path::PathBuf;

use serde_json::{Value, json};

use crate::install::system::System;
use crate::palette::{ACCENT, BG_BAR, BG_PANE, DANGER, INFO, MUTED, SELECT, TEXT, TEXT_2, WARN, hex};

/// `%LOCALAPPDATA%\Microsoft\Windows Terminal\Fragments\nook\nook.json`
pub fn fragment_path(sys: &dyn System) -> PathBuf {
    sys.local_app_data().join("Microsoft").join("Windows Terminal").join("Fragments").join("nook").join("nook.json")
}

/// Average of two `#rrggbb` palette colours, for the two ANSI slots the palette has no hue for.
fn mix(a: &str, b: &str) -> String {
    let ch = |s: &str, i: usize| u16::from_str_radix(&s[1 + i * 2..3 + i * 2], 16).unwrap_or(0);
    format!("#{:02x}{:02x}{:02x}", (ch(a, 0) + ch(b, 0)) / 2, (ch(a, 1) + ch(b, 1)) / 2, (ch(a, 2) + ch(b, 2)) / 2)
}

/// The fragment document: one scheme named `nook`.
pub fn scheme() -> Value {
    let (accent, danger, warn, info) = (hex(ACCENT), hex(DANGER), hex(WARN), hex(INFO));
    // The palette has one bright colour, so bright variants reuse the base hue.
    let purple = mix(&info, &danger);
    let cyan = mix(&info, &accent);
    json!({
        "schemes": [{
            "name": "nook",
            "background": hex(BG_PANE),
            "foreground": hex(TEXT),
            "cursorColor": accent,
            "selectionBackground": hex(SELECT),
            "black": hex(BG_BAR),
            "red": danger,
            "green": accent,
            "yellow": warn,
            "blue": info,
            "purple": purple,
            "cyan": cyan,
            "white": hex(TEXT_2),
            "brightBlack": hex(MUTED),
            "brightRed": danger,
            "brightGreen": accent,
            "brightYellow": warn,
            "brightBlue": info,
            "brightPurple": purple,
            "brightCyan": cyan,
            "brightWhite": hex(TEXT)
        }]
    })
}

pub fn fragment_text() -> String {
    serde_json::to_string_pretty(&scheme()).expect("scheme is plain JSON") + "\n"
}
