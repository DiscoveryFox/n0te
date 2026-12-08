//! Where a picture goes on a page: the rules of the Android app (NotebookView.placeImage), so
//! every device puts a picked or dropped picture the same way.

/// About this many pixels of a picture make one page point (a phone photo of 4000 px is 2000 pt
/// before it is fitted to the page).
pub const PX_PER_PT: f32 = 2.0;

/// A picture of `px_w` × `px_h` pixels put on a page `page_w` × `page_h` points (`board`: no
/// edges) centred at (`cx`, `cy`) (page points): (x, y, w, h) in page points — at most `max_frac`
/// of the page wide and high (a board only limits the width), kept on the page.
pub fn place(page_w: f32, page_h: f32, board: bool, px_w: u32, px_h: u32, cx: f32, cy: f32, max_frac: f32) -> (f32, f32, f32, f32) {
    let (w0, h0) = ((px_w.max(1) as f32) / PX_PER_PT, (px_h.max(1) as f32) / PX_PER_PT);
    let fit_w = if page_w > 0.0 { page_w * max_frac / w0 } else { 1.0 };
    let fit_h = if board || page_h <= 0.0 { 1.0 } else { page_h * max_frac / h0 };
    let k = 1f32.min(fit_w).min(fit_h);
    let (w, h) = (w0 * k, h0 * k);
    let x = if board { cx - w / 2.0 } else { (cx - w / 2.0).clamp(0.0, (page_w - w).max(0.0)) };
    let y = if board { cy - h / 2.0 } else { (cy - h / 2.0).clamp(0.0, (page_h - h).max(0.0)) };
    (x, y, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_fits_the_page_centred_where_it_goes() {
        // A4 (595 × 842 pt); a 400 × 300 px picture is 200 × 150 pt: as it is, centred.
        let (x, y, w, h) = place(595.0, 842.0, false, 400, 300, 300.0, 400.0, 0.6);
        assert_eq!((w, h), (200.0, 150.0));
        assert_eq!((x, y), (200.0, 325.0));
        // A big photo: at most 60 % of the page, its sides in proportion.
        let (_, _, w, h) = place(595.0, 842.0, false, 4000, 3000, 300.0, 400.0, 0.6);
        assert!((w - 357.0).abs() < 0.5 && (h / w - 0.75).abs() < 1e-3, "{w} × {h}");
        // Near the edge: kept on the page.
        let (x, y, w, h) = place(595.0, 842.0, false, 400, 300, 590.0, 5.0, 0.6);
        assert_eq!((x, y), (595.0 - w, 0.0));
        assert!(h > 0.0);
        // A board has no edges: where it was put.
        let (x, y, _, _) = place(2000.0, 0.0, true, 400, 300, -50.0, -60.0, 0.6);
        assert_eq!((x, y), (-150.0, -135.0));
    }
}
