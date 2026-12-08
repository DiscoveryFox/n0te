//! n0te Laptop's handling on touch screens and in small windows (headless, no window): the
//! touch keyboard following text fields, the pages gliding after a swipe, the zoom lock of each
//! pane, small windows, new folders, dragging pages in the outline, pictures.

mod harness;

use harness::Harness;
use iced::keyboard::key::Named;
use iced::{Point, Size};
use n0te_core::store::Library;
use n0te_desktop::app::{Message, Screen};
use n0te_desktop::{App, demo};

fn temp_root(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("n0te-handling-{tag}-{}-{}", std::process::id(), n0te_core::ids::new_id(9)))
}

/// A library with the demo notebook, opened, in a window of `size`.
fn opened_in(tag: &str, size: Size) -> Harness {
    let root = temp_root(tag);
    let id = demo::save_into(&Library::open(&root).unwrap());
    let mut h = Harness::new(App::new(&root), "tiny-skia", size, 1.0).expect("tiny-skia renderer");
    h.message(Message::Open(id));
    h.events(&[]);
    h.events(&[]);
    h
}

fn opened(tag: &str) -> Harness {
    opened_in(tag, Size::new(1600.0, 900.0))
}

fn open(h: &Harness) -> &n0te_desktop::app::Open {
    match &h.app.screen {
        Screen::Notebook(o) => o,
        Screen::Library => panic!("no notebook open"),
    }
}

/// Four notebooks in folders (Uni/WS26, Uni/SS25, none), the library on "Alle".
fn organised(tag: &str) -> (Harness, std::path::PathBuf, std::collections::HashMap<&'static str, String>) {
    organised_in(tag, Size::new(1600.0, 900.0))
}

fn organised_in(tag: &str, size: Size) -> (Harness, std::path::PathBuf, std::collections::HashMap<&'static str, String>) {
    let root = temp_root(tag);
    let lib = Library::open(&root).unwrap();
    let mut ids = std::collections::HashMap::new();
    for (title, folder) in [("Analysis", "Uni/WS26"), ("Algebra", "Uni/WS26"), ("Physik", "Uni/SS25"), ("Ideen", "")] {
        let nb = lib.create_notebook(title).unwrap();
        nb.set_folder(folder).unwrap();
        lib.save_notebook(&nb).unwrap();
        ids.insert(title, nb.id());
    }
    let mut h = Harness::new(App::new(&root), "tiny-skia", size, 1.0).expect("tiny-skia renderer");
    h.message(Message::Shelf(n0te_desktop::shelf::Msg::Pick(n0te_desktop::shelf::Pick::All)));
    (h, root, ids)
}

/// What the window's event subscription says about a press and a lift (the harness runs no
/// subscriptions): a finger or the pen (`touch`), else the mouse.
fn pressed_and_lifted(h: &mut Harness, touch: bool) {
    h.message(Message::Pressed(touch));
    h.message(Message::Lifted(touch));
}

// --- 3: the touch keyboard ---------------------------------------------------------------------

#[test]
fn the_touch_keyboard_follows_a_text_field_tapped_with_a_finger() {
    use n0te_desktop::shelf::{self, Action};
    let (mut h, _root, _ids) = organised("touchkb");
    let search = h.bounds_of(shelf::search_id()).expect("the library's search field");
    let beside = Point::new(900.0, 880.0);
    // A mouse click into the field: the hardware keyboard types.
    h.click(search.center());
    pressed_and_lifted(&mut h, false);
    assert!(h.app.kb.field && !h.app.kb.shown, "{:?}", h.app.kb);
    h.click(beside);
    pressed_and_lifted(&mut h, false);
    assert!(!h.app.kb.field);
    // A finger into it: the touch keyboard comes.
    h.tap(search.center());
    pressed_and_lifted(&mut h, true);
    assert!(h.app.kb.field && h.app.kb.shown, "{:?}", h.app.kb);
    // A tap beside it: the field lets go, the keyboard goes.
    h.tap(beside);
    pressed_and_lifted(&mut h, true);
    assert!(!h.app.kb.field && !h.app.kb.shown, "{:?}", h.app.kb);
    // A folder's name: the dialog focuses its field after the tap that opened it.
    let uni = h.bounds_of(shelf::folder_id("Uni")).unwrap();
    h.right_click(uni.center());
    let new = h.bounds_of(shelf::menu_id(Action::NewFolder)).unwrap();
    h.tap(new.center());
    pressed_and_lifted(&mut h, true);
    assert_eq!(h.find(iced_test::selector::is_focused()), h.bounds_of(shelf::field_id()));
    assert!(h.app.kb.shown, "the keyboard for the folder's name");
    // Enter on the touch keyboard closes the dialog: the keyboard goes with it.
    h.type_text("Neu");
    h.press(Named::Enter);
    h.message(Message::Lifted(false));
    assert!(!h.app.kb.shown, "{:?}", h.app.kb);
}
