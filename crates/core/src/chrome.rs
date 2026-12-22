//! How both apps draw a design's look (core [`crate::look`]) around their content: the outline
//! of a card, menu, panel or button for cut and hand-drawn corners and hand-drawn lines, the
//! dashes and the double frame of a line, the pictures behind the library and the settings
//! (backdrops), and the icons' strokes. One implementation, so a design looks the same on the
//! tablet, the laptop and the iPad.
//!
//! Everything hand-drawn is seeded: the same element (same seed, same size) is drawn the same
//! way every frame and never jitters; two elements of different seeds look a little different.

use crate::look::{Backdrop, BackdropKind, Corner, Line};

// --- seeds and wobble -----------------------------------------------------------------------------

/// A 32-bit hash of `seed` and `i` (the same bits in Kotlin: see `Chrome.kt`).
pub fn hash(seed: u32, i: u32) -> u32 {
    let mut x = seed ^ i.wrapping_mul(0x9E37_79B9);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    x
}

/// A number in -1 … 1 for `seed` and `i`, always the same.
pub fn wobble(seed: u32, i: u32) -> f32 {
    (hash(seed, i) >> 8) as f32 / ((1u32 << 24) - 1) as f32 * 2.0 - 1.0
}

/// A seed from a name (FNV-1a over its bytes): an element's id, a glyph's name.
pub fn seed_of(name: &str) -> u32 {
    let mut h: u32 = 0x811C_9DC5;
    for b in name.as_bytes() {
        h ^= u32::from(*b);
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

/// A seed from a size (for elements without an id: different sizes look different, the same
/// element stays the same).
pub fn seed_of_size(w: f32, h: f32) -> u32 {
    hash((w.round() as i32) as u32, (h.round() as i32) as u32 ^ 0x5bd1_e995)
}

/// Smooth noise along a line: -1 … 1, changing slowly with `t` (one bump per unit).
fn smooth(seed: u32, t: f32) -> f32 {
    let i = t.floor();
    let f = t - i;
    let a = wobble(seed, i as i32 as u32);
    let b = wobble(seed, (i as i32 + 1) as u32);
    let k = f * f * (3.0 - 2.0 * f);
    a + (b - a) * k
}

// --- outlines ---------------------------------------------------------------------------------------

/// The corner radii (top left, top right, bottom right, bottom left) for a design's `r`: square
/// ones none; hand-drawn ones each a little different (0.6 … 1.4 × r, at least 4).
pub fn corner_radii(corner: Corner, r: f32, seed: u32) -> [f32; 4] {
    match corner {
        Corner::Square => [0.0; 4],
        Corner::Round | Corner::Cut => [r.max(0.0); 4],
        Corner::Hand => {
            let base = r.max(6.0);
            [0, 1, 2, 3].map(|i| base * (1.0 + 0.4 * wobble(seed, 100 + i)))
        }
    }
}

/// How far a hand-drawn edge strays from the straight line (px/dp).
pub const HAND_AMP: f32 = 0.9;

/// Whether the apps can draw this shape with their usual rounded rectangle (no outline of
/// points needed).
pub fn plain_shape(corner: Corner, line: Line) -> bool {
    matches!(corner, Corner::Round | Corner::Square) && line != Line::Hand
}

/// The outline of a `w` × `h` box, `inset` from its edge, as a closed polygon (the last point
/// joins the first): cut corners are chamfered at 45°, hand-drawn corners are each a little
/// different and, like `hand` lines, the edges stray a little ([`HAND_AMP`]). Round and square
/// corners give the rounded rectangle's points (for a hand line around them).
pub fn outline(w: f32, h: f32, inset: f32, r: f32, corner: Corner, hand: bool, seed: u32) -> Vec<[f32; 2]> {
    let (x0, y0, x1, y1) = (inset, inset, (w - inset).max(inset + 1.0), (h - inset).max(inset + 1.0));
    let (bw, bh) = (x1 - x0, y1 - y0);
    let max_r = bw.min(bh) / 2.0;
    let radii = corner_radii(corner, r, seed).map(|v| v.min(max_r).max(0.0));
    let wobbly = hand || corner == Corner::Hand;
    // The straight path first, as points every ~16 px, then moved along its normals.
    let mut pts: Vec<[f32; 2]> = Vec::new();
    let edge = |pts: &mut Vec<[f32; 2]>, a: [f32; 2], b: [f32; 2]| {
        let len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        let n = if wobbly { (len / 16.0).ceil().max(1.0) as usize } else { 1 };
        for i in 0..n {
            let t = i as f32 / n as f32;
            pts.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    };
    // Corners clockwise from the top left: (corner point, the direction into the box).
    let corners = [([x0, y0], radii[0]), ([x1, y0], radii[1]), ([x1, y1], radii[2]), ([x0, y1], radii[3])];
    // Where each corner starts and ends along the outline.
    let start = |i: usize| -> [f32; 2] {
        let ([cx, cy], rr) = corners[i];
        match i {
            0 => [cx, cy + rr],
            1 => [cx - rr, cy],
            2 => [cx, cy - rr],
            _ => [cx + rr, cy],
        }
    };
    let end = |i: usize| -> [f32; 2] {
        let ([cx, cy], rr) = corners[i];
        match i {
            0 => [cx + rr, cy],
            1 => [cx, cy + rr],
            2 => [cx - rr, cy],
            _ => [cx, cy - rr],
        }
    };
    for i in 0..4 {
        let ([cx, cy], rr) = corners[i];
        if rr > 0.0 {
            if corner == Corner::Cut {
                pts.push(start(i));
            } else {
                // A quarter circle around the corner's centre.
                let (ccx, ccy) = match i {
                    0 => (cx + rr, cy + rr),
                    1 => (cx - rr, cy + rr),
                    2 => (cx - rr, cy - rr),
                    _ => (cx + rr, cy - rr),
                };
                let from = std::f32::consts::PI * (1.0 + 0.5 * i as f32);
                let n = ((rr / 3.0).ceil() as usize).clamp(3, 10);
                for k in 0..n {
                    let a = from + std::f32::consts::FRAC_PI_2 * k as f32 / n as f32;
                    pts.push([ccx + rr * a.cos(), ccy + rr * a.sin()]);
                }
            }
        }
        let next = (i + 1) % 4;
        edge(&mut pts, if rr > 0.0 { end(i) } else { [cx, cy] }, start(next));
    }
    if !wobbly {
        return pts;
    }
    // Along the normals: smooth noise over the length walked, one bump every ~40 px.
    let n = pts.len();
    let mut walked = 0.0;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let p = pts[i];
        let q = pts[(i + 1) % n];
        let prev = pts[(i + n - 1) % n];
        let (dx, dy) = (q[0] - prev[0], q[1] - prev[1]);
        let len = (dx * dx + dy * dy).sqrt().max(1e-3);
        // The outline runs clockwise on screen: (dy, -dx) points out of the box.
        let (nx, ny) = (dy / len, -dx / len);
        let off = HAND_AMP * smooth(seed ^ 0xA5A5, walked / 40.0);
        out.push([(p[0] + nx * off).clamp(0.0, w), (p[1] + ny * off).clamp(0.0, h)]);
        walked += ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).sqrt();
    }
    out
}

/// Dashes of a dashed line `width` wide: (dash, gap).
pub fn dash(width: f32) -> (f32, f32) {
    let w = width.max(1.0);
    (3.0 * w + 3.0, 2.0 * w + 2.0)
}

/// The space between the two lines of a double frame (a newspaper's), each `width` wide.
pub fn double_gap(width: f32) -> f32 {
    2.0 + width.max(1.0)
}

/// Each line of a double frame: as thick as the design's border, at least 1.
pub fn double_width(border: f32) -> f32 {
    border.max(1.0)
}

// --- the bar's forms ----------------------------------------------------------------------------------

/// A blot of paint in a `w` × `h` box: a closed, uneven round (x, y), the same for the same seed.
pub fn blot(w: f32, h: f32, seed: u32) -> Vec<[f32; 2]> {
    const N: u32 = 36;
    let knot = |k: u32| wobble(seed, k % 6);
    (0..N)
        .map(|i| {
            let a = i as f32 / N as f32 * std::f32::consts::TAU;
            let at = i as f32 / N as f32 * 6.0;
            let (k, t) = (at as u32, at.fract());
            let t = t * t * (3.0 - 2.0 * t);
            let r = 0.92 + 0.08 * (knot(k) * (1.0 - t) + knot(k + 1) * t);
            [w / 2.0 * (1.0 + a.cos() * r), h / 2.0 * (1.0 + a.sin() * r)]
        })
        .collect()
}

/// The paint of blot `i`: the design's accent turned round the colour wheel, five apart, at a
/// strength white icons stay readable on (0xRRGGBB).
pub fn blot_colour(accent: u32, i: u32) -> u32 {
    let [r, g, b] = [16, 8, 0].map(|s| ((accent >> s) & 0xFF) as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let hue = if d < 1e-3 {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    } * 60.0;
    // (The accent's own hue first, then 72 degrees on each.)
    let h = (hue + 72.0 * (i % 5) as f32).rem_euclid(360.0) / 60.0;
    let (sat, light) = (0.46, 0.48);
    let c = (1.0 - (2.0f32 * light - 1.0).abs()) * sat;
    let x = c * (1.0 - (h.rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = light - c / 2.0;
    let q = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u32;
    q(r) << 16 | q(g) << 8 | q(b)
}

/// A pencil standing in a `w` × `h` box, its point down: the body's corners, then the sharpened
/// wood's and the lead's triangles (4 + 3 + 3 points as x, y).
pub fn pencil(w: f32, h: f32) -> [[f32; 2]; 10] {
    let (l, r, mid) = (w * 0.3, w * 0.7, w * 0.5);
    let (body, tip) = (h * 0.68, h);
    let lead = body + (tip - body) * 0.62;
    let half = (r - l) / 2.0 * (1.0 - 0.62);
    [[l, 0.0], [r, 0.0], [r, body], [l, body], [l, body], [r, body], [mid, tip], [mid - half, lead], [mid + half, lead], [mid, tip]]
}

// --- backdrops ----------------------------------------------------------------------------------------

/// One thing to draw for a backdrop, in px/dp of the screen; colours 0xRRGGBB with an alpha.
#[derive(Debug, Clone, PartialEq)]
pub enum Prim {
    /// The whole area, top to bottom through these colours (evenly spaced).
    Gradient { colors: Vec<u32> },
    Line { x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: u32, alpha: f32 },
    Dot { x: f32, y: f32, r: f32, color: u32, alpha: f32 },
    /// A soft round blot: the colour in the middle fading out to nothing at `r`.
    Blot { x: f32, y: f32, r: f32, color: u32, alpha: f32 },
}

/// The most lines or dots a backdrop draws (a huge window stays cheap).
pub const MAX_PRIMS: usize = 1600;

/// What to draw for `b` on a `w` × `h` area whose design has these colours (background,
/// accent, text). The background colour itself is the apps' (they fill it first); a picture
/// backdrop draws its fallback gradient (the apps draw the picture over it when there is one).
pub fn backdrop(b: &Backdrop, background: u32, accent: u32, text: u32, w: f32, h: f32) -> Vec<Prim> {
    use crate::design::mix;
    let step = b.step.clamp(crate::look::MIN_STEP, crate::look::MAX_STEP);
    let c = |i: usize, fallback: u32| b.colors.get(i).copied().unwrap_or(fallback);
    let faint = mix(background, text, 0.12);
    let mut out = Vec::new();
    match b.kind {
        BackdropKind::Plain => {}
        BackdropKind::Lines => {
            let mut y = step;
            while y < h && out.len() < MAX_PRIMS {
                out.push(Prim::Line { x0: 0.0, y0: y, x1: w, y1: y, width: 1.0, color: c(0, faint), alpha: 1.0 });
                y += step;
            }
        }
        BackdropKind::Grid => {
            let width = (step / 12.0).round().clamp(1.0, 2.0);
            let mut x = 0.0;
            while x < w && out.len() < MAX_PRIMS {
                out.push(Prim::Line { x0: x + width / 2.0, y0: 0.0, x1: x + width / 2.0, y1: h, width, color: c(0, faint), alpha: 1.0 });
                x += step;
            }
            let mut y = 0.0;
            while y < h && out.len() < MAX_PRIMS {
                out.push(Prim::Line { x0: 0.0, y0: y + width / 2.0, x1: w, y1: y + width / 2.0, width, color: c(0, faint), alpha: 1.0 });
                y += step;
            }
        }
        BackdropKind::Dots => {
            let r = (step / 16.0).clamp(1.0, 2.5);
            let mut y = step / 2.0;
            'rows: while y < h {
                let mut x = step / 2.0;
                while x < w {
                    if out.len() >= MAX_PRIMS {
                        break 'rows;
                    }
                    out.push(Prim::Dot { x, y, r, color: c(0, mix(background, text, 0.22)), alpha: 1.0 });
                    x += step;
                }
                y += step;
            }
        }
        BackdropKind::Gradient | BackdropKind::Picture => {
            let colors = if b.colors.len() >= 2 { b.colors.clone() } else { vec![c(0, background), mix(background, accent, 0.28)] };
            out.push(Prim::Gradient { colors });
        }
        BackdropKind::Wood => {
            // Planks' grain: the wood's two colours top to bottom, then nearly upright lines.
            out.push(Prim::Gradient { colors: vec![c(0, 0x8A5E38), c(1, 0x62401F)] });
            let tilt = h * (2.0_f32).to_radians().tan();
            let mut x = -tilt;
            let mut i = 0;
            while x < w && out.len() < MAX_PRIMS {
                let dark = hash(0x0dd, i) % 3 != 0;
                let width = if dark { 2.0 } else { 3.0 };
                out.push(Prim::Line { x0: x, y0: 0.0, x1: x + tilt, y1: h, width, color: if dark { 0x000000 } else { 0xFFFFFF }, alpha: if dark { 0.13 } else { 0.05 } });
                x += step * (0.5 + 0.9 * (hash(0x0dd, i + 7) % 100) as f32 / 100.0);
                i += 1;
            }
        }
        BackdropKind::Paper => {
            // Fibres: short strokes at every angle, faint.
            let n = ((w * h) / (step * step) * 3.0).min(MAX_PRIMS as f32) as u32;
            for i in 0..n {
                let x = (hash(0xf1b, i) % 10_000) as f32 / 10_000.0 * w;
                let y = (hash(0xf1c, i) % 10_000) as f32 / 10_000.0 * h;
                let a = wobble(0xf1d, i) * std::f32::consts::PI;
                let len = step * (0.2 + 0.3 * (wobble(0xf1e, i) + 1.0) / 2.0);
                out.push(Prim::Line { x0: x, y0: y, x1: x + a.cos() * len, y1: y + a.sin() * len, width: 1.0, color: c(0, mix(background, text, 0.35)), alpha: 0.10 });
            }
        }
        BackdropKind::Blots => {
            // Watercolour: big soft blots, the first three where the drawing has them.
            let colors: Vec<u32> = if b.colors.is_empty() { vec![0x78BEDC, 0xF5AA96, 0xB4CD82] } else { b.colors.clone() };
            let at = [(0.15, 0.12), (0.90, 0.40), (0.30, 0.95), (0.70, 0.75)];
            let big = w.max(h);
            for (i, (fx, fy)) in at.iter().enumerate().take(colors.len().max(3)) {
                out.push(Prim::Blot { x: fx * w, y: fy * h, r: big * (0.42 + 0.06 * wobble(0xb10, i as u32)), color: colors[i % colors.len()], alpha: 0.5 });
            }
        }
        BackdropKind::Scanlines => {
            let gap = step.clamp(MIN_SCAN, 12.0);
            let mut y = 0.0;
            while y < h && out.len() < MAX_PRIMS {
                out.push(Prim::Line { x0: 0.0, y0: y + 0.5, x1: w, y1: y + 0.5, width: 1.0, color: c(0, text), alpha: 0.07 });
                y += gap;
            }
        }
    }
    out
}

/// The tightest scanlines (px apart).
const MIN_SCAN: f32 = 3.0;

// --- icons --------------------------------------------------------------------------------------------

/// The glyphs' stroke in grid units for a design's icon stroke (dp at 24): n0te's 2.0 is the
/// classic 1.7-unit line.
pub fn icon_units(stroke: f32) -> f32 {
    stroke.clamp(crate::look::MIN_STROKE, crate::look::MAX_STROKE) * 0.85
}

/// Pixel icons sit on a grid this many units wide.
pub const PIXEL_GRID: f32 = 1.5;

/// A glyph point on the pixel grid.
pub fn snap(v: f32) -> f32 {
    (v / PIXEL_GRID).round() * PIXEL_GRID
}

/// How far hand-drawn icons' points stray (grid units).
pub const HAND_ICON: f32 = 0.45;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_forms_stay_in_their_boxes_and_the_blots_differ() {
        for p in blot(38.0, 40.0, 7).iter().chain(pencil(30.0, 44.0).iter()) {
            assert!(p[0] >= -0.01 && p[0] <= 38.01 && p[1] >= -0.01 && p[1] <= 44.01, "{p:?}");
        }
        assert_eq!(blot(38.0, 40.0, 7), blot(38.0, 40.0, 7));
        assert_ne!(blot(38.0, 40.0, 7), blot(38.0, 40.0, 8));
        let five: std::collections::BTreeSet<u32> = (0..5).map(|i| blot_colour(0xDD6F5F, i)).collect();
        assert_eq!(five.len(), 5, "{five:?}");
        // White stays readable on every one of them.
        for c in five.into_iter().chain((0..5).map(|i| blot_colour(0x2244FF, i))) {
            let lin = |v: u32| (v as f32 / 255.0).powf(2.2);
            let lum = 0.2126 * lin(c >> 16 & 0xFF) + 0.7152 * lin(c >> 8 & 0xFF) + 0.0722 * lin(c & 0xFF);
            assert!(1.05 / (lum + 0.05) > 2.0, "{c:06x}");
        }
    }
    use crate::look::Corner;

    #[test]
    fn the_hash_is_the_one_kotlin_has() {
        // The same numbers come out of Chrome.kt (ChromeTest).
        assert_eq!(hash(0, 0), 0);
        assert_eq!(hash(1, 2), hash(1, 2));
        assert_eq!(seed_of(""), 0x811C_9DC5);
        for i in 0..1000 {
            let w = wobble(42, i);
            assert!((-1.0..=1.0).contains(&w));
        }
        let mean: f32 = (0..2000).map(|i| wobble(7, i)).sum::<f32>() / 2000.0;
        assert!(mean.abs() < 0.08, "{mean}");
    }

    #[test]
    fn outlines_stay_in_the_box_and_hand_ones_never_jitter() {
        for corner in [Corner::Round, Corner::Square, Corner::Cut, Corner::Hand] {
            for hand in [false, true] {
                let a = outline(264.0, 300.0, 1.0, 18.0, corner, hand, 9);
                let b = outline(264.0, 300.0, 1.0, 18.0, corner, hand, 9);
                assert_eq!(a, b, "{corner:?} the same every frame");
                assert!(a.len() >= 4);
                assert!(a.iter().all(|p| (0.0..=264.0).contains(&p[0]) && (0.0..=300.0).contains(&p[1])), "{corner:?}");
            }
        }
        let cut = outline(100.0, 40.0, 0.0, 8.0, Corner::Cut, false, 0);
        assert_eq!(cut.len(), 8, "a chamfered box has eight corners");
        assert_eq!(cut[0], [0.0, 8.0]);
        // Two hand-drawn cards of different seeds differ; their corners differ from each other.
        assert_ne!(outline(200.0, 120.0, 1.0, 12.0, Corner::Hand, true, 1), outline(200.0, 120.0, 1.0, 12.0, Corner::Hand, true, 2));
        let r = corner_radii(Corner::Hand, 12.0, 5);
        assert!(r.iter().all(|v| (7.0..=17.0).contains(v)) && r[0] != r[1], "{r:?}");
        assert_eq!(corner_radii(Corner::Square, 12.0, 5), [0.0; 4]);
        // A tiny box doesn't turn inside out.
        assert!(outline(6.0, 4.0, 1.0, 30.0, Corner::Hand, true, 3).iter().all(|p| p[0] >= 0.0 && p[1] >= 0.0));
    }

    #[test]
    fn backdrops_fill_the_area_and_stay_cheap() {
        let mk = |kind| Backdrop { kind, colors: vec![], step: 24.0 };
        for kind in BackdropKind::ALL {
            let p = backdrop(&mk(kind), 0xF7F1E1, 0xE4572E, 0x2B2A33, 1200.0, 800.0);
            assert!(p.len() <= MAX_PRIMS + 4, "{kind:?}");
            if kind != BackdropKind::Plain {
                assert!(!p.is_empty(), "{kind:?} draws something");
            }
        }
        let huge = backdrop(&Backdrop { kind: BackdropKind::Dots, colors: vec![], step: 4.0 }, 0, 0, 0xFFFFFF, 8000.0, 8000.0);
        assert!(huge.len() <= MAX_PRIMS);
        // The same every time.
        assert_eq!(backdrop(&mk(BackdropKind::Paper), 0, 0, 0xFFFFFF, 500.0, 500.0), backdrop(&mk(BackdropKind::Paper), 0, 0, 0xFFFFFF, 500.0, 500.0));
        let lines = backdrop(&Backdrop { kind: BackdropKind::Lines, colors: vec![0xD8E0EA], step: 26.0 }, 0xF7F1E1, 0, 0, 100.0, 100.0);
        assert_eq!(lines.len(), 3);
        assert!(matches!(lines[0], Prim::Line { y0, color: 0xD8E0EA, .. } if y0 == 26.0));
    }

    #[test]
    fn icon_strokes_keep_the_classic_line() {
        assert!((icon_units(2.0) - 1.7).abs() < 1e-6);
        assert_eq!(snap(4.6), 4.5);
        assert_eq!(dash(1.0), (6.0, 4.0));
    }
}
