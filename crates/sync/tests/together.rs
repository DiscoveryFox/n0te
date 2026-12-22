//! pkg G: own devices working together, end to end with real engines on localhost: what each
//! device is doing, the shared settings (settling after one round, a new device taking the
//! others' choices), knocking, renaming another device (also while it is off), opening a place
//! there, what was copied, two views together, "N Änderungen warten" — and none of it ever
//! reaches a guest.

use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use n0te_core::ink::{Brush, InkPoint};
use n0te_core::notebook::{Background, SheetSpec};
use n0te_core::store::Library;
use n0te_core::together::{Apply, ClipStroke, Copied, Mine, Now, Place};
use n0te_sync::{Engine, EngineOptions, Event, Role};

fn root(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("n0te-sync-together-{tag}-{}-{}", std::process::id(), n0te_core::ids::new_id(21)))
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

/// The first event `f` picks within 20 s.
fn event<T>(rx: &Receiver<Event>, what: &str, mut f: impl FnMut(Event) -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(20);
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        if let Ok(e) = rx.recv_timeout(left)
            && let Some(t) = f(e)
        {
            return t;
        }
    }
    panic!("timed out waiting for: {what}");
}

fn none_of(rx: &Receiver<Event>, what: &str, f: impl Fn(&Event) -> bool) {
    std::thread::sleep(Duration::from_millis(800));
    let bad: Vec<Event> = rx.try_iter().filter(|e| f(e)).collect();
    assert!(bad.is_empty(), "{what}: {bad:?}");
}

fn pair(a: &Engine, b: &Engine) {
    let code = a.pair_code().unwrap();
    b.accept_pair(&code).unwrap();
    wait("both online", || a.devices().iter().any(|d| d.online) && b.devices().iter().any(|d| d.online));
}

fn mine(pairs: &[(&str, &str)]) -> Vec<u8> {
    serde_json::to_vec(&Mine { values: pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), ..Mine::default() }).unwrap()
}

fn apply(bytes: Vec<u8>) -> Apply {
    serde_json::from_slice(&bytes).unwrap()
}

fn now_at(nb: &str, page: u32) -> Vec<u8> {
    Now { kind: "tablet".into(), place: Some(Place { notebook: nb.into(), title: "Analysis".into(), sheet: format!("s{page}"), page, viewport: [0.0, 100.0, 300.0, 500.0], zoom: 2.0, at: 1000 + page as u64 }), battery: Some(82), ..Now::default() }.json()
}

#[test]
fn news_settings_and_requests_go_between_own_devices() {
    let (rl, rt) = (root("laptop"), root("tablet"));
    let laptop = engine(&rl, "Laptop");
    let mut tablet = engine(&rt, "Tablet");
    let (le, te) = (laptop.events().unwrap(), tablet.events().unwrap());
    // Chosen on the laptop before the tablet comes: kept, sent when it connects.
    laptop.settings_put("laptop", &mine(&[("paper", "dots")])).unwrap();
    laptop.settings_put("laptop", &mine(&[("paper", "lines")])).unwrap();
    tablet.set_now(&now_at("nb", 4)).unwrap();
    pair(&laptop, &tablet);

    // The tablet's news reaches the laptop and stays known there.
    let got = event(&le, "the tablet's news", |e| match e {
        Event::Now { data, .. } => Now::parse(&data),
        _ => None,
    });
    assert_eq!(got.place.as_ref().map(|p| p.page), Some(4));
    tablet.set_now(&now_at("nb", 5)).unwrap();
    wait("the laptop knows page 5", || laptop.nows().iter().any(|(_, n)| Now::parse(n).and_then(|n| n.place).is_some_and(|p| p.page == 5)));

    // The laptop's settings reach the tablet: its app, handing over its defaults, takes them.
    event(&te, "the settings arrive", |e| matches!(e, Event::Settings).then_some(()));
    let a = apply(tablet.settings_put("android", &mine(&[("paper", "grid"), ("page_numbers", "1")])).unwrap());
    assert_eq!(a.values.get("paper").map(String::as_str), Some("lines"));
    assert_eq!(a.topics.get("pen"), Some(&false), "the pen is each device's own as drawn");
    // Applied there: no echo either way.
    tablet.settings_put("android", &mine(&[("paper", "lines"), ("page_numbers", "1")])).unwrap();
    none_of(&le, "settled after one round", |e| matches!(e, Event::Settings));
    // A topic made the same everywhere on the tablet: both know it.
    tablet.settings_topic("android", "pen", true).unwrap();
    event(&le, "the topic arrives", |e| matches!(e, Event::Settings).then_some(()));
    assert!(String::from_utf8(laptop.settings_state()).unwrap().contains("\"pen\":true"));
    // A collaboration switch, the same everywhere.
    laptop.settings_switch("clip_everywhere", false);
    wait("the switch arrives", || !tablet.clip_everywhere());

    // Knocking, opening a place there (1.0 on both: the page and view go along), two views.
    let tid = tablet.node_id();
    laptop.knock(&tid).unwrap();
    let who = event(&te, "the knock", |e| match e {
        Event::Knock { name, .. } => Some(name),
        _ => None,
    });
    assert_eq!(who, "Laptop");
    laptop.open_at(&tid, "nb", "s4", [0.0, 100.0, 300.0, 500.0], 2.0).unwrap();
    let (sheet, zoom) = event(&te, "open at", |e| match e {
        Event::OpenAt { sheet, zoom, .. } => Some((sheet, zoom)),
        _ => None,
    });
    assert_eq!((sheet.as_str(), zoom), ("s4", 2.0));
    laptop.set_together(&tid, "nb", n0te_sync::proto::BE_MY_PEN, true).unwrap();
    let mode = event(&te, "be my pen", |e| match e {
        Event::Together { mode, on: true, .. } => Some(mode),
        _ => None,
    });
    assert_eq!(mode, n0te_sync::proto::BE_MY_PEN);

    // Something copied on the tablet: picture, text and ink on the laptop.
    let c = Copied { png: vec![0x89, b'P', b'N', b'G'], text: "Analysis".into(), ink: vec![ClipStroke { width: 2.0, thinning: 0.4, color: 0xFF20_2020, kind: 0, samples: vec![0; 64] }], w: 120.0, h: 40.0 };
    assert_eq!(tablet.send_copied(&c).unwrap(), 1);
    let back = event(&le, "the copy", |e| match e {
        Event::Copied { copied, name, .. } => Some((copied, name)),
        _ => None,
    });
    assert_eq!(back, (c, "Tablet".to_string()));

    // Renamed from the laptop while connected: the tablet takes the name on.
    laptop.rename_device(&tid, "Küchen-Tablet").unwrap();
    let name = event(&te, "renamed", |e| match e {
        Event::Renamed { name, .. } => Some(name),
        _ => None,
    });
    assert_eq!(name, "Küchen-Tablet");
    assert_eq!(tablet.names().0, "Küchen-Tablet");
    wait("the laptop lists the new name", || laptop.devices().iter().any(|d| d.name == "Küchen-Tablet"));

    // Renamed while it is off: shown at once, taken on when it is back.
    tablet.shutdown();
    drop(tablet);
    wait("the tablet is off", || laptop.devices().iter().all(|d| !d.online));
    laptop.rename_device(&tid, "Sofa-Tablet").unwrap();
    assert!(laptop.devices().iter().any(|d| d.name == "Sofa-Tablet"));
    // Its news stays known while it is off.
    assert!(laptop.nows().iter().any(|(id, _)| *id == tid));
    let tablet = engine(&rt, "Küchen-Tablet");
    let te = tablet.events().unwrap();
    let name = event(&te, "renamed after coming back", |e| match e {
        Event::Renamed { name, .. } => Some(name),
        _ => None,
    });
    assert_eq!(name, "Sofa-Tablet");
    wait("the laptop still shows the given name", || laptop.devices().iter().any(|d| d.name == "Sofa-Tablet" && d.online));
    std::thread::sleep(Duration::from_millis(500));
    assert!(laptop.devices().iter().any(|d| d.name == "Sofa-Tablet"), "the old name it connected with doesn't come back");
}

/// A device that never told its news is older: "Dort öffnen" opens the notebook there as 0.53 did.
#[test]
fn an_older_device_gets_the_notebook_opened() {
    let (ra, rb) = (root("a"), root("b"));
    let a = engine(&ra, "Laptop");
    let b = engine(&rb, "Tablet");
    let be = b.events().unwrap();
    pair(&a, &b);
    a.open_at(&b.node_id(), "nb", "s1", [0.0; 4], 0.0).unwrap();
    let nb = event(&be, "open", |e| match e {
        Event::OpenRequest { notebook, .. } => Some(notebook),
        Event::OpenAt { .. } => panic!("b never told its news: it is treated as older"),
        _ => None,
    });
    assert_eq!(nb, "nb");
}

fn line(y: f32) -> Vec<InkPoint> {
    (0..6).map(|i| InkPoint { x: 10.0 + i as f32 * 4.0, y, pressure: 0.5, t_ms: i * 8 }).collect()
}

#[test]
fn changes_waiting_for_a_device_that_is_off_are_counted() {
    let (ra, rb) = (root("wa"), root("wb"));
    let a = engine(&ra, "Laptop");
    let mut b = engine(&rb, "Tablet");
    pair(&a, &b);
    let lib = Library::open(&ra).unwrap();
    let nb = lib.create_notebook("Analysis").unwrap();
    let (_, s1) = nb.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
    let (_, s2) = nb.add_sheet(None, 1, &SheetSpec::a4(Background::Grid)).unwrap();
    lib.save_notebook(&nb).unwrap();
    a.notify_local_change(&nb.id());
    let bid = b.node_id();
    wait("synced: nothing waits", || {
        Library::open(&rb).ok().and_then(|l| l.load_notebook(&nb.id()).ok()).is_some_and(|n| n.sheet_count() == 2) && a.waiting().iter().any(|(id, n)| *id == bid && *n == 0)
    });
    b.shutdown();
    drop(b);
    wait("b is off", || a.devices().iter().all(|d| !d.online));
    // Two pages written while it is off: two changes wait.
    for s in [&s1, &s2] {
        let sheet = lib.load_sheet(&nb.id(), s).unwrap();
        sheet.add_stroke(Brush::default(), &line(30.0)).unwrap();
        lib.save_sheet(&nb.id(), s, &sheet).unwrap();
    }
    let n = a.waiting().into_iter().find(|(id, _)| *id == bid).map(|(_, n)| n);
    assert_eq!(n, Some(2), "two pages changed since it went");
    // Back: nothing waits any more.
    let _b = engine(&rb, "Tablet");
    wait("caught up", || a.waiting().iter().any(|(id, n)| *id == bid && *n == 0));
}

#[test]
fn none_of_it_reaches_a_guest() {
    let (ro, rg, rt) = (root("owner"), root("guest"), root("own"));
    let owner = engine(&ro, "Laptop");
    let own = engine(&rt, "Tablet");
    pair(&owner, &own);
    let lib = Library::open(&ro).unwrap();
    let nb = lib.create_notebook("Mathe").unwrap();
    nb.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
    lib.save_notebook(&nb).unwrap();
    let guest = engine(&rg, "Gast");
    guest.set_open("app", &[nb.id()]);
    let ge = guest.events().unwrap();
    guest.join(&owner.create_invite(&nb.id(), Role::ReadWrite, 0).unwrap()).unwrap();
    wait("the guest is connected", || guest.joined().iter().any(|j| j.online));
    owner.set_now(&now_at(&nb.id(), 1)).unwrap();
    owner.settings_put("laptop", &mine(&[("paper", "dots")])).unwrap();
    owner.settings_put("laptop", &mine(&[("paper", "lines")])).unwrap();
    owner.send_copied(&Copied { text: "geheim".into(), ..Copied::default() }).unwrap();
    none_of(&ge, "a guest hears nothing of it", |e| matches!(e, Event::Now { .. } | Event::Settings | Event::Copied { .. } | Event::Knock { .. } | Event::Renamed { .. } | Event::OpenAt { .. } | Event::Together { .. }));
    assert!(guest.nows().is_empty());
    // A guest can't be knocked at or renamed (it isn't an own device).
    let gid = guest.node_id();
    assert!(owner.knock(&gid).is_err());
    assert!(owner.rename_device(&gid, "x").is_err());
}
