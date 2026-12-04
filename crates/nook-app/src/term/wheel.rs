//! Mouse wheel events to whole notches for `PtyPane::wheel`.

use egui::{Event, MouseWheelUnit};

/// Notches to scroll this frame: positive is up (back into history). `acc` carries the
/// fraction between frames (smooth trackpad deltas arrive in points).
pub fn notches(events: &[Event], acc: &mut f32, cell_h: f32) -> i32 {
    for e in events {
        if let Event::MouseWheel { unit, delta, .. } = e {
            *acc += match unit {
                MouseWheelUnit::Line => delta.y,
                MouseWheelUnit::Page => delta.y * 10.0,
                MouseWheelUnit::Point => delta.y / (cell_h * 3.0),
            };
        }
    }
    let whole = acc.trunc();
    *acc -= whole;
    whole as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Modifiers, Vec2};

    fn wheel(unit: MouseWheelUnit, y: f32) -> Event {
        Event::MouseWheel { unit, delta: Vec2::new(0.0, y), phase: egui::TouchPhase::Move, modifiers: Modifiers::NONE }
    }

    #[test]
    fn lines_and_points() {
        let mut acc = 0.0;
        assert_eq!(notches(&[wheel(MouseWheelUnit::Line, 1.0)], &mut acc, 20.0), 1);
        assert_eq!(notches(&[wheel(MouseWheelUnit::Line, -2.0)], &mut acc, 20.0), -2);
        // 60 points = 3 lines of 20 = 1 notch; 30 points carries over.
        assert_eq!(notches(&[wheel(MouseWheelUnit::Point, 30.0)], &mut acc, 20.0), 0);
        assert_eq!(notches(&[wheel(MouseWheelUnit::Point, 30.0)], &mut acc, 20.0), 1);
    }
}
