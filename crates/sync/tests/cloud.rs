//! The cloud inside the engine: an account signed in on one device reaches the paired device
//! over the direct, encrypted connection (sign in once), and both then sync through the cloud;
//! changes the cloud brings in are reported like those of a directly connected device. The
//! cloud is in memory (never the network); the devices talk over iroh on localhost.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use n0te_cloud::backend::{Backend, Mem};
use n0te_core::ink::{Brush, InkPoint};
use n0te_core::notebook::{Background, SheetSpec};
use n0te_core::store::Library;
use n0te_sync::{Engine, EngineOptions, Event};

fn root(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("n0te-sync-cloud-{tag}-{}-{}", std::process::id(), n0te_core::ids::new_id(21)))
}

fn wait(what: &str, mut f: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        if f() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("timed out waiting for: {what}");
}

fn engine(root: &Path, name: &str, mem: &Arc<Mem>, events: Option<Arc<std::sync::Mutex<Vec<Event>>>>) -> Engine {
    let mut o = EngineOptions::new(name);
    o.local_only = true;
    let m = mem.clone();
    o.cloud_backends = Some(Arc::new(move |_a, _t| Ok(m.clone() as Arc<dyn Backend>)));
    if let Some(ev) = events {
        o.listener = Some(Arc::new(move |e| ev.lock().unwrap().push(e)));
    }
    Engine::start(root, o).expect("engine")
}

fn cmd(e: &Engine, args: &[&str]) -> serde_json::Value {
    e.cloud_command(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap()
}

#[test]
fn an_account_reaches_the_paired_device_and_both_sync_through_the_cloud() {
    let mem = Arc::new(Mem::new());
    let (ra, rb) = (root("laptop"), root("tablet"));
    // The laptop signed in to Google (the token is never used: the cloud is memory). Its
    // settings are shorter than the defaults, so the test needn't wait minutes.
    std::fs::create_dir_all(ra.join("cloud")).unwrap();
    let settings = serde_json::json!({
        "accounts": [{ "id": "google-1", "kind": "google", "label": "anna@example.org",
            "token": { "access": "x", "refresh": "y", "expires": 4_000_000_000u64 } }],
        "pull_every_s": 15, "push_after_s": 0,
        "last_version": env!("CARGO_PKG_VERSION"),
    });
    std::fs::write(ra.join("cloud").join("cloud.json"), settings.to_string()).unwrap();
    let lib_a = Library::open(&ra).unwrap();
    let nb = lib_a.create_notebook("Über die Cloud").unwrap();
    let (_, sheet) = nb.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
    lib_a.save_notebook(&nb).unwrap();

    let a = engine(&ra, "Laptop", &mem, None);
    wait("the laptop's vault is made and its library uploaded", || cmd(&a, &["status"])["accounts"][0]["state"] == "ok" && mem.paths().iter().any(|p| p.starts_with("devices/")));

    let events = Arc::new(std::sync::Mutex::new(Vec::new()));
    std::fs::create_dir_all(rb.join("cloud")).unwrap();
    std::fs::write(rb.join("cloud").join("cloud.json"), serde_json::json!({ "pull_every_s": 15, "push_after_s": 0 }).to_string()).unwrap();
    let b = engine(&rb, "Tablet", &mem, Some(events.clone()));
    assert!(cmd(&b, &["status"])["accounts"].as_array().unwrap().is_empty());

    // Pairing: the account comes along over the direct connection.
    let code = a.pair_code().unwrap();
    b.accept_pair(&code).unwrap();
    wait("the tablet got the laptop's account", || {
        let s = cmd(&b, &["status"]);
        s["accounts"].as_array().is_some_and(|l| l.len() == 1) && s["accounts"][0]["state"] == "ok"
    });
    let acc = cmd(&b, &["status"])["accounts"][0].clone();
    assert_eq!(acc["shared_from"], "Laptop");
    assert_eq!(acc["label"], "anna@example.org");
    assert!(events.lock().unwrap().iter().any(|e| matches!(e, Event::CloudChanged)));

    // Then the devices part (the laptop goes away): changes still travel through the cloud.
    drop(a);
    let sh = lib_a.load_sheet(&nb.id(), &sheet).unwrap();
    sh.add_stroke(Brush::default(), &[InkPoint { x: 1.0, y: 1.0, pressure: 0.5, t_ms: 0 }, InkPoint { x: 9.0, y: 3.0, pressure: 0.5, t_ms: 9 }]).unwrap();
    lib_a.save_sheet(&nb.id(), &sheet, &sh).unwrap();
    let a = engine(&ra, "Laptop", &mem, None);
    // The tablet goes offline from the laptop (a different network): only the cloud connects.
    a.remove_device(&b.node_id()).unwrap();
    cmd(&a, &["sync-now"]);
    wait("the stroke reached the tablet through the cloud", || Library::open(&rb).ok().and_then(|l| l.load_sheet(&nb.id(), &sheet).ok()).is_some_and(|s| s.len() == 1));
    wait("the tablet's app was told to reload", || events.lock().unwrap().iter().any(|e| matches!(e, Event::RemoteChanged { notebook, .. } if *notebook == nb.id())));

    // A backup taken on the tablet lists the notebook.
    let id = acc["id"].as_str().unwrap().to_string();
    cmd(&b, &["backup-now", &id, "Test"]);
    wait("the backup is there", || cmd(&b, &["backups", &id])["backups"].as_array().is_some_and(|l| l.iter().any(|x| x["label"] == "Test" && x["notebooks"].as_object().is_some_and(|n| n.contains_key(&nb.id())))));
    drop((a, b));
    let _ = std::fs::remove_dir_all(ra);
    let _ = std::fs::remove_dir_all(rb);
}
