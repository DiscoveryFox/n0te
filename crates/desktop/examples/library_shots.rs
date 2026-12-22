//! The library and its dialogs, taken headless at the tablet's size (1280 × 876: the Android
//! screenshots without their status bar, 1 px = 1 dp), to hold them next to the Android app's.
//! Never opens a window and never touches the real library, settings or sync:
//!
//!   cargo run --profile fast -p n0te-desktop --example library_shots -- <out dir>
//!
//! Ink is drawn as GPU meshes, so this wants the wgpu renderer (N0TE_BACKEND=tiny-skia works,
//! without ink).

#[path = "../tests/harness/mod.rs"]
mod harness;

use std::path::PathBuf;
use std::time::Duration;

use harness::Harness;
use iced::Size;
use n0te_core::ink::{Brush, InkPoint};
use n0te_core::notebook::{Background, SheetSpec};
use n0te_core::store::Library;
use n0te_desktop::App;
use n0te_desktop::app::Message;
use n0te_desktop::demo::{self, INK_BLACK, INK_BLUE, INK_RED, Rng};
use n0te_desktop::live::Device;
use n0te_desktop::shelf::{self, Action, Msg, Pick, Target};

const W: f32 = 1280.0;
const H: f32 = 876.0;

fn main() {
    let out = std::path::absolute(PathBuf::from(std::env::args().nth(1).expect("an output folder"))).unwrap();
    assert!(!out.components().any(|c| c.as_os_str() == "docs"), "not into docs/");
    std::fs::create_dir_all(&out).unwrap();
    let scratch = std::env::temp_dir().join(format!("n0te-library-shots-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    for d in ["run", "config", "cache", "home"] {
        std::fs::create_dir_all(scratch.join(d)).unwrap();
    }
    // SAFETY: still one thread; nothing has read the environment yet.
    unsafe {
        std::env::set_var("XDG_RUNTIME_DIR", scratch.join("run"));
        std::env::set_var("XDG_CONFIG_HOME", scratch.join("config"));
        std::env::set_var("XDG_CACHE_HOME", scratch.join("cache"));
        std::env::set_var("HOME", scratch.join("home"));
    }
    stand_in::start(&scratch);
    let root = scratch.join("library");
    let lib = Library::open(&root).unwrap();
    let ids = build(&lib);

    let backend = std::env::var("N0TE_BACKEND").unwrap_or_else(|_| "wgpu".into());
    let mut h = Harness::new(App::new(&root), &backend, Size::new(W, H), 1.0).expect("renderer");
    println!("backend: {}", h.backend());
    h.app.sync = n0te_desktop::live::Session::connect().map(std::sync::Arc::new);
    h.app.devices = vec![Device { id: "tab".into(), name: "Tablet".into(), online: false }];
    // Opened lately, in this order (the "Zuletzt geöffnet" row).
    for (i, t) in ["Neues Notizbuch", "Emulator Test", "Riesenseiten", "Handschrift", "blatt-test", "Gästetest", "Analysis"].iter().enumerate() {
        h.app.settings.lib_opened.push((ids.get(t), 2_000_000_000_000 - i as u64));
    }
    let pictures = n0te_desktop::library::load_pictures(&h.app);
    h.task(pictures);
    let shot = |h: &mut Harness, name: &str| {
        for _ in 0..3 {
            h.events(&[]);
            std::thread::sleep(Duration::from_millis(60));
        }
        h.screenshot(out.join(format!("{name}.png")));
        println!("{name}.png");
    };

    shot(&mut h, "lib1");
    h.message(Message::Shelf(Msg::ListView(true)));
    shot(&mut h, "list");
    h.message(Message::Shelf(Msg::ListView(false)));
    // ⋯ on a card in "Zuletzt geöffnet" (as in the Android picture), then the pointer out of the way.
    let dots = h.bounds_of(shelf::dots_id(&format!("recent-{}", ids.get("Riesenseiten")))).expect("⋯");
    h.click(dots.center());
    shot(&mut h, "cardmenu");
    h.message(Message::Shelf(Msg::CloseMenu));
    h.move_to(iced::Point::new(4.0, H - 4.0));
    h.message(Message::StartCreate);
    shot(&mut h, "create");
    h.message(Message::CancelCreate);
    h.message(Message::StartJoin);
    shot(&mut h, "join");
    h.message(Message::CancelJoin);
    let one = Target::Notebooks(vec![ids.get("Emulator Test")]);
    for (a, name) in [(Action::Rename, "rename"), (Action::Move, "move"), (Action::Tags, "tags"), (Action::Cover, "cover")] {
        h.message(Message::Shelf(Msg::Act(one.clone(), a)));
        shot(&mut h, name);
        h.message(Message::Shelf(Msg::CloseDialog));
        h.message(Message::Shelf(Msg::CloseMenu));
    }
    h.message(Message::Shelf(Msg::Menu(Target::Folder("Uni".into()), iced::Point::ORIGIN)));
    shot(&mut h, "folder-dialog");
    h.message(Message::Shelf(Msg::CloseDialog));
    h.message(Message::Shelf(Msg::Menu(Target::Tag("Mathe".into()), iced::Point::ORIGIN)));
    shot(&mut h, "tag-dialog");
    h.message(Message::Shelf(Msg::CloseDialog));
    h.message(Message::Shelf(Msg::Act(Target::Folder(String::new()), Action::NewFolder)));
    shot(&mut h, "new-folder");
    h.message(Message::Shelf(Msg::CloseDialog));
    h.message(Message::Shelf(Msg::Pick(Pick::Folder("Uni".into()))));
    shot(&mut h, "folder");
    h.message(Message::Shelf(Msg::Pick(Pick::All)));
    h.message(Message::Shelf(Msg::Select(true)));
    h.message(Message::Shelf(Msg::Tick(ids.get("Handschrift"))));
    h.message(Message::Shelf(Msg::Tick(ids.get("blatt-test"))));
    shot(&mut h, "select");
    h.message(Message::Shelf(Msg::Select(false)));
    h.message(Message::Shelf(Msg::Pick(Pick::Home)));
    h.message(Message::ShowImports(true));
    shot(&mut h, "imports");
    h.message(Message::ShowImports(false));
    h.message(Message::ShowHelp(true));
    shot(&mut h, "help");
    h.message(Message::ShowHelp(false));
    h.message(Message::OpenPalette);
    shot(&mut h, "palette");
    h.message(Message::ClosePalette);
    h.app.crash = Some("thread 'main' panicked at src/app.rs:1:1:\nan example\n".into());
    shot(&mut h, "crash");
    h.app.crash = None;
    h.app.status = Some("„Emulator Test“ liegt jetzt in Uni/WS26".into());
    shot(&mut h, "toast");
    h.app.status = None;
    h.message(Message::Open(ids.get("Analysis")));
    h.events(&[]);
    h.message(Message::ShowExport(true));
    shot(&mut h, "export");
    // Picking pages: the map of where they lie.
    h.message(Message::ExportMode(n0te_desktop::app::ExportWhat::Picked));
    shot(&mut h, "export-map");
    h.message(Message::ShowExport(false));
    h.message(Message::Back);

    // An empty library.
    let empty = scratch.join("empty");
    let mut e = Harness::new(App::new(&empty), &backend, Size::new(W, H), 1.0).expect("renderer");
    shot(&mut e, "empty");
}

/// Stands in for n0te-sync on the run's own socket (as in `screenshots.rs`), so the head shows
/// the sync chip: sessions stay open, one-shot requests get "not here".
#[cfg(unix)]
mod stand_in {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;
    use std::path::Path;

    pub fn start(scratch: &Path) {
        let path = n0te_platform::ipc::Endpoint::service().path().to_path_buf();
        assert!(path.starts_with(scratch), "the socket must be the run's own: {}", path.display());
        let listener = UnixListener::bind(&path).expect("socket");
        std::thread::spawn(move || {
            for conn in listener.incoming().flatten() {
                std::thread::spawn(move || {
                    let Ok(read) = conn.try_clone() else { return };
                    let mut lines = BufReader::new(read).lines();
                    let Some(Ok(first)) = lines.next() else { return };
                    if first.contains("\"session\"") {
                        for _ in lines {}
                        return;
                    }
                    let mut conn = conn;
                    let _ = writeln!(conn, "{{\"ok\":false,\"out\":\"(Demo)\"}}");
                });
            }
        });
    }
}

#[cfg(not(unix))]
mod stand_in {
    pub fn start(_: &std::path::Path) {}
}

struct Ids(Vec<(&'static str, String)>);

impl Ids {
    fn get(&self, title: &str) -> String {
        self.0.iter().find(|(t, _)| *t == title).map(|(_, id)| id.clone()).unwrap_or_else(|| panic!("{title}"))
    }
}

/// A library like the one in the Android screenshots: Uni › WS26, a tag, two pinned, pages with
/// writing on them.
fn build(lib: &Library) -> Ids {
    let mut made = Vec::new();
    let analysis = demo::save_into(lib);
    made.push(("Analysis", analysis));
    let mut rng = Rng::new(7);
    for (i, (title, folder, tags, pinned, paper)) in [
        ("Neues Notizbuch", "Uni/WS26", &[][..], false, Background::Grid),
        ("Emulator Test", "Uni/WS26", &["Mathe"][..], false, Background::Grid),
        ("Riesenseiten", "", &[][..], false, Background::Lines),
        ("Handschrift", "", &[][..], true, Background::Lines),
        ("blatt-test", "", &[][..], true, Background::Blank),
        ("Gästetest", "", &[][..], false, Background::Lines),
        ("Skizzen", "Uni", &[][..], false, Background::Dots),
    ]
    .into_iter()
    .enumerate()
    {
        let nb = lib.create_notebook(title).unwrap();
        nb.set_folder(folder).unwrap();
        nb.set_tags(&tags.iter().map(|t| t.to_string()).collect::<Vec<_>>()).unwrap();
        nb.set_pinned(pinned).unwrap();
        let (_, sid) = nb.add_sheet(None, 0, &SheetSpec::a4(paper)).unwrap();
        lib.save_notebook(&nb).unwrap();
        let sheet = lib.load_sheet(&nb.id(), &sid).unwrap();
        // A few lines of writing, a red arrow or two.
        for row in 0..(3 + i % 4) {
            let y = 90.0 + row as f32 * 34.0 + i as f32 * 8.0;
            let mut x = 60.0;
            while x < 420.0 {
                let w = rng.range(30.0, 80.0);
                sheet.add_stroke(pen(if row % 3 == 2 { INK_BLUE } else { INK_BLACK }, 1.7), &demo::word(&mut rng, x, y, w, 6.5, 120)).unwrap();
                x += w + rng.range(9.0, 14.0);
            }
        }
        for k in 0..(i % 3 + 1) {
            let y = 380.0 + k as f32 * 40.0;
            sheet.add_stroke(pen(INK_RED, 2.4), &line(80.0, y, 300.0 + k as f32 * 30.0, y - 10.0, 40)).unwrap();
        }
        lib.save_sheet(&nb.id(), &sid, &sheet).unwrap();
        made.push((title, nb.id()));
    }
    Ids(made)
}

fn pen(color: u32, width: f32) -> Brush {
    Brush { width, thinning: 0.55, color, kind: 0 }
}

fn line(x0: f32, y0: f32, x1: f32, y1: f32, n: usize) -> Vec<InkPoint> {
    (0..n)
        .map(|i| {
            let t = i as f32 / (n - 1) as f32;
            InkPoint { x: x0 + (x1 - x0) * t, y: y0 + (y1 - y0) * t + (t * std::f32::consts::TAU).sin() * 0.5, pressure: 0.6, t_ms: i as u32 * 6 }
        })
        .collect()
}
