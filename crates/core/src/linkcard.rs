//! Link cards (both apps, pkg2 Q): a link put into the notes ("In die Notizen › Link", a link
//! dragged from the browser, a web address pasted onto a page) as a card — the site, the
//! page's title, a line or two of its description and a preview picture — instead of a bare
//! link (Einstellungen › Browser › "Links als Karte einfügen").
//!
//! What a card says comes from the page: its Open Graph / Twitter card tags, else its title,
//! its description and its first big picture. Taken from the open web view's DOM when the link
//! is the page shown ([`CARD_JS`], [`from_json`]); else the app fetches the page's HTML directly
//! from the device (no scripts run, at most [`HTML_MAX`] bytes, a few seconds) and
//! [`parse_html`] reads its head. Everything a page says is untrusted: cleaned, cut to size,
//! addresses resolved and kept only when they are web addresses.
//!
//! A card is stored as a text box whose text is the plain link (`[Titel](https://…)`: apps
//! that predate cards show that) with its [`CardInfo`] beside (key `"card"`, see
//! `Sheet::add_card`); its picture is a blob of the library, synced like pictures.
//! [`layout`] says where its parts go, the same on every device.

use crate::ink::Rect;
use crate::websource::{clean_title, clean_url, cut};
use crate::webshare::shown;

/// At most this much of a page's HTML is read (bytes).
pub const HTML_MAX: usize = 1024 * 1024;
/// A card's preview picture at most this big to download (bytes) and this long on its long side
/// once stored (px).
pub const PICTURE_BYTES: usize = 8 * 1024 * 1024;
pub const PICTURE_SIDE: u32 = 720;
/// The width a card gets when it is put on a page (page points).
pub const WIDTH: f32 = 320.0;
/// Its font size then (page points; the card scales with it).
pub const SIZE: f32 = 12.0;

const DESC_MAX: usize = 600;
const SITE_MAX: usize = 100;

/// What a page says about itself, as found ([`parse_html`], [`from_json`]): its address (the
/// canonical one when it names one on the same site), title, description, site name, the
/// address of its preview picture ("" without).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CardMeta {
    pub url: String,
    pub title: String,
    pub description: String,
    pub site: String,
    pub image: String,
}

impl CardMeta {
    /// Just the address (the page couldn't be read): the host as its site, the address as title.
    pub fn bare(url: &str) -> Option<CardMeta> {
        let url = clean_url(url)?;
        Some(CardMeta { title: crate::webshare::shown_full(&url), site: shown(&url), url, ..CardMeta::default() })
    }

    /// The card to store: these words with the picture (`blob`, its size in px) if one was had.
    pub fn info(&self, picture: Option<(String, u32, u32)>) -> CardInfo {
        let (blob, pw, ph) = picture.map_or((String::new(), 0, 0), |(b, w, h)| (b, w, h));
        CardInfo { url: self.url.clone(), title: self.title.clone(), description: self.description.clone(), site: if self.site.is_empty() { shown(&self.url) } else { self.site.clone() }, blob, pic_w: pw, pic_h: ph }
    }
}

/// A card as stored with its text box: the link, its words, its picture (a blob, "" without, and
/// its size in px).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CardInfo {
    pub url: String,
    pub title: String,
    pub description: String,
    pub site: String,
    pub blob: String,
    pub pic_w: u32,
    pub pic_h: u32,
}

impl CardInfo {
    pub fn to_json(&self) -> String {
        serde_json::json!({ "u": self.url, "t": self.title, "d": self.description, "s": self.site, "b": self.blob, "bw": self.pic_w, "bh": self.pic_h }).to_string()
    }

    /// From what [`CardInfo::to_json`] wrote (any device's: checked again); None when it isn't.
    pub fn from_json(s: &str) -> Option<CardInfo> {
        if s.len() > 16 * 1024 {
            return None;
        }
        let v: serde_json::Value = serde_json::from_str(s).ok()?;
        let url = clean_url(v.get("u")?.as_str()?)?;
        let str_of = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("");
        let blob = str_of("b");
        let blob = if blob.len() == 64 && blob.bytes().all(|c| c.is_ascii_hexdigit()) { blob.to_ascii_lowercase() } else { String::new() };
        let px = |k: &str| v.get(k).and_then(|x| x.as_u64()).unwrap_or(0).min(100_000) as u32;
        let (pic_w, pic_h) = if blob.is_empty() { (0, 0) } else { (px("bw"), px("bh")) };
        Some(CardInfo { title: clean_title(str_of("t"), &url), description: clean_text(str_of("d"), DESC_MAX), site: clean_text(str_of("s"), SITE_MAX), url, blob, pic_w, pic_h })
    }

    /// The title shown: the page's, else its address.
    pub fn shown_title(&self) -> String {
        if self.title.is_empty() { crate::webshare::shown_full(&self.url) } else { self.title.clone() }
    }

    /// The text box's text: the plain link (what apps without cards show, and search).
    pub fn markdown(&self) -> String {
        let label = self.shown_title().replace(['[', ']'], "");
        format!("[{label}]({})", self.url.replace(['(', ')'], ""))
    }

    /// Whether it has a picture.
    pub fn has_picture(&self) -> bool {
        !self.blob.is_empty() && self.pic_w > 0 && self.pic_h > 0
    }
}

/// One line of text, no control characters, at most `max` characters.
fn clean_text(s: &str, max: usize) -> String {
    let one: String = s.chars().map(|c| if c.is_control() || c.is_whitespace() { ' ' } else { c }).collect();
    let t = one.split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    cut(&t, max)
}

// --- reading a page -----------------------------------------------------------------------------

/// What the open page says about itself, from its DOM: `{u, t, d, s, i}` as JSON (its address,
/// title, description, site name, preview picture — Open Graph and Twitter tags first, else the
/// document's title, its description and its biggest picture among the first ones).
pub const CARD_JS: &str = r#"(function(){
var d=document,q=function(s){var e=d.querySelector(s);return e?(e.getAttribute('content')||'').slice(0,2000):'';};
var t=q('meta[property="og:title"]')||q('meta[name="twitter:title"]')||(d.title||'').slice(0,2000);
var ds=q('meta[property="og:description"]')||q('meta[name="twitter:description"]')||q('meta[name="description"]');
var s=q('meta[property="og:site_name"]')||q('meta[name="application-name"]');
var i=q('meta[property="og:image"]')||q('meta[property="og:image:url"]')||q('meta[name="twitter:image"]')||q('meta[name="twitter:image:src"]');
if(i){try{i=new URL(i,location.href).href;}catch(e){i='';}}
if(!i){var best=0,im=d.images;for(var k=0;k<im.length&&k<40;k++){var g=im[k],a=g.naturalWidth*g.naturalHeight;if(g.naturalWidth>=200&&g.naturalHeight>=120&&a>best&&/^https?:/.test(g.currentSrc||g.src)){best=a;i=g.currentSrc||g.src;}}}
return JSON.stringify({u:location.href,t:t,d:ds,s:s,i:(i||'').slice(0,2048)});})()"#;

/// What [`CARD_JS`] answered about the page at `page_url` (the engine's own idea of the address
/// wins only when it is a web address); None when it isn't that.
pub fn from_json(json: &str, page_url: &str) -> Option<CardMeta> {
    let s = json.trim();
    let inner;
    let s = if s.starts_with('"') {
        inner = serde_json::from_str::<String>(s).ok()?;
        inner.as_str()
    } else {
        s
    };
    if s.len() > 64 * 1024 {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(s).ok()?;
    let str_of = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let url = clean_url(&str_of("u")).or_else(|| clean_url(page_url))?;
    let image = resolve(&url, &str_of("i")).unwrap_or_default();
    Some(CardMeta { title: clean_title(&str_of("t"), &url), description: clean_text(&str_of("d"), DESC_MAX), site: clean_text(&str_of("s"), SITE_MAX), image, url })
}

/// An address on page `base` as a whole web address (absolute, relative, "//host…"); None
/// when it isn't a web address (data:, javascript: …) or too long.
pub fn resolve(base: &str, href: &str) -> Option<String> {
    let h = href.trim();
    if h.is_empty() || h.len() > crate::websource::URL_MAX {
        return None;
    }
    if h.contains("://") {
        return clean_url(h);
    }
    // Another scheme (data:, javascript:, mailto: …).
    if let Some(c) = h.find(':')
        && !h[..c].is_empty()
        && h[..c].chars().all(|ch| ch.is_ascii_alphanumeric() || "+-.".contains(ch))
    {
        return None;
    }
    let base = clean_url(base)?;
    let (scheme, rest) = base.split_once("://")?;
    let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let origin = format!("{scheme}://{}", &rest[..host_end]);
    let out = if let Some(r) = h.strip_prefix("//") {
        format!("{scheme}://{r}")
    } else if h.starts_with('/') {
        format!("{origin}{h}")
    } else {
        let path = rest[host_end..].split(['?', '#']).next().unwrap_or("");
        let dir = path.rfind('/').map_or("/", |i| &path[..=i]);
        if h.starts_with('?') || h.starts_with('#') { format!("{origin}{path}{h}") } else { format!("{origin}{dir}{h}") }
    };
    clean_url(&out)
}

/// What a page's HTML (at `page_url`) says about it: Open Graph and Twitter card tags, else its
/// `<title>`, its description and a big `<img>` with its size given; the canonical address when
/// it is on the same site. Reads at most [`HTML_MAX`] bytes, no scripts, tolerant of broken
/// markup; entities decoded, everything cleaned and cut.
pub fn parse_html(html: &str, page_url: &str) -> Option<CardMeta> {
    let url = clean_url(page_url)?;
    let mut end = html.len().min(HTML_MAX);
    while !html.is_char_boundary(end) {
        end -= 1;
    }
    let h = &html[..end];
    let lower = h.to_ascii_lowercase();
    let mut tags: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut title = String::new();
    let mut canonical = String::new();
    let mut big_img = String::new();
    let mut i = 0;
    while let Some(off) = lower[i..].find('<') {
        let start = i + off;
        let name_end = lower[start + 1..].find(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/').map_or(lower.len(), |e| start + 1 + e);
        let name = &lower[start + 1..name_end];
        let Some(close) = lower[start..].find('>').map(|e| start + e) else { break };
        let attrs = parse_attrs(&h[name_end..close]);
        let get = |k: &str| attrs.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str()).unwrap_or("");
        match name {
            "meta" => {
                let key = if !get("property").is_empty() { get("property") } else { get("name") }.to_ascii_lowercase();
                if !key.is_empty() && !tags.contains_key(&key) {
                    tags.insert(key, get("content").to_string());
                }
            }
            "title" if title.is_empty() => {
                let body_end = lower[close..].find("</title").map_or(lower.len(), |e| close + e);
                title = decode_entities(&h[close + 1..body_end.max(close + 1)]);
            }
            "link" => {
                let rel = get("rel").to_ascii_lowercase();
                if rel.split_ascii_whitespace().any(|r| r == "canonical") && canonical.is_empty() {
                    canonical = get("href").to_string();
                } else if rel == "image_src" && !tags.contains_key("image_src") {
                    tags.insert("image_src".into(), get("href").to_string());
                }
            }
            "img" if big_img.is_empty() => {
                let n = |k: &str| get(k).trim_end_matches("px").parse::<u32>().unwrap_or(0);
                if n("width") >= 200 && n("height") >= 120 {
                    big_img = get("src").to_string();
                }
            }
            // What scripts and styles hold is no markup.
            "script" | "style" | "noscript" | "template" => {
                let closing = format!("</{name}");
                i = lower[close..].find(&closing).map_or(lower.len(), |e| close + e);
                continue;
            }
            _ => {}
        }
        i = close + 1;
    }
    let tag = |keys: &[&str]| keys.iter().map(|k| tags.get(*k).map(|v| v.trim()).unwrap_or("")).find(|v| !v.is_empty()).unwrap_or("").to_string();
    // The canonical address only on the same site (a page can't make its card point elsewhere).
    let canon = [tag(&["og:url"]), canonical].into_iter().filter_map(|c| resolve(&url, &c)).find(|c| shown(c) == shown(&url));
    let url = canon.unwrap_or(url);
    let image = [tag(&["og:image", "og:image:url", "og:image:secure_url", "twitter:image", "twitter:image:src", "image_src"]), big_img].into_iter().filter_map(|i| resolve(&url, &i)).next().unwrap_or_default();
    let t = tag(&["og:title", "twitter:title"]);
    Some(CardMeta {
        title: clean_title(if t.is_empty() { &title } else { &t }, &url),
        description: clean_text(&tag(&["og:description", "twitter:description", "description"]), DESC_MAX),
        site: clean_text(&tag(&["og:site_name", "application-name"]), SITE_MAX),
        image,
        url,
    })
}

/// A tag's attributes (names lower case, values with their entities decoded): `a="x" b='y' c=z d`.
fn parse_attrs(s: &str) -> Vec<(String, String)> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() && out.len() < 64 {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'/') {
            i += 1;
        }
        let ns = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'=' && b[i] != b'/' {
            i += 1;
        }
        if ns == i {
            i += 1;
            continue;
        }
        let name = s[ns..i].to_ascii_lowercase();
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if i < b.len() && b[i] == b'=' {
            i += 1;
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
                let q = b[i];
                let vs = i + 1;
                let ve = b[vs..].iter().position(|&c| c == q).map_or(b.len(), |e| vs + e);
                value = decode_entities(&s[vs..ve]);
                i = (ve + 1).min(b.len());
            } else {
                let vs = i;
                while i < b.len() && !b[i].is_ascii_whitespace() {
                    i += 1;
                }
                value = decode_entities(&s[vs..i]);
            }
        }
        out.push((name, value));
    }
    out
}

/// HTML's entities in `s` decoded (the common named ones and numbers).
fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest[1..].find(|c: char| c == ';' || c == '&' || c.is_whitespace()).map(|e| e + 1).filter(|&e| e <= 12 && rest.as_bytes().get(e) == Some(&b';'));
        let Some(e) = end else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..e];
        let c = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "ndash" => Some('–'),
            "mdash" => Some('—'),
            "hellip" => Some('…'),
            "laquo" => Some('«'),
            "raquo" => Some('»'),
            "bdquo" => Some('„'),
            "ldquo" => Some('“'),
            "rdquo" => Some('”'),
            "auml" => Some('ä'),
            "ouml" => Some('ö'),
            "uuml" => Some('ü'),
            "Auml" => Some('Ä'),
            "Ouml" => Some('Ö'),
            "Uuml" => Some('Ü'),
            "szlig" => Some('ß'),
            _ => name.strip_prefix('#').and_then(|n| if let Some(x) = n.strip_prefix(['x', 'X']) { u32::from_str_radix(x, 16).ok() } else { n.parse().ok() }).and_then(char::from_u32),
        };
        match c {
            Some(c) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

// --- how a card looks ----------------------------------------------------------------------------

/// Where a card's parts go (page points from its top-left corner), the same on every device:
/// as wide as its box, the picture left when the card is wide, on top when it is narrow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CardLayout {
    pub w: f32,
    pub h: f32,
    /// The picture's place (None: no picture).
    pub pic: Option<Rect>,
    /// Where the words go: the site, the title (bold, at most [`TITLE_LINES`] lines), the
    /// description (at most [`DESC_LINES`]).
    pub text: Rect,
    pub site_size: f32,
    pub title_size: f32,
    pub desc_size: f32,
    pub radius: f32,
}

pub const TITLE_LINES: usize = 2;
pub const DESC_LINES: usize = 2;
/// Line height as a share of the font size.
pub const LEADING: f32 = 1.28;

/// The card `w` points wide at font size `size` (12: as made), with or without a picture of
/// `pic` px.
pub fn layout(w: f32, size: f32, pic: Option<(u32, u32)>) -> CardLayout {
    let k = (if size.is_finite() && size > 0.0 { size } else { SIZE }) / SIZE;
    let w = if w.is_finite() { w.max(80.0) } else { WIDTH };
    let pad = 10.0 * k;
    let (site, title, desc) = (8.0 * k, 11.0 * k, 9.0 * k);
    // Site line, gap, two title lines, gap, two description lines.
    let text_h = site * LEADING + 3.0 * k + title * LEADING * TITLE_LINES as f32 + 3.0 * k + desc * LEADING * DESC_LINES as f32;
    let block = text_h + 2.0 * pad;
    let pic = pic.filter(|(pw, ph)| *pw > 0 && *ph > 0);
    let wide = w >= 250.0 * k;
    let (h, pic_r, text) = match pic {
        Some(_) if wide => {
            let pw = (block * 1.25).min(w * 0.38);
            (block, Some(Rect::new(0.0, 0.0, pw, block)), Rect::new(pw + pad, pad, w - pad, block - pad))
        }
        Some((pw, ph)) => {
            let top = (w * ph as f32 / pw as f32).clamp(w * 0.4, w * 0.6);
            (top + block, Some(Rect::new(0.0, 0.0, w, top)), Rect::new(pad, top + pad, w - pad, top + block - pad))
        }
        None => (block, None, Rect::new(pad, pad, w - pad, block - pad)),
    };
    CardLayout { w, h, pic: pic_r, text, site_size: site, title_size: title, desc_size: desc, radius: 10.0 * k }
}

/// About as much of `text` as fits in `lines` lines `width` points wide at `size` (a word cut
/// off ends in "…"): for renderers that can't cut text to lines themselves.
pub fn fit(text: &str, width: f32, size: f32, lines: usize) -> String {
    let per_line = ((width / (size * 0.52)).floor() as usize).max(4);
    let mut out: Vec<String> = Vec::new();
    let mut line = String::new();
    let words: Vec<&str> = text.split_whitespace().collect();
    for (i, w) in words.iter().enumerate() {
        let len = line.chars().count() + usize::from(!line.is_empty()) + w.chars().count();
        if len <= per_line || line.is_empty() {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(w);
            continue;
        }
        out.push(std::mem::take(&mut line));
        if out.len() == lines {
            let last = out.pop().unwrap_or_default();
            out.push(cut(&format!("{last} {}", words[i..].join(" ")), per_line));
            return out.join("\n");
        }
        line.push_str(w);
    }
    if !line.is_empty() {
        out.push(line);
    }
    let n = out.len();
    if n > lines {
        out.truncate(lines);
    }
    out.iter().map(|l| cut(l, per_line)).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_graph_tags_make_the_card_and_plain_pages_fall_back() {
        let html = r#"<!doctype html><html><head>
            <title>Fallback &amp; mehr</title>
            <meta property="og:title" content="Der Satz des Pythagoras &ndash; einfach erkl&auml;rt">
            <meta name='description' content='Kurz: a² + b² = c².'>
            <meta property=og:site_name content=Mathebuch>
            <meta property="og:image" content="/bilder/dreieck.png">
            <link rel="canonical" href="https://schule.de/pythagoras">
            <script>var x = "<meta property='og:title' content='Falle'>";</script>
            </head><body><img src="x.png" width="10" height="10"></body></html>"#;
        let m = parse_html(html, "https://schule.de/pythagoras?ref=1").unwrap();
        assert_eq!(m.title, "Der Satz des Pythagoras – einfach erklärt");
        assert_eq!(m.description, "Kurz: a² + b² = c².");
        assert_eq!(m.site, "Mathebuch");
        assert_eq!(m.image, "https://schule.de/bilder/dreieck.png");
        assert_eq!(m.url, "https://schule.de/pythagoras", "canonical on the same site");
        let plain = parse_html("<title>Nur ein Titel</title><img src='gross.jpg' width=400 height=300>", "https://a.de/b/c.html").unwrap();
        assert_eq!((plain.title.as_str(), plain.image.as_str(), plain.site.as_str()), ("Nur ein Titel", "https://a.de/b/gross.jpg", ""));
        assert_eq!(plain.info(None).site, "a.de", "the host when the page names no site");
    }

    #[test]
    fn hostile_html_is_harmless() {
        // A canonical address elsewhere, a script picture, broken markup, a huge page.
        let html = r#"<meta property="og:url" content="https://evil.example/"><meta property="og:image" content="javascript:alert(1)"><title>A<b"#;
        let m = parse_html(html, "https://a.de/").unwrap();
        assert_eq!(m.url, "https://a.de/");
        assert!(m.image.is_empty());
        assert!(parse_html("<title>x</title>", "file:///etc/passwd").is_none());
        let big = format!("<title>{}</title>", "ä".repeat(2 * HTML_MAX));
        let m = parse_html(&big, "https://a.de/").unwrap();
        assert!(m.title.chars().count() <= crate::websource::TITLE_MAX);
        let m = parse_html(&format!("<meta name=description content='{}\u{0}\n'>", "x ".repeat(5000)), "https://a.de/").unwrap();
        assert!(m.description.chars().count() <= DESC_MAX && !m.description.contains('\0'));
        assert!(parse_html("<<<>>><meta <title", "https://a.de/").is_some());
        assert_eq!(decode_entities("&#x41;&#66;&bogus;&amp;&"), "AB&bogus;&&");
    }

    #[test]
    fn addresses_resolve_against_the_page() {
        let b = "https://a.de/x/y.html?q=1#h";
        assert_eq!(resolve(b, "z.png").as_deref(), Some("https://a.de/x/z.png"));
        assert_eq!(resolve(b, "/z.png").as_deref(), Some("https://a.de/z.png"));
        assert_eq!(resolve(b, "//cdn.de/z.png").as_deref(), Some("https://cdn.de/z.png"));
        assert_eq!(resolve(b, "http://b.de/").as_deref(), Some("http://b.de/"));
        assert_eq!(resolve(b, "?p=2").as_deref(), Some("https://a.de/x/y.html?p=2"));
        assert_eq!(resolve(b, "data:image/png;base64,xx"), None);
        assert_eq!(resolve(b, "javascript:alert(1)"), None);
        assert_eq!(resolve(b, ""), None);
    }

    #[test]
    fn the_dom_answer_and_the_stored_card_are_checked() {
        let json = r#"{"u":"https://a.de/p","t":"Titel","d":"Beschreibung","s":"","i":"/b.jpg"}"#;
        let m = from_json(json, "https://other.de/").unwrap();
        assert_eq!((m.url.as_str(), m.image.as_str()), ("https://a.de/p", "https://a.de/b.jpg"));
        assert_eq!(from_json(&serde_json::to_string(json).unwrap(), "").unwrap(), m, "WebView2's string");
        assert_eq!(from_json(r#"{"u":"about:blank"}"#, "https://x.de/").unwrap().url, "https://x.de/");
        assert!(from_json("[]", "about:blank").is_none());
        let info = m.info(Some(("ab".repeat(32), 640, 480)));
        assert_eq!(info.site, "a.de");
        assert_eq!(CardInfo::from_json(&info.to_json()), Some(info.clone()));
        assert_eq!(info.markdown(), "[Titel](https://a.de/p)");
        // A blob that is no blob id: no picture.
        let bad = CardInfo { blob: "../../etc/passwd".into(), ..info.clone() };
        assert!(!CardInfo::from_json(&bad.to_json()).unwrap().has_picture());
        assert!(CardInfo::from_json(r#"{"u":"ftp://x"}"#).is_none());
        let bare = CardMeta::bare("https://www.a.de/lang/weg").unwrap().info(None);
        assert_eq!((bare.title.as_str(), bare.site.as_str()), ("a.de/lang/weg", "a.de"));
    }

    #[test]
    fn a_card_lays_out_wide_narrow_and_without_a_picture() {
        let wide = layout(WIDTH, SIZE, Some((800, 400)));
        let p = wide.pic.unwrap();
        assert_eq!((p.x0, p.y0, p.y1), (0.0, 0.0, wide.h));
        assert!(wide.text.x0 > p.x1 && wide.text.x1 < WIDTH && wide.h > 60.0 && wide.h < 110.0, "{wide:?}");
        let narrow = layout(180.0, SIZE, Some((800, 400)));
        let p = narrow.pic.unwrap();
        assert_eq!((p.x1, p.y0), (180.0, 0.0));
        assert!(narrow.text.y0 > p.y1 && narrow.h > wide.h);
        let none = layout(WIDTH, SIZE, None);
        assert!(none.pic.is_none() && none.text.x0 < 20.0 && none.h == wide.h);
        let big = layout(WIDTH * 2.0, SIZE * 2.0, None);
        assert!((big.h - none.h * 2.0).abs() < 0.01, "scales with its size");
        let t = fit("Ein ziemlich langer Titel, der nicht in zwei Zeilen passt, weil er so lang ist", 120.0, 11.0, 2);
        assert_eq!(t.lines().count(), 2);
        assert!(t.ends_with('…'), "{t}");
        assert_eq!(fit("Kurz", 120.0, 11.0, 2), "Kurz");
    }
}
