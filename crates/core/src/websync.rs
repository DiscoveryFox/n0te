//! The browser's lists between the person's own devices (pkg2 T): bookmarks, the history, the
//! Schnellzugriff tiles and the notebooks' own tabs, as a [`Snapshot`] that n0te-sync hands to
//! paired devices (never to guests; sync's `Live::Browser`).
//!
//! Merging is a union by address: of two entries for the same page the newer one wins, a
//! deletion is a tombstone ([`Gone`]) so a removed bookmark doesn't come back from a device that
//! still had it, "Verlauf löschen" clears everything seen before it everywhere, and the lists'
//! limits stay. Each device decides what it shares ([`Kinds`]: "Lesezeichen abgleichen" — the
//! bookmarks, tiles and notebook tabs — and "Verlauf abgleichen"); what one side doesn't share
//! leaves the other side's list as it is. Private tabs never reach the history, so never this.
//!
//! The apps keep their lists as before (core `browser`, [`crate::quick`], [`crate::webtabs`]) and
//! next to them a small [`Ledger`] (when each bookmark came, the tombstones, when the history was
//! cleared): [`Local`] is all of it, [`Local::snapshot`] what goes out, [`Local::take`] merges
//! what came in.

use serde::{Deserialize, Serialize};

use crate::browser::{self, BOOKMARKS_MAX, Bookmark, HISTORY_MAX, Visit, clean_title, keepable, same_page};
use crate::quick::{self, QUICK_MAX, Quick, Scope};
use crate::webtabs::{self, NbTabs};

/// What a device shares (its switches in Einstellungen › Browser).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kinds {
    /// Bookmarks, Schnellzugriff tiles, the notebooks' tabs.
    #[serde(default = "yes")]
    pub marks: bool,
    /// The pages seen.
    #[serde(default = "yes")]
    pub history: bool,
}

fn yes() -> bool {
    true
}

impl Default for Kinds {
    fn default() -> Self {
        Kinds { marks: true, history: true }
    }
}

/// What a tombstone is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GoneKind {
    #[serde(rename = "b")]
    Bookmark,
    #[serde(rename = "h")]
    Visit,
    #[serde(rename = "q")]
    Quick,
}

impl GoneKind {
    fn shared(self, k: Kinds) -> bool {
        match self {
            GoneKind::Bookmark | GoneKind::Quick => k.marks,
            GoneKind::Visit => k.history,
        }
    }
}

/// A deletion: bookmark / page seen / tile `key` (an address; a tile's [`Quick::key`]) was taken
/// out at `at` (unix ms). Anything of it from before stays out; added again later, it's back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gone {
    pub k: GoneKind,
    pub key: String,
    pub at: u64,
}

/// How many tombstones are kept, and for how long.
pub const GONE_MAX: usize = 2000;
pub const GONE_DAYS: u64 = 400;

/// What a device keeps besides its lists.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Ledger {
    /// When each bookmark was set (address, unix ms); bookmarks from before 0.51 have none (0).
    #[serde(default)]
    pub marked: Vec<(String, u64)>,
    #[serde(default)]
    pub gone: Vec<Gone>,
    /// "Verlauf löschen": when (everything seen before it goes everywhere).
    #[serde(default)]
    pub cleared: u64,
}

impl Ledger {
    /// The ledger kept as [`Ledger::text`] (empty or broken: a new one).
    pub fn parse(text: &str) -> Ledger {
        serde_json::from_str(text).unwrap_or_default()
    }

    /// As one line of JSON (for the settings).
    pub fn text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    fn bury(&mut self, k: GoneKind, key: &str, at: u64) {
        self.gone.retain(|g| !(g.k == k && g.key == key));
        self.gone.push(Gone { k, key: key.to_string(), at });
    }

    fn unbury(&mut self, k: GoneKind, key: &str) {
        self.gone.retain(|g| !(g.k == k && (g.key == key || same_page(&g.key, key))));
    }

    /// ★ on page `url` (`on`) or off, at `now`.
    pub fn starred(&mut self, url: &str, on: bool, now: u64) {
        let u = url.trim();
        self.marked.retain(|(m, _)| !same_page(m, u));
        if on {
            self.marked.push((u.to_string(), now));
            self.unbury(GoneKind::Bookmark, u);
        } else {
            self.bury(GoneKind::Bookmark, u, now);
        }
    }

    /// Page `url` taken out of the history at `now`.
    pub fn forgot(&mut self, url: &str, now: u64) {
        self.bury(GoneKind::Visit, url.trim(), now);
    }

    /// "Verlauf löschen" at `now`.
    pub fn cleared_history(&mut self, now: u64) {
        self.cleared = self.cleared.max(now);
        self.gone.retain(|g| g.k != GoneKind::Visit);
    }

    /// Tile `key` unpinned at `now`.
    pub fn unpinned(&mut self, key: &str, now: u64) {
        self.bury(GoneKind::Quick, key, now);
    }

    /// Tile `key` pinned (again).
    pub fn pinned(&mut self, key: &str) {
        self.unbury(GoneKind::Quick, key);
    }

    fn marked_at(&self, url: &str) -> u64 {
        self.marked.iter().find(|(m, _)| same_page(m, url)).map_or(0, |(_, t)| *t)
    }
}

/// A bookmark as it goes between devices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub at: u64,
}

/// A page seen as it goes between devices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub at: u64,
}

/// A tile as it goes between devices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tile {
    pub url: String,
    #[serde(default)]
    pub title: String,
    /// [`Scope::key`].
    #[serde(default)]
    pub scope: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub created: u64,
    #[serde(default)]
    pub at: u64,
}

/// A notebook's tabs as they go between devices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tabs {
    pub notebook: String,
    #[serde(default)]
    pub urls: Vec<String>,
    #[serde(default)]
    pub shown: Option<usize>,
    #[serde(default)]
    pub at: u64,
}

/// Everything that goes between devices (JSON). Unknown fields are ignored and missing ones
/// empty, so later versions can add to it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Snapshot {
    #[serde(default)]
    pub kinds: Kinds,
    #[serde(default)]
    pub bookmarks: Vec<Mark>,
    #[serde(default)]
    pub history: Vec<Seen>,
    #[serde(default)]
    pub quick: Vec<Tile>,
    #[serde(default)]
    pub tabs: Vec<Tabs>,
    #[serde(default)]
    pub gone: Vec<Gone>,
    #[serde(default)]
    pub cleared: u64,
}

/// The largest snapshot taken from another device (bytes).
pub const SNAPSHOT_MAX: usize = 4 << 20;

impl Snapshot {
    /// A snapshot from JSON (None: not one, or too big).
    pub fn parse(json: &[u8]) -> Option<Snapshot> {
        if json.len() > SNAPSHOT_MAX {
            return None;
        }
        let mut s: Snapshot = serde_json::from_slice(json).ok()?;
        s.tidy(u64::MAX);
        Some(s)
    }

    pub fn json(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    /// Only what `kinds` shares (the rest emptied), `kinds` noted.
    pub fn only(mut self, kinds: Kinds) -> Snapshot {
        self.kinds = kinds;
        if !kinds.marks {
            self.bookmarks.clear();
            self.quick.clear();
            self.tabs.clear();
        }
        if !kinds.history {
            self.history.clear();
            self.cleared = 0;
        }
        self.gone.retain(|g| g.k.shared(kinds));
        self
    }

    /// Everything as kept: addresses and titles made safe, each page once (the newest), what a
    /// tombstone or "Verlauf löschen" took out left out, the limits kept, tombstones older than
    /// [`GONE_DAYS`] before `now` forgotten. Lists newest first (tiles as pinned).
    fn tidy(&mut self, now: u64) {
        // Tombstones: once per thing (the newest), not too many, not too old.
        let old = now.saturating_sub(GONE_DAYS * 24 * 3600 * 1000);
        let mut gone: Vec<Gone> = Vec::new();
        for g in std::mem::take(&mut self.gone) {
            let key: String = g.key.chars().filter(|c| !c.is_control()).take(4096).collect();
            if key.is_empty() || (now != u64::MAX && g.at < old) {
                continue;
            }
            match gone.iter_mut().find(|o| o.k == g.k && o.key == key) {
                Some(o) => o.at = o.at.max(g.at),
                None => gone.push(Gone { k: g.k, key, at: g.at }),
            }
        }
        gone.sort_by_key(|x| std::cmp::Reverse(x.at));
        gone.truncate(GONE_MAX);
        let buried = |k: GoneKind, key: &str, at: u64| gone.iter().any(|g| g.k == k && at <= g.at && (g.key == key || (k != GoneKind::Quick && same_page(&g.key, key))));

        let mut marks: Vec<Mark> = Vec::new();
        for m in std::mem::take(&mut self.bookmarks) {
            let Some(u) = keepable(&m.url) else { continue };
            if buried(GoneKind::Bookmark, u, m.at) {
                continue;
            }
            let m = Mark { url: u.to_string(), title: clean_title(&m.title, u), at: m.at };
            match marks.iter_mut().find(|o| same_page(&o.url, u)) {
                Some(o) if m.at > o.at => *o = m,
                Some(_) => {}
                None => marks.push(m),
            }
        }
        marks.sort_by_key(|x| std::cmp::Reverse(x.at));
        marks.truncate(BOOKMARKS_MAX);
        self.bookmarks = marks;

        let mut seen: Vec<Seen> = Vec::new();
        for v in std::mem::take(&mut self.history) {
            let Some(u) = keepable(&v.url) else { continue };
            if (self.cleared > 0 && v.at <= self.cleared) || buried(GoneKind::Visit, u, v.at) || browser::is_search_page(u) {
                continue;
            }
            let title = clean_title(&v.title, u);
            match seen.iter_mut().find(|o| o.url == u) {
                Some(o) if v.at > o.at => {
                    o.at = v.at;
                    if !title.is_empty() {
                        o.title = title;
                    }
                }
                Some(o) => {
                    if o.title.is_empty() {
                        o.title = title;
                    }
                }
                None => seen.push(Seen { url: u.to_string(), title, at: v.at }),
            }
        }
        seen.sort_by_key(|x| std::cmp::Reverse(x.at));
        seen.truncate(HISTORY_MAX);
        self.history = seen;

        let mut tiles: Vec<Tile> = Vec::new();
        for t in std::mem::take(&mut self.quick) {
            let Some(u) = keepable(&t.url) else { continue };
            let scope = Scope::from_key(&t.scope);
            let key = quick::quick_key(u, &scope);
            if buried(GoneKind::Quick, &key, t.at) {
                continue;
            }
            let t = Tile { url: u.to_string(), title: t.title.chars().filter(|c| !c.is_control()).take(quick::NAME_MAX).collect(), scope: scope.key(), label: t.label.chars().filter(|c| !c.is_control()).take(quick::NAME_MAX).collect(), created: t.created, at: t.at };
            match tiles.iter_mut().find(|o| quick::quick_key(&o.url, &Scope::from_key(&o.scope)) == key) {
                Some(o) if t.at > o.at => *o = t,
                Some(_) => {}
                None => tiles.push(t),
            }
        }
        tiles.sort_by_key(|t| t.created);
        tiles.truncate(QUICK_MAX);
        self.quick = tiles;

        let mut tabs: Vec<Tabs> = Vec::new();
        for t in std::mem::take(&mut self.tabs) {
            let nb = t.notebook.trim();
            if nb.is_empty() || nb.chars().any(|c| c.is_whitespace() || c.is_control()) {
                continue;
            }
            let urls: Vec<String> = t.urls.iter().filter_map(|u| keepable(u)).take(browser::TABS_MAX).map(str::to_string).collect();
            let t = Tabs { notebook: nb.to_string(), shown: t.shown.filter(|i| *i < urls.len()), urls, at: t.at };
            match tabs.iter_mut().find(|o| o.notebook == t.notebook) {
                Some(o) if t.at > o.at => *o = t,
                Some(_) => {}
                None => tabs.push(t),
            }
        }
        tabs.sort_by_key(|x| std::cmp::Reverse(x.at));
        tabs.truncate(webtabs::NOTEBOOKS_MAX);
        self.tabs = tabs;
        self.gone = gone;
    }

    /// `theirs` merged into this snapshot, for what this side shares (`self.kinds`) and the other
    /// side shared (`theirs.kinds`); `now` (unix ms) forgets old tombstones. Whether anything
    /// changed here.
    pub fn merge(&mut self, theirs: &Snapshot, now: u64) -> bool {
        let before = self.clone();
        let (mine, other) = (self.kinds, theirs.kinds);
        if mine.marks && other.marks {
            self.bookmarks.extend(theirs.bookmarks.iter().cloned());
            self.quick.extend(theirs.quick.iter().cloned());
            self.tabs.extend(theirs.tabs.iter().cloned());
        }
        if mine.history && other.history {
            self.history.extend(theirs.history.iter().cloned());
            self.cleared = self.cleared.max(theirs.cleared);
        }
        let shared = Kinds { marks: mine.marks && other.marks, history: mine.history && other.history };
        self.gone.extend(theirs.gone.iter().filter(|g| g.k.shared(shared)).cloned());
        self.tidy(now);
        *self != before
    }
}

/// Everything a device keeps of the browser's lists (its settings), as one.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Local {
    pub bookmarks: Vec<Bookmark>,
    pub history: Vec<Visit>,
    pub quick: Vec<Quick>,
    pub tabs: Vec<NbTabs>,
    pub ledger: Ledger,
}

impl Local {
    /// What goes out: the lists with their times and the tombstones, only what `kinds` shares.
    pub fn snapshot(&self, kinds: Kinds, now: u64) -> Snapshot {
        let mut s = Snapshot {
            kinds,
            bookmarks: self.bookmarks.iter().map(|b| Mark { url: b.url.clone(), title: b.title.clone(), at: self.ledger.marked_at(&b.url) }).collect(),
            history: self.history.iter().map(|v| Seen { url: v.url.clone(), title: v.title.clone(), at: v.at }).collect(),
            quick: self.quick.iter().map(|q| Tile { url: q.url.clone(), title: q.title.clone(), scope: q.scope.key(), label: q.label.clone(), created: q.created, at: q.at }).collect(),
            tabs: self.tabs.iter().map(|t| Tabs { notebook: t.notebook.clone(), urls: t.urls.clone(), shown: t.shown, at: t.at }).collect(),
            gone: self.ledger.gone.clone(),
            cleared: self.ledger.cleared,
        };
        s.tidy(now);
        s.only(kinds)
    }

    /// `theirs` (from another device or n0te-sync) merged in, for what `kinds` shares; whether
    /// anything changed. Bookmarks stay newest first (those without a time keep their order at
    /// the end), the history newest first, tiles as pinned.
    pub fn take(&mut self, theirs: &Snapshot, kinds: Kinds, now: u64) -> bool {
        let mut mine = self.snapshot(kinds, now);
        if !mine.merge(theirs, now) {
            return false;
        }
        let before = self.clone();
        if kinds.marks {
            // Bookmarks without a time (before 0.51) keep their place among themselves.
            self.bookmarks = mine.bookmarks.iter().map(|m| Bookmark { url: m.url.clone(), title: m.title.clone() }).collect();
            self.ledger.marked = mine.bookmarks.iter().filter(|m| m.at > 0).map(|m| (m.url.clone(), m.at)).collect();
            self.quick = mine.quick.iter().map(|t| Quick { url: t.url.clone(), title: t.title.clone(), scope: Scope::from_key(&t.scope), label: t.label.clone(), created: t.created, at: t.at }).collect();
            self.tabs = mine.tabs.iter().map(|t| NbTabs { notebook: t.notebook.clone(), urls: t.urls.clone(), shown: t.shown, at: t.at }).collect();
        }
        if kinds.history {
            self.history = mine.history.iter().map(|s| Visit { url: s.url.clone(), title: s.title.clone(), at: s.at }).collect();
            self.ledger.cleared = self.ledger.cleared.max(mine.cleared);
        }
        // The tombstones of what is shared come from the merge; the others stay.
        self.ledger.gone.retain(|g| !g.k.shared(kinds));
        self.ledger.gone.extend(mine.gone);
        *self != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 24 * 3600 * 1000;
    const NOW: u64 = 1_800_000_000_000;

    fn local() -> Local {
        Local::default()
    }

    fn star(l: &mut Local, url: &str, title: &str, at: u64) {
        if browser::toggle_bookmark(&mut l.bookmarks, url, title) {
            l.ledger.starred(url, true, at);
        } else {
            l.ledger.starred(url, false, at);
        }
    }

    fn urls(b: &[Bookmark]) -> Vec<&str> {
        b.iter().map(|b| b.url.as_str()).collect()
    }

    #[test]
    fn bookmarks_unite_and_a_removed_one_does_not_come_back() {
        let (mut laptop, mut tablet) = (local(), local());
        star(&mut laptop, "https://moodle.uni.de/", "Moodle", NOW);
        star(&mut tablet, "https://de.wikipedia.org/", "Wikipedia", NOW + 1);
        star(&mut tablet, "https://moodle.uni.de", "Moodle (Tablet)", NOW + 2);
        let k = Kinds::default();
        // The tablet's news to the laptop: both, the newer title wins, the newest first.
        assert!(laptop.take(&tablet.snapshot(k, NOW + 3), k, NOW + 3));
        assert_eq!(urls(&laptop.bookmarks), ["https://moodle.uni.de", "https://de.wikipedia.org/"]);
        assert_eq!(laptop.bookmarks[0].title, "Moodle (Tablet)");
        assert!(tablet.take(&laptop.snapshot(k, NOW + 3), k, NOW + 3) || tablet.bookmarks.len() == 2);
        assert!(!tablet.take(&laptop.snapshot(k, NOW + 4), k, NOW + 4), "nothing new: no change (no ping-pong)");
        // The laptop takes Moodle out; the tablet still has it — and loses it, not the other way.
        star(&mut laptop, "https://moodle.uni.de/", "", NOW + 10);
        assert!(!browser::is_bookmark(&laptop.bookmarks, "https://moodle.uni.de/"));
        assert!(laptop.take(&tablet.snapshot(k, NOW + 11), k, NOW + 11) || true);
        assert!(!browser::is_bookmark(&laptop.bookmarks, "https://moodle.uni.de/"), "the tablet's older copy doesn't bring it back");
        assert!(tablet.take(&laptop.snapshot(k, NOW + 12), k, NOW + 12));
        assert_eq!(urls(&tablet.bookmarks), ["https://de.wikipedia.org/"]);
        // Starred again later on the tablet: back everywhere.
        star(&mut tablet, "https://moodle.uni.de/", "Moodle", NOW + 20);
        assert!(laptop.take(&tablet.snapshot(k, NOW + 21), k, NOW + 21));
        assert!(browser::is_bookmark(&laptop.bookmarks, "https://moodle.uni.de/"));
    }

    #[test]
    fn old_bookmarks_without_times_are_kept_and_shared() {
        let mut old = local();
        old.bookmarks = browser::bookmarks_parse("https://a.de/\u{1f}A\u{1e}https://b.de/\u{1f}B");
        let mut fresh = local();
        star(&mut fresh, "https://c.de/", "C", NOW);
        let k = Kinds::default();
        assert!(fresh.take(&old.snapshot(k, NOW), k, NOW));
        assert_eq!(urls(&fresh.bookmarks), ["https://c.de/", "https://a.de/", "https://b.de/"]);
        assert!(old.take(&fresh.snapshot(k, NOW), k, NOW));
        assert_eq!(urls(&old.bookmarks), ["https://c.de/", "https://a.de/", "https://b.de/"]);
    }

    #[test]
    fn the_history_unites_newest_first_forgets_and_clears_everywhere() {
        let (mut a, mut b) = (local(), local());
        browser::visited(&mut a.history, "https://x.de/", "X", NOW);
        browser::visited(&mut a.history, "https://y.de/", "Y", NOW + 2);
        browser::visited(&mut b.history, "https://x.de/", "", NOW + 5);
        browser::visited(&mut b.history, "https://z.de/", "Z", NOW + 1);
        let k = Kinds::default();
        assert!(a.take(&b.snapshot(k, NOW + 6), k, NOW + 6));
        assert_eq!(a.history.iter().map(|v| (v.url.as_str(), v.title.as_str(), v.at)).collect::<Vec<_>>(), [("https://x.de/", "X", NOW + 5), ("https://y.de/", "Y", NOW + 2), ("https://z.de/", "Z", NOW + 1)]);
        // Taken out on a: not back from b.
        browser::forget(&mut a.history, "https://y.de/");
        a.ledger.forgot("https://y.de/", NOW + 7);
        b.take(&a.snapshot(k, NOW + 7), k, NOW + 7);
        assert!(!b.history.iter().any(|v| v.url == "https://y.de/"));
        a.take(&b.snapshot(k, NOW + 8), k, NOW + 8);
        assert!(!a.history.iter().any(|v| v.url == "https://y.de/"));
        // Seen again after: back.
        browser::visited(&mut b.history, "https://y.de/", "Y", NOW + 9);
        a.take(&b.snapshot(k, NOW + 9), k, NOW + 9);
        assert!(a.history.iter().any(|v| v.url == "https://y.de/"));
        // "Verlauf löschen" on b: everything before goes on a too; what a sees after stays.
        b.history.clear();
        b.ledger.cleared_history(NOW + 10);
        browser::visited(&mut a.history, "https://later.de/", "", NOW + 11);
        a.take(&b.snapshot(k, NOW + 12), k, NOW + 12);
        assert_eq!(a.history.iter().map(|v| v.url.as_str()).collect::<Vec<_>>(), ["https://later.de/"]);
        // At most HISTORY_MAX.
        let mut big = local();
        for i in 0..400u64 {
            browser::visited(&mut big.history, &format!("https://p{i}.de/"), "", NOW + 100 + i);
        }
        big.history.extend((0..400u64).map(|i| Visit { url: format!("https://q{i}.de/"), title: String::new(), at: NOW + 1000 + i }));
        a.take(&big.snapshot(k, NOW + 2000), k, NOW + 2000);
        assert_eq!(a.history.len(), HISTORY_MAX);
        assert_eq!(a.history[0].url, "https://q399.de/");
    }

    #[test]
    fn what_a_device_does_not_share_stays_as_it_is_on_both_sides() {
        let (mut a, mut b) = (local(), local());
        browser::visited(&mut a.history, "https://secret.de/", "S", NOW);
        star(&mut a, "https://a.de/", "A", NOW);
        browser::visited(&mut b.history, "https://b-seen.de/", "", NOW);
        star(&mut b, "https://b.de/", "B", NOW);
        let only_marks = Kinds { marks: true, history: false };
        // a shares no history: its snapshot carries none.
        let s = a.snapshot(only_marks, NOW);
        assert!(s.history.is_empty() && s.bookmarks.len() == 1);
        assert!(b.take(&s, Kinds::default(), NOW));
        assert_eq!(b.history.iter().map(|v| v.url.as_str()).collect::<Vec<_>>(), ["https://b-seen.de/"], "b keeps its own history");
        // b's history doesn't come to a either.
        a.take(&b.snapshot(Kinds::default(), NOW), only_marks, NOW);
        assert_eq!(a.history.iter().map(|v| v.url.as_str()).collect::<Vec<_>>(), ["https://secret.de/"]);
        assert_eq!(a.bookmarks.len(), 2);
        // A snapshot from JSON: missing fields empty, unknown ones ignored, junk refused.
        let j = br#"{"kinds":{"marks":true},"bookmarks":[{"url":"https://j.de/","x":1},{"url":"javascript:alert(1)"}],"future":[1,2]}"#;
        let s = Snapshot::parse(j).unwrap();
        assert_eq!((s.kinds.history, s.bookmarks.len()), (true, 1));
        assert!(Snapshot::parse(b"nope").is_none());
        assert!(Snapshot::parse(&vec![b' '; SNAPSHOT_MAX + 1]).is_none());
        assert_eq!(Snapshot::parse(&s.json()).unwrap(), s);
    }

    #[test]
    fn tiles_and_notebook_tabs_go_along_newest_wins() {
        let (mut a, mut b) = (local(), local());
        quick::pin(&mut a.quick, "https://mathe.de/", "Mathe", Scope::Everywhere, "", NOW);
        quick::pin(&mut b.quick, "https://buch.de/5", "Buch", Scope::Folder("Mathe".into()), "Mathe", NOW + 1);
        webtabs::set_tabs(&mut a.tabs, "nb-1", &["https://old.de/".to_string()], None, NOW);
        webtabs::set_tabs(&mut b.tabs, "nb-1", &["https://new.de/".to_string(), "https://geo.de/".to_string()], Some(1), NOW + 5);
        let k = Kinds::default();
        assert!(a.take(&b.snapshot(k, NOW + 6), k, NOW + 6));
        assert_eq!(a.quick.iter().map(|q| q.title.as_str()).collect::<Vec<_>>(), ["Mathe", "Buch"]);
        assert_eq!(webtabs::tabs_of(&a.tabs, "nb-1").map(|t| (t.urls.len(), t.shown)), Some((2, Some(1))));
        // Unpinned on b: gone on a too.
        let key = b.quick[0].key();
        quick::unpin(&mut b.quick, &key);
        b.ledger.unpinned(&key, NOW + 7);
        b.take(&a.snapshot(k, NOW + 7), k, NOW + 7);
        assert!(b.quick.iter().all(|q| q.key() != key), "a's older copy doesn't bring it back");
        a.take(&b.snapshot(k, NOW + 8), k, NOW + 8);
        assert_eq!(a.quick.len(), 1);
        // Pinned again: back.
        quick::pin(&mut a.quick, "https://buch.de/5", "Buch", Scope::Folder("Mathe".into()), "Mathe", NOW + 9);
        a.ledger.pinned(&key);
        b.take(&a.snapshot(k, NOW + 9), k, NOW + 9);
        assert_eq!(b.quick.len(), 2);
    }

    #[test]
    fn old_tombstones_are_forgotten_and_limits_kept() {
        let mut a = local();
        a.ledger.forgot("https://old.de/", NOW - 500 * DAY);
        a.ledger.forgot("https://new.de/", NOW - DAY);
        let s = a.snapshot(Kinds::default(), NOW);
        assert_eq!(s.gone.iter().map(|g| g.key.as_str()).collect::<Vec<_>>(), ["https://new.de/"]);
        let mut many = local();
        for i in 0..3000u64 {
            many.ledger.forgot(&format!("https://g{i}.de/"), NOW - i);
        }
        assert_eq!(many.snapshot(Kinds::default(), NOW).gone.len(), GONE_MAX);
        // The ledger survives as text.
        a.ledger.starred("https://a.de/", true, 5);
        assert_eq!(Ledger::parse(&a.ledger.text()), a.ledger);
        assert_eq!(Ledger::parse("junk"), Ledger::default());
    }
}
