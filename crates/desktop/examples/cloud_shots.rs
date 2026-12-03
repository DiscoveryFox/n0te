//! SETTINGS › Cloud & Backup and the test mode, end to end and headless: a real n0te-sync
//! service in a home of its own (never the real one, no network: a folder is the cloud), a
//! folder account connected through it, a backup taken, and the screens photographed.
//!
//!   cargo build --profile fast -p n0te-sync
//!   cargo run --profile fast -p n0te-desktop --example cloud_shots -- <out dir>

#[path = "../tests/harness/mod.rs"]
mod harness;

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use harness::Harness;
use iced::Size;
use n0te_core::ink::{Brush, InkPoint};
use n0te_core::notebook::{Background, SheetSpec};
use n0te_core::store::Library;
use n0te_desktop::app::Message;
use n0te_desktop::cloud_ui::Msg as Cloud;
use n0te_desktop::settings_ui::{Msg, Section};
use n0te_desktop::App;

fn sync_bin() -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    // target/fast/examples/cloud_shots → target/fast/n0te-sync
    exe.parent().unwrap().parent().unwrap().join("n0te-sync")
}

fn cli(args: &[&str]) -> String {
    let out = Command::new(sync_bin()).args(args).output().expect("n0te-sync");
    String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
}

fn wait(what: &str, mut f: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while Instant::now() < deadline {
        if f() {
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    panic!("timed out: {what}");
}

fn notebook(lib: &Library, title: &str, strokes: usize) {
    let nb = lib.create_notebook(title).unwrap();
    let (_, s) = nb.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
    lib.save_notebook(&nb).unwrap();
    let sh = lib.load_sheet(&nb.id(), &s).unwrap();
    for i in 0..strokes {
        let y = 60.0 + i as f32 * 14.0;
        sh.add_stroke(Brush::default(), &(0..30).map(|k| InkPoint { x: 50.0 + k as f32 * 6.0, y: y + (k as f32 * 0.7).sin() * 3.0, pressure: 0.5, t_ms: k * 8 }).collect::<Vec<_>>()).unwrap();
    }
    lib.save_sheet(&nb.id(), &s, &sh).unwrap();
}

struct Service(Child);

impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn shot(h: &mut Harness, dir: &Path, name: &str) {
    for _ in 0..3 {
        h.frame();
    }
    h.screenshot(dir.join(name));
    println!("{}", dir.join(name).display());
}

fn main() {
    let out = std::path::absolute(PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "target/cloud-shots".into()))).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    let scratch = std::env::temp_dir().join(format!("n0te-cloud-shots-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    for d in ["run", "config", "cache", "home", "library"] {
        std::fs::create_dir_all(scratch.join(d)).unwrap();
    }
    // SAFETY: one thread so far; the service (a child) and the app read these.
    unsafe {
        std::env::set_var("XDG_RUNTIME_DIR", scratch.join("run"));
        std::env::set_var("XDG_CONFIG_HOME", scratch.join("config"));
        std::env::set_var("XDG_CACHE_HOME", scratch.join("cache"));
        std::env::set_var("XDG_DATA_HOME", scratch.join("home"));
        std::env::set_var("HOME", scratch.join("home"));
        std::env::set_var("N0TE_LIBRARY", scratch.join("library"));
        std::env::set_var("N0TE_SYNC_LOCAL_ONLY", "1");
        std::env::set_var("N0TE_DEVICE_NAME", "Laptop");
    }
    let root = scratch.join("library");
    let lib = Library::open(&root).unwrap();
    notebook(&lib, "Analysis I", 12);
    notebook(&lib, "Lineare Algebra", 8);
    notebook(&lib, "Physik", 5);

    let _service = Service(Command::new(sync_bin()).arg("run").spawn().expect("n0te-sync run"));
    wait("the service answers", || cli(&["status"]).contains("Gerät"));
    let folder = scratch.join("iCloud Drive").join("n0te");
    println!("{}", cli(&["cloud", "connect", "folder", folder.to_str().unwrap()]));
    wait("the first backup", || folder.join("backups").read_dir().map(|mut d| d.next().is_some()).unwrap_or(false));
    println!("{}", cli(&["cloud", "backup-now", "folder-1", "Vor der Klausur"]));
    wait("the second backup", || folder.join("backups").read_dir().map(|d| d.count() >= 2).unwrap_or(false));
    let status = cli(&["cloud", "status"]);
    assert!(status.contains("\"state\":\"ok\""), "{status}");

    let backend = std::env::var("N0TE_BACKEND").unwrap_or_else(|_| "tiny-skia".into());
    let mut h = Harness::new(App::new(&root), &backend, Size::new(1280.0, 1500.0), 1.0).expect("renderer");
    h.app.sync = n0te_desktop::live::Session::connect().map(std::sync::Arc::new);
    assert!(h.app.sync.is_some(), "connected to the scratch service");
    h.message(Message::ShowSettings(true));
    h.message(Message::SettingsUi(Msg::Section(Section::Cloud)));
    wait("the status arrives", || {
        h.frame();
        h.app.cloud.status.is_some()
    });
    let s = h.app.cloud.status.clone().unwrap();
    assert_eq!(s["accounts"][0]["state"], "ok", "{s}");
    assert_eq!(s["accounts"][0]["recovery_unconfirmed"], true);
    shot(&mut h, &out, "cloud-settings.png");

    h.message(Message::Cloud(Cloud::ShowCode("folder-1".into())));
    wait("the code is shown", || {
        h.frame();
        h.app.cloud.shown_code.is_some()
    });
    shot(&mut h, &out, "cloud-recovery-code.png");

    h.message(Message::Cloud(Cloud::Backups("folder-1".into())));
    wait("the backups are listed", || {
        h.frame();
        !h.app.cloud.loading_backups && h.app.cloud.backups.as_ref().is_some_and(|(_, l)| l.len() >= 2)
    });
    let first = h.app.cloud.backups.as_ref().unwrap().1[0]["file"].as_str().unwrap().to_string();
    h.message(Message::Cloud(Cloud::OpenBackup(Some(first.clone()))));
    shot(&mut h, &out, "cloud-backups.png");

    // Restoring a notebook as a copy through the screen: confirm, then the library has four.
    let nb = h.app.cloud.backups.as_ref().unwrap().1[0]["notebooks"].as_object().unwrap().keys().next().unwrap().clone();
    h.message(Message::Cloud(Cloud::Ask(n0te_desktop::cloud_ui::Confirm::Restore("folder-1".into(), first, Some(nb), "copy"))));
    shot(&mut h, &out, "cloud-confirm.png");
    h.message(Message::Cloud(Cloud::Confirmed));
    wait("the copy is in the library", || Library::open(&root).unwrap().notebook_ids().unwrap().len() == 4);
    println!("restored as a copy: {} notebooks", Library::open(&root).unwrap().notebook_ids().unwrap().len());

    // The test mode: on, a few things done, the record shared as a zip.
    h.message(Message::SettingsUi(Msg::Section(Section::Diagnose)));
    h.message(Message::Cloud(Cloud::DiagToggle(true)));
    assert!(n0te_platform::diag::enabled());
    h.message(Message::SettingsUi(Msg::Section(Section::Cloud)));
    h.message(Message::SettingsUi(Msg::Section(Section::Diagnose)));
    h.message(Message::Cloud(Cloud::DiagRefresh));
    shot(&mut h, &out, "diag-test-mode.png");
    let zip = n0te_platform::diag::export(&out, &[]).unwrap();
    println!("record: {} ({} bytes)", zip.display(), std::fs::metadata(&zip).unwrap().len());
    h.message(Message::Cloud(Cloud::DiagToggle(false)));
    let _ = std::fs::remove_dir_all(&scratch);
}
