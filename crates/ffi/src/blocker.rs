//! The browser's blocker for the Android app (core `blocker`; Einstellungen › Browser: "Werbung
//! und Tracker blockieren", "Cookie-Banner ausblenden"), pkg2 K. One blocker for the app: its
//! switches and folder ([`blocker_setup`]), its rules built from the lists kept there
//! ([`blocker_build`], on a background thread), the lists due a download ([`blocker_due`]: the
//! app downloads them straight from their authors and hands them over with [`blocker_store`]).
//! `shouldInterceptRequest` asks [`blocker_blocks`] (fast, any thread); a page that starts gets
//! [`blocker_cosmetic_script`]. Nothing here downloads anything.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

use n0te_core::blocker::{self, Blocker, Prefs};

struct State {
    prefs: Prefs,
    dir: Option<PathBuf>,
}

static STATE: Mutex<State> = Mutex::new(State { prefs: Prefs { ads: false, cookies: false, off: Vec::new() }, dir: None });
static PREFS: RwLock<Option<Prefs>> = RwLock::new(None);
static RULES: RwLock<Option<Arc<Blocker>>> = RwLock::new(None);

fn rules() -> Arc<Blocker> {
    if let Some(b) = RULES.read().unwrap_or_else(|p| p.into_inner()).clone() {
        return b;
    }
    let b = Arc::new(Blocker::builtin());
    *RULES.write().unwrap_or_else(|p| p.into_inner()) = Some(b.clone());
    b
}

fn prefs() -> Option<Prefs> {
    PREFS.read().unwrap_or_else(|p| p.into_inner()).clone()
}

/// The switches and where the lists are kept (`dir`: the app's folder for them; "" for
/// nowhere). `off`: the hosts with the blocker off, as kept ([`blocker_set_off`]).
#[uniffi::export]
pub fn blocker_setup(dir: String, ads: bool, cookies: bool, off: String) {
    let prefs = Prefs { ads, cookies, off: blocker::off_parse(&off) };
    let mut s = crate::lock(&STATE);
    s.prefs = prefs.clone();
    s.dir = (!dir.is_empty()).then(|| PathBuf::from(dir));
    *PREFS.write().unwrap_or_else(|p| p.into_inner()) = Some(prefs);
}

/// Builds the rules from the lists kept (the built-in ones when there are none). Slow (a
/// second or two with all lists): call it on a background thread. The names of the lists used.
#[uniffi::export]
pub fn blocker_build() -> Vec<String> {
    let dir = crate::lock(&STATE).dir.clone();
    let b = match dir {
        Some(d) => Blocker::from_cache(&blocker::cache_in(&d)),
        None => Blocker::builtin(),
    };
    let names = b.lists.iter().map(|n| n.to_string()).collect();
    *RULES.write().unwrap_or_else(|p| p.into_inner()) = Some(Arc::new(b));
    names
}

/// The names of the lists downloaded and kept (none: the built-in rules only), whether the rules
/// are built from them yet or not (they are once a web page opens).
#[uniffi::export]
pub fn blocker_lists() -> Vec<String> {
    let dir = crate::lock(&STATE).dir.clone();
    dir.map(|d| blocker::cache_in(&d).names().into_iter().map(String::from).collect()).unwrap_or_default()
}

/// A list to download: its key, where its authors publish it, what to ask the server (ETag /
/// Last-Modified of the copy kept; "" for none).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiBlockList {
    pub id: String,
    pub url: String,
    pub etag: String,
    pub modified: String,
}

/// The lists due a download at `now` (ms): never downloaded, or a week old (and not tried in the
/// last hours). None while the blocker is off or has no folder.
#[uniffi::export]
pub fn blocker_due(now: i64) -> Vec<FfiBlockList> {
    let s = crate::lock(&STATE);
    let Some(dir) = s.dir.clone().filter(|_| s.prefs.ads || s.prefs.cookies) else { return Vec::new() };
    drop(s);
    let cache = blocker::cache_in(&dir);
    cache
        .due(now)
        .into_iter()
        .map(|l| {
            let m = cache.meta(l.id).filter(|_| cache.text(l.id).is_some()).unwrap_or_default();
            FfiBlockList { id: l.id.into(), url: l.url.into(), etag: m.etag, modified: m.modified }
        })
        .collect()
}

/// A download of list `id` at `now`: its text (null: unchanged, HTTP 304) and what the server
/// said of its version. True when there is new text to build the rules from.
#[uniffi::export]
pub fn blocker_store(id: String, text: Option<String>, etag: String, modified: String, now: i64) -> bool {
    let Some(dir) = crate::lock(&STATE).dir.clone() else { return false };
    if !blocker::LISTS.iter().any(|l| l.id == id) {
        return false;
    }
    let cache = blocker::cache_in(&dir);
    let new = text.is_some();
    cache.store(&id, text.as_deref(), &etag, &modified, now).unwrap_or(false) && new
}

/// A download of list `id` failed at `now` (not tried again for some hours).
#[uniffi::export]
pub fn blocker_failed(id: String, now: i64) {
    if let Some(dir) = crate::lock(&STATE).dir.clone()
        && blocker::LISTS.iter().any(|l| l.id == id)
    {
        let _ = blocker::cache_in(&dir).failed(&id, now);
    }
}

/// Whether page `page`'s request for `url` is blocked (`accept`: its Accept header;
/// `main_frame`: the page itself, never blocked). Fast; from any thread.
#[uniffi::export]
pub fn blocker_blocks(url: String, page: String, accept: String, main_frame: bool) -> bool {
    let Some(prefs) = prefs() else { return false };
    if main_frame || !prefs.on_for(&page) {
        return false;
    }
    rules().blocks(&prefs, &url, &page, blocker::request_type(&url, &accept, false))
}

/// The script that hides what the blocker hides on `page` ("" for nothing): run it when the
/// page starts (again changes nothing).
#[uniffi::export]
pub fn blocker_cosmetic_script(page: String) -> String {
    let Some(prefs) = prefs() else { return String::new() };
    rules().cosmetic(&prefs, &page).map(|c| blocker::cosmetic_script(&c)).unwrap_or_default()
}

/// Whether the blocker is off on `url` (`off`: the hosts kept).
#[uniffi::export]
pub fn blocker_off_here(off: String, url: String) -> bool {
    blocker::off_here(&blocker::off_parse(&off), &url)
}

/// The hosts with the blocker off after turning it off (`off_now` true) or on for `url`'s host.
#[uniffi::export]
pub fn blocker_set_off(off: String, url: String, off_now: bool) -> String {
    let mut list = blocker::off_parse(&off);
    blocker::set_off(&mut list, &url, off_now);
    blocker::off_text(&list)
}

/// Where the lists come from (the settings' text).
#[uniffi::export]
pub fn blocker_sources() -> String {
    blocker::SOURCES.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_sets_it_up_builds_it_and_asks_it() {
        let dir = std::env::temp_dir().join(format!("n0te-ffi-blocker-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        blocker_setup(dir.to_string_lossy().into(), true, true, String::new());
        assert_eq!(blocker_due(1_000).len(), blocker::LISTS.len());
        assert!(blocker_build().is_empty(), "nothing kept yet: the built-in rules");
        assert!(blocker_lists().is_empty());
        assert!(blocker_blocks("https://doubleclick.net/x.js".into(), "https://news.de/".into(), "*/*".into(), false));
        assert!(!blocker_blocks("https://doubleclick.net/x.js".into(), "https://news.de/".into(), "*/*".into(), true), "the page itself");
        let list = "[Adblock Plus 2.0]\n||ads.example^\n##.promo\n";
        assert!(blocker_store("easylist".into(), Some(list.into()), "\"e1\"".into(), String::new(), 2_000));
        assert!(!blocker_store("nonsense".into(), Some(list.into()), String::new(), String::new(), 2_000));
        assert_eq!(blocker_lists(), vec!["EasyList".to_string()], "said before the rules are built");
        assert_eq!(blocker_build(), vec!["EasyList".to_string()]);
        assert!(blocker_blocks("https://ads.example/a.png".into(), "https://news.de/".into(), "image/*".into(), false));
        assert!(blocker_cosmetic_script("https://news.de/".into()).contains(".promo{display:none!important}"));
        assert!(blocker_due(3_000).iter().all(|l| l.id != "easylist"));
        // Off on one site.
        let off = blocker_set_off(String::new(), "https://www.news.de/x".into(), true);
        assert_eq!(off, "news.de");
        assert!(blocker_off_here(off.clone(), "https://news.de/".into()));
        blocker_setup(dir.to_string_lossy().into(), true, true, off.clone());
        assert!(!blocker_blocks("https://ads.example/a.png".into(), "https://news.de/".into(), "image/*".into(), false));
        assert!(blocker_cosmetic_script("https://news.de/".into()).is_empty());
        assert_eq!(blocker_set_off(off, "https://news.de/".into(), false), "");
        // Off everywhere: nothing due, nothing blocked.
        blocker_setup(dir.to_string_lossy().into(), false, false, String::new());
        assert!(blocker_due(10_i64.pow(13)).is_empty());
        assert!(!blocker_blocks("https://ads.example/a.png".into(), "https://x.de/".into(), "*/*".into(), false));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
