//! Live web pages as pages of a notebook, for the Android app (core `webpage`): the formats,
//! the web page's CSS size, which pages run, when a picture is due, the page's picture and its
//! address.

use n0te_core::webpage::{self, Snap};

use crate::{FfiImage, FfiSheetSpec, N0teError, NotebookHandle, SheetHandle, lock};

type R<T> = Result<T, N0teError>;

/// A web page's format (page points, as it lies).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiWebFormat {
    pub id: String,
    pub name: String,
    pub width: f32,
    pub height: f32,
}

/// The formats offered for a new web page, in the picker's order.
#[uniffi::export]
pub fn web_formats() -> Vec<FfiWebFormat> {
    webpage::FORMATS.iter().map(|f| FfiWebFormat { id: f.id.into(), name: f.name.into(), width: f.width, height: f.height }).collect()
}

/// The format picked unless another one is.
#[uniffi::export]
pub fn web_default_format() -> String {
    webpage::DEFAULT_FORMAT.into()
}

/// What a web page of this size is called ("Tablet", "A4 quer", …).
#[uniffi::export]
pub fn web_format_name(width: f32, height: f32) -> String {
    webpage::describe(width, height)
}

/// A new web page's spec: `url` (web pages only, else null) at format `format_id`.
#[uniffi::export]
pub fn web_page_spec(url: String, format_id: String) -> Option<FfiSheetSpec> {
    webpage::new_spec(&url, &format_id).map(Into::into)
}

/// The CSS size [w, h] (px) a web page of `width` × `height` pt is laid out at.
#[uniffi::export]
pub fn web_viewport(width: f32, height: f32) -> Vec<u32> {
    let (w, h) = webpage::viewport(width, height);
    vec![w, h]
}

/// The web pages to run now (sheet ids): of `ids` with their rects (`rects`: x0, y0, x1, y1
/// per page) those in or near the view (x0, y0, x1, y1), nearest its middle first, at most
/// `max`; `keep` first whatever else.
#[uniffi::export]
pub fn web_live_pages(ids: Vec<String>, rects: Vec<f32>, view: Vec<f32>, max: u32, keep: Option<String>) -> Vec<String> {
    if view.len() < 4 {
        return Vec::new();
    }
    let pages: Vec<(String, n0te_core::ink::Rect)> = ids.into_iter().zip(rects.as_chunks::<4>().0).map(|(id, r)| (id, n0te_core::ink::Rect::new(r[0], r[1], r[2], r[3]))).collect();
    webpage::live_pages(&pages, n0te_core::ink::Rect::new(view[0], view[1], view[2], view[3]), max as usize, keep.as_deref())
}

/// At most this many web pages run at once.
#[uniffi::export]
pub fn web_max_live() -> u32 {
    webpage::MAX_LIVE as u32
}

/// Whether a picture of a web page is due: `why` "settled", "leaving" or "asked";
/// `since_ms` since this device's last one (negative: none yet); `has_one` whether the page
/// has a picture at all.
#[uniffi::export]
pub fn web_snapshot_due(why: String, since_ms: i64, has_one: bool) -> bool {
    let why = match why.as_str() {
        "asked" => Snap::Asked,
        "leaving" => Snap::Leaving,
        _ => Snap::Settled,
    };
    webpage::snapshot_due(why, (since_ms >= 0).then_some(since_ms), has_one)
}

/// The size [w, h] (px) a picture of a `css_w` × `css_h` page is kept at, and its JPEG quality.
#[uniffi::export]
pub fn web_snapshot_size(css_w: u32, css_h: u32) -> Vec<u32> {
    let (w, h) = webpage::snapshot_size(css_w, css_h);
    vec![w, h, webpage::SNAPSHOT_QUALITY as u32]
}

/// How long a page draws nothing new after loading before it counts as settled (ms).
#[uniffi::export]
pub fn web_settle_ms() -> i64 {
    webpage::SETTLE_MS
}

#[uniffi::export]
impl SheetHandle {
    /// A web page's last picture (over the whole page; not among `images`), or null.
    pub fn web_snapshot(&self) -> Option<FfiImage> {
        lock(&self.sheet).web_snapshot().map(|i| FfiImage { id: i.id, blob: i.blob, x: i.x, y: i.y, w: i.w, h: i.h, plot: None, angle: i.angle })
    }
    /// Puts a stored blob (a JPEG of the page) as the web page's picture over the `w` × `h`
    /// page; false when it was that picture already. Not an undo step.
    pub fn set_web_snapshot(&self, blob: String, w: f32, h: f32) -> R<bool> {
        Ok(lock(&self.sheet).set_web_snapshot(&blob, w, h)?)
    }
    /// "Als Bild festhalten" on the sheet's side: the picture becomes an ordinary picture
    /// (its new id, or null without one).
    pub fn freeze_web_snapshot(&self) -> R<Option<String>> {
        Ok(lock(&self.sheet).freeze_web_snapshot()?)
    }
}

#[uniffi::export]
impl NotebookHandle {
    /// A web page's new address (web pages only): "Adresse ändern" as one page-history step
    /// (`step`), or where the page went inside (a link, back, forward) quietly.
    pub fn set_web_url(&self, node: String, url: String, step: bool) -> R<()> {
        let nb = lock(&self.nb);
        if step {
            nb.undoable(|nb| nb.set_web(&node, Some(&url)))?;
        } else {
            nb.set_web(&node, Some(&url))?;
        }
        Ok(())
    }
    /// "Als Bild festhalten" on the notebook's side: the web page becomes an ordinary page of
    /// its size (call the sheet's `freeze_web_snapshot` too). One page-history step.
    pub fn unweb(&self, node: String) -> R<()> {
        Ok(lock(&self.nb).undoable(|nb| nb.set_web(&node, None))?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_and_choices_come_through() {
        assert_eq!(web_formats().len(), webpage::FORMATS.len());
        let s = web_page_spec("https://example.org".into(), "a4".into()).unwrap();
        assert_eq!((s.width, s.height, s.web_url.as_deref()), (595.0, 842.0, Some("https://example.org")));
        assert!(web_page_spec("file:///x".into(), "a4".into()).is_none());
        assert_eq!(web_viewport(960.0, 540.0), vec![1280, 720]);
        let rects = vec![0.0, 0.0, 960.0, 540.0, 0.0, 5000.0, 960.0, 5540.0];
        assert_eq!(web_live_pages(vec!["a".into(), "b".into()], rects, vec![0.0, 0.0, 960.0, 600.0], 3, None), vec!["a".to_string()]);
        assert!(web_snapshot_due("asked".into(), 5, true));
        assert!(!web_snapshot_due("settled".into(), 5, true));
        assert!(web_snapshot_due("settled".into(), -1, true));
        assert_eq!(web_snapshot_size(2560, 1440)[..2], [1280, 720]);
        assert_eq!(web_format_name(960.0, 600.0), "Tablet");
    }
}
