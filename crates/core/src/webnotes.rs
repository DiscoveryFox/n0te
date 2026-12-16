//! A web page into the notes (both apps): "Ganze Seite als Seiten" — the WHOLE page (not only
//! what shows) as picture pages of a chosen format — and PDFs from the browser into the notebook.
//!
//! The apps take the picture the same way: they scroll the page step by step with the scripts
//! here ([`MEASURE_JS`], [`scroll_js`], [`HIDE_FIXED_JS`], [`restore_js`]), photograph what shows
//! after each step and keep the rows [`Walk`] says (fixed headers only once), then cut the long
//! picture into pages with [`plan`]: at the page width, each cut moved up into a gap between
//! lines when there is one near (rows that repeat, [`row_keys`]), else a plain cut; at most
//! [`MAX_PAGES`] pages / [`MAX_HEIGHT`] px. [`add_pages`] puts them into the notebook (one step
//! of the page undo), the page's title and address as a small text on the first one. Static:
//! the pages never change; ink goes on top as on any page.
//!
//! PDFs: a link (or download) that is a PDF ([`is_pdf`]) asks "Ins Notizbuch einfügen" |
//! "Herunterladen" | "Abbrechen"; inserting, the app downloads it itself (at most
//! [`MAX_PDF_BYTES`], web addresses only, its name from [`pdf_name`]) and opens its PDF import.

use crate::format::{MAX_PT, MIN_PT};
use crate::notebook::{Background, Notebook, SheetSpec};
use crate::store::Library;
use crate::{Error, Result};

/// The page formats a whole web page can become.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Format {
    /// A4 upright (the default).
    #[default]
    A4,
    /// A4 on its side.
    A4Landscape,
    /// A tablet's screen on its side, 16:10 (the Galaxy Tab S7 FE's).
    Tablet,
    /// One long page as wide as A4 (as long as the web page; longer than [`MAX_PT`]: more).
    Long,
}

impl Format {
    pub const ALL: [Format; 4] = [Format::A4, Format::A4Landscape, Format::Tablet, Format::Long];

    /// Its word (settings, between the apps and the core).
    pub fn key(self) -> &'static str {
        match self {
            Format::A4 => "a4",
            Format::A4Landscape => "a4-quer",
            Format::Tablet => "tablet",
            Format::Long => "lang",
        }
    }

    /// From its word (anything else: A4).
    pub fn from_key(k: &str) -> Format {
        Format::ALL.into_iter().find(|f| f.key() == k).unwrap_or_default()
    }

    /// What the dialog calls it.
    pub fn label(self) -> &'static str {
        match self {
            Format::A4 => "A4 hoch",
            Format::A4Landscape => "A4 quer",
            Format::Tablet => "Tablet 16:10",
            Format::Long => "Eine lange Seite",
        }
    }

    /// The page's width (pt).
    pub fn width(self) -> f32 {
        match self {
            Format::A4 | Format::Long => 595.0,
            Format::A4Landscape | Format::Tablet => 842.0,
        }
    }

    /// The page's height (pt); the long page's at most (its pages are as long as what they hold).
    pub fn height(self) -> f32 {
        match self {
            Format::A4 => 842.0,
            Format::A4Landscape => 595.0,
            Format::Tablet => 842.0 * 10.0 / 16.0,
            Format::Long => MAX_PT,
        }
    }
}

/// At most this many pages from one web page (the rest is left out, and the app says so).
pub const MAX_PAGES: usize = 20;
/// The picture of a web page at most this tall (px at its width, at most [`MAX_WIDTH`]).
pub const MAX_HEIGHT: u32 = 30_000;
/// The picture at most this wide (px): a wider one is made smaller first.
pub const MAX_WIDTH: u32 = 1600;
/// One picture on a page at most this tall (px): a long page gets several, one below the other
/// (a phone or tablet draws no picture taller than a few thousand px).
pub const TILE: u32 = 3000;
/// The first page's band at the top for the web page's title and address (pt).
pub const HEADER: f32 = 34.0;
/// A cut looks for a gap between lines in the last this much of a page.
const SEARCH: f32 = 0.15;
/// A gap of at least this many rows that look the same counts (a cut there cuts no text).
const MIN_GAP: u32 = 3;
/// Gaps longer than this are as good as each other (the one nearer the page's end wins).
const GAP_CAP: u32 = 24;

/// How tall (px) the picture of a web page `width` px wide may be for `format`: [`MAX_PAGES`]
/// pages of it, at most [`MAX_HEIGHT`].
pub fn max_height(format: Format, width: u32) -> u32 {
    let per_page = (format.height() / format.width() * width.max(1) as f32).ceil() as u64;
    (per_page * MAX_PAGES as u64).min(MAX_HEIGHT as u64) as u32
}

/// One number per row of an RGBA picture `width` px wide (rows top to bottom; alpha left out):
/// rows that look the same have the same number. What [`plan`] looks for gaps with.
pub fn row_keys(rgba: &[u8], width: u32) -> Vec<u64> {
    let stride = width as usize * 4;
    if stride == 0 {
        return Vec::new();
    }
    rgba.chunks_exact(stride)
        .map(|row| {
            row.as_chunks::<4>().0.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, p| {
                let v = u32::from_le_bytes([p[0], p[1], p[2], 0]) as u64;
                (h ^ v).wrapping_mul(0x0000_0100_0000_01b3)
            })
        })
        .collect()
}

/// A part of the picture on a page: rows `src_y .. src_y + src_h` of it, drawn at (`x`, `y`)
/// `w` × `h` pt on the page.
#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
    pub src_y: u32,
    pub src_h: u32,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// A page of the plan: its size (pt) and the parts of the picture on it, top to bottom.
#[derive(Debug, Clone, PartialEq)]
pub struct PagePlan {
    pub width: f32,
    pub height: f32,
    pub tiles: Vec<Tile>,
}

/// The picture cut into pages.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Plan {
    pub pages: Vec<PagePlan>,
    /// The picture went on beyond the last page ([`MAX_PAGES`]): the rest is left out.
    pub cut: bool,
}

impl Plan {
    /// All the tiles, page by page (the order the apps store their pictures in).
    pub fn tiles(&self) -> impl Iterator<Item = &Tile> {
        self.pages.iter().flat_map(|p| p.tiles.iter())
    }
}

/// Cuts a picture `width` × `height` px (its rows' [`row_keys`] in `keys`) into pages of
/// `format` at the page's width; with `header` the first page keeps [`HEADER`] at its top for
/// the title and address. A cut goes into the longest gap between lines (rows that repeat)
/// in the last [`SEARCH`] of a page, nearer the end when gaps are alike; without one it is a
/// plain cut.
pub fn plan(format: Format, width: u32, height: u32, keys: &[u64], header: bool) -> Plan {
    let mut out = Plan::default();
    if width == 0 || height == 0 {
        return out;
    }
    let pw = format.width();
    let k = pw / width as f32;
    let mut y = 0u32;
    while y < height && out.pages.len() < MAX_PAGES {
        let top = if out.pages.is_empty() && header { HEADER } else { 0.0 };
        let room = (((format.height() - top) / k).floor() as u32).max(1);
        let end = if y.saturating_add(room) >= height { height } else { cut_at(keys, y, y + room, room) };
        let rows = end - y;
        let ph = if format == Format::Long { (top + rows as f32 * k).clamp(MIN_PT, MAX_PT) } else { format.height() };
        let mut tiles = Vec::new();
        let mut s = y;
        while s < end {
            let h = (end - s).min(TILE);
            tiles.push(Tile { src_y: s, src_h: h, x: 0.0, y: top + (s - y) as f32 * k, w: pw, h: h as f32 * k });
            s += h;
        }
        out.pages.push(PagePlan { width: pw, height: ph, tiles });
        y = end;
    }
    out.cut = y < height;
    out
}

/// Where a page from row `start` that would end at `ideal` (exclusive) ends: in the middle of
/// the best gap above `ideal` (see [`plan`]), else at `ideal`.
fn cut_at(keys: &[u64], start: u32, ideal: u32, room: u32) -> u32 {
    let n = keys.len() as u32;
    if ideal >= n || ideal <= start + 1 {
        return ideal;
    }
    // A cut at c (between rows c-1 and c) cuts nothing when the two rows are the same.
    let clean = |c: u32| c > 0 && c < n && keys[(c - 1) as usize] == keys[c as usize];
    let lo = start.max(ideal.saturating_sub(((room as f32 * SEARCH) as u32).max(4))) + 1;
    let mut best: Option<(u32, u32)> = None;
    let mut c = ideal;
    while c >= lo {
        if !clean(c) {
            c -= 1;
            continue;
        }
        // The gap: every clean cut next to this one (down past `ideal` too, for its length).
        let mut a = c;
        while a > lo && clean(a - 1) {
            a -= 1;
        }
        let mut b = c;
        while clean(b + 1) {
            b += 1;
        }
        let len = (b - a + 2).min(GAP_CAP);
        let mid = (a + (b - a) / 2).min(ideal);
        if best.is_none_or(|(l, _)| len > l) {
            best = Some((len, mid));
        }
        if a <= lo {
            break;
        }
        c = a - 1;
    }
    best.filter(|(l, _)| *l >= MIN_GAP).map_or(ideal, |(_, m)| m)
}

// --- taking the picture: scrolling step by step --------------------------------------------------

/// Asks the page where it is scrolled to, how much shows and how long it is (CSS px):
/// `[scrollY, innerHeight, innerWidth, height]` as JSON ([`Measure::parse`]).
pub const MEASURE_JS: &str = "(function(){var d=document,e=d.documentElement,b=d.body;return JSON.stringify([window.scrollY,window.innerHeight,window.innerWidth,Math.max(e?e.scrollHeight:0,b?b.scrollHeight:0,e?e.clientHeight:0)]);})()";

/// Scrolls the page to `y` (CSS px); answers where it went (as JSON, a number).
pub fn scroll_js(y: f32) -> String {
    format!("(function(){{window.scrollTo(0,{});return JSON.stringify(window.scrollY);}})()", y.max(0.0).round())
}

/// Hides what stays in place while the page scrolls (fixed and sticky headers, cookie bars,
/// buttons): after the first step they would show again in every one. [`restore_js`] brings
/// them back.
pub const HIDE_FIXED_JS: &str = "(function(){var n=0,all=document.querySelectorAll('body *');for(var i=0;i<all.length;i++){var e=all[i],p=getComputedStyle(e).position;if((p==='fixed'||p==='sticky')&&e.style.visibility!=='hidden'){e.setAttribute('data-n0te-hidden',e.style.visibility||'-');e.style.visibility='hidden';n++;}}return JSON.stringify(n);})()";

/// Brings back what [`HIDE_FIXED_JS`] hid and scrolls back to `y` (where the person was).
pub fn restore_js(y: f32) -> String {
    format!(
        "(function(){{var all=document.querySelectorAll('[data-n0te-hidden]');for(var i=0;i<all.length;i++){{var e=all[i],v=e.getAttribute('data-n0te-hidden');e.style.visibility=v==='-'?'':v;e.removeAttribute('data-n0te-hidden');}}window.scrollTo(0,{});return JSON.stringify(window.scrollY);}})()",
        y.max(0.0).round()
    )
}

/// What [`MEASURE_JS`] answered (CSS px).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measure {
    pub scroll_y: f32,
    pub view_h: f32,
    pub view_w: f32,
    pub doc_h: f32,
}

impl Measure {
    /// From the script's answer (None: not what it answers; a page with nothing to show).
    pub fn parse(json: &str) -> Option<Measure> {
        let v: Vec<f64> = serde_json::from_str(unquote(json).trim()).ok()?;
        let [y, h, w, d] = v.as_slice() else { return None };
        let m = Measure { scroll_y: *y as f32, view_h: *h as f32, view_w: *w as f32, doc_h: *d as f32 };
        (m.view_h >= 1.0 && m.view_w >= 1.0 && m.doc_h.is_finite() && m.scroll_y.is_finite()).then_some(m)
    }
}

/// A number a script answered (`"12"`, `12`, `"\"12\""`; None: none).
pub fn answered_number(json: &str) -> Option<f32> {
    let s = unquote(json);
    serde_json::from_str::<f64>(s.trim()).ok().map(|v| v as f32).filter(|v| v.is_finite())
}

/// What a script answered with `JSON.stringify`, unwrapped once more when an engine hands it
/// back as a JSON string itself (WebView2 does).
fn unquote(s: &str) -> std::borrow::Cow<'_, str> {
    let t = s.trim();
    if t.starts_with('"')
        && let Ok(inner) = serde_json::from_str::<String>(t)
    {
        return inner.into();
    }
    t.into()
}

/// The walk down a page: where to scroll next and which rows of each picture to keep, so the
/// pictures join without a gap or a row twice. All CSS px, except the rows (picture px).
#[derive(Debug, Clone, PartialEq)]
pub struct Walk {
    view_h: f32,
    /// Where the picture ends (the page's end, or where it is cut).
    end: f32,
    /// Down to here the picture has it.
    done: f32,
    /// The page stopped scrolling before its end (it can't be walked further).
    stuck: bool,
}

impl Walk {
    /// A walk down the page `m` measured, at most `max` CSS px of it.
    pub fn new(m: &Measure, max: f32) -> Walk {
        Walk { view_h: m.view_h.max(1.0), end: m.doc_h.max(m.view_h).min(max.max(1.0)), done: 0.0, stuck: false }
    }

    /// Takes at most `max` CSS px of the page (known once the first picture says its scale).
    pub fn limit(&mut self, max: f32) {
        self.end = self.end.min(max.max(self.done + 1.0));
    }

    /// Where to scroll for the next picture (None: done).
    pub fn next(&self) -> Option<f32> {
        (!self.stuck && self.done < self.end - 0.5).then_some(self.done)
    }

    /// A picture `px_h` px tall taken with the page scrolled to `at`: the rows of it to keep
    /// (`from .. to`, picture px); the walk goes on below them.
    pub fn take(&mut self, at: f32, px_h: u32) -> (u32, u32) {
        let scale = px_h as f32 / self.view_h;
        let bottom = (at + self.view_h).min(self.end);
        if bottom <= self.done + 0.5 {
            // The page doesn't scroll any further (its end came sooner than it said).
            self.stuck = true;
            return (0, 0);
        }
        let from = ((self.done - at).max(0.0) * scale).round() as u32;
        let to = (((bottom - at) * scale).round() as u32).min(px_h);
        self.done = bottom;
        (from.min(to), to)
    }

    /// How far it is (0..1).
    pub fn progress(&self) -> f32 {
        if self.end <= 0.0 { 1.0 } else { (self.done / self.end).clamp(0.0, 1.0) }
    }

    /// The page's end came before the picture was as long as asked: true when it was cut.
    pub fn cut(&self, doc_h: f32) -> bool {
        self.end + 0.5 < doc_h
    }
}

// --- into the notebook ---------------------------------------------------------------------------------

/// Puts the pages of `plan` into notebook `nb` (id `notebook`) at `index` under `parent`, as
/// ONE step of the page undo: `blobs` are the stored pictures of its tiles in [`Plan::tiles`]'
/// order, `paper` the pages' background; `caption` (title and address) goes on the first page
/// as a small text. The pages' documents are saved; the notebook is the caller's to save.
/// Returns the new pages' (node, sheet id).
#[allow(clippy::too_many_arguments)]
pub fn add_pages(lib: &Library, nb: &Notebook, notebook: &str, parent: Option<&str>, index: usize, plan: &Plan, blobs: &[String], paper: Background, caption: &str) -> Result<Vec<(String, String)>> {
    add_pages_from(lib, nb, notebook, parent, index, plan, blobs, paper, caption, None, &[])
}

/// [`add_pages`] with where the web page came from (pkg2 Q): each new page keeps `source` as its
/// own (the notebook's "Quellen") and its part of the web page's text, `lines[i]` for page i
/// (`websource::lines_on_pages`), for the search.
#[allow(clippy::too_many_arguments)]
pub fn add_pages_from(lib: &Library, nb: &Notebook, notebook: &str, parent: Option<&str>, index: usize, plan: &Plan, blobs: &[String], paper: Background, caption: &str, source: Option<&crate::websource::Source>, lines: &[Vec<(String, crate::ink::Rect)>]) -> Result<Vec<(String, String)>> {
    if plan.pages.is_empty() || blobs.len() != plan.tiles().count() {
        return Err(Error::Invalid("no pictures for the pages".into()));
    }
    let made = nb.undoable(|nb| -> Result<Vec<(String, String)>> {
        let mut out = Vec::with_capacity(plan.pages.len());
        for (i, p) in plan.pages.iter().enumerate() {
            let spec = SheetSpec { width: p.width, height: p.height, background: paper, spacing: 20.0, pdf: None, gaps: Vec::new(), turns: 0, web: None };
            out.push(nb.add_sheet(parent, index.saturating_add(i), &spec)?);
        }
        Ok(out)
    })?;
    let mut blob = blobs.iter();
    for (i, ((_, sheet_id), p)) in made.iter().zip(&plan.pages).enumerate() {
        let sheet = lib.load_sheet(notebook, sheet_id)?;
        for t in &p.tiles {
            let Some(b) = blob.next() else { break };
            sheet.add_image(b, t.x, t.y, t.w, t.h)?;
        }
        if i == 0 && !caption.trim().is_empty() {
            sheet.add_text_box(24.0, 7.0, (p.width - 48.0).max(40.0), 8.0, caption.trim())?;
        }
        if let Some(src) = source {
            sheet.set_page_source(src)?;
        }
        if let Some(l) = lines.get(i).filter(|l| !l.is_empty()) {
            sheet.set_web_lines(l)?;
        }
        lib.save_sheet(notebook, sheet_id, &sheet)?;
    }
    Ok(made)
}

// --- PDFs from the browser --------------------------------------------------------------------------

/// A PDF from the browser at most this big (bytes).
pub const MAX_PDF_BYTES: u64 = 200 * 1024 * 1024;

/// Whether a link or download is a PDF: its type says so (`application/pdf`, also
/// `application/x-pdf`), or, for a type that says nothing (`application/octet-stream`, none),
/// its file name or address ends in `.pdf`.
pub fn is_pdf(url: &str, mime: &str, file_name: &str) -> bool {
    let mime = mime.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    if mime == "application/pdf" || mime == "application/x-pdf" {
        return true;
    }
    let vague = mime.is_empty() || mime == "application/octet-stream" || mime == "binary/octet-stream" || mime == "application/download" || mime == "application/force-download";
    let pdf_end = |s: &str| s.trim().to_ascii_lowercase().ends_with(".pdf");
    vague && (pdf_end(file_name) || pdf_end(url_path(url)))
}

/// The address's path (no query, no fragment).
pub(crate) fn url_path(url: &str) -> &str {
    let u = url.trim();
    let rest = u.split_once("://").map_or(u, |(_, r)| r);
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    rest.find('/').map_or("", |i| &rest[i..])
}

/// The PDF's name (without ".pdf"): from the server's `Content-Disposition` (filename*, then
/// filename), else the address's last part, else "Webseite"; safe for any file system (no
/// folders, no odd characters, not too long).
pub fn pdf_name(url: &str, disposition: &str) -> String {
    let from_header = disposition_name(disposition);
    let from_url = url_path(url).rsplit('/').next().map(percent_decode).unwrap_or_default();
    let raw = from_header.filter(|n| !n.trim().is_empty()).unwrap_or(from_url);
    let raw = raw.rsplit(['/', '\\']).next().unwrap_or("").trim();
    let stem = if raw.to_ascii_lowercase().ends_with(".pdf") { &raw[..raw.len() - 4] } else { raw };
    let safe: String = stem.chars().map(|c| if c.is_alphanumeric() || " -_.,()".contains(c) { c } else { '_' }).take(100).collect();
    let safe = safe.trim().trim_matches('.').trim().to_string();
    if safe.is_empty() || safe.chars().all(|c| c == '_') { "Webseite".to_string() } else { safe }
}

/// The file name a `Content-Disposition` header gives (RFC 6266: `filename*=UTF-8''…` first).
pub(crate) fn disposition_name(h: &str) -> Option<String> {
    let mut plain = None;
    for part in h.split(';').map(str::trim) {
        let Some((k, v)) = part.split_once('=') else { continue };
        let k = k.trim().to_ascii_lowercase();
        let v = v.trim();
        if k == "filename*" {
            let v = v.trim_matches('"');
            let enc = v.splitn(3, '\'').nth(2).unwrap_or(v);
            return Some(percent_decode(enc));
        }
        if k == "filename" {
            plain = Some(v.trim_matches('"').to_string());
        }
    }
    plain
}

pub(crate) fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Whether bytes from a server are a PDF (its mark in the first KiB).
pub fn looks_like_pdf(head: &[u8]) -> bool {
    head.windows(5).take(1024).any(|w| w == b"%PDF-")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture `w` wide: `lines` text lines (rows that all differ) of `line` rows, `gap` rows
    /// of white between them.
    fn text_keys(lines: usize, line: u32, gap: u32) -> Vec<u64> {
        let mut keys = Vec::new();
        let mut n = 1u64;
        for _ in 0..lines {
            for _ in 0..line {
                n += 1;
                keys.push(n);
            }
            keys.extend(std::iter::repeat_n(0, gap as usize));
        }
        keys
    }

    #[test]
    fn formats_have_their_sizes_and_words() {
        assert_eq!((Format::A4.width(), Format::A4.height()), (595.0, 842.0));
        assert_eq!((Format::A4Landscape.width(), Format::A4Landscape.height()), (842.0, 595.0));
        assert!((Format::Tablet.width() / Format::Tablet.height() - 1.6).abs() < 1e-3, "16:10");
        for f in Format::ALL {
            assert_eq!(Format::from_key(f.key()), f);
        }
        assert_eq!(Format::from_key("?"), Format::A4);
        assert_eq!(Format::default(), Format::A4);
    }

    #[test]
    fn rows_that_look_alike_have_one_key() {
        let mut px = vec![255u8; 4 * 3 * 4];
        // Row 2 has a dark pixel; alpha alone makes no difference.
        px[2 * 12 + 4..2 * 12 + 8].copy_from_slice(&[0, 0, 0, 255]);
        px[3] = 0;
        let k = row_keys(&px, 3);
        assert_eq!(k.len(), 4);
        assert_eq!(k[0], k[1]);
        assert_ne!(k[1], k[2]);
        assert_eq!(k[1], k[3]);
        assert!(row_keys(&px, 0).is_empty());
    }

    #[test]
    fn a_cut_goes_into_a_gap_between_lines_never_through_one() {
        // 1000 px wide on A4: a page holds 1415 rows (k = 0.595 pt/px). Lines of 30 rows with
        // gaps of 8: the plain cut would land inside a line.
        let keys = text_keys(200, 30, 8);
        let h = keys.len() as u32;
        let p = plan(Format::A4, 1000, h, &keys, false);
        assert!(p.pages.len() >= 2);
        for page in &p.pages {
            assert_eq!((page.width, page.height), (595.0, 842.0));
            let t = page.tiles.last().unwrap();
            let end = t.src_y + t.src_h;
            if end < h {
                // The rows either side of the cut are the same (white): no line is cut.
                assert_eq!(keys[(end - 1) as usize], keys[end as usize], "cut at {end} goes through a line");
                // … and the page is still nearly full.
                assert!((t.y + t.h) > 842.0 * 0.85, "{page:?}");
            }
        }
        // The pages follow on without a row twice or left out.
        let mut y = 0;
        for t in p.tiles() {
            assert_eq!(t.src_y, y);
            y += t.src_h;
        }
        assert_eq!(y, h);
        assert!(!p.cut);
    }

    #[test]
    fn without_a_gap_the_cut_is_plain_and_a_wide_gap_wins_over_a_narrow_one() {
        // Every row different (a photo): plain cuts at the page's height.
        let keys: Vec<u64> = (0..3000).collect();
        let p = plan(Format::A4, 1000, 3000, &keys, false);
        let room = (842.0f32 / 0.595).floor() as u32;
        assert_eq!(p.pages[0].tiles[0].src_h, room);
        // A narrow gap (4 rows) right at the end and a paragraph gap (16 rows) a bit higher:
        // the paragraph's middle.
        let mut keys: Vec<u64> = (0..3000).map(|i| i + 10).collect();
        for r in room - 4..room {
            keys[r as usize] = 1;
        }
        for r in room - 120..room - 104 {
            keys[r as usize] = 2;
        }
        let p = plan(Format::A4, 1000, 3000, &keys, false);
        let end = p.pages[0].tiles[0].src_h;
        assert!((room - 119..room - 104).contains(&end), "{end} (room {room})");
    }

    #[test]
    fn the_first_page_keeps_room_for_the_title_and_long_pictures_go_in_tiles() {
        let keys: Vec<u64> = (0..2000).collect();
        let p = plan(Format::A4, 1000, 2000, &keys, true);
        let t = &p.pages[0].tiles[0];
        assert_eq!(t.y, HEADER);
        assert!(t.y + t.h <= 842.0 + 0.01);
        assert_eq!(p.pages[1].tiles[0].y, 0.0);
        // One long page: as long as the picture, in tiles of at most TILE px.
        let keys: Vec<u64> = (0..7000).collect();
        let p = plan(Format::Long, 1000, 7000, &keys, true);
        assert_eq!(p.pages.len(), 1);
        let page = &p.pages[0];
        assert!((page.height - (HEADER + 7000.0 * 0.595)).abs() < 0.5, "{}", page.height);
        assert_eq!(page.tiles.iter().map(|t| t.src_h).collect::<Vec<_>>(), vec![3000, 3000, 1000]);
        assert!((page.tiles[1].y - (page.tiles[0].y + page.tiles[0].h)).abs() < 0.01, "tiles join");
    }

    #[test]
    fn too_long_a_page_is_cut_after_the_last_page_allowed() {
        let keys: Vec<u64> = (0..60_000).collect();
        let p = plan(Format::A4Landscape, 1000, 60_000, &keys, false);
        assert_eq!(p.pages.len(), MAX_PAGES);
        assert!(p.cut);
        // What may be taken at all, so no more is photographed than goes onto pages.
        assert_eq!(max_height(Format::A4, 1000), 1416 * 20);
        assert_eq!(max_height(Format::Long, 1000), MAX_HEIGHT);
        assert_eq!(max_height(Format::A4Landscape, 1000), 707 * 20);
        assert!(plan(Format::A4, 0, 10, &[], false).pages.is_empty());
    }

    #[test]
    fn the_walk_joins_pictures_without_a_gap_or_a_row_twice() {
        // A page 1000 CSS px long seen 400 at a time, pictures at 2 px per CSS px.
        let m = Measure { scroll_y: 120.0, view_h: 400.0, view_w: 800.0, doc_h: 1000.0 };
        let mut w = Walk::new(&m, 5000.0);
        assert_eq!(w.next(), Some(0.0));
        assert_eq!(w.take(0.0, 800), (0, 800));
        assert_eq!(w.next(), Some(400.0));
        assert_eq!(w.take(400.0, 800), (0, 800));
        // The last step: the page can only scroll to 600 (1000 - 400): the rows from 800 on.
        assert_eq!(w.next(), Some(800.0));
        assert_eq!(w.take(600.0, 800), (400, 800));
        assert_eq!(w.next(), None);
        assert!(!w.cut(1000.0));
        assert_eq!(w.progress(), 1.0);
        // Limited: it stops there and says the page was cut.
        let mut w = Walk::new(&m, 5000.0);
        w.limit(500.0);
        assert_eq!(w.take(0.0, 800), (0, 800));
        assert_eq!(w.take(400.0, 800), (0, 200));
        assert_eq!(w.next(), None);
        assert!(w.cut(1000.0));
        // A page that stops scrolling: the walk ends instead of going round.
        let mut w = Walk::new(&m, 5000.0);
        w.take(0.0, 800);
        assert_eq!(w.take(0.0, 800), (0, 0));
        assert_eq!(w.next(), None);
    }

    #[test]
    fn scripts_answer_what_the_walk_reads() {
        assert_eq!(Measure::parse("[10,400,800,2000]"), Some(Measure { scroll_y: 10.0, view_h: 400.0, view_w: 800.0, doc_h: 2000.0 }));
        // WebView2 hands back a JSON string of the JSON.
        assert_eq!(Measure::parse("\"[0,400,800,2000.5]\"").map(|m| m.doc_h), Some(2000.5));
        assert_eq!(Measure::parse("[0,0,800,10]"), None);
        assert_eq!(Measure::parse("nope"), None);
        assert_eq!(answered_number("\"240\""), Some(240.0));
        assert_eq!(answered_number("240.5"), Some(240.5));
        assert_eq!(answered_number("null"), None);
        assert!(scroll_js(-5.0).contains("scrollTo(0,0)"));
        assert!(restore_js(12.4).contains("scrollTo(0,12)"));
    }

    #[test]
    fn pages_go_into_the_notebook_with_their_pictures_and_the_link() {
        let root = std::env::temp_dir().join(format!("n0te-webnotes-{}-{}", std::process::id(), crate::ids::new_id(3)));
        let lib = Library::open(&root).unwrap();
        let nb = lib.create_notebook("Web").unwrap();
        let id = nb.id();
        nb.add_sheet(None, 0, &SheetSpec::a4(Background::Blank)).unwrap();
        let keys: Vec<u64> = (0..2000).collect();
        let p = plan(Format::A4, 1000, 2000, &keys, true);
        let blobs: Vec<String> = p.tiles().map(|_| lib.put_blob(b"jpeg").unwrap()).collect();
        let made = add_pages(&lib, &nb, &id, None, 1, &p, &blobs, Background::Lines, "Titel\nhttps://example.org/a").unwrap();
        assert_eq!(made.len(), 2);
        let order = nb.sheet_order();
        assert_eq!(order.len(), 3);
        assert_eq!(order[1], made[0].1, "after the first page");
        let first = lib.load_sheet(&id, &made[0].1).unwrap();
        assert_eq!(first.images().len(), 1);
        assert_eq!(first.images()[0].y, HEADER);
        assert!(first.text_boxes().iter().any(|t| t.text.contains("https://example.org/a")), "the link on the first page");
        let second = lib.load_sheet(&id, &made[1].1).unwrap();
        assert_eq!((second.images().len(), second.text_boxes().len()), (1, 0));
        let specs = nb.sheet_specs();
        assert_eq!(specs[&made[1].1].background, Background::Lines);
        // One step of the undo takes all of them back.
        assert!(nb.undo().unwrap());
        assert_eq!(nb.sheet_order().len(), 1);
        // Pictures and plan must match.
        assert!(add_pages(&lib, &nb, &id, None, 0, &p, &blobs[..1], Background::Blank, "").is_err());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn pages_of_a_web_page_keep_its_source_and_text_and_make_the_quellen() {
        use crate::websource::{self, Source};
        let root = std::env::temp_dir().join(format!("n0te-webnotes-src-{}-{}", std::process::id(), crate::ids::new_id(3)));
        let lib = Library::open(&root).unwrap();
        let nb = lib.create_notebook("Web").unwrap();
        let id = nb.id();
        let (_, first) = nb.add_sheet(None, 0, &SheetSpec::a4(Background::Blank)).unwrap();
        // A picture from another page on page 1.
        let pic = Source::new("Bilder", "https://b.de/", 100, "2026-12-14").unwrap();
        let s1 = lib.load_sheet(&id, &first).unwrap();
        s1.add_image_from("blob", 0.0, 0.0, 10.0, 10.0, &pic).unwrap();
        lib.save_sheet(&id, &first, &s1).unwrap();
        let keys: Vec<u64> = (0..2000).collect();
        let p = plan(Format::A4, 1000, 2000, &keys, true);
        let blobs: Vec<String> = p.tiles().map(|_| lib.put_blob(b"jpeg").unwrap()).collect();
        let src = Source::new("Pythagoras", "https://a.de/p", 200, "2026-12-15").unwrap();
        let lines = websource::lines_on_pages(&[websource::WebLine { text: "Hypotenuse".into(), x: 0.0, y: 1500.0, w: 100.0, h: 20.0 }], &p, 1.0);
        let made = add_pages_from(&lib, &nb, &id, None, 1, &p, &blobs, Background::Blank, "Pythagoras\nhttps://a.de/p", Some(&src), &lines).unwrap();
        let second = lib.load_sheet(&id, &made[1].1).unwrap();
        assert_eq!(second.page_source(), Some(src.clone()));
        assert_eq!(second.search("hypotenuse", 595.0).len(), 1, "the text on the page it is on");
        assert!(lib.load_sheet(&id, &made[0].1).unwrap().search("hypotenuse", 595.0).is_empty());
        // "Quellen": both pages of the web page once (pages 2 and 3), then the picture's.
        let list = websource::notebook_sources(&lib, &nb, &id);
        assert_eq!(list.len(), 2);
        assert_eq!((list[0].source.url.as_str(), list[0].pages.clone()), ("https://a.de/p", vec![2, 3]));
        assert_eq!((list[1].source.title.as_str(), list[1].pages.clone()), ("Bilder", vec![1]));
        let (_, page) = websource::add_sources_page(&lib, &nb, &id, &list).unwrap();
        assert_eq!(nb.sheet_order().last(), Some(&page), "at the end");
        assert_eq!(nb.sheet_specs()[&page].background, Background::Text);
        assert!(lib.load_sheet(&id, &page).unwrap().page_text().starts_with("# Quellen\n\n1. Pythagoras — [a.de/p](https://a.de/p)"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn pdfs_are_known_by_type_or_name_and_named_safely() {
        assert!(is_pdf("https://x.org/get?id=4", "application/pdf; charset=binary", ""));
        assert!(is_pdf("https://x.org/a/Folien.PDF?v=2", "application/octet-stream", ""));
        assert!(is_pdf("https://x.org/download", "", "skript.pdf"));
        assert!(!is_pdf("https://x.org/a.pdf", "text/html", ""), "a page about a PDF is a page");
        assert!(!is_pdf("https://x.org/file.zip", "application/zip", ""));
        assert_eq!(pdf_name("https://x.org/kurs/Vorlesung%2003.pdf?x=1", ""), "Vorlesung 03");
        assert_eq!(pdf_name("https://x.org/get", "attachment; filename=\"Blatt 1.pdf\""), "Blatt 1");
        assert_eq!(pdf_name("https://x.org/get", "attachment; filename=\"a.pdf\"; filename*=UTF-8''%C3%9Cbung%201.pdf"), "Übung 1");
        assert_eq!(pdf_name("https://x.org/get", "attachment; filename=\"../../etc/passwd\""), "passwd");
        assert_eq!(pdf_name("https://x.org/", ""), "Webseite");
        assert_eq!(pdf_name("https://x.org/a:b*c.pdf", ""), "a_b_c");
        assert!(looks_like_pdf(b"%PDF-1.7\n..."));
        assert!(looks_like_pdf(b"\xef\xbb\xbf%PDF-1.4"));
        assert!(!looks_like_pdf(b"<html>"));
        assert_eq!(MAX_PDF_BYTES, 200 * 1024 * 1024);
    }
}
