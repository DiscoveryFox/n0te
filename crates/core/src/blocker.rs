//! Blocking ads, trackers and cookie banners in the browser (Einstellungen › Browser: "Werbung
//! und Tracker blockieren", "Cookie-Banner ausblenden"), the same on every device.
//!
//! - The rules are the public filter lists in Adblock Plus syntax ([`LISTS`]: EasyList,
//!   EasyList Germany, EasyPrivacy, EasyList Cookie). Their licences (GPL / CC BY-SA) don't let
//!   n0te ship them, so each device downloads them itself, straight from where their authors
//!   publish them (no n0te server), refreshed about weekly ([`due`]), kept in a folder of its
//!   own ([`Cache`]). Until the first download a small list of n0te's own works ([`BUILTIN_HOSTS`],
//!   [`BUILTIN_COOKIE_SELECTORS`]). Tests never download anything.
//! - Matching is Brave's adblock-rust (MPL-2.0, unmodified): a request of a page is blocked
//!   ([`Blocker::blocks`]: Android's `shouldInterceptRequest`, WebView2's `WebResourceRequested`),
//!   or the lists become WebKit's content-blocking rules ([`content_rules`]: WebKitGTK, the
//!   iPad). What it can't block it hides: CSS for the page ([`Blocker::cosmetic`], put into the
//!   page as data by [`cosmetic_script`] or as a user style sheet); a cookie banner's lock on
//!   scrolling is undone ([`UNLOCK_JS`]).
//! - Never blocked: the page itself (the main frame), n0te's own scripts (they aren't requests),
//!   anything on a host where the blocker is off ([`off_here`], "Blocker auf dieser Seite aus").
//!
//! Everything a list brings is untrusted: a list is at most [`MAX_LIST_BYTES`], a selector or a
//! style that could leave its rule ([`selector_ok`], [`style_ok`]) is dropped, and the CSS goes
//! into a page only as JSON-escaped data.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use adblock::lists::{FilterSet, ParseOptions, RuleTypes};
use adblock::request::Request;

/// What a list is for: which switch turns it on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// "Werbung und Tracker blockieren".
    Ads,
    /// "Cookie-Banner ausblenden".
    Cookies,
}

/// A filter list: its key (the cache's file name), name, where its authors publish it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct List {
    pub id: &'static str,
    pub name: &'static str,
    pub url: &'static str,
    pub kind: Kind,
}

/// The lists n0te downloads (each from its original source, never from n0te).
pub const LISTS: [List; 4] = [
    List { id: "easylist", name: "EasyList", url: "https://easylist.to/easylist/easylist.txt", kind: Kind::Ads },
    List { id: "easylistgermany", name: "EasyList Germany", url: "https://easylist.to/easylistgermany/easylistgermany.txt", kind: Kind::Ads },
    List { id: "easyprivacy", name: "EasyPrivacy", url: "https://easylist.to/easylist/easyprivacy.txt", kind: Kind::Ads },
    List { id: "easylist-cookie", name: "EasyList Cookie", url: "https://secure.fanboy.co.nz/fanboy-cookiemonster.txt", kind: Kind::Cookies },
];

/// The hosts the lists come from (for the settings' text: what is contacted).
pub const SOURCES: &str = "easylist.to, secure.fanboy.co.nz";

/// A downloaded list is at most this big (bytes): bigger ones are refused.
pub const MAX_LIST_BYTES: usize = 12 << 20;
/// A list is downloaded again after this long (ms): about weekly.
pub const REFRESH_MS: i64 = 7 * 24 * 3600 * 1000;
/// After a failed download, the next try comes this much later (ms).
pub const RETRY_MS: i64 = 6 * 3600 * 1000;
/// Hosts kept with the blocker off at most.
pub const OFF_MAX: usize = 500;
/// WebKit's content-blocking rules at most (Safari refuses lists beyond 150 000).
pub const MAX_CONTENT_RULES: usize = 150_000;

/// Hosts of ads and trackers n0te knows by itself (blocked as third parties until the lists are
/// there; written for n0te, not taken from a list).
pub const BUILTIN_HOSTS: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "google-analytics.com",
    "googletagservices.com",
    "adservice.google.com",
    "adnxs.com",
    "adsrvr.org",
    "amazon-adsystem.com",
    "criteo.com",
    "criteo.net",
    "taboola.com",
    "outbrain.com",
    "scorecardresearch.com",
    "quantserve.com",
    "moatads.com",
    "rubiconproject.com",
    "pubmatic.com",
    "openx.net",
    "casalemedia.com",
    "smartadserver.com",
    "adform.net",
    "yieldlab.net",
    "teads.tv",
    "33across.com",
    "bidswitch.net",
    "mathtag.com",
    "rlcdn.com",
    "demdex.net",
    "hotjar.com",
    "mouseflow.com",
    "clarity.ms",
    "chartbeat.com",
    "ioam.de",
    "xiti.com",
    "adition.com",
    "yieldlove.com",
    "adalliance.io",
    "sascdn.com",
    "media.net",
    "adsafeprotected.com",
    "doubleverify.com",
    "everesttech.net",
    "agkn.com",
    "bluekai.com",
    "krxd.net",
    "exelator.com",
    "adtech.de",
    "advertising.com",
    "zemanta.com",
    "sharethrough.com",
    "indexww.com",
    "lijit.com",
    "contextweb.com",
    "3lift.com",
    "seedtag.com",
    "nr-data.net",
];

/// Cookie banners n0te knows by itself (the consent tools most sites use; hidden until the
/// cookie list is there).
pub const BUILTIN_COOKIE_SELECTORS: &[&str] = &[
    "#onetrust-consent-sdk",
    "#onetrust-banner-sdk",
    "#CybotCookiebotDialog",
    "#CybotCookiebotDialogBodyUnderlay",
    "#usercentrics-root",
    "#usercentrics-cmp-ui",
    "#didomi-host",
    "#qc-cmp2-container",
    ".qc-cmp2-container",
    "div[id^=\"sp_message_container_\"]",
    "#BorlabsCookieBox",
    "#cmplz-cookiebanner-container",
    "#cookie-law-info-bar",
    "#cookie-notice",
    ".cc-window.cc-banner",
    "#cookiescript_injected",
    "#truste-consent-track",
    ".truste_overlay",
    ".truste_box_overlay",
    "#consent_blackbar",
    ".osano-cm-window",
    "#iubenda-cs-banner",
    "#cmpbox",
    "#cmpbox2",
    "#gdpr-cookie-message",
];

// --- per site ----------------------------------------------------------------------------------

/// The host the blocker's per-site switch keeps (as zoom: lower case, without "www.").
pub fn site_of(url: &str) -> String {
    crate::browser::host_of(url)
}

/// Whether the blocker is off on `url` ("Blocker auf dieser Seite aus" for its host or a
/// domain above it).
pub fn off_here(off: &[String], url: &str) -> bool {
    let host = site_of(url);
    !host.is_empty() && off.iter().any(|o| !o.is_empty() && (host == *o || host.ends_with(&format!(".{o}"))))
}

/// Turns the blocker off on `url`'s host (`off` true) or on again (also where a domain above it
/// was off). The newest first, at most [`OFF_MAX`].
pub fn set_off(off: &mut Vec<String>, url: &str, on_off: bool) {
    let host = site_of(url);
    if host.is_empty() {
        return;
    }
    off.retain(|o| !(host == *o || host.ends_with(&format!(".{o}"))));
    if on_off {
        off.insert(0, host);
        off.truncate(OFF_MAX);
    }
}

/// The hosts with the blocker off as the settings keep them (one line, apart by spaces).
pub fn off_text(off: &[String]) -> String {
    off.join(" ")
}

pub fn off_parse(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for h in text.split_whitespace() {
        let h = h.trim().to_lowercase();
        let fine = !h.is_empty() && h.len() <= 253 && h.chars().all(|c| c.is_ascii_alphanumeric() || "-.:[]".contains(c));
        if fine && !out.contains(&h) && out.len() < OFF_MAX {
            out.push(h);
        }
    }
    out
}

// --- the cache of downloaded lists ---------------------------------------------------------------

/// When a list was downloaded and tried last, with what its server said about its version.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Meta {
    /// The last good download (ms since 1970; 0: none yet).
    #[serde(default)]
    pub fetched: i64,
    /// The last try (ms), good or not.
    #[serde(default)]
    pub tried: i64,
    /// The server's ETag and Last-Modified (asked with If-None-Match / If-Modified-Since).
    #[serde(default)]
    pub etag: String,
    #[serde(default)]
    pub modified: String,
}

/// Whether a list is to be downloaded now: never downloaded or older than [`REFRESH_MS`], and
/// not tried within [`RETRY_MS`] (a server that fails isn't asked again and again).
pub fn due(meta: Option<&Meta>, now: i64) -> bool {
    let Some(m) = meta else { return true };
    let stale = m.fetched <= 0 || now - m.fetched >= REFRESH_MS || now < m.fetched;
    let rested = m.tried <= 0 || now - m.tried >= RETRY_MS || now < m.tried;
    stale && rested
}

/// Whether downloaded text is a filter list worth keeping: not too big, text, and lines a list
/// has (a header or rules), not a web page or an error.
pub fn looks_like_list(text: &str) -> bool {
    if text.len() > MAX_LIST_BYTES || text.len() < 16 {
        return false;
    }
    let head = text.trim_start_matches('\u{feff}').trim_start();
    if head.starts_with('<') {
        return false;
    }
    let rules = text.lines().take(4000).filter(|l| l.starts_with("||") || l.contains("##") || l.starts_with("@@") || l.starts_with('!')).count();
    head.starts_with("[Adblock") || rules >= 10
}

/// The folder downloaded lists are kept in: per list its text (`<id>.txt`) and [`Meta`]
/// (`<id>.json`).
#[derive(Debug, Clone)]
pub struct Cache {
    pub dir: PathBuf,
}

impl Cache {
    pub fn new(dir: impl Into<PathBuf>) -> Cache {
        Cache { dir: dir.into() }
    }

    fn file(&self, id: &str, ext: &str) -> PathBuf {
        self.dir.join(format!("{id}.{ext}"))
    }

    /// What is known about list `id` (None: never tried).
    pub fn meta(&self, id: &str) -> Option<Meta> {
        let text = std::fs::read_to_string(self.file(id, "json")).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// List `id`'s text (None: none kept, or not a list).
    pub fn text(&self, id: &str) -> Option<String> {
        let path = self.file(id, "txt");
        if std::fs::metadata(&path).ok()?.len() > MAX_LIST_BYTES as u64 {
            return None;
        }
        std::fs::read_to_string(path).ok().filter(|t| looks_like_list(t))
    }

    /// The names of the lists kept (what the settings say is downloaded).
    pub fn names(&self) -> Vec<&'static str> {
        LISTS.iter().filter(|l| self.file(l.id, "txt").is_file()).map(|l| l.name).collect()
    }

    /// The lists due for a download now ([`due`]).
    pub fn due(&self, now: i64) -> Vec<List> {
        LISTS.iter().copied().filter(|l| due(self.meta(l.id).as_ref(), now)).collect()
    }

    /// A download of list `id` at `now`: its text (None: unchanged since the last, HTTP 304)
    /// with the server's ETag and Last-Modified. False when the text isn't a list (kept as a
    /// try: not asked again for a while).
    pub fn store(&self, id: &str, text: Option<&str>, etag: &str, modified: &str, now: i64) -> std::io::Result<bool> {
        std::fs::create_dir_all(&self.dir)?;
        let mut m = self.meta(id).unwrap_or_default();
        m.tried = now;
        let good = match text {
            Some(t) if looks_like_list(t) => {
                // (Written whole, then put in place: a reader never sees half a list.)
                let tmp = self.file(id, "txt.part");
                std::fs::write(&tmp, t)?;
                std::fs::rename(&tmp, self.file(id, "txt"))?;
                true
            }
            Some(_) => false,
            None => self.file(id, "txt").is_file(),
        };
        if good {
            m.fetched = now;
            m.etag = clean_header(etag);
            m.modified = clean_header(modified);
        }
        std::fs::write(self.file(id, "json"), serde_json::to_string(&m).unwrap_or_default())?;
        Ok(good)
    }

    /// A failed download of list `id` at `now` (not tried again for [`RETRY_MS`]).
    pub fn failed(&self, id: &str, now: i64) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let mut m = self.meta(id).unwrap_or_default();
        m.tried = now;
        std::fs::write(self.file(id, "json"), serde_json::to_string(&m).unwrap_or_default())
    }

    /// The texts kept for the lists of `kind`.
    pub fn texts(&self, kind: Kind) -> Vec<String> {
        LISTS.iter().filter(|l| l.kind == kind).filter_map(|l| self.text(l.id)).collect()
    }
}

/// A server's ETag / Last-Modified as kept and sent back: printable ASCII only, short.
fn clean_header(v: &str) -> String {
    v.chars().filter(|c| c.is_ascii_graphic() || *c == ' ').take(200).collect::<String>().trim().to_string()
}

// --- the rules ---------------------------------------------------------------------------------

/// The rules of one switch: adblock-rust's engine (network rules and the cosmetic ones bound to
/// hosts) and the generic element-hiding selectors of its lists (valid ones only).
pub struct Rules {
    engine: adblock::Engine,
    generic: Vec<String>,
}

impl std::fmt::Debug for Rules {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Rules").field("generic", &self.generic.len()).finish()
    }
}

/// The built-in rules of `kind`, as list text.
pub fn builtin(kind: Kind) -> String {
    match kind {
        Kind::Ads => BUILTIN_HOSTS.iter().map(|h| format!("||{h}^$third-party\n")).collect(),
        Kind::Cookies => BUILTIN_COOKIE_SELECTORS.iter().map(|s| format!("##{s}\n")).collect(),
    }
}

impl Rules {
    /// The rules of `lists` (list texts) and the built-in ones of `kind`.
    pub fn build(kind: Kind, lists: &[String]) -> Rules {
        let mut set = FilterSet::new(false);
        let mut generic: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let builtin = builtin(kind);
        for text in lists.iter().map(String::as_str).chain(std::iter::once(builtin.as_str())) {
            for line in text.lines() {
                if let Some(sel) = generic_selector(line)
                    && seen.insert(sel.to_string())
                {
                    generic.push(sel.to_string());
                }
            }
            set.add_filter_list(text.to_string(), ParseOptions::default());
        }
        Rules { engine: adblock::Engine::new_with_filter_set(set), generic }
    }

    /// Whether a request for `url` (of `kind`: "script", "image", … see [`request_type`]) by page
    /// `page` is blocked. A page's own address (a document) never is.
    pub fn blocks(&self, url: &str, page: &str, kind: &str) -> bool {
        if kind == "document" || !crate::webshare::is_web(url) {
            return false;
        }
        let Ok(req) = Request::new(url, page, kind, "get") else { return false };
        self.engine.check_network_request(&req).should_block()
    }

    /// The CSS rules that hide what the lists hide on `page` (one rule per selector, so one the
    /// engine doesn't know leaves the others standing).
    fn css(&self, page: &str, out: &mut String, seen: &mut HashSet<String>) {
        let res = self.engine.url_cosmetic_resources(page);
        let mut hide = |s: &str, out: &mut String| {
            if selector_ok(s) && seen.insert(s.to_string()) {
                out.push_str(s);
                out.push_str("{display:none!important}\n");
            }
        };
        if !res.generichide {
            for s in &self.generic {
                if !res.exceptions.contains(s) {
                    hide(s, out);
                }
            }
        }
        let mut specific: Vec<&String> = res.hide_selectors.iter().collect();
        specific.sort();
        for s in specific {
            hide(s, out);
        }
        // Rules with a style of their own (":style(…)"): pure CSS only, valid only.
        let mut styled: Vec<(String, String)> = res
            .procedural_actions
            .iter()
            .filter_map(|j| serde_json::from_str::<adblock::cosmetic_filter_cache::ProceduralOrActionFilter>(j).ok())
            .filter_map(|p| p.as_css())
            .filter(|(s, st)| selector_ok(s) && style_ok(st))
            .collect();
        styled.sort();
        for (s, st) in styled {
            out.push_str(&s);
            out.push('{');
            out.push_str(&st);
            out.push_str("}\n");
        }
    }
}

/// A generic element-hiding rule's selector (`##selector`, for every site), if `line` is one.
fn generic_selector(line: &str) -> Option<&str> {
    let s = line.trim().strip_prefix("##")?;
    // Scriptlets and HTML filters are for other blockers.
    if s.starts_with('+') || s.starts_with('^') || s.is_empty() {
        return None;
    }
    selector_ok(s).then_some(s)
}

/// Extended syntax of other blockers that isn't CSS (a rule with it is left out).
const NOT_CSS: &[&str] = &[":-abp-", ":has-text(", ":xpath(", ":matches-css", ":upward(", ":remove(", ":style(", ":watch-attr(", ":min-text-length(", ":others(", ":matches-path(", ":matches-attr(", ":matches-prop(", ":contains(", ":nth-ancestor(", ":remove-attr(", ":remove-class(", ":-abp-has("];

/// Whether `s` is a selector that can safely stand in a rule of its own: not too long, no
/// braces, comments or line breaks, quotes and brackets closed, no escape at its end (each could
/// end the rule and start one of the list's own), no other blockers' extended syntax.
pub fn selector_ok(s: &str) -> bool {
    if s.is_empty() || s.len() > 1000 || s.trim() != s {
        return false;
    }
    if s.contains(['{', '}', '\n', '\r', '\0', '<']) || s.contains("/*") || s.contains("*/") {
        return false;
    }
    let lower = s.to_ascii_lowercase();
    if NOT_CSS.iter().any(|x| lower.contains(x)) {
        return false;
    }
    balanced(s)
}

/// Quotes, brackets and parentheses closed, in order; no escape left open at the end.
fn balanced(s: &str) -> bool {
    let mut stack: Vec<char> = Vec::new();
    let mut quote: Option<char> = None;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if chars.next().is_none() {
                return false;
            }
            continue;
        }
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '[' | '(' => stack.push(c),
            ']' if stack.pop() != Some('[') => return false,
            ')' if stack.pop() != Some('(') => return false,
            _ => {}
        }
    }
    quote.is_none() && stack.is_empty()
}

/// Whether `st` is a style that can stand in a rule (no way out of it, nothing loaded).
pub fn style_ok(st: &str) -> bool {
    let lower = st.to_ascii_lowercase();
    !st.is_empty() && st.len() <= 500 && !st.contains(['{', '}', '<', '\\', '\n', '\r']) && !lower.contains("url(") && !lower.contains("@import") && !lower.contains("expression(") && !st.contains("/*") && balanced(st)
}

// --- the blocker ---------------------------------------------------------------------------------

/// The switches: what is blocked and where not.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Prefs {
    /// "Werbung und Tracker blockieren".
    pub ads: bool,
    /// "Cookie-Banner ausblenden".
    pub cookies: bool,
    /// Hosts with the blocker off.
    pub off: Vec<String>,
}

impl Prefs {
    /// Whether anything is blocked on `page`.
    pub fn on_for(&self, page: &str) -> bool {
        (self.ads || self.cookies) && !off_here(&self.off, page)
    }
}

/// What hides things on a page: CSS, and whether a cookie banner's scroll lock is undone.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Cosmetic {
    pub css: String,
    pub unlock: bool,
}

/// The rules of both switches (built once the lists are read: [`Blocker::from_cache`]).
#[derive(Debug)]
pub struct Blocker {
    pub ads: Rules,
    pub cookies: Rules,
    /// Which lists it was built from (names), for the settings.
    pub lists: Vec<&'static str>,
}

impl Blocker {
    /// The built-in rules only (before the first download).
    pub fn builtin() -> Blocker {
        Blocker { ads: Rules::build(Kind::Ads, &[]), cookies: Rules::build(Kind::Cookies, &[]), lists: Vec::new() }
    }

    /// The rules of the lists kept in `cache` (the built-in ones with them).
    pub fn from_cache(cache: &Cache) -> Blocker {
        let lists = LISTS.iter().filter(|l| cache.text(l.id).is_some()).map(|l| l.name).collect();
        Blocker { ads: Rules::build(Kind::Ads, &cache.texts(Kind::Ads)), cookies: Rules::build(Kind::Cookies, &cache.texts(Kind::Cookies)), lists }
    }

    /// The rules of list texts given (tests, fixtures).
    pub fn from_texts(ads: &[String], cookies: &[String]) -> Blocker {
        Blocker { ads: Rules::build(Kind::Ads, ads), cookies: Rules::build(Kind::Cookies, cookies), lists: Vec::new() }
    }

    /// Whether page `page`'s request for `url` (of `kind`, see [`request_type`]) is blocked with
    /// `prefs`.
    pub fn blocks(&self, prefs: &Prefs, url: &str, page: &str, kind: &str) -> bool {
        if !prefs.on_for(page) {
            return false;
        }
        (prefs.ads && self.ads.blocks(url, page, kind)) || (prefs.cookies && self.cookies.blocks(url, page, kind))
    }

    /// What hides things on `page` with `prefs` (None: nothing).
    pub fn cosmetic(&self, prefs: &Prefs, page: &str) -> Option<Cosmetic> {
        if !prefs.on_for(page) || !crate::webshare::is_web(page) {
            return None;
        }
        let mut css = String::new();
        let mut seen = HashSet::new();
        if prefs.ads {
            self.ads.css(page, &mut css, &mut seen);
        }
        if prefs.cookies {
            self.cookies.css(page, &mut css, &mut seen);
        }
        (!css.is_empty() || prefs.cookies).then_some(Cosmetic { css, unlock: prefs.cookies })
    }
}

/// A request's kind for the rules when the engine doesn't say (Android): from its `Accept`
/// header and its address; the page itself ("document") when `main_frame`.
pub fn request_type(url: &str, accept: &str, main_frame: bool) -> &'static str {
    if main_frame {
        return "document";
    }
    let accept = accept.to_ascii_lowercase();
    let path = url.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase();
    let ext = path.rsplit('/').next().and_then(|f| f.rsplit_once('.')).map_or("", |(_, e)| e);
    if accept.starts_with("text/html") {
        "sub_frame"
    } else if accept.starts_with("text/css") || ext == "css" {
        "stylesheet"
    } else if accept.starts_with("image/") || matches!(ext, "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "svg" | "ico" | "bmp") {
        "image"
    } else if matches!(ext, "js" | "mjs") {
        "script"
    } else if matches!(ext, "woff" | "woff2" | "ttf" | "otf" | "eot") {
        "font"
    } else if accept.starts_with("video/") || accept.starts_with("audio/") || matches!(ext, "mp4" | "webm" | "m3u8" | "mp3" | "ogg" | "m4a" | "ts") {
        "media"
    } else {
        "other"
    }
}

// --- into the page -------------------------------------------------------------------------------

/// Undoes a cookie banner's lock on scrolling: when the page can't scroll (`overflow: hidden` on
/// the root or the body, or a body fixed in place) while a consent box is hidden and none shows,
/// the page scrolls again. Looked at when the page is there and twice more after (banners come
/// late); nothing kept between calls.
pub const UNLOCK_JS: &str = r#"function(){var d=document,w=window;if(w.top!==w)return;
var Q='[id*="cookie" i],[class*="cookie" i],[id*="consent" i],[class*="consent" i],[id*="gdpr" i],[class*="gdpr" i],[id*="cmp" i],[class*="cmp-" i],[id^="sp_message" i],[id*="didomi" i],[id*="onetrust" i],[id*="usercentrics" i],[id*="cybot" i],[class*="privacy-banner" i]';
function check(){var h=d.documentElement,b=d.body;if(!h||!b)return;var cs=w.getComputedStyle;
var locked=function(e){var s=cs(e);return s.overflowY==='hidden'||s.overflowY==='clip'||(e===b&&s.position==='fixed');};
if(!locked(h)&&!locked(b))return;
var els=d.querySelectorAll(Q),hidden=0;
for(var i=0;i<els.length&&i<300;i++){var e=els[i];if(e===h||e===b)continue;var s=cs(e);
if(s.display==='none'){hidden++;continue;}
var r=e.getBoundingClientRect();if(s.visibility!=='hidden'&&r.height>40&&r.width>40&&(s.position==='fixed'||s.position==='sticky'))return;}
if(!hidden)return;
[h,b].forEach(function(e){var s=cs(e);if(s.overflowY==='hidden'||s.overflowY==='clip'){e.style.setProperty('overflow','visible','important');e.style.setProperty('overflow-y','auto','important');}
if(e===b&&s.position==='fixed'){e.style.setProperty('position','static','important');}});}
var go=function(){check();setTimeout(check,1200);setTimeout(check,3500);};
if(d.readyState==='loading'){d.addEventListener('DOMContentLoaded',go,{once:true});}else{go();}}"#;

/// The script that hides what `c` hides in a page (and undoes a cookie banner's scroll lock):
/// for the start of a document (or later: again changes nothing). The CSS goes in as JSON data;
/// a constructed style sheet where the page can take one (a page's own rules can't refuse it),
/// else a style element, put back when the page removes it.
pub fn cosmetic_script(c: &Cosmetic) -> String {
    let css = serde_json::to_string(&c.css).unwrap_or_else(|_| "\"\"".into());
    let unlock = if c.unlock { format!("({UNLOCK_JS})();") } else { String::new() };
    format!(
        r#"(function(css){{var d=document,M='n0te-block';
if(css){{var done=false;try{{if(d.adoptedStyleSheets&&typeof CSSStyleSheet==='function'&&'replaceSync' in CSSStyleSheet.prototype){{var mine=d.adoptedStyleSheets.filter(function(x){{return x.cssRules.length&&x.cssRules[0].selectorText===M;}});
if(!mine.length){{var sh=new CSSStyleSheet();sh.replaceSync(M+'{{}}\n'+css);d.adoptedStyleSheets=d.adoptedStyleSheets.concat([sh]);}}else{{mine[0].replaceSync(M+'{{}}\n'+css);}}done=true;}}}}catch(e){{}}
if(!done){{var put=function(){{var r=d.documentElement;if(!r)return;var s=d.querySelector('style[data-n0te-block]');if(!s){{s=d.createElement('style');s.setAttribute('data-n0te-block','1');(d.head||r).appendChild(s);}}if(s.textContent!==css)s.textContent=css;}};
put();if(d.readyState==='loading')d.addEventListener('DOMContentLoaded',put,{{once:true}});}}}}
{unlock}return 0;}})({css})"#
    )
}

/// WebKit's content-blocking rules (JSON, as WKContentRuleList and WebKitUserContentFilter take
/// them) for the network rules of `lists` (texts) and the built-in ones of `kind`, at most
/// [`MAX_CONTENT_RULES`]; None when nothing could be made of them.
pub fn content_rules(kind: Kind, lists: &[String]) -> Option<String> {
    use adblock::content_blocking::{CbRule, CbType};
    let mut set = FilterSet::new(true);
    let opts = ParseOptions { rule_types: RuleTypes::NetworkOnly, ..ParseOptions::default() };
    for text in lists {
        set.add_filter_list(text.clone(), opts);
    }
    set.add_filter_list(builtin(kind), opts);
    let (rules, _) = set.into_content_blocking().ok()?;
    // The page itself is never blocked here (its address is what the person asked for).
    let rules: Vec<CbRule> = rules.into_iter().filter(|r| !r.trigger.resource_type.as_ref().is_some_and(|t| t.len() == 1 && t.iter().any(|x| matches!(x, adblock::content_blocking::CbResourceType::Document)))).collect();
    if rules.is_empty() {
        return None;
    }
    let rules = if rules.len() > MAX_CONTENT_RULES {
        // Too many: the exceptions (at the end, they must come last) stay, blocking rules go.
        let (keep, block): (Vec<CbRule>, Vec<CbRule>) = rules.into_iter().partition(|r| r.action.typ == CbType::IgnorePreviousRules);
        let room = MAX_CONTENT_RULES.saturating_sub(keep.len());
        block.into_iter().take(room).chain(keep).collect()
    } else {
        rules
    };
    serde_json::to_string(&rules).ok()
}

/// A short name for rules text (WebKit stores compiled rules by it): changes when they change.
pub fn rules_id(json: &str) -> String {
    let h = blake3::hash(json.as_bytes());
    format!("n0te-{}", &h.to_hex()[..16])
}

/// Where a device keeps the lists (below its cache or data folder).
pub fn cache_in(dir: &Path) -> Cache {
    Cache::new(dir.join("blocker"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADS: &str = "[Adblock Plus 2.0]\n! Title: test\n||ads.example^\n||tracker.test^$third-party\n/banner/*$image\n@@||ads.example/ok.js\nnews.test##.promo\n##.ad-box\n###sponsor\n##div[class^=\"adv-\"]\n##.bad{display:block}\n##+js(nowebrtc)\nquiet.test#@#.ad-box\n";
    const COOKIES: &str = "[Adblock Plus 2.0]\n##.cookie-wall\n||consent.example^$third-party\nshop.test##.shop-consent\n";

    fn prefs() -> Prefs {
        Prefs { ads: true, cookies: true, off: Vec::new() }
    }

    fn blocker() -> Blocker {
        Blocker::from_texts(&[ADS.to_string()], &[COOKIES.to_string()])
    }

    #[test]
    fn requests_are_blocked_by_the_lists_with_their_exceptions_and_options() {
        let b = blocker();
        let p = prefs();
        assert!(b.blocks(&p, "https://ads.example/x.js", "https://news.test/", "script"));
        assert!(!b.blocks(&p, "https://ads.example/ok.js", "https://news.test/", "script"), "an exception");
        // Third-party only: the tracker's own pages use it freely.
        assert!(b.blocks(&p, "https://tracker.test/t.gif", "https://news.test/", "image"));
        assert!(!b.blocks(&p, "https://tracker.test/t.gif", "https://www.tracker.test/", "image"), "first party");
        // A type option.
        assert!(b.blocks(&p, "https://cdn.test/banner/1.png", "https://news.test/", "image"));
        assert!(!b.blocks(&p, "https://cdn.test/banner/1.js", "https://news.test/", "script"), "only images");
        // The page itself never; nothing that isn't the web.
        assert!(!b.blocks(&p, "https://ads.example/", "https://ads.example/", "document"));
        assert!(!b.blocks(&p, "data:text/plain,x", "https://news.test/", "other"));
        // The cookie list's own network rules, only with its switch.
        assert!(b.blocks(&p, "https://consent.example/cmp.js", "https://news.test/", "script"));
        let ads_only = Prefs { cookies: false, ..prefs() };
        assert!(!b.blocks(&ads_only, "https://consent.example/cmp.js", "https://news.test/", "script"));
        assert!(b.blocks(&ads_only, "https://ads.example/x.js", "https://news.test/", "script"));
        let cookies_only = Prefs { ads: false, ..prefs() };
        assert!(!b.blocks(&cookies_only, "https://ads.example/x.js", "https://news.test/", "script"));
    }

    #[test]
    fn the_built_in_rules_work_before_any_list_is_there() {
        let b = Blocker::builtin();
        let p = prefs();
        assert!(b.blocks(&p, "https://securepubads.g.doubleclick.net/tag/js/gpt.js", "https://news.test/", "script"));
        assert!(b.blocks(&p, "https://www.google-analytics.com/analytics.js", "https://news.test/", "script"));
        assert!(!b.blocks(&p, "https://www.google.com/", "https://news.test/", "sub_frame"));
        let c = b.cosmetic(&p, "https://news.test/").unwrap();
        assert!(c.css.contains("#onetrust-consent-sdk{display:none!important}") && c.unlock);
        assert!(builtin(Kind::Ads).lines().all(|l| l.starts_with("||") && l.ends_with("^$third-party")));
        assert!(BUILTIN_COOKIE_SELECTORS.iter().all(|s| selector_ok(s)));
    }

    #[test]
    fn a_site_with_the_blocker_off_gets_everything() {
        let b = blocker();
        let mut p = prefs();
        set_off(&mut p.off, "https://www.news.test/a?b", true);
        assert_eq!(p.off, vec!["news.test".to_string()]);
        assert!(off_here(&p.off, "https://news.test/x") && off_here(&p.off, "http://sub.news.test/") && !off_here(&p.off, "https://othernews.test/"));
        assert!(!b.blocks(&p, "https://ads.example/x.js", "https://news.test/", "script"));
        assert!(b.cosmetic(&p, "https://m.news.test/").is_none());
        assert!(b.blocks(&p, "https://ads.example/x.js", "https://othernews.test/", "script"));
        // On again (a subdomain turns its domain's switch back on too).
        set_off(&mut p.off, "https://m.news.test/", false);
        assert!(p.off.is_empty());
        // Kept as one line; odd things don't come back.
        let mut off = Vec::new();
        set_off(&mut off, "https://a.de/", true);
        set_off(&mut off, "https://b.de/", true);
        set_off(&mut off, "file:///etc", true);
        assert_eq!(off_text(&off), "b.de a.de");
        assert_eq!(off_parse("b.de a.de B.DE <x> javascript:alert(1)"), vec!["b.de".to_string(), "a.de".to_string()]);
        for i in 0..600 {
            set_off(&mut off, &format!("https://h{i}.de/"), true);
        }
        assert_eq!(off.len(), OFF_MAX);
        assert_eq!(off[0], "h599.de");
    }

    #[test]
    fn cosmetic_css_hides_what_the_lists_hide_and_nothing_that_could_escape() {
        let b = blocker();
        let p = prefs();
        let c = b.cosmetic(&p, "https://news.test/a").unwrap();
        for want in [".promo{display:none!important}", ".ad-box{display:none!important}", "#sponsor{display:none!important}", "div[class^=\"adv-\"]{display:none!important}", ".cookie-wall{display:none!important}"] {
            assert!(c.css.contains(want), "{want} in {}", c.css);
        }
        assert!(!c.css.contains(".bad"), "a rule with braces is dropped");
        assert!(!c.css.contains("nowebrtc"), "scriptlets aren't CSS");
        assert!(!c.css.contains(".shop-consent"), "another site's");
        assert_eq!(c.css.matches(".ad-box{").count(), 1, "once");
        // A site's exception from a generic rule.
        let q = b.cosmetic(&p, "https://quiet.test/").unwrap();
        assert!(!q.css.contains(".ad-box{") && q.css.contains("#sponsor{"));
        // Every rule stands alone and closes.
        for line in c.css.lines() {
            assert_eq!(line.matches('{').count(), 1, "{line}");
            assert!(line.ends_with('}'), "{line}");
        }
        // Only the cookie switch: its rules (and the scroll lock undone), no ads'.
        let cookies = b.cosmetic(&Prefs { ads: false, ..prefs() }, "https://news.test/").unwrap();
        assert!(cookies.unlock && cookies.css.contains(".cookie-wall{") && !cookies.css.contains(".promo{"));
        let ads = b.cosmetic(&Prefs { cookies: false, ..prefs() }, "https://news.test/").unwrap();
        assert!(!ads.unlock && !ads.css.contains(".cookie-wall{"));
        assert!(b.cosmetic(&Prefs::default(), "https://news.test/").is_none(), "both off");
        assert!(b.cosmetic(&p, "file:///x").is_none());
    }

    #[test]
    fn selectors_and_styles_that_could_leave_their_rule_are_refused() {
        for good in [".a", "#b > .c", "div[class^=\"x\"]", "#\\31 23", ":is(.a, .b)", "div:has(> .ad)", "[data-x=\"a;b\"]"] {
            assert!(selector_ok(good), "{good}");
        }
        for bad in ["", "a[href*='}']", ".a{color:red}", ".a}body{display:none", ".a /* x */", "a[href=\"x]", "a[href='x", "div(", ".a\\", ".a\n.b", " .a", ".a:-abp-has(.b)", "div:has-text(Werbung)", "x:style(color: red)", ".a<b"] {
            assert!(!selector_ok(bad), "{bad:?}");
        }
        assert!(style_ok("overflow: auto !important"));
        for bad in ["", "background:url(https://x/)", "a}b{", "x:expression(alert(1))", "@import 'x'", "color:red\\;"] {
            assert!(!style_ok(bad), "{bad:?}");
        }
    }

    #[test]
    fn the_cosmetic_script_carries_the_css_as_data() {
        let evil = Cosmetic { css: "x\"});alert(1);//</style>\u{2028}".into(), unlock: true };
        let s = cosmetic_script(&evil);
        let data = serde_json::to_string(&evil.css).unwrap();
        assert!(s.ends_with(&format!("({data})")), "{}", &s[s.len() - 80..]);
        assert!(!s.contains("alert(1);//</style>\u{2028}\"") || s.matches("alert(1)").count() == 1);
        assert!(s.contains("adoptedStyleSheets") && s.contains("data-n0te-block") && s.contains("DOMContentLoaded"));
        assert!(s.contains(UNLOCK_JS));
        let quiet = cosmetic_script(&Cosmetic { css: ".a{display:none!important}\n".into(), unlock: false });
        assert!(!quiet.contains("cookie"));
    }

    #[test]
    fn request_kinds_come_from_accept_and_the_address() {
        assert_eq!(request_type("https://a.de/", "text/html", true), "document");
        assert_eq!(request_type("https://a.de/frame", "text/html,application/xhtml+xml", false), "sub_frame");
        assert_eq!(request_type("https://a.de/s.css?v=1", "*/*", false), "stylesheet");
        assert_eq!(request_type("https://a.de/p", "image/avif,image/webp,*/*", false), "image");
        assert_eq!(request_type("https://a.de/x.JPG#a", "*/*", false), "image");
        assert_eq!(request_type("https://a.de/app.js?x=y.png", "*/*", false), "script");
        assert_eq!(request_type("https://a.de/f.woff2", "*/*", false), "font");
        assert_eq!(request_type("https://a.de/v.mp4", "*/*", false), "media");
        assert_eq!(request_type("https://a.de/api", "*/*", false), "other");
    }

    #[test]
    fn lists_are_downloaded_weekly_and_a_failing_server_rests() {
        let now = 1_765_800_000_000i64;
        assert!(due(None, now), "never downloaded");
        let fresh = Meta { fetched: now - 3_600_000, tried: now - 3_600_000, ..Meta::default() };
        assert!(!due(Some(&fresh), now));
        let old = Meta { fetched: now - REFRESH_MS - 1, tried: now - REFRESH_MS - 1, ..Meta::default() };
        assert!(due(Some(&old), now));
        let failing = Meta { fetched: now - REFRESH_MS - 1, tried: now - 60_000, ..Meta::default() };
        assert!(!due(Some(&failing), now), "tried a minute ago");
        let never_worked = Meta { fetched: 0, tried: now - RETRY_MS - 1, ..Meta::default() };
        assert!(due(Some(&never_worked), now));
        // A clock set back: due again rather than never.
        let future = Meta { fetched: now + REFRESH_MS * 3, tried: now + REFRESH_MS * 3, ..Meta::default() };
        assert!(due(Some(&future), now));
    }

    #[test]
    fn the_cache_keeps_lists_and_refuses_what_isnt_one() {
        let dir = std::env::temp_dir().join(format!("n0te-blocker-{}-{}", std::process::id(), line!()));
        let _ = std::fs::remove_dir_all(&dir);
        let cache = cache_in(&dir);
        let now = 1_765_800_000_000i64;
        assert_eq!(cache.due(now).len(), LISTS.len());
        assert!(cache.store("easylist", Some(ADS), "\"abc\"\r\nX-Evil: 1", "Mon, 15 Dec 2026 10:00:00 GMT", now).unwrap());
        assert_eq!(cache.text("easylist").as_deref(), Some(ADS));
        let m = cache.meta("easylist").unwrap();
        assert_eq!((m.fetched, m.tried), (now, now));
        assert_eq!(m.etag, "\"abc\"X-Evil: 1", "no line breaks");
        assert!(!cache.due(now).iter().any(|l| l.id == "easylist"));
        // An error page instead of a list: kept out, but tried.
        assert!(!cache.store("easyprivacy", Some("<!doctype html><title>502</title>"), "", "", now).unwrap());
        assert!(cache.text("easyprivacy").is_none());
        assert!(!cache.due(now).iter().any(|l| l.id == "easyprivacy"), "rests");
        // Unchanged (304): the old text stays, it counts as fresh.
        let later = now + REFRESH_MS + 1;
        assert!(cache.due(later).iter().any(|l| l.id == "easylist"));
        assert!(cache.store("easylist", None, "\"abc\"", "", later).unwrap());
        assert_eq!(cache.text("easylist").as_deref(), Some(ADS));
        assert_eq!(cache.meta("easylist").unwrap().fetched, later);
        cache.failed("easylist-cookie", later).unwrap();
        assert!(!cache.due(later).iter().any(|l| l.id == "easylist-cookie"));
        // The blocker from the cache: the list's rules and the built-in ones.
        let b = Blocker::from_cache(&cache);
        assert_eq!(b.lists, vec!["EasyList"]);
        assert!(b.blocks(&prefs(), "https://ads.example/x.js", "https://news.test/", "script"));
        assert!(b.blocks(&prefs(), "https://doubleclick.net/x", "https://news.test/", "script"));
        // Too big, or no list at all.
        assert!(!looks_like_list(&"||a^\n".repeat(MAX_LIST_BYTES / 4)));
        assert!(!looks_like_list("hello world, nothing here"));
        assert!(looks_like_list(ADS));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn webkit_gets_content_blocking_rules_without_the_page_itself() {
        let json = content_rules(Kind::Ads, &[ADS.to_string()]).unwrap();
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        let rules = v.as_array().unwrap();
        assert!(rules.iter().any(|r| r["action"]["type"] == "block" && r["trigger"]["url-filter"].as_str().is_some_and(|f| f.contains("ads"))), "{json}");
        assert!(rules.iter().any(|r| r["action"]["type"] == "ignore-previous-rules"), "the exception");
        assert!(rules.iter().any(|r| r["trigger"]["url-filter"].as_str().is_some_and(|f| f.contains("doubleclick"))), "built in");
        // Exceptions come last (WebKit reads them in order).
        let last_block = rules.iter().rposition(|r| r["action"]["type"] == "block").unwrap();
        let first_ignore = rules.iter().position(|r| r["action"]["type"] == "ignore-previous-rules").unwrap();
        assert!(first_ignore > last_block);
        assert!(!json.contains("css-display-none"), "network only: CSS goes in by itself");
        assert_eq!(rules_id(&json), rules_id(&json));
        assert_ne!(rules_id(&json), rules_id("[]"));
        assert!(rules_id(&json).starts_with("n0te-") && rules_id(&json).len() == 21);
    }
}
