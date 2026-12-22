//! The cloud store with real libraries and an in-memory (or folder) backend: devices syncing
//! through it, backups and every way of restoring, faults, damage, garbage collection.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use n0te_cloud::backend::{Backend, Folder, Mem};
use n0te_cloud::crypto::Key;
use n0te_cloud::repo::{self, Repo, RestoreMode};
use n0te_cloud::settings::Retention;
use n0te_core::ink::{Brush, InkPoint};
use n0te_core::notebook::{Background, SheetSpec};
use n0te_core::store::Library;

const T0: u64 = 1_800_000_000;
const D: u64 = 86_400;

/// Test mode may be on on this machine: what the tests log must not get into the user's record.
fn own_log() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| n0te_platform::diag::init(Some(std::env::temp_dir().join(format!("n0te-test-log-{}", std::process::id()))), "test"));
}

fn tmp(tag: &str) -> PathBuf {
    own_log();
    std::env::temp_dir().join(format!("n0te-cloudtest-{tag}-{}", n0te_cloud::crypto::random_token(8)))
}

struct Dev {
    root: PathBuf,
    lib: Library,
    repo: Repo,
}

impl Drop for Dev {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn dev(name: &str, backend: Arc<dyn Backend>, key: &Key, vault: &str) -> Dev {
    let root = tmp(name);
    let lib = Library::open(&root).unwrap();
    let repo = Repo::new(backend, key.clone(), vault, name, name, &root.join("cloud"));
    Dev { root, lib, repo }
}

fn line(y: f32) -> Vec<InkPoint> {
    (0..8).map(|i| InkPoint { x: i as f32 * 3.0, y, pressure: 0.5, t_ms: i }).collect()
}

/// A notebook with `pages` pages and a stroke on each.
fn notebook(lib: &Library, title: &str, pages: usize) -> (String, Vec<String>) {
    let nb = lib.create_notebook(title).unwrap();
    let mut sheets = Vec::new();
    for i in 0..pages {
        let (_, s) = nb.add_sheet(None, i, &SheetSpec::a4(Background::Grid)).unwrap();
        sheets.push(s);
    }
    lib.save_notebook(&nb).unwrap();
    for s in &sheets {
        let sh = lib.load_sheet(&nb.id(), s).unwrap();
        sh.add_stroke(Brush::default(), &line(10.0)).unwrap();
        lib.save_sheet(&nb.id(), s, &sh).unwrap();
    }
    (nb.id(), sheets)
}

fn draw(lib: &Library, nb: &str, sheet: &str, y: f32) {
    let sh = lib.load_sheet(nb, sheet).unwrap();
    sh.add_stroke(Brush::default(), &line(y)).unwrap();
    lib.save_sheet(nb, sheet, &sh).unwrap();
}

/// What a library holds, comparable across devices: per notebook its title, page order and
/// each page's strokes (ids and points).
fn contents(lib: &Library) -> BTreeMap<String, (String, Vec<String>, BTreeMap<String, Vec<(String, usize)>>)> {
    let mut out = BTreeMap::new();
    for id in lib.notebook_ids().unwrap() {
        if lib.is_trashed(&id) {
            continue;
        }
        let nb = lib.load_notebook(&id).unwrap();
        let order = nb.sheet_order();
        let mut sheets = BTreeMap::new();
        for s in &order {
            let sh = lib.load_sheet(&id, s).unwrap();
            let mut strokes: Vec<(String, usize)> = sh.strokes().into_iter().map(|st| (st.id, st.points.len())).collect();
            strokes.sort();
            sheets.insert(s.clone(), strokes);
        }
        out.insert(id, (nb.title(), order, sheets));
    }
    out
}

fn vault(backend: &dyn Backend) -> (Key, String) {
    let (vf, key, code) = repo::create_vault(backend, true, T0).unwrap().unwrap();
    assert!(code.is_some());
    (key, vf.id)
}

#[test]
fn two_devices_sync_through_the_cloud_and_edits_on_both_merge() {
    let mem = Arc::new(Mem::new());
    let (key, v) = vault(&*mem);
    let a = dev("laptop", mem.clone(), &key, &v);
    let b = dev("tablet", mem.clone(), &key, &v);

    let (nb, sheets) = notebook(&a.lib, "Analysis", 3);
    let r = a.repo.push(&a.lib, true, T0).unwrap();
    assert!(r.head && r.uploaded >= 4, "{r:?}");
    let pulled = b.repo.pull(&b.lib, true).unwrap();
    assert!(pulled.errors.is_empty(), "{:?}", pulled.errors);
    assert_eq!(pulled.changed.len(), 1);
    assert!(pulled.changed[0].index && pulled.changed[0].sheets.len() == 3);
    assert_eq!(contents(&a.lib), contents(&b.lib));

    // Both edit the same page while apart; both changes survive.
    draw(&a.lib, &nb, &sheets[0], 50.0);
    draw(&b.lib, &nb, &sheets[0], 80.0);
    let nbb = b.lib.load_notebook(&nb).unwrap();
    nbb.set_title("Analysis I").unwrap();
    b.lib.save_notebook(&nbb).unwrap();
    a.repo.push(&a.lib, true, T0 + 60).unwrap();
    b.repo.push(&b.lib, true, T0 + 61).unwrap();
    a.repo.pull(&a.lib, true).unwrap();
    b.repo.pull(&b.lib, true).unwrap();
    assert_eq!(contents(&a.lib), contents(&b.lib));
    let c = contents(&a.lib);
    assert_eq!(c[&nb].0, "Analysis I");
    assert_eq!(c[&nb].2[&sheets[0]].len(), 3, "the first stroke and one from each device");
}

#[test]
fn nothing_is_uploaded_or_fetched_twice() {
    let mem = Arc::new(Mem::new());
    let (key, v) = vault(&*mem);
    let a = dev("a", mem.clone(), &key, &v);
    let b = dev("b", mem.clone(), &key, &v);
    let (nb, sheets) = notebook(&a.lib, "Physik", 4);
    a.repo.push(&a.lib, true, T0).unwrap();
    let again = a.repo.push(&a.lib, true, T0 + 5).unwrap();
    assert_eq!((again.uploaded, again.head), (0, false), "nothing changed: nothing goes up");

    b.repo.pull(&b.lib, true).unwrap();
    let gets = mem.get_count.load(Ordering::Relaxed);
    let second = b.repo.pull(&b.lib, true).unwrap();
    assert_eq!(second.fetched, 0);
    assert_eq!(mem.get_count.load(Ordering::Relaxed), gets, "an unchanged head isn't even read again");

    // B merged A's documents unchanged: its own head names A's objects, it uploads no copies.
    let r = b.repo.push(&b.lib, true, T0 + 10).unwrap();
    assert_eq!(r.uploaded, 0, "{r:?}");
    assert!(r.head);

    // One page changes: one document goes up.
    draw(&a.lib, &nb, &sheets[2], 40.0);
    let r = a.repo.push(&a.lib, true, T0 + 20).unwrap();
    assert_eq!(r.uploaded, 1, "{r:?}");
    let p = b.repo.pull(&b.lib, true).unwrap();
    assert_eq!(p.fetched, 1);
    assert_eq!(p.changed[0].sheets, vec![sheets[2].clone()]);
    assert!(!p.changed[0].index);
}

#[test]
fn the_provider_sees_nothing_readable() {
    let mem = Arc::new(Mem::new());
    let (key, v) = vault(&*mem);
    let a = dev("a", mem.clone(), &key, &v);
    notebook(&a.lib, "Geheimes Tagebuch", 1);
    let blob = a.lib.put_blob(b"%PDF-1.7 Vorlesung Kryptographie").unwrap();
    let nb = a.lib.load_notebook(&a.lib.notebook_ids().unwrap()[0]).unwrap();
    nb.add_sheet(None, 1, &SheetSpec { pdf: Some((blob.clone(), 0)), ..SheetSpec::a4(Background::Blank) }).unwrap();
    a.lib.save_notebook(&nb).unwrap();
    a.repo.push(&a.lib, true, T0).unwrap();
    a.repo.backup(&a.lib, "Prüfung", true, true, T0 + 1).unwrap();
    for p in mem.paths() {
        let raw = mem.raw(&p).unwrap();
        let text = String::from_utf8_lossy(&raw);
        for secret in ["Geheimes", "Tagebuch", "Kryptographie", "Prüfung", &blob, &nb.id()] {
            assert!(!text.contains(secret), "{p} shows {secret:?}");
            assert!(!p.contains(secret), "the name {p} shows {secret:?}");
        }
        if p != "vault.json" {
            assert!(key.open(&raw).is_ok(), "{p} is sealed with the vault key");
        }
    }
}

#[test]
fn pdfs_travel_only_when_asked() {
    let mem = Arc::new(Mem::new());
    let (key, v) = vault(&*mem);
    let a = dev("a", mem.clone(), &key, &v);
    let b = dev("b", mem.clone(), &key, &v);
    let c = dev("c", mem.clone(), &key, &v);
    let pdf = vec![7u8; 300_000];
    let blob = a.lib.put_blob(&pdf).unwrap();
    let nb = a.lib.create_notebook("Folien").unwrap();
    nb.add_sheet(None, 0, &SheetSpec { pdf: Some((blob.clone(), 0)), ..SheetSpec::a4(Background::Blank) }).unwrap();
    a.lib.save_notebook(&nb).unwrap();
    a.repo.push(&a.lib, true, T0).unwrap();
    b.repo.pull(&b.lib, true).unwrap();
    assert_eq!(b.lib.blob(&blob).unwrap(), pdf);
    c.repo.pull(&c.lib, false).unwrap();
    assert!(c.lib.blob(&blob).is_err(), "without PDFs: direct sync brings them");
    assert_eq!(c.lib.load_notebook(&nb.id()).unwrap().pdf_blobs(), vec![blob]);
}

#[test]
fn notebooks_trashed_on_a_device_stay_trashed_there() {
    let mem = Arc::new(Mem::new());
    let (key, v) = vault(&*mem);
    let a = dev("a", mem.clone(), &key, &v);
    let b = dev("b", mem.clone(), &key, &v);
    let (nb, sheets) = notebook(&a.lib, "Alt", 1);
    a.repo.push(&a.lib, true, T0).unwrap();
    b.repo.pull(&b.lib, true).unwrap();
    b.lib.trash_notebook(&nb).unwrap();
    draw(&a.lib, &nb, &sheets[0], 30.0);
    a.repo.push(&a.lib, true, T0 + 5).unwrap();
    let r = b.repo.pull(&b.lib, true).unwrap();
    assert!(r.changed.is_empty());
    assert!(contents(&b.lib).is_empty());
    let r = b.repo.push(&b.lib, true, T0 + 6).unwrap();
    assert!(r.head);
    // A keeps it (trash is per device, as with direct sync).
    a.repo.pull(&a.lib, true).unwrap();
    assert_eq!(contents(&a.lib).len(), 1);
}

#[test]
fn a_lost_device_comes_back_from_a_backup() {
    let mem = Arc::new(Mem::new());
    let (key, v) = vault(&*mem);
    let pdf = b"%PDF-1.7 slides".to_vec();
    let before;
    {
        let tablet = dev("tablet", mem.clone(), &key, &v);
        notebook(&tablet.lib, "Analysis", 3);
        let (nb2, _) = notebook(&tablet.lib, "Lineare Algebra", 2);
        let blob = tablet.lib.put_blob(&pdf).unwrap();
        let n = tablet.lib.load_notebook(&nb2).unwrap();
        n.add_sheet(None, 2, &SheetSpec { pdf: Some((blob, 0)), ..SheetSpec::a4(Background::Blank) }).unwrap();
        tablet.lib.save_notebook(&n).unwrap();
        let b = tablet.repo.backup(&tablet.lib, "", false, true, T0).unwrap();
        assert_eq!(b.notebooks.len(), 2);
        assert!(b.bytes > 0);
        before = contents(&tablet.lib);
    } // the tablet is gone (its library deleted)

    // A new device: the vault opens with the recovery code, the backup restores everything.
    let fresh = dev("new-tablet", mem.clone(), &key, &v);
    let list = fresh.repo.backups().unwrap();
    assert_eq!(list.len(), 1);
    assert!(!list[0].mine);
    let rep = fresh.repo.restore(&fresh.lib, &list[0].file, None, RestoreMode::Merge, &fresh.root.join("cloud")).unwrap();
    assert_eq!(rep.notebooks.len(), 2);
    assert_eq!(contents(&fresh.lib), before);
    let nb2 = before.iter().find(|(_, v)| v.0 == "Lineare Algebra").unwrap().0;
    let blob = fresh.lib.load_notebook(nb2).unwrap().pdf_blobs()[0].clone();
    assert_eq!(fresh.lib.blob(&blob).unwrap(), pdf, "the PDF came back too");
}

#[test]
fn a_backup_sets_notebooks_back_on_every_device_after_an_update_broke_them() {
    let mem = Arc::new(Mem::new());
    let (key, v) = vault(&*mem);
    let a = dev("laptop", mem.clone(), &key, &v);
    let b = dev("tablet", mem.clone(), &key, &v);
    let (nb, sheets) = notebook(&a.lib, "Physik", 2);
    a.repo.push(&a.lib, true, T0).unwrap();
    b.repo.pull(&b.lib, true).unwrap();
    let good = a.repo.backup(&a.lib, "", false, true, T0 + 10).unwrap();
    let good_state = contents(&a.lib);

    // "An update" wrecks things on the tablet: strokes erased, a page added, the title changed;
    // it reaches the laptop through the cloud.
    let sh = b.lib.load_sheet(&nb, &sheets[0]).unwrap();
    let ids: Vec<String> = sh.strokes().into_iter().map(|s| s.id).collect();
    sh.remove(&ids).unwrap();
    b.lib.save_sheet(&nb, &sheets[0], &sh).unwrap();
    let n = b.lib.load_notebook(&nb).unwrap();
    n.set_title("Ph¥s!k").unwrap();
    n.add_sheet(None, 2, &SheetSpec::a4(Background::Grid)).unwrap();
    b.lib.save_notebook(&n).unwrap();
    drop((sh, n));
    b.repo.push(&b.lib, true, T0 + 20).unwrap();
    a.repo.pull(&a.lib, true).unwrap();
    assert_ne!(contents(&a.lib), good_state);

    // On the laptop: "set back to this backup".
    let rep = a.repo.restore(&a.lib, &good.file, Some(&nb), RestoreMode::Revert, &a.root.join("cloud")).unwrap();
    assert_eq!(rep.notebooks, vec![(nb.clone(), nb.clone())]);
    assert!(!rep.changed.is_empty());
    assert_eq!(contents(&a.lib), good_state);

    // The revert is ordinary edits: the tablet follows through the cloud.
    a.repo.push(&a.lib, true, T0 + 30).unwrap();
    b.repo.pull(&b.lib, true).unwrap();
    assert_eq!(contents(&b.lib), good_state);

    // As a copy instead: a new notebook, the live one untouched.
    let rep = a.repo.restore(&a.lib, &good.file, Some(&nb), RestoreMode::Copy, &a.root.join("cloud")).unwrap();
    let (_, copy) = &rep.notebooks[0];
    assert_ne!(copy, &nb);
    let c = contents(&a.lib);
    assert!(c[copy].0.starts_with("Physik (Backup "), "{}", c[copy].0);
    assert_eq!(c[copy].2.values().map(|s| s.len()).sum::<usize>(), 2);
    assert_eq!(c.len(), 2);
}

#[test]
fn retention_thins_only_this_devices_automatic_backups() {
    let mem = Arc::new(Mem::new());
    let (key, v) = vault(&*mem);
    let a = dev("a", mem.clone(), &key, &v);
    let b = dev("b", mem.clone(), &key, &v);
    let (nb, sheets) = notebook(&a.lib, "N", 1);
    // Hourly backups for 3 days, a manual one, and one from the other device.
    for h in 0..72u64 {
        draw(&a.lib, &nb, &sheets[0], h as f32);
        a.repo.backup(&a.lib, "", false, true, T0 + h * 3600).unwrap();
    }
    a.repo.backup(&a.lib, "vor der Klausur", true, true, T0 + 100).unwrap();
    b.repo.backup(&b.lib, "", false, true, T0 + 200).unwrap();
    let now = T0 + 72 * 3600;
    let short = Retention { hours: 24, days: 7, weeks: 0, months: 0, all: false };
    let deleted = a.repo.thin(&short, now).unwrap();
    let left = a.repo.backups().unwrap();
    assert!(deleted > 30, "{deleted}");
    assert!(left.iter().any(|x| x.manual && x.label == "vor der Klausur"), "manual stays");
    assert!(left.iter().any(|x| !x.mine), "the other device's stays");
    let mine_auto = left.iter().filter(|x| x.mine && !x.manual).count();
    assert!((24..=28).contains(&mine_auto), "a day hourly + a few daily: {mine_auto}");
    assert_eq!(a.repo.thin(&short, now).unwrap(), 0, "thinning again changes nothing");
}

#[test]
fn garbage_collection_keeps_what_heads_and_backups_need() {
    let mem = Arc::new(Mem::new());
    let (key, v) = vault(&*mem);
    let a = dev("a", mem.clone(), &key, &v);
    let (nb, sheets) = notebook(&a.lib, "N", 2);
    let kept = a.repo.backup(&a.lib, "", false, true, T0).unwrap();
    for i in 0..5 {
        draw(&a.lib, &nb, &sheets[0], 100.0 + i as f32);
        a.repo.push(&a.lib, true, T0 + 10 + i).unwrap();
    }
    let objects_before = mem.list("objects").unwrap().len();
    // Too young: nothing goes. Nor if this device's clock runs far ahead of the provider's.
    mem.set_time(T0 + 20);
    assert_eq!(a.repo.gc(T0 + 30, repo::GC_GRACE).unwrap(), 0);
    assert_eq!(a.repo.gc(T0 + 100 * D, repo::GC_GRACE).unwrap(), 0, "a clock far ahead deletes nothing");
    // Days later on the provider's clock (another page written): a first pass only notes the
    // unneeded objects ...
    mem.set_time(T0 + 10 * D);
    draw(&a.lib, &nb, &sheets[1], 300.0);
    a.repo.push(&a.lib, true, T0 + 10 * D).unwrap();
    assert_eq!(a.repo.gc(T0 + 10 * D, repo::GC_GRACE).unwrap(), 0, "the first pass only notes them");
    // ... an hour on, still unneeded: the four in-between versions of the first page go; the
    // backup's stay, and so does the second page's old version (unneeded only for an hour).
    mem.set_time(T0 + 10 * D + 2 * 3600);
    draw(&a.lib, &nb, &sheets[1], 310.0);
    a.repo.push(&a.lib, true, T0 + 10 * D + 2 * 3600).unwrap();
    let deleted = a.repo.gc(T0 + 10 * D + 2 * 3600, repo::GC_GRACE).unwrap();
    assert_eq!(deleted, 4, "objects before: {objects_before}");
    let fresh = dev("fresh", mem.clone(), &key, &v);
    let r = fresh.repo.restore(&fresh.lib, &kept.file, None, RestoreMode::Merge, &fresh.root.join("cloud")).unwrap();
    assert_eq!(r.notebooks.len(), 1, "the backup still restores");
    let p = fresh.repo.pull(&fresh.lib, true).unwrap();
    assert!(p.errors.is_empty(), "the head still pulls: {:?}", p.errors);
    assert_eq!(contents(&fresh.lib), contents(&a.lib));

    // An unreadable head: cleaning up stops (its objects might be among the garbage).
    mem.tamper("devices/zzz.head", b"junk".to_vec());
    assert!(a.repo.gc(T0 + 20 * D, repo::GC_GRACE).is_err());
}

#[test]
fn damage_in_the_cloud_never_reaches_the_library() {
    let mem = Arc::new(Mem::new());
    let (key, v) = vault(&*mem);
    let a = dev("a", mem.clone(), &key, &v);
    let b = dev("b", mem.clone(), &key, &v);
    let (nb, sheets) = notebook(&a.lib, "N", 2);
    a.repo.push(&a.lib, true, T0).unwrap();
    // Damage one page's object (flip a byte) before B reads it.
    let victim = mem.paths().into_iter().filter(|p| p.starts_with("objects/")).last().unwrap();
    let mut raw = mem.raw(&victim).unwrap();
    let mid = raw.len() / 2;
    raw[mid] ^= 0x55;
    mem.tamper(&victim, raw.clone());
    let r = b.repo.pull(&b.lib, true).unwrap();
    assert!(!r.errors.is_empty(), "reported");
    // Swapped for another valid object: the name check catches it.
    let other = mem.paths().into_iter().find(|p| p.starts_with("objects/") && p != &victim).unwrap();
    mem.tamper(&victim, mem.raw(&other).unwrap());
    let r = b.repo.pull(&b.lib, true).unwrap();
    assert!(r.errors.iter().any(|e| e.contains("passt nicht")), "{:?}", r.errors);
    // Repaired (A uploads again after forgetting): B gets everything; the error didn't mark
    // the head as merged.
    a.repo.reset_memory();
    draw(&a.lib, &nb, &sheets[1], 60.0);
    a.repo.push(&a.lib, true, T0 + 9).unwrap();
    let r = b.repo.pull(&b.lib, true).unwrap();
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(contents(&a.lib), contents(&b.lib));
    // A head sealed with another key is refused, not merged.
    let stranger = Key::generate();
    mem.tamper("devices/evil.head", stranger.seal(b"{}"));
    let r = b.repo.pull(&b.lib, true).unwrap();
    assert!(r.errors.iter().any(|e| e.starts_with("evil")), "{:?}", r.errors);
}

#[test]
fn a_flaky_connection_only_delays_things() {
    let mem = Arc::new(Mem::new());
    let (key, v) = vault(&*mem);
    let a = dev("a", mem.clone(), &key, &v);
    let b = dev("b", mem.clone(), &key, &v);
    let (nb, sheets) = notebook(&a.lib, "N", 5);
    mem.fail_puts_every.store(3, Ordering::Relaxed);
    mem.fail_gets_every.store(4, Ordering::Relaxed);
    let mut ok_rounds = 0;
    for round in 0..40u64 {
        if round % 7 == 0 {
            draw(&a.lib, &nb, &sheets[(round as usize / 7) % 5], round as f32);
        }
        let pushed = a.repo.push(&a.lib, true, T0 + round).is_ok();
        let pulled = b.repo.pull(&b.lib, true).map(|r| r.errors.is_empty()).unwrap_or(false);
        if pushed && pulled {
            ok_rounds += 1;
        }
    }
    assert!(ok_rounds > 0);
    mem.fail_puts_every.store(0, Ordering::Relaxed);
    mem.fail_gets_every.store(0, Ordering::Relaxed);
    a.repo.push(&a.lib, true, T0 + 100).unwrap();
    let r = b.repo.pull(&b.lib, true).unwrap();
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(contents(&a.lib), contents(&b.lib));
}

#[test]
fn three_devices_with_random_edits_and_faults_end_up_the_same() {
    let mut seed = 0x5eed_u64;
    let mut rnd = move |n: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    for run in 0..4 {
        let mem = Arc::new(Mem::new());
        let (key, v) = vault(&*mem);
        let devs: Vec<Dev> = (0..3).map(|i| dev(&format!("d{i}"), mem.clone(), &key, &v)).collect();
        let mut notebooks: Vec<String> = Vec::new();
        mem.fail_puts_every.store([0, 5, 7, 11][run], Ordering::Relaxed);
        mem.fail_gets_every.store([0, 6, 0, 13][run], Ordering::Relaxed);
        for step in 0..120u64 {
            let d = &devs[rnd(3) as usize];
            match rnd(10) {
                0 => {
                    let (id, _) = notebook(&d.lib, &format!("NB{step}"), 1 + rnd(3) as usize);
                    notebooks.push(id);
                }
                1..=4 if !notebooks.is_empty() => {
                    let nb = &notebooks[rnd(notebooks.len() as u64) as usize];
                    if let Ok(n) = d.lib.load_notebook(nb) {
                        let order = n.sheet_order();
                        if !order.is_empty() {
                            draw(&d.lib, nb, &order[rnd(order.len() as u64) as usize], step as f32);
                        }
                    }
                }
                5 if !notebooks.is_empty() => {
                    let nb = &notebooks[rnd(notebooks.len() as u64) as usize];
                    if let Ok(n) = d.lib.load_notebook(nb) {
                        if rnd(2) == 0 {
                            n.set_title(&format!("T{step}")).unwrap();
                        } else {
                            n.add_sheet(None, 0, &SheetSpec::a4(Background::Lines)).unwrap();
                        }
                        d.lib.save_notebook(&n).unwrap();
                    }
                }
                6 | 7 => {
                    let _ = d.repo.push(&d.lib, true, T0 + step);
                }
                _ => {
                    let _ = d.repo.pull(&d.lib, true);
                }
            }
        }
        mem.fail_puts_every.store(0, Ordering::Relaxed);
        mem.fail_gets_every.store(0, Ordering::Relaxed);
        for round in 0..2 {
            for d in &devs {
                d.repo.push(&d.lib, true, T0 + 1000 + round).unwrap();
            }
            for d in &devs {
                let r = d.repo.pull(&d.lib, true).unwrap();
                assert!(r.errors.is_empty(), "run {run}: {:?}", r.errors);
            }
        }
        let first = contents(&devs[0].lib);
        assert_eq!(first.len(), notebooks.len(), "run {run}");
        for d in &devs[1..] {
            assert_eq!(contents(&d.lib), first, "run {run}: devices differ");
        }
    }
}

#[test]
fn a_folder_works_like_any_cloud() {
    let dir = tmp("folder-cloud");
    let backend: Arc<dyn Backend> = Arc::new(Folder::new(&dir));
    let (key, v) = vault(&*backend);
    let a = dev("a", backend.clone(), &key, &v);
    let b = dev("b", Arc::new(Folder::new(&dir)), &key, &v);
    let (nb, sheets) = notebook(&a.lib, "Ordner", 2);
    a.repo.push(&a.lib, true, T0).unwrap();
    b.repo.pull(&b.lib, true).unwrap();
    draw(&b.lib, &nb, &sheets[1], 9.0);
    b.repo.push(&b.lib, true, T0 + 1).unwrap();
    a.repo.pull(&a.lib, true).unwrap();
    assert_eq!(contents(&a.lib), contents(&b.lib));
    let bak = a.repo.backup(&a.lib, "", true, true, T0 + 2).unwrap();
    assert!(dir.join("backups").join(&bak.file).is_file());
    assert!(dir.join("vault.json").is_file());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn vaults_open_with_their_recovery_code_only() {
    let mem = Mem::new();
    let (vf, key, code) = repo::create_vault(&mem, true, T0).unwrap().unwrap();
    let code = code.unwrap();
    assert!(vf.protected() && vf.plain_key().is_none());
    assert!(repo::create_vault(&mem, true, T0).unwrap().is_none(), "only one vault per account");
    let probed = repo::probe(&mem).unwrap().unwrap();
    assert_eq!(probed.unlock(&code).unwrap(), key);
    assert_eq!(probed.unlock(&code.to_lowercase().replace('-', "")).unwrap(), key);
    assert!(probed.unlock(&n0te_cloud::crypto::new_recovery_code()).is_err());
    assert!(probed.unlock("nonsense").is_err());
    // Without protection the key is in the vault; with it again, a new code works.
    assert_eq!(repo::set_protection(&mem, &key, false).unwrap(), None);
    assert_eq!(repo::probe(&mem).unwrap().unwrap().plain_key(), Some(key.clone()));
    let code2 = repo::set_protection(&mem, &key, true).unwrap().unwrap();
    let p = repo::probe(&mem).unwrap().unwrap();
    assert!(p.plain_key().is_none());
    assert_eq!(p.unlock(&code2).unwrap(), key);
    assert!(p.unlock(&code).is_err(), "the old code is void");
    assert_eq!(p.id, vf.id, "same vault");
    assert!(repo::set_protection(&mem, &Key::generate(), false).is_err());
    // A vault from a newer n0te is refused.
    mem.put("vault.json", br#"{"format":99,"id":"x","created":0,"key_id":"y"}"#).unwrap();
    assert!(repo::probe(&mem).is_err());
}

#[test]
fn two_devices_making_the_vault_at_once_end_up_with_one() {
    for round in 0..20 {
        let dir = tmp(&format!("race-{round}"));
        let winners: Vec<bool> = std::thread::scope(|s| {
            let hs: Vec<_> = (0..4).map(|_| s.spawn(|| repo::create_vault(&Folder::new(&dir), true, T0).unwrap().is_some())).collect();
            hs.into_iter().map(|h| h.join().unwrap()).collect()
        });
        assert_eq!(winners.iter().filter(|w| **w).count(), 1, "round {round}: exactly one vault");
        let _ = std::fs::remove_dir_all(dir);
    }
    let mem = Mem::new();
    assert!(repo::create_vault(&mem, true, T0).unwrap().is_some());
    assert!(repo::create_vault(&mem, false, T0).unwrap().is_none());
}

#[test]
fn setting_back_also_empties_pages_that_were_blank_in_the_backup() {
    let mem = Arc::new(Mem::new());
    let (key, v) = vault(&*mem);
    let a = dev("a", mem.clone(), &key, &v);
    let nb = a.lib.create_notebook("N").unwrap();
    let (_, written) = nb.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
    let (_, blank) = nb.add_sheet(None, 1, &SheetSpec::a4(Background::Grid)).unwrap();
    a.lib.save_notebook(&nb).unwrap();
    draw(&a.lib, &nb.id(), &written, 10.0);
    assert!(!a.lib.sheet_ids_on_disk(&nb.id()).unwrap().contains(&blank), "never drawn on: no file");
    let b = a.repo.backup(&a.lib, "", false, true, T0).unwrap();
    draw(&a.lib, &nb.id(), &blank, 50.0);
    draw(&a.lib, &nb.id(), &written, 60.0);
    a.repo.restore(&a.lib, &b.file, Some(&nb.id()), RestoreMode::Revert, &a.root.join("cloud")).unwrap();
    assert_eq!(a.lib.load_sheet(&nb.id(), &written).unwrap().len(), 1);
    assert_eq!(a.lib.load_sheet(&nb.id(), &blank).unwrap().len(), 0, "the page blank then is blank again");
}

#[test]
fn a_pdf_imported_again_after_another_device_cleaned_it_up_goes_up_again() {
    let mem = Arc::new(Mem::new());
    let (key, v) = vault(&*mem);
    let a = dev("a", mem.clone(), &key, &v);
    let pdf = b"%PDF-1.7 Skript".to_vec();
    let blob = a.lib.put_blob(&pdf).unwrap();
    let with_pdf = |title: &str| {
        let nb = a.lib.create_notebook(title).unwrap();
        nb.add_sheet(None, 0, &SheetSpec { pdf: Some((blob.clone(), 0)), ..SheetSpec::a4(Background::Blank) }).unwrap();
        a.lib.save_notebook(&nb).unwrap();
        nb.id()
    };
    let first = with_pdf("Skript");
    a.repo.push(&a.lib, true, T0).unwrap();
    let blob_object = key.object_id(&pdf);
    assert!(mem.exists(&format!("objects/{blob_object}")).unwrap());
    // The notebook goes to the trash; days later another device's clean-up takes the PDF.
    a.lib.trash_notebook(&first).unwrap();
    a.repo.push(&a.lib, true, T0 + 10).unwrap();
    mem.delete(&format!("objects/{blob_object}")).unwrap();
    // The same PDF imported again: this device must not trust its memory.
    with_pdf("Skript, neu");
    a.repo.push(&a.lib, true, T0 + 20).unwrap();
    assert!(mem.exists(&format!("objects/{blob_object}")).unwrap(), "uploaded again");
    let b = dev("b", mem.clone(), &key, &v);
    let r = b.repo.pull(&b.lib, true).unwrap();
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(b.lib.blob(&blob).unwrap(), pdf);
}
