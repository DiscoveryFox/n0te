//! Tabs of a notebook and tabs closed lately (pkg2 T).
//!
//! The browser pane beside a notebook has general tabs (always there, kept as
//! [`crate::browser::tabs_text`] when "Tabs wiederherstellen" is on) and the notebook's own tabs:
//! its workspace, which comes back whenever the browser opens beside that notebook — also on
//! the person's other devices ([`crate::websync`]). Kept on the device as one line of text:
//! notebooks apart by U+001E, their fields by U+001F (notebook id, when they changed, the tab
//! shown, the addresses apart by spaces).
//!
//! "Geschlossenen Tab wieder öffnen" takes the newest of the tabs closed lately ([`Closed`]),
//! which lives only while the app runs (and never holds a private tab).

use crate::browser::{TABS_MAX, clean_title, keepable};

const ENTRY: char = '\u{1e}';
const FIELD: char = '\u{1f}';

/// A notebook's own tabs.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NbTabs {
    pub notebook: String,
    /// Their addresses in the strip's order.
    pub urls: Vec<String>,
    /// The one that was shown when the browser was last used beside the notebook (None: a
    /// general tab was).
    pub shown: Option<usize>,
    /// When they last changed (unix ms): the newer list wins between devices. An empty list
    /// with a time is the notebook's tabs all closed.
    pub at: u64,
}

/// How many notebooks keep their tabs (the ones changed longest ago go).
pub const NOTEBOOKS_MAX: usize = 100;

/// A notebook id as kept (no spaces or control characters, not empty).
fn keepable_id(id: &str) -> Option<&str> {
    let i = id.trim();
    (!i.is_empty() && !i.chars().any(|c| c.is_whitespace() || c.is_control())).then_some(i)
}

/// The tabs of `notebook` (none if it has none).
pub fn tabs_of<'a>(all: &'a [NbTabs], notebook: &str) -> Option<&'a NbTabs> {
    all.iter().find(|t| t.notebook == notebook.trim() && !t.urls.is_empty())
}

/// Notebook `notebook`'s tabs are `urls` now (the one at `shown` shown), at `now`; false when
/// nothing changed (the time stays then, so an unchanged list never wins over another device's).
pub fn set_tabs(all: &mut Vec<NbTabs>, notebook: &str, urls: &[String], shown: Option<usize>, now: u64) -> bool {
    let Some(nb) = keepable_id(notebook) else { return false };
    let urls: Vec<String> = urls.iter().filter_map(|u| keepable(u)).take(TABS_MAX).map(str::to_string).collect();
    let shown = shown.filter(|i| *i < urls.len());
    match all.iter_mut().find(|t| t.notebook == nb) {
        Some(t) if t.urls == urls && t.shown == shown => return false,
        // (The shown one alone changing isn't worth winning over another device's list.)
        Some(t) if t.urls == urls => {
            t.shown = shown;
            return true;
        }
        Some(t) => {
            t.urls = urls;
            t.shown = shown;
            t.at = now;
        }
        None if urls.is_empty() => return false,
        None => all.push(NbTabs { notebook: nb.to_string(), urls, shown, at: now }),
    }
    trim(all);
    true
}

/// At most [`NOTEBOOKS_MAX`] notebooks, the newest kept.
pub(crate) fn trim(all: &mut Vec<NbTabs>) {
    if all.len() > NOTEBOOKS_MAX {
        all.sort_by_key(|x| std::cmp::Reverse(x.at));
        all.truncate(NOTEBOOKS_MAX);
    }
}

/// The notebooks' tabs as one line of text.
pub fn nb_tabs_text(all: &[NbTabs]) -> String {
    all.iter()
        .filter_map(|t| {
            let nb = keepable_id(&t.notebook)?;
            let urls: Vec<&str> = t.urls.iter().filter_map(|u| keepable(u)).take(TABS_MAX).collect();
            let shown = t.shown.filter(|i| *i < urls.len()).map_or(String::new(), |i| i.to_string());
            Some(format!("{nb}{FIELD}{}{FIELD}{shown}{FIELD}{}", t.at, urls.join(" ")))
        })
        .collect::<Vec<_>>()
        .join(&ENTRY.to_string())
}

/// The notebooks' tabs kept as [`nb_tabs_text`].
pub fn nb_tabs_parse(text: &str) -> Vec<NbTabs> {
    let mut out: Vec<NbTabs> = Vec::new();
    for e in text.split(ENTRY) {
        let f: Vec<&str> = e.split(FIELD).collect();
        let Some(nb) = f.first().and_then(|n| keepable_id(n)) else { continue };
        if out.iter().any(|t| t.notebook == nb) {
            continue;
        }
        let urls: Vec<String> = f.get(3).map_or("", |v| v).split_whitespace().filter_map(keepable).take(TABS_MAX).map(str::to_string).collect();
        let shown = f.get(2).and_then(|v| v.trim().parse::<usize>().ok()).filter(|i| *i < urls.len());
        out.push(NbTabs { notebook: nb.to_string(), urls, shown, at: f.get(1).and_then(|v| v.trim().parse().ok()).unwrap_or(0) });
    }
    trim(&mut out);
    out
}

// --- tabs closed lately ----------------------------------------------------------------------

/// A tab closed lately: its address, title, and the notebook it belonged to ("" a general tab).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Closed {
    pub url: String,
    pub title: String,
    pub notebook: String,
}

/// How many closed tabs are remembered.
pub const CLOSED_MAX: usize = 10;

/// Tab `url` (titled `title`, of notebook `notebook` or "") was closed: first in the list, once;
/// a private tab is never remembered (`private`), nor what isn't a web page.
pub fn closed(list: &mut Vec<Closed>, url: &str, title: &str, notebook: &str, private: bool) {
    let Some(u) = keepable(url).filter(|_| !private) else { return };
    list.retain(|c| c.url != u);
    list.insert(0, Closed { url: u.to_string(), title: clean_title(title, u), notebook: keepable_id(notebook).unwrap_or("").to_string() });
    list.truncate(CLOSED_MAX);
}

/// "Geschlossenen Tab wieder öffnen": the newest closed tab, taken off the list.
pub fn reopen(list: &mut Vec<Closed>) -> Option<Closed> {
    (!list.is_empty()).then(|| list.remove(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notebooks_tabs_change_only_when_they_do_and_survive_as_text() {
        let mut all = Vec::new();
        let urls = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(!set_tabs(&mut all, "nb-1", &[], None, 1), "nothing to keep");
        assert!(set_tabs(&mut all, "nb-1", &urls(&["https://buch.de/mathe5", "javascript:x", "https://geogebra.org/"]), Some(1), 10));
        assert_eq!(tabs_of(&all, "nb-1").unwrap().urls, ["https://buch.de/mathe5", "https://geogebra.org/"]);
        assert_eq!(tabs_of(&all, "nb-1").unwrap().shown, Some(1));
        assert!(!set_tabs(&mut all, "nb-1", &urls(&["https://buch.de/mathe5", "https://geogebra.org/"]), Some(1), 20), "unchanged");
        // Only the one shown changing: kept, its time stays.
        assert!(set_tabs(&mut all, "nb-1", &urls(&["https://buch.de/mathe5", "https://geogebra.org/"]), None, 30));
        assert_eq!(all[0].at, 10);
        assert!(set_tabs(&mut all, "nb-2", &urls(&["https://a.de/"]), Some(5), 40));
        assert_eq!(all[1].shown, None, "out of range");
        assert!(!set_tabs(&mut all, "a b", &urls(&["https://a.de/"]), None, 40), "not an id");
        assert_eq!(nb_tabs_parse(&nb_tabs_text(&all)), all);
        // All closed: an empty list with its time (it wins over the other device's older one).
        assert!(set_tabs(&mut all, "nb-1", &[], None, 50));
        assert!(tabs_of(&all, "nb-1").is_none());
        assert_eq!(nb_tabs_parse(&nb_tabs_text(&all)).iter().find(|t| t.notebook == "nb-1").map(|t| t.at), Some(50));
        assert!(nb_tabs_parse("").is_empty());
        assert_eq!(nb_tabs_parse("x\u{1f}5\u{1f}9\u{1f}https://a.de/ file:///etc https://b.de/\u{1e}x\u{1f}1\u{1f}\u{1f}https://dup.de/")[0].urls, ["https://a.de/", "https://b.de/"]);
        // At most NOTEBOOKS_MAX, the newest kept.
        for i in 0..150u64 {
            set_tabs(&mut all, &format!("n{i}"), &urls(&["https://a.de/"]), None, 100 + i);
        }
        assert_eq!(all.len(), NOTEBOOKS_MAX);
        assert!(all.iter().any(|t| t.notebook == "n149") && !all.iter().any(|t| t.notebook == "n0"));
    }

    #[test]
    fn closed_tabs_come_back_newest_first_never_private_ones() {
        let mut list = Vec::new();
        closed(&mut list, "https://a.de/", "A", "", false);
        closed(&mut list, "https://b.de/", "B", "nb-1", false);
        closed(&mut list, "https://secret.de/", "S", "", true);
        closed(&mut list, "about:blank", "", "", false);
        closed(&mut list, "https://a.de/", "A again", "", false);
        assert_eq!(list.iter().map(|c| c.url.as_str()).collect::<Vec<_>>(), ["https://a.de/", "https://b.de/"]);
        assert_eq!(reopen(&mut list).map(|c| c.title), Some("A again".into()));
        assert_eq!(reopen(&mut list).map(|c| c.notebook), Some("nb-1".into()));
        assert_eq!(reopen(&mut list), None);
        for i in 0..20 {
            closed(&mut list, &format!("https://x{i}.de/"), "", "", false);
        }
        assert_eq!(list.len(), CLOSED_MAX);
        assert_eq!(list[0].url, "https://x19.de/");
    }
}
