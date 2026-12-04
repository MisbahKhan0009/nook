//! vt100 colours to RGB: 0-15 are the nook Windows Terminal scheme, 16-255 the xterm cube and greys.

use nook_core::palette::{BG_PANE, Rgb, TEXT, ansi16};

pub struct Palette {
    table: [Rgb; 256],
}

impl Palette {
    pub fn new() -> Self {
        let mut table = [(0, 0, 0); 256];
        table[..16].copy_from_slice(&ansi16());
        const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
        for i in 16..232usize {
            let n = i - 16;
            table[i] = (LEVELS[n / 36], LEVELS[n / 6 % 6], LEVELS[n % 6]);
        }
        for i in 232..256usize {
            let v = 8 + 10 * (i - 232) as u8;
            table[i] = (v, v, v);
        }
        Self { table }
    }

    pub fn resolve(&self, c: vt100::Color, default: Rgb) -> Rgb {
        match c {
            vt100::Color::Default => default,
            vt100::Color::Idx(i) => self.table[usize::from(i)],
            vt100::Color::Rgb(r, g, b) => (r, g, b),
        }
    }

    pub fn fg(&self, c: vt100::Color) -> Rgb {
        self.resolve(c, TEXT)
    }

    pub fn bg(&self, c: vt100::Color) -> Rgb {
        self.resolve(c, BG_PANE)
    }
}

/// `t` of the way from `a` to `b`.
pub fn blend(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let f = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    (f(a.0, b.0), f(a.1, b.1), f(a.2, b.2))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nook_core::palette::{ACCENT, hex};

    #[test]
    fn first_16_match_the_windows_terminal_scheme() {
        let scheme = nook_core::install::steps::fragment::scheme();
        let s = &scheme["schemes"][0];
        let names = [
            "black", "red", "green", "yellow", "blue", "purple", "cyan", "white", "brightBlack", "brightRed",
            "brightGreen", "brightYellow", "brightBlue", "brightPurple", "brightCyan", "brightWhite",
        ];
        let p = Palette::new();
        for (i, n) in names.iter().enumerate() {
            assert_eq!(hex(p.table[i]), s[*n].as_str().unwrap(), "colour {i} ({n})");
        }
    }

    #[test]
    fn xterm_cube_and_greys() {
        let p = Palette::new();
        assert_eq!(p.table[16], (0, 0, 0));
        assert_eq!(p.table[21], (0, 0, 255));
        assert_eq!(p.table[196], (255, 0, 0));
        assert_eq!(p.table[231], (255, 255, 255));
        assert_eq!(p.table[232], (8, 8, 8));
        assert_eq!(p.table[255], (238, 238, 238));
    }

    #[test]
    fn defaults_and_truecolor() {
        let p = Palette::new();
        assert_eq!(p.fg(vt100::Color::Default), TEXT);
        assert_eq!(p.bg(vt100::Color::Default), BG_PANE);
        assert_eq!(p.fg(vt100::Color::Idx(2)), ACCENT);
        assert_eq!(p.fg(vt100::Color::Rgb(1, 2, 3)), (1, 2, 3));
        assert_eq!(blend((0, 0, 0), (100, 200, 50), 0.5), (50, 100, 25));
    }
}
