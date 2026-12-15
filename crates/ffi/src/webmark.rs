//! Marking a web page with the pen, for the Android app (core `webmark`): a mark as Kotlin sees
//! it, the script that puts it into the page, what a guest's mark may be.

use n0te_core::webmark::{self, MarkKind, WebMark};

/// A mark for a page (see core `webmark::WebMark`). `kind`: "marker", "pen", "laser";
/// `points`: x, y, x, y … in page px of the view; `colour` 0xAARRGGBB.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum FfiWebMark {
    Draw { stroke: u32, kind: String, colour: u32, points: Vec<f32>, done: bool },
    /// Everything the sender marked goes.
    Clear,
}

/// The core's form (None: a kind it doesn't know).
pub(crate) fn to_core(m: FfiWebMark) -> Option<WebMark> {
    Some(match m {
        FfiWebMark::Draw { stroke, kind, colour, points, done } => WebMark::Draw { stroke, kind: MarkKind::named(&kind)?, colour, points: points.chunks_exact(2).map(|p| [p[0], p[1]]).collect(), done },
        FfiWebMark::Clear => WebMark::Clear,
    })
}

pub(crate) fn from_core(m: WebMark) -> FfiWebMark {
    match m {
        WebMark::Draw { stroke, kind, colour, points, done } => FfiWebMark::Draw { stroke, kind: kind.name().into(), colour, points: points.into_iter().flatten().collect(), done },
        WebMark::Clear => FfiWebMark::Clear,
    }
}

/// The script that puts `mark` (by `who`: 0 this device, else a guest's number) into a page whose
/// view is `w` × `h` px; "" for a kind it doesn't know. Run it in the page
/// (`evaluateJavascript`).
#[uniffi::export]
pub fn web_mark_script(who: u32, mark: FfiWebMark, w: f32, h: f32) -> String {
    to_core(mark).map(|m| webmark::script(who, &m, w, h)).unwrap_or_default()
}

/// The script that takes every mark off the page.
#[uniffi::export]
pub fn web_marks_clear_script() -> String {
    webmark::clear_all_script()
}

/// The script that takes stroke `stroke` of `who` off the page (one given up).
#[uniffi::export]
pub fn web_mark_drop_script(who: u32, stroke: u32) -> String {
    webmark::drop_script(who, stroke)
}

/// A guest's mark as the owner's side takes it for a `w` × `h` page (null: dropped). The sync
/// engine does this already; for the owner's side to be sure.
#[uniffi::export]
pub fn web_mark_for_guest(mark: FfiWebMark, w: u32, h: u32) -> Option<FfiWebMark> {
    webmark::for_guest(to_core(mark)?, w, h).map(from_core)
}

/// The colours to mark with (0xAARRGGBB; the first is chosen at first).
#[uniffi::export]
pub fn web_mark_colours() -> Vec<u32> {
    webmark::COLOURS.to_vec()
}

/// A kind's width on screen (px at the page's own zoom 1; dp on Android) and opacity: [width, opacity].
#[uniffi::export]
pub fn web_mark_look(kind: String) -> Vec<f32> {
    let k = MarkKind::named(&kind).unwrap_or_default();
    vec![k.width(), k.opacity()]
}

/// The points of a stroke not sent yet (x, y, x, y …), in pieces of at most core
/// `webmark::POINTS`: what goes into the page or to the owner now, `sent` points having gone
/// before. The last carries `done`.
#[uniffi::export]
pub fn web_mark_pieces(stroke: u32, kind: String, colour: u32, points: Vec<f32>, sent: u32, done: bool) -> Vec<FfiWebMark> {
    let k = MarkKind::named(&kind).unwrap_or_default();
    let pts: Vec<[f32; 2]> = points.chunks_exact(2).map(|p| [p[0], p[1]]).collect();
    webmark::pieces(stroke, k, colour, &pts, sent as usize, done).into_iter().map(from_core).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_cross_the_ffi_both_ways_and_unknown_kinds_go() {
        let m = FfiWebMark::Draw { stroke: 2, kind: "laser".into(), colour: 0xFFFF_3B30, points: vec![1.0, 2.0, 3.0, 4.0], done: true };
        assert_eq!(from_core(to_core(m.clone()).unwrap()), m);
        assert_eq!(from_core(to_core(FfiWebMark::Clear).unwrap()), FfiWebMark::Clear);
        assert!(to_core(FfiWebMark::Draw { stroke: 1, kind: "spray".into(), colour: 0, points: vec![], done: false }).is_none());
        assert_eq!(web_mark_script(0, FfiWebMark::Draw { stroke: 1, kind: "spray".into(), colour: 0, points: vec![], done: false }, 1.0, 1.0), "");
        assert!(web_mark_script(1, m, 10.0, 10.0).ends_with(".draw(1,2,2,16726832,4,1,[0.1,0.2,0.3,0.4],1)"));
        assert_eq!(
            web_mark_for_guest(FfiWebMark::Draw { stroke: 1, kind: "pen".into(), colour: 1, points: vec![-4.0, 50.0, 1.0], done: false }, 10, 10),
            Some(FfiWebMark::Draw { stroke: 1, kind: "pen".into(), colour: 1, points: vec![0.0, 9.0], done: false }),
            "inside the page, a lone number dropped"
        );
        assert_eq!(web_mark_colours().len(), 5);
        assert_eq!(web_mark_look("marker".into()), vec![16.0, 0.38]);
        let p = web_mark_pieces(5, "pen".into(), 1, (0..140).map(|i| i as f32).collect(), 60, true);
        assert!(matches!(&p[..], [FfiWebMark::Draw { points, done: true, stroke: 5, .. }] if points.len() == 20 && points[0] == 120.0));
        assert!(web_marks_clear_script().ends_with(".clear(-1)") && web_mark_drop_script(0, 3).ends_with(".drop(0,3)"));
    }
}
