//! Designs for the whole app (1.0), headless: every world draws the library, the settings, a
//! menu and the Werkstatt; the Werkstatt saves a copy and cancels back; a folder's own design
//! follows the library. With N0TE_LOOK_SHOTS=<dir> it leaves pictures (to compare with the
//! boards).

mod harness;

use harness::Harness;
use iced::Size;
use n0te_core::design::{self, CLASSICS, WORLDS};
use n0te_core::store::Library;
use n0te_desktop::app::Message;
use n0te_desktop::settings_ui::Msg as Settings;
use n0te_desktop::shelf::{Msg as Shelf, Pick};
use n0te_desktop::workshop::Msg as Workshop;
use n0te_desktop::{App, demo, theme};

/// The designs are app-wide: one test at a time.
static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn temp_root(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("n0te-looks-{tag}-{}-{}", std::process::id(), n0te_core::ids::new_id(9)))
}

/// A library with the demo notebook in the folder "Uni".
fn library(tag: &str) -> Harness {
    library_of(tag, 1)
}

/// The same with `n` notebooks.
fn library_of(tag: &str, n: usize) -> Harness {
    let root = temp_root(tag);
    let lib = Library::open(&root).unwrap();
    for _ in 0..n {
        let id = demo::save_into(&lib);
        let nb = lib.load_notebook(&id).unwrap();
        nb.set_folder("Uni").unwrap();
        lib.save_notebook(&nb).unwrap();
    }
    let size = Size::new(1440.0, 900.0);
    let mut h = Harness::new(App::new(&root), "tiny-skia", size, 1.0).expect("tiny-skia renderer");
    h.message(Message::WindowSize(size));
    h.frame();
    h
}

fn wear(h: &mut Harness, id: &str) {
    let t = theme::all().into_iter().find(|t| t.id == id).unwrap_or_else(|| panic!("no design {id}"));
    h.message(Message::SetTheme(t.id.as_str()));
    h.frame();
}

fn shot(h: &mut Harness, name: &str) {
    h.frame();
    if let Ok(dir) = std::env::var("N0TE_LOOK_SHOTS") {
        let _ = std::fs::create_dir_all(&dir);
        h.screenshot(std::path::Path::new(&dir).join(format!("{name}.png")));
    }
}

#[test]
fn every_world_draws_library_settings_and_workshop() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = library("worlds");
    let ids: Vec<String> = design::builtins()[CLASSICS..CLASSICS + WORLDS].iter().map(|d| d.id.clone()).chain(["nothing".to_string(), "light".to_string()]).collect();
    for id in &ids {
        wear(&mut h, id);
        assert_eq!(theme::p().id, id.as_str());
        shot(&mut h, &format!("{id}-library"));
        h.message(Message::ShowSettings(true));
        h.message(Message::SettingsUi(Settings::Section(n0te_core::settings_index::Area::Design)));
        shot(&mut h, &format!("{id}-settings"));
        h.message(Message::ShowSettings(false));
        h.message(Message::Workshop(Workshop::Open));
        assert!(h.app.workshop.is_some());
        shot(&mut h, &format!("{id}-workshop"));
        h.message(Message::Workshop(Workshop::Cancel));
        assert!(h.app.workshop.is_none());
        assert_eq!(theme::p().id, id.as_str(), "cancel brings the design back");
    }
    wear(&mut h, "nothing");
}

/// On and off are told apart in every design: the switch's track, its knob on it, the filled part
/// of a slider, the chosen one of a few (Terminal's and Arcade's bright lines made off look on).
#[test]
fn what_is_on_never_looks_off() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = library_of("controls", 2);
    let rgb = |c: iced::Color| {
        let [r, g, b, _] = c.into_rgba8();
        (r as u32) << 16 | (g as u32) << 8 | b as u32
    };
    let apart = |a, b| design::contrast(rgb(a), rgb(b));
    let ids: Vec<String> = theme::all().into_iter().map(|t| t.id.clone()).collect();
    let worlds: Vec<String> = design::builtins()[CLASSICS..CLASSICS + WORLDS].iter().map(|d| d.id.clone()).collect();
    assert_eq!(worlds.len(), 7);
    for id in &ids {
        wear(&mut h, id);
        for mono in [false, true] {
            let ((on, knob_on), (off, knob_off)) = (theme::switch_colours(mono, true), theme::switch_colours(mono, false));
            assert!(apart(on, off) > 1.4, "{id} (mono {mono}): the track on {on:?}, off {off:?}");
            assert!(apart(on, knob_on) > 1.4, "{id} (mono {mono}): the knob {knob_on:?} on {on:?}");
            assert!(apart(off, knob_off) > 1.15, "{id} (mono {mono}): the knob {knob_off:?} off {off:?}");
        }
        assert!(apart(theme::p().accent, theme::off_track()) > 1.4, "{id}: a slider's filled part and its rest");
        assert!(apart(theme::p().text, theme::p().chrome) > 3.0, "{id}: the chosen one of a few");
        if worlds.contains(id) {
            h.message(Message::ShowSettings(true));
            for area in [n0te_core::settings_index::Area::Pen, n0te_core::settings_index::Area::Pages] {
                h.message(Message::SettingsUi(Settings::Section(area)));
                shot(&mut h, &format!("{id}-regler-{area:?}"));
            }
            // A switch's row picked: "An | Aus" and "Gilt für"; the big choices as tiles.
            for key in ["page_scale", "snip_paper"] {
                h.message(Message::SettingsUi(Settings::Goto(key)));
                shot(&mut h, &format!("{id}-wahl-{key}"));
            }
            h.message(Message::ShowSettings(false));
            // Ticks: one card picked, one not.
            h.message(Message::Shelf(Shelf::Pick(Pick::All)));
            h.message(Message::Shelf(Shelf::Select(true)));
            let first = h.app.entries[0].id.clone();
            h.message(Message::Shelf(Shelf::Tick(first)));
            shot(&mut h, &format!("{id}-haken"));
            h.message(Message::Shelf(Shelf::Select(false)));
        }
    }
    wear(&mut h, "nothing");
}

#[test]
fn the_workshop_saves_a_copy_as_an_imported_design() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = library("save");
    wear(&mut h, "nothing");
    let before = design::load_dir(&h.app.designs_dir).len();
    h.message(Message::Workshop(Workshop::Open));
    h.message(Message::Workshop(Workshop::Name("Meins".into())));
    h.message(Message::Workshop(Workshop::Set("corners", "cut".into())));
    h.message(Message::Workshop(Workshop::Surprise));
    h.message(Message::Workshop(Workshop::Fix));
    h.frame();
    h.message(Message::Workshop(Workshop::Save));
    h.frame();
    assert!(h.app.workshop.is_none(), "saved: {:?}", h.app.status);
    let saved = design::load_dir(&h.app.designs_dir);
    assert_eq!(saved.len(), before + 1);
    assert!(saved.iter().any(|d| d.name == "Meins"));
    assert_ne!(theme::p().id, "nothing", "the new design is shown");
    wear(&mut h, "nothing");
}

#[test]
fn a_folder_has_its_own_design_while_it_shows() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = library("folder");
    wear(&mut h, "nothing");
    h.app.settings.folder_designs = true;
    h.app.settings.folder_rules = n0te_core::design_pick::format_folders(&[("Uni".to_string(), "werkbank".to_string())]);
    h.message(Message::Shelf(Shelf::Pick(Pick::Folder("Uni".into()))));
    h.frame();
    assert_eq!(theme::p().id, "werkbank");
    shot(&mut h, "folder-werkbank");
    h.message(Message::Shelf(Shelf::Pick(Pick::Home)));
    h.frame();
    assert_eq!(theme::p().id, "nothing");
}
