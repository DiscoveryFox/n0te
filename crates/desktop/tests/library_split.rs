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
    other.add_sheet(None, 0, &n0te_core::notebook::SheetSpec::a4(n0te_core::notebook::Background::Grid)).unwrap();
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

// --- 2: where a PDF's pages go in a notebook ------------------------------------------------------

fn open_of(h: &Harness) -> &n0te_desktop::app::Open {
    let s = split_of(h);
    s.active_pane()
}

/// The sheets of the open notebook in outline order: (sheet id, a PDF page).
fn sheets(h: &Harness) -> Vec<(String, bool)> {
    open_of(h).nb.outline(true).into_iter().filter_map(|r| match r {
        n0te_core::notebook::OutlineRow::Sheet { sheet_id, spec, .. } => Some((sheet_id, spec.pdf.is_some())),
        _ => None,
    }).collect()
}

#[test]
fn a_dropped_pdf_goes_where_it_is_told_at_the_start_after_a_page_or_at_the_end() {
    use n0te_core::import::Place;
    use n0te_desktop::importer::{Msg as I, To};
    let (mut h, demo, _) = two_open("place");
    let file = temp_root("place-file").with_extension("pdf");
    std::fs::write(&file, pdf_of(&h.app, 2)).unwrap();
    let before = sheets(&h).len();
    // Dropped in the notebook: appended after the page in view, preselected; the strip lists its pages.
    h.message(Message::FileDropped(file.clone()));
    let inc = h.app.incoming.clone().unwrap();
    assert_eq!(inc.to, To::Append(demo.clone()));
    assert!(matches!(inc.place, Place::After(_)), "{:?}", inc.place);
    assert!(!inc.pages.is_empty(), "its pages for the strip");
    h.frame();
    assert!(h.bounds_of(n0te_desktop::pdf_pick::place_id("start")).is_some(), "the place chips");
    // At the start.
    h.message(Message::Incoming(I::Place(Place::Start)));
    h.message(Message::Incoming(I::Confirm));
    let s = sheets(&h);
    assert_eq!(s.len(), before + 2);
    assert!(s[0].1 && s[1].1 && !s[2].1, "the PDF's two pages come first");
    // At the end.
    h.message(Message::FileDropped(file.clone()));
    h.message(Message::Incoming(I::Place(Place::End)));
    h.message(Message::Incoming(I::Confirm));
    let s = sheets(&h);
    assert!(s[s.len() - 1].1 && s[s.len() - 2].1, "and at the end");
}

// --- 13: PDFs like pictures: the ones taken in lately first, with their first pages ---------------

#[test]
fn pdf_einfuegen_offers_the_pdfs_taken_in_lately_and_puts_the_pages_where_chosen() {
    use n0te_core::import::Place;
    let (mut h, _demo, _) = two_open("pdfpick");
    let file = temp_root("pdfpick-file").with_extension("pdf");
    std::fs::write(&file, pdf_of(&h.app, 1)).unwrap();
    h.app.settings.pdf_used = vec![(file.to_string_lossy().into_owned(), 10), ("/gone/away.pdf".into(), 20)];
    let list = n0te_desktop::pdf_pick::recent(&h.app);
    assert_eq!(list.first().map(|r| (r.path.clone(), r.used)), Some((file.clone(), true)), "taken in lately first; a gone one left out");
    assert!(!list.iter().any(|r| r.path.to_string_lossy() == "/gone/away.pdf"));
    h.message(Message::ShowPdfImport(true));
    assert!(matches!(h.app.pdf_pick.place, Place::After(_)), "after the page in view at first");
    h.frame();
    assert!(h.bounds_of(n0te_desktop::pdf_pick::pick_id()).is_some(), "Datei wählen …");
    assert!(h.bounds_of(n0te_desktop::pdf_pick::recent_id(0)).is_some(), "the PDF taken in lately");
    // At the start: its page comes first; it leads the list next time.
    h.message(Message::PdfPick(n0te_desktop::pdf_pick::Msg::Place(Place::Start)));
    let recent = h.bounds_of(n0te_desktop::pdf_pick::recent_id(0)).unwrap();
    h.click(recent.center());
    assert!(!h.app.show_pdf_import, "the dialog closes");
    assert!(sheets(&h)[0].1, "the PDF's page is the first");
    assert_eq!(h.app.settings.pdf_used[0].0, file.to_string_lossy());
}

// --- 3: the export shows what it will hold --------------------------------------------------------

#[test]
fn the_export_shows_a_preview_of_its_pages() {
    use n0te_desktop::app::ExportWhat;
    let (mut h, _demo, _) = two_open("preview");
    h.message(Message::ShowExport(true));
    h.frame();
    let all = h.bounds_of(n0te_desktop::library::export_preview_id()).expect("the preview");
    assert!(all.width > 100.0);
    let n = open_of(&h).nb.sheet_order_by(n0te_core::notebook::ExportOrder::Inline).len();
    assert!(n > 1);
    assert_eq!(n0te_core::import::export_list(&open_of(&h).nb, None, n0te_core::notebook::ExportOrder::Inline).len(), n, "all of them");
    // This page only: its page (and its side pages).
    h.message(Message::ExportMode(ExportWhat::Current));
    h.frame();
    assert!(h.bounds_of(n0te_desktop::library::export_preview_id()).is_some());
    let o = open_of(&h);
    let sel = n0te_desktop::library::export_selection(o, &Default::default(), ExportWhat::Current).unwrap();
    assert!(!sel.is_empty() && sel.len() < n);
}

// --- 5: presenting: the next slide comes in as the settings say ------------------------------------

#[test]
fn presenting_the_next_slide_slides_in_and_the_transition_is_kept() {
    use n0te_desktop::slides::{self, Msg as S};
    let (mut h, _demo, _) = two_open("transition");
    h.message(Message::Slides(S::Transition(n0te_core::present::Transition::Slide)));
    h.message(Message::Slides(S::Duration(200)));
    h.message(Message::Slides(S::Vertical(true)));
    assert_eq!((h.app.settings.slides_transition.as_str(), h.app.settings.slides_ms, h.app.settings.slides_vertical), ("slide", 200, true));
    h.message(Message::Slides(S::Start(true)));
    h.events(&[]);
    h.message(Message::Slides(S::Next));
    assert!(open_of(&h).slides.as_ref().unwrap().change.is_some_and(|(_, forward)| forward), "a change runs, forward");
    assert!(slides::changing(&h.app), "the frame clock runs meanwhile");
    h.frame();
    std::thread::sleep(std::time::Duration::from_millis(260));
    assert!(!slides::changing(&h.app), "done after its time");
    // None: at once.
    h.message(Message::Slides(S::Transition(n0te_core::present::Transition::None)));
    h.message(Message::Slides(S::Prev));
    assert!(!slides::changing(&h.app));
}

// --- 30: a page beside on the other device ---------------------------------------------------------

#[test]
fn a_page_opens_beside_when_an_own_device_asks_and_the_page_menu_offers_it() {
    use n0te_desktop::live::{Device, LiveEvent};
    let (mut h, demo, other) = two_open("beside-remote");
    let sheet = h.app.lib.load_notebook(&other).ok().and_then(|nb| nb.outline(true).into_iter().find_map(|r| match r {
        n0te_core::notebook::OutlineRow::Sheet { sheet_id, .. } => Some(sheet_id),
        _ => None,
    }));
    h.message(Message::Live(LiveEvent::OpenBeside { device: "tab".into(), notebook: other.clone(), sheet: sheet.clone().unwrap_or_default() }));
    h.events(&[]);
    let s = split_of(&h);
    assert_eq!(s.panes.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), vec![demo.as_str(), other.as_str()], "beside the open one");
    // The page menu offers it for an own device that is online.
    h.app.devices = vec![Device { id: "tab".into(), name: "Tablet".into(), online: true }];
    h.message(Message::ShowPage(true));
    h.frame();
    assert!(h.find("Auf Tablet daneben öffnen").is_some(), "in the page menu");
    h.message(Message::OpenBesideOn("tab".into(), "s1".into()));
    assert!(!h.app.page_panel, "the menu closes");
}

// --- 31: more than two panes ---------------------------------------------------------------------

#[test]
fn with_more_panes_on_any_pane_is_split_again_up_to_four() {
    use n0te_desktop::split::{self, Msg as P};
    let (mut h, demo, other) = two_open("grid");
    // Off: the menu doesn't offer it, a split asked for anyway does nothing.
    h.message(Message::Split(P::SplitPane(true)));
    assert_eq!(split_of(&h).panes.len(), 1);
    h.message(Message::ManyPanes(true));
    h.message(Message::Split(P::Menu(Some(iced::Point::new(800.0, 60.0)))));
    h.frame();
    assert!(h.bounds_of(split::menu_id("split-across")).is_some(), "⧉ offers it");
    h.message(Message::Split(P::SplitPane(true)));
    h.message(Message::Split(P::SplitPane(false)));
    h.events(&[]);
    h.events(&[]);
    let s = split_of(&h);
    assert_eq!(s.panes.len(), 3);
    assert!(s.grid.is_some());
    // Split side by side, then the active (left) one above/below: two on the left, one on the right.
    let (a, b, c) = (s.panes[0].camera, s.panes[1].camera, s.panes[2].camera);
    assert!((a.origin.x - b.origin.x).abs() < 1.0 && b.origin.y > a.origin.y + 100.0 && c.origin.x > a.origin.x + 300.0, "{a:?} {b:?} {c:?}");
    // "Anderes Notizbuch" goes beside the active pane: the next one.
    let first = s.panes[0].key;
    h.message(Message::Activate(first));
    h.message(Message::Split(P::Beside(other.clone(), None)));
    let s = split_of(&h);
    assert_eq!(s.panes.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), vec![demo.as_str(), other.as_str(), demo.as_str()]);
    // A fourth, then no more.
    h.message(Message::Split(P::SplitPane(false)));
    h.message(Message::Split(P::SplitPane(true)));
    assert_eq!(split_of(&h).panes.len(), 4);
    // Closing: back to three, then to one (as ever).
    for _ in 0..3 {
        let k = split_of(&h).panes.last().unwrap().key;
        h.message(Message::Split(P::Close(k)));
    }
    let s = split_of(&h);
    assert_eq!(s.panes.len(), 1);
    assert!(s.grid.is_none());
}
