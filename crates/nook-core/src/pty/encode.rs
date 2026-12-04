//! Mouse event encoding for programs that asked for mouse reporting.

use super::PtyMouse;

/// Encode one event. `col`/`row` are 0-based. `sgr` picks SGR (`CSI < b;x;y M/m`);
/// otherwise legacy X10 (`CSI M` + three bytes), which can't address cells past 222
/// and has no per-button release (button 3), so those cases return `None` or button 3.
pub fn encode_mouse(
    kind: PtyMouse,
    col: u16,
    row: u16,
    shift: bool,
    alt: bool,
    ctrl: bool,
    sgr: bool,
) -> Option<Vec<u8>> {
    let (base, release) = match kind {
        PtyMouse::Press(b) => (u32::from(b.min(2)), false),
        PtyMouse::Release(b) => (u32::from(b.min(2)), true),
        PtyMouse::Drag(b) => (u32::from(b.min(2)) + 32, false),
        PtyMouse::Move => (35, false),
        PtyMouse::WheelUp => (64, false),
        PtyMouse::WheelDown => (65, false),
    };
    let mods = (u32::from(shift) * 4) + (u32::from(alt) * 8) + (u32::from(ctrl) * 16);
    let (x, y) = (u32::from(col) + 1, u32::from(row) + 1);
    if sgr {
        let fin = if release { 'm' } else { 'M' };
        return Some(format!("\x1b[<{};{};{}{}", base + mods, x, y, fin).into_bytes());
    }
    let cb = if release { 3 } else { base } + mods;
    let (cb, cx, cy) = (cb + 32, x + 32, y + 32);
    if cb > 255 || cx > 255 || cy > 255 {
        return None;
    }
    Some(vec![0x1b, b'[', b'M', cb as u8, cx as u8, cy as u8])
}

#[cfg(test)]
mod tests {
    use super::*;

    type Mods = (bool, bool, bool);
    const NONE: Mods = (false, false, false);

    fn sgr(k: PtyMouse, c: u16, r: u16, m: Mods) -> String {
        String::from_utf8(encode_mouse(k, c, r, m.0, m.1, m.2, true).unwrap()).unwrap()
    }

    fn x10(k: PtyMouse, c: u16, r: u16, m: Mods) -> Option<Vec<u8>> {
        encode_mouse(k, c, r, m.0, m.1, m.2, false)
    }

    #[test]
    fn sgr_buttons() {
        assert_eq!(sgr(PtyMouse::Press(0), 0, 0, NONE), "\x1b[<0;1;1M");
        assert_eq!(sgr(PtyMouse::Press(1), 9, 4, NONE), "\x1b[<1;10;5M");
        assert_eq!(sgr(PtyMouse::Press(2), 9, 4, NONE), "\x1b[<2;10;5M");
        assert_eq!(sgr(PtyMouse::Release(0), 9, 4, NONE), "\x1b[<0;10;5m");
        assert_eq!(sgr(PtyMouse::Drag(0), 9, 4, NONE), "\x1b[<32;10;5M");
        assert_eq!(sgr(PtyMouse::Move, 9, 4, NONE), "\x1b[<35;10;5M");
        assert_eq!(sgr(PtyMouse::WheelUp, 2, 3, NONE), "\x1b[<64;3;4M");
        assert_eq!(sgr(PtyMouse::WheelDown, 2, 3, NONE), "\x1b[<65;3;4M");
    }

    #[test]
    fn sgr_modifiers() {
        assert_eq!(sgr(PtyMouse::Press(0), 0, 0, (true, false, false)), "\x1b[<4;1;1M");
        assert_eq!(sgr(PtyMouse::Press(0), 0, 0, (false, true, false)), "\x1b[<8;1;1M");
        assert_eq!(sgr(PtyMouse::Press(0), 0, 0, (false, false, true)), "\x1b[<16;1;1M");
        assert_eq!(sgr(PtyMouse::WheelUp, 0, 0, (true, true, true)), "\x1b[<92;1;1M");
        assert_eq!(sgr(PtyMouse::Release(2), 0, 0, (false, false, true)), "\x1b[<18;1;1m");
        assert_eq!(sgr(PtyMouse::Drag(0), 0, 0, (true, false, false)), "\x1b[<36;1;1M");
    }

    #[test]
    fn sgr_large_coordinates() {
        assert_eq!(sgr(PtyMouse::Press(0), 299, 99, NONE), "\x1b[<0;300;100M");
    }

    #[test]
    fn x10_fallback() {
        assert_eq!(x10(PtyMouse::Press(0), 0, 0, NONE).unwrap(), b"\x1b[M !!");
        assert_eq!(x10(PtyMouse::Press(2), 9, 4, NONE).unwrap(), vec![0x1b, b'[', b'M', 34, 42, 37]);
        // Release carries no button in X10: button 3.
        assert_eq!(x10(PtyMouse::Release(0), 0, 0, NONE).unwrap(), b"\x1b[M#!!");
        assert_eq!(x10(PtyMouse::WheelUp, 0, 0, NONE).unwrap(), vec![0x1b, b'[', b'M', 96, 33, 33]);
        assert_eq!(x10(PtyMouse::Press(0), 0, 0, (false, false, true)).unwrap(), vec![0x1b, b'[', b'M', 48, 33, 33]);
        // Column 223 would need byte 256.
        assert!(x10(PtyMouse::Press(0), 223, 0, NONE).is_none());
        assert!(x10(PtyMouse::Press(0), 222, 0, NONE).is_some());
    }
}
