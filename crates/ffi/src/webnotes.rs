//! Into the notebook from the browser pane, for the Android app (core `webnotes`): "Ganze Seite
//! als Seiten" — the scripts and the walk down the page, the rows' keys, the cut into pages and
//! the pages put in — and the rules for PDFs from the browser. Kotlin takes the pictures and
//! downloads; what is decided is decided here.

use std::sync::{Arc, Mutex};

use n0te_core::import::{self, Place};
use n0te_core::webnotes::{self, Format, Measure, Walk};

use crate::{FfiBackground, NotebookHandle, R, lock};

/// A format a whole web page can become: its word and what the dialog calls it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiWholeFormat {
    pub key: String,
    pub label: String,
}

/// The formats, the default (A4 hoch) first.
#[uniffi::export]
pub fn web_whole_formats() -> Vec<FfiWholeFormat> {
    Format::ALL.into_iter().map(|f| FfiWholeFormat { key: f.key().into(), label: f.label().into() }).collect()
}

/// How tall (px) the picture of a page `width` px wide may be for `format` (core `max_height`).
#[uniffi::export]
pub fn web_whole_max_height(format: String, width: u32) -> u32 {
    webnotes::max_height(Format::from_key(&format), width)
}

/// The widest picture taken (px): a wider one is made smaller first.
#[uniffi::export]
pub fn web_whole_max_width() -> u32 {
    webnotes::MAX_WIDTH
}

/// One key per row of RGBA pixels `width` px wide (rows that look the same have the same key).
#[uniffi::export]
pub fn web_row_keys(rgba: Vec<u8>, width: u32) -> Vec<u64> {
    webnotes::row_keys(&rgba, width)
}

/// A part of the picture on a page: rows `src_y .. src_y + src_h`, drawn at `x`, `y`, `w` × `h` pt.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiWholeTile {
    pub src_y: u32,
    pub src_h: u32,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiWholePage {
    pub width: f32,
    pub height: f32,
    pub tiles: Vec<FfiWholeTile>,
}

/// The picture cut into pages; `cut`: the web page went on beyond the last one.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiWholePlan {
    pub pages: Vec<FfiWholePage>,
    pub cut: bool,
}

impl From<webnotes::Plan> for FfiWholePlan {
    fn from(p: webnotes::Plan) -> Self {
        FfiWholePlan {
            pages: p
                .pages
                .into_iter()
                .map(|pg| FfiWholePage { width: pg.width, height: pg.height, tiles: pg.tiles.into_iter().map(|t| FfiWholeTile { src_y: t.src_y, src_h: t.src_h, x: t.x, y: t.y, w: t.w, h: t.h }).collect() })
                .collect(),
            cut: p.cut,
        }
    }
}

impl From<FfiWholePlan> for webnotes::Plan {
    fn from(p: FfiWholePlan) -> Self {
        webnotes::Plan {
            pages: p
                .pages
                .into_iter()
                .map(|pg| webnotes::PagePlan { width: pg.width, height: pg.height, tiles: pg.tiles.into_iter().map(|t| webnotes::Tile { src_y: t.src_y, src_h: t.src_h, x: t.x, y: t.y, w: t.w, h: t.h }).collect() })
                .collect(),
            cut: p.cut,
        }
    }
}

/// The picture `width` × `height` px (its rows' keys) cut into pages of `format`, room for the
/// title and address on the first (core `webnotes::plan`).
#[uniffi::export]
pub fn web_whole_plan(format: String, width: u32, height: u32, keys: Vec<u64>) -> FfiWholePlan {
    webnotes::plan(Format::from_key(&format), width, height, &keys, true).into()
}

/// The scripts the walk runs in the page (core `webnotes`).
#[uniffi::export]
pub fn web_measure_js() -> String {
    webnotes::MEASURE_JS.into()
}

#[uniffi::export]
pub fn web_scroll_js(y: f32) -> String {
    webnotes::scroll_js(y)
}

#[uniffi::export]
pub fn web_hide_fixed_js() -> String {
    webnotes::HIDE_FIXED_JS.into()
}

#[uniffi::export]
pub fn web_restore_js(y: f32) -> String {
    webnotes::restore_js(y)
}

/// A number a script answered (WebView's evaluateJavascript hands back JSON).
#[uniffi::export]
pub fn web_answered_number(json: String) -> Option<f32> {
    webnotes::answered_number(&json)
}

/// The rows of a picture to keep.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct FfiRows {
    pub from: u32,
    pub to: u32,
}

/// The walk down a page (core `webnotes::Walk`), from what the measuring script answered.
#[derive(uniffi::Object)]
pub struct WebWalk {
    walk: Mutex<Walk>,
    measure: Measure,
}

/// A walk down the page `measure_json` describes (MEASURE_JS's answer); None: nothing to walk.
#[uniffi::export]
pub fn web_walk(measure_json: String) -> Option<Arc<WebWalk>> {
    let m = Measure::parse(&measure_json)?;
    Some(Arc::new(WebWalk { walk: Mutex::new(Walk::new(&m, f32::MAX)), measure: m }))
}

#[uniffi::export]
impl WebWalk {
    /// At most `max` CSS px of the page.
    pub fn limit(&self, max: f32) {
        lock(&self.walk).limit(max);
    }
    /// Where to scroll next (CSS px; null: done).
    pub fn next(&self) -> Option<f32> {
        lock(&self.walk).next()
    }
    /// A picture `px_h` px tall taken scrolled to `at`: the rows to keep.
    pub fn take(&self, at: f32, px_h: u32) -> FfiRows {
        let (from, to) = lock(&self.walk).take(at, px_h);
        FfiRows { from, to }
    }
    pub fn progress(&self) -> f32 {
        lock(&self.walk).progress()
    }
    /// The page went on beyond what was taken.
    pub fn cut(&self) -> bool {
        lock(&self.walk).cut(self.measure.doc_h)
    }
    /// The visible height (CSS px) and where the page was scrolled to before.
    pub fn view_h(&self) -> f32 {
        self.measure.view_h
    }
    pub fn scroll_y(&self) -> f32 {
        self.measure.scroll_y
    }
}

/// Whether a link or download is a PDF (its type, else its name or address).
#[uniffi::export]
pub fn web_is_pdf(url: String, mime: String, file_name: String) -> bool {
    webnotes::is_pdf(&url, &mime, &file_name)
}

/// A PDF's file name without ".pdf" (the server's, else the address's; safe).
#[uniffi::export]
pub fn web_pdf_name(url: String, disposition: String) -> String {
    webnotes::pdf_name(&url, &disposition)
}

/// Whether bytes are a PDF (its mark in the first KiB).
#[uniffi::export]
pub fn web_looks_like_pdf(head: Vec<u8>) -> bool {
    webnotes::looks_like_pdf(&head)
}

/// A PDF from the browser at most this big (bytes).
#[uniffi::export]
pub fn web_max_pdf_bytes() -> u64 {
    webnotes::MAX_PDF_BYTES
}

#[uniffi::export]
impl NotebookHandle {
    /// The pages of `plan` into the notebook at `place` ("start", "end", "after:<node>"), one
    /// step of the page undo: `blobs` the stored pictures of its tiles in order, `paper` the
    /// pages' background, `caption` (title and address) a small text on the first. Saved. The
    /// new pages' sheet ids.
    pub fn add_whole_pages(&self, place: String, plan: FfiWholePlan, blobs: Vec<String>, paper: FfiBackground, caption: String) -> R<Vec<String>> {
        let id = self.id();
        let nb = lock(&self.nb);
        let (parent, index) = import::position(&nb.outline(true), &Place::from_key(&place));
        let made = webnotes::add_pages(&self.lib.inner, &nb, &id, parent.as_deref(), index, &plan.into(), &blobs, paper.into(), &caption)?;
        self.lib.inner.save_notebook(&nb)?;
        Ok(made.into_iter().map(|(_, s)| s).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_walk_and_the_plan_cross_the_ffi() {
        assert_eq!(web_whole_formats()[0].key, "a4");
        assert_eq!(web_whole_formats().len(), 4);
        let w = web_walk("[0,400,800,1000]".into()).unwrap();
        assert_eq!(w.next(), Some(0.0));
        assert_eq!(w.take(0.0, 800), FfiRows { from: 0, to: 800 });
        assert_eq!((w.view_h(), w.scroll_y()), (400.0, 0.0));
        assert!(web_walk("nope".into()).is_none());
        let keys = web_row_keys(vec![255; 4 * 2 * 3], 2);
        assert_eq!(keys.len(), 3);
        let plan = web_whole_plan("a4".into(), 1000, 3000, (0..3000).collect());
        assert_eq!(webnotes::Plan::from(plan.clone()), webnotes::plan(Format::A4, 1000, 3000, &(0..3000).collect::<Vec<_>>(), true));
        assert!(plan.pages.len() >= 2);
        assert!(web_is_pdf("https://x.org/a.pdf".into(), "".into(), "".into()));
        assert_eq!(web_pdf_name("https://x.org/Blatt%201.pdf".into(), "".into()), "Blatt 1");
        assert_eq!(web_answered_number("\"12\"".into()), Some(12.0));
        assert!(web_scroll_js(5.0).contains("scrollTo(0,5)"));
    }
}
