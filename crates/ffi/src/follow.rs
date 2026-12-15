//! Following another view smoothly (core `follow`): one animation frame at a time.

use n0te_core::follow::{self, Look};

/// One frame of following: from `cur` ([cx, cy, zoom]: the view's middle in content points and
/// its zoom) towards `to` (the same), `dt` seconds later, on a screen `w` × `h` px. Returns
/// [cx, cy, zoom, arrived (1 or 0)]; far away it jumps (arrived at once).
#[uniffi::export]
pub fn follow_step(cur: Vec<f32>, to: Vec<f32>, dt: f32, w: f32, h: f32) -> Vec<f32> {
    let look = |v: &[f32]| Look { cx: v.first().copied().unwrap_or(0.0), cy: v.get(1).copied().unwrap_or(0.0), zoom: v.get(2).copied().unwrap_or(1.0) };
    let (next, there) = follow::step(look(&cur), look(&to), dt, w, h);
    vec![next.cx, next.cy, next.zoom, if there { 1.0 } else { 0.0 }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_through_the_ffi_moves_part_of_the_way_and_far_jumps() {
        let r = follow_step(vec![0.0, 0.0, 1.0], vec![0.0, 400.0, 1.0], 1.0 / 60.0, 1200.0, 800.0);
        assert!(r[1] > 0.0 && r[1] < 200.0 && r[3] == 0.0, "{r:?}");
        let far = follow_step(vec![0.0, 0.0, 1.0], vec![0.0, 9000.0, 2.0], 1.0 / 60.0, 1200.0, 800.0);
        assert_eq!(far, vec![0.0, 9000.0, 2.0, 1.0]);
        // Short vectors don't panic.
        assert_eq!(follow_step(vec![], vec![], 0.1, 10.0, 10.0)[3], 1.0);
    }
}
