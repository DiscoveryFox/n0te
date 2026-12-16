//! pkg2 T for the Android app: Schnellzugriff (core `quick`), the notebooks' own tabs and tabs
//! closed lately (core `webtabs`), the browser's lists between own devices (core `websync`),
//! downloads and "Aus n0te" uploads (core `webfiles`). The app keeps each list as the text these
//! functions take and give back (its settings), as the desktop keeps them in its settings file.

use n0te_core::{browser, quick, webfiles, websync, webtabs};

// --- Schnellzugriff ---------------------------------------------------------------------------

/// A tile: what it shows, its scope ("*", "f:<folder>", "n:<notebook>") and its key.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiQuick {
    pub key: String,
    pub url: String,
    pub title: String,
    pub scope: String,
    pub label: String,
    /// The letter on the tile and its colour (0xRRGGBB).
    pub letter: String,
    pub colour: u32,
}

fn ffi_quick(q: &quick::Quick) -> FfiQuick {
    let (letter, colour) = quick::tile_look(q);
    FfiQuick { key: q.key(), url: q.url.clone(), title: q.title.clone(), scope: q.scope.key(), label: q.label.clone(), letter, colour }
}

/// The tiles that show beside `notebook` filed in `folder` (most specific first).
#[uniffi::export]
pub fn quick_shown(text: String, notebook: String, folder: String) -> Vec<FfiQuick> {
    quick::shown(&quick::quick_parse(&text), &notebook, &folder).into_iter().map(ffi_quick).collect()
}

/// Every tile (for a list of them all).
#[uniffi::export]
pub fn quick_all(text: String) -> Vec<FfiQuick> {
    quick::quick_parse(&text).iter().map(ffi_quick).collect()
}

/// Page `url` pinned in `scope` (or renamed there); the tiles as text (unchanged when it can't).
#[uniffi::export]
pub fn quick_pin(text: String, url: String, title: String, scope: String, label: String, now: i64) -> String {
    let mut q = quick::quick_parse(&text);
    quick::pin(&mut q, &url, &title, quick::Scope::from_key(&scope), &label, now.max(0) as u64);
    quick::quick_text(&q)
}

#[uniffi::export]
pub fn quick_unpin(text: String, key: String) -> String {
    let mut q = quick::quick_parse(&text);
    quick::unpin(&mut q, &key);
    quick::quick_text(&q)
}

/// Tile `key` renamed / moved to another scope; the tiles as text (unchanged when it can't).
#[uniffi::export]
pub fn quick_edit(text: String, key: String, title: String, scope: String, label: String, now: i64) -> String {
    let mut q = quick::quick_parse(&text);
    quick::edit(&mut q, &key, &title, quick::Scope::from_key(&scope), &label, now.max(0) as u64);
    quick::quick_text(&q)
}

/// The key a tile of page `url` in `scope` has.
#[uniffi::export]
pub fn quick_key(url: String, scope: String) -> String {
    quick::quick_key(&url, &quick::Scope::from_key(&scope))
}

#[uniffi::export]
pub fn quick_is_pinned(text: String, url: String, notebook: String, folder: String) -> bool {
    quick::is_pinned(&quick::quick_parse(&text), &url, &notebook, &folder)
}

// --- the notebooks' own tabs, tabs closed lately -----------------------------------------------

/// A notebook's tabs: their addresses and the one shown (-1: a general tab was).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiNbTabs {
    pub urls: Vec<String>,
    pub shown: i32,
}

#[uniffi::export]
pub fn nb_tabs_of(text: String, notebook: String) -> Option<FfiNbTabs> {
    webtabs::tabs_of(&webtabs::nb_tabs_parse(&text), &notebook).map(|t| FfiNbTabs { urls: t.urls.clone(), shown: t.shown.map_or(-1, |i| i as i32) })
}

/// The notebooks' tabs with `notebook`'s now `urls` (shown: -1 none); unchanged text when they are.
#[uniffi::export]
pub fn nb_tabs_set(text: String, notebook: String, urls: Vec<String>, shown: i32, now: i64) -> String {
    let mut all = webtabs::nb_tabs_parse(&text);
    if webtabs::set_tabs(&mut all, &notebook, &urls, usize::try_from(shown).ok(), now.max(0) as u64) { webtabs::nb_tabs_text(&all) } else { text }
}

/// A tab closed lately.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiClosedTab {
    pub url: String,
    pub title: String,
    pub notebook: String,
}

/// The list with tab `url` closed (first; never a private one), at most ten.
#[uniffi::export]
pub fn closed_tab_push(list: Vec<FfiClosedTab>, url: String, title: String, notebook: String, private: bool) -> Vec<FfiClosedTab> {
    let mut l: Vec<webtabs::Closed> = list.into_iter().map(|c| webtabs::Closed { url: c.url, title: c.title, notebook: c.notebook }).collect();
    webtabs::closed(&mut l, &url, &title, &notebook, private);
    l.into_iter().map(|c| FfiClosedTab { url: c.url, title: c.title, notebook: c.notebook }).collect()
}

// --- between own devices ----------------------------------------------------------------------

/// The browser's lists as the app keeps them (its settings' text).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiBrowserLists {
    pub bookmarks: String,
    pub history: String,
    pub quick: String,
    pub tabs: String,
    pub ledger: String,
}

fn local(l: &FfiBrowserLists) -> websync::Local {
    websync::Local {
        bookmarks: browser::bookmarks_parse(&l.bookmarks),
        history: browser::history_parse(&l.history),
        quick: quick::quick_parse(&l.quick),
        tabs: webtabs::nb_tabs_parse(&l.tabs),
        ledger: websync::Ledger::parse(&l.ledger),
    }
}

/// What goes to n0te-sync (`browser_put`): the lists with times and tombstones, only what the
/// switches share.
#[uniffi::export]
pub fn browser_snapshot(lists: FfiBrowserLists, marks: bool, history: bool, now: i64) -> String {
    String::from_utf8(local(&lists).snapshot(websync::Kinds { marks, history }, now.max(0) as u64).json()).unwrap_or_default()
}

/// The lists with `data` (from n0te-sync) merged in, for what the switches share; null when
/// nothing changed (or `data` isn't a snapshot).
#[uniffi::export]
pub fn browser_take(lists: FfiBrowserLists, data: String, marks: bool, history: bool, now: i64) -> Option<FfiBrowserLists> {
    let theirs = websync::Snapshot::parse(data.as_bytes())?;
    let mut l = local(&lists);
    if !l.take(&theirs, websync::Kinds { marks, history }, now.max(0) as u64) {
        return None;
    }
    Some(FfiBrowserLists {
        bookmarks: browser::bookmarks_text(&l.bookmarks),
        history: browser::history_text(&l.history),
        quick: quick::quick_text(&l.quick),
        tabs: webtabs::nb_tabs_text(&l.tabs),
        ledger: l.ledger.text(),
    })
}

/// The ledger after ★ on page `url` (`on`) or off.
#[uniffi::export]
pub fn ledger_starred(ledger: String, url: String, on: bool, now: i64) -> String {
    let mut l = websync::Ledger::parse(&ledger);
    l.starred(&url, on, now.max(0) as u64);
    l.text()
}

/// The ledger after page `url` was taken out of the history.
#[uniffi::export]
pub fn ledger_forgot(ledger: String, url: String, now: i64) -> String {
    let mut l = websync::Ledger::parse(&ledger);
    l.forgot(&url, now.max(0) as u64);
    l.text()
}

/// The ledger after "Verlauf löschen".
#[uniffi::export]
pub fn ledger_cleared(ledger: String, now: i64) -> String {
    let mut l = websync::Ledger::parse(&ledger);
    l.cleared_history(now.max(0) as u64);
    l.text()
}

/// The ledger after tile `key` was unpinned (`gone`) or pinned again.
#[uniffi::export]
pub fn ledger_tile(ledger: String, key: String, gone: bool, now: i64) -> String {
    let mut l = websync::Ledger::parse(&ledger);
    if gone {
        l.unpinned(&key, now.max(0) as u64);
    } else {
        l.pinned(&key);
    }
    l.text()
}

// --- downloads, uploads -------------------------------------------------------------------------

/// A safe file name for a download (the server's, the address's; an extension from its type).
#[uniffi::export]
pub fn web_download_name(url: String, disposition: String, mime: String) -> String {
    webfiles::download_name(&url, &disposition, &mime)
}

/// Whether opening the file could run a program (then only "Im Ordner zeigen").
#[uniffi::export]
pub fn web_risky(name: String) -> bool {
    webfiles::risky(&name)
}

/// "830 KB", "4,2 MB".
#[uniffi::export]
pub fn web_size_text(bytes: i64) -> String {
    webfiles::size_text(bytes.max(0) as u64)
}

/// A finished download in the list.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiDownload {
    pub name: String,
    pub path: String,
    pub url: String,
    pub bytes: i64,
    pub at: i64,
}

#[uniffi::export]
pub fn web_downloads(text: String) -> Vec<FfiDownload> {
    webfiles::downloads_parse(&text).into_iter().map(|d| FfiDownload { name: d.name, path: d.path, url: d.url, bytes: d.bytes.min(i64::MAX as u64) as i64, at: d.at.min(i64::MAX as u64) as i64 }).collect()
}

/// The list with `d` first (once per file), at most fifty.
#[uniffi::export]
pub fn web_downloaded(text: String, d: FfiDownload) -> String {
    let mut l = webfiles::downloads_parse(&text);
    webfiles::downloaded(&mut l, webfiles::Download { name: d.name, path: d.path, url: d.url, bytes: d.bytes.max(0) as u64, at: d.at.max(0) as u64 });
    webfiles::downloads_text(&l)
}

/// The list without the file at `path`.
#[uniffi::export]
pub fn web_download_forget(text: String, path: String) -> String {
    let mut l = webfiles::downloads_parse(&text);
    l.retain(|d| d.path != path);
    webfiles::downloads_text(&l)
}

/// What "Aus n0te" offers a file field that accepts `accept` (its pages as a PDF, a page as PNG).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiUploadOffer {
    pub pdf: bool,
    pub png: bool,
}

#[uniffi::export]
pub fn web_upload_offer(accept: Vec<String>) -> FfiUploadOffer {
    let o = webfiles::offer(&accept.join(","));
    FfiUploadOffer { pdf: o.pdf, png: o.png }
}

/// "<Notizbuch>.pdf" / ".png", safe for any file system.
#[uniffi::export]
pub fn web_upload_name(title: String, ext: String) -> String {
    webfiles::upload_name(&title, &ext)
}

/// The largest file "Aus n0te" hands to a page (bytes).
#[uniffi::export]
pub fn web_upload_max() -> i64 {
    webfiles::UPLOAD_MAX as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_keeps_text_and_asks_core() {
        let q = quick_pin(String::new(), "https://mathe.de/".into(), "Mathe".into(), "f:Schule".into(), "Schule".into(), 5);
        assert_eq!(quick_shown(q.clone(), "nb".into(), "Schule/5a".into()).len(), 1);
        assert!(quick_shown(q.clone(), "nb".into(), "Deutsch".into()).is_empty());
        let key = quick_key("https://mathe.de/".into(), "f:Schule".into());
        assert!(quick_unpin(q, key).is_empty());
        let t = nb_tabs_set(String::new(), "nb".into(), vec!["https://a.de/".into()], 0, 5);
        assert_eq!(nb_tabs_of(t, "nb".into()), Some(FfiNbTabs { urls: vec!["https://a.de/".into()], shown: 0 }));
        let lists = FfiBrowserLists { bookmarks: String::new(), history: String::new(), quick: String::new(), tabs: String::new(), ledger: String::new() };
        let mut other = lists.clone();
        other.bookmarks = browser::bookmarks_text(&[browser::Bookmark { url: "https://a.de/".into(), title: "A".into() }]);
        let snap = browser_snapshot(other, true, true, 9);
        let got = browser_take(lists.clone(), snap.clone(), true, true, 10).unwrap();
        assert!(got.bookmarks.contains("https://a.de/"));
        assert!(browser_take(got, snap, true, true, 11).is_none(), "nothing new");
        assert_eq!(web_upload_offer(vec!["image/*".into()]), FfiUploadOffer { pdf: false, png: true });
        assert_eq!(closed_tab_push(vec![], "https://a.de/".into(), "".into(), "".into(), true), vec![]);
        assert_eq!(web_downloads(web_downloaded(String::new(), FfiDownload { name: "a.pdf".into(), path: "content://x/1".into(), url: String::new(), bytes: 3, at: 4 })).len(), 1);
    }
}
