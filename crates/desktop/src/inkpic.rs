//! Ink drawn on the CPU into a small picture (the outline's page pictures, the split's page
//! strip, library covers).
//!
//! As meshes, a page picture 18 px wide still sent every stroke of the page to the GPU — tiny
//! triangles that cost as much as big ones, each picture in layers of its own (with the
//! triangle antialiasing's extra passes): an outline full of pictures made every frame of the
//! window several times slower on a weak GPU. A picture is drawn once into pixels instead and
//! shown as an image from then on (one quad), again only after its page changed.

use std::cell::Cell;
use std::time::{Duration, Instant};

use iced::advanced::image;
use n0te_core::ink::{self, Brush, InkPoint, KIND_PENCIL};

use crate::pages::{PENCIL_ALPHA, argb, decimate};

/// How long drawing pictures may take per frame; the rest follow in the next frames.
pub const BUDGET: Duration = Duration::from_millis(5);

/// Pixels per logical pixel the pictures are drawn with (sharp on screens scaled up to 2×; on
/// others the GPU shrinks them smoothly).
pub const DENSITY: f32 = 2.0;

thread_local! {
    /// Until when pictures may still be drawn in this frame (set as a frame begins).
    static DEADLINE: Cell<Option<Instant>> = const { Cell::new(None) };
    /// The frame that set it (the instant its redraw was asked for).
    static FRAME: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// A frame begins (`at`: its redraw request): pictures get [`BUDGET`] from now.
pub fn frame_begins(at: Instant) {
    if FRAME.get() != Some(at) {
        FRAME.set(Some(at));
        DEADLINE.set(Some(Instant::now() + BUDGET));
    }
}

/// Whether there is time left in this frame to draw a picture. Before any frame said when it
/// began (a frame drawn without a redraw event), there is.
pub fn time_left() -> bool {
    DEADLINE.get().is_none_or(|d| Instant::now() < d)
}

/// The ink `strokes` (page-local points) of an area `w` × `h` page points drawn into a picture
/// `pw` × `ph` pixels, transparent where there is no ink. None if there is nothing to draw.
pub fn ink_picture<'a>(strokes: impl IntoIterator<Item = (&'a [InkPoint], &'a Brush)>, w: f32, h: f32, pw: u32, ph: u32) -> Option<image::Handle> {
    if w <= 0.0 || h <= 0.0 || pw == 0 || ph == 0 {
        return None;
    }
    let mut pix = tiny_skia::Pixmap::new(pw, ph)?;
    let (sx, sy) = (pw as f32 / w, ph as f32 / h);
    let transform = tiny_skia::Transform::from_scale(sx, sy);
    if !paint_strokes(&mut pix, strokes, transform, sx.max(sy)) {
        return None;
    }
    // iced takes straight (not premultiplied) RGBA.
    let mut rgba = Vec::with_capacity(pix.data().len());
    for p in pix.pixels() {
        let c = p.demultiply();
        rgba.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    Some(image::Handle::from_rgba(pw, ph, rgba))
}

/// Paints `strokes` (page points) into `pix` through `transform` (page points to pixels,
/// `px_per_pt` of them per point): ink as on the page (pencils in three bands), lines thinner
/// than a pixel as faint hairlines. Whether anything was painted.
pub fn paint_strokes<'a>(pix: &mut tiny_skia::Pixmap, strokes: impl IntoIterator<Item = (&'a [InkPoint], &'a Brush)>, transform: tiny_skia::Transform, px_per_pt: f32) -> bool {
    let (sx, sy) = (px_per_pt, px_per_pt);
    // Samples closer than half a pixel add nothing at this size.
    let tol = 0.5 / sx.max(sy);
    let mut paint = tiny_skia::Paint { anti_alias: true, ..Default::default() };
    let mut drawn = false;
    let fill = |pix: &mut tiny_skia::Pixmap, paint: &mut tiny_skia::Paint, poly: &[f32], c: iced::Color| -> bool {
        if poly.len() < 6 || c.a <= 0.0 {
            return false;
        }
        let mut pb = tiny_skia::PathBuilder::with_capacity(poly.len() / 2 + 1, poly.len() / 2 + 1);
        pb.move_to(poly[0], poly[1]);
        for p in poly[2..].chunks_exact(2) {
            pb.line_to(p[0], p[1]);
        }
        pb.close();
        let Some(path) = pb.finish() else { return false };
        paint.set_color(tiny_skia::Color::from_rgba(c.r, c.g, c.b, c.a.clamp(0.0, 1.0)).unwrap_or(tiny_skia::Color::BLACK));
        pix.fill_path(&path, paint, tiny_skia::FillRule::Winding, transform, None);
        true
    };
    let mut buf = Vec::new();
    let hairline = tiny_skia::Stroke { width: 0.0, ..Default::default() };
    for (points, brush) in strokes {
        let pts = decimate(points, tol, &mut buf);
        let base = argb(brush.color);
        // Thinner than a pixel here (handwriting at picture sizes): a line of one pixel, as
        // faint as the ink covers it — far quicker than its outline and the same to the eye.
        let px_wide = brush.width * sx.max(sy);
        if px_wide < 1.0 && pts.len() >= 2 && brush.base_kind() != ink::KIND_FILL {
            let mut pb = tiny_skia::PathBuilder::with_capacity(pts.len(), pts.len());
            pb.move_to(pts[0].x, pts[0].y);
            for p in &pts[1..] {
                pb.line_to(p.x, p.y);
            }
            if let Some(path) = pb.finish() {
                let a = base.a * px_wide.clamp(0.2, 1.0) * if brush.kind == KIND_PENCIL { 0.85 } else { 1.0 };
                paint.set_color(tiny_skia::Color::from_rgba(base.r, base.g, base.b, a.clamp(0.0, 1.0)).unwrap_or(tiny_skia::Color::BLACK));
                pix.stroke_path(&path, &paint, &hairline, transform, None);
                drawn |= a > 0.0;
            }
            continue;
        }
        if brush.kind == KIND_PENCIL {
            // Three translucent bands like the page view (without the grain).
            drawn |= fill(&mut *pix, &mut paint, &ink::outline(pts, brush), iced::Color { a: base.a * PENCIL_ALPHA[0], ..base });
            for (i, b) in ink::pencil_layer_brushes(brush).iter().enumerate() {
                drawn |= fill(&mut *pix, &mut paint, &ink::outline(pts, b), iced::Color { a: base.a * PENCIL_ALPHA[i + 1], ..base });
            }
        } else {
            drawn |= fill(&mut *pix, &mut paint, &ink::outline(pts, brush), base);
        }
    }
    drawn
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(y: f32) -> Vec<InkPoint> {
        (0..30).map(|i| InkPoint { x: 10.0 + i as f32 * 6.0, y, pressure: 0.5, t_ms: i * 8 }).collect()
    }

    fn pixels(h: &image::Handle) -> (u32, u32, Vec<u8>) {
        match h {
            image::Handle::Rgba { width, height, pixels, .. } => (*width, *height, pixels.to_vec()),
            _ => panic!("an RGBA picture"),
        }
    }

    #[test]
    fn ink_shows_where_it_is_and_nothing_elsewhere() {
        let brush = Brush { width: 4.0, thinning: 0.0, color: 0xFF11_2233, kind: 0 };
        let a = line(50.0);
        let pic = ink_picture([(a.as_slice(), &brush)], 200.0, 200.0, 100, 100).expect("a picture");
        let (w, h, px) = pixels(&pic);
        assert_eq!((w, h), (100, 100));
        let at = |x: u32, y: u32| &px[((y * w + x) * 4) as usize..((y * w + x) * 4 + 4) as usize];
        // The stroke runs along y = 50 pt = 25 px from x = 10 pt to 184 pt (5 to 92 px).
        let on = at(50, 25);
        assert!(on[3] > 200, "ink is opaque on the stroke: {on:?}");
        assert_eq!(&on[..3], &[0x11, 0x22, 0x33], "in the ink's colour");
        assert_eq!(at(50, 60)[3], 0, "nothing off the stroke");
        assert_eq!(at(98, 25)[3], 0, "nothing past its end");
    }

    #[test]
    fn thin_ink_at_a_small_size_still_shows() {
        // A fine pen on a page drawn 10× smaller: well under a pixel wide.
        let brush = Brush { width: 1.6, thinning: 0.6, color: 0xFF00_0000, kind: 0 };
        let a = line(50.0);
        let pic = ink_picture([(a.as_slice(), &brush)], 200.0, 200.0, 20, 20).expect("a picture");
        let (w, _, px) = pixels(&pic);
        let row: Vec<u8> = (0..w).map(|x| px[((5 * w + x) * 4 + 3) as usize]).collect();
        assert!(row[4..9].iter().all(|&a| a > 0), "a faint line along the stroke: {row:?}");
        let off: Vec<u8> = (0..w).map(|x| px[((15 * w + x) * 4 + 3) as usize]).collect();
        assert!(off.iter().all(|&a| a == 0), "nothing elsewhere: {off:?}");
    }

    #[test]
    fn nothing_to_draw_gives_no_picture() {
        let brush = Brush { width: 4.0, thinning: 0.0, color: 0xFF00_0000, kind: 0 };
        assert!(ink_picture(std::iter::empty::<(&[InkPoint], &Brush)>(), 200.0, 200.0, 50, 50).is_none());
        let a = line(50.0);
        assert!(ink_picture([(a.as_slice(), &brush)], 200.0, 200.0, 0, 50).is_none());
        let clear = Brush { color: 0x0000_0000, ..brush };
        assert!(ink_picture([(a.as_slice(), &clear)], 200.0, 200.0, 50, 50).is_none(), "invisible ink draws nothing");
    }

    #[test]
    fn a_frame_has_a_budget_for_pictures() {
        let t = Instant::now();
        frame_begins(t);
        assert!(time_left());
        // The same frame again does not renew it.
        DEADLINE.set(Some(Instant::now() - Duration::from_millis(1)));
        frame_begins(t);
        assert!(!time_left());
        frame_begins(t + Duration::from_millis(16));
        assert!(time_left(), "a new frame has time again");
    }
}
