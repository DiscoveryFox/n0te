//! Cut-outs ("Ausschnitt"), as the Android app makes them: a part of one page rendered fresh at
//! up to 8 px per point whatever the zoom — the PDF straight from the PDF engine at that
//! resolution, then pictures, graphs, tapes, text boxes (plain lines, laid out by iced's text
//! engine) and ink on top. Made on a worker thread; the picture becomes a JPEG for n0te's own
//! paste, a PNG for the system clipboard and "Als Bild speichern".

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
    /// Text boxes (a text page's body too).
    pub texts: Vec<TextPiece>,
    pub pdf: Option<PdfPart>,
    /// The page's paper (its squares, lines or dots) under all of it; None: white.
    pub paper: Option<n0te_core::paper::Ruling>,
}

/// A text box on a cut-out: its top-left corner, width and letter size (page points), its angle
/// about that corner, its Markdown.
pub struct TextPiece {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub size: f32,
    pub angle: f32,
    pub text: String,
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
    // Page points → pixels of the cut-out.
    let t = tiny_skia::Transform::from_translate(-r.x0, -r.y0).post_scale(s, s);
    if let Some(paper) = &job.paper {
        draw_paper(&mut pix, paper, t, s);
    }
    if let Some(p) = &job.pdf {
        draw_pdf(&mut pix, p, r, s);
    }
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
    for tx in &job.texts {
        draw_text(&mut pix, tx, t, s);
    }
    crate::inkpic::paint_strokes(&mut pix, job.strokes.iter().map(|(p, b)| (p.as_slice(), b)), t, s);
    Ok(Picture { pixmap: pix, w_pt: r.width(), h_pt: r.height() })
}

/// The page's paper ruling (core `paper::ruling`) at the cut-out's scale: its lines at least a
/// pixel wide, so they show in a picture of any size.
fn draw_paper(pix: &mut tiny_skia::Pixmap, paper: &n0te_core::paper::Ruling, t: tiny_skia::Transform, s: f32) {
    use n0te_core::paper as pp;
    let colour = |argb: u32| {
        let c = crate::pages::argb(argb);
        tiny_skia::Color::from_rgba(c.r, c.g, c.b, c.a).unwrap_or(tiny_skia::Color::BLACK)
    };
    let mut paint = tiny_skia::Paint { anti_alias: true, ..Default::default() };
    for (lines, argb, w) in [(&paper.lines, pp::LINE_ARGB, pp::LINE_W), (&paper.margins, pp::MARGIN_ARGB, pp::MARGIN_W)] {
        let mut pb = tiny_skia::PathBuilder::new();
        for l in lines.iter() {
            pb.move_to(l[0], l[1]);
            pb.line_to(l[2], l[3]);
        }
        if let Some(path) = pb.finish() {
            paint.set_color(colour(argb));
            let stroke = tiny_skia::Stroke { width: w.max(1.0 / s), ..Default::default() };
            pix.stroke_path(&path, &paint, &stroke, t, None);
        }
    }
    let mut pb = tiny_skia::PathBuilder::new();
    for &(x, y) in &paper.dots {
        pb.push_circle(x, y, pp::DOT_R.max(0.6 / s));
    }
    if let Some(path) = pb.finish() {
        paint.set_color(colour(pp::DOT_ARGB));
        pix.fill_path(&path, &paint, tiny_skia::FillRule::Winding, t, None);
    }
}

/// A text box's lines (plain, headings bold and larger) laid out at the cut-out's scale into a
/// picture of the box, which goes onto the cut-out from the box's corner, turned about it.
fn draw_text(pix: &mut tiny_skia::Pixmap, t: &TextPiece, page: tiny_skia::Transform, s: f32) {
    use iced::advanced::graphics::text::{cosmic_text as ct, font_system};
    let lines = crate::turned_text::plain_lines(&t.text);
    if lines.iter().all(|(l, _)| l.trim().is_empty()) || !(t.w > 0.0 && t.size > 0.0) {
        return;
    }
    let (w_px, size_px) = ((t.w * s).ceil().clamp(1.0, 8192.0), (t.size * s).clamp(1.0, 2000.0));
    let Ok(mut system) = font_system().write() else { return };
    let fs = system.raw();
    let mut runs: Vec<(ct::Buffer, f32)> = Vec::new();
    let mut y = 0.0;
    for (line, heading) in &lines {
        let sz = if *heading { size_px * 1.25 } else { size_px };
        let mut b = ct::Buffer::new(fs, ct::Metrics::new(sz, sz * 1.4));
        b.set_size(fs, Some(w_px), None);
        let attrs = ct::Attrs::new().family(ct::Family::Name("Space Grotesk")).weight(if *heading { ct::Weight::BOLD } else { ct::Weight::NORMAL });
        b.set_text(fs, line, &attrs, ct::Shaping::Advanced, None);
        b.shape_until_scroll(fs, false);
        let h = b.layout_runs().map(|r| r.line_height).sum::<f32>().max(sz * 1.4);
        runs.push((b, y));
        y += h;
    }
    let Some(mut tp) = tiny_skia::Pixmap::new(w_px as u32 + 2, (y.ceil() as u32 + 2).min(16_384)) else { return };
    let mut cache = ct::SwashCache::new();
    let mut paint = tiny_skia::Paint::default();
    for (b, oy) in &runs {
        b.draw(fs, &mut cache, ct::Color::rgb(0x11, 0x11, 0x14), |x, yy, w, h, c| {
            if let Some(r) = tiny_skia::Rect::from_xywh(x as f32, yy as f32 + oy, w as f32, h as f32) {
                paint.set_color_rgba8(c.r(), c.g(), c.b(), c.a());
                tp.fill_rect(r, &paint, tiny_skia::Transform::identity(), None);
            }
        });
    }
    drop(system);
    let place = tiny_skia::Transform::from_scale(1.0 / s, 1.0 / s).post_rotate(t.angle.to_degrees()).post_translate(t.x, t.y).post_concat(page);
    pix.draw_pixmap(0, 0, tp.as_ref(), &tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() }, place, None);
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
        let job = Job { region: Rect::new(0.0, 0.0, 100.0, 60.0), scale: 2.0, strokes: vec![(line, brush)], images: Vec::new(), tapes: vec![([0.0, 40.0, 100.0, 40.0, 100.0, 60.0, 0.0, 60.0], 0xFFFF_0000)], texts: Vec::new(), pdf: None, paper: None };
        let p = render(job).unwrap();
        assert_eq!((p.pixmap.width(), p.pixmap.height()), (200, 120));
        let px = |x: u32, y: u32| p.pixmap.pixel(x, y).map(|c| (c.red(), c.green(), c.blue())).unwrap();
        assert_eq!(px(5, 5), (255, 255, 255), "paper is white");
        assert!(px(100, 40).0 < 60, "the line is dark: {:?}", px(100, 40));
        assert_eq!(px(100, 110), (255, 0, 0), "the tape covers");
        assert!(p.png().unwrap().starts_with(&[0x89, b'P', b'N', b'G']));
        assert!(p.jpeg(90).unwrap().starts_with(&[0xFF, 0xD8]));
    }

    #[test]
    fn the_pages_paper_goes_under_a_cut_out_when_asked() {
        use n0te_core::notebook::Background;
        // Squares 17 pt apart, a cut-out (10..60, 10..60) of an A4 page at 4 px per point.
        let region = Rect::new(10.0, 10.0, 60.0, 60.0);
        let paper = n0te_core::paper::ruling(Background::Grid, 17.0, Some((595.0, 842.0)), region);
        let job = |paper| Job { region, scale: 4.0, strokes: Vec::new(), images: Vec::new(), tapes: Vec::new(), texts: Vec::new(), pdf: None, paper };
        let with = render(job(Some(paper))).unwrap();
        let px = |p: &Picture, x: f32, y: f32| p.pixmap.pixel(((x - 10.0) * 4.0) as u32, ((y - 10.0) * 4.0) as u32).map(|c| (c.red(), c.green(), c.blue())).unwrap();
        // On the line x = 17 (and y = 34): the light blue-grey; between lines white.
        let on = px(&with, 17.0, 25.0);
        assert!(on != (255, 255, 255) && on.2 > on.0, "a square's line: {on:?}");
        assert_ne!(px(&with, 40.0, 34.0), (255, 255, 255));
        assert_eq!(px(&with, 25.0, 25.0), (255, 255, 255), "between the lines");
        // Without: white all over (the cut-out fits on any page).
        let without = render(job(None)).unwrap();
        assert!(without.pixmap.pixels().iter().all(|c| c.red() == 255 && c.green() == 255 && c.blue() == 255));
    }

    #[test]
    fn text_boxes_are_written_into_the_cut_out() {
        let text = TextPiece { x: 5.0, y: 5.0, w: 90.0, size: 14.0, angle: 0.0, text: "# Titel\nHallo Welt".into() };
        let job = Job { region: Rect::new(0.0, 0.0, 100.0, 60.0), scale: 2.0, strokes: Vec::new(), images: Vec::new(), tapes: Vec::new(), texts: vec![text], pdf: None, paper: None };
        let p = render(job).unwrap();
        // Where the machine has fonts (fontconfig finds none in a bare container): dark letters.
        let has_fonts = iced::advanced::graphics::text::font_system().write().map(|mut f| f.raw().db().faces().count() > 1).unwrap_or(false);
        let dark = p.pixmap.pixels().iter().filter(|c| c.red() < 120).count();
        assert!(!has_fonts || dark > 50, "letters drawn: {dark} dark pixels");
    }
}
