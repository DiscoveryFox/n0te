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
        FfiWebMark::Draw { stroke, kind, colour, points, done } => WebMark::Draw { stroke, kind: MarkKind::named(&kind)?, colour, points: points.as_chunks::<2>().0.to_vec(), done },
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
    let pts: Vec<[f32; 2]> = points.as_chunks::<2>().0.to_vec();
    webmark::pieces(stroke, k, colour, &pts, sent as usize, done).into_iter().map(from_core).collect()
}

// --- pkg2 K: marks that snap to text and are kept -----------------------------------------------

/// Kept marks are written one at a time.
static KEEP: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The number of a marker or pen stroke that ends with `mark` (its last piece); null for
/// anything else. Then the page gets [`web_mark_finish_script`].
#[uniffi::export]
pub fn web_mark_ended(mark: FfiWebMark) -> Option<u32> {
    match to_core(mark)? {
        WebMark::Draw { stroke, kind, done: true, .. } if kind != MarkKind::Laser => Some(stroke),
        _ => None,
    }
}

/// The script for a stroke of `who` that ended: a marker over text snaps to its words
/// (`snap`); with `keep` its answer is what to remember ([`web_marks_keep`]).
#[uniffi::export]
pub fn web_mark_finish_script(who: u32, stroke: u32, snap: bool, keep: bool) -> String {
    webmark::finish_script(who, stroke, snap, keep)
}

/// Keeps the page's answer to [`web_mark_finish_script`] for page `url` of notebook `notebook`
/// in `dir` at `now` (ms); false when there was nothing (fit) to keep.
#[uniffi::export]
pub fn web_marks_keep(dir: String, notebook: String, url: String, answer: String, now: i64) -> bool {
    let Some(kept) = webmark::Kept::parse(&answer) else { return false };
    let _one = crate::lock(&KEEP);
    webmark::MarkStore::new(dir).add(&notebook, &url, kept, now).is_ok()
}

/// How many marks are kept for page `url` of notebook `notebook`.
#[uniffi::export]
pub fn web_marks_kept(dir: String, notebook: String, url: String) -> u32 {
    webmark::MarkStore::new(dir).marks(&notebook, &url).len() as u32
}

/// Whether bringing the page's marks back needs its text first ([`web_marks_text_script`]).
#[uniffi::export]
pub fn web_marks_need_text(dir: String, notebook: String, url: String) -> bool {
    webmark::needs_text(&webmark::MarkStore::new(dir).marks(&notebook, &url))
}

/// The script whose answer is the page's text (for [`web_marks_restore_script`]).
#[uniffi::export]
pub fn web_marks_text_script() -> String {
    webmark::text_script()
}

/// The script that puts the marks kept for page `url` of notebook `notebook` back into it
/// (`text`: the page's answer to [`web_marks_text_script`], null when not asked); "" for
/// nothing to put back.
#[uniffi::export]
pub fn web_marks_restore_script(dir: String, notebook: String, url: String, text: Option<String>) -> String {
    let kept = webmark::MarkStore::new(dir).marks(&notebook, &url);
    let page = text.as_deref().and_then(webmark::page_text);
    let items = webmark::placements(&kept, page.as_deref());
    if items.is_empty() { String::new() } else { webmark::restore_script(&items) }
}

/// Forgets the marks kept for page `url` of notebook `notebook` ("Markierungen dieser Seite
/// löschen"), or every one kept (both null: "Alle gemerkten Markierungen löschen").
#[uniffi::export]
pub fn web_marks_forget(dir: String, notebook: Option<String>, url: Option<String>) {
    let _one = crate::lock(&KEEP);
    let st = webmark::MarkStore::new(dir);
    let _ = match (notebook, url) {
        (Some(nb), Some(u)) => st.clear_page(&nb, &u),
        _ => st.clear_all(),
    };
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

    // pkg2 K
    #[test]
    fn kept_marks_go_through_the_ffi_and_come_back_as_a_script() {
        let dir = std::env::temp_dir().join(format!("n0te-ffi-marks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let d = dir.to_string_lossy().to_string();
        let end = FfiWebMark::Draw { stroke: 4, kind: "marker".into(), colour: 1, points: vec![], done: true };
        assert_eq!(web_mark_ended(end), Some(4));
        assert_eq!(web_mark_ended(FfiWebMark::Draw { stroke: 4, kind: "laser".into(), colour: 1, points: vec![], done: true }), None);
        assert_eq!(web_mark_ended(FfiWebMark::Draw { stroke: 4, kind: "pen".into(), colour: 1, points: vec![], done: false }), None);
        assert!(web_mark_finish_script(0, 4, true, true).ends_with(".finish(0,4,1,1)"));
        // Android's evaluateJavascript hands the answer over JSON-quoted.
        let answer = serde_json::to_string(r#"{"t":"text","c":1,"q":"Licht","p":"","s":"","o":4}"#).unwrap();
        assert!(web_marks_keep(d.clone(), "nb".into(), "https://a.de/".into(), answer, 1));
        assert!(!web_marks_keep(d.clone(), "nb".into(), "https://a.de/".into(), "\"\"".into(), 2), "nothing to keep");
        assert_eq!(web_marks_kept(d.clone(), "nb".into(), "https://a.de/#x".into()), 1);
        assert!(web_marks_need_text(d.clone(), "nb".into(), "https://a.de/".into()));
        let text = serde_json::to_string(&serde_json::to_string(&("n0te", "Das Licht")).unwrap()).unwrap();
        let js = web_marks_restore_script(d.clone(), "nb".into(), "https://a.de/".into(), Some(text));
        assert!(js.ends_with(r#".restore([{"t":"text","o":4,"n":5,"q":"Licht","c":1}])"#), "{}", &js[js.len() - 60..]);
        assert_eq!(web_marks_restore_script(d.clone(), "nb".into(), "https://a.de/".into(), None), "", "no text: nothing found");
        web_marks_forget(d.clone(), Some("nb".into()), Some("https://a.de/".into()));
        assert_eq!(web_marks_kept(d.clone(), "nb".into(), "https://a.de/".into()), 0);
        web_marks_forget(d, None, None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
