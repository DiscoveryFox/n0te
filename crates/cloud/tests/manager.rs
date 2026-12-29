//! The cloud manager as the engine runs it: accounts, the worker's schedule, handing accounts to
//! another device, unlocking with the recovery code, the commands the apps send.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use n0te_cloud::backend::{Backend, Mem};
use n0te_cloud::manager::Factory;
use n0te_cloud::{Cloud, CloudEvent};
use n0te_core::ink::{Brush, InkPoint};
use n0te_core::notebook::{Background, SheetSpec};
use n0te_core::store::Library;
use serde_json::Value;

const T0: u64 = 1_800_000_000;

/// The tests share nothing with the n0te of the person at this computer.
fn keep_apart() {
    n0te_platform::paths::keep_apart(&std::env::temp_dir().join(format!("n0te-cloud-tests-{}", std::process::id())));
}

fn tmp(tag: &str) -> PathBuf {
    keep_apart();
    std::env::temp_dir().join(format!("n0te-cloudmgr-{tag}-{}", n0te_cloud::crypto::random_token(8)))
}

struct Dev {
    root: PathBuf,
    cloud: Arc<Cloud>,
    events: Arc<Mutex<Vec<CloudEvent>>>,
}

impl Drop for Dev {
    fn drop(&mut self) {
        self.cloud.shutdown();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// The vault in memory. A folder account also asks whether the chosen folder itself holds a
/// vault (`Cloud::folder_vault`): here it never does (an empty memory answers that).
fn factory(mem: &Arc<Mem>) -> Factory {
    let mem = mem.clone();
    let empty = Arc::new(Mem::new());
    Arc::new(move |acc, _tokens| Ok(if in_chosen_itself(acc) { empty.clone() } else { mem.clone() } as Arc<dyn Backend>))
}

/// Whether `acc` points at the chosen folder itself (not at the vault in its n0te folder).
fn in_chosen_itself(acc: &n0te_cloud::settings::Account) -> bool {
    acc.kind == n0te_cloud::oauth::Kind::Folder && !acc.chosen.is_empty() && acc.path == acc.chosen && !acc.chosen.ends_with("n0te")
}

/// Real folders on disk (the folder backend), for where a folder's vault is.
fn folders() -> Factory {
    Arc::new(|acc, _tokens| Ok(Arc::new(n0te_cloud::backend::Folder::new(&acc.path)) as Arc<dyn Backend>))
}

fn open(root: &Path, name: &str, mem: &Arc<Mem>) -> (Arc<Cloud>, Arc<Mutex<Vec<CloudEvent>>>) {
    let events = Arc::new(Mutex::new(Vec::new()));
    let e = events.clone();
    let cloud = Cloud::open(root, name, name, Arc::new(move |ev| e.lock().unwrap().push(ev)), factory(mem)).unwrap();
    (cloud, events)
}

fn dev(name: &str, mem: &Arc<Mem>) -> Dev {
    let root = tmp(name);
    let (cloud, events) = open(&root, name, mem);
    Dev { root, cloud, events }
}

fn cmd(c: &Cloud, args: &[&str]) -> n0te_cloud::Result<Value> {
    c.command(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
}

fn account(c: &Cloud) -> Value {
    cmd(c, &["status"]).unwrap()["accounts"][0].clone()
}

/// Switches protection on as the apps do (prepare: the code shown; on: saved, go) and lets the
/// worker seal everything again. Returns the new recovery code.
fn protect(c: &Cloud, id: &str, now: u64) -> String {
    let code = cmd(c, &["protect", id, "prepare"]).unwrap()["code"].as_str().unwrap().to_string();
    cmd(c, &["protect", id, "on"]).unwrap();
    c.work(now);
    let a = cmd(c, &["status"]).unwrap()["accounts"].as_array().unwrap().iter().find(|a| a["id"] == id).cloned().unwrap();
    assert_eq!((a["protected"].as_bool(), a["protecting"].as_str(), a["state"].as_str()), (Some(true), Some(""), Some("ok")), "{a}");
    code
}

fn write_notebook(root: &Path, title: &str) -> (String, String) {
    let lib = Library::open(root).unwrap();
    let nb = lib.create_notebook(title).unwrap();
    let (_, s) = nb.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
    lib.save_notebook(&nb).unwrap();
    let sh = lib.load_sheet(&nb.id(), &s).unwrap();
    sh.add_stroke(Brush::default(), &[InkPoint { x: 1.0, y: 1.0, pressure: 0.5, t_ms: 0 }, InkPoint { x: 5.0, y: 2.0, pressure: 0.5, t_ms: 9 }]).unwrap();
    lib.save_sheet(&nb.id(), &s, &sh).unwrap();
    (nb.id(), s)
}

/// A device that signed in to Google elsewhere (the token is never used: the backend is memory).
fn with_google_account(root: &Path, key: &str, vault: &str) {
    std::fs::create_dir_all(root.join("cloud")).unwrap();
    let a = serde_json::json!({
        "accounts": [{ "id": "google-1", "kind": "google", "label": "anna@example.org",
            "token": { "access": "x", "refresh": "y", "expires": 4_000_000_000u64 }, "vault": vault, "key": key }],
        "last_version": env!("CARGO_PKG_VERSION"),
    });
    std::fs::write(root.join("cloud").join("cloud.json"), a.to_string()).unwrap();
}

#[test]
fn a_folder_account_connects_uploads_and_backs_up_on_its_own() {
    let mem = Arc::new(Mem::new());
    let d = dev("laptop", &mem);
    assert!(!d.cloud.active());
    write_notebook(&d.root, "Analysis");
    let folder = d.root.join("icloud");
    let id = cmd(&d.cloud, &["connect", "folder", folder.to_str().unwrap()]).unwrap()["id"].as_str().unwrap().to_string();
    assert_eq!(id, "folder-1");
    assert!(d.cloud.active());
    assert_eq!(account(&d.cloud)["state"], "connecting");
    d.cloud.work(T0);
    let a = account(&d.cloud);
    assert_eq!(a["state"], "ok", "{a}");
    // Protection is the user's choice (off for a new vault): no code to save.
    assert_eq!(a["protected"], false);
    assert_eq!(a["recovery_unconfirmed"], false);
    assert_eq!(a["protecting"], "");
    assert!(a["last_push"].as_u64().unwrap() >= T0);
    assert_eq!(a["last_backup"], T0, "the first backup comes at once");
    assert_eq!(a["next_backup"], T0 + 24 * 3600);
    assert!(mem.paths().iter().any(|p| p.starts_with("devices/laptop")));
    assert_eq!(cmd(&d.cloud, &["recovery-code", &id]).unwrap()["code"], "");
    assert!(n0te_cloud::repo::probe(&*mem).unwrap().unwrap().plain_key().is_some(), "readable by every n0te version");
    let backups = cmd(&d.cloud, &["backups", &id]).unwrap();
    assert_eq!(backups["backups"].as_array().unwrap().len(), 1);
    assert_eq!(backups["backups"][0]["notebooks"].as_object().unwrap().len(), 1);

    // Nothing to do a minute later: no traffic.
    let puts = mem.put_count.load(Ordering::Relaxed);
    d.cloud.work(T0 + 60);
    assert_eq!(mem.put_count.load(Ordering::Relaxed), puts);
    // A day later: the next backup.
    d.cloud.work(T0 + 24 * 3600 + 5);
    assert_eq!(cmd(&d.cloud, &["backups", &id]).unwrap()["backups"].as_array().unwrap().len(), 2);
    // The settings survive a restart.
    cmd(&d.cloud, &["set", &id, "every_h", "6"]).unwrap();
    cmd(&d.cloud, &["set", &id, "retention", "long"]).unwrap();
    d.cloud.shutdown();
    let (again, _) = open(&d.root, "laptop", &mem);
    let a = account(&again);
    assert_eq!((a["every_h"].as_u64(), a["retention"].as_str()), (Some(6), Some("long")));
    again.work(T0 + 25 * 3600);
    assert_eq!(account(&again)["state"], "ok");
    again.shutdown();
}

#[test]
fn a_chosen_folder_gets_a_n0te_folder_and_relative_paths_are_refused() {
    let mem = Arc::new(Mem::new());
    let d = dev("d", &mem);
    let chosen = d.root.join("OneDrive");
    std::fs::create_dir_all(&chosen).unwrap();
    std::fs::write(chosen.join("Urlaub.jpg"), b"jpeg").unwrap();
    for bad in ["OneDrive", "./OneDrive", "  "] {
        assert!(cmd(&d.cloud, &["connect", "folder", bad]).is_err(), "{bad:?} must be refused");
    }
    assert!(!d.cloud.active());
    cmd(&d.cloud, &["connect", "folder", chosen.to_str().unwrap()]).unwrap();
    let a = account(&d.cloud);
    assert_eq!(PathBuf::from(a["path"].as_str().unwrap()), chosen.join("n0te"), "n0te keeps to a folder of its own");
    assert_eq!(a["label"], "OneDrive › n0te");
    assert!(chosen.join("n0te").is_dir());
    // The same folder again, or the n0te folder in it: the same account.
    cmd(&d.cloud, &["connect", "folder", chosen.to_str().unwrap()]).unwrap();
    cmd(&d.cloud, &["connect", "folder", chosen.join("n0te").to_str().unwrap()]).unwrap();
    assert_eq!(cmd(&d.cloud, &["status"]).unwrap()["accounts"].as_array().unwrap().len(), 1);
    // A folder an older version connected directly (its vault is right in it) stays as it is.
    let old = d.root.join("Nextcloud");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("vault.json"), b"{}").unwrap();
    assert_eq!(n0te_cloud::manager::vault_folder(&old), old);
    assert_eq!(n0te_cloud::manager::vault_folder(&d.root.join("Dropbox")), d.root.join("Dropbox").join("n0te"));
    assert_eq!(n0te_cloud::manager::vault_folder(&d.root.join("N0TE")), d.root.join("N0TE"));
}

#[test]
fn an_account_signed_in_on_one_device_goes_to_the_other_and_syncs() {
    let mem = Arc::new(Mem::new());
    let laptop_root = tmp("laptop");
    with_google_account(&laptop_root, "", "");
    let (laptop, laptop_events) = open(&laptop_root, "laptop", &mem);
    let (nb, _) = write_notebook(&laptop_root, "Vom Laptop");
    laptop.work(T0);
    assert_eq!(account(&laptop)["state"], "ok");

    // The tablet never signed in: it gets the account over the paired connection.
    let tablet = dev("tablet", &mem);
    let payload = laptop.share_payload(None);
    assert!(!String::from_utf8_lossy(&payload).is_empty());
    assert_eq!(tablet.cloud.receive_share("Laptop", &payload).unwrap(), 1);
    assert_eq!(tablet.cloud.receive_share("Laptop", &payload).unwrap(), 0, "nothing new the second time");
    tablet.cloud.work(T0 + 1);
    let a = account(&tablet.cloud);
    assert_eq!(a["state"], "ok", "{a}");
    assert_eq!(a["shared_from"], "Laptop");
    assert_eq!(a["label"], "anna@example.org");
    let lib = Library::open(&tablet.root).unwrap();
    assert_eq!(lib.load_notebook(&nb).unwrap().title(), "Vom Laptop", "pulled at once");
    assert!(tablet.events.lock().unwrap().iter().any(|e| matches!(e, CloudEvent::Changed(c) if c[0].notebook == nb)));

    // A page the tablet writes reaches the laptop at its next look (after pull_every_s).
    let (nb2, _) = write_notebook(&tablet.root, "Vom Tablet");
    tablet.cloud.note_change();
    tablet.cloud.work(T0 + 10);
    let lib_t = Library::open(&tablet.root).unwrap();
    assert!(lib_t.notebook_ids().unwrap().contains(&nb2));
    tablet.cloud.work(T0 + 40);
    laptop.work(T0 + 200);
    assert_eq!(Library::open(&laptop_root).unwrap().load_notebook(&nb2).unwrap().title(), "Vom Tablet");
    assert!(laptop_events.lock().unwrap().iter().any(|e| matches!(e, CloudEvent::Changed(_))));
    laptop.shutdown();
    let _ = std::fs::remove_dir_all(laptop_root);
}

#[test]
fn a_protected_vault_waits_for_its_recovery_code() {
    let mem = Arc::new(Mem::new());
    let first = dev("first", &mem);
    cmd(&first.cloud, &["connect", "folder", first.root.join("f").to_str().unwrap()]).unwrap();
    first.cloud.work(T0);
    let code = protect(&first.cloud, "folder-1", T0);
    assert_eq!(cmd(&first.cloud, &["recovery-code", "folder-1"]).unwrap()["code"], code.as_str());

    // A new device signed in to the same cloud but has no key.
    let root = tmp("newdev");
    with_google_account(&root, "", "");
    let (c, _) = open(&root, "newdev", &mem);
    c.work(T0 + 1);
    assert_eq!(account(&c)["state"], "locked");
    assert!(cmd(&c, &["backups", "google-1"]).is_err(), "nothing readable yet");
    assert!(cmd(&c, &["unlock", "google-1", &n0te_cloud::crypto::new_recovery_code()]).is_err());
    assert_eq!(account(&c)["state"], "locked");
    cmd(&c, &["unlock", "google-1", &code.to_lowercase()]).unwrap();
    assert_eq!(account(&c)["state"], "ok");
    assert_eq!(cmd(&c, &["backups", "google-1"]).unwrap()["backups"].as_array().unwrap().len(), 1);
    // Restore everything from the backup (a new device after losing the old one).
    let file = cmd(&c, &["backups", "google-1"]).unwrap()["backups"][0]["file"].as_str().unwrap().to_string();
    cmd(&c, &["restore", "google-1", &file, "*", "merge"]).unwrap();
    c.work(T0 + 2);
    assert!(cmd(&c, &["status"]).unwrap()["result"].as_str().unwrap().contains("wiederhergestellt"));
    c.shutdown();
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn commands_check_what_they_are_given() {
    let mem = Arc::new(Mem::new());
    let d = dev("d", &mem);
    cmd(&d.cloud, &["connect", "folder", d.root.join("f").to_str().unwrap()]).unwrap();
    d.cloud.work(T0);
    for bad in [
        vec!["set", "folder-1", "every_h", "0"],
        vec!["set", "folder-1", "every_h", "x"],
        vec!["set", "folder-1", "retention", "forever-ish"],
        vec!["set", "folder-1", "sync", "maybe"],
        vec!["set", "folder-1", "colour", "red"],
        vec!["set", "nope", "sync", "on"],
        vec!["set-global", "pull_every_s", "5"],
        vec!["set-global", "nonsense", "1"],
        vec!["restore", "folder-1", "x.bak", "*", "explode"],
        vec!["connect", "dropbox"],
        vec!["frobnicate"],
    ] {
        assert!(cmd(&d.cloud, &bad).is_err(), "{bad:?} must fail");
    }
    let s = cmd(&d.cloud, &["status"]).unwrap();
    assert_eq!(s["providers"]["folder"], true);
    assert!(s["providers"]["google"].is_boolean());
    // Google without a client id in this build: a clear message, not a crash.
    if s["providers"]["google"] == false {
        let e = cmd(&d.cloud, &["connect", "google"]).unwrap_err().to_string();
        assert!(e.contains("Client-ID"), "{e}");
    }
    cmd(&d.cloud, &["set", "folder-1", "sync", "off"]).unwrap();
    cmd(&d.cloud, &["set-global", "pull_every_s", "30"]).unwrap();
    assert_eq!(cmd(&d.cloud, &["status"]).unwrap()["settings"]["pull_every_s"], 30);
}

#[test]
fn an_update_takes_a_backup_first_and_metered_networks_wait() {
    let mem = Arc::new(Mem::new());
    let d = dev("d", &mem);
    write_notebook(&d.root, "N");
    cmd(&d.cloud, &["connect", "folder", d.root.join("f").to_str().unwrap()]).unwrap();
    d.cloud.work(T0);
    d.cloud.shutdown();
    // The settings say an older n0te ran last.
    let path = d.root.join("cloud").join("cloud.json");
    let mut v: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    v["last_version"] = "0.44.1".into();
    std::fs::write(&path, v.to_string()).unwrap();
    let (c, _) = open(&d.root, "d", &mem);
    c.work(T0 + 100);
    let list = cmd(&c, &["backups", "folder-1"]).unwrap();
    let labels: Vec<&str> = list["backups"].as_array().unwrap().iter().map(|b| b["label"].as_str().unwrap()).collect();
    assert!(labels.iter().any(|l| l.contains("Vor dem Update") && l.contains("0.44.1")), "{labels:?}");

    // Mobile data with "only Wi-Fi": automatic work waits, a tap on "sync now" doesn't.
    cmd(&c, &["set-global", "metered", "on"]).unwrap();
    write_notebook(&d.root, "Unterwegs");
    c.note_change();
    let puts = mem.put_count.load(Ordering::Relaxed);
    c.work(T0 + 10_000);
    assert_eq!(mem.put_count.load(Ordering::Relaxed), puts, "nothing over mobile data");
    cmd(&c, &["sync-now"]).unwrap();
    c.work(T0 + 10_001);
    assert!(mem.put_count.load(Ordering::Relaxed) > puts);
    cmd(&c, &["set-global", "wifi_only", "off"]).unwrap();
    cmd(&c, &["set-global", "paused", "on"]).unwrap();
    let puts = mem.put_count.load(Ordering::Relaxed);
    write_notebook(&d.root, "Pause");
    c.note_change();
    c.work(T0 + 20_000);
    assert_eq!(mem.put_count.load(Ordering::Relaxed), puts, "paused");
    c.shutdown();
}

#[test]
fn local_changes_go_up_after_a_quiet_moment_and_restores_report_changes() {
    let mem = Arc::new(Mem::new());
    let d = dev("d", &mem);
    let (nb, sheet) = write_notebook(&d.root, "N");
    cmd(&d.cloud, &["connect", "folder", d.root.join("f").to_str().unwrap()]).unwrap();
    d.cloud.work(T0);
    let file = cmd(&d.cloud, &["backups", "folder-1"]).unwrap()["backups"][0]["file"].as_str().unwrap().to_string();

    let lib = Library::open(&d.root).unwrap();
    let sh = lib.load_sheet(&nb, &sheet).unwrap();
    sh.add_stroke(Brush::default(), &[InkPoint { x: 9.0, y: 9.0, pressure: 0.5, t_ms: 0 }]).unwrap();
    lib.save_sheet(&nb, &sheet, &sh).unwrap();
    drop(sh);
    let now = n0te_cloud_now();
    d.cloud.note_change();
    let puts = mem.put_count.load(Ordering::Relaxed);
    d.cloud.work(now + 5);
    assert_eq!(mem.put_count.load(Ordering::Relaxed), puts, "still writing: wait");
    d.cloud.work(now + 25);
    assert!(mem.put_count.load(Ordering::Relaxed) > puts, "quiet for 20 s: up it goes");

    d.events.lock().unwrap().clear();
    cmd(&d.cloud, &["restore", "folder-1", &file, &nb, "revert"]).unwrap();
    d.cloud.work(now + 30);
    assert_eq!(Library::open(&d.root).unwrap().load_sheet(&nb, &sheet).unwrap().len(), 1, "back to one stroke");
    assert!(d.events.lock().unwrap().iter().any(|e| matches!(e, CloudEvent::Changed(c) if c.iter().any(|x| x.notebook == nb))));

    // Wiping removes everything n0te put there, and the account.
    cmd(&d.cloud, &["wipe", "folder-1"]).unwrap();
    assert!(mem.paths().is_empty(), "{:?}", mem.paths());
    assert!(!d.cloud.active());
}

/// The cloud stamps "changed at" with the real clock.
fn n0te_cloud_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
}

#[test]
fn a_replaced_vault_is_never_taken_over_silently_and_a_wipe_is_noticed() {
    let mem = Arc::new(Mem::new());
    let a = dev("a", &mem);
    write_notebook(&a.root, "Geheim");
    cmd(&a.cloud, &["connect", "folder", a.root.join("f").to_str().unwrap()]).unwrap();
    a.cloud.work(T0);
    assert_eq!(account(&a.cloud)["state"], "ok");
    let key_before = std::fs::read_to_string(a.root.join("cloud").join("cloud.json")).unwrap();
    // Someone swaps in a vault whose key they know (in the clear) …
    for p in mem.paths() {
        mem.delete(&p).unwrap();
    }
    let planted = n0te_cloud::crypto::Key::generate();
    let (planted_vault, _, _) = n0te_cloud::repo::create_vault(&*mem, false, T0).unwrap().unwrap();
    assert!(planted_vault.plain_key().is_some() && planted_vault.plain_key() != Some(planted));
    // … the half-hourly check notices; nothing more is written there, the old key stays.
    let puts = mem.put_count.load(Ordering::Relaxed);
    a.cloud.work(T0 + 1801);
    let acc = account(&a.cloud);
    assert_eq!(acc["state"], "replaced", "{acc}");
    write_notebook(&a.root, "Mehr Geheimes");
    a.cloud.note_change();
    a.cloud.work(T0 + 4000);
    assert_eq!(mem.put_count.load(Ordering::Relaxed), puts, "nothing written into the planted vault");
    // After a restart too: still not taken over, and the old key is still in cloud.json.
    a.cloud.shutdown();
    let (again, _) = open(&a.root, "a", &mem);
    again.work(T0 + 5000);
    assert_eq!(account(&again)["state"], "replaced");
    let now = std::fs::read_to_string(a.root.join("cloud").join("cloud.json")).unwrap();
    let key_of = |s: &str| serde_json::from_str::<Value>(s).unwrap()["accounts"][0]["key"].as_str().unwrap().to_string();
    assert_eq!(key_of(&now), key_of(&key_before), "the old key is kept");
    // Disconnecting and connecting again is the way to take the new one.
    cmd(&again, &["disconnect", "folder-1"]).unwrap();
    cmd(&again, &["connect", "folder", a.root.join("f").to_str().unwrap()]).unwrap();
    again.work(T0 + 6000);
    assert_eq!(account(&again)["state"], "ok");
    again.shutdown();
}

#[test]
fn queueing_never_waits_for_a_running_job() {
    let mem = Arc::new(Mem::new());
    let d = dev("d", &mem);
    for i in 0..3 {
        write_notebook(&d.root, &format!("N{i}"));
    }
    cmd(&d.cloud, &["connect", "folder", d.root.join("f").to_str().unwrap()]).unwrap();
    d.cloud.work(T0);
    // A slow connection: a backup takes a while.
    mem.put_delay_ms.store(150, Ordering::Relaxed);
    write_notebook(&d.root, "Neu");
    cmd(&d.cloud, &["backup-now", "folder-1"]).unwrap();
    let c = d.cloud.clone();
    let worker = std::thread::spawn(move || c.work(T0 + 10));
    std::thread::sleep(std::time::Duration::from_millis(100));
    let started = std::time::Instant::now();
    cmd(&d.cloud, &["sync-now", "folder-1"]).unwrap();
    d.cloud.receive_share("Tablet", b"[]").unwrap();
    assert!(started.elapsed() < std::time::Duration::from_millis(100), "queueing waited {:?}", started.elapsed());
    worker.join().unwrap();
    mem.put_delay_ms.store(0, Ordering::Relaxed);
}

#[test]
fn a_stale_recovery_code_is_not_shown_and_the_update_backup_waits_for_the_network() {
    let mem = Arc::new(Mem::new());
    let a = dev("a", &mem);
    cmd(&a.cloud, &["connect", "folder", a.root.join("f").to_str().unwrap()]).unwrap();
    a.cloud.work(T0);
    let old = protect(&a.cloud, "folder-1", T0);
    // Another device makes a new code (protection off and on): this device's old one is void.
    let vf = n0te_cloud::repo::probe(&*mem).unwrap().unwrap();
    let key = vf.unlock(&old).unwrap();
    n0te_cloud::repo::set_protection(&*mem, &key, false).unwrap();
    let new = n0te_cloud::repo::set_protection(&*mem, &key, true).unwrap().unwrap();
    assert_ne!(new, old);
    a.cloud.shutdown();
    // Restarted after an update, offline at first.
    let path = a.root.join("cloud").join("cloud.json");
    let mut v: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    v["last_version"] = "0.45.0".into();
    std::fs::write(&path, v.to_string()).unwrap();
    mem.fail_puts_every.store(1, Ordering::Relaxed);
    let (c, _) = open(&a.root, "a", &mem);
    c.work(T0 + 100);
    assert_eq!(cmd(&c, &["recovery-code", "folder-1"]).unwrap()["code"], "", "the void code isn't shown");
    mem.fail_puts_every.store(0, Ordering::Relaxed);
    c.work(T0 + 100_000);
    let list = cmd(&c, &["backups", "folder-1"]).unwrap();
    let update = list["backups"].as_array().unwrap().iter().find(|b| b["label"].as_str().unwrap_or("").contains("Vor dem Update")).cloned().expect("the update backup, taken once online");
    assert!(update["keep_until"].as_u64().unwrap() >= T0 + 100_000 + 29 * 86_400, "kept a month: {update}");
    // Thinning with the shortest retention leaves it alone.
    cmd(&c, &["set", "folder-1", "retention", "short"]).unwrap();
    cmd(&c, &["set", "folder-1", "every_h", "1"]).unwrap();
    c.work(T0 + 100_000 + 40 * 86_400);
    let list = cmd(&c, &["backups", "folder-1"]).unwrap();
    assert!(list["backups"].as_array().unwrap().iter().all(|b| b["file"] != update["file"]), "gone after its month");
    c.shutdown();
}

/// Every file n0te keeps in the vault, apart from vault.json.
fn sealed_files(mem: &Mem) -> Vec<String> {
    mem.paths().into_iter().filter(|p| p != "vault.json").collect()
}

#[test]
fn protection_comes_with_a_new_key_and_everything_is_sealed_again() {
    let mem = Arc::new(Mem::new());
    let laptop_root = tmp("laptop");
    with_google_account(&laptop_root, "", "");
    let (laptop, _) = open(&laptop_root, "laptop", &mem);
    let (nb, _) = write_notebook(&laptop_root, "Tagebuch");
    laptop.work(T0);
    cmd(&laptop, &["backup-now", "google-1", "Vorher"]).unwrap();
    laptop.work(T0 + 1);
    let before = n0te_cloud::repo::probe(&*mem).unwrap().unwrap();
    let old_key = before.plain_key().expect("unprotected: the key in the clear");
    let old_files = sealed_files(&mem);
    // A paired tablet has the account (and the old key); its first backup comes at once.
    let tablet = dev("tablet", &mem);
    tablet.cloud.receive_share("Laptop", &laptop.share_payload(None)).unwrap();
    tablet.cloud.work(T0 + 2);
    assert_eq!(account(&tablet.cloud)["state"], "ok");
    let backups_before = cmd(&laptop, &["backups", "google-1"]).unwrap()["backups"].as_array().unwrap().len();
    assert_eq!(backups_before, 3);

    // Step one: the code is made and shown; nothing in the cloud changes yet.
    let code = cmd(&laptop, &["protect", "google-1", "prepare"]).unwrap()["code"].as_str().unwrap().to_string();
    assert_eq!(account(&laptop)["protecting"], "confirm");
    assert_eq!(cmd(&laptop, &["recovery-code", "google-1"]).unwrap()["code"], code.as_str(), "shown again on request");
    laptop.work(T0 + 3);
    assert_eq!(n0te_cloud::repo::probe(&*mem).unwrap().unwrap(), before, "not a byte changed before the user said go");
    // Called off, and asked again: a fresh code.
    cmd(&laptop, &["protect", "google-1", "cancel"]).unwrap();
    assert_eq!(account(&laptop)["protecting"], "");
    let code2 = cmd(&laptop, &["protect", "google-1", "prepare"]).unwrap()["code"].as_str().unwrap().to_string();
    assert_ne!(code2, code);
    // Step two: saved, go.
    cmd(&laptop, &["protect", "google-1", "on"]).unwrap();
    assert_eq!(account(&laptop)["protecting"], "running");
    laptop.work(T0 + 4);
    let a = account(&laptop);
    assert_eq!((a["protected"].as_bool(), a["protecting"].as_str(), a["recovery_unconfirmed"].as_bool()), (Some(true), Some(""), Some(false)), "{a}");
    assert!(cmd(&laptop, &["status"]).unwrap()["result"].as_str().unwrap().contains("Papierkorb"), "honest about the provider's copies");
    // Nothing is uploaded again (this device's memory of the vault came along).
    let puts = mem.put_count.load(Ordering::Relaxed);
    cmd(&laptop, &["sync-now", "google-1"]).unwrap();
    laptop.work(T0 + 5);
    assert!(mem.put_count.load(Ordering::Relaxed) - puts <= 1, "at most its own head again");

    // The cloud: a new vault, protected by the code, naming the old one; not one file the old
    // key opens, the old objects gone.
    let after = n0te_cloud::repo::probe(&*mem).unwrap().unwrap();
    assert!(after.protected() && after.plain_key().is_none());
    assert_ne!(after.id, before.id);
    assert_eq!(after.rekeyed_from.as_deref(), Some(before.id.as_str()));
    let new_key = after.unlock(&code2).expect("the code opens it");
    assert!(after.unlock(&code).is_err(), "the cancelled code doesn't");
    for p in sealed_files(&mem) {
        let raw = mem.raw(&p).unwrap();
        assert!(old_key.open(&raw).is_err(), "{p} still opens with the old key");
        assert!(new_key.open(&raw).is_ok(), "{p} doesn't open with the new key");
    }
    assert!(old_files.iter().filter(|p| p.starts_with("objects/")).all(|p| mem.raw(p).is_none()), "old objects are deleted");
    assert_eq!(cmd(&laptop, &["recovery-code", "google-1"]).unwrap()["code"], code2.as_str());

    // Backups survived, and restore with the new key.
    let list = cmd(&laptop, &["backups", "google-1"]).unwrap();
    let list = list["backups"].as_array().unwrap();
    assert_eq!(list.len(), backups_before);
    let file = list.iter().find(|b| b["label"] == "Vorher").unwrap()["file"].as_str().unwrap().to_string();
    cmd(&laptop, &["restore", "google-1", &file, &nb, "copy"]).unwrap();
    laptop.work(T0 + 6);
    let lib = Library::open(&laptop_root).unwrap();
    assert!(lib.notebook_ids().unwrap().iter().any(|id| *id != nb && lib.load_notebook(id).unwrap().title().contains("Tagebuch (Backup")), "restored from the re-sealed backup");

    // The tablet notices at its next look: the new code is needed …
    tablet.cloud.work(T0 + 1900);
    let t = account(&tablet.cloud);
    assert_eq!(t["state"], "locked", "{t}");
    assert!(t["message"].as_str().unwrap().contains("anderen Gerät"), "{t}");
    // … or the laptop hands the key on when they meet.
    tablet.cloud.receive_share("Laptop", &laptop.share_payload(None)).unwrap();
    tablet.cloud.work(T0 + 1901);
    let t = account(&tablet.cloud);
    assert_eq!((t["state"].as_str(), t["protected"].as_bool()), (Some("ok"), Some(true)), "{t}");
    assert_eq!(cmd(&tablet.cloud, &["recovery-code", "google-1"]).unwrap()["code"], code2.as_str(), "the tablet shows the new code, not a stale one");
    let (nb2, _) = write_notebook(&tablet.root, "Vom Tablet");
    cmd(&tablet.cloud, &["sync-now", "google-1"]).unwrap();
    tablet.cloud.work(T0 + 1902);
    cmd(&laptop, &["sync-now", "google-1"]).unwrap();
    laptop.work(T0 + 1903);
    assert_eq!(Library::open(&laptop_root).unwrap().load_notebook(&nb2).unwrap().title(), "Vom Tablet", "both sync with the new key");
    for p in sealed_files(&mem) {
        assert!(new_key.open(&mem.raw(&p).unwrap()).is_ok(), "{p} isn't sealed with the new key");
    }
    laptop.shutdown();
    let _ = std::fs::remove_dir_all(laptop_root);
}

/// Memory, failing writes on demand: `fail` says which put fails now.
type FailRule = Box<dyn Fn(&str, &Mem) -> bool + Send>;

struct Flaky {
    mem: Arc<Mem>,
    fail: Mutex<FailRule>,
}

impl Backend for Flaky {
    fn list(&self, dir: &str) -> n0te_cloud::Result<Vec<n0te_cloud::backend::Entry>> {
        self.mem.list(dir)
    }
    fn get(&self, path: &str) -> n0te_cloud::Result<Option<Vec<u8>>> {
        self.mem.get(path)
    }
    fn put(&self, path: &str, data: &[u8]) -> n0te_cloud::Result<()> {
        if (self.fail.lock().unwrap())(path, &self.mem) {
            return Err(n0te_cloud::Error::Net(format!("{path}: Verbindung weg")));
        }
        self.mem.put(path, data)
    }
    fn delete(&self, path: &str) -> n0te_cloud::Result<()> {
        self.mem.delete(path)
    }
}

#[test]
fn an_interrupted_rekey_goes_on_where_it_stopped_and_loses_nothing() {
    let mem = Arc::new(Mem::new());
    let flaky = Arc::new(Flaky { mem: mem.clone(), fail: Mutex::new(Box::new(|_, _| false)) });
    let root = tmp("flaky");
    let fac: Factory = {
        let f = flaky.clone();
        let empty = Arc::new(Mem::new());
        Arc::new(move |a, _t| Ok(if in_chosen_itself(a) { empty.clone() as Arc<dyn Backend> } else { f.clone() as Arc<dyn Backend> }))
    };
    let start = |root: &Path| Cloud::open(root, "laptop", "laptop", Arc::new(|_| {}), fac.clone()).unwrap();
    for i in 0..4 {
        write_notebook(&root, &format!("Heft {i}"));
    }
    let c = start(&root);
    cmd(&c, &["connect", "folder", root.join("f").to_str().unwrap()]).unwrap();
    c.work(T0);
    let before = n0te_cloud::repo::probe(&*mem).unwrap().unwrap();
    let old_key = before.plain_key().unwrap();

    // The connection drops while copying: vault.json stays as it was, the old vault works on.
    let puts = Arc::new(std::sync::atomic::AtomicU32::new(0));
    let p2 = puts.clone();
    *flaky.fail.lock().unwrap() = Box::new(move |path, _| path.starts_with("objects/") && p2.fetch_add(1, Ordering::Relaxed) >= 3);
    let code = cmd(&c, &["protect", "folder-1", "prepare"]).unwrap()["code"].as_str().unwrap().to_string();
    cmd(&c, &["protect", "folder-1", "on"]).unwrap();
    c.work(T0 + 10);
    assert_eq!(account(&c)["state"], "error");
    assert_eq!(account(&c)["protecting"], "running", "it will go on");
    assert_eq!(n0te_cloud::repo::probe(&*mem).unwrap().unwrap(), before);
    let other = dev("other", &mem);
    cmd(&other.cloud, &["connect", "folder", other.root.join("g").to_str().unwrap()]).unwrap();
    other.cloud.work(T0 + 11);
    assert_eq!(Library::open(&other.root).unwrap().notebook_ids().unwrap().len(), 4, "still readable with the old key meanwhile");

    // Then it stops right after vault.json names the new key (the new heads aren't written).
    *flaky.fail.lock().unwrap() = Box::new(|path, mem| path.starts_with("devices/") && n0te_cloud::repo::probe(mem).ok().flatten().is_some_and(|v| v.rekeyed_from.is_some()));
    c.work(T0 + 5000);
    let now = n0te_cloud::repo::probe(&*mem).unwrap().unwrap();
    assert_eq!(now.rekeyed_from.as_deref(), Some(before.id.as_str()), "switched");
    let new_key = now.unlock(&code).unwrap();
    // A restart, as after a crash at that point (the account still names the old key).
    c.shutdown();
    let path = root.join("cloud").join("cloud.json");
    let mut v: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let pending = v["accounts"][0]["rekey"].clone();
    assert_eq!(pending["confirmed"], true);
    v["accounts"][0]["key"] = pending["old_key"].clone();
    v["accounts"][0]["vault"] = pending["old_vault"].clone();
    v["accounts"][0]["rekey"]["switched"] = false.into();
    std::fs::write(&path, v.to_string()).unwrap();
    *flaky.fail.lock().unwrap() = Box::new(|_, _| false);
    let c = start(&root);
    c.work(T0 + 20_000);
    let a = account(&c);
    assert_eq!((a["state"].as_str(), a["protected"].as_bool(), a["protecting"].as_str()), (Some("ok"), Some(true), Some("")), "{a}");
    // Its memory of the old vault came over although it went on after a restart: nothing is
    // uploaded again.
    let puts = mem.put_count.load(Ordering::Relaxed);
    cmd(&c, &["sync-now", "folder-1"]).unwrap();
    c.work(T0 + 20_000);
    assert!(mem.put_count.load(Ordering::Relaxed) - puts <= 1, "only its own head again, not the library");
    for p in sealed_files(&mem) {
        // The other device (old key, never told) wrote its head with the old key in between:
        // it rewrites it once it has the new key.
        if p.starts_with("devices/other") {
            continue;
        }
        let raw = mem.raw(&p).unwrap();
        assert!(new_key.open(&raw).is_ok() && old_key.open(&raw).is_err(), "{p}");
    }
    // Everything is there: a new device with the code gets all four notebooks.
    let fresh = dev("fresh", &mem);
    cmd(&fresh.cloud, &["connect", "folder", fresh.root.join("f").to_str().unwrap()]).unwrap();
    fresh.cloud.work(T0 + 20_001);
    assert_eq!(account(&fresh.cloud)["state"], "locked");
    cmd(&fresh.cloud, &["unlock", "folder-1", &code]).unwrap();
    cmd(&fresh.cloud, &["sync-now", "folder-1"]).unwrap();
    fresh.cloud.work(T0 + 20_002);
    assert!(Library::open(&fresh.root).unwrap().notebook_ids().unwrap().len() >= 4, "nothing lost");
    assert!(!root.join("cloud").join("rekey-folder-1.json").exists(), "the progress is cleaned up");
    c.shutdown();
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn switching_protection_off_is_seen_by_the_other_devices_and_old_protected_vaults_stay() {
    let mem = Arc::new(Mem::new());
    // A vault an older n0te made: protected from the start.
    let (vf, _key, code) = n0te_cloud::repo::create_vault(&*mem, true, T0).unwrap().unwrap();
    let code = code.unwrap();
    assert!(vf.protected());
    let root_a = tmp("a");
    with_google_account(&root_a, "", "");
    let (a, _) = open(&root_a, "a", &mem);
    a.work(T0);
    assert_eq!(account(&a)["state"], "locked");
    cmd(&a, &["unlock", "google-1", &code]).unwrap();
    a.work(T0 + 1);
    let acc = account(&a);
    assert_eq!((acc["state"].as_str(), acc["protected"].as_bool()), (Some("ok"), Some(true)), "an existing protected vault stays protected: {acc}");
    assert_eq!(n0te_cloud::repo::probe(&*mem).unwrap().unwrap(), vf, "and nothing about it changed");
    // A second device has it too (with the code).
    let b = dev("b", &mem);
    b.cloud.receive_share("A", &a.share_payload(None)).unwrap();
    b.cloud.work(T0 + 2);
    assert_eq!(cmd(&b.cloud, &["recovery-code", "google-1"]).unwrap()["code"], code.as_str());
    // Off on device A: B shows it unprotected at its next look, and no stale code.
    cmd(&a, &["protect", "google-1", "off"]).unwrap();
    assert_eq!(account(&a)["protected"], false);
    assert!(n0te_cloud::repo::probe(&*mem).unwrap().unwrap().plain_key().is_some());
    b.cloud.work(T0 + 1900);
    assert_eq!(account(&b.cloud)["protected"], false, "from vault.json, not from what B remembers");
    assert_eq!(cmd(&b.cloud, &["recovery-code", "google-1"]).unwrap()["code"], "");
    a.shutdown();
    let _ = std::fs::remove_dir_all(root_a);
}

/// A folder account on a flaky memory cloud (`fail` decides which puts fail).
fn flaky_device(tag: &str) -> (Arc<Mem>, Arc<Flaky>, PathBuf, Factory) {
    let mem = Arc::new(Mem::new());
    let flaky = Arc::new(Flaky { mem: mem.clone(), fail: Mutex::new(Box::new(|_, _| false)) });
    let fac: Factory = {
        let f = flaky.clone();
        let empty = Arc::new(Mem::new());
        Arc::new(move |a, _t| Ok(if in_chosen_itself(a) { empty.clone() as Arc<dyn Backend> } else { f.clone() as Arc<dyn Backend> }))
    };
    (mem, flaky, tmp(tag), fac)
}

#[test]
fn a_leftover_rekey_progress_of_another_key_is_never_used() {
    let (mem, flaky, root, fac) = flaky_device("leftover");
    write_notebook(&root, "Heft");
    let c = Cloud::open(&root, "laptop", "laptop", Arc::new(|_| {}), fac).unwrap();
    cmd(&c, &["connect", "folder", root.join("f").to_str().unwrap()]).unwrap();
    c.work(T0);
    cmd(&c, &["backup-now", "folder-1", "Vorher"]).unwrap();
    c.work(T0 + 1);
    // A first try copies everything but can't switch (vault.json won't write): progress stays.
    *flaky.fail.lock().unwrap() = Box::new(|path, _| path == "vault.json");
    cmd(&c, &["protect", "folder-1", "prepare"]).unwrap();
    cmd(&c, &["protect", "folder-1", "on"]).unwrap();
    c.work(T0 + 2);
    let progress = root.join("cloud").join("rekey-folder-1.json");
    let stale = std::fs::read(&progress).expect("the first try's progress");
    // Disconnected meanwhile, and a worker that saved once more puts the file back …
    cmd(&c, &["disconnect", "folder-1"]).unwrap();
    assert!(!progress.exists(), "disconnecting drops the progress");
    std::fs::write(&progress, &stale).unwrap();
    // … then connected again (the same account id) and protected with another key.
    *flaky.fail.lock().unwrap() = Box::new(|_, _| false);
    cmd(&c, &["connect", "folder", root.join("f").to_str().unwrap()]).unwrap();
    c.work(T0 + 3);
    let code = protect(&c, "folder-1", T0 + 4);
    let key = n0te_cloud::repo::probe(&*mem).unwrap().unwrap().unlock(&code).unwrap();
    // Every head and backup is the new key's (the first try's copies are garbage for the clean-up).
    for p in sealed_files(&mem).into_iter().filter(|p| p.starts_with("devices/") || p.starts_with("backups/")) {
        assert!(key.open(&mem.raw(&p).unwrap()).is_ok(), "{p} isn't sealed with the vault's key");
    }
    let list = cmd(&c, &["backups", "folder-1"]).unwrap();
    let file = list["backups"].as_array().unwrap().iter().find(|b| b["label"] == "Vorher").expect("the backup is readable")["file"].as_str().unwrap().to_string();
    cmd(&c, &["restore", "folder-1", &file, "*", "copy"]).unwrap();
    c.work(T0 + 5);
    assert!(cmd(&c, &["status"]).unwrap()["result"].as_str().unwrap().contains("wiederhergestellt"));
    c.shutdown();
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_rekey_can_always_be_given_up_and_never_hangs() {
    // vault.json gone under a running re-key: it gives up instead of "running" forever.
    let mem = Arc::new(Mem::new());
    let d = dev("gone", &mem);
    write_notebook(&d.root, "N");
    cmd(&d.cloud, &["connect", "folder", d.root.join("f").to_str().unwrap()]).unwrap();
    d.cloud.work(T0);
    cmd(&d.cloud, &["protect", "folder-1", "prepare"]).unwrap();
    cmd(&d.cloud, &["protect", "folder-1", "on"]).unwrap();
    mem.delete("vault.json").unwrap();
    d.cloud.work(T0 + 1);
    assert_eq!(account(&d.cloud)["protecting"], "", "given up");
    assert!(cmd(&d.cloud, &["status"]).unwrap()["result"].as_str().unwrap().contains("gelöscht"));
    cmd(&d.cloud, &["wipe", "folder-1"]).unwrap();

    // Cancelled before it ran (or while it runs, before the switch): the vault stays as it was.
    let mem = Arc::new(Mem::new());
    let d = dev("cancel", &mem);
    write_notebook(&d.root, "N");
    cmd(&d.cloud, &["connect", "folder", d.root.join("f").to_str().unwrap()]).unwrap();
    d.cloud.work(T0);
    let before = n0te_cloud::repo::probe(&*mem).unwrap().unwrap();
    cmd(&d.cloud, &["protect", "folder-1", "prepare"]).unwrap();
    cmd(&d.cloud, &["protect", "folder-1", "on"]).unwrap();
    cmd(&d.cloud, &["protect", "folder-1", "cancel"]).unwrap();
    d.cloud.work(T0 + 1);
    assert_eq!(account(&d.cloud)["protecting"], "");
    assert_eq!(n0te_cloud::repo::probe(&*mem).unwrap().unwrap(), before);

    // Disconnected while it runs: it stops and leaves no progress behind.
    let (mem, _flaky, root, fac) = flaky_device("stop");
    for i in 0..6 {
        write_notebook(&root, &format!("Heft {i}"));
    }
    let c = Cloud::open(&root, "laptop", "laptop", Arc::new(|_| {}), fac).unwrap();
    cmd(&c, &["connect", "folder", root.join("f").to_str().unwrap()]).unwrap();
    c.work(T0);
    let before = n0te_cloud::repo::probe(&*mem).unwrap().unwrap();
    cmd(&c, &["protect", "folder-1", "prepare"]).unwrap();
    cmd(&c, &["protect", "folder-1", "on"]).unwrap();
    mem.put_delay_ms.store(40, Ordering::Relaxed);
    let worker = {
        let c = c.clone();
        std::thread::spawn(move || c.work(T0 + 1))
    };
    std::thread::sleep(std::time::Duration::from_millis(150));
    cmd(&c, &["disconnect", "folder-1"]).unwrap();
    worker.join().unwrap();
    mem.put_delay_ms.store(0, Ordering::Relaxed);
    assert!(!root.join("cloud").join("rekey-folder-1.json").exists(), "nothing left behind");
    assert_eq!(n0te_cloud::repo::probe(&*mem).unwrap().unwrap(), before, "never switched");
    c.shutdown();
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_device_that_missed_the_switch_never_writes_with_the_old_key() {
    let mem = Arc::new(Mem::new());
    let laptop_root = tmp("miss-l");
    with_google_account(&laptop_root, "", "");
    let (laptop, _) = open(&laptop_root, "laptop", &mem);
    write_notebook(&laptop_root, "Laptop");
    laptop.work(T0);
    let tablet = dev("miss-t", &mem);
    tablet.cloud.receive_share("Laptop", &laptop.share_payload(None)).unwrap();
    tablet.cloud.work(T0 + 1);
    let old_key = n0te_cloud::repo::probe(&*mem).unwrap().unwrap().plain_key().unwrap();
    let code = protect(&laptop, "google-1", T0 + 2);
    let new_key = n0te_cloud::repo::probe(&*mem).unwrap().unwrap().unlock(&code).unwrap();
    // The tablet hasn't heard (no half-hour look yet), writes something and its upload is due.
    write_notebook(&tablet.root, "Tablet");
    tablet.cloud.note_change();
    tablet.cloud.work(n0te_cloud_now() + 60);
    let t = account(&tablet.cloud);
    assert_eq!(t["state"], "locked", "it noticed before writing: {t}");
    for p in sealed_files(&mem) {
        let raw = mem.raw(&p).unwrap();
        assert!(old_key.open(&raw).is_err() && new_key.open(&raw).is_ok(), "{p}: written with the old key after the switch");
    }
    laptop.shutdown();
    let _ = std::fs::remove_dir_all(laptop_root);
}

#[test]
fn every_device_finds_the_one_vault_in_a_chosen_folder() {
    let base = tmp("chosen");
    let noop: Arc<dyn Fn(CloudEvent) + Send + Sync> = Arc::new(|_| {});
    // A device of 0.46 (or the iPad) connected the chosen folder itself: its vault is right in it.
    let old_account = |root: &Path, folder: &Path| {
        std::fs::create_dir_all(root.join("cloud")).unwrap();
        let a = serde_json::json!({ "accounts": [{ "id": "folder-1", "kind": "folder", "label": "Ordner", "path": folder }], "last_version": env!("CARGO_PKG_VERSION") });
        std::fs::write(root.join("cloud").join("cloud.json"), a.to_string()).unwrap();
    };
    let has = |root: &Path, title: &str| Library::open(root).unwrap().notebook_ids().unwrap().iter().any(|id| Library::open(root).unwrap().load_notebook(id).unwrap().title() == title);

    let chosen = base.join("OneDrive");
    std::fs::create_dir_all(&chosen).unwrap();
    let old_root = base.join("old");
    old_account(&old_root, &chosen);
    write_notebook(&old_root, "Vom alten Gerät");
    let old = Cloud::open(&old_root, "old", "old", noop.clone(), folders()).unwrap();
    old.work(T0);
    assert!(chosen.join("vault.json").exists());
    // A device of this version choosing the same folder uses that vault, not a second one.
    let new_root = base.join("new");
    write_notebook(&new_root, "Vom neuen Gerät");
    let new = Cloud::open(&new_root, "new", "new", noop.clone(), folders()).unwrap();
    cmd(&new, &["connect", "folder", chosen.to_str().unwrap()]).unwrap();
    new.work(T0 + 1);
    let a = account(&new);
    assert_eq!((PathBuf::from(a["path"].as_str().unwrap()), a["state"].as_str()), (chosen.clone(), Some("ok")), "{a}");
    assert!(!chosen.join("n0te").join("vault.json").exists(), "no second vault");
    assert!(has(&new_root, "Vom alten Gerät"));
    // And a device choosing the n0te folder of a folder whose vault is there finds it too.
    let third = base.join("third");
    let c3 = Cloud::open(&third, "third", "third", noop.clone(), folders()).unwrap();
    cmd(&c3, &["connect", "folder", base.join("Dropbox").to_str().unwrap()]).unwrap();
    c3.work(T0 + 2);
    assert!(base.join("Dropbox").join("n0te").join("vault.json").exists());
    let fourth = base.join("fourth");
    let c4 = Cloud::open(&fourth, "fourth", "fourth", noop.clone(), folders()).unwrap();
    cmd(&c4, &["connect", "folder", base.join("Dropbox").join("n0te").to_str().unwrap()]).unwrap();
    c4.work(T0 + 3);
    assert_eq!(PathBuf::from(account(&c4)["path"].as_str().unwrap()), base.join("Dropbox").join("n0te"));

    // The other way round: this version first (its vault in "n0te"), then a 0.46 device makes
    // one in the folder itself. The new device moves over at its next write; both sync.
    let later = base.join("Nextcloud");
    std::fs::create_dir_all(&later).unwrap();
    let new2_root = base.join("new2");
    write_notebook(&new2_root, "Zuerst da");
    let new2 = Cloud::open(&new2_root, "new2", "new2", noop.clone(), folders()).unwrap();
    cmd(&new2, &["connect", "folder", later.to_str().unwrap()]).unwrap();
    new2.work(T0 + 4);
    assert!(later.join("n0te").join("vault.json").exists());
    let old2_root = base.join("old2");
    old_account(&old2_root, &later);
    write_notebook(&old2_root, "Vom 0.46-Gerät");
    let old2 = Cloud::open(&old2_root, "old2", "old2", noop.clone(), folders()).unwrap();
    old2.work(T0 + 5);
    assert!(later.join("vault.json").exists(), "two vaults for a moment");
    cmd(&new2, &["sync-now", "folder-1"]).unwrap();
    new2.work(T0 + 6);
    cmd(&new2, &["sync-now", "folder-1"]).unwrap();
    new2.work(T0 + 7);
    assert_eq!(PathBuf::from(account(&new2)["path"].as_str().unwrap()), later, "the chosen folder's own vault wins");
    assert!(has(&new2_root, "Vom 0.46-Gerät"));
    cmd(&old2, &["sync-now", "folder-1"]).unwrap();
    old2.work(T0 + 8);
    assert!(has(&old2_root, "Zuerst da"), "and the 0.46 device gets the new one's notes");
    for c in [old, new, c3, c4, new2, old2] {
        c.shutdown();
    }
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn another_device_finishes_a_rekey_whose_starter_is_gone() {
    let (mem, flaky, laptop_root, fac) = flaky_device("gone-l");
    with_google_account(&laptop_root, "", "");
    let laptop = Cloud::open(&laptop_root, "laptop", "laptop", Arc::new(|_| {}), fac).unwrap();
    let (nb, _) = write_notebook(&laptop_root, "Mitschrift");
    laptop.work(T0);
    cmd(&laptop, &["backup-now", "google-1", "Vorher"]).unwrap();
    laptop.work(T0 + 1);
    let tablet = dev("gone-t", &mem);
    tablet.cloud.receive_share("Laptop", &laptop.share_payload(None)).unwrap();
    tablet.cloud.work(T0 + 2);
    let backups_before = cmd(&tablet.cloud, &["backups", "google-1"]).unwrap()["backups"].as_array().unwrap().len();
    // The laptop switches, then is gone before its new heads and backups are in place.
    *flaky.fail.lock().unwrap() = Box::new(|path, mem| (path.starts_with("devices/") || path.starts_with("backups/")) && n0te_cloud::repo::probe(mem).ok().flatten().is_some_and(|v| v.rekeyed_from.is_some()));
    cmd(&laptop, &["protect", "google-1", "prepare"]).unwrap();
    let code = cmd(&laptop, &["recovery-code", "google-1"]).unwrap()["code"].as_str().unwrap().to_string();
    cmd(&laptop, &["protect", "google-1", "on"]).unwrap();
    laptop.work(T0 + 3);
    laptop.shutdown();
    drop(laptop);
    let vf = n0te_cloud::repo::probe(&*mem).unwrap().unwrap();
    assert!(vf.rekeyed_from.is_some(), "switched");
    let new_key = vf.unlock(&code).unwrap();
    // The tablet gets the new code: it puts the laptop's new heads and backups in place.
    cmd(&tablet.cloud, &["unlock", "google-1", &code]).unwrap();
    let list = cmd(&tablet.cloud, &["backups", "google-1"]).unwrap();
    let list = list["backups"].as_array().unwrap();
    assert_eq!(list.len(), backups_before, "every backup readable with the new key");
    for p in mem.paths().into_iter().filter(|p| p.starts_with("devices/") || p.starts_with("backups/")) {
        assert!(new_key.open(&mem.raw(&p).unwrap()).is_ok(), "{p}");
    }
    assert!(mem.paths().iter().all(|p| !p.starts_with("rekey/")), "nothing left staged");
    let file = list.iter().find(|b| b["label"] == "Vorher").unwrap()["file"].as_str().unwrap().to_string();
    cmd(&tablet.cloud, &["restore", "google-1", &file, &nb, "copy"]).unwrap();
    tablet.cloud.work(T0 + 4);
    assert!(cmd(&tablet.cloud, &["status"]).unwrap()["result"].as_str().unwrap().contains("wiederhergestellt"));
    let _ = std::fs::remove_dir_all(laptop_root);
}

/// A device whose first start connected the vault: nothing moves until the choice is made.
fn new_device(name: &str, mem: &Arc<Mem>) -> Dev {
    let root = tmp(name);
    with_google_account(&root, "", "");
    let p = root.join("cloud").join("cloud.json");
    let mut v: Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
    v["accounts"][0]["setup"] = true.into();
    std::fs::write(&p, v.to_string()).unwrap();
    let (cloud, events) = open(&root, name, mem);
    Dev { root, cloud, events }
}

#[test]
fn a_reset_device_gets_its_notebooks_and_configuration_back() {
    let mem = Arc::new(Mem::new());
    let old_root = tmp("setup-old");
    with_google_account(&old_root, "", "");
    let (old, _) = open(&old_root, "tablet-old", &mem);
    let (nb, _) = write_notebook(&old_root, "Analysis");
    assert_eq!(cmd(&old, &["config", "android", "{\"theme\":\"night\"}"]).unwrap()["changed"], true);
    assert_eq!(cmd(&old, &["config", "android", "{\"theme\":\"night\"}"]).unwrap()["changed"], false);
    old.work(T0);
    let file = cmd(&old, &["backups", "google-1"]).unwrap()["backups"][0]["file"].as_str().unwrap().to_string();
    // Changed later: goes up by itself, the backup keeps what it had.
    cmd(&old, &["config", "android", "{\"theme\":\"chalk\"}"]).unwrap();
    let clock = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    old.work(clock.max(T0) + 60);
    old.shutdown();
    drop(old);
    let _ = std::fs::remove_dir_all(&old_root);

    let new = new_device("tablet-new", &mem);
    new.cloud.work(T0 + 100);
    let a = account(&new.cloud);
    assert_eq!((a["state"].as_str(), a["setup"].as_bool()), (Some("ok"), Some(true)), "{a}");
    assert!(Library::open(&new.root).unwrap().notebook_ids().unwrap().is_empty(), "waits for the choice");
    assert!(!mem.paths().iter().any(|p| p.contains("tablet-new")), "and writes nothing");
    let o = cmd(&new.cloud, &["overview", "google-1"]).unwrap();
    assert_eq!(o["notebooks"][&nb], "Analysis");
    assert_eq!(o["configs"].as_array().unwrap().len(), 1);
    assert_eq!((o["configs"][0]["kind"].as_str(), o["configs"][0]["name"].as_str()), (Some("android"), Some("tablet-old")));
    let dev = o["configs"][0]["device"].as_str().unwrap();
    assert_eq!(cmd(&new.cloud, &["config-get", "google-1", dev]).unwrap()["data"], "{\"theme\":\"chalk\"}");
    assert_eq!(cmd(&new.cloud, &["config-get", "google-1", dev, &file]).unwrap()["data"], "{\"theme\":\"night\"}");
    assert!(cmd(&new.cloud, &["config-get", "google-1", "nobody"]).is_err());
    let b = cmd(&new.cloud, &["backups", "google-1"]).unwrap();
    assert_eq!(b["backups"][0]["configs"][0]["name"], "tablet-old");

    cmd(&new.cloud, &["setup", "google-1", "on"]).unwrap();
    new.cloud.work(T0 + 101);
    let a = account(&new.cloud);
    assert_eq!((a["setup"].as_bool(), a["sync"].as_bool()), (Some(false), Some(true)), "{a}");
    assert_eq!(Library::open(&new.root).unwrap().notebook_ids().unwrap(), vec![nb]);
    assert!(new.events.lock().unwrap().iter().any(|e| matches!(e, CloudEvent::Changed(_))));
    assert!(mem.paths().iter().any(|p| p.contains("tablet-new")), "from then on it uploads as usual");
}

#[test]
fn a_new_device_can_leave_the_notebooks_in_the_cloud() {
    let mem = Arc::new(Mem::new());
    let old = new_device("leave-old", &mem);
    write_notebook(&old.root, "Bleibt oben");
    cmd(&old.cloud, &["setup", "google-1", "on"]).unwrap();
    old.cloud.work(T0);
    let new = new_device("leave-new", &mem);
    new.cloud.work(T0 + 1);
    cmd(&new.cloud, &["setup", "google-1", "off"]).unwrap();
    new.cloud.work(T0 + 2);
    new.cloud.work(T0 + 4000);
    let a = account(&new.cloud);
    assert_eq!((a["setup"].as_bool(), a["sync"].as_bool(), a["backup"].as_bool()), (Some(false), Some(false), Some(true)), "{a}");
    assert!(Library::open(&new.root).unwrap().notebook_ids().unwrap().is_empty());
}

#[test]
fn a_setup_that_failed_part_way_goes_on() {
    let mem = Arc::new(Mem::new());
    let old = new_device("part-old", &mem);
    write_notebook(&old.root, "Eins");
    write_notebook(&old.root, "Zwei");
    cmd(&old.cloud, &["setup", "google-1", "on"]).unwrap();
    old.cloud.work(T0);
    // A document's (another object is the head the first backup keeps: nobody misses that here).
    let memory = std::fs::read_dir(old.root.join("cloud").join("vaults")).unwrap().flatten().find(|e| e.path().extension().is_some_and(|x| x == "json")).unwrap().path();
    let memory: Value = serde_json::from_slice(&std::fs::read(memory).unwrap()).unwrap();
    let gone = format!("objects/{}", memory["files"].as_object().unwrap().values().next().unwrap()["o"].as_str().unwrap());
    let kept = mem.raw(&gone).unwrap();
    mem.delete(&gone).unwrap();
    let new = new_device("part-new", &mem);
    new.cloud.work(T0 + 1);
    cmd(&new.cloud, &["setup", "google-1", "on"]).unwrap();
    new.cloud.work(T0 + 2);
    let a = account(&new.cloud);
    assert_eq!((a["setup"].as_bool(), a["state"].as_str()), (Some(true), Some("error")), "{a}");
    // On without it: what came is here, and the account works from then on.
    let other = new_device("part-other", &mem);
    other.cloud.work(T0 + 1);
    cmd(&other.cloud, &["setup", "google-1", "on"]).unwrap();
    other.cloud.work(T0 + 2);
    cmd(&other.cloud, &["setup", "google-1", "rest"]).unwrap();
    other.cloud.work(T0 + 3);
    let a = account(&other.cloud);
    assert_eq!((a["setup"].as_bool(), a["sync"].as_bool()), (Some(false), Some(true)), "{a}");
    assert!(mem.paths().iter().any(|p| p.contains("part-other")));

    mem.put(&gone, &kept).unwrap();
    cmd(&new.cloud, &["setup", "google-1", "on"]).unwrap();
    new.cloud.work(T0 + 3);
    let a = account(&new.cloud);
    assert_eq!((a["setup"].as_bool(), a["state"].as_str()), (Some(false), Some("ok")), "{a}");
    assert_eq!(Library::open(&new.root).unwrap().notebook_ids().unwrap().len(), 2);
}
