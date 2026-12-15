//! Turning things on a page: pictures, graphs and text boxes carry an angle (strokes and tapes
//! turn through their points), and whole pages turn by quarter turns with everything on them.
//!
//! A turned box is stored as its upright box (x, y, w, h) plus `angle` (radians; positive turns
//! clockwise on the page, whose y runs down), about a pivot: the middle for pictures and graphs
//! (their size is known everywhere), the top-left corner for text boxes (their height follows
//! the text as each app sets it, so only that corner is the same on every device). An app that
//! predates angles shows the box upright at the same place (pictures and graphs about the same
//! middle).

use crate::ink::Rect;

/// Where a box turns about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pivot {
    /// Its middle (pictures, graphs).
    Center,
    /// Its top-left corner (text boxes).
    TopLeft,
}

/// A box on the page, turned by `angle` about its [`Pivot`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turned {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub angle: f32,
    pub pivot: Pivot,
}

/// An angle in (-π, π] (0 for anything that isn't a number).
pub fn norm(a: f32) -> f32 {
    if !a.is_finite() {
        return 0.0;
    }
    let tau = std::f32::consts::TAU;
    let mut a = a % tau;
    if a > std::f32::consts::PI {
        a -= tau;
    } else if a <= -std::f32::consts::PI {
        a += tau;
    }
    // A hair off a quarter turn is the quarter turn (a page turned four times is upright again).
    let q = (a / std::f32::consts::FRAC_PI_2).round() * std::f32::consts::FRAC_PI_2;
    if (a - q).abs() < 1e-5 { if q <= -std::f32::consts::PI { std::f32::consts::PI } else { q } } else { a }
}

/// (x, y) turned by the angle whose cosine and sine are `c`, `s` about (ax, ay).
pub fn rotate(x: f32, y: f32, ax: f32, ay: f32, c: f32, s: f32) -> (f32, f32) {
    let (dx, dy) = (x - ax, y - ay);
    (ax + c * dx - s * dy, ay + s * dx + c * dy)
}

impl Turned {
    pub fn new(x: f32, y: f32, w: f32, h: f32, angle: f32, pivot: Pivot) -> Turned {
        Turned { x, y, w, h, angle, pivot }
    }

    /// Whether it is turned at all.
    pub fn is_turned(&self) -> bool {
        norm(self.angle) != 0.0
    }

    /// The point it turns about (page points).
    pub fn pivot_point(&self) -> (f32, f32) {
        match self.pivot {
            Pivot::Center => (self.x + self.w / 2.0, self.y + self.h / 2.0),
            Pivot::TopLeft => (self.x, self.y),
        }
    }

    /// A point of the upright box (relative to its top-left) where it is on the page.
    pub fn to_page(&self, lx: f32, ly: f32) -> (f32, f32) {
        let (px, py) = self.pivot_point();
        let (c, s) = (self.angle.cos(), self.angle.sin());
        rotate(self.x + lx, self.y + ly, px, py, c, s)
    }

    /// A page point in the upright box (relative to its top-left).
    pub fn to_local(&self, x: f32, y: f32) -> (f32, f32) {
        let (px, py) = self.pivot_point();
        let (c, s) = (self.angle.cos(), self.angle.sin());
        let (ux, uy) = rotate(x, y, px, py, c, -s);
        (ux - self.x, uy - self.y)
    }

    /// Its corners on the page: top-left, top-right, bottom-right, bottom-left (of the upright box).
    pub fn corners(&self) -> [(f32, f32); 4] {
        [self.to_page(0.0, 0.0), self.to_page(self.w, 0.0), self.to_page(self.w, self.h), self.to_page(0.0, self.h)]
    }

    /// Its middle on the page.
    pub fn middle(&self) -> (f32, f32) {
        self.to_page(self.w / 2.0, self.h / 2.0)
    }

    /// The upright box around it on the page.
    pub fn bounds(&self) -> Rect {
        self.corners().iter().fold(Rect::EMPTY, |r, &(x, y)| r.include(x, y))
    }

    /// Whether page point (x, y) lies on it (`tol` page points around counted in).
    pub fn contains(&self, x: f32, y: f32, tol: f32) -> bool {
        let (lx, ly) = self.to_local(x, y);
        lx >= -tol && ly >= -tol && lx <= self.w + tol && ly <= self.h + tol
    }

    /// Moved and scaled about (ox, oy) by `k`, then moved by (dx, dy) (a selection dragged or
    /// scaled from a corner): it keeps its angle.
    pub fn scaled(&self, ox: f32, oy: f32, k: f32, dx: f32, dy: f32) -> Turned {
        let (px, py) = self.pivot_point();
        let (nx, ny) = (ox + (px - ox) * k + dx, oy + (py - oy) * k + dy);
        self.with_pivot_at(nx, ny, self.w * k, self.h * k, self.angle)
    }

    /// Turned and stretched about (ax, ay) as `a + (re + i·im)·(p − a)` (see `Sheet::spin`).
    pub fn spun(&self, ax: f32, ay: f32, re: f32, im: f32) -> Turned {
        let k = re.hypot(im);
        let (px, py) = self.pivot_point();
        let (nx, ny) = rotate(px, py, ax, ay, re, im);
        self.with_pivot_at(nx, ny, self.w * k, self.h * k, norm(self.angle + im.atan2(re)))
    }

    /// Stretched about (ax, ay): across by `kx`, down by `ky` (a side of a selection dragged).
    /// An upright box (or one turned by quarter turns) stretches exactly; any other is given the
    /// size its sides stretch to (a turned box can't be sheared).
    pub fn stretched(&self, ax: f32, ay: f32, kx: f32, ky: f32) -> Turned {
        let (px, py) = self.pivot_point();
        let (nx, ny) = (ax + (px - ax) * kx, ay + (py - ay) * ky);
        let (kx, ky) = (kx.abs(), ky.abs());
        let (c, s) = (self.angle.cos(), self.angle.sin());
        let (ux, uy) = (kx * c, ky * s);
        let (vx, vy) = (-kx * s, ky * c);
        let angle = if self.is_turned() { norm(uy.atan2(ux)) } else { 0.0 };
        self.with_pivot_at(nx, ny, self.w * ux.hypot(uy), self.h * vx.hypot(vy), angle)
    }

    /// On a page `w` × `h` turned by `q` quarter turns clockwise (see [`page_point`]).
    pub fn page_turned(&self, q: u8, w: f32, h: f32) -> Turned {
        let (px, py) = self.pivot_point();
        let (nx, ny) = page_point(q, w, h, px, py);
        self.with_pivot_at(nx, ny, self.w, self.h, norm(self.angle + (q % 4) as f32 * std::f32::consts::FRAC_PI_2))
    }

    /// This box sized `w` × `h`, turned by `angle`, with its pivot at (px, py).
    fn with_pivot_at(&self, px: f32, py: f32, w: f32, h: f32, angle: f32) -> Turned {
        let (x, y) = match self.pivot {
            Pivot::Center => (px - w / 2.0, py - h / 2.0),
            Pivot::TopLeft => (px, py),
        };
        Turned { x, y, w, h, angle, pivot: self.pivot }
    }
}

/// A selection's frame when it is one turned thing (a picture, graph, text box or tape, no
/// strokes): that thing's own box as it lies, about its middle, so the frame turns with it and
/// its knob stays at the same side of it. None: the upright box around the selection is the
/// frame (several things, strokes, or nothing turned).
pub fn selection_frame(boxes: &[Turned], strokes: usize) -> Option<Turned> {
    match boxes {
        [b] if strokes == 0 && b.is_turned() => {
            let (cx, cy) = b.middle();
            Some(Turned::new(cx - b.w / 2.0, cy - b.h / 2.0, b.w, b.h, b.angle, Pivot::Center))
        }
        _ => None,
    }
}

impl Turned {
    /// The same box `pad` larger on every side (same middle, same angle).
    pub fn grown(&self, pad: f32) -> Turned {
        let (cx, cy) = self.middle();
        let (w, h) = ((self.w + 2.0 * pad).max(0.0), (self.h + 2.0 * pad).max(0.0));
        Turned { x: cx - w / 2.0, y: cy - h / 2.0, w, h, angle: self.angle, pivot: Pivot::Center }
    }

    /// The middle of its top side and the knob `gap` beyond it (a selection's turning knob, on
    /// the side that was the top before it turned).
    pub fn knob(&self, gap: f32) -> ((f32, f32), (f32, f32)) {
        (self.to_page(self.w / 2.0, 0.0), self.to_page(self.w / 2.0, -gap))
    }

    /// Scaling from its bottom-right corner with the pen at page point (x, y): how much (the
    /// top-left corner stays, the box keeps its shape), within `lo`..`hi`.
    pub fn corner_scale(&self, x: f32, y: f32, lo: f32, hi: f32) -> f32 {
        let (lx, ly) = self.to_local(x, y);
        (lx / self.w.max(1e-3)).max(ly / self.h.max(1e-3)).clamp(lo, hi)
    }
}

/// Where point (x, y) of a `w` × `h` page lands when the page turns `q` quarter turns clockwise
/// (the page is then `h` × `w` for odd `q`): its top-left corner goes to the top-right first.
pub fn page_point(q: u8, w: f32, h: f32, x: f32, y: f32) -> (f32, f32) {
    match q % 4 {
        1 => (h - y, x),
        2 => (w - x, h - y),
        3 => (y, w - x),
        _ => (x, y),
    }
}

/// How many quarter turns clockwise (0–3) `quarters` is (−1 = a quarter turn back).
pub fn quarters(quarters: i32) -> u8 {
    quarters.rem_euclid(4) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{FRAC_PI_2, PI};

    fn close(a: (f32, f32), b: (f32, f32)) -> bool {
        (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3
    }

    #[test]
    fn a_turned_box_has_its_corners_bounds_and_inside_where_it_turned() {
        // 100 × 40 about its middle (50, 20), a quarter turn clockwise: 40 wide, 100 tall.
        let b = Turned::new(0.0, 0.0, 100.0, 40.0, FRAC_PI_2, Pivot::Center);
        let r = b.bounds();
        assert!((r.x0 - 30.0).abs() < 1e-3 && (r.x1 - 70.0).abs() < 1e-3 && (r.y0 + 30.0).abs() < 1e-3 && (r.y1 - 70.0).abs() < 1e-3, "{r:?}");
        // Its top-left corner went to the top-right (clockwise).
        assert!(close(b.corners()[0], (70.0, -30.0)), "{:?}", b.corners()[0]);
        assert!(b.contains(50.0, 65.0, 0.0) && !b.contains(90.0, 20.0, 0.0));
        assert!(close(b.to_local(70.0, -30.0), (0.0, 0.0)));
        // A text box turns about its top-left corner.
        let t = Turned::new(10.0, 10.0, 100.0, 20.0, FRAC_PI_2, Pivot::TopLeft);
        assert!(close(t.corners()[0], (10.0, 10.0)) && close(t.corners()[1], (10.0, 110.0)));
    }

    #[test]
    fn spinning_scaling_and_stretching_keep_the_box_together() {
        let b = Turned::new(0.0, 0.0, 100.0, 40.0, 0.0, Pivot::Center);
        // Half a turn about (100, 20): the middle goes to (150, 20).
        let s = b.spun(100.0, 20.0, -1.0, 0.0);
        assert!(close(s.middle(), (150.0, 20.0)) && (s.angle.abs() - PI).abs() < 1e-4);
        // Scaled about the origin by 2: twice the size, angle kept.
        let k = s.scaled(0.0, 0.0, 2.0, 5.0, 0.0);
        assert!(close(k.middle(), (305.0, 40.0)) && (k.w - 200.0).abs() < 1e-3 && (k.angle.abs() - PI).abs() < 1e-4);
        // Stretched across: an upright box just gets wider; a quarter-turned one taller.
        let w = b.stretched(0.0, 0.0, 2.0, 1.0);
        assert!((w.w - 200.0).abs() < 1e-3 && (w.h - 40.0).abs() < 1e-3 && w.angle == 0.0);
        let q = Turned { angle: FRAC_PI_2, ..b }.stretched(0.0, 0.0, 1.0, 2.0);
        assert!((q.w - 200.0).abs() < 1e-3 && (q.h - 40.0).abs() < 1e-3 && (q.angle - FRAC_PI_2).abs() < 1e-4, "{q:?}");
        // Flipped by a negative stretch: moved over, not mirrored or turned.
        let f = b.stretched(0.0, 0.0, -1.0, 1.0);
        assert!(close(f.middle(), (-50.0, 20.0)) && f.angle == 0.0);
    }

    #[test]
    fn one_turned_thing_selected_has_its_own_turned_frame_with_the_knob_on_its_top_side() {
        let pic = Turned::new(0.0, 0.0, 100.0, 40.0, FRAC_PI_2, Pivot::Center);
        let f = selection_frame(&[pic], 0).expect("its own frame");
        assert!(close(f.middle(), (50.0, 20.0)) && f.w == 100.0 && f.h == 40.0 && f.angle == FRAC_PI_2);
        // Turned clockwise a quarter: its top side is now on the right, the knob beyond it.
        let (top, knob) = f.knob(30.0);
        assert!(close(top, (70.0, 20.0)) && close(knob, (100.0, 20.0)), "{top:?} {knob:?}");
        let g = f.grown(5.0);
        assert!(close(g.middle(), f.middle()) && g.w == 110.0 && g.h == 50.0);
        // The corner that was bottom-right (now bottom-left) dragged out: twice as big.
        let (bx, by) = f.to_page(200.0, 80.0);
        assert!((f.corner_scale(bx, by, 0.1, 10.0) - 2.0).abs() < 1e-3);
        // Upright, with strokes, or several things: the upright box around them.
        assert!(selection_frame(&[Turned { angle: 0.0, ..pic }], 0).is_none());
        assert!(selection_frame(&[pic], 1).is_none() && selection_frame(&[pic, pic], 0).is_none());
        // A text box turns about its corner; its frame is the same box about its middle.
        let t = Turned::new(10.0, 10.0, 100.0, 20.0, FRAC_PI_2, Pivot::TopLeft);
        let ft = selection_frame(&[t], 0).unwrap();
        for (a, b) in t.corners().iter().zip(ft.corners()) {
            assert!(close(*a, b), "{a:?} {b:?}");
        }
    }

    #[test]
    fn a_page_turns_by_quarters_and_four_bring_it_back() {
        let (w, h) = (595.0, 842.0);
        assert_eq!(page_point(1, w, h, 0.0, 0.0), (h, 0.0));
        assert_eq!(page_point(2, w, h, 10.0, 20.0), (w - 10.0, h - 20.0));
        assert_eq!(page_point(3, w, h, 10.0, 20.0), (20.0, w - 10.0));
        let b = Turned::new(100.0, 200.0, 50.0, 30.0, 0.3, Pivot::TopLeft);
        let mut t = b;
        let (mut pw, mut ph) = (w, h);
        for _ in 0..4 {
            t = t.page_turned(1, pw, ph);
            (pw, ph) = (ph, pw);
        }
        assert!(close((t.x, t.y), (b.x, b.y)) && (t.angle - 0.3).abs() < 1e-4, "{t:?}");
        let up = Turned::new(0.0, 0.0, 10.0, 10.0, 0.0, Pivot::Center);
        assert_eq!(up.page_turned(2, 100.0, 100.0).page_turned(2, 100.0, 100.0).angle, 0.0, "upright again");
        assert_eq!(quarters(-1), 3);
        assert!((norm(2.0 * PI + 0.1) - 0.1).abs() < 1e-5 && (norm(-PI) - PI).abs() < 1e-6);
    }
}
