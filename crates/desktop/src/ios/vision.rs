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
    read_image(&image)
}

fn read_image(image: &CGImage) -> Option<Vec<String>> {
    let request = VNRecognizeTextRequest::new();
    request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
    let langs: Vec<Retained<NSString>> = ["de-DE", "en-US"].iter().map(|l| NSString::from_str(l)).collect();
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
