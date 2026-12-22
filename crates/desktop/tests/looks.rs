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
    let root = temp_root(tag);
    let lib = Library::open(&root).unwrap();
    let id = demo::save_into(&lib);
    let nb = lib.load_notebook(&id).unwrap();
    nb.set_folder("Uni").unwrap();
    lib.save_notebook(&nb).unwrap();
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
