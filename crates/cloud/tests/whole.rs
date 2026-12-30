//! Everything of a device in the cloud and back: what comes, what never may, and that nothing is
//! lost when it is interrupted.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use n0te_cloud::backend::{Backend, Mem};
use n0te_cloud::crypto::Key;
use n0te_cloud::manager::Factory;
use n0te_cloud::repo::{Repo, whole};
use n0te_cloud::{Cloud, Error};
use n0te_core::ink::{Brush, InkPoint};
use n0te_core::notebook::{Background, SheetSpec};
use n0te_core::store::Library;
use serde_json::{Value, json};

const T0: u64 = 1_800_000_000;
const DAY: u64 = 86_400;

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn tmp(tag: &str) -> Dir {
    n0te_platform::paths::keep_apart(&std::env::temp_dir().join(format!("n0te-cloud-tests-{}", std::process::id())));
    Dir(std::env::temp_dir().join(format!("n0te-whole-{tag}-{}", n0te_cloud::crypto::random_token(8))))
}

fn put(root: &Path, path: &str, data: &[u8]) {
    let p = root.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, data).unwrap();
}

fn get(root: &Path, path: &str) -> Option<Vec<u8>> {
    std::fs::read(root.join(path)).ok()
}

/// A device that was used: pairings, friends, trash, a long video, web marks.
fn used(d: &Dir) -> (PathBuf, PathBuf, whole::Setup, Vec<u8>) {
    let (root, marks) = (d.0.join("library"), d.0.join("webmarks"));
    Library::open(&root).unwrap();
    put(&root, "device.key", &[7; 32]);
    put(&root, "sync/devices.json", b"[\"laptop\"]");
    put(&root, "sync/joined.json", b"[\"shared\"]");
    put(&root, "sync/empty.json", b"");
    put(&root, "sync/synced.json", b"passing");
    put(&root, "sync/friends/person/me.bin", b"me");
    put(&root, "sync/friends/person/lock", b"");
    put(&root, "trash/abc-1/sheets/x.loro", b"gone page");
    put(&root, "changes/abc", b"17");
    put(&marks, "../thumbs/x.png", b"cover");
    let video: Vec<u8> = (0..20_000_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
    put(&root, &format!("blobs/{}", "ab".repeat(32)), &video);
    put(&root, "blobs/half.tmp", b"no");
    put(&marks, "nb/page.json", b"marks");
    let setup = whole::Setup { model: "Tab".into(), dirs: [("webmarks".to_string(), marks.clone())].into() };
    (root, marks, setup, video)
}

fn repo(mem: &Arc<Mem>, key: &Key, device: &str, root: &Path) -> Repo {
    Repo::new(mem.clone() as Arc<dyn Backend>, key.clone(), "v", device, device, &root.join("cloud").join("vaults"))
}

#[test]
fn everything_comes_back_but_the_writers_ids() {
    let (mem, key) = (Arc::new(Mem::new()), Key::generate());
    let (a, b) = (tmp("a"), tmp("b"));
    let (root, _, setup, video) = used(&a);
    let lib = Library::open(&root).unwrap();
    let r = repo(&mem, &key, "old", &root);
    assert!(r.push_whole(&lib, &setup, true, T0, &|| true).unwrap());
    let puts = mem.put_count.load(Ordering::Relaxed);
    assert!(!r.push_whole(&lib, &setup, true, T0, &|| true).unwrap(), "nothing changed");
    // A pairing more: its piece and the list, not the video again; the old piece goes.
    put(&root, "sync/devices.json", b"[\"laptop\",\"phone\"]");
    let files = mem.paths().len();
    assert!(r.push_whole(&lib, &setup, true, T0, &|| true).unwrap());
    assert_eq!(mem.put_count.load(Ordering::Relaxed) - puts, 2);
    assert_eq!(mem.paths().len(), files);
    // Nothing readable, no names.
    assert!(mem.paths().iter().all(|p| p.starts_with("state/old.") && !String::from_utf8_lossy(&mem.raw(p).unwrap()).contains("laptop")));

    let (new, marks) = (b.0.join("library"), b.0.join("webmarks"));
    Library::open(&new).unwrap();
    let ids = |r: &Path| ["device", "device.cloud"].map(|f| get(r, f));
    Library::open_as(&new, "cloud").unwrap();
    let before = ids(&new);
    put(&new, "device.key", &[1; 32]);
    put(&new, "sync/friends/person/other.bin", b"somebody else");
    whole::write_setup(&new, &whole::Setup { model: "Tab".into(), dirs: [("webmarks".to_string(), marks.clone())].into() }).unwrap();
    let r = repo(&mem, &key, "new", &new);
    let w = r.wholes().unwrap();
    assert_eq!((w.len(), w[0].device.as_str(), w[0].model.as_str()), (1, "old", "Tab"));
    assert!(!whole::put_in_place(&new).unwrap(), "nothing waits");
    r.fetch_whole(&new, "old", None, &mut |_, _| {}).unwrap();
    assert_eq!(get(&new, "device.key").unwrap(), [1; 32], "until the next start all is as it was");
    assert!(whole::waiting(&new));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(new.join("cloud/incoming/files/library/device.key")).unwrap().permissions().mode() & 0o777, 0o600);
    }
    assert!(whole::put_in_place(&new).unwrap());
    assert!(!whole::waiting(&new) && !new.join("cloud/incoming").exists());
    assert_eq!(get(&new, "device.key").unwrap(), [7; 32]);
    assert_eq!(get(&new, "sync/devices.json").unwrap(), b"[\"laptop\",\"phone\"]");
    assert_eq!(get(&new, "sync/joined.json").unwrap(), b"[\"shared\"]");
    assert_eq!(get(&new, "sync/empty.json").unwrap(), b"");
    assert_eq!(get(&new, "changes/abc").unwrap(), b"17");
    assert_eq!(get(&new, "trash/abc-1/sheets/x.loro").unwrap(), b"gone page");
    assert!(get(&new, &format!("blobs/{}", "ab".repeat(32))).unwrap() == video);
    assert_eq!(get(&marks, "nb/page.json").unwrap(), b"marks");
    assert_eq!(get(&new, "sync/friends/person/me.bin").unwrap(), b"me");
    for no in ["sync/friends/person/other.bin", "sync/friends/person/lock", "sync/synced.json", "blobs/half.tmp"] {
        assert!(get(&new, no).is_none(), "{no}");
    }
    assert!(before[0].is_some() && ids(&new) == before, "documents never see a writer's id twice");
    assert_ne!(ids(&new)[0], ids(&root)[0]);

    r.drop_whole().unwrap();
    assert!(!mem.paths().is_empty(), "only its own");
    repo(&mem, &key, "old", &root).drop_whole().unwrap();
    assert!(mem.paths().is_empty());
}

#[test]
fn interrupted_it_goes_on() {
    let (mem, key) = (Arc::new(Mem::new()), Key::generate());
    let (a, b) = (tmp("ia"), tmp("ib"));
    let (root, _, setup, video) = used(&a);
    let lib = Library::open(&root).unwrap();
    let r = repo(&mem, &key, "old", &root);
    let left = std::cell::Cell::new(2);
    let go = || left.replace(left.get() - 1) > 0;
    assert!(matches!(r.push_whole(&lib, &setup, true, T0, &go), Err(Error::Cancelled)));
    assert!(r.wholes().unwrap().is_empty(), "no list before everything is there");
    let had = mem.paths();
    assert!(r.push_whole(&lib, &setup, true, T0, &|| true).unwrap());
    assert!(had.iter().all(|p| mem.paths().contains(p)));

    let new = b.0.join("library");
    Library::open(&new).unwrap();
    whole::write_setup(&new, &setup).unwrap();
    let r = repo(&mem, &key, "new", &new);
    // A piece is missing: an error, and nothing takes its place.
    let gone = mem.paths().into_iter().filter(|p| !p.ends_with(".all")).max_by_key(|p| mem.raw(p).unwrap().len()).unwrap();
    let kept = mem.raw(&gone).unwrap();
    mem.delete(&gone).unwrap();
    assert!(r.fetch_whole(&new, "old", None, &mut |_, _| {}).is_err());
    assert!(!whole::waiting(&new) && !whole::put_in_place(&new).unwrap());
    // Damaged: the same.
    mem.tamper(&gone, kept[..kept.len() - 1].to_vec());
    assert!(r.fetch_whole(&new, "old", None, &mut |_, _| {}).is_err());
    mem.tamper(&gone, kept);
    r.fetch_whole(&new, "old", None, &mut |_, _| {}).unwrap();
    // The app ended half way through taking it over: some files are in place already.
    std::fs::rename(new.join("cloud/incoming/files/library/device.key"), new.join("device.key")).unwrap();
    assert!(whole::put_in_place(&new).unwrap());
    assert_eq!(get(&new, "device.key").unwrap(), [7; 32]);
    assert!(get(&new, &format!("blobs/{}", "ab".repeat(32))).unwrap() == video);
}

#[test]
fn what_was_in_the_trash_stays_there() {
    let (mem, key) = (Arc::new(Mem::new()), Key::generate());
    let (a, b) = (tmp("ta"), tmp("tb"));
    let (root, _, setup, _) = used(&a);
    let lib = Library::open(&root).unwrap();
    let (gone, here) = (lib.create_notebook("Weg").unwrap(), lib.create_notebook("Da").unwrap());
    lib.save_notebook(&gone).unwrap();
    lib.save_notebook(&here).unwrap();
    let laptop = tmp("tl");
    let l = Library::open(&laptop.0).unwrap();
    repo(&mem, &key, "old", &root).push(&lib, true, T0).unwrap();
    repo(&mem, &key, "laptop", &laptop.0).pull(&l, true).unwrap();
    repo(&mem, &key, "laptop", &laptop.0).push(&l, true, T0).unwrap();
    lib.trash_notebook(&gone.id()).unwrap();
    // Trashed once and in the library all the same.
    put(&root, &format!("trash/{}-5/x", here.id()), b"old");
    let r = repo(&mem, &key, "old", &root);
    r.push(&lib, true, T0 + 1).unwrap();
    r.push_whole(&lib, &setup, true, T0 + 1, &|| true).unwrap();

    let new = b.0.join("library");
    let n = Library::open(&new).unwrap();
    whole::write_setup(&new, &setup).unwrap();
    let r = repo(&mem, &key, "new", &new);
    r.pull(&n, true).unwrap();
    assert!(n.notebook_ids().unwrap().contains(&gone.id()), "the laptop still has it");
    r.fetch_whole(&new, "old", None, &mut |_, _| {}).unwrap();
    whole::put_in_place(&new).unwrap();
    assert_eq!(n.notebook_ids().unwrap(), vec![here.id()]);
    assert!(n.is_trashed(&gone.id()));
}

fn factory(mem: &Arc<Mem>) -> Factory {
    let mem = mem.clone();
    Arc::new(move |_, _| Ok(mem.clone() as Arc<dyn Backend>))
}

fn cloud(root: &Path, name: &str, mem: &Arc<Mem>, setup: bool) -> Arc<Cloud> {
    if !root.join("cloud/cloud.json").exists() {
        let a = json!({ "accounts": [{ "id": "google-1", "kind": "google", "label": "anna@example.org", "setup": setup,
            "token": { "access": "x", "refresh": "y", "expires": 4_000_000_000u64 } }], "last_version": env!("CARGO_PKG_VERSION") });
        put(root, "cloud/cloud.json", a.to_string().as_bytes());
    }
    Cloud::open(root, name, name, Arc::new(|_| {}), factory(mem)).unwrap()
}

fn cmd(c: &Cloud, args: &[&str]) -> Value {
    c.command(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap()
}

fn account(c: &Cloud) -> Value {
    cmd(c, &["status"])["accounts"][0].clone()
}

#[test]
fn a_reset_tablet_is_the_same_device_again() {
    let mem = Arc::new(Mem::new());
    let (a, b) = (tmp("ma"), tmp("mb"));
    let (root, _, setup, _) = used(&a);
    let lib = Library::open(&root).unwrap();
    let notebook = lib.create_notebook("Analysis").unwrap();
    let (_, sheet) = notebook.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
    lib.save_notebook(&notebook).unwrap();
    let nb = notebook.id();
    let s = lib.load_sheet(&nb, &sheet).unwrap();
    s.add_stroke(Brush::default(), &[InkPoint { x: 1.0, y: 1.0, pressure: 0.5, t_ms: 0 }, InkPoint { x: 5.0, y: 2.0, pressure: 0.5, t_ms: 9 }]).unwrap();
    lib.save_sheet(&nb, &sheet, &s).unwrap();
    let old = cloud(&root, "tablet", &mem, false);
    old.work(T0);
    assert!(!mem.paths().iter().any(|p| p.starts_with("state/")), "not before the app says what there is");
    cmd(&old, &["whole", &serde_json::to_string(&setup).unwrap()]);
    old.work(T0 + 60);
    assert_eq!(account(&old)["last_whole"], T0 + 60, "{}", account(&old));
    // Two days on, something is broken in it: the state of before is still there.
    put(&root, "sync/devices.json", b"broken");
    old.work(T0 + 2 * DAY);
    let of_state = |o: &Value| (o["wholes"][0]["at"].as_u64().unwrap(), o["wholes"][0]["older"][0]["at"].as_u64().unwrap(), o["wholes"][0]["older"].as_array().unwrap().len());
    assert_eq!(of_state(&cmd(&old, &["overview", "google-1"])), (T0 + 2 * DAY, T0 + 60, 1));
    // Protection: sealed again with the rest, nothing left that the old key opens.
    let before: Vec<String> = mem.paths().into_iter().filter(|p| p.starts_with("state/") && !p.ends_with(".all") && !p.ends_with(".old")).collect();
    // A piece of an upload that never finished, by a device that is gone.
    let vault: Value = serde_json::from_slice(&mem.raw("vault.json").unwrap()).unwrap();
    let old_key = serde_json::from_value::<n0te_cloud::repo::VaultFile>(vault).unwrap().plain_key().unwrap();
    mem.tamper("state/lost.aaaa", old_key.seal(b"piece"));
    let code = cmd(&old, &["protect", "google-1", "prepare"])["code"].as_str().unwrap().to_string();
    cmd(&old, &["protect", "google-1", "on"]);
    old.work(T0 + 2 * DAY + 120);
    assert!(!before.iter().any(|p| mem.paths().contains(p)));
    assert!(mem.paths().iter().filter(|p| p.as_str() != "vault.json").all(|p| old_key.open(&mem.raw(p).unwrap()).is_err()));
    old.shutdown();
    drop(old);

    let new = b.0.join("library");
    let marks = b.0.join("webmarks");
    let c = cloud(&new, "fresh", &mem, true);
    cmd(&c, &["whole", &json!({ "model": "Tab", "dirs": { "webmarks": marks } }).to_string()]);
    c.work(T0 + 2 * DAY + 200);
    cmd(&c, &["unlock", "google-1", &code]);
    c.work(T0 + 2 * DAY + 201);
    let o = cmd(&c, &["overview", "google-1"]);
    assert_eq!((o["wholes"][0]["device"].as_str(), o["wholes"][0]["model"].as_str()), (Some("tablet"), Some("Tab")), "{o}");
    assert_eq!(of_state(&o), (T0 + 2 * DAY, T0 + 60, 1), "the new key opens both");
    let no = ["setup", "google-1", "off", "tablet"].map(String::from);
    assert!(c.command(&no).is_err(), "never without the notebooks: its head would lose them");
    assert!(c.command(&["setup", "google-1", "on", "tablet", "x"].map(String::from)).is_err());
    cmd(&c, &["setup", "google-1", "on", "tablet", &(T0 + 60).to_string()]);
    c.work(T0 + 2 * DAY + 202);
    let a = account(&c);
    assert_eq!((a["setup"].as_bool(), a["restart"].as_bool()), (Some(true), Some(true)), "{a}");
    c.work(T0 + 2 * DAY + 9000);
    assert!(!mem.paths().iter().any(|p| p.contains("fresh")), "it never appears under another name");
    c.shutdown();
    drop(c);

    assert!(whole::put_in_place(&new).unwrap());
    let c = cloud(&new, "tablet", &mem, false);
    let a = account(&c);
    assert_eq!((a["setup"].as_bool(), a["restart"].as_bool(), a["sync"].as_bool()), (Some(false), Some(false), Some(true)), "{a}");
    c.work(T0 + 2 * DAY + 9100);
    assert_eq!(get(&new, "device.key").unwrap(), [7; 32]);
    assert_eq!(get(&new, "sync/devices.json").unwrap(), b"[\"laptop\"]");
    assert_eq!(mem.paths().iter().filter(|p| p.starts_with("devices/")).count(), 1);
    let o = cmd(&c, &["overview", "google-1"]);
    assert_eq!(o["notebooks"][&nb], "Analysis", "{o}");
    // Not wanted there: gone, and it stays away.
    cmd(&c, &["set", "google-1", "whole", "off"]);
    c.work(T0 + 2 * DAY + 20_000);
    assert!(!mem.paths().iter().any(|p| p.starts_with("state/")));
    c.shutdown();
}

/// Every piece there is named by a list, and every list has its pieces.
fn tidy(mem: &Arc<Mem>, key: &Key, root: &Path) {
    let all: Vec<String> = mem.paths().into_iter().filter(|p| p.starts_with("state/")).collect();
    let mut read = std::collections::BTreeSet::new();
    for w in repo(mem, key, "look", root).wholes().unwrap() {
        for at in std::iter::once(w.at).chain(w.older.iter().map(|o| o.at)) {
            let d = tmp("tidy");
            let to = d.0.join("library");
            Library::open(&to).unwrap();
            whole::write_setup(&to, &whole::read_setup(root).unwrap()).unwrap();
            let gets = Arc::new(Seen(mem.clone(), Default::default()));
            Repo::new(gets.clone() as Arc<dyn Backend>, key.clone(), "v", "look", "look", &to.join("cloud/vaults")).fetch_whole(&to, &w.device, Some(at), &mut |_, _| {}).unwrap();
            read.extend(gets.1.lock().unwrap().iter().cloned());
        }
    }
    assert_eq!(all, read.into_iter().collect::<Vec<_>>());
}

/// Remembers what was read.
struct Seen(Arc<Mem>, std::sync::Mutex<Vec<String>>);
impl Backend for Seen {
    fn list(&self, dir: &str) -> n0te_cloud::Result<Vec<n0te_cloud::backend::Entry>> {
        self.0.list(dir)
    }
    fn get(&self, path: &str) -> n0te_cloud::Result<Option<Vec<u8>>> {
        self.1.lock().unwrap().push(path.into());
        self.0.get(path)
    }
    fn put(&self, path: &str, data: &[u8]) -> n0te_cloud::Result<()> {
        self.0.put(path, data)
    }
    fn delete(&self, path: &str) -> n0te_cloud::Result<()> {
        self.0.delete(path)
    }
    fn put_new(&self, path: &str, data: &[u8]) -> n0te_cloud::Result<bool> {
        self.0.put_new(path, data)
    }
    fn exists(&self, path: &str) -> n0te_cloud::Result<bool> {
        self.0.exists(path)
    }
    fn quota(&self) -> n0te_cloud::Result<Option<n0te_cloud::backend::Quota>> {
        self.0.quota()
    }
}

#[test]
fn older_states_stay_a_while_and_take_little() {
    let (mem, key) = (Arc::new(Mem::new()), Key::generate());
    let (a, b) = (tmp("oa"), tmp("ob"));
    let (root, _, setup, video) = used(&a);
    whole::write_setup(&root, &setup).unwrap();
    let lib = Library::open(&root).unwrap();
    let mut r = repo(&mem, &key, "old", &root);
    let save = |r: &Repo, at: u64, what: &str| {
        put(&root, "sync/devices.json", what.as_bytes());
        assert!(r.push_whole(&lib, &setup, true, at, &|| true).unwrap());
    };
    for d in 0..20 {
        save(&r, T0 + d * DAY, &format!("day {d}"));
        save(&r, T0 + d * DAY + 3600, &format!("day {d}, later"));
    }
    let w = r.wholes().unwrap().remove(0);
    let days: Vec<u64> = w.older.iter().map(|o| (w.at - o.at) / DAY).collect();
    assert_eq!(w.at, T0 + 19 * DAY + 3600);
    assert!(days.len() == 4 && days[0] == 0 && days[1] == 1 && (2..7).contains(&days[2]) && (7..15).contains(&days[3]), "{days:?}");
    // The video is there once for all of them.
    assert!(mem.total_bytes() < video.len() as u64 * 11 / 10, "{}", mem.total_bytes());
    tidy(&mem, &key, &root);

    // Any of them comes back; one that isn't there any more is an error.
    let new = b.0.join("library");
    Library::open(&new).unwrap();
    whole::write_setup(&new, &setup).unwrap();
    let n = repo(&mem, &key, "new", &new);
    for at in w.older.iter().map(|o| o.at).chain([w.at]) {
        n.fetch_whole(&new, "old", Some(at), &mut |_, _| {}).unwrap();
        let day = (at - T0) / DAY;
        let is = String::from_utf8(get(&new, "cloud/incoming/files/library/sync/devices.json").unwrap()).unwrap();
        assert!(is.starts_with(&format!("day {day}")), "{is} for {day}");
    }
    assert!(n.fetch_whole(&new, "old", Some(T0 + 5), &mut |_, _| {}).is_err());

    // A reset device that came back from an older one: what was the newest stays for a week.
    std::fs::remove_file(root.join("cloud/vaults/v.whole")).unwrap();
    let (last, t) = (w.at, T0 + 19 * DAY + 7200);
    for h in 0..5 {
        save(&r, t + h * 3600, &format!("back {h}"));
    }
    assert!(r.wholes().unwrap()[0].older.iter().any(|o| o.at == last));
    save(&r, t + 8 * DAY, "a week later");
    assert!(!r.wholes().unwrap()[0].older.iter().any(|o| o.at == last && t + 8 * DAY - o.at < 7 * DAY));
    tidy(&mem, &key, &root);

    // A long video that is deleted doesn't stay in the older states for ever.
    r.older_max = 10_000_000;
    std::fs::remove_file(root.join("blobs").join("ab".repeat(32))).unwrap();
    save(&r, t + 9 * DAY, "without the video");
    assert!(mem.total_bytes() < 1_000_000, "{}", mem.total_bytes());
    assert_eq!(r.wholes().unwrap()[0].older, []);
    tidy(&mem, &key, &root);
    save(&r, t + 10 * DAY, "on");
    assert_eq!(r.wholes().unwrap()[0].older.len(), 1);

    // Not wanted: all of them go.
    r.drop_whole().unwrap();
    assert_eq!(mem.paths(), Vec::<String>::new());
}

#[test]
fn a_damaged_state_stands_in_nobodys_way() {
    let (mem, key) = (Arc::new(Mem::new()), Key::generate());
    let (a, b) = (tmp("da"), tmp("db"));
    let (root, _, setup, _) = used(&a);
    whole::write_setup(&root, &setup).unwrap();
    let lib = Library::open(&root).unwrap();
    let r = repo(&mem, &key, "old", &root);
    let save = |at: u64, what: &str| {
        put(&root, "sync/devices.json", what.as_bytes());
        assert!(r.push_whole(&lib, &setup, true, at, &|| true).unwrap());
    };
    for d in 0..4 {
        save(T0 + d * DAY, &format!("day {d}"));
    }
    // As 1.0.0-alpha.3 left its memory and its list: read, and gone on with.
    let memo = root.join("cloud/vaults/v.whole");
    let mut m: Value = serde_json::from_slice(&std::fs::read(&memo).unwrap()).unwrap();
    for k in ["old", "back"] {
        assert!(m.as_object_mut().unwrap().remove(k).is_some());
    }
    std::fs::write(&memo, m.to_string()).unwrap();
    let states = || r.wholes().unwrap().remove(0);
    let older = states().older.len();
    assert_eq!(older, 2);
    // An older list is damaged: the others are there, and it goes with the next upload.
    let bad = format!("state/old.{}.old", states().older[0].at);
    mem.tamper(&bad, b"rubbish".to_vec());
    assert_eq!(states().older.len(), older - 1);
    save(T0 + 4 * DAY, "day 4");
    assert!(mem.raw(&bad).is_none());
    tidy(&mem, &key, &root);
    // The newest is: the one before stands for the device.
    let (before, all) = (states().older[0].at, mem.raw("state/old.all").unwrap());
    mem.tamper("state/old.all", b"rubbish".to_vec());
    assert_eq!(states().at, before);
    let new = b.0.join("library");
    Library::open(&new).unwrap();
    whole::write_setup(&new, &setup).unwrap();
    let n = repo(&mem, &key, "new", &new);
    n.fetch_whole(&new, "old", None, &mut |_, _| {}).unwrap();
    assert!(whole::waiting(&new));
    mem.tamper("state/old.all", all);
    // Out of reach isn't damaged: never "there is nothing".
    mem.fail_gets_every.store(1, Ordering::Relaxed);
    assert!(n.wholes().is_err() && n.overview().is_err());
}

#[test]
fn a_line_that_keeps_breaking_gets_there() {
    let (mem, key) = (Arc::new(Mem::new()), Key::generate());
    let (a, b) = (tmp("la"), tmp("lb"));
    let (root, _, setup, _) = used(&a);
    // 60 MB in one file: 8 pieces.
    let video: Vec<u8> = (0..60_000_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 11) as u8).collect();
    let name = format!("blobs/{}", "cd".repeat(32));
    put(&root, &name, &video);
    let lib = Library::open(&root).unwrap();
    let r = repo(&mem, &key, "old", &root);
    let tries = |mut f: Box<dyn FnMut() -> bool + '_>| (1..200).find(|_| f()).expect("gets there");
    mem.fail_puts_every.store(2, Ordering::Relaxed);
    let n = tries(Box::new(|| r.push_whole(&lib, &setup, true, T0, &|| true).is_ok()));
    mem.fail_puts_every.store(0, Ordering::Relaxed);
    assert!(n > 5, "{n}");
    assert_eq!(mem.put_count.load(Ordering::Relaxed) as usize, mem.paths().len(), "nothing twice");

    let new = b.0.join("library");
    Library::open(&new).unwrap();
    whole::write_setup(&new, &setup).unwrap();
    let r = repo(&mem, &key, "new", &new);
    // Each try gets the list and one piece: the long file has to go on where it was.
    mem.fail_gets_every.store(3, Ordering::Relaxed);
    let (mut most, mut all) = (0, 0);
    let before = mem.get_count.load(Ordering::Relaxed);
    let n = tries(Box::new(|| r.fetch_whole(&new, "old", None, &mut |done, of| {
        assert!(done <= of);
        (most, all) = (most.max(done), of);
    }).is_ok()));
    mem.fail_gets_every.store(0, Ordering::Relaxed);
    assert_eq!(most, all);
    let (gets, pieces) = ((mem.get_count.load(Ordering::Relaxed) - before) as usize, mem.paths().len() - 1);
    assert!(n > 5 && gets <= 2 * n + 2 * pieces, "{n} tries, {gets} reads for {pieces} pieces");
    whole::put_in_place(&new).unwrap();
    assert!(get(&new, &name).unwrap() == video);
}

#[test]
fn a_full_cloud_keeps_what_it_has() {
    let (mem, key) = (Arc::new(Mem::new()), Key::generate());
    let a = tmp("fa");
    let (root, _, setup, _) = used(&a);
    whole::write_setup(&root, &setup).unwrap();
    let lib = Library::open(&root).unwrap();
    let r = repo(&mem, &key, "old", &root);
    let blob = |c: &str, n: usize, x: u8| put(&root, &format!("blobs/{}", c.repeat(32)), &(0..n).map(|i| ((i * 7919) >> 5) as u8 ^ x).collect::<Vec<_>>());
    blob("01", 3_000_000, 1);
    let save = |at: u64| r.push_whole(&lib, &setup, true, at, &|| true);
    save(T0).unwrap();
    std::fs::remove_file(root.join("blobs").join("01".repeat(32))).unwrap();
    save(T0 + DAY).unwrap();
    assert_eq!(r.wholes().unwrap()[0].older.len(), 1);
    // No room for the next state: the older one makes room.
    mem.room.store(mem.total_bytes() + 1_000_000, Ordering::Relaxed);
    blob("02", 3_000_000, 2);
    save(T0 + 2 * DAY).unwrap();
    let w = r.wholes().unwrap().remove(0);
    // (What was the newest until then stays: it takes next to nothing.)
    assert_eq!((w.at, w.older.iter().map(|o| o.at).collect::<Vec<_>>()), (T0 + 2 * DAY, vec![T0 + DAY]));
    tidy(&mem, &key, &root);
    // None at all: said so, the last state stays whole, and with room it goes on.
    blob("03", 9_000_000, 3);
    mem.room.store(mem.total_bytes() + 1_000_000, Ordering::Relaxed);
    assert!(matches!(save(T0 + 3 * DAY), Err(Error::Full(_))));
    assert_eq!(r.wholes().unwrap()[0].at, T0 + 2 * DAY);
    mem.room.store(0, Ordering::Relaxed);
    save(T0 + 3 * DAY).unwrap();
    assert_eq!(r.wholes().unwrap()[0].at, T0 + 3 * DAY);
    tidy(&mem, &key, &root);
}

#[test]
fn a_full_cloud_takes_notebooks_before_older_states() {
    let mem = Arc::new(Mem::new());
    let a = tmp("fm");
    let (root, _, setup, _) = used(&a);
    let lib = Library::open(&root).unwrap();
    let c = cloud(&root, "tablet", &mem, false);
    cmd(&c, &["whole", &serde_json::to_string(&setup).unwrap()]);
    c.work(T0);
    let video = root.join("blobs").join("ab".repeat(32));
    std::fs::remove_file(&video).unwrap();
    c.work(T0 + DAY);
    assert_eq!(cmd(&c, &["overview", "google-1"])["wholes"][0]["older"].as_array().unwrap().len(), 1);
    mem.room.store(mem.total_bytes() + 10, Ordering::Relaxed);
    let nb = lib.create_notebook("Neu").unwrap();
    lib.save_notebook(&nb).unwrap();
    c.note_change();
    cmd(&c, &["sync-now", "google-1"]);
    c.work(T0 + DAY + 60);
    assert_eq!(cmd(&c, &["overview", "google-1"])["notebooks"][&nb.id()], "Neu", "{}", account(&c));
    c.shutdown();
}

/// What the libraries show ("vor 3 Tagen"): when somebody wrote, not when it was loaded.
#[test]
fn notebooks_come_with_the_time_they_were_written() {
    use std::time::{Duration, SystemTime, UNIX_EPOCH};
    let (mem, key) = (Arc::new(Mem::new()), Key::generate());
    let (a, b, c, d) = (tmp("wa"), tmp("wb"), tmp("wc"), tmp("wd"));
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let ago = |s: u64| (now - s) * 1000 + 123;
    let lib = Library::open(&a.0).unwrap();
    let nb = lib.create_notebook("Alt").unwrap();
    let (_, s1) = nb.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
    let (_, s2) = nb.add_sheet(None, 1, &SheetSpec::a4(Background::Grid)).unwrap();
    lib.save_notebook(&nb).unwrap();
    let id = nb.id();
    let write = |lib: &Library, s: &str| {
        let sheet = lib.load_sheet(&id, s).unwrap();
        sheet.add_stroke(Brush::default(), &[InkPoint { x: 1.0, y: 1.0, pressure: 0.5, t_ms: 0 }, InkPoint { x: 5.0, y: 2.0, pressure: 0.5, t_ms: 9 }]).unwrap();
        lib.save_sheet(&id, s, &sheet).unwrap();
    };
    write(&lib, &s1);
    write(&lib, &s2);
    let set = |lib: &Library, s: Option<&str>, ms: u64| lib.came(&id, s, Default::default(), ms);
    set(&lib, Some(&s2), ago(5 * DAY));
    set(&lib, Some(&s1), ago(3 * DAY));
    set(&lib, None, ago(9 * DAY));
    let ms = |t: Option<SystemTime>| t.unwrap().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
    let shown = |lib: &Library| (ms(lib.times(&id, None).dir), ms(lib.times(&id, Some(&s1)).file), ms(lib.times(&id, Some(&s2)).file));
    let first = repo(&mem, &key, "a", &a.0);
    first.push(&lib, true, now).unwrap();

    let l2 = Library::open(&b.0).unwrap();
    let second = repo(&mem, &key, "b", &b.0);
    second.pull(&l2, true).unwrap();
    // (Windows sets a folder's time as the others do.)
    assert_eq!(shown(&l2), (ago(3 * DAY), ago(3 * DAY), ago(5 * DAY)));
    // Its own head says the same, uploads nothing new, and the first one hears no news.
    let up = second.push(&l2, true, now + 1).unwrap();
    assert_eq!((up.uploaded, up.head), (0, true));
    assert!(first.pull(&lib, true).unwrap().changed.is_empty());
    assert!(!second.push(&l2, true, now + 2).unwrap().head, "nothing goes round and round");

    // Two devices, one of them further: a third gets the later time, whichever comes first.
    write(&l2, &s1);
    set(&l2, Some(&s1), ago(DAY));
    second.push(&l2, true, now + 3).unwrap();
    let l3 = Library::open(&c.0).unwrap();
    repo(&mem, &key, "c", &c.0).pull(&l3, true).unwrap();
    assert_eq!(shown(&l3), (ago(DAY), ago(DAY), ago(5 * DAY)));
    assert_eq!(l3.load_sheet(&id, &s1).unwrap().len(), 2);
    // Here something was written later than there: this stays the time, and the file counts as changed.
    write(&lib, &s1);
    let t = lib.times(&id, Some(&s1)).file.unwrap();
    first.pull(&lib, true).unwrap();
    assert_eq!(lib.load_sheet(&id, &s1).unwrap().len(), 3);
    let t2 = lib.times(&id, Some(&s1)).file.unwrap();
    assert!(t2 > t && t2 < t + Duration::from_millis(50));

    // Uploaded by 1.0.0-alpha.3, which didn't say when: at the latest at its upload; the device's
    // own `changes/` knows better once it is back.
    let mut head: Value = serde_json::from_slice(&key.open(&mem.raw("devices/b.head").unwrap()).unwrap()).unwrap();
    head["at"] = json!(now - 2 * DAY);
    for n in head["notebooks"].as_object_mut().unwrap().values_mut() {
        n["index"].as_object_mut().unwrap().remove("m").unwrap();
        n["sheets"].as_object_mut().unwrap().values_mut().for_each(|s| drop(s.as_object_mut().unwrap().remove("m").unwrap()));
    }
    mem.tamper("devices/b.head", key.seal(head.to_string().as_bytes()));
    mem.delete("devices/a.head").unwrap();
    put(&b.0, "device.key", &[7; 32]);
    put(&b.0, &format!("changes/{id}"), (ago(6 * DAY) * 1_000_000).to_string().as_bytes());
    whole::write_setup(&b.0, &whole::Setup::default()).unwrap();
    second.push_whole(&l2, &whole::Setup::default(), true, now, &|| true).unwrap();
    let l4 = Library::open(&d.0).unwrap();
    let r = repo(&mem, &key, "d", &d.0);
    r.pull(&l4, true).unwrap();
    let up = (now - 2 * DAY) * 1000;
    assert_eq!(shown(&l4), (up, up, up));
    r.fetch_whole(&d.0, "b", None, &mut |_, _| {}).unwrap();
    whole::put_in_place(&d.0).unwrap();
    assert_eq!(shown(&l4), (ago(6 * DAY), ago(6 * DAY), ago(6 * DAY)));
}

/// The recovery code is offered once after signing in, never where it is on or was turned down.
#[test]
fn the_recovery_code_is_offered_once() {
    let mem = Arc::new(Mem::new());
    let d = tmp("sc");
    let root = d.0.join("library");
    Library::open(&root).unwrap();
    let connect = || {
        let c = Cloud::open(&root, "a", "a", Arc::new(|_| {}), factory(&mem)).unwrap();
        c.connect_folder(d.0.join("drive").to_str().unwrap(), "", "").unwrap();
        c.work(T0);
        c
    };
    let c = connect();
    let id = account(&c)["id"].as_str().unwrap().to_string();
    assert_eq!((account(&c)["suggest_code"].as_bool(), account(&c)["protected"].as_bool()), (Some(true), Some(false)));
    cmd(&c, &["code-later", &id]);
    assert_eq!(account(&c)["suggest_code"], false);
    connect();
    assert_eq!(account(&c)["suggest_code"], false, "connected before");
    // Anew, and switched on: not offered again after switching it off.
    cmd(&c, &["disconnect", &id]);
    c.shutdown();
    let c = connect();
    assert_eq!(account(&c)["suggest_code"], true);
    let id = account(&c)["id"].as_str().unwrap().to_string();
    cmd(&c, &["protect", &id, "prepare"]);
    assert_eq!(account(&c)["suggest_code"], false);
    cmd(&c, &["protect", &id, "cancel"]);
    assert_eq!(account(&c)["suggest_code"], false);
    c.shutdown();
}
