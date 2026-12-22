//! Text in pictures of PDF pages that have no text layer (scanned slides, photos of a board), so
//! the search finds them: the system's OCR — Windows.Media.Ocr on Windows, Vision on the iPad.
//! Linux has none; it searches what another device read (stored in the sheet, see
//! `Sheet::set_pdf_ocr`). Runs on a worker thread (indexer.rs).

/// Whether this system can read text in pictures.
pub fn available() -> bool {
    #[cfg(windows)]
    {
        win::engine().is_some()
    }
    #[cfg(target_os = "ios")]
    {
        true
    }
    #[cfg(not(any(windows, target_os = "ios")))]
    {
        false
    }
}

/// How wide a page is drawn for reading (px): sharp enough for slide text, within what the
/// system's OCR takes on its longer side.
pub fn width_for(page_w: f32, page_h: f32) -> u32 {
    width_within(max_side(), page_w, page_h)
}

/// [`width_for`] for a reader that takes pictures up to `max` px on their longer side.
fn width_within(max: u32, page_w: f32, page_h: f32) -> u32 {
    let max = max as f32;
    let w = 2000.0f32.min(max);
    let h_at = w * page_h / page_w.max(1.0);
    (if h_at > max { max * page_w / page_h.max(1.0) } else { w }).max(64.0) as u32
}

fn max_side() -> u32 {
    #[cfg(windows)]
    {
        windows::Media::Ocr::OcrEngine::MaxImageDimension().unwrap_or(2600)
    }
    #[cfg(not(windows))]
    {
        2600
    }
}

/// The lines of text in a `w` × `h` RGBA picture: their text and box (px), top to bottom.
pub fn read(w: u32, h: u32, rgba: &[u8]) -> Vec<(String, [f32; 4])> {
    #[cfg(windows)]
    {
        win::read(w, h, rgba).unwrap_or_default()
    }
    #[cfg(target_os = "ios")]
    {
        crate::ios::vision::read_page(w, h, rgba)
    }
    #[cfg(not(any(windows, target_os = "ios")))]
    {
        let _ = (w, h, rgba);
        Vec::new()
    }
}

/// Lines read in a picture of a `page_w` pt wide page drawn `px_w` px wide, in page points.
pub fn to_page(lines: Vec<(String, [f32; 4])>, px_w: u32, page_w: f32) -> Vec<(String, n0te_core::ink::Rect)> {
    let k = page_w / px_w.max(1) as f32;
    lines.into_iter().filter(|(t, _)| !t.trim().is_empty()).map(|(t, r)| (t.trim().to_string(), n0te_core::ink::Rect::new(r[0] * k, r[1] * k, r[2] * k, r[3] * k))).collect()
}

#[cfg(windows)]
mod win {
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Security::Cryptography::CryptographicBuffer;
    use windows::core::HSTRING;

    /// The OCR in the app's language (German unless English is set), else in the user's.
    pub fn engine() -> Option<OcrEngine> {
        let lang = if crate::i18n::lang() == crate::i18n::Lang::En { "en-US" } else { "de-DE" };
        Language::CreateLanguage(&HSTRING::from(lang)).ok().and_then(|l| OcrEngine::TryCreateFromLanguage(&l).ok()).or_else(|| OcrEngine::TryCreateFromUserProfileLanguages().ok())
    }

    pub fn read(w: u32, h: u32, rgba: &[u8]) -> windows::core::Result<Vec<(String, [f32; 4])>> {
        let Some(engine) = engine() else { return Ok(Vec::new()) };
        // The OCR reads BGRA.
        let mut bgra = rgba.to_vec();
        for px in bgra.chunks_exact_mut(4) {
            px.swap(0, 2);
        }
        let buffer = CryptographicBuffer::CreateFromByteArray(&bgra)?;
        let bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(&buffer, BitmapPixelFormat::Bgra8, w as i32, h as i32, BitmapAlphaMode::Premultiplied)?;
        let result = engine.RecognizeAsync(&bitmap)?.join()?;
        let mut out = Vec::new();
        for line in result.Lines()? {
            let text = line.Text()?.to_string();
            let mut r = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
            for word in line.Words()? {
                let b = word.BoundingRect()?;
                r = [r[0].min(b.X), r[1].min(b.Y), r[2].max(b.X + b.Width), r[3].max(b.Y + b.Height)];
            }
            if r[0].is_finite() {
                out.push((text, r));
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_are_drawn_within_what_ocr_takes_and_boxes_come_back_in_points() {
        // The system says how much it takes: 2600 px on some, 10000 on others (Windows 11).
        for max in [2600, 10_000] {
            let w = width_within(max, 595.0, 842.0);
            assert!(w >= 1000 && (w as f32 * 842.0 / 595.0) <= max as f32 + 0.5, "{w} of {max}");
            // Very tall and very wide pages stay within the longer side.
            let tall = width_within(max, 595.0, 80_000.0);
            assert!((tall as f32 * 80_000.0 / 595.0) <= max as f32 + 1.0 || tall == 64, "{tall} of {max}");
            let tall = width_within(max, 595.0, 16_000.0);
            assert!((tall as f32 * 16_000.0 / 595.0) <= max as f32 + 1.0, "{tall} of {max}");
            assert!(width_within(max, 8000.0, 595.0) <= max);
        }
        // This system's own limit.
        assert_eq!(width_for(595.0, 842.0), width_within(max_side(), 595.0, 842.0));
        let lines = to_page(vec![("Satz 1 ".into(), [100.0, 200.0, 300.0, 220.0]), ("  ".into(), [0.0; 4])], 1190, 595.0);
        assert_eq!(lines.len(), 1);
        assert_eq!((lines[0].0.as_str(), lines[0].1.x0, lines[0].1.y1), ("Satz 1", 50.0, 110.0));
        // Where there is no OCR (Linux) nothing is read, nothing breaks.
        if !available() {
            assert!(read(4, 4, &[255; 64]).is_empty());
        }
    }
}
