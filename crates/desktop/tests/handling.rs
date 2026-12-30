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

fn click_on(h: &mut Harness, id: iced::widget::Id) {
    let b = h.bounds_of(id.clone()).unwrap_or_else(|| panic!("{id:?} shown"));
    h.click(b.center());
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
    assert_eq!(h.find(iced_test::selector::is_focused()), h.bounds_of(shelf::naming_id()));
    assert!(h.app.kb.shown, "the keyboard for the folder's name");
    // Enter on the touch keyboard names it: the field and the keyboard go.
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

/// Whether the frames since `t` came quickly enough for a flick (see `pages::Flick`: the
/// speed is taken over the last 400 ms; a busy machine's harness frames can take longer).
/// A touch screen's pace between two moves (the harness alone makes them within microseconds,
/// which is no swipe: the flick's speed needs a few milliseconds between its samples).
fn pace() {
    std::thread::sleep(std::time::Duration::from_millis(10));
}

fn in_time(t: std::time::Instant) -> bool {
    t.elapsed() < std::time::Duration::from_millis(350)
}

/// The finger's last move and its lift in one go (as quickly as a flick ends; a frame of the
/// harness takes longer than a pause that counts as resting). The last move is long, so the
/// speed is a flick's however slowly the harness's frames come (a busy machine).
fn flick_up(h: &mut Harness, at: Point) {
    let id = iced::touch::Finger(1);
    h.cursor = iced::mouse::Cursor::Available(at);
    h.events(&[iced::Event::Touch(iced::touch::Event::FingerMoved { id, position: at }), iced::Event::Touch(iced::touch::Event::FingerLifted { id, position: at })]);
}

#[test]
fn a_swipe_with_a_finger_or_the_mouse_lets_the_pages_glide_until_a_touch() {
    let mut h = opened("glide");
    let c = open(&h).camera;
    let mid = Point::new(c.origin.x + c.viewport.width / 2.0, c.origin.y + c.viewport.height / 2.0);
    // A finger swiped up quickly and lifted while moving: the pages move on.
    h.finger_down(1, mid);
    for i in 1..=3 {
        pace();
        h.finger_move(1, Point::new(mid.x, mid.y - i as f32 * 30.0));
    }
    pace();
    let t = std::time::Instant::now();
    h.finger_move(1, Point::new(mid.x, mid.y - 120.0));
    pace();
    flick_up(&mut h, Point::new(mid.x, mid.y - 320.0));
    assert!(open(&h).camera.y > c.y, "the finger moved the pages");
    // (A machine too busy to make the harness's two last frames in time makes no flick of it,
    // as a slow drag isn't one: only then there is no glide to check.)
    if in_time(t) {
        let (_, vx, vy, at) = h.app.glide.expect("the pages glide on");
        assert!(vy > 0.0 && vx.abs() < 1.0, "down the notebook: ({vx}, {vy})");
        let before = open(&h).camera;
        h.message(Message::Glide(at + std::time::Duration::from_millis(16)));
        assert!(open(&h).camera.y > before.y, "and they glide on");
    }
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
    for i in 1..=3 {
        pace();
        h.move_to(Point::new(mid.x, mid.y - i as f32 * 30.0));
    }
    pace();
    let t = std::time::Instant::now();
    h.move_to(Point::new(mid.x, mid.y - 120.0));
    pace();
    let end = Point::new(mid.x, mid.y - 320.0);
    h.cursor = iced::mouse::Cursor::Available(end);
    h.events(&[iced::Event::Mouse(iced::mouse::Event::CursorMoved { position: end }), iced::Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left))]);
    assert!(h.app.glide.is_some() || !in_time(t), "the mouse flicks too");
    h.message(Message::Pressed(false));
    // Schwung off: no glide.
    h.message(Message::Momentum(false));
    h.finger_down(1, mid);
    for i in 1..=4 {
        pace();
        h.finger_move(1, Point::new(mid.x, mid.y + i as f32 * 30.0));
    }
    pace();
    flick_up(&mut h, Point::new(mid.x, mid.y + 150.0));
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

// --- 17: small windows ------------------------------------------------------------------------

/// The window sizes of a 2-in-1's screen split with another app (and a little more).
const SMALL: [Size; 4] = [Size::new(480.0, 600.0), Size::new(640.0, 800.0), Size::new(720.0, 900.0), Size::new(820.0, 1180.0)];

/// The widget `id` shows and lies wholly in the window.
#[track_caller]
fn in_window(h: &mut Harness, id: iced::widget::Id, what: &str) {
    let b = h.bounds_of(id).unwrap_or_else(|| panic!("{what} shows at {:?}", h.size));
    let (w, hh) = (h.size.width, h.size.height);
    assert!(b.x >= -0.5 && b.y >= -0.5 && b.x + b.width <= w + 0.5 && b.y + b.height <= hh + 0.5, "{what} at {b:?} is cut off in a {w}×{hh} window");
}

/// A picture of the window, with N0TE_SHOTS=dir (to look at).
fn shot(h: &mut Harness, name: &str) {
    if let Some(dir) = std::env::var_os("N0TE_SHOTS") {
        let _ = std::fs::create_dir_all(&dir);
        h.screenshot(std::path::Path::new(&dir).join(format!("{name}-{}x{}.png", h.size.width, h.size.height)));
    }
}

#[test]
fn the_smallest_window_is_half_a_2_in_1_screen() {
    assert_eq!(n0te_desktop::MIN_WINDOW, (480.0, 400.0));
}

#[test]
fn the_editor_keeps_every_button_in_reach_in_small_windows() {
    use n0te_desktop::editor::id;
    for size in SMALL {
        let mut h = opened_in("small-editor", size);
        h.message(Message::WindowSize(size));
        h.frame();
        shot(&mut h, "editor");
        for (name, what) in [("back", "Zurück"), ("outline", "Gliederung"), ("settings", "Einstellungen"), ("undo", "Rückgängig"), ("add", "+"), ("share", "Teilen"), ("chip-zoom", "the zoom chip")] {
            in_window(&mut h, id(name), what);
        }
        // The page view still has room under the bar.
        let c = open(&h).camera;
        assert!(c.viewport.height > size.height * 0.6 && c.viewport.width >= size.width - 1.0, "{c:?} in {size:?}");
        // The outline floats over the pages, within the window.
        if !open(&h).sidebar {
            h.message(Message::ToggleSidebar);
        }
        h.frame();
        shot(&mut h, "outline");
        in_window(&mut h, n0te_desktop::sidebar::list_id(), "the outline");
        // The menus and dialogs of the bar fit too.
        click_on(&mut h, id("share"));
        shot(&mut h, "share");
        h.message(Message::ShowExport(true));
        h.frame();
        shot(&mut h, "export");
        h.message(Message::ShowExport(false));
    }
}

#[test]
fn the_library_folds_its_sidebar_away_in_a_small_window() {
    use n0te_desktop::shelf::{self, Pick};
    for size in SMALL {
        let (mut h, _root, _ids) = organised_in("small-library", size);
        h.message(Message::WindowSize(size));
        h.frame();
        shot(&mut h, "library");
        // ☰ instead of the sidebar; the search in reach.
        assert!(h.bounds_of(shelf::folder_id("Uni")).is_none(), "the sidebar is away at {size:?}");
        in_window(&mut h, shelf::search_id(), "the search");
        in_window(&mut h, shelf::side_button_id(), "☰");
        click_on(&mut h, shelf::side_button_id());
        shot(&mut h, "library-side");
        in_window(&mut h, shelf::folder_id("Uni"), "a folder in the sidebar");
        // A pick puts it away again.
        click_on(&mut h, shelf::folder_id("Uni"));
        assert_eq!(h.app.shelf.pick, Pick::Folder("Uni".into()));
        assert!(!h.app.shelf.side_open && h.bounds_of(shelf::folder_id("Uni")).is_none());
        // "Neues Notizbuch" fits the window.
        h.message(Message::StartCreate);
        h.frame();
        shot(&mut h, "create");
        in_window(&mut h, n0te_desktop::library::create_id(), "the new notebook's title");
        h.message(Message::CancelCreate);
    }
    // Wide: the sidebar is there, no ☰.
    let (mut h, _root, _ids) = organised("wide-library");
    assert!(h.bounds_of(shelf::folder_id("Uni")).is_some() && h.bounds_of(shelf::side_button_id()).is_none());
}

#[test]
fn the_settings_put_their_sections_on_top_in_a_small_window() {
    for size in SMALL {
        let (mut h, _root, _ids) = organised_in("small-settings", size);
        h.message(Message::WindowSize(size));
        h.message(Message::ShowSettings(true));
        h.frame();
        shot(&mut h, "settings");
        in_window(&mut h, n0te_desktop::settings_ui::content_id(), "the settings' content");
        let content = h.bounds_of(n0te_desktop::settings_ui::content_id()).unwrap();
        assert!(content.width >= size.width - 40.0 || size.width >= n0te_desktop::settings_ui::NARROW_SETTINGS, "the content has the width: {content:?}");
    }
}

// --- 15: new folders at once ----------------------------------------------------------------------

#[test]
fn a_new_folder_is_made_at_once_and_named_in_its_heading() {
    use n0te_desktop::shelf::{self, Pick};
    let (mut h, root, ids) = organised("newfolder");
    // On "Alle": "+ Ordner" makes "Neuer Ordner" at the top at once, opened, its name selected.
    click_on(&mut h, shelf::new_subfolder_id());
    assert_eq!(h.app.shelf.pick, Pick::Folder("Neuer Ordner".into()));
    assert!(h.app.shelf.empty.contains("Neuer Ordner"));
    assert_eq!(h.find(iced_test::selector::is_focused()), h.bounds_of(shelf::naming_id()), "the name to type over");
    h.type_text("Klausuren");
    h.press(Named::Enter);
    assert_eq!(h.app.shelf.pick, Pick::Folder("Klausuren".into()));
    assert!(h.app.shelf.empty.contains("Klausuren") && !h.app.shelf.empty.contains("Neuer Ordner"));
    assert!(h.app.shelf.naming.is_none() && h.bounds_of(shelf::naming_id()).is_none());
    // Without typing (no keyboard at hand): it stays "Neuer Ordner"; the next is "Neuer Ordner 2".
    h.message(Message::Shelf(shelf::Msg::Pick(Pick::Home)));
    click_on(&mut h, shelf::new_subfolder_id());
    h.message(Message::Shelf(shelf::Msg::Pick(Pick::Home)));
    click_on(&mut h, shelf::new_subfolder_id());
    assert_eq!(h.app.shelf.pick, Pick::Folder("Neuer Ordner 2".into()));
    assert!(h.app.shelf.empty.contains("Neuer Ordner"), "the first one kept its name");
    // The sidebar's "+" in a folder: a subfolder there.
    h.message(Message::Shelf(shelf::Msg::Pick(Pick::Folder("Uni".into()))));
    click_on(&mut h, shelf::side_new_folder_id());
    assert_eq!(h.app.shelf.pick, Pick::Folder("Uni/Neuer Ordner".into()));
    h.press(Named::Escape);
    assert!(h.app.shelf.naming.is_none(), "Esc keeps the name");
    // A notebook dropped on the "Neuer Ordner" tile (the start): made, and it goes in.
    h.message(Message::Shelf(shelf::Msg::Pick(Pick::Home)));
    h.frame();
    let tile = h.bounds_of(shelf::new_folder_id()).expect("the tile");
    let ideen = ids["Ideen"].clone();
    h.message(Message::Shelf(shelf::Msg::Drag(ideen.clone(), n0te_desktop::widgets::Drag::Start(Point::new(10.0, 10.0)))));
    h.frame();
    h.move_to(tile.center());
    h.message(Message::Shelf(shelf::Msg::Drag(ideen.clone(), n0te_desktop::widgets::Drag::End)));
    let made = match &h.app.shelf.pick {
        Pick::Folder(f) => f.clone(),
        p => panic!("the new folder opens: {p:?}"),
    };
    assert!(made.starts_with("Neuer Ordner"), "{made}");
    let nb = Library::open(&root).unwrap().load_notebook(&ideen).unwrap();
    assert_eq!(nb.folder(), made, "the notebook went in");
}

#[test]
fn a_free_folder_name_counts_on() {
    use n0te_core::notebook::free_folder_path;
    assert_eq!(free_folder_path(std::iter::empty(), "", "Neuer Ordner"), "Neuer Ordner");
    assert_eq!(free_folder_path(["Neuer Ordner", "Neuer Ordner 2/x"].into_iter(), "", "Neuer Ordner"), "Neuer Ordner 3", "a folder only implied by its subfolder counts too");
    assert_eq!(free_folder_path(["Uni/WS26"].into_iter(), "Uni", "Neuer Ordner"), "Uni/Neuer Ordner");
    assert_eq!(free_folder_path(["Uni/Neuer Ordner"].into_iter(), "Uni/", "Neuer Ordner"), "Uni/Neuer Ordner 2");
}

// --- 8: dragging pages in the outline ---------------------------------------------------------------

/// The outline's rows as (node, depth, group) in order.
fn outline_rows(h: &Harness) -> Vec<(String, u32, bool)> {
    open(h)
        .rows
        .iter()
        .map(|r| match r {
            n0te_core::notebook::OutlineRow::Group { node, depth, .. } => (node.clone(), *depth, true),
            n0te_core::notebook::OutlineRow::Sheet { node, depth, .. } => (node.clone(), *depth, false),
        })
        .collect()
}

/// Drags the row of `node` with the mouse to `to` (in steps), then lets go.
fn drag_row(h: &mut Harness, node: &str, to: Point) {
    let from = h.bounds_of(n0te_desktop::sidebar::page_id(node)).unwrap_or_else(|| panic!("row {node} shows")).center();
    h.press_at(from);
    for i in 1..=6 {
        let k = i as f32 / 6.0;
        h.move_to(Point::new(from.x + (to.x - from.x) * k, from.y + (to.y - from.y) * k));
    }
    h.release();
}

#[test]
fn a_page_dragged_in_the_outline_lands_in_the_gap_and_the_sideways_move_picks_the_depth() {
    let mut h = opened("outline-drag");
    if !open(&h).sidebar {
        h.message(Message::ToggleSidebar);
    }
    h.frame();
    let rows = outline_rows(&h);
    // The demo: a page, then an open group with pages in it.
    assert!(!rows[0].2 && rows[1].2 && rows[2].1 == 1 && rows[3].1 == 1, "a page, then an open group: {rows:?}");
    let (a, g, c1, c2) = (rows[0].0.clone(), rows[1].0.clone(), rows[2].0.clone(), rows[3].0.clone());
    let row = |h: &mut Harness, n: &str| h.bounds_of(n0te_desktop::sidebar::page_id(n)).unwrap_or_else(|| panic!("row {n} shows"));
    // The page into the gap between the group's first two pages: in the group, after the first.
    let r1 = row(&mut h, &c1);
    drag_row(&mut h, &a, Point::new(r1.center_x(), r1.y + r1.height * 0.9));
    let rows = outline_rows(&h);
    let pos = |rows: &[(String, u32, bool)], n: &str| rows.iter().position(|r| r.0 == n).unwrap();
    assert_eq!(pos(&rows, &a), pos(&rows, &c1) + 1, "right after the first page: {rows:?}");
    assert!(pos(&rows, &a) < pos(&rows, &c2) && rows[pos(&rows, &a)].1 == 1, "in the group");
    assert!(open(&h).outline.gap.is_none(), "the drag is over");
    // The group's last page a little down and one level to the left: out of it, right after it.
    let gi = pos(&rows, &g);
    let last = rows[gi + 1..].iter().take_while(|r| r.1 > 0).last().unwrap().0.clone();
    let lb = row(&mut h, &last);
    drag_row(&mut h, &last, Point::new(lb.center_x() - 40.0, lb.y + lb.height * 0.75));
    let rows = outline_rows(&h);
    let p = pos(&rows, &last);
    assert_eq!(rows[p].1, 0, "at the top level now: {rows:?}");
    let group_end = gi + 1 + rows[gi + 1..].iter().take_while(|r| r.1 > 0).count();
    assert_eq!(p, group_end, "right after the group");
}

#[test]
fn the_gap_in_the_outline_follows_the_rules_of_the_tablet() {
    use n0te_core::outline_drop::{Target, compute};
    let h = opened("outline-gap");
    let o = open(&h);
    let first = match &o.rows[0] {
        n0te_core::notebook::OutlineRow::Sheet { node, .. } | n0te_core::notebook::OutlineRow::Group { node, .. } => node.clone(),
    };
    let bounds: std::collections::HashMap<String, (f32, f32)> = o
        .rows
        .iter()
        .enumerate()
        .map(|(i, r)| match r {
            n0te_core::notebook::OutlineRow::Sheet { node, .. } | n0te_core::notebook::OutlineRow::Group { node, .. } => (node.clone(), (i as f32 * 30.0, i as f32 * 30.0 + 30.0)),
        })
        .collect();
    // Above everything: the first gap of the main column.
    let t = compute(&o.rows, &bounds, &first, 0.0, -10.0, 24.0);
    assert!(matches!(t, Some(Target::Gap { parent: None, index: 0, depth: 0, .. })), "{t:?}");
}

// --- 20: pictures through "+" ----------------------------------------------------------------------

/// A PNG file of `w` × `h` px in a temporary folder.
fn png_file(tag: &str, w: u32, h: u32) -> std::path::PathBuf {
    let dir = temp_root(tag);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("bild.png");
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba([20, 120, 220, 255]));
    image::DynamicImage::ImageRgba8(img).save(&path).unwrap();
    path
}

/// The images on the sheet in the middle of the view (as stored).
fn images_in_view(h: &Harness) -> (Vec<n0te_core::sheet::ImageObj>, n0te_core::layout::Placed) {
    let o = open(h);
    let c = o.camera;
    let (cx, cy) = (c.x + c.viewport.width / c.zoom / 2.0, c.y + c.viewport.height / c.zoom / 2.0);
    let page = o.pages.sheet_at(cx, cy).or_else(|| o.pages.index_of_number(o.pages.current_number(&c)).map(|i| &o.pages.pages[i].placed)).unwrap().clone();
    let sheet = h.app.lib.load_sheet(&o.id, &page.sheet_id).unwrap();
    (sheet.images(), page)
}

#[test]
fn a_picture_goes_onto_the_page_in_view_from_the_dialog_or_a_drop() {
    use n0te_desktop::editor::{self, Menu};
    use n0te_desktop::images::Msg as P;
    let mut h = opened("picture");
    // "+" offers "Bild"; it opens the picture dialog.
    h.message(Message::Chrome(editor::Msg::Open(Menu::Add, iced::Rectangle::new(Point::new(1200.0, 40.0), Size::new(38.0, 38.0)))));
    assert!(h.find(n0te_desktop::i18n::tr("Bild")).is_some(), "Bild in the + menu");
    h.message(Message::Picture(P::Open(None)));
    assert!(h.app.picture.open && h.bounds_of(n0te_desktop::images::pick_id()).is_some(), "the dialog with Datei wählen");
    let (before, _) = images_in_view(&h);
    // A file from it: on the page in view, sized for it, the dialog closed.
    let file = png_file("picture-a", 800, 600);
    h.message(Message::Picture(P::Insert(vec![file.clone()])));
    let (after, page) = images_in_view(&h);
    assert_eq!(after.len(), before.len() + 1, "one picture more");
    let img = after.iter().find(|i| !before.contains(i)).unwrap();
    assert!((img.w / img.h - 800.0 / 600.0).abs() < 0.01 && img.w <= page.rect.width() * 0.6 + 0.5, "{img:?}");
    assert!(img.x >= 0.0 && img.x + img.w <= page.rect.width() + 0.5 && img.y >= 0.0, "on the page");
    assert!(h.app.lib.blob_path(&img.blob).is_ok_and(|p| p.exists()), "stored as a blob");
    assert!(!h.app.picture.open);
    // Dropped on the window: onto the page too, a little beside the one before.
    h.message(Message::FileDropped(png_file("picture-b", 300, 300)));
    let (more, _) = images_in_view(&h);
    assert_eq!(more.len(), after.len() + 1);
    let second = more.iter().find(|i| !after.contains(i)).unwrap();
    assert!(second.x != img.x || second.y != img.y, "not on top of the first");
    // Something that isn't a picture is said, nothing is added.
    let bad = temp_root("picture-bad").with_extension("png");
    std::fs::write(&bad, b"not a picture").unwrap();
    h.message(Message::Picture(P::Insert(vec![bad])));
    assert_eq!(images_in_view(&h).0.len(), more.len());
    assert!(h.app.status.as_deref().is_some_and(|s| s.contains(n0te_desktop::i18n::tr("Bild nicht lesbar: {}").trim_end_matches("{}"))), "{:?}", h.app.status);
}

// --- review follow-ups -------------------------------------------------------------------------

#[test]
fn the_name_typed_for_a_new_folder_goes_to_that_folder_only() {
    use n0te_desktop::shelf::{self, Action, Pick};
    let (mut h, root, ids) = organised("naming");
    let folder_of = |id: &str| Library::open(&root).unwrap().load_notebook(id).unwrap().folder();
    // Typed but not confirmed, then the sidebar's "+" in it: the first one is named first and
    // the new one goes inside it (not into a revived "Neuer Ordner").
    click_on(&mut h, shelf::new_subfolder_id());
    h.type_text("Mathe");
    click_on(&mut h, shelf::side_new_folder_id());
    assert_eq!(h.app.shelf.pick, Pick::Folder("Mathe/Neuer Ordner".into()));
    assert!(h.app.shelf.empty.contains("Mathe") && !h.app.shelf.empty.iter().any(|f| f.starts_with("Neuer Ordner")), "{:?}", h.app.shelf.empty);
    h.press(Named::Escape);
    // A new folder dissolved before it was named: the folder shown next doesn't get its name.
    h.message(Message::Shelf(shelf::Msg::Pick(Pick::Folder("Uni".into()))));
    click_on(&mut h, shelf::new_subfolder_id());
    assert_eq!(h.app.shelf.pick, Pick::Folder("Uni/Neuer Ordner".into()));
    h.type_text("Klausur");
    let made = h.bounds_of(shelf::folder_id("Uni/Neuer Ordner")).expect("in the sidebar");
    h.right_click(made.center());
    click_on(&mut h, shelf::menu_id(Action::Dissolve));
    click_on(&mut h, shelf::menu_id(Action::Dissolve));
    assert!(h.app.shelf.naming.is_none(), "forgotten with its folder");
    click_on(&mut h, shelf::folder_id("Uni/WS26"));
    assert_eq!(folder_of(&ids["Analysis"]), "Uni/WS26", "Uni kept its name");
    assert!(h.bounds_of(shelf::folder_id("Uni")).is_some() && h.bounds_of(shelf::folder_id("Klausur")).is_none());
}

#[test]
fn a_page_dropped_on_ans_ende_goes_to_the_end_of_the_main_column() {
    let mut h = opened("ans-ende");
    if !open(&h).sidebar {
        h.message(Message::ToggleSidebar);
    }
    h.frame();
    let rows = outline_rows(&h);
    // The demo: a page, then an open group; its first page leaves it for the very end.
    let child = rows[2].0.clone();
    assert_eq!(rows[2].1, 1, "{rows:?}");
    let from = h.bounds_of(n0te_desktop::sidebar::page_id(&child)).unwrap().center();
    h.press_at(from);
    h.move_to(Point::new(from.x, from.y + 12.0));
    h.move_to(Point::new(from.x, from.y + 24.0));
    h.frame();
    let end = h.find(n0te_desktop::i18n::tr("Ans Ende")).expect("Ans Ende under the list").center();
    h.move_to(Point::new(end.x, end.y - 6.0));
    h.move_to(end);
    h.release();
    let rows = outline_rows(&h);
    assert_eq!(rows.last().map(|r| (r.0.as_str(), r.1)), Some((child.as_str(), 0)), "at the end, at the top level: {rows:?}");
}

#[test]
fn a_drag_in_a_long_outline_stays_with_its_page_while_the_list_scrolls() {
    use n0te_core::notebook::{Background, SheetSpec};
    // 160 pages: the outline makes only the rows around where it is scrolled to.
    let root = temp_root("long-outline");
    let lib = Library::open(&root).unwrap();
    let nb = lib.create_notebook("Lang").unwrap();
    for i in 0..160 {
        nb.add_sheet(None, i, &SheetSpec::a4(Background::Grid)).unwrap();
    }
    lib.save_notebook(&nb).unwrap();
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).unwrap();
    h.message(Message::Open(nb.id()));
    h.events(&[]);
    h.events(&[]);
    if !open(&h).sidebar {
        h.message(Message::ToggleSidebar);
    }
    h.frame();
    let before = outline_rows(&h);
    let dragged = before[3].0.clone();
    let from = h.bounds_of(n0te_desktop::sidebar::page_id(&dragged)).expect("its row").center();
    h.press_at(from);
    h.move_to(Point::new(from.x, from.y + 12.0));
    h.move_to(Point::new(from.x, from.y + 24.0));
    assert!(split_of(&h).drag.as_ref().is_some_and(|d| d.node == dragged), "dragging it");
    // The list scrolls far (as it does by itself near an edge): other rows are made there.
    h.message(Message::Outline(n0te_desktop::sidebar::Msg::Scrolled(2400.0, 700.0)));
    h.frame();
    h.move_to(Point::new(from.x, from.y + 40.0));
    h.release();
    // The window saw the release: a drag its row lost ends too.
    h.message(Message::Lifted(false));
    assert!(split_of(&h).drag.is_none() && open(&h).outline.gap.is_none(), "the drag is over");
    let after = outline_rows(&h);
    let others = |rows: &[(String, u32, bool)]| rows.iter().filter(|r| r.0 != dragged).map(|r| r.0.clone()).collect::<Vec<_>>();
    assert_eq!(others(&before), others(&after), "only the dragged page may have moved");
}
