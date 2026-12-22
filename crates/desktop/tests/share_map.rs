//! "Seiten teilen" as a map (1.0, share_map.rs) through the headless harness: it opens from the
//! share menu, the export dialog's "Auswahl" and a web page's file field; pages are picked by a
//! click, a row number, a column name, a group's name, a dragged frame and the presets; the map
//! moves and zooms; the PDF's order is dragged by hand and the PDF comes in exactly that order.
//! With N0TE_UI_SHOTS set, pictures of it go there.

mod harness;

use harness::Harness;
use iced::keyboard::key::Named;
use iced::{Point, Rectangle, Size};
use n0te_core::page_map::{GUTTER_LEFT, GUTTER_TOP};
use n0te_core::store::Library;
use n0te_desktop::app::{ExportWhat, Message, Screen};
use n0te_desktop::share_map::{self, Msg, Preset};
use n0te_desktop::{App, demo};

fn temp_root(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("n0te-share-map-{tag}-{}-{}", std::process::id(), n0te_core::ids::new_id(9)))
}

/// The demo notebook open in a window of `size`.
fn opened(tag: &str, size: Size) -> Harness {
    let root = temp_root(tag);
    let id = demo::save_into(&Library::open(&root).unwrap());
    let mut h = Harness::new(App::new(&root), "tiny-skia", size, 1.0).expect("tiny-skia renderer");
    h.message(Message::Open(id));
    h.events(&[]);
    h.events(&[]);
    h
}

/// One test at a time: the design is the app's, and one test here changes it.
fn serial() -> std::sync::MutexGuard<'static, ()> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

fn pk(h: &Harness) -> &share_map::Picker {
    h.app.share_map.as_deref().expect("the picker is open")
}

fn shot(h: &mut Harness, name: &str) {
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        // The pages' pictures are drawn on their own thread: a few frames for them.
        for _ in 0..12 {
            h.frame();
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
        h.screenshot(std::path::Path::new(&dir).join(format!("share-map-{name}.png")));
    }
}

/// Clicks the middle of the widget with `id`.
fn click_on(h: &mut Harness, id: iced::widget::Id) {
    let b = h.bounds_of(id.clone()).unwrap_or_else(|| panic!("{id:?} on screen"));
    h.click(b.center());
}

/// Where the map is on screen and how it shows (top left in map units, zoom).
fn view(h: &mut Harness) -> (Rectangle, (f32, f32, f32)) {
    h.frame();
    let r = h.bounds_of(share_map::id("map")).expect("the map");
    (r, pk(h).view_camera(r.width, r.height))
}

fn to_screen(r: Rectangle, (x, y, z): (f32, f32, f32), mx: f32, my: f32) -> Point {
    Point::new(r.x + GUTTER_LEFT + (mx - x) * z, r.y + GUTTER_TOP + (my - y) * z)
}

#[test]
fn the_map_opens_from_everywhere_with_the_page_in_view_picked() {
    let _one = serial();
    use n0te_desktop::editor;
    let mut h = opened("open", Size::new(1600.0, 900.0));
    // The share menu's "Auswählen".
    click_on(&mut h, editor::id("share"));
    click_on(&mut h, editor::id("share-pick"));
    assert!(h.app.share_map.is_some() && h.app.chrome.menu.is_none());
    // The page in view (the cover, page 1) is picked, and it is the PDF.
    let first = pk(&h).map.rows[0].tiles.iter().map(|&i| pk(&h).map.tiles[i].sheet_id.clone()).collect::<Vec<_>>();
    assert_eq!(pk(&h).picked, first);
    assert_eq!(pk(&h).order, first);
    h.frame();
    for name in ["all", "main", "none", "close", "map", "zoom-in", "zoom-out", "as-map", "as-list", "share", "sides-inline", "sides-end"] {
        assert!(h.bounds_of(share_map::id(name)).is_some(), "{name}");
    }
    assert!(h.bounds_of(share_map::id("marked")).is_none(), "nothing marked: no „Gemerkte“");
    for word in ["Alles", "Nur Hauptseiten", "Keine", "So wird das PDF", "1 Seite", "1 exportieren"] {
        assert!(h.find(n0te_desktop::theme::cased(word)).is_some() || h.find(word).is_some(), "{word}");
    }
    // Every page is on the map, the folded week too; the columns as the notebook has them.
    let o = match &h.app.screen {
        Screen::Notebook(s) => s,
        Screen::Library => unreachable!(),
    };
    let all = o.nb.sheet_order();
    assert_eq!(pk(&h).map.tiles.len(), all.len());
    assert_eq!(pk(&h).map.columns.iter().map(|c| c.side).collect::<Vec<_>>(), vec![-1, 0, 1, 2]);
    assert_eq!(pk(&h).map.frames.iter().map(|f| f.title.as_str()).collect::<Vec<_>>(), vec!["Vorlesungen", "Wöchentliche Aufgaben", "Week01", "Week02", "Week03", "Klausurvorbereitung"]);
    shot(&mut h, "open");
    // Esc closes it (as the keyboard subscription delivers it; the harness doesn't run those).
    let iced::Event::Keyboard(e) = h.key_event(iced::keyboard::Key::Named(Named::Escape), None)[0].clone() else { unreachable!() };
    h.message(Message::Key(e));
    assert!(h.app.share_map.is_none());
    // The export dialog's "Auswahl" opens it too (instead of its old list).
    h.message(Message::ShowExport(true));
    h.message(Message::ExportMode(ExportWhat::Picked));
    assert!(h.app.share_map.is_some() && h.app.export.is_none());
    // A click beside it closes it.
    h.frame();
    h.click(Point::new(4.0, 4.0));
    assert!(h.app.share_map.is_none());
}

#[test]
fn rows_columns_groups_frames_pages_and_presets_pick() {
    let _one = serial();
    let mut h = opened("pick", Size::new(1600.0, 900.0));
    h.message(Message::ShareMap(Msg::Open));
    h.message(Message::ShareMap(Msg::Preset(Preset::None)));
    assert!(pk(&h).picked.is_empty() && pk(&h).order.is_empty());
    let (r, cam) = view(&mut h);
    // A page clicked.
    let t = pk(&h).map.tiles[0].clone();
    h.click(to_screen(r, cam, (t.rect.x0 + t.rect.x1) / 2.0, (t.rect.y0 + t.rect.y1) / 2.0));
    assert_eq!(pk(&h).picked, vec![t.sheet_id.clone()]);
    h.click(to_screen(r, cam, (t.rect.x0 + t.rect.x1) / 2.0, (t.rect.y0 + t.rect.y1) / 2.0));
    assert!(pk(&h).picked.is_empty(), "clicked again: dropped");
    // A row number (the left edge): the row with its side pages (V02 has one on the right).
    let row = pk(&h).map.rows.iter().position(|x| x.tiles.len() == 2).expect("a row with a side page");
    let y = (pk(&h).map.rows[row].y0 + pk(&h).map.rows[row].y1) / 2.0;
    let at = to_screen(r, cam, 0.0, y);
    h.click(Point::new(r.x + GUTTER_LEFT / 2.0, at.y));
    assert_eq!(pk(&h).picked, pk(&h).map.row_ids(row));
    h.click(Point::new(r.x + GUTTER_LEFT / 2.0, at.y));
    assert!(pk(&h).picked.is_empty());
    // A column name (the top edge): "Rechts 1".
    let c = &pk(&h).map.columns[2];
    let at = to_screen(r, cam, (c.x0 + c.x1) / 2.0, 0.0);
    h.click(Point::new(at.x, r.y + GUTTER_TOP / 2.0));
    assert_eq!(pk(&h).picked, pk(&h).map.column_ids(2));
    h.message(Message::ShareMap(Msg::Preset(Preset::None)));
    // A group's name on its frame.
    let f = pk(&h).map.frames[0].clone();
    h.click(to_screen(r, cam, f.rect.x0, f.rect.y0) + iced::Vector::new(30.0, 0.0));
    assert_eq!(pk(&h).picked, pk(&h).map.group_ids(&f.node));
    assert_eq!(pk(&h).picked.len(), 12 + 5, "Vorlesungen: 12 pages and 5 side pages");
    h.message(Message::ShareMap(Msg::Preset(Preset::None)));
    // A frame dragged over the first two rows takes all of them.
    let a = to_screen(r, cam, 2.0, pk(&h).map.rows[0].y0 - 4.0);
    let b = to_screen(r, cam, pk(&h).map.bounds.x1 - 2.0, pk(&h).map.rows[2].y0 - 10.0);
    h.press_at(a);
    h.move_to(Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0));
    h.move_to(b);
    shot(&mut h, "frame");
    h.release();
    let mut want = pk(&h).map.row_ids(0);
    want.extend(pk(&h).map.row_ids(1));
    let mut got = pk(&h).picked.clone();
    got.sort();
    want.sort();
    assert_eq!(got, want);
    // Presets: everything, only the main pages, nothing.
    click_on(&mut h, share_map::id("all"));
    assert_eq!(pk(&h).picked.len(), pk(&h).map.tiles.len());
    click_on(&mut h, share_map::id("main"));
    assert!(pk(&h).picked.iter().all(|id| pk(&h).map.tile(id).unwrap().side == 0));
    assert_eq!(pk(&h).order.len(), pk(&h).map.rows.len());
    shot(&mut h, "main");
    click_on(&mut h, share_map::id("none"));
    assert!(pk(&h).order.is_empty());
    shot(&mut h, "none");
}

#[test]
fn the_map_moves_and_zooms_and_shows_a_list() {
    let _one = serial();
    let mut h = opened("move", Size::new(1600.0, 900.0));
    h.message(Message::ShareMap(Msg::Open));
    let (r, (x0, y0, z0)) = view(&mut h);
    assert!((0.25..=0.5).contains(&z0), "fitted: {z0}");
    // The wheel (turned towards you) moves the map down.
    h.scroll(Point::new(r.x + r.width / 2.0, r.y + r.height / 2.0), 0.0, -200.0);
    let (_, (_, y1, z1)) = view(&mut h);
    assert!(y1 > y0 && z1 == z0, "{y0} → {y1}");
    // Ctrl + wheel zooms (about the pointer).
    h.set_modifiers(iced::keyboard::Modifiers::CTRL);
    h.scroll(Point::new(r.x + r.width / 2.0, r.y + r.height / 2.0), 0.0, 200.0);
    h.set_modifiers(iced::keyboard::Modifiers::default());
    let (_, (_, _, z2)) = view(&mut h);
    assert!(z2 > z1, "{z1} → {z2}");
    // − and + step.
    click_on(&mut h, share_map::id("zoom-out"));
    let (_, (_, _, z3)) = view(&mut h);
    assert!(z3 < z2);
    click_on(&mut h, share_map::id("zoom-in"));
    click_on(&mut h, share_map::id("zoom-in"));
    let (_, (x4, _, z4)) = view(&mut h);
    assert!(z4 > z3);
    // A right drag moves it too.
    let mid = Point::new(r.x + r.width / 2.0, r.y + r.height / 2.0);
    h.move_to(mid);
    h.events(&[iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Right))]);
    h.move_to(mid + iced::Vector::new(-120.0, 0.0));
    h.events(&[iced::Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Right))]);
    let (_, (x5, _, _)) = view(&mut h);
    assert!(x5 > x4 || (x5 - x4).abs() < 1e-3 && pk(&h).map.bounds.width() * z4 < r.width, "{x4} → {x5}");
    let _ = x0;
    shot(&mut h, "zoomed");
    // Two fingers spread: larger.
    let (_, (_, _, before)) = view(&mut h);
    h.finger_down(1, mid + iced::Vector::new(-40.0, 0.0));
    h.finger_down(2, mid + iced::Vector::new(40.0, 0.0));
    h.finger_move(2, mid + iced::Vector::new(120.0, 0.0));
    h.finger_up(2, mid + iced::Vector::new(120.0, 0.0));
    h.finger_up(1, mid + iced::Vector::new(-40.0, 0.0));
    let (_, (_, _, after)) = view(&mut h);
    assert!(after > before * 1.5, "{before} → {after}");
    // The list: the pages with their titles; a click picks one with its side pages.
    click_on(&mut h, share_map::id("as-list"));
    assert!(pk(&h).list);
    h.frame();
    let list = h.bounds_of(share_map::id("list")).expect("the list");
    assert!(h.find("Seitenblatt rechts").is_some_and(|r| list.contains(r.center())), "side pages in the list");
    h.message(Message::ShareMap(Msg::Preset(Preset::None)));
    // (The notebook's outline behind it shows the titles too: the row by its message.)
    let row = pk(&h).map.rows.iter().position(|r| r.tiles.iter().any(|&i| pk(&h).map.tiles[i].title == "V05 · Reihen")).expect("V05");
    h.message(Message::ShareMap(Msg::Row(row)));
    assert_eq!(pk(&h).picked.len(), 3, "V05 and its two side pages");
    shot(&mut h, "list");
    click_on(&mut h, share_map::id("as-map"));
    assert!(!pk(&h).list);
}

#[test]
fn the_pdf_comes_in_the_order_dragged_by_hand() {
    let _one = serial();
    let root = temp_root("order");
    let lib = Library::open(&root).unwrap();
    let nb = lib.create_notebook("Reihenfolge").unwrap();
    let spec = |w: f32, h: f32| n0te_core::notebook::SheetSpec { width: w, height: h, ..n0te_core::notebook::SheetSpec::a4(n0te_core::notebook::Background::Grid) };
    let (p1, a) = nb.add_sheet(None, 0, &spec(400.0, 300.0)).unwrap();
    let (_, b) = nb.add_sheet(None, 1, &spec(300.0, 400.0)).unwrap();
    let (_, side) = nb.add_side_sheet(&p1, n0te_core::notebook::Side::Right, 0, &spec(500.0, 500.0)).unwrap();
    lib.save_notebook(&nb).unwrap();
    let id = nb.id();
    drop(nb);
    drop(lib);
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).unwrap();
    h.app.export_dir = root.join("out");
    h.message(Message::Open(id));
    h.events(&[]);
    h.message(Message::ShareMap(Msg::Open));
    click_on(&mut h, share_map::id("all"));
    assert_eq!(pk(&h).order, vec![a.clone(), side.clone(), b.clone()]);
    // Side pages at the end: the order follows.
    click_on(&mut h, share_map::id("sides-end"));
    assert!(h.app.settings.export_sides_at_end);
    assert_eq!(pk(&h).order, vec![a.clone(), b.clone(), side.clone()]);
    // The last row of the PDF's list dragged to the top by its handle.
    h.message(Message::ShareMap(Msg::Grab(2)));
    h.message(Message::ShareMap(Msg::DragTo(5.0)));
    h.message(Message::ShareMap(Msg::Drop));
    assert_eq!(pk(&h).order, vec![side.clone(), a.clone(), b.clone()]);
    // Picking keeps the hand-made order: b dropped and taken again goes back after a.
    h.message(Message::ShareMap(Msg::Tap(b.clone())));
    h.message(Message::ShareMap(Msg::Tap(b.clone())));
    assert_eq!(pk(&h).order, vec![side.clone(), a.clone(), b.clone()]);
    shot(&mut h, "order");
    click_on(&mut h, share_map::id("share"));
    assert!(h.app.share_map.is_none());
    let path = h.app.last_export.clone().expect("exported");
    // Its pages, read back: the 500 × 500 side page first, then 400 × 300, then 300 × 400.
    let pdf = h.app.pdf.clone().expect("pdfium (third_party/pdfium) for the PDF tests");
    let stored = n0te_pdf::notebook::store_pdf(&h.app.lib, &pdf.worker, std::fs::read(&path).unwrap()).unwrap();
    let sizes: Vec<(f32, f32)> = stored.pages.iter().map(|p| (p.width.round(), p.height.round())).collect();
    assert_eq!(sizes, vec![(500.0, 500.0), (400.0, 300.0), (300.0, 400.0)]);
    h.app.settings.export_sides_at_end = false;
}

#[test]
fn a_web_pages_file_field_gets_the_pages_and_narrow_windows_get_a_sheet() {
    let _one = serial();
    let mut h = opened("upload", Size::new(700.0, 900.0));
    h.app.browse.files.upload = true;
    h.message(Message::ShareMap(Msg::Open));
    assert!(pk(&h).upload);
    h.frame();
    assert!(h.find(n0te_desktop::theme::cased("An die Seite geben")).is_some() || h.find("An die Seite geben").is_some());
    // Narrow: the PDF's list is a sheet under the map.
    let map = h.bounds_of(share_map::id("map")).unwrap();
    let share = h.bounds_of(share_map::id("share")).unwrap();
    assert!(share.y > map.y + map.height - 1.0, "under the map: {map:?} {share:?}");
    assert!(share.x + share.width <= 700.0, "inside the window");
    shot(&mut h, "narrow");
    // Closed without pages: the field gets nothing and n0te stops waiting for it.
    h.message(Message::ShareMap(Msg::Close));
    assert!(!h.app.browse.files.upload);
}

#[test]
fn the_map_follows_the_design() {
    let _one = serial();
    let mut h = opened("designs", Size::new(1280.0, 800.0));
    h.message(Message::ShareMap(Msg::Open));
    h.message(Message::ShareMap(Msg::Preset(Preset::Main)));
    for d in ["light", "terminal", "sepia"] {
        h.message(Message::SetTheme(d));
        h.frame();
        // Everything still there, nothing past the window.
        for name in ["all", "close", "map", "share", "sides-end", "zoom-in"] {
            let b = h.bounds_of(share_map::id(name)).unwrap_or_else(|| panic!("{name} in {d}"));
            assert!(b.x >= 0.0 && b.x + b.width <= 1280.0 && b.y + b.height <= 800.0, "{name} in {d}: {b:?}");
        }
        shot(&mut h, &format!("design-{d}"));
    }
    h.message(Message::SetTheme("nothing"));
}
