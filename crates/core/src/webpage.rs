//! Live web pages as pages of a notebook ("Webseite" in "+", "Als Live-Seite einfügen" in the
//! web pane): a page of a fixed format whose paper is a web page, live on every device that
//! shows it (scroll, click and type on it with a finger or the mouse; the pen writes on it). The
//! rules every app shares:
//!
//! - the page is an ordinary sheet whose [`SheetSpec::web`] holds the address, at one of the
//!   [`FORMATS`] (A4, a tablet's or a laptop's screen, a square); it doesn't turn, and space
//!   doesn't go into it;
//! - its web page is laid out [`viewport`] CSS px wide (wide enough for a desktop layout, so
//!   text stays readable when zoomed in), as tall as the format asks;
//! - only a few web pages run at once ([`MAX_LIVE`], the ones nearest the middle of the view
//!   among those in or near it: [`live_pages`]); the others show their last picture;
//! - that picture ([`crate::sheet::Sheet::web_snapshot`], a JPEG of at most [`SNAPSHOT_MAX_W`]
//!   px) is taken by the device showing it live once it has settled, when it goes out of view
//!   and on "Aktualisieren", never more often than every [`SNAPSHOT_GAP_MS`] otherwise
//!   ([`snapshot_due`]). Exports, outlines, other devices before their page has loaded and apps
//!   that predate web pages show it.

use crate::ink::Rect;
use crate::notebook::{Background, SheetSpec};

/// A web page's format: its size in page points (1 pt = 1/72 inch), as it lies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Format {
    pub id: &'static str,
    pub name: &'static str,
    pub width: f32,
    pub height: f32,
}

/// The formats offered for a web page (the picker's order).
pub const FORMATS: &[Format] = &[
    Format { id: "a4", name: "A4 hoch", width: 595.0, height: 842.0 },
    Format { id: "a4-landscape", name: "A4 quer", width: 842.0, height: 595.0 },
    // 16:10 like a tablet held sideways (Galaxy Tab S7 FE: 2560 × 1600).
    Format { id: "tablet", name: "Tablet", width: 960.0, height: 600.0 },
    // 16:9 like a laptop's screen.
    Format { id: "laptop", name: "Laptop", width: 960.0, height: 540.0 },
    Format { id: "square", name: "Quadrat", width: 700.0, height: 700.0 },
];

/// The format a new web page gets unless one is picked.
pub const DEFAULT_FORMAT: &str = "tablet";

/// At most this many web pages run at once on a device (the rest show their picture).
pub const MAX_LIVE: usize = 3;

/// A picture is kept at most this wide (px); its height follows the page.
pub const SNAPSHOT_MAX_W: u32 = 1280;
/// Its JPEG quality.
pub const SNAPSHOT_QUALITY: u8 = 80;
/// A picture is taken at most this often (ms) unless asked for ("Aktualisieren").
pub const SNAPSHOT_GAP_MS: i64 = 30_000;
/// A page has settled when it drew nothing new for this long (ms) after loading.
pub const SETTLE_MS: i64 = 1500;

/// The CSS width a web page is laid out at: landscape formats as a laptop's browser, upright
/// and square ones a little narrower (still a desktop layout, not a phone's).
pub const CSS_WIDE: u32 = 1280;
pub const CSS_NARROW: u32 = 1000;

/// The format with this id.
pub fn format(id: &str) -> Option<&'static Format> {
    FORMATS.iter().find(|f| f.id == id)
}

/// The format a page of `width` × `height` pt has (within 1.5 pt), if it is one of [`FORMATS`].
pub fn format_of(width: f32, height: f32) -> Option<&'static Format> {
    FORMATS.iter().find(|f| (f.width - width).abs() <= 1.5 && (f.height - height).abs() <= 1.5)
}

/// What the format of a page of this size is called ("Tablet", "A4 quer", or its size).
pub fn describe(width: f32, height: f32) -> String {
    format_of(width, height).map_or_else(|| crate::format::describe(width, height), |f| f.name.to_string())
}

/// A new web page: `url` (a web page only, else None) at format `format_id` (an unknown one:
/// [`DEFAULT_FORMAT`]).
pub fn new_spec(url: &str, format_id: &str) -> Option<SheetSpec> {
    let url = url.trim();
    if !crate::webshare::is_web(url) {
        return None;
    }
    let f = format(format_id).or_else(|| format(DEFAULT_FORMAT))?;
    Some(SheetSpec { width: f.width, height: f.height, background: Background::Blank, spacing: 20.0, pdf: None, gaps: Vec::new(), turns: 0, web: Some(url.to_string()) })
}

/// The CSS size a web page of `width` × `height` pt is laid out at (px): [`CSS_WIDE`] wide when
/// it lies in landscape, else [`CSS_NARROW`]; as tall as the page's shape asks.
pub fn viewport(width: f32, height: f32) -> (u32, u32) {
    if !(width > 0.0 && height > 0.0 && width.is_finite() && height.is_finite()) {
        return (CSS_WIDE, CSS_WIDE * 10 / 16);
    }
    let w = if width > height * 1.05 { CSS_WIDE } else { CSS_NARROW };
    let h = (w as f32 * height / width).round().clamp(64.0, 8192.0) as u32;
    (w, h)
}

/// Where page point (`x`, `y`) of a `width` × `height` pt web page is on the web page (CSS px).
pub fn to_css(width: f32, height: f32, x: f32, y: f32) -> (f32, f32) {
    let (cw, ch) = viewport(width, height);
    if width <= 0.0 || height <= 0.0 {
        return (0.0, 0.0);
    }
    ((x * cw as f32 / width).clamp(0.0, cw as f32), (y * ch as f32 / height).clamp(0.0, ch as f32))
}

/// The web pages to run now: of `pages` (sheet id and where the page lies) those in or near
/// `view` (half a view around it), nearest its middle first, at most `max`. `keep` (the page
/// open full screen, or the one being used) runs first whatever else.
pub fn live_pages(pages: &[(String, Rect)], view: Rect, max: usize, keep: Option<&str>) -> Vec<String> {
    if max == 0 {
        return Vec::new();
    }
    let (vw, vh) = (view.x1 - view.x0, view.y1 - view.y0);
    let near = Rect { x0: view.x0 - vw / 2.0, y0: view.y0 - vh / 2.0, x1: view.x1 + vw / 2.0, y1: view.y1 + vh / 2.0 };
    let (cx, cy) = ((view.x0 + view.x1) / 2.0, (view.y0 + view.y1) / 2.0);
    // How far a page is from the middle of the view (0 when the middle is on it).
    let dist = |r: &Rect| {
        let dx = (r.x0 - cx).max(cx - r.x1).max(0.0);
        let dy = (r.y0 - cy).max(cy - r.y1).max(0.0);
        dx.hypot(dy)
    };
    let mut near_pages: Vec<(f32, &String)> = pages.iter().filter(|(id, r)| Some(id.as_str()) != keep && r.x0 < near.x1 && r.x1 > near.x0 && r.y0 < near.y1 && r.y1 > near.y0).map(|(id, r)| (dist(r), id)).collect();
    near_pages.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(b.1)));
    let mut out: Vec<String> = keep.filter(|k| pages.iter().any(|(id, _)| id == k)).map(str::to_string).into_iter().collect();
    out.extend(near_pages.into_iter().map(|(_, id)| id.clone()));
    out.truncate(max);
    out
}

/// Why a picture of a web page is taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Snap {
    /// The page settled (loaded, nothing drawn for [`SETTLE_MS`]).
    Settled,
    /// It stops running (out of view, the notebook closes).
    Leaving,
    /// "Aktualisieren" or a new address: as soon as it has settled, whenever the last was.
    Asked,
}

/// Whether a picture is due: `since_ms` since the last one this device took (None: none yet),
/// `has_one` whether the page has a picture at all (another device's counts). Asked for, or
/// none yet: always; else not more often than every [`SNAPSHOT_GAP_MS`].
pub fn snapshot_due(why: Snap, since_ms: Option<i64>, has_one: bool) -> bool {
    match why {
        Snap::Asked => true,
        _ if !has_one => true,
        _ => since_ms.is_none_or(|ms| ms >= SNAPSHOT_GAP_MS),
    }
}

/// The size a picture of a `css_w` × `css_h` page is kept at (px, at most [`SNAPSHOT_MAX_W`]
/// wide, the page's shape).
pub fn snapshot_size(css_w: u32, css_h: u32) -> (u32, u32) {
    let w = css_w.clamp(1, SNAPSHOT_MAX_W);
    let h = ((css_h as u64 * w as u64) / css_w.max(1) as u64).clamp(1, 8192) as u32;
    (w, h)
}

/// A web page's name in the outline and on its bar: its host ("wikipedia.org").
pub fn title(url: &str) -> String {
    crate::webshare::shown(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_make_web_pages_of_their_size_and_only_for_web_addresses() {
        let s = new_spec(" https://example.org/a ", "laptop").unwrap();
        assert_eq!((s.width, s.height, s.web.as_deref()), (960.0, 540.0, Some("https://example.org/a")));
        assert!(s.is_web() && !s.is_board());
        // An unknown format: the default one.
        let d = new_spec("http://x.test", "nope").unwrap();
        assert_eq!((d.width, d.height), (960.0, 600.0));
        assert!(new_spec("file:///etc/passwd", "a4").is_none());
        assert!(new_spec("javascript:alert(1)", "a4").is_none());
        assert_eq!(format_of(842.0, 595.0).map(|f| f.id), Some("a4-landscape"));
        assert_eq!(describe(960.0, 600.0), "Tablet");
        assert_eq!(describe(595.0, 842.0), "A4 hoch");
        for f in FORMATS {
            assert!(f.width >= crate::format::MIN_PT && f.height >= crate::format::MIN_PT && f.width <= crate::format::MAX_PT && f.height <= crate::format::MAX_PT, "{}", f.id);
        }
    }

    #[test]
    fn a_web_page_is_laid_out_at_its_formats_size_among_the_others() {
        let nb = crate::notebook::Notebook::create(1, "x").unwrap();
        nb.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
        let (_, web) = nb.add_sheet(None, 1, &new_spec("https://example.org/", "tablet").unwrap()).unwrap();
        let rows = nb.outline(true);
        let l = crate::layout::layout(&rows, &rows, crate::layout::Options::default());
        let p = l.sheets.iter().find(|p| p.sheet_id == web).expect("laid out");
        assert_eq!((p.rect.width(), p.rect.height()), (960.0, 600.0));
        assert!(p.spec.is_web() && !p.is_board());
        assert_eq!(crate::layout::display_size(&p.spec), (960.0, 600.0));
    }

    #[test]
    fn the_viewport_is_a_desktop_layout_in_the_page_shape() {
        assert_eq!(viewport(960.0, 540.0), (1280, 720));
        assert_eq!(viewport(960.0, 600.0), (1280, 800));
        assert_eq!(viewport(595.0, 842.0), (1000, 1415));
        assert_eq!(viewport(700.0, 700.0), (1000, 1000));
        // Nonsense sizes still give something to lay out.
        assert_eq!(viewport(0.0, f32::NAN), (1280, 800));
        // Page points to CSS px, clamped to the page.
        assert_eq!(to_css(960.0, 540.0, 480.0, 270.0), (640.0, 360.0));
        assert_eq!(to_css(960.0, 540.0, -5.0, 9999.0), (0.0, 720.0));
    }

    #[test]
    fn only_the_pages_nearest_the_view_run() {
        let page = |id: &str, y: f32| (id.to_string(), Rect::new(0.0, y, 960.0, y + 540.0));
        let pages = vec![page("a", 0.0), page("b", 600.0), page("c", 1200.0), page("d", 1690.0), page("e", 6000.0)];
        // Its middle at y 900; "near" reaches from 100 to 1700.
        let view = Rect::new(0.0, 500.0, 960.0, 1300.0);
        // b holds the middle, then c (300 away) and a (360); d is near but over the limit; e far away.
        assert_eq!(live_pages(&pages, view, 3, None), vec!["b", "c", "a"]);
        assert_eq!(live_pages(&pages, view, 10, None), vec!["b", "c", "a", "d"]);
        // The page used (or full screen) runs first, even far away.
        assert_eq!(live_pages(&pages, view, 3, Some("e")), vec!["e", "b", "c"]);
        assert_eq!(live_pages(&pages, view, 3, Some("gone")), vec!["b", "c", "a"]);
        assert!(live_pages(&pages, view, 0, None).is_empty());
    }

    #[test]
    fn pictures_are_taken_when_settled_but_not_too_often() {
        assert!(snapshot_due(Snap::Settled, None, false), "the first one");
        assert!(snapshot_due(Snap::Settled, Some(1000), false), "none on the page yet");
        assert!(!snapshot_due(Snap::Settled, Some(10_000), true));
        assert!(!snapshot_due(Snap::Leaving, Some(29_999), true));
        assert!(snapshot_due(Snap::Leaving, Some(SNAPSHOT_GAP_MS), true));
        assert!(snapshot_due(Snap::Settled, None, true), "not taken here yet");
        assert!(snapshot_due(Snap::Asked, Some(10), true));
        assert_eq!(snapshot_size(1280, 720), (1280, 720));
        assert_eq!(snapshot_size(2560, 1600), (1280, 800));
        assert_eq!(snapshot_size(1000, 1415), (1000, 1415));
    }
}
