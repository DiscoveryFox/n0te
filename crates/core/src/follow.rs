//! Following another view (a guest the owner, the owner a guest, the laptop the tablet): the
//! camera eases to where the other one looks instead of jumping with every update — those come
//! up to ten times a second, and each used to start a jump of its own. A new place while it is
//! on its way just changes where it goes (no new start, no jolt). Both apps use it: n0te Laptop
//! each frame, Android through the FFI each animation frame.

/// A view: its middle in content points and its zoom (screen px per point).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub cx: f32,
    pub cy: f32,
    pub zoom: f32,
}

/// How quickly a following view catches up: the time constant of its approach in seconds (it
/// is nine tenths of the way there after about a quarter of a second).
pub const TAU: f32 = 0.11;

/// Farther than this many screens away a following view jumps: gliding past page after page
/// shows nothing but a blur.
pub const JUMP_SCREENS: f32 = 2.5;

/// One frame of following: `dt` seconds after `cur`, on the way to `to`, on a screen `w` × `h`
/// px. Returns where the view is now and whether it has arrived (then it is exactly `to`).
/// Zoom moves on a log scale (doubling feels the same at any zoom); a long pause between frames
/// counts as a tenth of a second at most.
pub fn step(cur: Look, to: Look, dt: f32, w: f32, h: f32) -> (Look, bool) {
    let z = cur.zoom;
    if !(z > 0.0 && to.zoom > 0.0 && cur.cx.is_finite() && cur.cy.is_finite() && to.cx.is_finite() && to.cy.is_finite()) {
        return (to, true);
    }
    // How far, on screen.
    let (dx, dy) = ((to.cx - cur.cx) * z, (to.cy - cur.cy) * z);
    if dx.abs() > JUMP_SCREENS * w.max(1.0) || dy.abs() > JUMP_SCREENS * h.max(1.0) || (to.zoom / z).ln().abs() > 2.0 {
        return (to, true);
    }
    let k = 1.0 - (-dt.clamp(0.0, 0.1) / TAU).exp();
    let zoom = (z.ln() + (to.zoom.ln() - z.ln()) * k).exp();
    let next = Look { cx: cur.cx + (to.cx - cur.cx) * k, cy: cur.cy + (to.cy - cur.cy) * k, zoom };
    let there = ((to.cx - next.cx) * zoom).abs() < 0.5 && ((to.cy - next.cy) * zoom).abs() < 0.5 && (to.zoom / zoom).ln().abs() < 1e-3;
    if there { (to, true) } else { (next, false) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f32 = 1.0 / 60.0;

    fn run(mut cur: Look, to: Look, frames: usize) -> (Look, bool, Vec<Look>) {
        let mut seen = Vec::new();
        for _ in 0..frames {
            let (next, there) = step(cur, to, FRAME, 1200.0, 800.0);
            seen.push(next);
            cur = next;
            if there {
                return (cur, true, seen);
            }
        }
        (cur, false, seen)
    }

    #[test]
    fn it_eases_there_without_overshooting_and_arrives_exactly() {
        let from = Look { cx: 300.0, cy: 400.0, zoom: 1.0 };
        let to = Look { cx: 420.0, cy: 900.0, zoom: 1.5 };
        let (end, there, seen) = run(from, to, 120);
        assert!(there && end == to, "{end:?}");
        assert!(seen.len() > 10 && seen.len() < 60, "smooth but quick: {} frames", seen.len());
        // Every frame closer, never past it.
        for w in seen.windows(2) {
            assert!(w[1].cy >= w[0].cy && w[1].cy <= to.cy && w[1].zoom >= w[0].zoom && w[1].zoom <= to.zoom, "{w:?}");
        }
        // The first frame moves a little, not all the way (no jump).
        assert!(seen[0].cy - from.cy < (to.cy - from.cy) * 0.3, "{:?}", seen[0]);
    }

    #[test]
    fn a_new_place_on_the_way_changes_where_it_goes_without_a_jolt() {
        let from = Look { cx: 0.0, cy: 0.0, zoom: 1.0 };
        let (mid, _, _) = run(from, Look { cx: 0.0, cy: 600.0, zoom: 1.0 }, 6);
        // Updates ten times a second: the view keeps moving the same way, a little each frame.
        let to = Look { cx: 0.0, cy: 700.0, zoom: 1.0 };
        let (next, there) = step(mid, to, FRAME, 1200.0, 800.0);
        assert!(!there && next.cy > mid.cy && next.cy - mid.cy < 150.0, "{mid:?} → {next:?}");
    }

    #[test]
    fn far_away_or_nonsense_it_jumps() {
        let from = Look { cx: 0.0, cy: 0.0, zoom: 1.0 };
        let far = Look { cx: 0.0, cy: 5000.0, zoom: 1.0 };
        assert_eq!(step(from, far, FRAME, 1200.0, 800.0), (far, true));
        let zoomed = Look { cx: 0.0, cy: 0.0, zoom: 9.0 };
        assert_eq!(step(from, zoomed, FRAME, 1200.0, 800.0), (zoomed, true));
        let bad = Look { cx: f32::NAN, cy: 0.0, zoom: 1.0 };
        assert!(step(bad, from, FRAME, 1200.0, 800.0).1);
        // No time passed: nowhere yet; a long pause counts as a tenth of a second.
        let near = Look { cx: 0.0, cy: 300.0, zoom: 1.0 };
        assert_eq!(step(from, near, 0.0, 1200.0, 800.0).0, from);
        let (after, _) = step(from, near, 5.0, 1200.0, 800.0);
        assert!(after.cy > 150.0 && after.cy < 220.0, "{after:?}");
    }
}
