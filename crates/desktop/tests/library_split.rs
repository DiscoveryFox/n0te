//! The library, importing, exporting, presenting and the split (list 2026-12-14, package L),
//! headless through iced's real event path: the import dialog in the middle, "+ Ordner" beside
//! a long folder name, one height for folder tiles, the split's chips at its divider, …

mod harness;

use harness::Harness;
use iced::Size;
use n0te_core::store::Library;
use n0te_desktop::App;
use n0te_desktop::app::Message;
use n0te_desktop::shelf::{self, Pick};

fn temp_root(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("n0te-libsplit-{tag}-{}-{}", std::process::id(), n0te_core::ids::new_id(9)))
}

/// A library with notebooks in folders: (title, folder).
fn library(tag: &str, size: Size, books: &[(&str, &str)]) -> (Harness, std::path::PathBuf, Vec<String>) {
    let root = temp_root(tag);
    let lib = Library::open(&root).unwrap();
    let mut ids = Vec::new();
    for (title, folder) in books {
        let nb = lib.create_notebook(title).unwrap();
        nb.set_folder(folder).unwrap();
        lib.save_notebook(&nb).unwrap();
        ids.push(nb.id());
    }
    let h = Harness::new(App::new(&root), "tiny-skia", size, 1.0).expect("tiny-skia renderer");
    (h, root, ids)
}

/// A PDF of `n` A4 pages ("Folie 0", "Folie 1", …), made with pdfium.
fn pdf_of(app: &App, n: usize) -> Vec<u8> {
    use n0te_pdf::pdfium_render::prelude::*;
    let pdf = app.pdf.as_ref().expect("pdfium (third_party/pdfium) for the PDF tests");
    pdf.worker
        .call(10, move |docs| {
            docs.engine().with_raw(|p| {
                let mut doc = p.create_new_pdf().unwrap();
                let font = doc.fonts_mut().helvetica();
                for i in 0..n {
                    let mut page = doc.pages_mut().create_page_at_end(PdfPagePaperSize::a4()).unwrap();
                    page.objects_mut().create_text_object(PdfPoints::new(72.0), PdfPoints::new(742.0), &format!("Folie {i}"), font, PdfPoints::new(24.0)).unwrap();
                }
                doc.save_to_bytes().unwrap()
            })
        })
        .unwrap()
}

// --- 36: the import dialog in the middle ------------------------------------------------------

#[test]
fn the_import_dialog_sits_in_the_middle_of_the_window() {
    let (mut h, root, _) = library("centred", Size::new(1600.0, 900.0), &[("Physik", "Uni")]);
    let file = root.join("Skript.pdf");
    std::fs::write(&file, pdf_of(&h.app, 2)).unwrap();
    h.message(Message::FileDropped(file));
    h.frame();
    let field = h.bounds_of(n0te_desktop::importer::title_id(0)).expect("the title field");
    // (It stuck to the top left corner.)
    assert!((field.center_x() - 800.0).abs() < 60.0, "in the middle across: {field:?}");
    assert!(field.y > 120.0, "not at the top: {field:?}");
}

// --- 38: "+ Ordner" beside a long name ---------------------------------------------------------

#[test]
fn a_long_folder_name_leaves_its_new_folder_button_whole() {
    let long = "Klausurvorbereitung Höhere Mathematik und Technische Mechanik";
    let (mut h, _root, _) = library("longname", Size::new(1200.0, 800.0), &[("Blatt 1", &format!("HM1/{long}"))]);
    h.message(Message::Shelf(shelf::Msg::Pick(Pick::Folder(format!("HM1/{long}")))));
    h.frame();
    let add = h.bounds_of(shelf::new_subfolder_id()).expect("+ Ordner");
    let short = {
        let (mut h, _root, _) = library("shortname", Size::new(1200.0, 800.0), &[("Blatt 1", "TM1")]);
        h.message(Message::Shelf(shelf::Msg::Pick(Pick::Folder("TM1".into()))));
        h.frame();
        h.bounds_of(shelf::new_subfolder_id()).expect("+ Ordner")
    };
    // The same pill as beside a short name (it was a tall empty one), left of the search.
    assert!((add.height - short.height).abs() < 0.5 && (add.width - short.width).abs() < 0.5, "{add:?} vs {short:?}");
    let search = h.bounds_of(shelf::search_id()).expect("the search field");
    assert!(add.x + add.width <= search.x, "{add:?} left of {search:?}");
}

// --- 40: one height for folder tiles; the notebooks below them ----------------------------------

#[test]
fn folder_tiles_and_new_folder_are_one_height_and_the_notebooks_a_section_below() {
    let (mut h, _root, _) = library("tiles", Size::new(1600.0, 900.0), &[("Vorlesung 1", "TM1/Vorlesung"), ("TM1 VL10", "TM1"), ("TM1 VÜ09", "TM1")]);
    h.message(Message::Shelf(shelf::Msg::Pick(Pick::Folder("TM1".into()))));
    h.frame();
    let folder = h.bounds_of(shelf::tile_id("TM1/Vorlesung")).expect("the subfolder's tile");
    let new = h.bounds_of(shelf::new_folder_id()).expect("Neuer Unterordner");
    assert!((folder.height - new.height).abs() < 0.5, "{folder:?} vs {new:?}");
    assert!((folder.y - new.y).abs() < 0.5, "one row");
    let section = h.bounds_of(shelf::section_id("Notizbücher")).expect("the notebooks' section");
    assert!(section.y >= folder.y + folder.height, "below the folder tiles: {section:?}");
}

// --- 32: in a split the chips are in the divider's menu -----------------------------------------

fn split_of(h: &Harness) -> &n0te_desktop::split::Split {
    match &h.app.screen {
        n0te_desktop::app::Screen::Notebook(s) => s,
        _ => panic!("no notebook open"),
    }
}

/// The demo notebook and another one, the demo open; (harness, demo, other).
fn two_open(tag: &str) -> (Harness, String, String) {
    let root = temp_root(tag);
    let lib = Library::open(&root).unwrap();
    let demo = n0te_desktop::demo::save_into(&lib);
    let other = lib.create_notebook("Zweites").unwrap();
    lib.save_notebook(&other).unwrap();
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).expect("tiny-skia renderer");
    h.message(Message::Open(demo.clone()));
    h.events(&[]);
    h.events(&[]);
    (h, demo, other.id())
}

#[test]
fn in_a_split_the_chips_are_in_the_dividers_menu() {
    use n0te_desktop::{editor, split};
    let (mut h, _demo, other) = two_open("divider");
    h.frame();
    assert!(h.bounds_of(editor::id("chip-zoom")).is_some(), "one pane: the chips at its bottom");
    h.message(Message::Split(split::Msg::Beside(other, None)));
    h.events(&[]);
    h.events(&[]);
    h.frame();
    assert!(h.bounds_of(editor::id("chip-zoom")).is_none() && h.bounds_of(editor::id("chip-page")).is_none(), "no chips over the pages");
    let s = split_of(&h);
    let (a, b) = (s.panes[0].key, s.panes[1].key);
    let ca = s.panes[0].camera;
    let fraction = s.fraction;
    let at = iced::Point::new(ca.origin.x + ca.viewport.width + split::GAP / 2.0, ca.origin.y + ca.viewport.height / 2.0);
    // A drag moves it and opens nothing.
    h.press_at(at);
    h.move_to(iced::Point::new(at.x - 160.0, at.y));
    h.release();
    let s = split_of(&h);
    assert!(s.fraction < fraction - 0.05 && s.divider_menu.is_none(), "dragged: {} → {}", fraction, s.fraction);
    // B is the active pane (a click on its page).
    let cb = s.panes[1].camera;
    h.click(iced::Point::new(cb.origin.x + cb.viewport.width / 2.0, cb.origin.y + 200.0));
    assert_eq!(split_of(&h).active, b);
    // A click on the divider: its menu, with each pane's chips.
    let ca = split_of(&h).panes[0].camera;
    let at = iced::Point::new(ca.origin.x + ca.viewport.width + split::GAP / 2.0, ca.origin.y + ca.viewport.height / 2.0);
    h.click(at);
    assert!(split_of(&h).divider_menu.is_some(), "the divider's menu");
    h.frame();
    let card = h.bounds_of(split::divider_menu_id()).expect("its card");
    let zoom = h.bounds_of(editor::id("chip-zoom")).expect("the first pane's zoom chip, in it");
    assert!(card.contains(zoom.center()));
    // A click beside closes it; a chip there works on its pane (which becomes the active one).
    h.click(iced::Point::new(at.x + 300.0, at.y));
    assert!(split_of(&h).divider_menu.is_none(), "a click beside closes it");
    h.click(at);
    h.frame();
    let zoom = h.bounds_of(editor::id("chip-zoom")).expect("the zoom chip");
    h.click(zoom.center());
    let s = split_of(&h);
    assert!(s.panes[0].zoom_lock && !s.panes[1].zoom_lock, "the first pane's zoom is locked");
    assert_eq!(s.active, a, "and it is the active one");
    assert!(s.divider_menu.is_none());
}

// --- 37: many folders: a search and a tree, the recent ones first -------------------------------

#[test]
fn the_import_finds_its_folder_by_a_search_among_many() {
    use n0te_desktop::importer::Msg as I;
    let mut books: Vec<(String, String)> = (0..14).map(|i| (format!("Blatt {i}"), format!("Fach {i:02}/Übungen"))).collect();
    books.push(("Skript".into(), "HM1/Klausurvorbereitung".into()));
    let refs: Vec<(&str, &str)> = books.iter().map(|(t, f)| (t.as_str(), f.as_str())).collect();
    let (mut h, root, _) = library("folders", Size::new(1600.0, 900.0), &refs);
    let file = root.join("Musterloesung.pdf");
    std::fs::write(&file, pdf_of(&h.app, 1)).unwrap();
    h.message(Message::FileDropped(file));
    h.frame();
    // The notebook changed last: its folder is offered first.
    assert!(h.bounds_of(n0te_desktop::library::folder_row_id("import", "recent-HM1/Klausurvorbereitung")).is_some(), "used lately");
    assert!(h.bounds_of(n0te_desktop::importer::folder_tile_id("")).is_some(), "Ohne Ordner");
    // A search: only what matches, with its path.
    h.message(Message::Incoming(I::FolderQuery("übung 07".into())));
    h.frame();
    assert!(h.bounds_of(n0te_desktop::importer::folder_tile_id("Fach 07/Übungen")).is_some());
    assert!(h.bounds_of(n0te_desktop::importer::folder_tile_id("Fach 08/Übungen")).is_none());
    let row = h.bounds_of(n0te_desktop::importer::folder_tile_id("Fach 07/Übungen")).unwrap();
    h.click(row.center());
    let inc = h.app.incoming.as_ref().unwrap();
    assert_eq!((inc.folder.as_str(), inc.folder_query.as_str()), ("Fach 07/Übungen", ""), "picked; the search is done");
    h.message(Message::Incoming(I::Confirm));
    assert!(h.app.entries.iter().any(|e| e.title == "Musterloesung" && e.folder == "Fach 07/Übungen"));
}
