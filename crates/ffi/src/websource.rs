//! From the web into the notebook with its source, for the Android app (pkg2 Q; core
//! `websource`, `linkcard`, `Sheet`'s web part): sources on pictures, quotes and cards, the line
//! under them, link cards (reading a page, the card's layout), a web page's text for the search,
//! a notebook's "Quellen". Kotlin takes pictures, fetches pages and draws; what is decided is
//! decided here.

use std::sync::atomic::{AtomicBool, Ordering};

use n0te_core::ink::Rect;
use n0te_core::linkcard::{self, CardInfo, CardMeta};
use n0te_core::websource::{self, Source};

use crate::{N0teError, NotebookHandle, SheetHandle, lock};

type R<T> = Result<T, N0teError>;

/// Where something came from (core `websource::Source`), with the line shown under it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiSource {
    pub title: String,
    pub url: String,
    pub at: u64,
    pub day: String,
    /// "Titel · host · 15.12.2026" (what shows under the thing).
    pub line: String,
}

impl From<Source> for FfiSource {
    fn from(s: Source) -> Self {
        FfiSource { line: s.line(), title: s.title, url: s.url, at: s.at, day: s.day }
    }
}

/// A source from Kotlin, checked again (Err: no web address).
fn checked(s: FfiSource) -> R<Source> {
    Source::new(&s.title, &s.url, s.at, &s.day).ok_or_else(|| N0teError::Failed { msg: "no web address".into() })
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// A source for the page `url` (titled `title`) taken now, the day in local time; null unless
/// it is a web address.
#[uniffi::export]
pub fn web_source_now(title: String, url: String) -> Option<FfiSource> {
    let at = now();
    Source::new(&title, &url, at, &n0te_platform::local_time(at)).map(Into::into)
}

/// The longest quote taken (characters).
#[uniffi::export]
pub fn web_quote_max() -> u32 {
    websource::QUOTE_MAX as u32
}

static SOURCES_SHOWN: AtomicBool = AtomicBool::new(true);

/// Einstellungen › Browser › "Quelle unter Eingefügtem zeigen": also what the PDF export prints.
#[uniffi::export]
pub fn web_sources_shown(on: bool) {
    SOURCES_SHOWN.store(on, Ordering::Relaxed);
}

pub(crate) fn sources_shown() -> bool {
    SOURCES_SHOWN.load(Ordering::Relaxed)
}

/// A thing from the web with its line: which object, a picture (else a quote), the line, where
/// it leads.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiSourceLine {
    pub id: String,
    pub image: bool,
    pub line: String,
    pub url: String,
}

/// A card's words and picture (core `linkcard::CardInfo`).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiCardInfo {
    pub url: String,
    pub title: String,
    pub description: String,
    pub site: String,
    /// The picture's blob ("" without) and its size (px).
    pub blob: String,
    pub pic_w: u32,
    pub pic_h: u32,
}

impl From<CardInfo> for FfiCardInfo {
    fn from(c: CardInfo) -> Self {
        FfiCardInfo { url: c.url, title: c.title, description: c.description, site: c.site, blob: c.blob, pic_w: c.pic_w, pic_h: c.pic_h }
    }
}

impl From<FfiCardInfo> for CardInfo {
    fn from(c: FfiCardInfo) -> Self {
        CardInfo { url: c.url, title: c.title, description: c.description, site: c.site, blob: c.blob, pic_w: c.pic_w, pic_h: c.pic_h }
    }
}

/// Where a card's parts go (core `linkcard::layout`, page points from its top-left corner):
/// `pic` x0, y0, x1, y1 (empty: no picture), `text` the same.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiCardLayout {
    pub w: f32,
    pub h: f32,
    pub pic: Vec<f32>,
    pub text: Vec<f32>,
    pub site_size: f32,
    pub title_size: f32,
    pub desc_size: f32,
    pub radius: f32,
    pub title_lines: u32,
    pub desc_lines: u32,
}

impl From<linkcard::CardLayout> for FfiCardLayout {
    fn from(l: linkcard::CardLayout) -> Self {
        let r = |r: Rect| vec![r.x0, r.y0, r.x1, r.y1];
        FfiCardLayout { w: l.w, h: l.h, pic: l.pic.map(r).unwrap_or_default(), text: r(l.text), site_size: l.site_size, title_size: l.title_size, desc_size: l.desc_size, radius: l.radius, title_lines: linkcard::TITLE_LINES as u32, desc_lines: linkcard::DESC_LINES as u32 }
    }
}

/// A link card on a page: its text box and what it shows, laid out.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiCard {
    pub id: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub size: f32,
    pub angle: f32,
    pub info: FfiCardInfo,
    pub layout: FfiCardLayout,
    /// The title shown (the page's, else its address).
    pub title: String,
}

/// What a page says about itself (core `linkcard::CardMeta`): its address, words, the address
/// of its preview picture ("" without).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiCardMeta {
    pub url: String,
    pub title: String,
    pub description: String,
    pub site: String,
    pub image: String,
}

impl From<CardMeta> for FfiCardMeta {
    fn from(m: CardMeta) -> Self {
        FfiCardMeta { url: m.url, title: m.title, description: m.description, site: m.site, image: m.image }
    }
}

impl From<FfiCardMeta> for CardMeta {
    fn from(m: FfiCardMeta) -> Self {
        CardMeta { url: m.url, title: m.title, description: m.description, site: m.site, image: m.image }
    }
}

/// The script that asks the open page about itself (its answer: [`link_card_from_dom`]).
#[uniffi::export]
pub fn link_card_js() -> String {
    linkcard::CARD_JS.into()
}

/// What the card script answered about the page at `page_url`.
#[uniffi::export]
pub fn link_card_from_dom(json: String, page_url: String) -> Option<FfiCardMeta> {
    linkcard::from_json(&json, &page_url).map(Into::into)
}

/// What a page's HTML (fetched directly, at most [`link_card_html_max`] bytes) says about it.
#[uniffi::export]
pub fn link_card_parse_html(html: String, page_url: String) -> Option<FfiCardMeta> {
    linkcard::parse_html(&html, &page_url).map(Into::into)
}

/// Just the address, when the page can't be read.
#[uniffi::export]
pub fn link_card_bare(url: String) -> Option<FfiCardMeta> {
    CardMeta::bare(&url).map(Into::into)
}

/// The card to store from what the page said and its picture (blob, px; "" / 0 without).
#[uniffi::export]
pub fn link_card_info(meta: FfiCardMeta, blob: String, pic_w: u32, pic_h: u32) -> FfiCardInfo {
    let m: CardMeta = meta.into();
    m.info((!blob.is_empty()).then_some((blob, pic_w, pic_h))).into()
}

/// How much HTML is read, how big a preview picture may be to download (bytes) and stored
/// (px on its long side), the width and font size a card is put on a page with.
#[uniffi::export]
pub fn link_card_html_max() -> u32 {
    linkcard::HTML_MAX as u32
}

#[uniffi::export]
pub fn link_card_picture_bytes() -> u32 {
    linkcard::PICTURE_BYTES as u32
}

#[uniffi::export]
pub fn link_card_picture_side() -> u32 {
    linkcard::PICTURE_SIDE
}

#[uniffi::export]
pub fn link_card_width() -> f32 {
    linkcard::WIDTH
}

#[uniffi::export]
pub fn link_card_size() -> f32 {
    linkcard::SIZE
}

/// Where a card's parts go at width `w` and font size `size` (a picture of `pic_w` × `pic_h`
/// px; 0: none) — core `linkcard::layout`.
#[uniffi::export]
pub fn link_card_layout(w: f32, size: f32, pic_w: u32, pic_h: u32) -> FfiCardLayout {
    linkcard::layout(w, size, (pic_w > 0 && pic_h > 0).then_some((pic_w, pic_h))).into()
}

/// An address on page `base` as a whole web address (null: no web address).
#[uniffi::export]
pub fn web_resolve(base: String, href: String) -> Option<String> {
    linkcard::resolve(&base, &href)
}

/// The script that reads the lines a page shows ([`web_text_script`] `view`: only what shows).
#[uniffi::export]
pub fn web_text_script(view: bool) -> String {
    websource::text_script(view)
}

/// A line of web text on a page (page points).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiWebLine {
    pub text: String,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

#[uniffi::export]
impl SheetHandle {
    /// A picture from the web with its source (one step).
    pub fn add_image_from(&self, blob: String, x: f32, y: f32, w: f32, h: f32, source: FfiSource) -> R<String> {
        Ok(lock(&self.sheet).add_image_from(&blob, x, y, w, h, &checked(source)?)?)
    }
    /// A quote from a web page as a text box with its source (one step).
    pub fn add_quote(&self, x: f32, y: f32, w: f32, size: f32, quote: String, source: FfiSource) -> R<String> {
        Ok(lock(&self.sheet).add_quote(x, y, w, size, &quote, &checked(source)?)?)
    }
    /// A quote at the end of a text page's body, with its source line (one step).
    pub fn quote_into_body(&self, quote: String, source: FfiSource) -> R<()> {
        Ok(lock(&self.sheet).quote_into_body(&quote, &checked(source)?)?)
    }
    /// A link as plain text (cards off) with its source, no line under it (one step).
    pub fn add_link_text(&self, x: f32, y: f32, w: f32, size: f32, text: String, source: FfiSource) -> R<String> {
        Ok(lock(&self.sheet).add_link_text(x, y, w, size, &text, &checked(source)?)?)
    }
    /// A link card (one step).
    pub fn add_card(&self, x: f32, y: f32, w: f32, size: f32, card: FfiCardInfo, source: FfiSource) -> R<String> {
        Ok(lock(&self.sheet).add_card(x, y, w, size, &card.into(), &checked(source)?)?)
    }
    /// The things with a line under them (pictures, quotes with a source).
    pub fn source_lines(&self) -> Vec<FfiSourceLine> {
        lock(&self.sheet).source_lines().into_iter().map(|l| FfiSourceLine { line: l.source.line(), url: l.source.url, id: l.id, image: l.image }).collect()
    }
    /// The page's link cards, laid out.
    pub fn cards(&self) -> Vec<FfiCard> {
        lock(&self.sheet).cards().into_iter().map(|c| FfiCard { layout: c.layout().into(), title: c.info.shown_title(), id: c.id, x: c.x, y: c.y, w: c.w, size: c.size, angle: c.angle, info: c.info.into() }).collect()
    }
    /// Whether text box `id` is a link card.
    pub fn is_card(&self, id: String) -> bool {
        lock(&self.sheet).is_card(&id)
    }
    /// A live page's source and the text it shows (what `web_text_script(true)` answered, its
    /// view `view_w` CSS px wide on a page `page_w` × `page_h` points), kept for the "Quellen"
    /// and the search; no step of the undo. Whether anything changed.
    pub fn set_web_page(&self, source: FfiSource, text_json: String, view_w: f32, page_w: f32, page_h: f32) -> R<bool> {
        let s = lock(&self.sheet);
        let mut changed = s.set_page_source(&checked(source)?)?;
        if !text_json.is_empty() {
            let lines = websource::lines_in_view(&websource::parse_lines(&text_json), view_w, page_w, page_h);
            changed |= s.set_web_lines(&lines)?;
        }
        Ok(changed)
    }
    /// The page's own source when it is made of a web page.
    pub fn page_source(&self) -> Option<FfiSource> {
        lock(&self.sheet).page_source().map(Into::into)
    }
    /// The web text kept with the page.
    pub fn web_lines(&self) -> Vec<FfiWebLine> {
        lock(&self.sheet).web_lines().into_iter().map(|(text, r)| FfiWebLine { text, x0: r.x0, y0: r.y0, x1: r.x1, y1: r.y1 }).collect()
    }
}

/// One source of a notebook's "Quellen": the source, its pages, as a reference.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiCited {
    pub source: FfiSource,
    pub pages: Vec<u32>,
    /// "S. 3, 5".
    pub pages_text: String,
    /// "Titel. https://… (abgerufen am 15.12.2026)".
    pub cite: String,
    /// "15.12.2026" ("" when unknown).
    pub date: String,
}

#[uniffi::export]
impl NotebookHandle {
    /// "Quellen": every source in the notebook, the same page once, newest first.
    pub fn sources(&self) -> Vec<FfiCited> {
        let id = self.id();
        let nb = lock(&self.nb);
        websource::notebook_sources(&self.lib.inner, &nb, &id)
            .into_iter()
            .map(|c| FfiCited { pages_text: c.pages_text(), cite: c.source.cite(), date: c.source.date_text(), source: c.source.into(), pages: c.pages })
            .collect()
    }
    /// The "Quellen" as plain text (one per line).
    pub fn sources_text(&self) -> String {
        let id = self.id();
        let nb = lock(&self.nb);
        websource::sources_text(&websource::notebook_sources(&self.lib.inner, &nb, &id))
    }
    /// "Als Seite einfügen": the "Quellen" as a text page at the end (one step of the page undo,
    /// saved); its sheet id.
    pub fn add_sources_page(&self) -> R<String> {
        let id = self.id();
        let nb = lock(&self.nb);
        let list = websource::notebook_sources(&self.lib.inner, &nb, &id);
        let (_, sheet) = websource::add_sources_page(&self.lib.inner, &nb, &id, &list)?;
        self.lib.inner.save_notebook(&nb)?;
        Ok(sheet)
    }
    /// "Ganze Seite als Seiten" with its source and text (core `webnotes::add_pages_from`):
    /// `text_json` what `web_text_script(false)` answered before the walk, `px_per_css` picture
    /// px per CSS px. Otherwise as `add_whole_pages`.
    #[allow(clippy::too_many_arguments)]
    pub fn add_whole_pages_from(&self, place: String, plan: crate::webnotes::FfiWholePlan, blobs: Vec<String>, paper: crate::FfiBackground, caption: String, source: Option<FfiSource>, text_json: String, px_per_css: f32) -> R<Vec<String>> {
        let id = self.id();
        let nb = lock(&self.nb);
        let (parent, index) = n0te_core::import::position(&nb.outline(true), &n0te_core::import::Place::from_key(&place));
        let plan: n0te_core::webnotes::Plan = plan.into();
        let lines = websource::lines_on_pages(&websource::parse_lines(&text_json), &plan, px_per_css);
        let src: Option<Source> = source.map(checked).transpose()?;
        let made = n0te_core::webnotes::add_pages_from(&self.lib.inner, &nb, &id, parent.as_deref(), index, &plan, &blobs, paper.into(), &caption, src.as_ref(), &lines)?;
        self.lib.inner.save_notebook(&nb)?;
        Ok(made.into_iter().map(|(_, s)| s).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_and_cards_cross_the_ffi() {
        let s = web_source_now("Titel".into(), "https://a.de/x".into()).unwrap();
        assert!(s.line.starts_with("Titel · a.de · ") && s.day.len() == 10, "{s:?}");
        assert!(web_source_now("x".into(), "file:///x".into()).is_none());
        assert_eq!(checked(s.clone()).unwrap().url, "https://a.de/x");
        assert!(checked(FfiSource { url: "javascript:x".into(), ..s }).is_err());
        let meta = link_card_parse_html("<title>T</title><meta property=og:image content=/p.png>".into(), "https://a.de/".into()).unwrap();
        assert_eq!(meta.image, "https://a.de/p.png");
        let info = link_card_info(meta, "ab".repeat(32), 10, 5);
        assert_eq!(info.site, "a.de");
        let l = FfiCardLayout::from(linkcard::layout(link_card_width(), link_card_size(), Some((10, 5))));
        assert_eq!((l.pic.len(), l.text.len()), (4, 4));
        assert!(link_card_from_dom("nonsense".into(), "https://a.de/".into()).is_none());
        assert_eq!(web_resolve("https://a.de/b/".into(), "c".into()).as_deref(), Some("https://a.de/b/c"));
        assert!(web_text_script(true).ends_with("(true)"));
    }
}
