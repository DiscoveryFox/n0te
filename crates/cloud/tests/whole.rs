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
    r.fetch_whole(&new, "old", &mut |_, _| {}).unwrap();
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
    assert!(r.fetch_whole(&new, "old", &mut |_, _| {}).is_err());
    assert!(!whole::waiting(&new) && !whole::put_in_place(&new).unwrap());
    // Damaged: the same.
    mem.tamper(&gone, kept[..kept.len() - 1].to_vec());
    assert!(r.fetch_whole(&new, "old", &mut |_, _| {}).is_err());
    mem.tamper(&gone, kept);
    r.fetch_whole(&new, "old", &mut |_, _| {}).unwrap();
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
    r.fetch_whole(&new, "old", &mut |_, _| {}).unwrap();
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
    // Protection: sealed again with the rest, nothing left that the old key opens.
    let before: Vec<String> = mem.paths().into_iter().filter(|p| p.starts_with("state/") && !p.ends_with(".all")).collect();
    // A piece of an upload that never finished, by a device that is gone.
    let vault: Value = serde_json::from_slice(&mem.raw("vault.json").unwrap()).unwrap();
    let old_key = serde_json::from_value::<n0te_cloud::repo::VaultFile>(vault).unwrap().plain_key().unwrap();
    mem.tamper("state/lost.aaaa", old_key.seal(b"piece"));
    let code = cmd(&old, &["protect", "google-1", "prepare"])["code"].as_str().unwrap().to_string();
    cmd(&old, &["protect", "google-1", "on"]);
    old.work(T0 + 120);
    assert!(!before.iter().any(|p| mem.paths().contains(p)));
    assert!(mem.paths().iter().filter(|p| p.as_str() != "vault.json").all(|p| old_key.open(&mem.raw(p).unwrap()).is_err()));
    old.shutdown();
    drop(old);

    let new = b.0.join("library");
    let marks = b.0.join("webmarks");
    let c = cloud(&new, "fresh", &mem, true);
    cmd(&c, &["whole", &json!({ "model": "Tab", "dirs": { "webmarks": marks } }).to_string()]);
    c.work(T0 + 200);
    cmd(&c, &["unlock", "google-1", &code]);
    c.work(T0 + 201);
    let o = cmd(&c, &["overview", "google-1"]);
    assert_eq!((o["wholes"][0]["device"].as_str(), o["wholes"][0]["model"].as_str()), (Some("tablet"), Some("Tab")), "{o}");
    let no = ["setup", "google-1", "off", "tablet"].map(String::from);
    assert!(c.command(&no).is_err(), "never without the notebooks: its head would lose them");
    cmd(&c, &["setup", "google-1", "on", "tablet"]);
    c.work(T0 + 202);
    let a = account(&c);
    assert_eq!((a["setup"].as_bool(), a["restart"].as_bool()), (Some(true), Some(true)), "{a}");
    c.work(T0 + 9000);
    assert!(!mem.paths().iter().any(|p| p.contains("fresh")), "it never appears under another name");
    c.shutdown();
    drop(c);

    assert!(whole::put_in_place(&new).unwrap());
    let c = cloud(&new, "tablet", &mem, false);
    let a = account(&c);
    assert_eq!((a["setup"].as_bool(), a["restart"].as_bool(), a["sync"].as_bool()), (Some(false), Some(false), Some(true)), "{a}");
    c.work(T0 + 9100);
    assert_eq!(get(&new, "device.key").unwrap(), [7; 32]);
    assert_eq!(mem.paths().iter().filter(|p| p.starts_with("devices/")).count(), 1);
    let o = cmd(&c, &["overview", "google-1"]);
    assert_eq!(o["notebooks"][&nb], "Analysis", "{o}");
    // Not wanted there: gone, and it stays away.
    cmd(&c, &["set", "google-1", "whole", "off"]);
    c.work(T0 + 20_000);
    assert!(!mem.paths().iter().any(|p| p.starts_with("state/")));
    c.shutdown();
}
