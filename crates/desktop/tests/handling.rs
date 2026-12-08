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
    // A mouse click into the field: the hardware keyboard types (no need to even look).
    h.click(search.center());
    pressed_and_lifted(&mut h, false);
    assert!(!h.app.kb.touch && !h.app.kb.shown, "{:?}", h.app.kb);
    h.click(beside);
    pressed_and_lifted(&mut h, false);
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

// --- 9: the zoom lock of each pane ---------------------------------------------------------------

fn split_of(h: &Harness) -> &n0te_desktop::split::Split {
    match &h.app.screen {
        Screen::Notebook(s) => s,
        Screen::Library => panic!("no notebook open"),
    }
}

#[test]
fn the_zoom_lock_holds_in_its_own_pane_only() {
    use n0te_desktop::{editor, split};
    let mut h = opened("zoomlock");
    h.message(Message::Split(split::Msg::Again));
    h.events(&[]);
    h.events(&[]);
    let s = split_of(&h);
    assert_eq!(s.panes.len(), 2);
    let (a, b) = (s.panes[0].key, s.panes[1].key);
    h.message(Message::Pane(b, Box::new(Message::Chrome(editor::Msg::ZoomLock(true)))));
    let s = split_of(&h);
    assert!(!s.panes[0].zoom_lock && s.panes[1].zoom_lock, "only B's");
    let middle = |c: n0te_desktop::pages::Camera| Point::new(c.origin.x + c.viewport.width / 2.0, c.origin.y + c.viewport.height / 2.0);
    let (ca, cb) = (s.panes[0].camera, s.panes[1].camera);
    // Ctrl + wheel over each: A zooms, B stays.
    h.set_modifiers(iced::keyboard::Modifiers::CTRL);
    h.scroll(middle(ca), 0.0, 100.0);
    h.scroll(middle(cb), 0.0, 100.0);
    h.set_modifiers(iced::keyboard::Modifiers::empty());
    let s = split_of(&h);
    assert!(s.panes[0].camera.zoom > ca.zoom, "A zooms");
    assert_eq!(s.panes[1].camera.zoom, cb.zoom, "B is locked");
    // Unlocked again from its chip, B zooms too; A's lock stays off.
    h.message(Message::Pane(b, Box::new(Message::Chrome(editor::Msg::ZoomLock(false)))));
    h.message(Message::Pane(a, Box::new(Message::Chrome(editor::Msg::ZoomLock(true)))));
    let s = split_of(&h);
    assert!(s.panes[0].zoom_lock && !s.panes[1].zoom_lock);
}

// --- 5: the pages glide after a swipe --------------------------------------------------------------

#[test]
fn a_swipe_with_a_finger_or_the_mouse_lets_the_pages_glide_until_a_touch() {
    let mut h = opened("glide");
    let c = open(&h).camera;
    let mid = Point::new(c.origin.x + c.viewport.width / 2.0, c.origin.y + c.viewport.height / 2.0);
    // A finger swiped up quickly and lifted while moving: the pages move on.
    h.finger_down(1, mid);
    for i in 1..=5 {
        h.finger_move(1, Point::new(mid.x, mid.y - i as f32 * 30.0));
    }
    h.finger_up(1, Point::new(mid.x, mid.y - 150.0));
    let (_, vx, vy, at) = h.app.glide.expect("the pages glide on");
    assert!(vy > 0.0 && vx.abs() < 1.0, "down the notebook: ({vx}, {vy})");
    let before = open(&h).camera;
    assert!(before.y > c.y, "the finger moved the pages");
    h.message(Message::Glide(at + std::time::Duration::from_millis(16)));
    assert!(open(&h).camera.y > before.y, "and they glide on");
    // A touch (or a click) catches them.
    h.message(Message::Pressed(true));
    assert!(h.app.glide.is_none());
    // A finger that rests before lifting: no glide.
    let c = open(&h).camera;
    h.finger_down(1, mid);
    h.finger_move(1, Point::new(mid.x, mid.y - 80.0));
    std::thread::sleep(std::time::Duration::from_millis(120));
    h.finger_up(1, Point::new(mid.x, mid.y - 80.0));
    assert!(h.app.glide.is_none() && open(&h).camera.y > c.y, "moved, rested, stays");
    // A mouse drag (n0te Laptop) too.
    h.press_at(mid);
    for i in 1..=5 {
        h.move_to(Point::new(mid.x, mid.y - i as f32 * 30.0));
    }
    h.release();
    assert!(h.app.glide.is_some(), "the mouse flicks too");
    h.message(Message::Pressed(false));
    // Schwung off: no glide.
    h.message(Message::Momentum(false));
    h.finger_down(1, mid);
    for i in 1..=5 {
        h.finger_move(1, Point::new(mid.x, mid.y + i as f32 * 30.0));
    }
    h.finger_up(1, Point::new(mid.x, mid.y + 150.0));
    assert!(h.app.glide.is_none(), "off in the settings");
}

#[test]
fn two_fingers_zoom_the_pages_in_n0te_laptop_too() {
    let mut h = opened("pinch");
    let c = open(&h).camera;
    let mid = Point::new(c.origin.x + c.viewport.width / 2.0, c.origin.y + c.viewport.height / 2.0);
    h.finger_down(1, Point::new(mid.x - 50.0, mid.y));
    h.finger_down(2, Point::new(mid.x + 50.0, mid.y));
    h.finger_move(2, Point::new(mid.x + 150.0, mid.y));
    h.finger_up(2, Point::new(mid.x + 150.0, mid.y));
    h.finger_up(1, Point::new(mid.x - 50.0, mid.y));
    assert!(open(&h).camera.zoom > c.zoom * 1.5, "spread: zoomed in ({} → {})", c.zoom, open(&h).camera.zoom);
    assert!(h.app.glide.is_none(), "a pinch doesn't glide");
}
