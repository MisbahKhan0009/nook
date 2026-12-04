//! The nook palette (PLAN section 5) as plain RGB, shared by the terminal UI and the installer.

/// An `(r, g, b)` color.
pub type Rgb = (u8, u8, u8);

pub const BG_BAR: Rgb = (0x14, 0x18, 0x1F);
pub const BG_PANE: Rgb = (0x1A, 0x1F, 0x29);
pub const LINE: Rgb = (0x26, 0x2D, 0x38);
pub const SELECT: Rgb = (0x32, 0x39, 0x44);
pub const TEXT: Rgb = (0xD3, 0xD8, 0xDF);
pub const TEXT_2: Rgb = (0xBB, 0xC1, 0xCB);
pub const MUTED: Rgb = (0x85, 0x8D, 0x9A);
pub const ACCENT: Rgb = (0x7A, 0xB8, 0x6B);
pub const ACCENT_DIM: Rgb = (0x4B, 0x66, 0x50);
pub const WARN: Rgb = (0xD4, 0xA3, 0x5A);
pub const DANGER: Rgb = (0xD9, 0x7A, 0x6C);
pub const INFO: Rgb = (0x8F, 0xA3, 0xBF);

// Extra diff colors that come from design/Review.dc.html (not in the PLAN palette).
/// Background of added diff rows.
pub const DIFF_ADD_BG: Rgb = (0x1F, 0x2A, 0x24);
/// Line numbers on changed diff rows.
pub const LINE_NO: Rgb = (0x9A, 0xA2, 0xAE);

/// Per-channel average of two colours.
pub fn mix(a: Rgb, b: Rgb) -> Rgb {
    let avg = |x: u8, y: u8| ((u16::from(x) + u16::from(y)) / 2) as u8;
    (avg(a.0, b.0), avg(a.1, b.1), avg(a.2, b.2))
}

/// The 16 ANSI colours of the `nook` Windows Terminal scheme (see `install::steps::fragment`):
/// black, red, green, yellow, blue, purple, cyan, white, then the bright row. The palette has
/// one bright colour per hue, so the bright slots reuse the base hue.
pub fn ansi16() -> [Rgb; 16] {
    let purple = mix(INFO, DANGER);
    let cyan = mix(INFO, ACCENT);
    [
        BG_BAR, DANGER, ACCENT, WARN, INFO, purple, cyan, TEXT_2, //
        MUTED, DANGER, ACCENT, WARN, INFO, purple, cyan, TEXT,
    ]
}

/// `#rrggbb`, lowercase.
pub fn hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_is_lowercase_rrggbb() {
        assert_eq!(hex(ACCENT), "#7ab86b");
        assert_eq!(hex(BG_BAR), "#14181f");
        assert_eq!(hex(DANGER), "#d97a6c");
    }
}
