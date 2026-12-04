//! Window position and size saved to `~/.nook/window.json`, restored only when the window
//! would still be on a connected monitor.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

/// A monitor rectangle: `(x, y, width, height)` in physical pixels.
pub type MonitorRect = (i32, i32, u32, u32);

fn file() -> std::path::PathBuf {
    nook_core::paths::nook_dir().join("window.json")
}

pub fn load() -> Option<Placement> {
    serde_json::from_str(&std::fs::read_to_string(file()).ok()?).ok()
}

pub fn save(p: &Placement) {
    let path = file();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string_pretty(p) {
        let _ = std::fs::write(path, text);
    }
}

/// The title bar (a point 100 px in, 10 px down from the top left) is on a monitor, and the
/// size is sane.
pub fn is_on_screen(p: &Placement, monitors: &[MonitorRect]) -> bool {
    if p.width < 200 || p.height < 200 {
        return false;
    }
    let (px, py) = (i64::from(p.x) + 100, i64::from(p.y) + 10);
    monitors.iter().any(|&(x, y, w, h)| {
        px >= i64::from(x) && px < i64::from(x) + i64::from(w) && py >= i64::from(y) && py < i64::from(y) + i64::from(h)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: i32, y: i32) -> Placement {
        Placement { x, y, width: 1440, height: 900, maximized: false }
    }

    #[test]
    fn on_a_connected_monitor_only() {
        let monitors = [(0, 0, 1920, 1080), (1920, 0, 1920, 1080)];
        assert!(is_on_screen(&at(100, 100), &monitors));
        assert!(is_on_screen(&at(2000, 50), &monitors));
        // Saved on a second monitor that is gone now.
        assert!(!is_on_screen(&at(2000, 50), &monitors[..1]));
        assert!(!is_on_screen(&at(-5000, 0), &monitors));
        assert!(!is_on_screen(&Placement { width: 10, ..at(0, 0) }, &monitors));
    }

    #[test]
    fn json_round_trip() {
        let p = Placement { maximized: true, ..at(-8, 0) };
        let back: Placement = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(back, p);
    }
}
