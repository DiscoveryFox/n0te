//! Masking tape ("Abdeckband"): bands laid over a page to learn with. A tape covers what lies
//! under it until it is tapped, then shows it (a tap again covers it once more). Whether a
//! tape is open is the viewer's own business: it is not stored, so every device and every new
//! session starts with all tapes covering (that is the point of quizzing yourself).
//!
//! A tape is a straight band: the line from (x0, y0) to (x1, y1) with width `w` (page points),
//! square ends. It is stored in the sheet's objects map as a map with `kind: "tape"` (see
//! `Sheet::add_tape`); apps that predate tapes skip it.

use crate::ink::Rect;

/// The shortest band that is made (page points): a shorter drag is a tap.
pub const MIN_LENGTH: f32 = 8.0;
/// Drags this close to level (degrees) are laid level, as handwriting runs.
pub const LEVEL_DEG: f32 = 6.0;
/// Narrowest and widest band (page points).
pub const MIN_WIDTH: f32 = 8.0;
pub const MAX_WIDTH: f32 = 80.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tape {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    /// Band width (page points).
    pub w: f32,
    /// ARGB; drawn opaque while it covers.
    pub color: u32,
}

/// A stored tape with its object id.
#[derive(Debug, Clone, PartialEq)]
pub struct TapeObj {
    pub id: String,
    pub tape: Tape,
}

impl Tape {
    /// A band from (x0, y0) to (x1, y1): nearly level drags are laid level (at the start's
    /// height), the width kept within [`MIN_WIDTH`]..[`MAX_WIDTH`]. None when it is shorter than
    /// [`MIN_LENGTH`] (a tap) or not finite.
    pub fn drawn(x0: f32, y0: f32, x1: f32, y1: f32, w: f32, color: u32) -> Option<Tape> {
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len = dx.hypot(dy);
        if !(len.is_finite() && w.is_finite()) || len < MIN_LENGTH {
            return None;
        }
        let deg = dy.atan2(dx).to_degrees();
        let level = deg.abs() < LEVEL_DEG || (180.0 - deg.abs()) < LEVEL_DEG;
        let y1 = if level { y0 } else { y1 };
        let x1 = if level { x0 + dx.signum() * len } else { x1 };
        Some(Tape { x0, y0, x1, y1, w: w.clamp(MIN_WIDTH, MAX_WIDTH), color })
    }

    pub fn length(&self) -> f32 {
        (self.x1 - self.x0).hypot(self.y1 - self.y0)
    }

    /// Unit direction along the band and its normal (the normal points to the band's left).
    fn axes(&self) -> ((f32, f32), (f32, f32)) {
        let len = self.length();
        let d = if len > 1e-6 { ((self.x1 - self.x0) / len, (self.y1 - self.y0) / len) } else { (1.0, 0.0) };
        (d, (-d.1, d.0))
    }

    /// The band's four corners (x, y pairs: start left, end left, end right, start right).
    pub fn corners(&self) -> [f32; 8] {
        let (_, n) = self.axes();
        let h = self.w / 2.0;
        [
            self.x0 + n.0 * h,
            self.y0 + n.1 * h,
            self.x1 + n.0 * h,
            self.y1 + n.1 * h,
            self.x1 - n.0 * h,
            self.y1 - n.1 * h,
            self.x0 - n.0 * h,
            self.y0 - n.1 * h,
        ]
    }

    /// The box around the band.
    pub fn bounds(&self) -> Rect {
        let c = self.corners();
        let xs = [c[0], c[2], c[4], c[6]];
        let ys = [c[1], c[3], c[5], c[7]];
        Rect {
            x0: xs.iter().copied().fold(f32::INFINITY, f32::min),
            y0: ys.iter().copied().fold(f32::INFINITY, f32::min),
            x1: xs.iter().copied().fold(f32::NEG_INFINITY, f32::max),
            y1: ys.iter().copied().fold(f32::NEG_INFINITY, f32::max),
        }
    }

    /// Whether (x, y) lies on the band, `tol` page points around it counted in.
    pub fn contains(&self, x: f32, y: f32, tol: f32) -> bool {
        let (d, n) = self.axes();
        let (px, py) = (x - self.x0, y - self.y0);
        let along = px * d.0 + py * d.1;
        let across = px * n.0 + py * n.1;
        along >= -tol && along <= self.length() + tol && across.abs() <= self.w / 2.0 + tol
    }

    /// Whether a circle of radius `r` around (x, y) touches the band (for the eraser).
    pub fn touches(&self, x: f32, y: f32, r: f32) -> bool {
        self.contains(x, y, r.max(0.0))
    }

    /// The same band moved by (dx, dy).
    pub fn moved(&self, dx: f32, dy: f32) -> Tape {
        Tape { x0: self.x0 + dx, y0: self.y0 + dy, x1: self.x1 + dx, y1: self.y1 + dy, ..*self }
    }

    /// The diagonal stripes drawn on a covering band so it reads as tape: segments (x0, y0,
    /// x1, y1) inside the band, every `gap` page points along it, slanted 45° against it.
    pub fn stripes(&self, gap: f32) -> Vec<[f32; 4]> {
        let gap = gap.max(2.0);
        let (d, n) = self.axes();
        let h = self.w / 2.0;
        let len = self.length();
        let mut out = Vec::new();
        // A stripe runs from the right edge at `a` to the left edge at `a + w` (45°), cut to the band.
        let mut a = -self.w;
        while a < len {
            let (s0, s1) = (a.max(0.0), (a + self.w).min(len));
            if s1 > s0 {
                // Across position at `s` along: from -h (at a) to +h (at a + w).
                let at = |s: f32| -h + (s - a);
                let p = |s: f32| (self.x0 + d.0 * s + n.0 * at(s), self.y0 + d.1 * s + n.1 * at(s));
                let (p0, p1) = (p(s0), p(s1));
                out.push([p0.0, p0.1, p1.0, p1.1]);
            }
            a += gap;
        }
        out
    }
}

/// The band width for a pen width (the tool's width dots): about a ruled line for the middle
/// one, as the tablet and the laptop both make it.
pub fn width_for(pen_width: f32) -> f32 {
    (pen_width * 9.0).clamp(12.0, 48.0)
}

/// The tape colour for an ink colour: the ink mixed half-way to white, opaque (dark inks make
/// grey tape, coloured ones a pastel of themselves).
pub fn color_for(ink: u32) -> u32 {
    let mix = |c: u32| (c + (255 - c) * 11 / 20) & 0xFF;
    let (r, g, b) = ((ink >> 16) & 0xFF, (ink >> 8) & 0xFF, ink & 0xFF);
    0xFF00_0000 | (mix(r) << 16) | (mix(g) << 8) | mix(b)
}

/// The colour of a stripe on covering tape (a little darker than the tape).
pub fn stripe_color(tape: u32) -> u32 {
    let dark = |c: u32| c * 22 / 25;
    let (r, g, b) = ((tape >> 16) & 0xFF, (tape >> 8) & 0xFF, tape & 0xFF);
    0xFF00_0000 | (dark(r) << 16) | (dark(g) << 8) | dark(b)
}

/// How an open tape is drawn: its fill at this alpha (0..255) and an outline.
pub const OPEN_ALPHA: u32 = 0x22;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_drag_is_no_tape_and_a_nearly_level_one_lies_level() {
        assert!(Tape::drawn(10.0, 10.0, 14.0, 12.0, 20.0, 0xFF000000).is_none());
        let t = Tape::drawn(10.0, 100.0, 210.0, 110.0, 20.0, 0xFF000000).unwrap();
        assert_eq!((t.y0, t.y1), (100.0, 100.0), "2.9° is laid level");
        assert!((t.x1 - 10.0 - (200f32.hypot(10.0))).abs() < 0.01, "the length is kept");
        let left = Tape::drawn(210.0, 100.0, 10.0, 104.0, 20.0, 0xFF000000).unwrap();
        assert_eq!(left.y1, 100.0, "leftwards too");
        assert!(left.x1 < left.x0);
        let slant = Tape::drawn(0.0, 0.0, 100.0, 30.0, 20.0, 0xFF000000).unwrap();
        assert_eq!((slant.x1, slant.y1), (100.0, 30.0), "a slanted line stays as drawn");
        assert_eq!(Tape::drawn(0.0, 0.0, 100.0, 0.0, 500.0, 0).unwrap().w, MAX_WIDTH);
    }

    #[test]
    fn the_band_holds_what_is_on_it() {
        let t = Tape { x0: 0.0, y0: 50.0, x1: 100.0, y1: 50.0, w: 20.0, color: 0 };
        assert!(t.contains(50.0, 55.0, 0.0));
        assert!(!t.contains(50.0, 62.0, 0.0));
        assert!(t.contains(50.0, 62.0, 3.0));
        assert!(!t.contains(105.0, 50.0, 0.0));
        let b = t.bounds();
        assert_eq!((b.x0, b.y0, b.x1, b.y1), (0.0, 40.0, 100.0, 60.0));
        // Turned 90°: the band runs down.
        let down = Tape { x0: 10.0, y0: 0.0, x1: 10.0, y1: 100.0, w: 10.0, color: 0 };
        assert!(down.contains(13.0, 50.0, 0.0) && !down.contains(17.0, 50.0, 0.0));
        assert!(down.touches(17.0, 50.0, 3.0));
    }

    #[test]
    fn stripes_stay_on_the_band() {
        let t = Tape { x0: 0.0, y0: 50.0, x1: 100.0, y1: 80.0, w: 20.0, color: 0 };
        let s = t.stripes(8.0);
        assert!(s.len() > 10);
        for seg in s {
            assert!(t.contains(seg[0], seg[1], 0.01) && t.contains(seg[2], seg[3], 0.01), "{seg:?}");
        }
    }

    #[test]
    fn colours_and_widths() {
        assert_eq!(color_for(0xFF000000), 0xFF8C8C8C);
        assert_eq!(color_for(0xFFFFFFFF), 0xFFFFFFFF);
        assert_eq!(color_for(0x80FF0000) >> 24, 0xFF, "always opaque");
        assert!(stripe_color(0xFF8C8C8C) & 0xFF < 0x8C);
        assert_eq!(width_for(0.1), 12.0);
        assert_eq!(width_for(2.5), 22.5);
        assert_eq!(width_for(20.0), 48.0);
    }
}
