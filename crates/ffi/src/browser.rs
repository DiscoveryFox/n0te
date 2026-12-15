//! The browser's own things for the Android app (core `browser`): the search engines and the
//! start page, bookmarks, the history with titles, the zoom of each host, the tabs to bring back,
//! the desktop version's user agent. The app keeps each list as the text these functions take
//! and give back (its settings), as the desktop keeps them in its settings file.

use n0te_core::browser::{self, Engine};
use n0te_core::webshare;

/// A search engine: how the settings keep it and its name.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiWebEngine {
    pub key: String,
    pub name: String,
}

/// Every search engine, in the settings' order (Google first: the one used unless chosen).
#[uniffi::export]
pub fn browser_engines() -> Vec<FfiWebEngine> {
    Engine::ALL.iter().map(|e| FfiWebEngine { key: e.key().into(), name: e.name().into() }).collect()
}

/// The name of the engine kept as `key` ("Google" for anything unknown).
#[uniffi::export]
pub fn browser_engine_name(key: String) -> String {
    Engine::from_key(&key).name().into()
}

/// What the address bar opens for what was typed: an address, a host, else a search with the
/// engine `engine` (a key); null for nothing typed.
#[uniffi::export]
pub fn browser_address(engine: String, typed: String) -> Option<String> {
    webshare::address_in(Engine::from_key(&engine), &typed)
}

/// Where a new tab and "+ → Browser" start: `home` (a web address) or the engine's own page.
#[uniffi::export]
pub fn browser_start(engine: String, home: String) -> String {
    browser::start(Engine::from_key(&engine), &home)
}

/// Whether `url` is where tabs start (the address bar opens empty there).
#[uniffi::export]
pub fn browser_is_start(url: String, engine: String, home: String) -> bool {
    browser::is_start(&url, Engine::from_key(&engine), &home)
}

/// A start page as typed into the settings, as an address; null when it isn't one.
#[uniffi::export]
pub fn browser_home_page(typed: String) -> Option<String> {
    browser::home_page(&typed)
}

/// A page seen: address, title, when (unix ms).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiWebVisit {
    pub url: String,
    pub title: String,
    pub at: i64,
}

fn visit(v: browser::Visit) -> FfiWebVisit {
    FfiWebVisit { url: v.url, title: v.title, at: v.at.min(i64::MAX as u64) as i64 }
}

/// The history kept as `text`, newest first.
#[uniffi::export]
pub fn browser_history(text: String) -> Vec<FfiWebVisit> {
    browser::history_parse(&text).into_iter().map(visit).collect()
}

/// The history with page `url` (titled `title`, seen at `at` unix ms) first, once.
#[uniffi::export]
pub fn browser_visited(text: String, url: String, title: String, at: i64) -> String {
    let mut h = browser::history_parse(&text);
    browser::visited(&mut h, &url, &title, at.max(0) as u64);
    browser::history_text(&h)
}

/// The history with page `url`'s title now `title`.
#[uniffi::export]
pub fn browser_retitle(text: String, url: String, title: String) -> String {
    let mut h = browser::history_parse(&text);
    browser::retitle(&mut h, &url, &title);
    browser::history_text(&h)
}

/// The history without page `url`.
#[uniffi::export]
pub fn browser_forget(text: String, url: String) -> String {
    let mut h = browser::history_parse(&text);
    browser::forget(&mut h, &url);
    browser::history_text(&h)
}

/// The pages of the history that fit `query` (title or address), newest first, at most `max`.
#[uniffi::export]
pub fn browser_history_find(text: String, query: String, max: u32) -> Vec<FfiWebVisit> {
    browser::history_find(&browser::history_parse(&text), &query, max as usize).into_iter().map(visit).collect()
}

/// The history made from 0.49.2's recent addresses (newest first, no titles).
#[uniffi::export]
pub fn browser_history_from_recent(recent: Vec<String>) -> String {
    browser::history_text(&browser::history_from_recent(&recent))
}

/// A bookmark: address and title.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiWebBookmark {
    pub url: String,
    pub title: String,
}

/// The bookmarks kept as `text`, newest first.
#[uniffi::export]
pub fn browser_bookmarks(text: String) -> Vec<FfiWebBookmark> {
    browser::bookmarks_parse(&text).into_iter().map(|b| FfiWebBookmark { url: b.url, title: b.title }).collect()
}

/// ★: the bookmarks with page `url` added (first), or without it when it was one.
#[uniffi::export]
pub fn browser_toggle_bookmark(text: String, url: String, title: String) -> String {
    let mut b = browser::bookmarks_parse(&text);
    browser::toggle_bookmark(&mut b, &url, &title);
    browser::bookmarks_text(&b)
}

/// The bookmarks without page `url`.
#[uniffi::export]
pub fn browser_remove_bookmark(text: String, url: String) -> String {
    let mut b = browser::bookmarks_parse(&text);
    browser::remove_bookmark(&mut b, &url);
    browser::bookmarks_text(&b)
}

/// Whether page `url` is among the bookmarks kept as `text`.
#[uniffi::export]
pub fn browser_is_bookmark(text: String, url: String) -> bool {
    browser::is_bookmark(&browser::bookmarks_parse(&text), &url)
}

/// A page the address bar suggests.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiWebSuggestion {
    pub url: String,
    pub title: String,
    pub bookmark: bool,
}

/// What the address bar suggests for `typed` (bookmarks first, then the history), at most `max`.
#[uniffi::export]
pub fn browser_suggestions(bookmarks: String, history: String, typed: String, max: u32) -> Vec<FfiWebSuggestion> {
    browser::suggestions(&browser::bookmarks_parse(&bookmarks), &browser::history_parse(&history), &typed, max as usize)
        .into_iter()
        .map(|s| FfiWebSuggestion { url: s.url, title: s.title, bookmark: s.bookmark })
        .collect()
}

/// The zoom (%) page `url` shows at (its host's; 100 unless set).
#[uniffi::export]
pub fn browser_zoom_of(text: String, url: String) -> u32 {
    browser::zoom_of(&browser::zooms_parse(&text), &url)
}

/// The zooms with page `url`'s host at `zoom` %.
#[uniffi::export]
pub fn browser_set_zoom(text: String, url: String, zoom: u32) -> String {
    let mut z = browser::zooms_parse(&text);
    browser::set_zoom(&mut z, &url, zoom);
    browser::zooms_text(&z)
}

/// The next zoom step from `now` % up or down.
#[uniffi::export]
pub fn browser_zoom_step(now: u32, up: bool) -> u32 {
    browser::zoom_step(now, up)
}

/// Tabs to bring back: their addresses and the place of the one shown.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiWebTabs {
    pub urls: Vec<String>,
    pub at: u32,
}

/// The open tabs as text to keep.
#[uniffi::export]
pub fn browser_tabs_text(urls: Vec<String>, at: u32) -> String {
    browser::tabs_text(&urls, at as usize)
}

/// The tabs kept as `text`.
#[uniffi::export]
pub fn browser_tabs(text: String) -> FfiWebTabs {
    let (urls, at) = browser::tabs_parse(&text);
    FfiWebTabs { urls, at: at as u32 }
}

/// The user agent for a page's desktop version, made from the web view's own.
#[uniffi::export]
pub fn browser_desktop_agent(mobile: String) -> String {
    browser::desktop_agent(&mobile)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_keeps_text_and_asks_core() {
        let h = browser_visited(String::new(), "https://a.de/".into(), "A".into(), 5);
        let h = browser_visited(h, "https://b.de/".into(), "".into(), 6);
        let h = browser_retitle(h, "https://b.de/".into(), "B".into());
        assert_eq!(browser_history(h.clone()).iter().map(|v| (v.url.as_str(), v.title.as_str(), v.at)).collect::<Vec<_>>(), [("https://b.de/", "B", 6), ("https://a.de/", "A", 5)]);
        let b = browser_toggle_bookmark(String::new(), "https://a.de/".into(), "A".into());
        assert!(browser_is_bookmark(b.clone(), "https://a.de".into()));
        let s = browser_suggestions(b.clone(), h.clone(), String::new(), 5);
        assert_eq!(s.iter().map(|s| (s.url.as_str(), s.bookmark)).collect::<Vec<_>>(), [("https://a.de/", true), ("https://b.de/", false)]);
        assert!(browser_bookmarks(browser_remove_bookmark(b, "https://a.de/".into())).is_empty());
        assert!(browser_history(browser_forget(h, "https://a.de/".into())).iter().all(|v| v.url != "https://a.de/"));
        let z = browser_set_zoom(String::new(), "https://a.de/x".into(), 125);
        assert_eq!(browser_zoom_of(z, "https://a.de/y".into()), 125);
        assert_eq!(browser_address("ecosia".into(), "x y".into()).as_deref(), Some("https://www.ecosia.org/search?q=x+y"));
        assert_eq!(browser_start("bing".into(), String::new()), "https://www.bing.com/");
        assert_eq!(browser_tabs(browser_tabs_text(vec!["https://a.de/".into()], 0)).urls, ["https://a.de/"]);
        assert_eq!(browser_engines().len(), 5);
    }
}
