//! Cut-outs ("Ausschnitt"), as the Android app makes them: a part of one page rendered fresh at
//! up to 8 px per point whatever the zoom — the PDF straight from the PDF engine at that
//! resolution, then pictures, graphs, tapes and ink on top. Text boxes are left out (there is no
//! text rasterizer on the CPU here). Made on a worker thread; the picture becomes a JPEG for
//! n0te's own paste, a PNG for the system clipboard and "Als Bild speichern".

use std::sync::Arc;

use n0te_core::ink::{Brush, InkPoint, Rect};
use n0te_core::notebook::Band;
use n0te_core::turn::Turned;

/// What a cut-out shows: the region (page points), its scale (px per point) and what lies there.
pub struct Job {
    pub region: Rect,
    pub scale: f32,
    /// Strokes, fills and graphs as ink, bottom to top.
    pub strokes: Vec<(Vec<InkPoint>, Brush)>,
    /// Pictures (their box as it lies, their JPEG or PNG bytes), bottom to top.
    pub images: Vec<(Turned, Vec<u8>)>,
    /// Tapes: corners (x, y pairs) and colour; drawn covering.
    pub tapes: Vec<([f32; 8], u32)>,
    pub pdf: Option<PdfPart>,
}

/// A PDF page's background: the page (turned `turns` times, `width` × `base` points as it lies,
/// without inserted space) and how it lies on the page (its bands).
pub struct PdfPart {
    pub pdf: Arc<crate::pdf::Pdf>,
    pub blob: String,
    pub page: u32,
    pub turns: u8,
    pub width: f32,
    pub base: f32,
    pub bands: Vec<Band>,
}

/// A rendered cut-out: its pixels (premultiplied, opaque) and its size in page points.
pub struct Picture {
    pub pixmap: tiny_skia::Pixmap,
    pub w_pt: f32,
    pub h_pt: f32,
}

/// The scale for a `w` × `h` region: up to 8 px per point, at most 4096 px a side and 14
/// megapixels (as on the Android tablet), at least 1.
pub fn scale_for(w: f32, h: f32) -> f32 {
    let (w, h) = (w.max(1.0), h.max(1.0));
    8f32.min(4096.0 / w.max(h)).min((14_000_000.0 / (w * h)).sqrt()).max(1.0)
}

/// Renders a cut-out (blocks on the PDF worker: call it off the UI thread).
pub fn render(job: Job) -> Result<Picture, String> {
    let r = job.region;
    let s = job.scale;
    let (pw, ph) = ((r.width() * s).round().max(1.0) as u32, (r.height() * s).round().max(1.0) as u32);
    let mut pix = tiny_skia::Pixmap::new(pw, ph).ok_or_else(|| "zu groß".to_string())?;
    pix.fill(tiny_skia::Color::WHITE);
    if let Some(p) = &job.pdf {
        draw_pdf(&mut pix, p, r, s);
    }
    // Page points → pixels of the cut-out.
    let t = tiny_skia::Transform::from_translate(-r.x0, -r.y0).post_scale(s, s);
    for (b, bytes) in &job.images {
        let Some(img) = decode(bytes) else { continue };
        let (iw, ih) = (img.width() as f32, img.height() as f32);
        let (cx, cy) = b.middle();
        // The picture's pixels onto its box, turned about its middle.
        let place = tiny_skia::Transform::from_translate(-iw / 2.0, -ih / 2.0)
            .post_scale(b.w / iw, b.h / ih)
            .post_rotate(b.angle.to_degrees())
            .post_translate(cx, cy)
            .post_concat(t);
        pix.draw_pixmap(0, 0, img.as_ref(), &tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() }, place, None);
    }
    let mut paint = tiny_skia::Paint { anti_alias: true, ..Default::default() };
    for (c, color) in &job.tapes {
        let mut pb = tiny_skia::PathBuilder::new();
        pb.move_to(c[0], c[1]);
        for k in 1..4 {
            pb.line_to(c[2 * k], c[2 * k + 1]);
        }
        pb.close();
        if let Some(path) = pb.finish() {
            let a = crate::pages::argb(*color | 0xFF00_0000);
            paint.set_color(tiny_skia::Color::from_rgba(a.r, a.g, a.b, 1.0).unwrap_or(tiny_skia::Color::BLACK));
            pix.fill_path(&path, &paint, tiny_skia::FillRule::Winding, t, None);
        }
    }
    crate::inkpic::paint_strokes(&mut pix, job.strokes.iter().map(|(p, b)| (p.as_slice(), b)), t, s);
    Ok(Picture { pixmap: pix, w_pt: r.width(), h_pt: r.height() })
}

/// The PDF where the region shows it, band by band (inserted space splits it), each piece
/// rendered by the PDF engine at the cut-out's scale.
fn draw_pdf(pix: &mut tiny_skia::Pixmap, p: &PdfPart, r: Rect, s: f32) {
    let full = n0te_pdf::page_pixels(n0te_pdf::PageSize { width: p.width, height: p.base }, s);
    for b in &p.bands {
        let (top, bottom) = (r.y0.max(b.dst), r.y1.min(b.dst + b.len));
        if bottom <= top {
            continue;
        }
        // The piece on the PDF page as it lies (turned, without inserted space), in its pixels.
        let (qx0, qx1) = (r.x0.max(0.0), r.x1.min(p.width));
        let (qy0, qy1) = (top - b.dst + b.src, bottom - b.dst + b.src);
        if qx1 <= qx0 {
            continue;
        }
        let x = ((qx0 * s).floor() as u32).min(full.0.saturating_sub(1));
        let y = ((qy0 * s).floor() as u32).min(full.1.saturating_sub(1));
        let w = ((qx1 * s).ceil() as u32).min(full.0).saturating_sub(x).max(1);
        let h = ((qy1 * s).ceil() as u32).min(full.1).saturating_sub(y).max(1);
        let Ok(rgba) = p.pdf.render_turned(&p.blob, p.page, p.turns, s, n0te_pdf::Tile { x, y, width: w, height: h }) else { continue };
        let Some(size) = tiny_skia::IntSize::from_wh(rgba.width, rgba.height) else { continue };
        // Opaque paper: straight and premultiplied RGBA are the same.
        let Some(tile) = tiny_skia::Pixmap::from_vec(rgba.data, size) else { continue };
        let at_x = x as f32 - r.x0 * s;
        let at_y = y as f32 + (b.dst - b.src - r.y0) * s;
        let clip = tiny_skia::Rect::from_xywh(0.0, (top - r.y0) * s, pix.width() as f32, (bottom - top) * s);
        let mask = clip.and_then(|c| {
            let mut m = tiny_skia::Mask::new(pix.width(), pix.height())?;
            m.fill_path(&tiny_skia::PathBuilder::from_rect(c), tiny_skia::FillRule::Winding, false, tiny_skia::Transform::identity());
            Some(m)
        });
        pix.draw_pixmap(0, 0, tile.as_ref(), &tiny_skia::PixmapPaint::default(), tiny_skia::Transform::from_translate(at_x, at_y), mask.as_ref());
    }
}

/// A picture's bytes decoded (PNG or JPEG), premultiplied.
fn decode(bytes: &[u8]) -> Option<tiny_skia::Pixmap> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        return tiny_skia::Pixmap::decode_png(bytes).ok();
    }
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg).ok()?.to_rgba8();
    let size = tiny_skia::IntSize::from_wh(img.width(), img.height())?;
    tiny_skia::Pixmap::from_vec(img.into_raw(), size)
}

impl Picture {
    /// Straight RGBA (opaque: the same as its pixels).
    pub fn rgba(&self) -> Vec<u8> {
        self.pixmap.data().to_vec()
    }

    /// As PNG (the system clipboard, "Als Bild speichern").
    pub fn png(&self) -> Result<Vec<u8>, String> {
        self.pixmap.encode_png().map_err(|e| e.to_string())
    }

    /// As JPEG (n0te's own paste: pictures on pages are JPEG, so the PDF export takes them).
    pub fn jpeg(&self, quality: u8) -> Result<Vec<u8>, String> {
        let rgb: Vec<u8> = self.pixmap.data().chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality).encode(&rgb, self.pixmap.width(), self.pixmap.height(), image::ExtendedColorType::Rgb8).map_err(|e| e.to_string())?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_keeps_cut_outs_within_bounds() {
        assert_eq!(scale_for(100.0, 50.0), 8.0, "small: 8 px per point");
        assert!((scale_for(595.0, 842.0) * 842.0) <= 4096.5, "a whole page at most 4096 px tall");
        let s = scale_for(3000.0, 3000.0);
        assert!(s >= 1.0 && 3000.0 * s <= 4096.5);
    }

    #[test]
    fn ink_and_tapes_land_in_the_picture_on_white() {
        let line: Vec<InkPoint> = (0..20).map(|i| InkPoint { x: 10.0 + i as f32 * 4.0, y: 20.0, pressure: 0.5, t_ms: i * 8 }).collect();
        let brush = Brush { width: 3.0, thinning: 0.0, color: 0xFF00_0000, kind: 0 };
        let job = Job { region: Rect::new(0.0, 0.0, 100.0, 60.0), scale: 2.0, strokes: vec![(line, brush)], images: Vec::new(), tapes: vec![([0.0, 40.0, 100.0, 40.0, 100.0, 60.0, 0.0, 60.0], 0xFFFF_0000)], pdf: None };
        let p = render(job).unwrap();
        assert_eq!((p.pixmap.width(), p.pixmap.height()), (200, 120));
        let px = |x: u32, y: u32| p.pixmap.pixel(x, y).map(|c| (c.red(), c.green(), c.blue())).unwrap();
        assert_eq!(px(5, 5), (255, 255, 255), "paper is white");
        assert!(px(100, 40).0 < 60, "the line is dark: {:?}", px(100, 40));
        assert_eq!(px(100, 110), (255, 0, 0), "the tape covers");
        assert!(p.png().unwrap().starts_with(&[0x89, b'P', b'N', b'G']));
        assert!(p.jpeg(90).unwrap().starts_with(&[0xFF, 0xD8]));
    }
}
