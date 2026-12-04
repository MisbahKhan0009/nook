//! The window icon: a diamond in the accent colour, drawn into a 32x32 RGBA buffer.

use nook_core::palette::ACCENT;

/// RGBA pixels of a square icon.
pub struct IconData {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

pub fn diamond() -> IconData {
    const N: u32 = 32;
    let c = (N as f32 - 1.0) / 2.0;
    let radius = 14.0;
    let mut rgba = Vec::with_capacity((N * N * 4) as usize);
    for y in 0..N {
        for x in 0..N {
            let d = (x as f32 - c).abs() + (y as f32 - c).abs();
            let a = (radius + 0.5 - d).clamp(0.0, 1.0);
            rgba.extend_from_slice(&[ACCENT.0, ACCENT.1, ACCENT.2, (a * 255.0).round() as u8]);
        }
    }
    IconData { rgba, width: N, height: N }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diamond_is_centred_and_transparent_in_corners() {
        let i = diamond();
        assert_eq!(i.rgba.len(), 32 * 32 * 4);
        let alpha = |x: usize, y: usize| i.rgba[(y * 32 + x) * 4 + 3];
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(16, 16), 255);
        assert_eq!(&i.rgba[(16 * 32 + 16) * 4..][..3], &[ACCENT.0, ACCENT.1, ACCENT.2]);
    }
}
