//! The browser's own things, the same on every device (Android's WebPane, the desktop apps' web
//! pane; Einstellungen › Browser): the search engines and the start page, bookmarks, the
//! history (pages with their titles and when), the zoom of each host, the tabs to bring back,
//! the desktop version's user agent. Each list is kept as one line of text (the desktop's
//! settings file, Android's settings) in the formats here: entries apart by U+001E, their
//! fields by U+001F (neither is ever in an address or a title kept here).
//!
//! Local to each device: nothing here goes over sync.

use crate::webshare::{self, is_web};

/// Between entries of a list kept as text.
const ENTRY: char = '\u{1e}';
/// Between the fields of an entry.
const FIELD: char = '\u{1f}';

// --- search engines and the start page ---------------------------------------------------------

/// The search engines the address bar searches with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Engine {
    #[default]
    Google,
    DuckDuckGo,
    Ecosia,
    Bing,
    Startpage,
}

impl Engine {
    /// Every engine, in the settings' order.
    pub const ALL: [Engine; 5] = [Engine::Google, Engine::DuckDuckGo, Engine::Ecosia, Engine::Bing, Engine::Startpage];

    /// How the settings keep it.
    pub fn key(self) -> &'static str {
        match self {
            Engine::Google => "google",
            Engine::DuckDuckGo => "duckduckgo",
            Engine::Ecosia => "ecosia",
            Engine::Bing => "bing",
            Engine::Startpage => "startpage",
        }
    }

    /// The engine kept as `key` (Google for anything else).
    pub fn from_key(key: &str) -> Engine {
        Engine::ALL.into_iter().find(|e| e.key() == key.trim()).unwrap_or_default()
    }

    /// Its name, as the settings and the address bar show it.
    pub fn name(self) -> &'static str {
        match self {
            Engine::Google => "Google",
            Engine::DuckDuckGo => "DuckDuckGo",
            Engine::Ecosia => "Ecosia",
            Engine::Bing => "Bing",
            Engine::Startpage => "Startpage",
        }
    }

    /// Its own page (where a new tab starts unless another start page is set).
    pub fn home(self) -> &'static str {
        match self {
            Engine::Google => "https://www.google.com/",
            Engine::DuckDuckGo => "https://duckduckgo.com/",
            Engine::Ecosia => "https://www.ecosia.org/",
            Engine::Bing => "https://www.bing.com/",
            Engine::Startpage => "https://www.startpage.com/",
        }
    }

    /// The start of a search's address; the words follow.
    fn query(self) -> &'static str {
        match self {
            Engine::Google => "https://www.google.com/search?q=",
            Engine::DuckDuckGo => "https://duckduckgo.com/?q=",
            Engine::Ecosia => "https://www.ecosia.org/search?q=",
            Engine::Bing => "https://www.bing.com/search?q=",
            Engine::Startpage => "https://www.startpage.com/sp/search?query=",
        }
    }

    /// A search for `words`.
    pub fn search(self, words: &str) -> String {
        format!("{}{}", self.query(), webshare::query_text(words.trim()))
    }

    /// Whether `url` is this engine's own page or one of its result pages.
    fn owns(self, url: &str) -> bool {
        let home = self.home();
        if url == home || url.starts_with(self.query()) || url.starts_with(&format!("{home}search")) {
            return true;
        }
        match self {
            Engine::DuckDuckGo => url.starts_with("https://duckduckgo.com/?") || url.starts_with("https://html.duckduckgo.com/"),
            Engine::Startpage => url.starts_with("https://www.startpage.com/sp/") || url.starts_with("https://www.startpage.com/do/"),
            _ => false,
        }
    }
}

/// A search engine's own page or a page of its results (not kept among the pages seen).
pub fn is_search_page(url: &str) -> bool {
    let u = url.trim();
    Engine::ALL.iter().any(|e| e.owns(u))
}

/// Where a new tab and the browser from "+" start: the start page set (`home`, a web address)
/// or else the search engine's page.
pub fn start(engine: Engine, home: &str) -> String {
    let h = home.trim();
    if is_web(h) && !h.contains(char::is_whitespace) { h.to_string() } else { engine.home().to_string() }
}

/// A start page as typed into the settings ("wikipedia.org" → "https://wikipedia.org"); None
/// when it isn't an address.
pub fn home_page(typed: &str) -> Option<String> {
    webshare::page_of(typed)
}

/// Whether `url` is where tabs start (the search engine's own page or the start page set): the
/// address bar opens empty there.
pub fn is_start(url: &str, engine: Engine, home: &str) -> bool {
    let u = url.trim();
    u == start(engine, home) || Engine::ALL.iter().any(|e| u == e.home())
}

// --- the history -------------------------------------------------------------------------------

/// A page seen: its address, its title, when (unix ms).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Visit {
    pub url: String,
    pub title: String,
    pub at: u64,
}

/// How many pages the history keeps (the oldest go).
pub const HISTORY_MAX: usize = 300;
/// The longest title kept (characters).
pub const TITLE_MAX: usize = 200;

/// An address as kept: a web page without spaces or control characters (None otherwise).
pub(crate) fn keepable(url: &str) -> Option<&str> {
    let u = url.trim();
    (is_web(u) && !u.chars().any(|c| c.is_whitespace() || c.is_control())).then_some(u)
}

/// A title as kept: one line, no control characters, at most [`TITLE_MAX`] characters; nothing
/// when it is only the address.
pub(crate) fn clean_title(title: &str, url: &str) -> String {
    let t: String = title.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    if t == url.trim() {
        return String::new();
    }
    t.chars().take(TITLE_MAX).collect()
}

/// Page `url` titled `title` was seen at `at` (unix ms): first in the history, once (an empty
/// title keeps the one it had). Only web pages; the search engines' pages aren't kept.
pub fn visited(history: &mut Vec<Visit>, url: &str, title: &str, at: u64) {
    let Some(u) = keepable(url) else { return };
    if is_search_page(u) {
        return;
    }
    let mut title = clean_title(title, u);
    if let Some(i) = history.iter().position(|v| v.url == u) {
        let old = history.remove(i);
        if title.is_empty() {
            title = old.title;
        }
    }
    history.insert(0, Visit { url: u.to_string(), title, at });
    history.truncate(HISTORY_MAX);
}

/// Page `url` has the title `title` now (it came after the address): the history's entry for
/// it takes it.
pub fn retitle(history: &mut [Visit], url: &str, title: &str) -> bool {
    let u = url.trim();
    let t = clean_title(title, u);
    match history.iter_mut().find(|v| v.url == u) {
        Some(v) if !t.is_empty() && v.title != t => {
            v.title = t;
            true
        }
        _ => false,
    }
}

/// Takes page `url` out of the history.
pub fn forget(history: &mut Vec<Visit>, url: &str) {
    history.retain(|v| v.url != url.trim());
}

/// The history as one line of text (see the module's docs).
pub fn history_text(history: &[Visit]) -> String {
    history
        .iter()
        .filter_map(|v| keepable(&v.url).map(|u| format!("{}{FIELD}{u}{FIELD}{}", v.at, clean_title(&v.title, u))))
        .collect::<Vec<_>>()
        .join(&ENTRY.to_string())
}

/// The history kept as [`history_text`] (what isn't a web page is left out).
pub fn history_parse(text: &str) -> Vec<Visit> {
    let mut out: Vec<Visit> = Vec::new();
    for e in text.split(ENTRY) {
        let mut f = e.splitn(3, FIELD);
        let (Some(at), Some(url)) = (f.next(), f.next()) else { continue };
        let Some(u) = keepable(url) else { continue };
        if out.iter().any(|v| v.url == u) {
            continue;
        }
        out.push(Visit { url: u.to_string(), title: clean_title(f.next().unwrap_or(""), u), at: at.trim().parse().unwrap_or(0) });
        if out.len() == HISTORY_MAX {
            break;
        }
    }
    out
}

/// The history from the addresses 0.49.2 kept ("web_recent": newest first, without titles or
/// times).
pub fn history_from_recent(recent: &[String]) -> Vec<Visit> {
    let mut out = Vec::new();
    for u in recent.iter().rev() {
        visited(&mut out, u, "", 0);
    }
    out
}

/// The pages in the history that fit `query` (in the title or the address, any case), newest
/// first, at most `max`; for no query the newest.
pub fn history_find(history: &[Visit], query: &str, max: usize) -> Vec<Visit> {
    let q = query.trim().to_lowercase();
    history.iter().filter(|v| q.is_empty() || v.title.to_lowercase().contains(&q) || bare(&v.url).contains(&q)).take(max).cloned().collect()
}

// --- bookmarks ---------------------------------------------------------------------------------

/// A page kept with ★: its address and title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bookmark {
    pub url: String,
    pub title: String,
}

/// How many bookmarks are kept at most.
pub const BOOKMARKS_MAX: usize = 500;

/// Whether two addresses are the same page for ★ (a "/" at the end aside).
pub(crate) fn same_page(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim(), b.trim());
    a == b || a.strip_suffix('/') == Some(b) || b.strip_suffix('/') == Some(a)
}

/// Whether page `url` is a bookmark.
pub fn is_bookmark(bookmarks: &[Bookmark], url: &str) -> bool {
    bookmarks.iter().any(|b| same_page(&b.url, url))
}

/// ★: page `url` (titled `title`) becomes a bookmark (first), or no longer is one. Whether it is
/// one now (never for what isn't a web page).
pub fn toggle_bookmark(bookmarks: &mut Vec<Bookmark>, url: &str, title: &str) -> bool {
    if is_bookmark(bookmarks, url) {
        remove_bookmark(bookmarks, url);
        return false;
    }
    let Some(u) = keepable(url) else { return false };
    bookmarks.insert(0, Bookmark { url: u.to_string(), title: clean_title(title, u) });
    bookmarks.truncate(BOOKMARKS_MAX);
    true
}

pub fn remove_bookmark(bookmarks: &mut Vec<Bookmark>, url: &str) {
    bookmarks.retain(|b| !same_page(&b.url, url));
}

/// The bookmarks as one line of text.
pub fn bookmarks_text(bookmarks: &[Bookmark]) -> String {
    bookmarks.iter().filter_map(|b| keepable(&b.url).map(|u| format!("{u}{FIELD}{}", clean_title(&b.title, u)))).collect::<Vec<_>>().join(&ENTRY.to_string())
}

/// The bookmarks kept as [`bookmarks_text`].
pub fn bookmarks_parse(text: &str) -> Vec<Bookmark> {
    let mut out: Vec<Bookmark> = Vec::new();
    for e in text.split(ENTRY) {
        let (url, title) = e.split_once(FIELD).unwrap_or((e, ""));
        let Some(u) = keepable(url) else { continue };
        if !is_bookmark(&out, u) && out.len() < BOOKMARKS_MAX {
            out.push(Bookmark { url: u.to_string(), title: clean_title(title, u) });
        }
    }
    out
}

// --- the address bar's suggestions -------------------------------------------------------------

/// A page the address bar suggests: a bookmark or a page from the history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    pub url: String,
    pub title: String,
    pub bookmark: bool,
}

/// An address as typed ones are compared to it: lower case, without "https://" and "www.".
pub(crate) fn bare(url: &str) -> String {
    let l = url.trim().to_lowercase();
    let rest = l.split_once("://").map_or(l.as_str(), |(_, r)| r);
    rest.strip_prefix("www.").unwrap_or(rest).to_string()
}

/// How well a page fits what is typed (`t`, as [`bare`]): 0 its address starts with it, 1 a
/// word of its title does, 2 the address or the title holds it; None not at all.
fn fit(url: &str, title: &str, t: &str) -> Option<u8> {
    let b = bare(url);
    let title = title.to_lowercase();
    if b.starts_with(t) {
        Some(0)
    } else if title.split(|c: char| !c.is_alphanumeric()).any(|w| !w.is_empty() && w.starts_with(t)) {
        Some(1)
    } else if b.contains(t) || title.contains(t) {
        Some(2)
    } else {
        None
    }
}

/// What the address bar suggests for what is typed, at most `max`: the bookmarks that fit
/// first, then the pages seen, each best fit first (the address starts with it, a word of the
/// title does, either holds it) and else in their order (bookmarks newest first, the history
/// newest first). For nothing typed: the bookmarks, then the pages seen lately.
pub fn suggestions(bookmarks: &[Bookmark], history: &[Visit], typed: &str, max: usize) -> Vec<Suggestion> {
    let t = bare(typed);
    let mut out: Vec<Suggestion> = Vec::new();
    let take = |out: &mut Vec<Suggestion>, cands: Vec<(u8, Suggestion)>| {
        let mut cands = cands;
        cands.sort_by_key(|(r, _)| *r);
        for (_, s) in cands {
            if out.len() < max && !out.iter().any(|o| same_page(&o.url, &s.url)) {
                out.push(s);
            }
        }
    };
    let rank = |url: &str, title: &str| if t.is_empty() { Some(0) } else { fit(url, title, &t) };
    let marks = bookmarks.iter().filter_map(|b| rank(&b.url, &b.title).map(|r| (r, Suggestion { url: b.url.clone(), title: b.title.clone(), bookmark: true }))).collect();
    take(&mut out, marks);
    let seen = history.iter().filter_map(|v| rank(&v.url, &v.title).map(|r| (r, Suggestion { url: v.url.clone(), title: v.title.clone(), bookmark: false }))).collect();
    take(&mut out, seen);
    out
}

// --- zoom per host -----------------------------------------------------------------------------

/// The page zoom steps (%), as browsers have them.
pub const ZOOMS: [u32; 13] = [50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300];
/// How many hosts keep a zoom of their own.
pub const ZOOM_HOSTS_MAX: usize = 200;

/// A page's host as zoom keeps it: lower case, without "www." and the port ("" for what isn't a
/// web page).
pub fn host_of(url: &str) -> String {
    if !is_web(url) {
        return String::new();
    }
    let rest = url.trim().split_once("://").map_or("", |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
    let host = if host.starts_with('[') { host.split_inclusive(']').next().unwrap_or(host) } else { host.split(':').next().unwrap_or(host) };
    let host = host.to_lowercase();
    host.strip_prefix("www.").map(str::to_string).unwrap_or(host)
}

/// The next zoom step from `now` (%) up or down (the last one stays).
pub fn zoom_step(now: u32, up: bool) -> u32 {
    if up {
        ZOOMS.iter().copied().find(|z| *z > now).unwrap_or(ZOOMS[ZOOMS.len() - 1])
    } else {
        ZOOMS.iter().rev().copied().find(|z| *z < now).unwrap_or(ZOOMS[0])
    }
}

/// The zoom (%) page `url` shows at: its host's, else 100.
pub fn zoom_of(zooms: &[(String, u32)], url: &str) -> u32 {
    let h = host_of(url);
    zooms.iter().find(|(host, _)| !h.is_empty() && *host == h).map_or(100, |(_, z)| *z)
}

/// Page `url`'s host shows at `zoom` % from now on (100: as all others; kept within
/// [`ZOOMS`]). Newest first, at most [`ZOOM_HOSTS_MAX`] hosts.
pub fn set_zoom(zooms: &mut Vec<(String, u32)>, url: &str, zoom: u32) {
    let h = host_of(url);
    if h.is_empty() || h.contains(char::is_whitespace) {
        return;
    }
    zooms.retain(|(host, _)| *host != h);
    let z = zoom.clamp(ZOOMS[0], ZOOMS[ZOOMS.len() - 1]);
    if z != 100 {
        zooms.insert(0, (h, z));
        zooms.truncate(ZOOM_HOSTS_MAX);
    }
}

/// The hosts' zooms as one line ("host:150 host:90").
pub fn zooms_text(zooms: &[(String, u32)]) -> String {
    zooms.iter().filter(|(h, _)| !h.is_empty() && !h.contains(char::is_whitespace)).map(|(h, z)| format!("{h}={z}")).collect::<Vec<_>>().join(" ")
}

/// The zooms kept as [`zooms_text`].
pub fn zooms_parse(text: &str) -> Vec<(String, u32)> {
    let mut out: Vec<(String, u32)> = Vec::new();
    for e in text.split_whitespace() {
        let Some((h, z)) = e.rsplit_once('=') else { continue };
        let Ok(z) = z.parse::<u32>() else { continue };
        if !h.is_empty() && !out.iter().any(|(o, _)| o == h) && out.len() < ZOOM_HOSTS_MAX {
            out.push((h.to_lowercase(), z.clamp(ZOOMS[0], ZOOMS[ZOOMS.len() - 1])));
        }
    }
    out
}

// --- tabs to bring back ------------------------------------------------------------------------

/// How many tabs a pane has at most (the panes' own limit; 8 until 0.50: general tabs and a
/// notebook's own tabs share it now, and the tab overview keeps twelve easy to find).
pub const TABS_MAX: usize = 12;

/// The open tabs (their addresses in the strip's order, the one shown at place `at`) as one
/// line: "at url url …".
pub fn tabs_text(urls: &[String], at: usize) -> String {
    let kept: Vec<&str> = urls.iter().filter_map(|u| keepable(u)).take(TABS_MAX).collect();
    if kept.is_empty() {
        return String::new();
    }
    format!("{} {}", at.min(kept.len() - 1), kept.join(" "))
}

/// The tabs kept as [`tabs_text`]: their addresses (web pages only, at most [`TABS_MAX`]) and
/// the place of the one shown.
pub fn tabs_parse(text: &str) -> (Vec<String>, usize) {
    let mut words = text.split_whitespace();
    let at = words.next().and_then(|w| w.parse::<usize>().ok()).unwrap_or(0);
    let urls: Vec<String> = words.filter_map(keepable).take(TABS_MAX).map(str::to_string).collect();
    let at = if urls.is_empty() { 0 } else { at.min(urls.len() - 1) };
    (urls, at)
}

// --- the desktop version -----------------------------------------------------------------------

/// The user agent of a desktop browser for a page that should come as on a computer, made from
/// the mobile one the web view has (Android): Chrome on Linux of the same main version.
pub fn desktop_agent(mobile: &str) -> String {
    let major = mobile
        .split_whitespace()
        .find_map(|w| w.strip_prefix("Chrome/"))
        .and_then(|v| v.split('.').next())
        .filter(|m| !m.is_empty() && m.bytes().all(|b| b.is_ascii_digit()))
        .unwrap_or("131");
    format!("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{major}.0.0.0 Safari/537.36")
}

/// Safari on a Mac: the desktop version on the iPad.
pub const MAC_SAFARI: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.6 Safari/605.1.15";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_engine_searches_and_has_its_own_page() {
        assert_eq!(Engine::Google.search("rust lernen"), "https://www.google.com/search?q=rust+lernen");
        assert_eq!(Engine::DuckDuckGo.search(" ä "), "https://duckduckgo.com/?q=%C3%A4");
        assert_eq!(Engine::Ecosia.search("a&b"), "https://www.ecosia.org/search?q=a%26b");
        assert_eq!(Engine::Bing.search("x"), "https://www.bing.com/search?q=x");
        assert_eq!(Engine::Startpage.search("x y"), "https://www.startpage.com/sp/search?query=x+y");
        for e in Engine::ALL {
            assert_eq!(Engine::from_key(e.key()), e);
            assert!(is_web(e.home()) && is_web(&e.search("q")));
            assert!(is_search_page(e.home()) && is_search_page(&e.search("was auch immer")), "{e:?}");
        }
        assert_eq!(Engine::from_key("altavista"), Engine::Google);
        assert!(is_search_page("https://duckduckgo.com/?t=h_&q=x&ia=web"));
        assert!(!is_search_page("https://de.wikipedia.org/wiki/Suche") && !is_search_page("https://www.google.com/maps"));
        // The address bar with an engine of choice: addresses as they are, the rest searched.
        assert_eq!(webshare::address_in(Engine::Ecosia, "rust lernen").as_deref(), Some("https://www.ecosia.org/search?q=rust+lernen"));
        assert_eq!(webshare::address_in(Engine::Bing, "wikipedia.org").as_deref(), Some("https://wikipedia.org"));
        assert_eq!(webshare::address_in(Engine::DuckDuckGo, "javascript:alert(1)").as_deref(), Some("https://duckduckgo.com/?q=javascript%3Aalert%281%29"));
        assert_eq!(webshare::address_in(Engine::Bing, "  "), None);
    }

    #[test]
    fn the_start_page_is_the_search_page_or_ones_own() {
        assert_eq!(start(Engine::Google, ""), "https://www.google.com/");
        assert_eq!(start(Engine::DuckDuckGo, "  "), "https://duckduckgo.com/");
        assert_eq!(start(Engine::Bing, "https://moodle.uni.de/"), "https://moodle.uni.de/");
        assert_eq!(start(Engine::Bing, "javascript:x"), "https://www.bing.com/");
        assert_eq!(home_page("moodle.uni.de/my").as_deref(), Some("https://moodle.uni.de/my"));
        assert_eq!(home_page("localhost:8080").as_deref(), Some("http://localhost:8080"));
        assert_eq!(home_page("meine seite"), None);
        assert_eq!(home_page("file:///etc"), None);
        assert!(is_start("https://www.google.com/", Engine::Bing, "") && is_start("https://moodle.uni.de/", Engine::Bing, "https://moodle.uni.de/"));
        assert!(!is_start("https://www.google.com/search?q=x", Engine::Google, ""));
    }

    #[test]
    fn the_history_keeps_pages_with_titles_newest_first_once() {
        let mut h = Vec::new();
        visited(&mut h, "https://de.wikipedia.org/wiki/Rust", "Rust – Wikipedia", 10);
        visited(&mut h, "https://www.google.com/search?q=x", "x - Google", 20);
        visited(&mut h, "javascript:alert(1)", "no", 30);
        visited(&mut h, "https://a b.de", "no", 30);
        visited(&mut h, "https://moodle.uni.de/", "", 40);
        assert_eq!(h.iter().map(|v| v.url.as_str()).collect::<Vec<_>>(), ["https://moodle.uni.de/", "https://de.wikipedia.org/wiki/Rust"]);
        // The title comes after the address.
        assert!(retitle(&mut h, "https://moodle.uni.de/", "Moodle\n  Uni"));
        assert!(!retitle(&mut h, "https://moodle.uni.de/", "Moodle Uni"), "unchanged");
        assert_eq!(h[0].title, "Moodle Uni");
        // Seen again: first, once, the title kept when none comes.
        visited(&mut h, "https://de.wikipedia.org/wiki/Rust", "", 50);
        assert_eq!((h[0].url.as_str(), h[0].title.as_str(), h[0].at, h.len()), ("https://de.wikipedia.org/wiki/Rust", "Rust – Wikipedia", 50, 2));
        // A title that is only the address isn't one.
        visited(&mut h, "https://x.de/", "https://x.de/", 60);
        assert_eq!(h[0].title, "");
        // As text and back (titles with the separators can't break it).
        visited(&mut h, "https://y.de/", "a\u{1e}b\u{1f}c", 70);
        let back = history_parse(&history_text(&h));
        assert_eq!(back, h);
        assert_eq!(back[0].title, "a b c");
        assert!(history_parse("").is_empty());
        assert_eq!(history_parse("5\u{1f}file:///x\u{1f}t\u{1e}zz\u{1f}https://ok.de\u{1f}T"), [Visit { url: "https://ok.de".into(), title: "T".into(), at: 0 }]);
        // Searchable by title and address.
        assert_eq!(history_find(&h, "WIKI", 9).len(), 1);
        assert_eq!(history_find(&h, "moodle uni", 9)[0].url, "https://moodle.uni.de/");
        assert_eq!(history_find(&h, "", 2).len(), 2);
        forget(&mut h, "https://y.de/");
        assert!(history_find(&h, "y.de", 9).is_empty());
        // At most HISTORY_MAX, the oldest go.
        for i in 0..400 {
            visited(&mut h, &format!("https://x{i}.de/"), "", 100 + i);
        }
        assert_eq!(h.len(), HISTORY_MAX);
        assert_eq!(h[0].url, "https://x399.de/");
        // 0.49.2's list of addresses becomes the history, in its order.
        let old = history_from_recent(&["https://a.de/".into(), "javascript:x".into(), "https://b.de/".into()]);
        assert_eq!(old.iter().map(|v| v.url.as_str()).collect::<Vec<_>>(), ["https://a.de/", "https://b.de/"]);
    }

    #[test]
    fn bookmarks_come_and_go_with_the_star_and_survive_as_text() {
        let mut b = Vec::new();
        assert!(toggle_bookmark(&mut b, "https://de.wikipedia.org/wiki/Rust", "Rust – Wikipedia"));
        assert!(toggle_bookmark(&mut b, "https://moodle.uni.de/", "Moodle"));
        assert!(!toggle_bookmark(&mut b, "file:///etc/passwd", "no"));
        assert_eq!(b[0].url, "https://moodle.uni.de/", "newest first");
        assert!(is_bookmark(&b, "https://moodle.uni.de") && is_bookmark(&b, " https://moodle.uni.de/ "));
        assert_eq!(bookmarks_parse(&bookmarks_text(&b)), b);
        // ★ again: no longer one.
        assert!(!toggle_bookmark(&mut b, "https://moodle.uni.de", "Moodle"));
        assert!(!is_bookmark(&b, "https://moodle.uni.de/"));
        remove_bookmark(&mut b, "https://de.wikipedia.org/wiki/Rust");
        assert!(b.is_empty());
        assert_eq!(bookmarks_parse("https://a.de\u{1e}javascript:x\u{1f}t\u{1e}https://a.de/\u{1f}dup").len(), 1);
    }

    #[test]
    fn suggestions_put_bookmarks_first_and_fit_titles_too() {
        let marks = vec![Bookmark { url: "https://moodle.uni.de/".into(), title: "Moodle Uni".into() }, Bookmark { url: "https://www.youtube.com/".into(), title: "YouTube".into() }];
        let mut h = Vec::new();
        visited(&mut h, "https://www.youtube.com/", "YouTube", 1);
        visited(&mut h, "https://de.wikipedia.org/wiki/Rust", "Rust (Programmiersprache) – Wikipedia", 2);
        visited(&mut h, "https://docs.rs/iced", "iced - Rust", 3);
        let urls = |s: Vec<Suggestion>| s.into_iter().map(|s| (s.url, s.bookmark)).collect::<Vec<_>>();
        // Nothing typed: the bookmarks, then the pages seen lately (once each).
        assert_eq!(
            urls(suggestions(&marks, &h, "", 9)),
            [("https://moodle.uni.de/".into(), true), ("https://www.youtube.com/".into(), true), ("https://docs.rs/iced".into(), false), ("https://de.wikipedia.org/wiki/Rust".into(), false)]
        );
        assert_eq!(suggestions(&marks, &h, "", 1).len(), 1);
        // The address starting with it before a title's word, before holding it.
        assert_eq!(urls(suggestions(&marks, &h, "rust", 9)), [("https://docs.rs/iced".into(), false), ("https://de.wikipedia.org/wiki/Rust".into(), false)]);
        assert_eq!(urls(suggestions(&marks, &h, "docs", 9)), [("https://docs.rs/iced".into(), false)]);
        assert_eq!(urls(suggestions(&marks, &h, "uni", 9)), [("https://moodle.uni.de/".into(), true)]);
        assert_eq!(urls(suggestions(&marks, &h, "https://www.you", 9)), [("https://www.youtube.com/".into(), true)]);
        assert!(suggestions(&marks, &h, "zzz", 9).is_empty());
    }

    #[test]
    fn zoom_is_kept_per_host() {
        assert_eq!(host_of("https://www.Example.org:8443/a?b"), "example.org");
        assert_eq!(host_of("http://user@127.0.0.1:8080/"), "127.0.0.1");
        assert_eq!(host_of("file:///x"), "");
        assert_eq!((zoom_step(100, true), zoom_step(100, false), zoom_step(300, true), zoom_step(50, false), zoom_step(101, false)), (110, 90, 300, 50, 100));
        let mut z = Vec::new();
        set_zoom(&mut z, "https://de.wikipedia.org/wiki/A", 125);
        set_zoom(&mut z, "https://www.example.org/", 80);
        assert_eq!(zoom_of(&z, "https://de.wikipedia.org/wiki/B"), 125);
        assert_eq!(zoom_of(&z, "https://example.org/x"), 80);
        assert_eq!(zoom_of(&z, "https://en.wikipedia.org/"), 100);
        assert_eq!(zooms_parse(&zooms_text(&z)), z);
        // 100 % is everyone's: not kept. Out of range: the nearest end.
        set_zoom(&mut z, "https://example.org/", 100);
        assert_eq!(z.len(), 1);
        set_zoom(&mut z, "https://big.de/", 900);
        assert_eq!(zoom_of(&z, "https://big.de/"), 300);
        set_zoom(&mut z, "javascript:x", 150);
        assert_eq!(z.len(), 2);
        assert_eq!(zooms_parse("a.de=150 junk b.de=x c.de=10"), [("a.de".to_string(), 150), ("c.de".to_string(), 50)]);
    }

    #[test]
    fn tabs_to_bring_back_survive_as_text() {
        let tabs = vec!["https://a.de/".to_string(), "javascript:x".to_string(), "https://b.de/x?y=1".to_string()];
        let t = tabs_text(&tabs, 1);
        assert_eq!(tabs_parse(&t), (vec!["https://a.de/".to_string(), "https://b.de/x?y=1".to_string()], 1));
        assert_eq!(tabs_parse(""), (vec![], 0));
        assert_eq!(tabs_parse("9 https://a.de/").1, 0);
        assert_eq!(tabs_text(&[], 0), "");
        let many: Vec<String> = (0..20).map(|i| format!("https://x{i}.de/")).collect();
        assert_eq!(tabs_parse(&tabs_text(&many, 3)).0.len(), TABS_MAX);
    }

    #[test]
    fn the_desktop_version_asks_as_chrome_on_a_computer() {
        let tablet = "Mozilla/5.0 (Linux; Android 14; SM-X710 Build/UP1A.231005.007; wv) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/131.0.6778.135 Safari/537.36";
        let d = desktop_agent(tablet);
        assert_eq!(d, "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36");
        assert!(!d.contains("Android") && !d.contains("Mobile") && !d.contains("wv"));
        assert!(desktop_agent("something else").contains("Chrome/131.0.0.0"));
        assert!(MAC_SAFARI.contains("Macintosh"));
    }
}
