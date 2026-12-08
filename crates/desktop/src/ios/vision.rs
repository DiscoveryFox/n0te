//! Handwriting → text on the iPad, for search (what ML Kit does in the Android app and the
//! system's ink recognizer on Windows): iPadOS has no recognizer for strokes that apps can use,
//! but Vision reads handwriting in pictures, on the device (German and English among others).
//! So a line's strokes are drawn black on white ([`render`], tiny-skia) and Vision's text
//! recognizer reads the picture. Runs on the worker thread that `tablet::recognize` uses.

use n0te_core::ink::InkPoint;
use objc2::AnyThread;
use objc2::rc::Retained;
use objc2_core_foundation::CFData;
use objc2_core_graphics::{CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo};
use objc2_foundation::{NSArray, NSDictionary, NSString};
use objc2_vision::{VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel};

/// Up to three readings of one line of strokes (page points), best first.
pub fn recognize(strokes: &[&[InkPoint]]) -> Vec<String> {
    let Some((w, h, rgba)) = crate::tablet::recognize::render_line(strokes) else { return Vec::new() };
    read(w, h, &rgba).unwrap_or_default()
}

fn read(w: u32, h: u32, rgba: &[u8]) -> Option<Vec<String>> {
    let image = image_of(w, h, rgba)?;
    read_image(&image)
}

/// The lines of text in a picture of a PDF page without a text layer (ocr.rs): each line's best
/// reading and box (px, top-left origin), top to bottom.
pub fn read_page(w: u32, h: u32, rgba: &[u8]) -> Vec<(String, [f32; 4])> {
    let Some(image) = image_of(w, h, rgba) else { return Vec::new() };
    let request = VNRecognizeTextRequest::new();
    request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
    let langs: Vec<Retained<NSString>> = languages().iter().map(|l| NSString::from_str(l)).collect();
    request.setRecognitionLanguages(&NSArray::from_retained_slice(&langs));
    request.setUsesLanguageCorrection(true);
    let handler = unsafe { VNImageRequestHandler::initWithCGImage_options(VNImageRequestHandler::alloc(), &image, &NSDictionary::new()) };
    let as_request: Retained<VNRequest> = Retained::into_super(Retained::into_super(request.clone()));
    if handler.performRequests_error(&NSArray::from_retained_slice(&[as_request])).is_err() {
        return Vec::new();
    }
    let Some(results) = request.results() else { return Vec::new() };
    let (fw, fh) = (w as f64, h as f64);
    let mut out: Vec<(String, [f32; 4])> = Vec::new();
    for obs in results.iter() {
        let Some(best) = obs.topCandidates(1).iter().next().map(|c| c.string().to_string()) else { continue };
        // Vision's box is a part of the picture with its origin bottom left.
        let b = unsafe { obs.boundingBox() };
        let (x0, y1) = (b.origin.x * fw, (1.0 - b.origin.y) * fh);
        let (x1, y0) = (x0 + b.size.width * fw, y1 - b.size.height * fh);
        out.push((best, [x0 as f32, y0 as f32, x1 as f32, y1 as f32]));
    }
    out.sort_by(|a, b| a.1[1].total_cmp(&b.1[1]));
    out
}

/// The languages Vision reads, the app's first.
fn languages() -> [&'static str; 2] {
    if crate::i18n::lang() == crate::i18n::Lang::En { ["en-US", "de-DE"] } else { ["de-DE", "en-US"] }
}

/// A `w` × `h` RGBA picture (opaque, rows packed) as a CGImage.
fn image_of(w: u32, h: u32, rgba: &[u8]) -> Option<objc2_core_foundation::CFRetained<CGImage>> {
    let data = CFData::from_bytes(rgba);
    let provider = CGDataProvider::with_cf_data(Some(&data))?;
    let space = CGColorSpace::new_device_rgb()?;
    // SAFETY: the buffer is w × h RGBA pixels, premultiplied (opaque), rows packed.
    let image = unsafe {
        CGImage::new(
            w as usize,
            h as usize,
            8,
            32,
            w as usize * 4,
            Some(&space),
            CGBitmapInfo(CGImageAlphaInfo::PremultipliedLast.0),
            Some(&provider),
            std::ptr::null(),
            false,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    }?;
    Some(image)
}

fn read_image(image: &CGImage) -> Option<Vec<String>> {
    let request = VNRecognizeTextRequest::new();
    request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
    let langs: Vec<Retained<NSString>> = languages().iter().map(|l| NSString::from_str(l)).collect();
    request.setRecognitionLanguages(&NSArray::from_retained_slice(&langs));
    request.setUsesLanguageCorrection(true);
    // Single words and short lines are what notes have.
    request.setMinimumTextHeight(0.0);
    let handler = unsafe { VNImageRequestHandler::initWithCGImage_options(VNImageRequestHandler::alloc(), image, &NSDictionary::new()) };
    let as_request: Retained<VNRequest> = Retained::into_super(Retained::into_super(request.clone()));
    if let Err(e) = handler.performRequests_error(&NSArray::from_retained_slice(&[as_request])) {
        eprintln!("n0te: Vision couldn't read: {}", e.localizedDescription());
        return None;
    }
    let results = request.results()?;
    // One observation per piece of text found, left to right; their best readings make the
    // line, the first piece's other readings vary it.
    let mut pieces: Vec<(f64, Vec<String>)> = Vec::new();
    for obs in results.iter() {
        let x = unsafe { obs.boundingBox() }.origin.x;
        let words: Vec<String> = obs.topCandidates(3).iter().map(|c| c.string().to_string()).collect();
        if !words.is_empty() {
            pieces.push((x, words));
        }
    }
    pieces.sort_by(|a, b| a.0.total_cmp(&b.0));
    let best: Vec<String> = pieces.iter().map(|(_, w)| w[0].clone()).collect();
    if best.is_empty() {
        return Some(Vec::new());
    }
    let mut out = vec![best.join(" ")];
    if let Some((_, first)) = pieces.first() {
        for alt in first.iter().skip(1).take(2) {
            let mut v = best.clone();
            v[0] = alt.clone();
            out.push(v.join(" "));
        }
    }
    Some(out)
}
