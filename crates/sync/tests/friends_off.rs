//! A n0te without friends (core `friends::enabled`): the engine has none, whatever lies on the
//! disk, and leaves that as it is. (A test program of its own: the switch counts for the process.)

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use n0te_sync::{Engine, EngineOptions, FriendsOptions};

fn engine(root: &Path) -> Engine {
    let mut o = EngineOptions::new("Laptop");
    o.local_only = true;
    Engine::start(root, o).unwrap()
}

fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = f.path();
        if p.is_dir() { out.extend(files(&p)) } else { out.insert(p.display().to_string(), std::fs::read(&p).unwrap()); }
    }
    out
}

/// The switch counts for the whole process: one test at a time.
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn until(what: &str, mut f: impl FnMut() -> bool) {
    let end = std::time::Instant::now() + Duration::from_secs(30);
    while !f() {
        assert!(std::time::Instant::now() < end, "waited too long: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// An own device that has friends hands them to its others. One without friends takes nothing,
/// and the two sync their notebooks as ever.
#[test]
fn an_own_device_without_friends_is_not_given_any() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let root = |n: &str| std::env::temp_dir().join(format!("n0te-sync-friends-off-{n}-{}-{}", std::process::id(), n0te_core::ids::new_id(9)));
    let (here, there) = (root("with"), root("without"));
    let with = engine(&here);
    with.friends_start("Mia", 0xFF3B7DD8).unwrap();
    // (Off only while this one starts: its engine keeps that for as long as it runs.)
    n0te_core::friends::keep_off(true);
    let without = engine(&there);
    n0te_core::friends::keep_off(false);
    without.accept_pair(&with.pair_code().unwrap()).unwrap();
    until("both online", || with.devices().iter().any(|d| d.online) && without.devices().iter().any(|d| d.online));
    without.friends_awake(true);
    without.network_change();
    std::thread::sleep(Duration::from_secs(3));
    assert!(!there.join("sync/friends").exists(), "nothing was taken");
    assert!(!without.friends().ready);
    assert_eq!(with.friends().me.devices.len(), 1);
    drop(without);

    // The same device with friends gets them, so the wait above was no empty one.
    let without = engine(&there);
    until("now it has them", || without.friends().ready);
    drop((with, without));
    for r in [here, there] {
        let _ = std::fs::remove_dir_all(r);
    }
}

#[test]
fn without_friends_the_engine_has_none_and_keeps_what_was_there() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let root = std::env::temp_dir().join(format!("n0te-sync-friends-off-{}-{}", std::process::id(), n0te_core::ids::new_id(9)));
    let mut e = engine(&root);
    e.friends_start("Mia", 0xFF3B7DD8).unwrap();
    assert!(e.friends().ready);
    e.shutdown();
    drop(e);
    let dir = root.join("sync/friends");
    let before = files(&dir);
    assert!(!before.is_empty());

    n0te_core::friends::keep_off(true);
    let mut e = engine(&root);
    let o = e.friends();
    assert!(!o.ready && o.trouble.is_empty() && o.friends.is_empty());
    assert!(e.friends_code().is_err());
    assert!(e.friends_start("Jonas", 0).is_err());
    e.friends_awake(true);
    e.network_change();
    std::thread::sleep(Duration::from_millis(500));
    e.shutdown();
    drop(e);
    // The look while the app is closed (Android) asks nobody and wants no next one.
    let r = n0te_sync::friends_alone(&root, &FriendsOptions::default(), Duration::from_secs(1));
    assert_eq!((r.again, r.waiting, r.news.len()), (0, 0, 0));
    assert_eq!(files(&dir), before, "the disk is as it was");

    // A version with friends again has them all.
    n0te_core::friends::keep_off(false);
    let mut e = engine(&root);
    assert!(e.friends().ready);
    assert!(e.friends_code().is_ok());
    e.shutdown();
    drop(e);
    let _ = std::fs::remove_dir_all(&root);
}

/// Sync rests with an own device while the user is asked whether it was rightly taken off. Without
/// friends nobody would ask: it syncs as ever.
#[test]
fn without_friends_sync_rests_with_nobody() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let root = |n: &str| std::env::temp_dir().join(format!("n0te-sync-friends-off-{n}-{}-{}", std::process::id(), n0te_core::ids::new_id(9)));
    let (here, there) = (root("rests"), root("other"));
    let (a, b) = (engine(&here), engine(&there));
    b.accept_pair(&a.pair_code().unwrap()).unwrap();
    let online = |a: &Engine, b: &Engine| a.devices().iter().any(|d| d.online) && b.devices().iter().any(|d| d.online);
    until("both online", || online(&a, &b));
    let node = b.node_id();
    drop(a);
    std::fs::write(here.join("sync/friends-paused.json"), format!(r#"{{"devices":{{"{node}":{{"id":"x","name":"Tablet"}}}}}}"#)).unwrap();
    let a = engine(&here);
    assert_eq!(a.friends().paused.len(), 1);
    std::thread::sleep(Duration::from_secs(3));
    assert!(!online(&a, &b) && a.devices().len() == 1, "the pairing is there, and rests");
    drop(a);

    n0te_core::friends::keep_off(true);
    let a = engine(&here);
    n0te_core::friends::keep_off(false);
    assert!(a.friends().paused.is_empty());
    until("it syncs", || online(&a, &b));
    drop((a, b));
    for r in [here, there] {
        let _ = std::fs::remove_dir_all(r);
    }
}
