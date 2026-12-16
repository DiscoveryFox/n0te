//! The browser's blocker on the desktop (core `blocker`; Einstellungen › Browser: "Werbung und
//! Tracker blockieren", "Cookie-Banner ausblenden"): one for all pages of the app (the pane's
//! tabs, live web pages), read by the engines whenever a page starts ([`active`]).
//!
//! The app sets the switches ([`set_prefs`]); the rules are built in the background once a page
//! opens ([`wanted`]): the built-in ones at once, the lists kept on this computer next, then the
//! lists due a download are fetched from their authors (never in tests: no folder, no download)
//! and the rules built anew. Each change reaches every engine ([`super::platform_block`]):
//!
//! - Windows (WebView2): every request of a page is asked about (`WebResourceRequested`),
//!   blocked ones get an empty answer and are counted ([`super::State::blocked`]);
//! - Linux (WebKitGTK) and the iPad (WKWebView): the lists become WebKit's content-blocking rules
//!   ([`Active::rules`], compiled once by WebKit and kept), no count;
//! - everywhere: what can't be blocked is hidden with CSS made for the page's address, and a
//!   cookie banner's scroll lock is undone (core `blocker::cosmetic_script`).

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use n0te_core::blocker::{self, Blocker, Cache, Cosmetic, Kind, Prefs};

/// WebKit's content-blocking rules for one switch (Linux, the iPad): a name that changes with
/// them, the rules as JSON (handed to WebKit once: [`WebKitRules::take_json`]).
#[derive(Debug)]
pub struct WebKitRules {
    pub kind: Kind,
    pub id: String,
    json: Mutex<String>,
}

impl WebKitRules {
    /// The rules as JSON, for WebKit to compile; they aren't kept after (WebKit keeps them
    /// compiled, by [`WebKitRules::id`]).
    pub fn take_json(&self) -> String {
        std::mem::take(&mut *self.json.lock().unwrap_or_else(|p| p.into_inner()))
    }
}

/// The blocker as the engines use it.
#[derive(Debug)]
pub struct Active {
    pub blocker: Arc<Blocker>,
    pub prefs: Prefs,
    /// Counts up with every change (an engine applies it again when it differs).
    pub version: u64,
    /// WebKit's rules of both switches (Linux, the iPad; empty until made, and elsewhere).
    pub rules: Vec<Arc<WebKitRules>>,
    /// Where WebKit keeps the rules it compiled.
    pub store: PathBuf,
}

impl Active {
    /// Whether page `page`'s request for `url` (of `kind`, core `blocker::request_type`) is
    /// blocked.
    pub fn blocks(&self, url: &str, page: &str, kind: &str) -> bool {
        self.blocker.blocks(&self.prefs, url, page, kind)
    }

    /// What hides things on `page` (None: nothing).
    pub fn cosmetic(&self, page: &str) -> Option<Cosmetic> {
        self.blocker.cosmetic(&self.prefs, page)
    }

    /// The script that hides what is hidden on `page` ("" for nothing).
    pub fn cosmetic_script(&self, page: &str) -> String {
        self.cosmetic(page).map(|c| blocker::cosmetic_script(&c)).unwrap_or_default()
    }

    /// WebKit's compiled rules worth keeping in its store: those of now, and the built-in ones
    /// (the next start uses them until the lists are read). None while only the built-in rules
    /// are there (the lists' rules of last time may still come back).
    pub fn rules_to_keep(&self) -> Option<Vec<String>> {
        if self.blocker.lists.is_empty() {
            return None;
        }
        static BUILTIN: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
        let builtin = BUILTIN.get_or_init(|| webkit_rules(&[], &[]).iter().map(|r| r.id.clone()).collect());
        Some(self.rules.iter().map(|r| r.id.clone()).chain(builtin.iter().cloned()).collect())
    }

    /// WebKit's rules that apply on `page` (none where the blocker is off).
    pub fn rules_for(&self, page: &str) -> Vec<Arc<WebKitRules>> {
        if !self.prefs.on_for(page) {
            return Vec::new();
        }
        self.rules.iter().filter(|r| match r.kind {
            Kind::Ads => self.prefs.ads,
            Kind::Cookies => self.prefs.cookies,
        }).cloned().collect()
    }
}

/// What the background work has made so far and what it is asked for.
#[derive(Default)]
struct Work {
    prefs: Prefs,
    /// Where the lists are kept (None: nowhere, nothing is downloaded: tests).
    dir: Option<PathBuf>,
    blocker: Option<Arc<Blocker>>,
    rules: Vec<Arc<WebKitRules>>,
    /// The lists kept here are read (or there are none to read).
    read: bool,
    /// Downloads were looked at in this run of the app.
    fetched: bool,
    running: bool,
    /// Rules put in by tests (never replaced by the background work).
    fixed: bool,
}

static WORK: Mutex<Option<Work>> = Mutex::new(None);
static ACTIVE: RwLock<Option<Arc<Active>>> = RwLock::new(None);
static VERSION: AtomicU64 = AtomicU64::new(1);

fn work() -> std::sync::MutexGuard<'static, Option<Work>> {
    WORK.lock().unwrap_or_else(|p| p.into_inner())
}

/// The blocker now (None: never set up, nothing is blocked).
pub fn active() -> Option<Arc<Active>> {
    ACTIVE.read().unwrap_or_else(|p| p.into_inner()).clone()
}

/// Where WebKit keeps compiled rules (a folder of its own beside the pages' data; tests: a
/// temporary one).
fn store_dir(dir: Option<&PathBuf>) -> PathBuf {
    match dir {
        Some(d) => d.join("webkit-rules"),
        None => std::env::temp_dir().join(format!("n0te-webkit-rules-{}", std::process::id())),
    }
}

/// Puts what `w` has made in front of the engines.
fn publish(w: &Work) {
    let blocker = w.blocker.clone().unwrap_or_else(|| Arc::new(Blocker::builtin()));
    let a = Active { blocker, prefs: w.prefs.clone(), version: VERSION.fetch_add(1, Ordering::Relaxed), rules: w.rules.clone(), store: store_dir(w.dir.as_ref()) };
    *ACTIVE.write().unwrap_or_else(|p| p.into_inner()) = Some(Arc::new(a));
    super::platform_block();
}

/// The switches (Einstellungen › Browser, the sites with the blocker off) and where the lists
/// are kept (None: nowhere and never downloaded, as in tests). Nothing is built or downloaded
/// here: that waits for a page ([`wanted`]).
pub fn set_prefs(prefs: Prefs, dir: Option<PathBuf>) {
    let mut g = work();
    let w = g.get_or_insert_with(Work::default);
    if w.prefs == prefs && w.dir == dir && ACTIVE.read().unwrap_or_else(|p| p.into_inner()).is_some() {
        return;
    }
    let dir_changed = w.dir != dir;
    w.prefs = prefs;
    if dir_changed && !w.fixed {
        w.dir = dir;
        w.read = false;
        w.fetched = false;
    }
    publish(w);
    let started = w.blocker.is_some();
    drop(g);
    // Switched on while pages are open: the lists too.
    if started {
        wanted();
    }
}

/// A page opens: the rules are made if they aren't yet (the built-in ones at once, the rest in
/// the background), and lists due are downloaded while the blocker is on.
pub fn wanted() {
    let mut g = work();
    let w = g.get_or_insert_with(Work::default);
    if w.blocker.is_none() {
        w.blocker = Some(Arc::new(Blocker::builtin()));
        if cfg!(any(target_os = "linux", target_os = "ios")) {
            w.rules = webkit_rules(&[], &[]);
        }
        publish(w);
    }
    let on = w.prefs.ads || w.prefs.cookies;
    let Some(dir) = w.dir.clone() else { return };
    if w.running || w.fixed || !on || (w.read && w.fetched) {
        return;
    }
    w.running = true;
    let read = w.read;
    drop(g);
    let spawned = std::thread::Builder::new().name("n0te-blocker".into()).spawn(move || background(dir, read));
    if spawned.is_err()
        && let Some(w) = work().as_mut()
    {
        w.running = false;
    }
}

/// The background work: the kept lists read, the due ones downloaded, the rules made anew.
fn background(dir: PathBuf, read: bool) {
    let cache = blocker::cache_in(&dir);
    if !read {
        let (b, rules) = build(&cache);
        if let Some(w) = work().as_mut().filter(|w| !w.fixed) {
            w.blocker = Some(b);
            w.rules = rules;
            w.read = true;
            publish(w);
        }
    }
    let now = now_ms();
    let due = cache.due(now);
    let mut got = false;
    for list in due {
        // Switched off meanwhile: no more downloads.
        if !work().as_ref().is_some_and(|w| w.prefs.ads || w.prefs.cookies) {
            break;
        }
        got |= fetch(&cache, &list, now);
    }
    if got {
        let (b, rules) = build(&cache);
        if let Some(w) = work().as_mut().filter(|w| !w.fixed) {
            w.blocker = Some(b);
            w.rules = rules;
            publish(w);
        }
    }
    if let Some(w) = work().as_mut() {
        w.fetched = true;
        w.running = false;
    }
}

/// The rules of the lists kept in `cache`.
fn build(cache: &Cache) -> (Arc<Blocker>, Vec<Arc<WebKitRules>>) {
    let b = Arc::new(Blocker::from_cache(cache));
    let rules = if cfg!(any(target_os = "linux", target_os = "ios")) { webkit_rules(&cache.texts(Kind::Ads), &cache.texts(Kind::Cookies)) } else { Vec::new() };
    (b, rules)
}

/// WebKit's rules for both switches (with the built-in ones).
fn webkit_rules(ads: &[String], cookies: &[String]) -> Vec<Arc<WebKitRules>> {
    [(Kind::Ads, ads), (Kind::Cookies, cookies)]
        .into_iter()
        .filter_map(|(kind, texts)| blocker::content_rules(kind, texts).map(|json| Arc::new(WebKitRules { kind, id: blocker::rules_id(&json), json: Mutex::new(json) })))
        .collect()
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Downloads `list` from its authors' server into `cache` (asking whether it changed since the
/// last time); true when there is new text.
#[cfg(any(target_os = "linux", windows, target_os = "ios"))]
fn fetch(cache: &Cache, list: &blocker::List, now: i64) -> bool {
    use std::io::Read;
    let _ = rustls::crypto::ring::default_provider().install_default();
    let run = || -> Result<bool, String> {
        let c = reqwest::blocking::Client::builder()
            .user_agent(concat!("n0te/", env!("CARGO_PKG_VERSION")))
            .timeout(std::time::Duration::from_secs(90))
            .build()
            .map_err(|e| e.to_string())?;
        let mut req = c.get(list.url);
        if let Some(m) = cache.meta(list.id).filter(|_| cache.text(list.id).is_some()) {
            if !m.etag.is_empty() {
                req = req.header("If-None-Match", m.etag);
            }
            if !m.modified.is_empty() {
                req = req.header("If-Modified-Since", m.modified);
            }
        }
        let resp = req.send().map_err(|e| e.to_string())?;
        let header = |k: &str| resp.headers().get(k).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        let (etag, modified) = (header("etag"), header("last-modified"));
        if resp.status() == reqwest::StatusCode::NOT_MODIFIED {
            return cache.store(list.id, None, &etag, &modified, now).map(|_| false).map_err(|e| e.to_string());
        }
        if !resp.status().is_success() {
            return Err(resp.status().to_string());
        }
        let mut body = Vec::new();
        resp.take(blocker::MAX_LIST_BYTES as u64 + 1).read_to_end(&mut body).map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&body);
        cache.store(list.id, Some(&text), &etag, &modified, now).map_err(|e| e.to_string())
    };
    match run() {
        Ok(new) => new,
        Err(_) => {
            let _ = cache.failed(list.id, now);
            false
        }
    }
}

#[cfg(not(any(target_os = "linux", windows, target_os = "ios")))]
fn fetch(cache: &Cache, list: &blocker::List, now: i64) -> bool {
    let _ = cache.failed(list.id, now);
    false
}

/// Tests: the blocker works with these rules (list texts) from now on, whatever the settings'
/// lists; WebKit's rules made from them too.
#[doc(hidden)]
pub fn use_rules(ads: &[String], cookies: &[String], prefs: Prefs) {
    let mut g = work();
    let w = g.get_or_insert_with(Work::default);
    w.fixed = true;
    w.prefs = prefs;
    w.blocker = Some(Arc::new(Blocker::from_texts(ads, cookies)));
    w.rules = if cfg!(any(target_os = "linux", target_os = "ios")) { webkit_rules(ads, cookies) } else { Vec::new() };
    publish(w);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webkit_rules_only_where_the_blocker_is_on_and_its_switch_too() {
        let a = Active {
            blocker: Arc::new(Blocker::builtin()),
            prefs: Prefs { ads: true, cookies: false, off: vec!["quiet.de".into()] },
            version: 1,
            rules: webkit_rules(&[], &["##.x\n||cmp.example^\n".to_string()]),
            store: PathBuf::new(),
        };
        assert_eq!(a.rules.len(), 2);
        let here = a.rules_for("https://news.de/");
        assert_eq!(here.len(), 1);
        assert_eq!(here[0].kind, Kind::Ads);
        assert!(a.rules_for("https://www.quiet.de/x").is_empty());
        assert!(a.cosmetic_script("https://quiet.de/").is_empty());
        assert!(a.blocks("https://doubleclick.net/x.js", "https://news.de/", "script"));
        assert!(!a.blocks("https://doubleclick.net/x.js", "https://quiet.de/", "script"));
    }
}
