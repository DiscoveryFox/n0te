//! Geräte arbeiten zusammen on n0te Laptop (pkg G; boards Geraete6 and Zusammen6), headless,
//! with a stand-in for n0te-sync on a socket (Windows: pipe) of its own that writes down what it is asked: the
//! device page and what can be done with a device, "Was überall gleich ist", "Gilt auf 4
//! Geräten · Rückgängig", settings coming from another device, Weitermachen, something copied
//! elsewhere, two views together. With N0TE_TOGETHER_SHOTS=<dir> it leaves pictures there.

mod harness;

use std::io::{BufRead, BufReader, Write};
use std::sync::{Arc, Mutex, OnceLock};

use harness::Harness;
use iced::Size;
use n0te_core::settings_index::Area;
use n0te_core::store::Library;
use n0te_core::together::{ClipStroke, Copied, Now, Place, Role, Topic};
use n0te_desktop::App;
use n0te_desktop::app::{Message, Screen};
use n0te_desktop::live::{Device, LiveEvent, Session};
use n0te_desktop::settings_ui::Msg as S;
use n0te_desktop::together::Msg as T;
use n0te_platform::ipc::{Endpoint, Listener};

/// The design and the socket are the process's: one test at a time.
static TURN: Mutex<()> = Mutex::new(());

/// What n0te-sync was asked, line by line.
fn asked() -> &'static Arc<Mutex<Vec<Vec<String>>>> {
    static ASKED: OnceLock<Arc<Mutex<Vec<Vec<String>>>>> = OnceLock::new();
    ASKED.get_or_init(|| {
        harness::keep_apart();
        let dir = std::env::temp_dir().join(format!("n0te-together-run-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // SAFETY: once, before any harness of this binary starts a thread that reads it.
        // (Windows: another library has its own pipe, never the real service's.)
        unsafe {
            std::env::set_var("XDG_RUNTIME_DIR", &dir);
            std::env::set_var("N0TE_LIBRARY", &dir);
        }
        let listener = Listener::bind(&Endpoint::service()).unwrap();
        let log: Arc<Mutex<Vec<Vec<String>>>> = Arc::default();
        let out = log.clone();
        std::thread::spawn(move || {
            for s in listener.incoming().flatten() {
                let log = out.clone();
                std::thread::spawn(move || {
                    let mut to = s.try_clone().unwrap();
                    let mut session = false;
                    for line in BufReader::new(s).lines().map_while(Result::ok) {
                        let args: Vec<String> = serde_json::from_str(&line).unwrap_or_default();
                        session |= args.first().is_some_and(|a| a == "session");
                        log.lock().unwrap().push(args);
                        if !session {
                            let _ = writeln!(to, r#"{{"ok":true,"out":"{{}}"}}"#);
                        }
                    }
                });
            }
        });
        log
    })
}

/// The last time n0te-sync was asked `cmd` (it hears it on another thread: waited for).
fn heard(cmd: &str) -> Vec<String> {
    for _ in 0..200 {
        if let Some(a) = asked().lock().unwrap().iter().rev().find(|a| a.first().is_some_and(|c| c == cmd)) {
            return a.clone();
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("{cmd} never asked: {:?}", asked().lock().unwrap());
}

fn devices() -> Vec<Device> {
    [("tab", "Tablet", true), ("pc", "Windows-PC", true), ("pad", "iPad", false)].map(|(id, name, online)| Device { id: id.into(), name: name.into(), online }).to_vec()
}

/// n0te with the demo notebook in its library, three own devices, a service.
fn start(tag: &str) -> (Harness, String) {
    asked().lock().unwrap().clear();
    let root = std::env::temp_dir().join(format!("n0te-together-{tag}-{}-{}", std::process::id(), n0te_core::ids::new_id(9)));
    let id = n0te_desktop::demo::save_into(&Library::open(&root).unwrap());
    let size = Size::new(1500.0, 940.0);
    let mut h = Harness::new(App::new(&root), "tiny-skia", size, 1.0).expect("tiny-skia renderer");
    h.message(Message::WindowSize(size));
    h.message(Message::SetTheme("nothing"));
    h.app.sync = Session::connect().map(Arc::new);
    assert!(h.app.sync.is_some());
    h.app.devices = devices();
    h.app.me.device_now = "Laptop".into();
    h.frame();
    (h, id)
}

/// The notebook's pages (sheet ids in order).
fn pages(h: &Harness, id: &str) -> Vec<String> {
    let nb = h.app.lib.load_notebook(id).unwrap();
    nb.outline(true).into_iter().filter_map(|r| if let n0te_core::notebook::OutlineRow::Sheet { sheet_id, .. } = r { Some(sheet_id) } else { None }).collect()
}

fn place(id: &str, sheet: &str, page: u32, at: u64) -> Place {
    Place { notebook: id.into(), title: "Analysis".into(), sheet: sheet.into(), page, viewport: [0.0, 200.0, 595.0, 560.0], zoom: 1.5, at }
}

fn shows(h: &mut Harness, label: &str) -> bool {
    [label.to_string(), n0te_desktop::theme::cased(label), label.to_uppercase(), label.to_lowercase()].iter().any(|l| h.find(l.as_str()).is_some())
}

#[track_caller]
fn assert_shows(h: &mut Harness, labels: &[&str]) {
    let missing: Vec<&&str> = labels.iter().filter(|l| !shows(h, l)).collect();
    assert!(missing.is_empty(), "not on screen: {missing:?}");
}

#[track_caller]
fn click(h: &mut Harness, label: &str) {
    let at = [n0te_desktop::theme::cased(label), label.to_string()].iter().find_map(|l| h.find(l.as_str())).unwrap_or_else(|| panic!("{label:?} not on screen"));
    h.click(at.center());
    // (Events first: a frame leaves out what the page's view tells, as its size.)
    h.events(&[]);
    h.events(&[]);
    h.frame();
}

fn shot(h: &mut Harness, name: &str) {
    if let Ok(dir) = std::env::var("N0TE_TOGETHER_SHOTS") {
        let _ = std::fs::create_dir_all(&dir);
        h.pictures_settle();
        h.screenshot(std::path::Path::new(&dir).join(format!("{name}.png")));
    }
}

fn live(h: &mut Harness, e: LiveEvent) {
    h.message(Message::Live(e));
    h.frame();
}

/// The main pane's page and the view on it.
fn view(h: &Harness) -> (String, [f32; 4]) {
    let Screen::Notebook(s) = &h.app.screen else { panic!("no notebook") };
    let o = s.pane(s.main).unwrap();
    let v = o.camera.view_rect();
    let sheet = o.pages.sheet_at((v.x0 + v.x1) / 2.0, (v.y0 + v.y1) / 2.0).unwrap_or_else(|| panic!("no page at {v:?} of {:?}", o.pages.pages.iter().map(|p| p.placed.rect).take(4).collect::<Vec<_>>())).sheet_id.clone();
    let p = o.pages.pages.iter().find(|p| p.placed.sheet_id == sheet).unwrap().placed.rect;
    (sheet, [v.x0 - p.x0, v.y0 - p.y0, v.x1 - p.x0, v.y1 - p.y0])
}

/// The notebook opened, its page laid out in the window.
fn open(h: &mut Harness, id: &str) {
    h.message(Message::Open(id.into()));
    h.events(&[]);
    h.events(&[]);
}

/// Lets the view arrive where it is easing to.
fn settle(h: &mut Harness) {
    for _ in 0..200 {
        if h.app.follow_anim.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(8));
        h.message(Message::Glide(std::time::Instant::now()));
        h.frame();
    }
}

#[test]
fn the_device_page_shows_what_is_open_where_and_what_can_be_done() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, id) = start("page");
    let sheet = pages(&h, &id)[0].clone();
    live(&mut h, LiveEvent::Now { device: "tab".into(), now: Now { kind: "tablet".into(), place: Some(place(&id, &sheet, 4, 5)), ..Now::default() } });
    live(&mut h, LiveEvent::Now { device: "pc".into(), now: Now { kind: "pc".into(), ..Now::default() } });
    h.app.together.pending.insert("pad".into(), 12);
    h.app.together.last_seen.insert("pad".into(), n0te_desktop::together::now_ms() / 1000 - 86_400);
    h.app.together.battery = Some((82, false));
    h.message(Message::ShowSettings(true));
    h.message(Message::SettingsUi(S::Section(Area::Devices)));
    h.frame();
    shot(&mut h, "geraete");
    assert_shows(&mut h, &["Dieses Gerät", "Akku 82 %", "Tablet", "Analysis, Seite 4", "Gerade abgeglichen", "Windows-PC", "Bibliothek", "iPad", "Seit gestern aus", "12 Änderungen warten"]);
    assert_shows(&mut h, &["Design", "Leisten", "Stift und Gesten", "Seiten, Papier und Ansicht", "Browser", "Überall gleich", "Je Gerät"]);
    // The defaults as drawn.
    let same = |h: &Harness| Topic::SHOWN.map(|t| n0te_desktop::together::topic_same(&h.app, t));
    assert_eq!(same(&h), [true, false, false, true, true]);
    assert!(h.app.together.state.continue_offer && h.app.together.state.clip_everywhere);
    // Tapped: the tablet's choices on the right.
    click(&mut h, "Tablet");
    assert_shows(&mut h, &["Umbenennen", "Anklopfen", "Hier weitermachen: Analysis, Seite 4", "Entfernen"]);
    shot(&mut h, "geraet-angetippt");
    click(&mut h, "Anklopfen");
    assert_eq!(heard("knock")[1..], ["tab"]);
    click(&mut h, "Umbenennen");
    h.message(Message::Together(T::RenameText("Schreibtisch".into())));
    h.frame();
    click(&mut h, "Speichern");
    assert_eq!(heard("rename-device")[1..], ["tab", "Schreibtisch"]);
    assert!(shows(&mut h, "Schreibtisch"), "at once here");
    // Off: nothing that needs it there.
    click(&mut h, "iPad");
    assert_shows(&mut h, &["Anklopfen und Öffnen gehen, sobald es wieder da ist."]);
    // A topic and a switch: said, and told to n0te-sync.
    h.message(n0te_desktop::together::topic_msg("bars", true));
    h.frame();
    assert_shows(&mut h, &["Gilt auf 4 Geräten"]);
    assert_eq!(heard("settings-topic")[2..], ["bars", "1"]);
    h.message(n0te_desktop::together::switch_msg("clip_everywhere", false));
    assert_eq!(heard("settings-switch")[1..], ["clip_everywhere", "0"]);
}

#[test]
fn a_shared_setting_says_where_it_goes_and_can_be_taken_back() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, _) = start("note");
    h.message(Message::ShowSettings(true));
    h.message(Message::SettingsUi(S::Goto("many_panes")));
    let before = h.app.settings.many_panes;
    h.message(Message::SettingsUi(S::Set("many_panes", if before { "0" } else { "1" }.into())));
    h.frame();
    assert_eq!(h.app.settings.many_panes, !before);
    assert_shows(&mut h, &["Gilt auf 4 Geräten", "Rückgängig", "Gilt für", "Alle Geräte", "Ändert sich auf allen 4 Geräten mit."]);
    shot(&mut h, "gilt-auf");
    click(&mut h, "Rückgängig");
    assert_eq!(h.app.settings.many_panes, before, "back, with one tap");
    assert!(!shows(&mut h, "Gilt auf 4 Geräten"));
    // Only here: no word about the others.
    h.message(n0te_desktop::together::key_msg("many_panes", false));
    assert_eq!(heard("settings-key")[2..], ["many_panes", "0"]);
    h.app.together.state.keys.insert("many_panes".into(), false);
    h.message(Message::SettingsUi(S::Set("many_panes", if before { "0" } else { "1" }.into())));
    h.frame();
    assert!(!shows(&mut h, "Gilt auf 4 Geräten"));
    assert_shows(&mut h, &["Nur hier. Wie „Seiten, Papier und Ansicht“ überall gilt: Geräte & Freunde."]);
}

#[test]
fn settings_chosen_on_another_device_are_taken_and_handed_over_again() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, _) = start("take");
    let mine = n0te_desktop::together::mine(&mut h.app);
    assert_eq!(mine.values.get("theme").map(String::as_str), Some("nothing"));
    assert!(["paper", "grid_size", "new_size", "bars", "page_scale"].iter().all(|k| mine.values.contains_key(*k)), "{:?}", mine.values.keys());
    assert!(!mine.values.contains_key("display_name") && !mine.values.contains_key("web_sync_marks"), "a device's own stays");
    let design = include_str!("../../core/designs/ocean.json").replacen("\"ocean\"", "\"meins\"", 1);
    assert_eq!(n0te_core::design::parse(&design).map(|d| d.design.id).ok().as_deref(), Some("meins"));
    let apply = serde_json::json!({ "values": { "theme": "blueprint", "page_scale": "page", "grid_size": "20", "unknown_key": "x" }, "topics": { "pen": true }, "designs": { "meins": design, "../weg": design } });
    h.message(Message::Together(T::Put(Ok(apply.to_string()))));
    assert_eq!((h.app.settings.theme.as_str(), h.app.settings.page_scale.as_str(), h.app.settings.grid_size), ("blueprint", "page", 20.0));
    assert!(n0te_desktop::together::topic_same(&h.app, Topic::Pen));
    assert!(h.app.designs_dir.join("meins.json").exists(), "the own design came along");
    assert!(!h.app.designs_dir.join("../weg.json").exists(), "never out of its folder");
    // An answer that is no answer changes nothing.
    h.message(Message::Together(T::Put(Err("n0te-sync ist weg".into()))));
    assert_eq!(h.app.settings.theme, "blueprint");
    h.message(Message::SetTheme("nothing"));
}

/// "Leisten": each device its own until said otherwise, by the editor's switch or here; then a
/// bar changed on the other device is on this one, whose bar in use stays.
#[test]
fn a_bar_changed_on_another_device_shows_here() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, id) = start("leisten");
    open(&mut h, &id);
    use n0te_desktop::together::{mine, topic_same};
    let of = |h: &mut Harness, k: &str| mine(&mut h.app).values[k].clone();
    assert!(!topic_same(&h.app, Topic::Bars) && of(&mut h, "bars_scope") == "device", "each device its own, as drawn");
    let second = h.app.settings.bars.add_bar("draw", None, false).unwrap();
    let handed = of(&mut h, "bars");
    h.app.settings.bars.active = h.app.settings.bars.bars[0].id.clone();
    assert_eq!(of(&mut h, "bars"), handed, "which bar is in use is this device's own");
    h.app.settings.bars.active = second.clone();
    // The editor's switch and the topic under Geräte & Freunde are one.
    h.message(n0te_desktop::together::topic_msg("bars", true));
    assert_eq!(heard("settings-topic")[2..], ["bars", "1"]);
    assert_eq!(h.app.settings.bars_scope, "all");
    h.message(Message::Bar(n0te_desktop::bar_editor::Msg::Set("bars_scope", "device".into())));
    assert!(!topic_same(&h.app, Topic::Bars) && h.app.settings.bars_scope == "device");
    // Another device's bars: "Wiederholen" gone from "Schreiben", a new name; an editor open here
    // goes on with them.
    let tool = |h: &mut Harness, name: &str| h.bounds_of(n0te_desktop::editor::id(name)).is_some();
    h.app.settings.bars.active = h.app.settings.bars.bars[0].id.clone();
    h.frame();
    assert!(tool(&mut h, "undo") && tool(&mut h, "redo"));
    h.app.settings.bars.active = second.clone();
    h.message(Message::Bar(n0te_desktop::bar_editor::Msg::Open(true)));
    let mut there = h.app.settings.bars.clone();
    let first = there.bars[0].id.clone();
    there.active = first.clone();
    let bar = there.bar_mut(&first).unwrap();
    bar.name = "Vom Tablet".into();
    assert!(bar.remove("redo"));
    let apply = serde_json::json!({ "values": { "bars": there.shared(), "bars_scope": "all" }, "topics": { "bars": true } });
    h.message(Message::Together(T::Put(Ok(apply.to_string()))));
    h.frame();
    let b = &h.app.settings.bars;
    assert_eq!((b.bars[0].name.as_str(), b.active.as_str(), b.bars.len()), ("Vom Tablet", second.as_str(), 2));
    assert!(!b.bars[0].holds("redo") && h.app.bar_edit.open && topic_same(&h.app, Topic::Bars));
    assert_shows(&mut h, &["Vom Tablet"]);
    assert_eq!((of(&mut h, "bars"), of(&mut h, "bars_scope")), (there.shared(), "all".into()), "handed over again as taken");
    h.message(Message::Bar(n0te_desktop::bar_editor::Msg::Open(false)));
    // The bar shown is that one.
    h.app.settings.bars.active = first;
    h.frame();
    assert!(tool(&mut h, "undo") && !tool(&mut h, "redo"));
    // Nothing readable, or an older device's single line: the bars stay.
    let before = h.app.settings.bars.clone();
    for v in [serde_json::json!({ "bars": "{" }), serde_json::json!({ "toolbar": "hide=undo" })] {
        h.message(Message::Together(T::Put(Ok(serde_json::json!({ "values": v }).to_string()))));
        assert_eq!(h.app.settings.bars, before);
    }
}

#[test]
fn weitermachen_opens_the_other_devices_page() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, id) = start("weiter");
    let sheet = pages(&h, &id)[1].clone();
    let now = n0te_desktop::together::now_ms();
    // The tablet was at page 2 and went to its library: its last place counts.
    h.app.together.nows.insert("tab".into(), Now { kind: "tablet".into(), last: Some(place(&id, &sheet, 2, now)), moved: now, closed: true, ..Now::default() });
    h.message(Message::Together(T::Front));
    h.frame();
    assert_shows(&mut h, &["Analysis · Seite 2", "Öffnen"]);
    shot(&mut h, "weitermachen-bibliothek");
    click(&mut h, "Öffnen");
    for _ in 0..60 {
        h.message(Message::Together(T::Show(0)));
        h.events(&[]);
    }
    settle(&mut h);
    let (at, v) = view(&h);
    assert_eq!(at, sheet, "that page");
    assert!((v[3] + v[1] - 760.0).abs() < 120.0, "around the same spot: {v:?}");
    assert!(!shows(&mut h, "Öffnen"), "the offer went");
    // In the notebook itself the chip is as short as drawn.
    let first = pages(&h, &id)[0].clone();
    h.app.together.nows.insert("tab".into(), Now { kind: "tablet".into(), place: Some(place(&id, &first, 1, now + 60_000)), moved: now + 60_000, ..Now::default() });
    h.message(Message::Together(T::Front));
    h.frame();
    assert_shows(&mut h, &["Seite 1", "Öffnen"]);
    shot(&mut h, "weitermachen");
    h.message(Message::Together(T::Dismiss));
    h.message(Message::Together(T::Front));
    h.frame();
    assert!(!shows(&mut h, "Öffnen"), "put away stays away");
}

#[test]
fn what_was_copied_there_is_pasted_here() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, id) = start("kopiert");
    open(&mut h, &id);
    let samples: Vec<u8> = [[0.0f32, 0.0, 0.5, 0.0], [40.0, 20.0, 0.5, 30.0]].iter().flatten().flat_map(|f| f.to_le_bytes()).collect();
    let ink = vec![ClipStroke { width: 2.0, thinning: 0.5, color: 0xFF11_1111, kind: 0, samples }];
    live(&mut h, LiveEvent::Copied { name: "Tablet".into(), copied: Copied { png: Vec::new(), text: "hallo".into(), ink, w: 40.0, h: 20.0 }, clip: true });
    assert_shows(&mut h, &["Von Tablet kopiert · in jedem Programm einfügen"]);
    shot(&mut h, "kopiert");
    assert_eq!((h.app.tablet.clip.len(), h.app.tablet.clip[0].1.len()), (1, 2));
    assert!((h.app.tablet.clip[0].1[1].x - 40.0).abs() < 1e-3);
    // A cut-out: a picture for the paste (its size as copied).
    let mut png = Vec::new();
    image::RgbaImage::from_pixel(8, 6, image::Rgba([200, 30, 30, 255])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    live(&mut h, LiveEvent::Copied { name: "Tablet".into(), copied: Copied { png, text: String::new(), ink: Vec::new(), w: 120.0, h: 90.0 }, clip: true });
    let (_, w, hh) = h.app.tablet.clip_image.clone().expect("a picture");
    assert_eq!((w, hh, h.app.tablet.clip.len()), (120.0, 90.0, 0));
}

#[test]
fn a_bar_at_the_bottom_covers_neither_the_chip_nor_a_toast() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, id) = start("unten");
    h.app.settings.bars.bars.iter_mut().for_each(|b| b.place = n0te_core::bars::Place::Bottom);
    open(&mut h, &id);
    h.message(Message::Together(T::Pair("tab".into(), Role::Screen)));
    h.app.status = Some("Gemerkt".into());
    for _ in 0..3 {
        h.events(&[]);
        h.frame();
    }
    let bar = h.app.bar.rect.get();
    assert!(bar.width > 0.0 && bar.y > 700.0, "at the bottom: {bar:?}");
    for label in ["Tablet ist dein Stift", "Gemerkt"] {
        let chip = h.find(label).expect(label);
        assert!(chip.y + chip.height < bar.y, "{label}: {chip:?} above {bar:?}");
    }
    shot(&mut h, "tablet-als-stift-leiste-unten");
}

#[test]
fn the_tablet_as_the_laptops_pen_and_apart_again() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, id) = start("stift");
    open(&mut h, &id);
    let sheets = pages(&h, &id);
    let outline = |h: &Harness| matches!(&h.app.screen, Screen::Notebook(s) if s.pane(s.main).unwrap().sidebar);
    let was = outline(&h);
    h.message(Message::Together(T::Pair("tab".into(), Role::Screen)));
    h.frame();
    assert_eq!(heard("together")[1..], ["tab".to_string(), id.clone(), Role::Screen.mode().to_string(), "1".into()]);
    assert_shows(&mut h, &["Tablet ist dein Stift", "Trennen"]);
    assert!(h.app.status.is_none(), "said once, by the chip");
    assert!(!outline(&h), "the page has the room");
    settle(&mut h);
    // The page is as wide as the screen.
    let (_, v) = view(&h);
    assert!(v[2] - v[0] < 700.0, "big: {v:?}");
    shot(&mut h, "tablet-als-stift");
    // The pen turns the page: this one goes along; what it writes out of sight comes into view.
    let small = [100.0, 100.0, 300.0, 240.0];
    live(&mut h, LiveEvent::Presence { device: "tab".into(), notebook: id.clone(), sheet: Some(sheets[1].clone()), viewport: small, zoom: 3.0, laser: None });
    settle(&mut h);
    let (at, v) = view(&h);
    assert_eq!(at, sheets[1]);
    assert!(v[2] - v[0] > 500.0, "the whole width, however far the pen zoomed in: {v:?}");
    // The other one ends it: everything as before.
    live(&mut h, LiveEvent::Together { device: "tab".into(), notebook: id.clone(), mode: 0, on: false });
    assert!(h.app.together.pair.is_none());
    assert_eq!(outline(&h), was, "the outline is back as it was");
    assert!(!shows(&mut h, "Trennen"));
    // Asked from there: this one becomes the writing surface.
    live(&mut h, LiveEvent::Together { device: "tab".into(), notebook: id.clone(), mode: Role::Screen.mode(), on: true });
    assert_eq!(h.app.together.pair.as_ref().map(|p| p.role), Some(Role::Pen));
    assert_shows(&mut h, &["Schreibfläche für Tablet"]);
    click(&mut h, "Trennen");
    assert!(h.app.together.pair.is_none());
}

/// The designs travel: the folders' own designs as core writes them, both ways.
#[test]
fn folder_designs_travel_between_own_devices() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, _) = start("folders");
    h.app.settings.folder_rules = "Uni\twerkbank".into();
    let mine = n0te_desktop::together::mine(&mut h.app);
    assert_eq!(mine.values.get("folder_rules").map(String::as_str), Some("Uni\twerkbank"));
    assert!(["folder_designs", "day_night", "night_design", "night_when", "sounds_on"].iter().all(|k| mine.values.contains_key(*k)), "{:?}", mine.values.keys());
    let apply = serde_json::json!({ "values": { "folder_rules": "Uni\tglas\nSchule\tarcade", "night_design": "glas" } });
    h.message(Message::Together(T::Put(Ok(apply.to_string()))));
    assert_eq!(h.app.settings.folder_rules, "Uni\tglas\nSchule\tarcade");
    assert_eq!(h.app.settings.night_design, "glas");
    h.message(Message::SetTheme("nothing"));
}

/// A device in a notebook with a long title: the title is shortened, the page stays; and before
/// the service has told the paired devices nothing says there are none.
#[test]
fn a_long_title_leaves_the_page_and_no_devices_is_said_only_when_told() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, id) = start("long");
    let sheet = pages(&h, &id)[0].clone();
    let mut at = place(&id, &sheet, 12, 5);
    at.title = "Mathematische Methoden der Quantenmechanik II".into();
    live(&mut h, LiveEvent::Now { device: "tab".into(), now: Now { kind: "tablet".into(), place: Some(at.clone()), ..Now::default() } });
    h.message(Message::ShowSettings(true));
    h.message(Message::SettingsUi(S::Section(Area::Devices)));
    h.frame();
    shot(&mut h, "geraete-langer-titel");
    assert!(h.find(format!("{}, Seite 12", at.title).as_str()).is_none(), "too long for the tile");
    let cut = (4..at.title.chars().count()).map(|n| format!("{}…, Seite 12", at.title.chars().take(n).collect::<String>().trim_end())).find_map(|t| h.find(t.as_str()));
    let cut = cut.expect("shortened, with its page");
    // (Four tiles beside the list: none is wider than a quarter of the window.)
    assert!(cut.width > 60.0 && cut.width < 1500.0 / 4.0, "{cut:?}");
    let none = "Noch kein Tablet gekoppelt: „Gerät dazu“, dann auf dem Tablet den QR-Code scannen.";
    h.app.devices.clear();
    h.app.devices_known = false;
    h.frame();
    assert!(h.find(none).is_none(), "not told yet");
    h.app.devices_known = true;
    h.frame();
    assert!(h.find(none).is_some());
}

/// The devices' screens wear the design: pictures with N0TE_TOGETHER_SHOTS, one set per world.
#[test]
fn the_devices_screens_wear_every_world() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    for design in ["skizzenbuch", "arcade", "glas", "werkbank", "terminal"] {
        let (mut h, id) = start(design);
        let theme = n0te_desktop::theme::all().into_iter().find(|t| t.id == design).unwrap();
        h.message(Message::SetTheme(theme.id.as_str()));
        let sheets = pages(&h, &id);
        let now = n0te_desktop::together::now_ms();
        h.app.together.nows.insert("tab".into(), Now { kind: "tablet".into(), place: Some(place(&id, &sheets[1], 2, now)), moved: now, ..Now::default() });
        h.app.together.battery = Some((82, false));
        h.message(Message::Together(T::Front));
        h.frame();
        shot(&mut h, &format!("{design}-weitermachen"));
        h.message(Message::ShowSettings(true));
        h.message(Message::SettingsUi(S::Section(Area::Devices)));
        h.frame();
        click(&mut h, "Tablet");
        h.message(n0te_desktop::together::topic_msg("bars", true));
        h.frame();
        shot(&mut h, &format!("{design}-geraete"));
        h.message(Message::ShowSettings(false));
        open(&mut h, &id);
        h.message(Message::Together(T::Pair("tab".into(), Role::Screen)));
        h.frame();
        settle(&mut h);
        shot(&mut h, &format!("{design}-stift"));
        h.message(Message::SetTheme("nothing"));
    }
}
