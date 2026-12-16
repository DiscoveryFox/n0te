//! The browser's lists between own devices (pkg2 T, 0.51): bookmarks, history, Schnellzugriff
//! and notebook tabs go to paired devices (also when they connect later), settle after one
//! round, keep deletions, and never reach a guest. Real engines on localhost.

use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use n0te_core::browser;
use n0te_core::notebook::{Background, SheetSpec};
use n0te_core::store::Library;
use n0te_core::websync::{Kinds, Local, Snapshot};
use n0te_sync::{Engine, EngineOptions, Event, Role};

fn root(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("n0te-sync-browser-{tag}-{}-{}", std::process::id(), n0te_core::ids::new_id(21)))
}

fn engine(root: &Path, name: &str) -> Engine {
    let mut o = EngineOptions::new(name);
    o.local_only = true;
    Engine::start(root, o).expect("engine")
}

fn wait(what: &str, mut f: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        if f() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("timed out waiting for: {what}");
}

fn browser_event(rx: &Receiver<Event>, what: &str) -> Snapshot {
    let deadline = Instant::now() + Duration::from_secs(20);
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        if let Ok(Event::Browser { data }) = rx.recv_timeout(left) {
            return Snapshot::parse(&data).expect("a snapshot");
        }
    }
    panic!("timed out waiting for the lists: {what}");
}

fn no_browser_event(rx: &Receiver<Event>, what: &str) {
    std::thread::sleep(Duration::from_millis(800));
    let bad: Vec<Event> = rx.try_iter().filter(|e| matches!(e, Event::Browser { .. })).collect();
    assert!(bad.is_empty(), "{what}: {bad:?}");
}

fn star(l: &mut Local, url: &str, at: u64) {
    browser::toggle_bookmark(&mut l.bookmarks, url, "");
    l.ledger.starred(url, browser::is_bookmark(&l.bookmarks, url), at);
}

const NOW: u64 = 1_800_000_000_000;

#[test]
fn bookmarks_go_to_own_devices_settle_and_never_reach_guests() {
    let (rl, rt, rg) = (root("laptop"), root("tablet"), root("guest"));
    let laptop = engine(&rl, "Laptop");
    let tablet = engine(&rt, "Tablet");
    let (le, te) = (laptop.events().unwrap(), tablet.events().unwrap());
    // The laptop's lists before the tablet is paired: kept, sent when it connects.
    let mut l = Local::default();
    star(&mut l, "https://moodle.uni.de/", NOW);
    browser::visited(&mut l.history, "https://de.wikipedia.org/wiki/Rust", "Rust", NOW);
    laptop.browser_put(&l.snapshot(Kinds::default(), NOW).json()).unwrap();
    let code = laptop.pair_code().unwrap();
    tablet.accept_pair(&code).unwrap();
    let got = browser_event(&te, "the tablet hears the laptop's lists on connecting");
    assert_eq!((got.bookmarks.len(), got.history.len()), (1, 1));

    // The tablet's app hands over its own: merged there, sent on, the laptop has both.
    let mut t = Local::default();
    t.take(&got, Kinds::default(), NOW + 1);
    star(&mut t, "https://geogebra.org/", NOW + 2);
    let back = Snapshot::parse(&tablet.browser_put(&t.snapshot(Kinds::default(), NOW + 2).json()).unwrap()).unwrap();
    assert_eq!(back.bookmarks.len(), 2);
    let at_laptop = browser_event(&le, "the laptop hears the tablet's bookmark");
    assert_eq!(at_laptop.bookmarks.iter().map(|b| b.url.as_str()).collect::<Vec<_>>(), ["https://geogebra.org/", "https://moodle.uni.de/"]);
    // Settled: nothing goes round again.
    no_browser_event(&te, "no echo back to the tablet");

    // Unstarred on the laptop: gone on the tablet too.
    l.take(&at_laptop, Kinds::default(), NOW + 3);
    star(&mut l, "https://moodle.uni.de/", NOW + 4);
    laptop.browser_put(&l.snapshot(Kinds::default(), NOW + 4).json()).unwrap();
    let at_tablet = browser_event(&te, "the deletion reaches the tablet");
    assert_eq!(at_tablet.bookmarks.iter().map(|b| b.url.as_str()).collect::<Vec<_>>(), ["https://geogebra.org/"]);

    // A guest of a notebook never hears of any of it.
    let lib = Library::open(&rl).unwrap();
    let nb = lib.create_notebook("Mathe").unwrap();
    nb.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
    lib.save_notebook(&nb).unwrap();
    let guest = engine(&rg, "Gast");
    let ge = guest.events().unwrap();
    guest.join(&laptop.create_invite(&nb.id(), Role::ReadWrite, 0).unwrap()).unwrap();
    wait("the guest is connected", || guest.joined().iter().any(|j| j.online));
    star(&mut l, "https://new.de/", NOW + 5);
    laptop.browser_put(&l.snapshot(Kinds::default(), NOW + 5).json()).unwrap();
    browser_event(&te, "the tablet hears the new bookmark");
    no_browser_event(&ge, "the guest hears nothing");
}
