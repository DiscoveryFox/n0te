//! Schnellzugriff (pkg2 T): sites pinned as tiles on the browser's new tab (the address bar
//! open, before anything is typed) and first among its suggestions. Each tile has a scope: it
//! shows everywhere, only in the notebooks of a library folder (and its subfolders), or only in
//! one notebook — a maths teacher's maths platform everywhere, the grade 5 maths book only in
//! that folder or notebook.
//!
//! Kept on the device as one line of text (the desktop's settings file, Android's settings):
//! entries apart by U+001E, their fields by U+001F (url, title, scope, created, changed,
//! the scope's name). Synced between the person's own devices with the bookmarks
//! ([`crate::websync`]); never with guests, never in an exported notebook.

use crate::browser::{clean_title, keepable, same_page};

const ENTRY: char = '\u{1e}';
const FIELD: char = '\u{1f}';

/// Where a tile shows.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub enum Scope {
    /// In every notebook (and the browser beside any of them).
    #[default]
    Everywhere,
    /// In the notebooks filed in this library folder or one below it (a folder path, "Uni/WS26").
    Folder(String),
    /// Only beside this notebook (its id).
    Notebook(String),
}

impl Scope {
    /// How the text keeps it: "*", "f:<path>", "n:<id>".
    pub fn key(&self) -> String {
        match self {
            Scope::Everywhere => "*".into(),
            Scope::Folder(f) => format!("f:{f}"),
            Scope::Notebook(n) => format!("n:{n}"),
        }
    }

    /// The scope kept as [`Scope::key`] (anything else: everywhere).
    pub fn from_key(key: &str) -> Scope {
        let k = key.trim();
        if let Some(f) = k.strip_prefix("f:") {
            let f = crate::notebook::folder_path(&clean(f));
            if !f.is_empty() {
                return Scope::Folder(f);
            }
        } else if let Some(n) = k.strip_prefix("n:") {
            let n = clean(n);
            if !n.is_empty() && !n.contains(char::is_whitespace) {
                return Scope::Notebook(n);
            }
        }
        Scope::Everywhere
    }

    /// Whether a tile of this scope shows beside notebook `notebook` filed in folder `folder`
    /// (a folder path; "" at the top). Beside no notebook ("") only the ones everywhere show.
    pub fn applies(&self, notebook: &str, folder: &str) -> bool {
        match self {
            Scope::Everywhere => true,
            Scope::Notebook(n) => !notebook.is_empty() && n == notebook,
            Scope::Folder(f) => {
                let folder = crate::notebook::folder_path(folder);
                !notebook.is_empty() && !f.is_empty() && (folder == *f || folder.strip_prefix(f.as_str()).is_some_and(|rest| rest.starts_with('/')))
            }
        }
    }

    /// How specific it is: the notebook's first, then the folders' (deeper ones first), then
    /// the ones everywhere.
    fn rank(&self) -> (u8, isize) {
        match self {
            Scope::Notebook(_) => (0, 0),
            Scope::Folder(f) => (1, -(f.matches('/').count() as isize)),
            Scope::Everywhere => (2, 0),
        }
    }
}

/// Control characters and the separators out (they can't be in a scope kept as text).
fn clean(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string()
}

/// A pinned site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quick {
    pub url: String,
    /// Its name on the tile (the page's title when it was pinned, or as edited).
    pub title: String,
    pub scope: Scope,
    /// The scope's name when it was set (the notebook's title, the folder's name), for the
    /// tile's menu ("Nur in „Mathe 5“").
    pub label: String,
    /// When it was pinned (unix ms; tiles keep this order within their scope).
    pub created: u64,
    /// When it last changed (pinned, renamed, its scope changed): the newer one wins when two
    /// devices changed it.
    pub at: u64,
}

impl Quick {
    /// What makes it this tile when devices compare their lists: its address and scope.
    pub fn key(&self) -> String {
        quick_key(&self.url, &self.scope)
    }
}

/// The key of a tile for page `url` in `scope` ([`Quick::key`]).
pub fn quick_key(url: &str, scope: &Scope) -> String {
    let u = url.trim();
    format!("{}|{}", u.strip_suffix('/').unwrap_or(u), scope.key())
}

/// How many tiles are kept at most.
pub const QUICK_MAX: usize = 60;
/// The longest name kept on a tile (characters).
pub const NAME_MAX: usize = 60;

/// A tile's name: the title (one line, at most [`NAME_MAX`]), else the host.
fn name_of(title: &str, url: &str) -> String {
    let t: String = clean_title(title, url).chars().take(NAME_MAX).collect();
    if t.is_empty() { crate::webshare::shown(url) } else { t }
}

/// Pins page `url` (titled `title`) in `scope` (`label`: the scope's name) at `now` (unix ms),
/// or renames it when it is pinned there already. False for what isn't a web page or when
/// [`QUICK_MAX`] tiles are pinned.
pub fn pin(quick: &mut Vec<Quick>, url: &str, title: &str, scope: Scope, label: &str, now: u64) -> bool {
    let Some(u) = keepable(url) else { return false };
    let key = quick_key(u, &scope);
    if let Some(q) = quick.iter_mut().find(|q| q.key() == key) {
        q.title = name_of(title, u);
        q.at = now;
        return true;
    }
    if quick.len() >= QUICK_MAX {
        return false;
    }
    quick.push(Quick { url: u.to_string(), title: name_of(title, u), scope, label: clean(label).chars().take(NAME_MAX).collect(), created: now, at: now });
    true
}

/// Takes the tile `key` ([`Quick::key`]) out; whether it was there.
pub fn unpin(quick: &mut Vec<Quick>, key: &str) -> bool {
    let n = quick.len();
    quick.retain(|q| q.key() != key);
    quick.len() != n
}

/// Tile `key` gets the name `title` and the scope `scope` (`label` its name) at `now`; the new
/// key (None: no such tile, or one with that address and scope is there already).
pub fn edit(quick: &mut [Quick], key: &str, title: &str, scope: Scope, label: &str, now: u64) -> Option<String> {
    let i = quick.iter().position(|q| q.key() == key)?;
    let new_key = quick_key(&quick[i].url, &scope);
    if new_key != key && quick.iter().any(|q| q.key() == new_key) {
        return None;
    }
    let q = &mut quick[i];
    q.title = name_of(title, &q.url);
    if q.scope != scope {
        q.scope = scope;
        q.label = clean(label).chars().take(NAME_MAX).collect();
    }
    q.at = now;
    Some(new_key)
}

/// Whether page `url` is pinned somewhere that shows beside `notebook` in `folder`.
pub fn is_pinned(quick: &[Quick], url: &str, notebook: &str, folder: &str) -> bool {
    quick.iter().any(|q| same_page(&q.url, url) && q.scope.applies(notebook, folder))
}

/// The tiles that show beside notebook `notebook` filed in `folder`: the notebook's own first,
/// then its folders' (the deepest first), then those everywhere; each group as pinned. A page
/// pinned twice shows once (its most specific tile).
pub fn shown<'a>(quick: &'a [Quick], notebook: &str, folder: &str) -> Vec<&'a Quick> {
    let mut out: Vec<&Quick> = quick.iter().filter(|q| q.scope.applies(notebook, folder)).collect();
    out.sort_by_key(|q| (q.scope.rank(), q.created));
    let mut seen: Vec<&str> = Vec::new();
    out.retain(|q| {
        if seen.iter().any(|s| same_page(s, &q.url)) {
            return false;
        }
        seen.push(&q.url);
        true
    });
    out
}

/// The tiles as one line of text.
pub fn quick_text(quick: &[Quick]) -> String {
    quick
        .iter()
        .filter_map(|q| keepable(&q.url).map(|u| format!("{u}{FIELD}{}{FIELD}{}{FIELD}{}{FIELD}{}{FIELD}{}", name_of(&q.title, u), q.scope.key(), q.created, q.at, clean(&q.label))))
        .collect::<Vec<_>>()
        .join(&ENTRY.to_string())
}

/// The tiles kept as [`quick_text`] (what isn't a web page is left out; each address and
/// scope once; at most [`QUICK_MAX`]).
pub fn quick_parse(text: &str) -> Vec<Quick> {
    let mut out: Vec<Quick> = Vec::new();
    for e in text.split(ENTRY) {
        let f: Vec<&str> = e.split(FIELD).collect();
        let Some(u) = f.first().and_then(|u| keepable(u)) else { continue };
        let scope = Scope::from_key(f.get(2).copied().unwrap_or("*"));
        let num = |i: usize| f.get(i).and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(0);
        let q = Quick { url: u.to_string(), title: name_of(f.get(1).copied().unwrap_or(""), u), scope, label: clean(f.get(5).copied().unwrap_or("")).chars().take(NAME_MAX).collect(), created: num(3), at: num(4) };
        if out.len() < QUICK_MAX && !out.iter().any(|o| o.key() == q.key()) {
            out.push(q);
        }
    }
    out
}

/// A tile's letter and colour (0xRRGGBB, from the host: the same on every device): what it
/// shows where there is no picture of the site.
pub fn tile_look(q: &Quick) -> (String, u32) {
    let host = crate::browser::host_of(&q.url);
    let letter = q.title.chars().find(|c| c.is_alphanumeric()).or_else(|| host.chars().find(|c| c.is_alphanumeric())).map_or("•".to_string(), |c| c.to_uppercase().collect());
    // Calm colours that carry a white letter, in light and dark designs alike.
    const COLOURS: [u32; 10] = [0x3F6FB5, 0x2E8B6E, 0xB5523F, 0x7A55B0, 0xB0812E, 0x2F8FA3, 0xA8456F, 0x5C7A2E, 0x6B6B78, 0xC0603A];
    let h = host.bytes().fold(5381u32, |h, b| h.wrapping_mul(33) ^ b as u32);
    (letter, COLOURS[(h % COLOURS.len() as u32) as usize])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scopes_apply_to_their_notebook_and_folder_chain() {
        let everywhere = Scope::Everywhere;
        let maths = Scope::Folder("Schule/Mathe".into());
        let book = Scope::Notebook("nb-5a".into());
        assert!(everywhere.applies("nb-x", "") && everywhere.applies("", ""));
        // A folder: its notebooks and those of its subfolders, not a folder that only starts
        // with its name.
        assert!(maths.applies("nb-1", "Schule/Mathe"));
        assert!(maths.applies("nb-1", " Schule / Mathe / Klasse 5 "));
        assert!(!maths.applies("nb-1", "Schule/Mathematik"));
        assert!(!maths.applies("nb-1", "Schule"));
        assert!(!maths.applies("", "Schule/Mathe"), "beside no notebook");
        assert!(book.applies("nb-5a", "anything") && !book.applies("nb-5b", "Schule/Mathe"));
        for s in [everywhere, maths, book] {
            assert_eq!(Scope::from_key(&s.key()), s);
        }
        assert_eq!(Scope::from_key("f:  "), Scope::Everywhere);
        assert_eq!(Scope::from_key("n:a b"), Scope::Everywhere);
        assert_eq!(Scope::from_key("junk"), Scope::Everywhere);
        assert_eq!(Scope::from_key("f:/A//B/"), Scope::Folder("A/B".into()));
    }

    #[test]
    fn tiles_show_where_their_scope_applies_most_specific_first() {
        let mut q = Vec::new();
        assert!(pin(&mut q, "https://moodle.uni.de/", "Moodle", Scope::Everywhere, "", 1));
        assert!(pin(&mut q, "https://mathe-platform.de/", "Mathe-Plattform", Scope::Everywhere, "", 2));
        assert!(pin(&mut q, "https://buch.de/mathe5", "Mathebuch 5", Scope::Folder("Schule/Mathe".into()), "Mathe", 3));
        assert!(pin(&mut q, "https://geogebra.org/classic", "GeoGebra", Scope::Notebook("nb-5a".into()), "Mathe 5a", 4));
        assert!(pin(&mut q, "https://buch.de/mathe7", "Mathebuch 7", Scope::Folder("Schule/Mathe/Klasse 7".into()), "Klasse 7", 5));
        assert!(!pin(&mut q, "javascript:alert(1)", "x", Scope::Everywhere, "", 6));
        let names = |v: Vec<&Quick>| v.into_iter().map(|q| q.title.clone()).collect::<Vec<_>>();
        assert_eq!(names(shown(&q, "nb-5a", "Schule/Mathe")), ["GeoGebra", "Mathebuch 5", "Moodle", "Mathe-Plattform"]);
        assert_eq!(names(shown(&q, "nb-7", "Schule/Mathe/Klasse 7")), ["Mathebuch 7", "Mathebuch 5", "Moodle", "Mathe-Plattform"]);
        assert_eq!(names(shown(&q, "nb-de", "Schule/Deutsch")), ["Moodle", "Mathe-Plattform"]);
        assert_eq!(names(shown(&q, "", "")), ["Moodle", "Mathe-Plattform"]);
        // Pinned twice: once, the most specific tile.
        assert!(pin(&mut q, "https://moodle.uni.de", "Moodle Mathe", Scope::Folder("Schule/Mathe".into()), "Mathe", 7));
        assert_eq!(names(shown(&q, "nb-x", "Schule/Mathe")), ["Mathebuch 5", "Moodle Mathe", "Mathe-Plattform"]);
        assert!(is_pinned(&q, "https://buch.de/mathe5", "nb-x", "Schule/Mathe") && !is_pinned(&q, "https://buch.de/mathe5", "nb-x", "Schule/Deutsch"));
        // Pinned again where it is: renamed.
        assert!(pin(&mut q, "https://moodle.uni.de/", "Uni", Scope::Everywhere, "", 8));
        assert_eq!(q.iter().filter(|t| t.url.starts_with("https://moodle")).count(), 2);
        assert_eq!(q[0].title, "Uni");
        assert_eq!((q[0].created, q[0].at), (1, 8));
    }

    #[test]
    fn tiles_are_edited_and_unpinned_by_key() {
        let mut q = Vec::new();
        pin(&mut q, "https://a.de/", "", Scope::Everywhere, "", 1);
        pin(&mut q, "https://a.de/", "A here", Scope::Notebook("nb".into()), "Heft", 2);
        assert_eq!(q[0].title, "a.de", "no title: the host");
        let k = q[0].key();
        // Into the notebook where it is pinned already: not twice.
        assert_eq!(edit(&mut q, &k, "A", Scope::Notebook("nb".into()), "Heft", 3), None);
        let k2 = edit(&mut q, &k, "A everywhere\n", Scope::Folder("X".into()), "X", 4).unwrap();
        assert_eq!((q[0].title.as_str(), &q[0].scope, q[0].label.as_str(), q[0].at), ("A everywhere", &Scope::Folder("X".into()), "X", 4));
        assert!(unpin(&mut q, &k2) && !unpin(&mut q, &k2));
        assert_eq!(q.len(), 1);
        // At most QUICK_MAX.
        for i in 0..100 {
            pin(&mut q, &format!("https://x{i}.de/"), "", Scope::Everywhere, "", 10 + i);
        }
        assert_eq!(q.len(), QUICK_MAX);
    }

    #[test]
    fn tiles_survive_as_text_and_bad_text_is_left_out() {
        let mut q = Vec::new();
        pin(&mut q, "https://a.de/", "A\u{1e}B\u{1f}C", Scope::Folder("Uni/WS26".into()), "WS\u{1f}26", 5);
        pin(&mut q, "https://b.de/x?y=1", "B", Scope::Notebook("nb-1".into()), "Heft", 6);
        pin(&mut q, "https://c.de/", "C", Scope::Everywhere, "", 7);
        let back = quick_parse(&quick_text(&q));
        assert_eq!(back, q);
        assert_eq!((back[0].title.as_str(), back[0].label.as_str()), ("A B C", "WS26"));
        assert!(quick_parse("").is_empty());
        let junk = format!("file:///etc{FIELD}x{ENTRY}https://ok.de{FIELD}Ok{FIELD}n:a b{FIELD}x{ENTRY}https://ok.de/{FIELD}dup{FIELD}*");
        let p = quick_parse(&junk);
        assert_eq!(p.len(), 1);
        assert_eq!((p[0].scope.clone(), p[0].created), (Scope::Everywhere, 0));
        let (letter, colour) = tile_look(&p[0]);
        assert_eq!(letter, "O");
        assert_eq!(tile_look(&p[0]).1, colour, "the same each time");
    }
}
