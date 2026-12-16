//! From the web into the notebook, with its source (pkg2 Q; both programs, as the Android app):
//!
//! - A right click on the page opens n0te's own menu for what is there (the engines' own menus
//!   are off): "Zitat ins Notizbuch" and "Text kopieren" for selected text, "Bild ins
//!   Notizbuch" for a picture, "Link als Karte ins Notizbuch", "Link in neuem Tab" and "Link
//!   kopieren" for a link. [`items`] is the one place that makes the list.
//! - Text selected with the mouse gets a small chip "Ins Notizbuch" at its end (a quote).
//! - A quote is a text box „…“ with a quote bar (core `websource::quote_markdown`), a picture
//!   comes in full resolution (n0te downloads it with the page's cookies where the engine hands
//!   them out; `data:` addresses are read, `blob:` and others drawn from the page itself), a
//!   link becomes a card (core `linkcard`; its words from the open page or fetched from the
//!   device, never through n0te's server) or, with cards off, the plain link.
//! - Everything keeps its source (title, address, day: core `websource::Source`); the line
//!   under it shows with Einstellungen › Browser › "Quelle unter Eingefügtem zeigen".
//! - Dragging a picture, a link or the selected text out of the page onto a notebook page puts
//!   it there ([`Drag`]): n0te follows the mouse itself (the page is drawn off screen, the
//!   system's drag and drop never sees it).
//!
//! Things go onto the page in view (in its middle), a drop onto the page under it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use iced::widget::{button, container, opaque, pin, row, stack, text};
use iced::{Alignment, Border, Element, Length, Point, Rectangle, Size, Task};
use n0te_core::linkcard::{self, CardInfo, CardMeta};
use n0te_core::websource::{self, Source};
use n0te_core::webshare;

use super::pane::{Msg as PaneMsg, Pane, id};
use super::{Command, WebView};
use crate::app::{App, Message, Screen};
use crate::i18n::{tr, trf};
use crate::theme;
use crate::ui::{self, Glyph};

/// What the pane keeps for this (in [`Pane::q`]).
#[derive(Default)]
pub struct State {
    /// The right click's menu: where (window) and what is there.
    pub menu: Option<(Rectangle, What)>,
    /// Text selected on the page: the chip at its end (page px in the card).
    pub chip: Option<(Point, String)>,
    /// The number of the last question to the page (only its answer counts).
    asked: u64,
    /// A picture or a card is being fetched.
    pub busy: Option<Arc<AtomicBool>>,
    /// Something dragged out of the page.
    pub drag: Option<Drag>,
    /// Links become cards (Einstellungen › Browser), as the menu says.
    pub cards: bool,
}

/// Something dragged out of the page: where the press was (page px), where the mouse is
/// (window), what it is once the page said.
#[derive(Debug, Clone)]
pub struct Drag {
    pub from: (f32, f32),
    pub at: Point,
    pub what: Option<What>,
    /// Text was selected before the press (the selection may be dragged).
    pub text: bool,
}

/// What is at a point of the page (or selected on it): its answer to [`WHAT_JS`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct What {
    /// Selected text (at most [`websource::QUOTE_MAX`] characters kept for a quote).
    pub selection: String,
    /// Where the selection ends (page px), for the chip.
    pub sel_end: Option<(f32, f32)>,
    /// A picture there: its address and size (px).
    pub image: Option<Img>,
    /// A link there (a web address).
    pub link: Option<String>,
    /// The paragraph there (its text; for a quote without selecting, as by touch).
    pub paragraph: String,
}

impl What {
    pub fn is_empty(&self) -> bool {
        self.selection.trim().is_empty() && self.image.is_none() && self.link.is_none() && self.paragraph.trim().is_empty()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Img {
    pub src: String,
    pub w: u32,
    pub h: u32,
}

/// Asks the page what is at (x, y) (page px of a view `vw` px wide; x < 0: only what is
/// selected): `{sel, r: [right, bottom], img: [src, w, h], link, k}` as JSON (`k`: CSS px per
/// page px). Runs in n0te's own world where the engine has one; reads, changes nothing.
pub const WHAT_JS: &str = r#"(function(x,y,vw){
var d=document,w=window,k=vw>0?w.innerWidth/vw:1,o={k:k},s=w.getSelection(),t=s?s.toString():'';
if(t&&t.trim()){o.sel=t.slice(0,20000);try{var rs=s.getRangeAt(s.rangeCount-1).getClientRects(),r=rs[rs.length-1];if(r){o.r=[r.right,r.bottom];}}catch(e){}}
if(x>=0){var n=d.elementFromPoint(x*k,y*k);
while(n&&n.nodeType===1){var g=n.tagName;
if(!o.img&&g==='IMG'&&(n.currentSrc||n.src)){o.img=[(n.currentSrc||n.src).slice(0,8000000),n.naturalWidth,n.naturalHeight];}
if(!o.img&&(g==='PICTURE')){var i=n.querySelector('img');if(i&&(i.currentSrc||i.src)){o.img=[(i.currentSrc||i.src).slice(0,8000000),i.naturalWidth,i.naturalHeight];}}
if(!o.link&&(g==='A'||g==='AREA')&&n.href){o.link=String(n.href).slice(0,4096);}
if(!o.para&&/^(P|LI|BLOCKQUOTE|H[1-6]|TD|TH|DD|DT|FIGCAPTION|PRE)$/.test(g)){o.para=(n.innerText||'').slice(0,20000);}
n=n.parentElement;}}
return JSON.stringify(o);})"#;

/// The call of [`WHAT_JS`].
pub fn what_script(x: f32, y: f32, view_w: f32) -> String {
    format!("{WHAT_JS}({},{},{})", x.round(), y.round(), view_w.round())
}

/// The answer of [`WHAT_JS`] (untrusted: checked, cut; web links only); None when it isn't one.
pub fn parse_what(json: &str) -> Option<What> {
    let s = json.trim();
    let inner;
    let s = if s.starts_with('"') {
        inner = serde_json::from_str::<String>(s).ok()?;
        inner.as_str()
    } else {
        s
    };
    if s.len() > 12 * 1024 * 1024 {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(s).ok()?;
    let k = v.get("k").and_then(|k| k.as_f64()).filter(|k| k.is_finite() && *k > 0.01).unwrap_or(1.0) as f32;
    let selection: String = v.get("sel").and_then(|t| t.as_str()).unwrap_or("").chars().take(websource::QUOTE_MAX * 2).collect();
    let sel_end = v.get("r").and_then(|r| r.as_array()).and_then(|r| Some(((r.first()?.as_f64()? as f32) / k, (r.get(1)?.as_f64()? as f32) / k))).filter(|(x, y)| x.is_finite() && y.is_finite());
    let image = v.get("img").and_then(|i| i.as_array()).and_then(|i| {
        let src = i.first()?.as_str()?.trim().to_string();
        let ok = webshare::is_web(&src) || src.starts_with("data:image/") || src.starts_with("blob:");
        let px = |n: usize| i.get(n).and_then(|x| x.as_u64()).unwrap_or(0).min(100_000) as u32;
        ok.then(|| Img { src, w: px(1), h: px(2) })
    });
    let link = v.get("link").and_then(|l| l.as_str()).and_then(websource::clean_url);
    let paragraph: String = v.get("para").and_then(|t| t.as_str()).unwrap_or("").chars().take(websource::QUOTE_MAX * 2).collect();
    Some(What { selection, sel_end, image, link, paragraph })
}

/// Draws the picture at (x, y) (page px of a view `vw` wide) into a canvas of the page and
/// answers it as a PNG data address (at most `max` px on its long side): for `blob:` pictures and
/// those n0te can't download (the page's own; a picture from elsewhere without leave can't be
/// read this way, the answer is then "").
pub const DRAW_JS: &str = r#"(function(x,y,vw,src,max){
var d=document,w=window,k=vw>0?w.innerWidth/vw:1,n=x>=0?d.elementFromPoint(x*k,y*k):null,img=null;
while(n&&n.nodeType===1&&!img){if(n.tagName==='IMG'){img=n;}else if(n.tagName==='PICTURE'){img=n.querySelector('img');}n=n.parentElement;}
if(!img){var all=d.images;for(var i=0;i<all.length;i++){if((all[i].currentSrc||all[i].src)===src){img=all[i];break;}}}
if(!img||!img.complete||!img.naturalWidth){return '';}
var iw=img.naturalWidth,ih=img.naturalHeight,s=Math.min(1,max/Math.max(iw,ih)),c=d.createElement('canvas');
c.width=Math.max(1,Math.round(iw*s));c.height=Math.max(1,Math.round(ih*s));
try{c.getContext('2d').drawImage(img,0,0,c.width,c.height);return c.toDataURL('image/png');}catch(e){return '';}})"#;

pub fn draw_script(x: f32, y: f32, view_w: f32, src: &str, max: u32) -> String {
    let src = serde_json::to_string(src).unwrap_or_else(|_| "\"\"".into());
    format!("{DRAW_JS}({},{},{},{src},{max})", x.round(), y.round(), view_w.round())
}

/// A source for the page `url` titled `title`, now (the day in local time).
pub fn source_now(title: &str, url: &str) -> Option<Source> {
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    Source::new(title, url, at, &n0te_platform::local_time(at))
}

/// A picture at most this big to download (bytes).
pub const PICTURE_MAX: u64 = 30 * 1024 * 1024;

/// The bytes of a `data:` address (base64 or plain), at most [`PICTURE_MAX`]; None if it isn't one.
pub fn data_bytes(src: &str) -> Option<Vec<u8>> {
    let rest = src.strip_prefix("data:")?;
    let (head, body) = rest.split_once(',')?;
    if body.len() as u64 > PICTURE_MAX * 4 / 3 + 16 {
        return None;
    }
    if head.ends_with(";base64") { super::base64_decode(body) } else { Some(percent_decode(body).into_bytes()) }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(std::str::from_utf8(&b[i + 1..(i + 3).min(b.len())]).unwrap_or(""), 16)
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

/// A web client for n0te's own fetches from the page (pictures, cards): web addresses only, also
/// after redirects (at most 5), its own time limit.
#[cfg(any(target_os = "linux", windows, target_os = "ios"))]
fn client(timeout: Duration) -> Result<reqwest::blocking::Client, String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let policy = reqwest::redirect::Policy::custom(|a| if a.previous().len() >= 5 || !webshare::is_web(a.url().as_str()) { a.stop() } else { a.follow() });
    reqwest::blocking::Client::builder()
        .user_agent(concat!("Mozilla/5.0 (n0te ", env!("CARGO_PKG_VERSION"), ")"))
        .connect_timeout(Duration::from_secs(10))
        .timeout(timeout)
        .redirect(policy)
        .build()
        .map_err(|e| e.to_string())
}

/// GETs `url` (a web address) with `cookies` and `referer`, at most `max` bytes; the body and
/// its content type.
#[cfg(any(target_os = "linux", windows, target_os = "ios"))]
pub fn fetch(url: &str, referer: &str, cookies: &str, accept: &str, max: u64, timeout: Duration) -> Result<(Vec<u8>, String), String> {
    use std::io::Read;
    if !webshare::is_web(url) {
        return Err(trf("Keine Webadresse: {}", &[&url]));
    }
    let mut req = client(timeout)?.get(url).header("Accept", accept);
    if !cookies.is_empty() {
        req = req.header("Cookie", cookies);
    }
    if webshare::is_web(referer) {
        req = req.header("Referer", referer);
    }
    let resp = req.send().map_err(|e| trf("Nicht geladen: {}", &[&e]))?;
    if !resp.status().is_success() {
        return Err(trf("Der Server sagt {}", &[&resp.status()]));
    }
    if resp.content_length().is_some_and(|n| n > max) {
        return Err(tr("Zu groß").to_string());
    }
    let kind = resp.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or_default().to_ascii_lowercase();
    let mut out = Vec::new();
    resp.take(max + 1).read_to_end(&mut out).map_err(|e| trf("Nicht geladen: {}", &[&e]))?;
    if out.len() as u64 > max {
        return Err(tr("Zu groß").to_string());
    }
    Ok((out, kind))
}

#[cfg(not(any(target_os = "linux", windows, target_os = "ios")))]
pub fn fetch(_url: &str, _referer: &str, _cookies: &str, _accept: &str, _max: u64, _timeout: Duration) -> Result<(Vec<u8>, String), String> {
    Err(tr("Auf diesem System kann n0te keine Webseiten zeigen").to_string())
}

/// How long n0te waits for a page or a picture of a card (the person waits for it).
const CARD_WAIT: Duration = Duration::from_secs(8);

/// A card's words for `url`: from the open page's DOM when `dom` is its answer to the card
/// script, else from its HTML fetched directly (just the address when that fails).
pub fn card_meta(url: &str, dom: Option<&str>) -> CardMeta {
    if let Some(m) = dom.and_then(|j| linkcard::from_json(j, url)) {
        return m;
    }
    let read = fetch(url, "", "", "text/html,application/xhtml+xml;q=0.9,*/*;q=0.5", linkcard::HTML_MAX as u64, CARD_WAIT)
        .ok()
        .filter(|(_, kind)| kind.is_empty() || kind.contains("html"))
        .and_then(|(body, _)| linkcard::parse_html(&String::from_utf8_lossy(&body), url));
    read.or_else(|| CardMeta::bare(url)).unwrap_or_default()
}

/// A card's preview picture: fetched (with the cookies `cookies` gives for its address, where
/// the engine hands them out), made small (at most [`linkcard::PICTURE_SIDE`] px) and stored in
/// the library at `root`; None without one.
fn card_picture(root: &std::path::Path, image: &str, referer: &str, cookies: &dyn Fn(&str) -> String) -> Option<(String, u32, u32)> {
    if image.is_empty() {
        return None;
    }
    let (bytes, _) = fetch(image, referer, &cookies(image), "image/*", linkcard::PICTURE_BYTES as u64, CARD_WAIT).ok()?;
    let p = crate::images::prepare_at_most(&bytes, linkcard::PICTURE_SIDE).ok()?;
    let lib = n0te_core::store::Library::open(root).ok()?;
    Some((lib.put_blob(&p.jpeg).ok()?, p.w, p.h))
}

impl WebView {
    /// The page's cookies for any address, asked from another thread ("" without).
    pub fn cookies_for(&self) -> impl Fn(&str) -> String + Send + 'static {
        let engine = self.engine.clone();
        move |url: &str| {
            let (tx, rx) = std::sync::mpsc::channel();
            engine.send(Command::Cookies(url.to_string(), tx));
            rx.recv_timeout(Duration::from_secs(5)).ok().and_then(Result::ok).unwrap_or_default()
        }
    }
}

// --- the menu, the chip ----------------------------------------------------------------------------

/// One entry of the menu.
pub struct Item {
    pub glyph: Glyph,
    pub title: &'static str,
    pub msg: Msg,
    pub id: &'static str,
}

/// The menu's entries for what is there (empty: no menu). Other entries for selected text
/// (look up, translate, read aloud) belong here too.
pub fn items(w: &What, cards: bool) -> Vec<Item> {
    let mut out = Vec::new();
    if !w.selection.trim().is_empty() {
        out.push(Item { glyph: Glyph::Text, title: tr("Zitat ins Notizbuch"), msg: Msg::Quote(w.selection.clone(), None), id: "q-quote" });
        out.push(Item { glyph: Glyph::Copy, title: tr("Text kopieren"), msg: Msg::CopyText(w.selection.clone()), id: "q-copy-text" });
    } else if !w.paragraph.trim().is_empty() && w.image.is_none() {
        // Nothing selected (a finger can't select here): the paragraph.
        out.push(Item { glyph: Glyph::Text, title: tr("Absatz als Zitat ins Notizbuch"), msg: Msg::Quote(w.paragraph.clone(), None), id: "q-paragraph" });
    }
    if let Some(i) = &w.image {
        out.push(Item { glyph: Glyph::Picture, title: tr("Bild ins Notizbuch"), msg: Msg::Picture(i.clone(), None, None), id: "q-picture" });
    }
    if let Some(l) = &w.link {
        out.push(Item { glyph: Glyph::Link, title: if cards { tr("Link als Karte ins Notizbuch") } else { tr("Link ins Notizbuch") }, msg: Msg::Card(l.clone(), None), id: "q-card" });
        out.push(Item { glyph: Glyph::Plus, title: tr("Link in neuem Tab"), msg: Msg::NewTab(l.clone()), id: "q-new-tab" });
        out.push(Item { glyph: Glyph::Copy, title: tr("Link kopieren"), msg: Msg::CopyLink(l.clone()), id: "q-copy-link" });
    }
    out
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// A right click on the page at (x, y) (page px): what is there is asked, the menu opens there.
    Context(f32, f32),
    /// The left button came up on the page: is text selected now (the chip)?
    Released,
    /// A press or the wheel on the page: the chip goes.
    Touched,
    /// The page's answer to question `n` (with where the menu goes; None: for the chip).
    Answered(u64, Option<Rectangle>, Result<What, String>),
    CloseMenu,
    /// Into the notebook (at a point of the window: dropped there; else the page in view): the
    /// text as a quote, the picture (with where it was on the page, for drawing it from there),
    /// the link as a card (or plainly).
    Quote(String, Option<Point>),
    Picture(Img, Option<(f32, f32)>, Option<Point>),
    Card(String, Option<Point>),
    CopyText(String),
    CopyLink(String),
    NewTab(String),
    /// Fetched in the background: the picture, the card (with its source, where it goes).
    PictureReady(Result<crate::images::Prepared, String>, Option<Point>),
    CardReady(Result<(CardInfo, Source), String>, Option<Point>),
    /// Dragging out of the page: the mouse left the page with the button down (the press at
    /// (x, y) page px), moves on (window), comes up (window), or the drag ends without a drop.
    DragOut(f32, f32, bool, Point),
    DragMove(Point),
    DragDrop(Point),
    /// What the page says was pressed (None: nothing to drag).
    DragWhat(Option<What>),
    /// Ctrl+V on a page without a picture copied: the text copied (a web address becomes a card).
    Pasted(Option<String>),
}

fn qm(m: Msg) -> Message {
    Message::Web(PaneMsg::Q(m))
}

/// The right click's menu, over everything (None: closed).
pub fn layer<'a>(p: &'a Pane) -> Option<Element<'a, Message>> {
    if let Some(g) = ghost(p) {
        return Some(g);
    }
    let (at, what) = p.q.menu.as_ref()?;
    let entries = items(what, p.q.cards);
    let mut list: Vec<Element<'a, Message>> = Vec::new();
    for it in entries {
        list.push(
            container(button(row![ui::glyph(it.glyph, theme::p().text, 20.0), text(it.title).size(15)].spacing(14).align_y(Alignment::Center)).padding([9, 16]).width(Length::Fill).on_press(qm(it.msg)).style(ui::item_style(false)))
                .id(id(it.id))
                .into(),
        );
    }
    let menu = ui::menu(280.0, list);
    Some(stack![crate::widgets::dismiss(qm(Msg::CloseMenu)), crate::widgets::popup(*at, opaque(menu))].into())
}

/// Over the page card: the chip "Ins Notizbuch" at the end of selected text, a drag's ghost.
pub fn over_page<'a>(p: &'a Pane) -> Option<Element<'a, Message>> {
    let (at, sel) = p.q.chip.as_ref()?;
    let card = p.card.get();
    let on = theme::p().on_accent;
    let chip = button(row![ui::glyph(Glyph::Text, on, 15.0), text(tr("Ins Notizbuch")).size(13).color(on)].spacing(6).align_y(Alignment::Center))
        .padding([5, 12])
        .on_press(qm(Msg::Quote(sel.clone(), None)))
        .style(|_, status| button::Style {
            background: Some(if matches!(status, button::Status::Hovered | button::Status::Pressed) { theme::p().accent.scale_alpha(0.9).into() } else { theme::p().accent.into() }),
            text_color: theme::p().on_accent,
            border: Border { radius: 14.0.into(), ..Default::default() },
            ..Default::default()
        });
    // Below the selection's end, kept inside the card.
    let x = (at.x - 60.0).clamp(4.0, (card.width - 150.0).max(4.0));
    let y = (at.y + 8.0).clamp(4.0, (card.height - 36.0).max(4.0));
    Some(pin(container(chip).id(id("q-chip"))).x(x).y(y).into())
}

/// While dragging out of the page: what is dragged, at the mouse (over everything).
fn ghost<'a>(p: &'a Pane) -> Option<Element<'a, Message>> {
    let d = p.q.drag.as_ref()?;
    let what = d.what.as_ref()?;
    let (g, label) = if what.image.is_some() {
        (Glyph::Picture, tr("Bild"))
    } else if what.link.is_some() {
        (Glyph::Link, tr("Link"))
    } else {
        (Glyph::Text, tr("Zitat"))
    };
    let on = theme::p().on_accent;
    let chip = container(row![ui::glyph(g, on, 15.0), text(label).size(13).color(on)].spacing(6).align_y(Alignment::Center))
        .padding([5, 12])
        .style(|_| container::Style { background: Some(theme::p().accent.into()), border: Border { radius: 14.0.into(), ..Default::default() }, ..Default::default() });
    Some(pin(chip).x(d.at.x + 12.0).y(d.at.y + 12.0).into())
}

// --- what it does ------------------------------------------------------------------------------------

impl App {
    pub(crate) fn on_from_web(&mut self, m: Msg) -> Task<Message> {
        match m {
            Msg::Context(x, y) => return self.ask_page(Some((x, y))),
            Msg::Released => return self.ask_page(None),
            Msg::Touched => {
                if let Some(p) = self.web_pane_mut() {
                    p.q.chip = None;
                    p.q.asked += 1;
                }
            }
            Msg::Answered(n, menu, r) => {
                let Some(p) = self.web_pane_mut() else { return Task::none() };
                if n != p.q.asked {
                    return Task::none();
                }
                let Ok(what) = r else { return Task::none() };
                match menu {
                    Some(at) => {
                        p.q.chip = None;
                        if !items(&what, true).is_empty() {
                            p.q.menu = Some((at, what));
                        }
                    }
                    None => p.q.chip = what.sel_end.filter(|_| !what.selection.trim().is_empty()).map(|(x, y)| (Point::new(x, y), what.selection.clone())),
                }
            }
            Msg::CloseMenu => {
                if let Some(p) = self.web_pane_mut() {
                    p.q.menu = None;
                }
            }
            Msg::CopyText(t) => {
                self.close_q();
                self.say(tr("Text kopiert").to_string());
                return iced::clipboard::write(t);
            }
            Msg::CopyLink(u) => {
                self.close_q();
                self.say(tr("Link kopiert").to_string());
                return iced::clipboard::write(u);
            }
            Msg::NewTab(u) => {
                self.close_q();
                let Some(p) = self.web_pane_mut() else { return Task::none() };
                if !p.new_tab(&u) {
                    self.say(trf("Höchstens {} Tabs", &[&super::pane::MAX_TABS]));
                }
            }
            Msg::Quote(t, at) => {
                self.close_q();
                let Some(src) = self.page_source() else { return Task::none() };
                if self.read_only() {
                    self.say(tr("Nur lesen: hier kommt nichts dazu"));
                    return Task::none();
                }
                let w = 300.0;
                // A text page: at the end of its text, with the source under it.
                if let Some(sheet) = self.text_page(at) {
                    if self.edit_sheet(&sheet, |s| s.quote_into_body(&t, &src)) {
                        if let Some(p) = self.web_pane_mut() {
                            p.q.chip = None;
                        }
                        self.say(tr("Zitat am Ende der Textseite"));
                    }
                    return Task::none();
                }
                let Some((sheet, x, y)) = self.spot(at, w) else {
                    self.say(tr("Keine Seite im Blick"));
                    return Task::none();
                };
                if self.edit_sheet(&sheet, |s| s.add_quote(x, y, w, 12.0, &t, &src).map(|_| ())) {
                    if let Some(p) = self.web_pane_mut() {
                        p.q.chip = None;
                    }
                    self.say(tr("Zitat in den Notizen"));
                }
            }
            Msg::Picture(img, from, at) => {
                self.close_q();
                return self.fetch_picture(img, from, at);
            }
            Msg::PictureReady(r, at) => {
                self.q_done();
                match r {
                    Ok(p) => {
                        self.picture.at = at;
                        self.put_pictures(vec![p]);
                        self.picture.at = None;
                    }
                    Err(e) => self.say(trf("Bild nicht eingefügt: {}", &[&e])),
                }
            }
            Msg::Card(url, at) => {
                self.close_q();
                return self.make_card(url, at);
            }
            Msg::CardReady(r, at) => {
                self.q_done();
                match r {
                    Ok((info, src)) => self.put_card(&info, &src, at),
                    Err(e) => self.say(trf("Link nicht eingefügt: {}", &[&e])),
                }
            }
            Msg::DragOut(x, y, text, at) => return self.drag_out(x, y, text, at),
            Msg::Pasted(t) => match t.as_deref().map(str::trim).filter(|t| !t.contains(char::is_whitespace)).and_then(websource::clean_url) {
                Some(url) => {
                    let at = self.picture.at.take();
                    return self.make_card(url, at);
                }
                None => self.say(tr("Kein Bild in der Zwischenablage")),
            },
            Msg::DragWhat(w) => {
                let Some(p) = self.web_pane_mut() else { return Task::none() };
                let Some(d) = p.q.drag.as_mut() else { return Task::none() };
                // Text only when it was selected before the press (else the drag selects text).
                let w = w.map(|mut w| {
                    if !d.text {
                        w.selection.clear();
                    }
                    w.paragraph.clear();
                    w
                });
                match w.filter(|w| !w.is_empty()) {
                    Some(w) => d.what = Some(w),
                    None => p.q.drag = None,
                }
            }
            Msg::DragMove(at) => {
                if let Some(d) = self.web_pane_mut().and_then(|p| p.q.drag.as_mut()) {
                    d.at = at;
                }
            }
            Msg::DragDrop(at) => {
                let Some(d) = self.web_pane_mut().and_then(|p| p.q.drag.take()) else { return Task::none() };
                // Only onto a notebook page (not back onto the web page).
                if !self.over_notebook(at) {
                    return Task::none();
                }
                let Some(what) = d.what else { return Task::none() };
                let m = if let Some(i) = what.image {
                    Msg::Picture(i, Some(d.from), Some(at))
                } else if let Some(l) = what.link {
                    Msg::Card(l, Some(at))
                } else {
                    Msg::Quote(what.selection, Some(at))
                };
                return self.on_from_web(m);
            }
        }
        Task::none()
    }

    fn web_pane_mut(&mut self) -> Option<&mut Pane> {
        match &mut self.screen {
            Screen::Notebook(s) => s.web.as_mut(),
            Screen::Library => None,
        }
    }

    fn web_pane(&self) -> Option<&Pane> {
        match &self.screen {
            Screen::Notebook(s) => s.web.as_ref(),
            Screen::Library => None,
        }
    }

    fn close_q(&mut self) {
        if let Some(p) = self.web_pane_mut() {
            p.q.menu = None;
        }
    }

    fn q_done(&mut self) {
        if let Some(p) = self.web_pane_mut() {
            p.q.busy = None;
        }
    }

    /// The source of the page shown now.
    fn page_source(&self) -> Option<Source> {
        let v = self.web_pane()?.view.as_ref().ok()?;
        source_now(&v.title(), &v.url())
    }

    /// Asks the page what is at `at` (page px; the right click: the menu opens there) or only
    /// what is selected (the chip).
    fn ask_page(&mut self, at: Option<(f32, f32)>) -> Task<Message> {
        let cards = self.settings.web_cards;
        let Some(p) = self.web_pane_mut() else { return Task::none() };
        p.q.cards = cards;
        let Ok(view) = p.view.as_ref() else { return Task::none() };
        p.q.asked += 1;
        let n = p.q.asked;
        let (vw, _) = view.size();
        let card = p.card.get();
        let (x, y) = at.unwrap_or((-1.0, -1.0));
        let menu = at.map(|(x, y)| Rectangle::new(Point::new(card.x + x, card.y + y), Size::new(1.0, 1.0)));
        let job = view.script_job(what_script(x, y, vw as f32), std::time::Duration::from_secs(15));
        Task::perform(crate::dialogs::off_thread(move || job().and_then(|a| parse_what(&a).ok_or_else(String::new))), move |r| qm(Msg::Answered(n, menu, r)))
    }

    /// The text page where something would go (under window point `at`, else in the middle of
    /// the view): a quote goes to the end of its text there.
    fn text_page(&self, at: Option<Point>) -> Option<String> {
        let Screen::Notebook(s) = &self.screen else { return None };
        let o = match at {
            Some(pt) => s.panes.iter().find(|o| Rectangle::new(o.camera.origin, o.camera.viewport).contains(pt)).unwrap_or(&***s),
            None => &***s,
        };
        let c = o.camera;
        let view = Rectangle::new(c.origin, c.viewport);
        let p = match at {
            Some(pt) => c.to_page(view, pt),
            None => Point::new(c.x + c.viewport.width / c.zoom / 2.0, c.y + c.viewport.height / c.zoom / 2.0),
        };
        let page = o.pages.sheet_at(p.x, p.y).or_else(|| o.pages.index_of_number(o.pages.current_number(&c)).map(|i| &o.pages.pages[i].placed))?;
        (page.spec.background == n0te_core::notebook::Background::Text && !page.is_board()).then(|| page.sheet_id.clone())
    }

    /// Where something `w` points wide goes: on the page under window point `at` (a drop), else
    /// on the page in the middle of the view; (sheet, x, y) on it. Not on text pages.
    fn spot(&self, at: Option<Point>, w: f32) -> Option<(String, f32, f32)> {
        let Screen::Notebook(s) = &self.screen else { return None };
        let o = match at {
            Some(pt) => s.panes.iter().find(|o| Rectangle::new(o.camera.origin, o.camera.viewport).contains(pt)).unwrap_or(&***s),
            None => &***s,
        };
        let c = o.camera;
        let view = Rectangle::new(c.origin, c.viewport);
        let p = match at {
            Some(pt) => c.to_page(view, pt),
            None => Point::new(c.x + c.viewport.width / c.zoom / 2.0, c.y + c.viewport.height / c.zoom / 2.0),
        };
        let page = o.pages.sheet_at(p.x, p.y).or_else(|| o.pages.index_of_number(o.pages.current_number(&c)).map(|i| &o.pages.pages[i].placed))?;
        if page.spec.background == n0te_core::notebook::Background::Text && !page.is_board() {
            return None;
        }
        let (mut x, mut y) = (p.x - page.rect.x0, p.y - page.rect.y0);
        if at.is_none() {
            x -= w / 2.0;
        }
        if !page.is_board() {
            x = x.clamp(0.0, (page.rect.width() - w).max(0.0));
            y = y.clamp(0.0, (page.rect.height() - 40.0).max(0.0));
        }
        Some((page.sheet_id.clone(), x, y))
    }

    /// Whether window point `at` is over a notebook's pages (not the web pane).
    fn over_notebook(&self, at: Point) -> bool {
        let Screen::Notebook(s) = &self.screen else { return false };
        s.panes.iter().any(|o| Rectangle::new(o.camera.origin, o.camera.viewport).contains(at)) && !s.web.as_ref().is_some_and(|p| p.card.get().contains(at))
    }

    /// "Bild ins Notizbuch": the picture at full size — downloaded (with the page's cookies), read
    /// from a `data:` address, or drawn from the page — then onto the page.
    fn fetch_picture(&mut self, img: Img, from: Option<(f32, f32)>, at: Option<Point>) -> Task<Message> {
        if self.read_only() {
            self.say(tr("Nur lesen: hier kommt nichts dazu"));
            return Task::none();
        }
        let Some(src) = self.page_source() else { return Task::none() };
        let Some(p) = self.web_pane_mut() else { return Task::none() };
        let Ok(view) = p.view.as_ref() else { return Task::none() };
        if p.q.busy.is_some() {
            self.say(tr("Das läuft noch …"));
            return Task::none();
        }
        let stop = Arc::new(AtomicBool::new(false));
        p.q.busy = Some(stop.clone());
        let referer = view.url();
        let cookies = webshare::is_web(&img.src).then(|| view.cookies_job(&img.src));
        let (x, y) = from.unwrap_or((-1.0, -1.0));
        let draw = view.script_job(draw_script(x, y, view.size().0 as f32, &img.src, crate::images::MAX_SIDE), std::time::Duration::from_secs(15));
        self.say(tr("Bild wird geladen …"));
        Task::perform(
            crate::dialogs::off_thread(move || -> Result<crate::images::Prepared, String> {
                let fetched = if let Some(bytes) = data_bytes(&img.src) {
                    Ok(bytes)
                } else if let Some(c) = cookies {
                    fetch(&img.src, &referer, &c(), "image/avif,image/webp,image/png,image/jpeg,image/*;q=0.8", PICTURE_MAX, Duration::from_secs(30)).map(|(b, _)| b)
                } else {
                    Err(String::new())
                };
                let prepared = fetched.and_then(|b| crate::images::prepare(&b));
                // What n0te can't download or read (blob:, SVG, a server that says no): drawn by
                // the page itself.
                let mut p = match prepared {
                    Ok(p) => p,
                    Err(e) => {
                        if stop.load(Ordering::Relaxed) {
                            return Err(tr("Abgebrochen").to_string());
                        }
                        let url = draw().unwrap_or_default();
                        let url = url.trim().trim_matches('"');
                        let bytes = data_bytes(url).ok_or_else(|| if e.is_empty() { tr("Das Bild lässt sich nicht lesen").to_string() } else { e.clone() })?;
                        crate::images::prepare(&bytes)?
                    }
                };
                p.source = Some(src);
                Ok(p)
            }),
            move |r| qm(Msg::PictureReady(r, at)),
        )
    }

    /// A link into the notes: a card (its words from the open page when it is the page shown,
    /// else from the page's own server) or, with cards off, the plain link.
    pub(crate) fn make_card(&mut self, url: String, at: Option<Point>) -> Task<Message> {
        if self.read_only() {
            self.say(tr("Nur lesen: hier kommt nichts dazu"));
            return Task::none();
        }
        let Some(url) = websource::clean_url(&url) else { return Task::none() };
        let page = self.web_pane().and_then(|p| p.view.as_ref().ok()).map(|v| (v.url(), v.title()));
        if !self.settings.web_cards {
            let title = page.as_ref().filter(|(u, _)| websource::same_page_key(u) == websource::same_page_key(&url)).map(|(_, t)| t.clone()).unwrap_or_default();
            let Some(src) = source_now(&title, &url) else { return Task::none() };
            let w = 280.0;
            let Some((sheet, x, y)) = self.spot(at, w) else {
                self.say(tr("Keine Seite im Blick"));
                return Task::none();
            };
            if self.edit_sheet(&sheet, |s| s.add_link_text(x, y, w, 14.0, &webshare::share_text(&title, &url), &src).map(|_| ())) {
                self.say(tr("Link in den Notizen"));
            }
            return Task::none();
        }
        let (mut dom, mut referer) = (None, String::new());
        let mut cookies: Box<dyn Fn(&str) -> String + Send> = Box::new(|_: &str| String::new());
        // From the page shown when the link is it (its DOM knows best); else fetched.
        if let Some(p) = self.web_pane_mut() {
            if p.q.busy.is_some() {
                self.say(tr("Das läuft noch …"));
                return Task::none();
            }
            let shown = p.view.as_ref().ok().filter(|v| websource::same_page_key(&v.url()) == websource::same_page_key(&url));
            dom = shown.map(|v| v.script_job(linkcard::CARD_JS.to_string(), std::time::Duration::from_secs(15)));
            referer = p.view.as_ref().map(|v| v.url()).unwrap_or_default();
            if let Ok(v) = p.view.as_ref() {
                cookies = Box::new(v.cookies_for());
            }
            p.q.busy = Some(Arc::new(AtomicBool::new(false)));
        }
        let root = self.lib.root().to_path_buf();
        self.say(tr("Link-Karte wird gemacht …"));
        Task::perform(
            crate::dialogs::off_thread(move || -> Result<(CardInfo, Source), String> {
                let answer = dom.and_then(|j| j().ok());
                let meta = card_meta(&url, answer.as_deref());
                let pic = card_picture(&root, &meta.image, if referer.is_empty() { &meta.url } else { &referer }, &*cookies);
                let info = meta.info(pic);
                let src = source_now(&info.title, &info.url).ok_or_else(|| trf("Keine Webadresse: {}", &[&url]))?;
                Ok((info, src))
            }),
            move |r| qm(Msg::CardReady(r, at)),
        )
    }

    /// A card onto the page (in view, or at the drop point).
    fn put_card(&mut self, info: &CardInfo, src: &Source, at: Option<Point>) {
        let w = linkcard::WIDTH;
        let Some((sheet, x, y)) = self.spot(at, w) else {
            self.say(tr("Keine Seite im Blick"));
            return;
        };
        if self.edit_sheet(&sheet, |s| s.add_card(x, y, w, linkcard::SIZE, info, src).map(|_| ())) {
            self.say(tr("Link-Karte in den Notizen"));
        }
    }

    /// The mouse left the page with the button down: what was pressed (a picture, a link, the
    /// selected text) is asked; it follows the mouse until it comes up.
    fn drag_out(&mut self, x: f32, y: f32, text: bool, at: Point) -> Task<Message> {
        let Some(p) = self.web_pane_mut() else { return Task::none() };
        let Ok(view) = p.view.as_ref() else { return Task::none() };
        if p.q.drag.is_some() {
            return Task::none();
        }
        p.q.chip = None;
        p.q.drag = Some(Drag { from: (x, y), at, what: None, text });
        let job = view.script_job(what_script(x, y, view.size().0 as f32), std::time::Duration::from_secs(15));
        Task::perform(crate::dialogs::off_thread(move || job().ok().and_then(|a| parse_what(&a))), |w| qm(Msg::DragWhat(w)))
    }
}

// --- "Quellen" of a notebook ------------------------------------------------------------------------

/// The notebook's "Quellen" (in "Exportieren & teilen"): open, close, copy as text, put in as a
/// page at the end.
#[derive(Debug, Clone)]
pub enum Quellen {
    Open,
    Close,
    Copy,
    AsPage,
}

/// The dialog: every source, newest first — its title, address (a click opens it), when, on which
/// pages; "Kopieren", "Als Seite einfügen".
pub fn quellen_dialog(list: &[websource::Cited]) -> Element<'_, Message> {
    use iced::widget::{Space, column, scrollable};
    let p = theme::p();
    let head = row![theme::heading(tr("Quellen"), 22.0), Space::new().width(Length::Fill), ui::btn(tr("Schließen"), ui::Kind::Quiet).on_press(Message::Quellen(Quellen::Close))].align_y(Alignment::Center);
    let mut col = column![head].spacing(12);
    if list.is_empty() {
        col = col.push(text(tr("Noch keine Quellen: Bilder, Zitate, Links und Seiten aus dem Browser bringen ihre mit.")).size(13).color(p.muted));
        return container(col).padding(24).width(560).style(theme::panel).into();
    }
    col = col.push(text(if list.len() == 1 { tr("1 Quelle in diesem Notizbuch").to_string() } else { trf("{} Quellen in diesem Notizbuch", &[&list.len()]) }).size(13).color(p.muted));
    let mut rows = column![].spacing(4);
    for c in list {
        let s = &c.source;
        let title = if s.title.is_empty() { webshare::shown_full(&s.url) } else { s.title.clone() };
        let mut when: Vec<String> = Vec::new();
        let d = s.date_text();
        if !d.is_empty() {
            when.push(trf("abgerufen am {}", &[&d]));
        }
        let pages = c.pages_text();
        if !pages.is_empty() {
            when.push(pages);
        }
        let words = column![
            text(websource::cut(&title, 90)).size(15).color(p.text),
            text(websource::cut(&webshare::shown_full(&s.url), 80)).size(12).color(p.accent),
            text(when.join(" · ")).size(12).color(p.muted),
        ]
        .spacing(2);
        let item = button(row![ui::glyph(Glyph::Globe, p.muted, 18.0), words].spacing(12).align_y(Alignment::Center))
            .padding([8, 12])
            .width(Length::Fill)
            .on_press(Message::OpenLink(crate::pages::LinkHit::Uri(s.url.clone())))
            .style(ui::item_style(false));
        rows = rows.push(item);
    }
    col = col.push(scrollable(rows).style(theme::scroll_dark).height(Length::Shrink));
    let buttons = row![
        Space::new().width(Length::Fill),
        container(ui::btn(tr("Kopieren"), ui::Kind::Secondary).on_press(Message::Quellen(Quellen::Copy))).id(id("quellen-copy")),
        container(ui::btn(tr("Als Seite einfügen"), ui::Kind::Primary).on_press(Message::Quellen(Quellen::AsPage))).id(id("quellen-page")),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    col = col.push(buttons);
    container(col).padding(24).width(620).max_height(640).style(theme::panel).into()
}

impl App {
    pub(crate) fn on_quellen(&mut self, m: Quellen) -> Task<Message> {
        match m {
            Quellen::Open => {
                self.chrome.menu = None;
                let Some(o) = self.pane() else { return Task::none() };
                crate::saver::flush();
                self.quellen = Some(websource::notebook_sources(&self.lib, &o.nb, &o.id));
            }
            Quellen::Close => self.quellen = None,
            Quellen::Copy => {
                let Some(list) = &self.quellen else { return Task::none() };
                let t = websource::sources_text(list);
                self.say(tr("Quellen kopiert").to_string());
                return iced::clipboard::write(t);
            }
            Quellen::AsPage => {
                let Some(list) = self.quellen.take() else { return Task::none() };
                if self.read_only() {
                    self.say(tr("Nur lesen: hier kommt nichts dazu"));
                    return Task::none();
                }
                let Some(o) = self.pane() else { return Task::none() };
                let id = o.id.clone();
                let lib = self.lib.clone();
                let mut made: Option<(String, String)> = None;
                self.edit_notebook(|nb| {
                    made = Some(websource::add_sources_page(&lib, nb, &id, &list)?);
                    Ok(())
                });
                let Some((_, sheet)) = made else { return Task::none() };
                self.changed(&id, Some(std::slice::from_ref(&sheet)));
                let task = self.handle(Message::Jump(sheet));
                self.say(tr("Quellen als Seite eingefügt"));
                return task;
            }
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pages_answer_is_checked() {
        let w = parse_what(r#"{"k":2,"sel":"Ein Satz","r":[200,100],"img":["https://a.de/b.png",800,600],"link":"https://a.de/x"}"#).unwrap();
        assert_eq!(w.selection, "Ein Satz");
        assert_eq!(w.sel_end, Some((100.0, 50.0)), "CSS px back to page px");
        assert_eq!(w.image, Some(Img { src: "https://a.de/b.png".into(), w: 800, h: 600 }));
        assert_eq!(w.link.as_deref(), Some("https://a.de/x"));
        // Script links, files, odd pictures: dropped; a string of JSON (WebView2): read.
        let w = parse_what(r#"{"img":["file:///etc/passwd",1,1],"link":"javascript:alert(1)"}"#).unwrap();
        assert!(w.is_empty());
        let s = serde_json::to_string(r#"{"img":["blob:https://a.de/1",0,0]}"#).unwrap();
        assert_eq!(parse_what(&s).unwrap().image.unwrap().src, "blob:https://a.de/1");
        assert!(parse_what("nope").is_none());
        let js = what_script(10.4, 20.6, 800.0);
        assert!(js.ends_with("(10,21,800)"), "{js}");
        assert!(draw_script(1.0, 2.0, 3.0, "a\"</script>", 3200).contains(r#""a\"</script>""#));
    }

    #[test]
    fn data_addresses_give_their_bytes() {
        assert_eq!(data_bytes("data:image/png;base64,aGVsbG8=").unwrap(), b"hello");
        assert_eq!(data_bytes("data:image/svg+xml,%3Csvg%3E").unwrap(), b"<svg>");
        assert!(data_bytes("https://a.de/x.png").is_none());
        assert!(data_bytes("data:nocomma").is_none());
    }

    #[test]
    fn the_menu_offers_what_is_there() {
        let w = What { selection: "Satz".into(), image: Some(Img { src: "https://a.de/b.png".into(), w: 1, h: 1 }), link: Some("https://a.de/".into()), ..What::default() };
        let ids: Vec<&str> = items(&w, true).iter().map(|i| i.id).collect();
        assert_eq!(ids, vec!["q-quote", "q-copy-text", "q-picture", "q-card", "q-new-tab", "q-copy-link"]);
        assert!(items(&What::default(), true).is_empty());
        assert_eq!(items(&What { link: Some("https://a.de/".into()), ..What::default() }, false)[0].title, "Link ins Notizbuch");
    }
}
