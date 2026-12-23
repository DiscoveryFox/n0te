//! End-to-end UI tests through iced's real event path (headless tiny-skia, no window): the
//! library, opening a notebook, wheel pan/zoom, outline jumps, folding a group by clicking its
//! title in the page view, keyboard paging, importing a `.n0te` bundle.

mod harness;

use harness::Harness;
use iced::keyboard::key::Named;
use iced::{Point, Size};
use n0te_core::notebook::OutlineRow;
use n0te_core::store::Library;
use n0te_desktop::app::{Message, Screen};
use n0te_desktop::{App, demo};

fn temp_root(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("n0te-ui-{tag}-{}-{}", std::process::id(), n0te_core::ids::new_id(9)))
}

/// A library with the demo notebook, opened.
fn opened(tag: &str) -> Harness {
    let root = temp_root(tag);
    let id = demo::save_into(&Library::open(&root).unwrap());
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).expect("tiny-skia renderer");
    assert_eq!(h.app.entries.len(), 1, "library lists the notebook");
    h.message(Message::Open(id));
    h.events(&[]);
    h.events(&[]);
    h
}

fn open(h: &Harness) -> &n0te_desktop::app::Open {
    match &h.app.screen {
        Screen::Notebook(o) => o,
        Screen::Library => panic!("no notebook open"),
    }
}

/// Lets a view that eases (following someone) get there: a second and a half of frames.
fn settle(h: &mut Harness) {
    let t0 = std::time::Instant::now();
    for i in 1..=90 {
        h.message(Message::Glide(t0 + std::time::Duration::from_millis(16 * i)));
    }
}

#[test]
fn wheel_pans_ctrl_wheel_zooms_and_outline_jumps() {
    let mut h = opened("wheel");
    let c0 = open(&h).camera;
    assert!(c0.viewport.width > 0.0, "page view reported its size");
    let center = Point::new(900.0, 450.0);
    h.scroll(center, 0.0, -120.0);
    let c1 = open(&h).camera;
    assert!((c1.y - c0.y - 120.0 / c0.zoom).abs() < 0.01, "{c0:?} -> {c1:?}");
    // Ctrl + wheel zooms around the cursor: the page point under it stays put.
    // Where the page view sits in the window (whatever bars are above or below it).
    let origin = (c1.origin.x, c1.origin.y);
    let page_at = |c: n0te_desktop::pages::Camera| Point::new(c.x + (center.x - origin.0) / c.zoom, c.y + (center.y - origin.1) / c.zoom);
    let before = page_at(c1);
    h.set_modifiers(iced::keyboard::Modifiers::CTRL);
    h.scroll(center, 0.0, 100.0);
    h.set_modifiers(iced::keyboard::Modifiers::empty());
    let c2 = open(&h).camera;
    assert!(c2.zoom > c1.zoom);
    let after = page_at(c2);
    assert!((before.x - after.x).abs() < 0.5 && (before.y - after.y).abs() < 0.5, "{before:?} vs {after:?}");
    // Jump to the last main page from the outline.
    let o = open(&h);
    let last = *o.pages.mains().last().unwrap();
    let (sheet, number) = (o.pages.pages[last].placed.sheet_id.clone(), o.pages.pages[last].placed.number);
    h.message(Message::Jump(sheet));
    let o = open(&h);
    assert_eq!(o.pages.current_number(&o.camera), number);
}

#[test]
fn text_boxes_take_few_sizes_while_zooming_and_the_exact_one_once_it_rests() {
    let mut h = opened("textzoom");
    let center = Point::new(900.0, 450.0);
    assert!(open(&h).zoomed_at.is_none());
    h.scroll(center, 0.0, -50.0);
    assert!(open(&h).zoomed_at.is_none(), "panning is no zoom");
    h.set_modifiers(iced::keyboard::Modifiers::CTRL);
    h.scroll(center, 0.0, 30.0);
    h.set_modifiers(iced::keyboard::Modifiers::empty());
    assert!(open(&h).zoomed_at.is_some(), "zooming: the text boxes wait for it to rest");
    // (Zoomed just now: the frames above may have taken longer than the rest itself.)
    if let Screen::Notebook(s) = &mut h.app.screen {
        s.zoomed_at = Some(std::time::Instant::now());
    }
    h.message(Message::TextSettle);
    assert!(open(&h).zoomed_at.is_some(), "not rested yet");
    std::thread::sleep(std::time::Duration::from_millis(200));
    h.message(Message::TextSettle);
    assert!(open(&h).zoomed_at.is_none(), "rested: laid out at the exact zoom again");
}

#[test]
fn several_wheel_events_in_one_batch_all_count() {
    use iced::mouse::{Event as Mouse, ScrollDelta};
    let mut h = opened("batch");
    let c0 = open(&h).camera;
    h.cursor = iced::mouse::Cursor::Available(Point::new(900.0, 450.0));
    let wheel = |y| iced::Event::Mouse(Mouse::WheelScrolled { delta: ScrollDelta::Pixels { x: 0.0, y } });
    h.events(&[wheel(-40.0), wheel(-40.0), wheel(-40.0)]);
    assert!((open(&h).camera.y - c0.y - 120.0 / c0.zoom).abs() < 0.01);
}

#[test]
fn clicking_a_group_title_folds_it_and_numbers_stay() {
    let mut h = opened("fold");
    let o = open(&h);
    let rows_before = o.rows.len();
    let total = o.pages.total_pages;
    let last_number = o.pages.pages.iter().filter(|p| p.placed.side == 0).last().unwrap().placed.number;
    // Bring the first group title into view and click it.
    let header = o.pages.headers[0].clone();
    let cam = n0te_desktop::pages::Camera { y: header.rect.y0 - 40.0, ..o.camera };
    h.message(Message::Camera(cam));
    // Where the page view sits in the window (whatever bars are above or below it).
    let origin = (cam.origin.x, cam.origin.y);
    let at = Point::new(origin.0 + (header.rect.x0 + 40.0 - cam.x) * cam.zoom, origin.1 + (header.rect.y0 + 10.0 - cam.y) * cam.zoom);
    h.click(at);
    let o = open(&h);
    assert!(o.rows.len() < rows_before, "group folded: {} -> {}", rows_before, o.rows.len());
    assert_eq!(o.pages.total_pages, total);
    assert_eq!(o.pages.pages.iter().filter(|p| p.placed.side == 0).last().unwrap().placed.number, last_number, "numbers don't change when folding");
    assert!(matches!(o.rows.iter().find(|r| matches!(r, OutlineRow::Group { node, .. } if *node == header.node)), Some(OutlineRow::Group { collapsed: true, .. })));
    // The fold is saved.
    h.message(Message::Fold(header.node.clone()));
    assert_eq!(open(&h).rows.len(), rows_before);
}

#[test]
fn page_down_pages_and_escape_returns_to_the_library() {
    let mut h = opened("keys");
    let o = open(&h);
    let first = o.pages.current_number(&o.camera);
    // Shortcuts arrive through the keyboard subscription, which the harness doesn't run.
    let key = |h: &Harness, k: Named| match h.key_event(iced::keyboard::Key::Named(k), None)[0].clone() {
        iced::Event::Keyboard(e) => Message::Key(e),
        _ => unreachable!(),
    };
    let m = key(&h, Named::PageDown);
    h.message(m);
    let o = open(&h);
    assert!(o.pages.current_number(&o.camera) > first);
    let m = key(&h, Named::Escape);
    h.message(m);
    assert!(matches!(h.app.screen, Screen::Library));
}

/// Slide mode: on from the Präsentieren menu (its own button in the bar), the view fits one slide; the keys and "Weiter" go slide by
/// slide; the view stays on the slide and a pull past it turns; side pages count only when
/// switched on; presenting hides the bars, Esc goes back to editing, then out.
#[test]
fn slide_mode_shows_one_slide_at_a_time() {
    use n0te_desktop::slides::{self, Msg as S};
    let mut h = opened("slides");
    let key = |h: &Harness, k: Named| match h.key_event(iced::keyboard::Key::Named(k), None)[0].clone() {
        iced::Event::Keyboard(e) => Message::Key(e),
        _ => unreachable!(),
    };
    let mains: Vec<String> = open(&h).pages.pages.iter().filter(|p| p.placed.side == 0 && !p.placed.is_board()).map(|p| p.placed.sheet_id.clone()).collect();
    assert!(mains.len() >= 3);
    // The Präsentieren button's menu offers it.
    let button = h.bounds_of(n0te_desktop::editor::id("present")).expect("Präsentieren in the bar");
    h.click(button.center());
    assert_eq!(h.app.chrome.menu.map(|(m, _)| m), Some(n0te_desktop::editor::Menu::Present));
    assert!(shows(&mut h, "Folienmodus"));
    h.message(Message::Slides(S::Start(false)));
    let fitted = |h: &Harness| {
        let o = open(h);
        let sheet = o.slides.as_ref().expect("slide mode").sheet.clone();
        let r = o.pages.pages[o.pages.page_of_sheet(&sheet).unwrap()].placed.rect;
        let v = o.camera.view_rect();
        assert!(v.x0 <= r.x0 + 0.5 && v.y0 <= r.y0 + 0.5 && v.x1 >= r.x1 - 0.5 && v.y1 >= r.y1 - 0.5, "the whole slide shows: {r:?} in {v:?}");
        sheet
    };
    assert_eq!(fitted(&h), mains[0]);
    h.frame();
    assert!(shows(&mut h, "Präsentieren"), "the bar under the slide");
    // Keys and "Weiter".
    let m = key(&h, Named::PageDown);
    h.message(m);
    assert_eq!(fitted(&h), mains[1]);
    h.message(Message::Slides(S::Next));
    assert_eq!(fitted(&h), mains[2]);
    let m = key(&h, Named::ArrowLeft);
    h.message(m);
    assert_eq!(fitted(&h), mains[1]);
    // Panning stays on the slide; pulled far past it, it turns.
    let c = open(&h).camera;
    h.message(Message::Camera(n0te_desktop::pages::Camera { y: c.y + 40.0 / c.zoom, ..c }));
    assert_eq!(fitted(&h), mains[1], "a small pull doesn't turn");
    h.message(Message::Camera(n0te_desktop::pages::Camera { y: c.y + 2000.0 / c.zoom, ..c }));
    assert_eq!(fitted(&h), mains[2], "a pull past the slide turns");
    // Side pages as slides: more of them, in reading order (left ones, the page, right ones).
    let only_mains = slides::list(open(&h), false).len();
    h.message(Message::Slides(S::Sides(true)));
    let all = slides::list(open(&h), true);
    assert!(all.len() > only_mains, "the demo has side pages");
    h.message(Message::Slides(S::Sides(false)));
    // Presenting: the bars go, Esc back to editing, then out.
    h.message(Message::Slides(S::Start(true)));
    assert!(open(&h).slides.as_ref().unwrap().present);
    h.frame();
    assert!(h.bounds_of(n0te_desktop::editor::id("back")).is_none(), "no bar while presenting");
    let m = key(&h, Named::Escape);
    h.message(m);
    assert!(!open(&h).slides.as_ref().unwrap().present);
    let m = key(&h, Named::Escape);
    h.message(m);
    assert!(open(&h).slides.is_none());
    assert!(matches!(h.app.screen, Screen::Notebook(_)), "Esc left slide mode, not the notebook");
}

/// 1.0: presenting started from the normal view ends where it began ("Verkleinern" and Esc):
/// the same place, zoom and zoom lock, not slide mode. Started from slide mode, it goes back
/// to slide mode as before.
#[test]
fn leaving_presenting_goes_back_to_where_it_started() {
    use n0te_desktop::slides::Msg as S;
    let mut h = opened("present-back");
    let c = open(&h).camera;
    let moved = n0te_desktop::pages::Camera { zoom: c.zoom * 1.7, x: c.x + 37.0, y: c.y + 410.0, ..c };
    h.message(Message::Camera(moved));
    let before = open(&h).camera;
    let zl = !open(&h).zoom_lock;
    h.message(Message::Chrome(n0te_desktop::editor::Msg::ZoomLock(zl)));
    h.message(Message::Slides(S::Start(true)));
    assert!(open(&h).slides.as_ref().is_some_and(|s| s.present));
    assert_ne!(open(&h).camera, before, "presenting fits the slide");
    // "Verkleinern" (the round button) is Stop(true).
    h.message(Message::Slides(S::Stop(true)));
    assert!(open(&h).slides.is_none(), "not into slide mode");
    assert_eq!(open(&h).camera, before, "the same place and zoom");
    assert_eq!(open(&h).zoom_lock, zl, "the zoom lock as before");
    // From slide mode it goes back to slide mode, as before.
    h.message(Message::Slides(S::Start(false)));
    h.message(Message::Slides(S::Start(true)));
    h.message(Message::Slides(S::Stop(true)));
    assert!(open(&h).slides.as_ref().is_some_and(|s| !s.present), "back to slide mode");
}

/// Presenting: the slide on the screen, the part of the screen it may show in (the pane, as
/// drawn: stretched with Strecken) and the controls' rectangle, all in window coordinates.
fn present_rects(h: &mut Harness) -> (iced::Rectangle, iced::Rectangle, iced::Rectangle) {
    use n0te_desktop::slides;
    h.events(&[]);
    h.events(&[]);
    let controls = [false, true].into_iter().filter_map(|u| h.bounds_of(slides::controls_id(u))).find(|r| r.x > -1000.0).expect("the controls show");
    let o = open(h);
    let sl = o.slides.as_ref().expect("slide mode");
    let r = o.pages.pages[o.pages.page_of_sheet(&sl.sheet).unwrap()].placed.rect;
    let pane = slides::screen_rect(o);
    let k = (pane.width / o.camera.viewport.width, pane.height / o.camera.viewport.height);
    let view = iced::Rectangle::new(o.camera.origin, o.camera.viewport);
    let st = |p: Point| Point::new(pane.x + (p.x - pane.x) * k.0, pane.y + (p.y - pane.y) * k.1);
    let (a, b) = (st(o.camera.to_screen(view, r.x0, r.y0)), st(o.camera.to_screen(view, r.x1, r.y1)));
    (iced::Rectangle::new(a, Size::new(b.x - a.x, b.y - a.y)), pane, controls)
}

/// The part of `a` that `b` covers (0: none).
fn overlap(a: iced::Rectangle, b: iced::Rectangle) -> f32 {
    let w = (a.x + a.width).min(b.x + b.width) - a.x.max(b.x);
    let h = (a.y + a.height).min(b.y + b.height) - a.y.max(b.y);
    if w <= 0.0 || h <= 0.0 { 0.0 } else { w * h }
}

/// Presenting fits the slide as chosen (Einpassen, An Breite, An Höhe, Füllen, Strecken) as
/// large as the window allows, and its controls never cover it: a row below it or a column
/// beside it. Editing, the bar under the slide doesn't cover it either.
#[test]
fn presenting_fits_the_slide_as_chosen_and_the_controls_never_cover_it() {
    use n0te_core::present::Fit;
    use n0te_desktop::slides::{self, Msg as S};
    let mut h = opened("present-fit");
    h.message(Message::Slides(S::Start(false)));
    h.events(&[]);
    h.events(&[]);
    // Editing: the bar under the slide.
    let bar = h.bounds_of(slides::bar_id()).expect("the bar under the slide");
    {
        let o = open(&h);
        let sl = o.slides.as_ref().unwrap();
        let r = o.pages.pages[o.pages.page_of_sheet(&sl.sheet).unwrap()].placed.rect;
        let view = iced::Rectangle::new(o.camera.origin, o.camera.viewport);
        let (a, b) = (o.camera.to_screen(view, r.x0, r.y0), o.camera.to_screen(view, r.x1, r.y1));
        let slide = iced::Rectangle::new(a, Size::new(b.x - a.x, b.y - a.y));
        assert_eq!(overlap(slide, bar), 0.0, "editing: the bar {bar:?} is below the slide {slide:?}");
    }
    h.message(Message::Slides(S::Start(true)));
    slides::SOFTWARE_STRETCH.store(true, std::sync::atomic::Ordering::Relaxed);
    let window = iced::Rectangle::new(Point::ORIGIN, Size::new(1600.0, 900.0));
    for fit in Fit::ALL {
        h.message(Message::Slides(S::Fit(fit)));
        let (slide, pane, controls) = present_rects(&mut h);
        let shown = slide.intersection(&pane).expect("the slide shows");
        assert_eq!(overlap(shown, controls), 0.0, "{fit:?}: the controls {controls:?} lie beside the slide {shown:?}");
        assert!(overlap(controls, window) > controls.width * controls.height - 1.0, "{fit:?}: the controls are on the screen");
        let near = |a: f32, b: f32| (a - b).abs() < 1.5;
        match fit {
            Fit::Whole => {
                assert!(slide.x >= pane.x - 1.0 && slide.y >= pane.y - 1.0 && slide.x + slide.width <= pane.x + pane.width + 1.0 && slide.y + slide.height <= pane.y + pane.height + 1.0, "the whole slide: {slide:?} in {pane:?}");
                assert!(near(slide.width, pane.width) || near(slide.height, pane.height), "as large as it gets: {slide:?} in {pane:?}");
                // A page on a wide screen: the controls stand beside it and cost nothing.
                assert!(near(slide.height, 900.0), "the whole height: {slide:?}");
            }
            Fit::Width => assert!(near(slide.width, pane.width) && near(slide.y, pane.y), "{fit:?}: the width fills, from the top: {slide:?} in {pane:?}"),
            Fit::Height => assert!(near(slide.height, pane.height), "{fit:?}: {slide:?} in {pane:?}"),
            Fit::Fill => assert!(slide.x <= pane.x + 1.0 && slide.y <= pane.y + 1.0 && slide.x + slide.width >= pane.x + pane.width - 1.0 && slide.y + slide.height >= pane.y + pane.height - 1.0, "{fit:?}: covers {pane:?}: {slide:?}"),
            Fit::Stretch => {
                assert!(near(slide.x, pane.x) && near(slide.y, pane.y) && near(slide.width, pane.width) && near(slide.height, pane.height), "{fit:?}: exactly the pane: {slide:?} vs {pane:?}");
                let r = slide.width / slide.height;
                let o = open(&h);
                let p = o.pages.pages[o.pages.page_of_sheet(&o.slides.as_ref().unwrap().sheet).unwrap()].placed.rect;
                assert!((r - p.width() / p.height()).abs() > 0.1, "distorted: {r} vs {}", p.width() / p.height());
            }
        }
    }
    slides::SOFTWARE_STRETCH.store(false, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(h.app.settings.slides_fit, "stretch", "kept in the settings");
    h.message(Message::Slides(S::Fit(Fit::Whole)));
}

/// "Knöpfe ausblenden": the slide takes the whole window, the controls fade after a while and
/// come back when the pointer moves; n0te Laptop's clicks at the edges turn the slide.
#[test]
fn hidden_controls_fade_and_come_back_and_the_edges_turn() {
    use n0te_desktop::slides::{self, Msg as S};
    let mut h = opened("present-hide");
    h.message(Message::Slides(S::Start(true)));
    h.message(Message::Slides(S::Hide(true)));
    let (_, pane, _) = present_rects(&mut h);
    assert!(pane.width >= 1599.0 && pane.height >= 899.0, "the whole window: {pane:?}");
    if let Screen::Notebook(s) = &mut h.app.screen
        && let Some(sl) = s.slides.as_mut()
    {
        sl.woke = std::time::Instant::now() - slides::FADE - std::time::Duration::from_millis(100);
    }
    h.message(Message::Tick);
    assert!(open(&h).slides.as_ref().unwrap().faded, "faded");
    h.events(&[]);
    assert!(open(&h).slides.as_ref().unwrap().controls.get().is_none(), "not shown");
    h.move_to(Point::new(800.0, 450.0));
    assert!(!open(&h).slides.as_ref().unwrap().faded, "the pointer moved: back");
    h.message(Message::Slides(S::Hide(false)));
    // The edges: a click near the right edge turns on, near the left one back; the middle doesn't.
    let sheet = |h: &Harness| open(h).slides.as_ref().unwrap().sheet.clone();
    let first = sheet(&h);
    let (_, pane, _) = present_rects(&mut h);
    let y = pane.y + pane.height / 2.0;
    h.click(Point::new(pane.x + pane.width / 2.0, y));
    assert_eq!(sheet(&h), first, "the middle doesn't turn");
    h.click(Point::new(pane.x + pane.width - 10.0, y));
    let second = sheet(&h);
    assert_ne!(second, first, "the right edge turns on");
    h.click(Point::new(pane.x + 10.0, y));
    assert_eq!(sheet(&h), first, "the left edge back");
    assert!(!h.app.settings.slides_hide);
}

#[test]
fn importing_a_bundle_adds_and_opens_the_notebook() {
    let tablet = Library::open(temp_root("tablet")).unwrap();
    let id = demo::save_into(&tablet);
    let file = temp_root("bundle").with_extension("n0te");
    std::fs::write(&file, tablet.export_bundle(&id).unwrap()).unwrap();
    let mut h = Harness::new(App::new(temp_root("laptop")), "tiny-skia", Size::new(1600.0, 900.0), 1.0).unwrap();
    assert!(h.app.entries.is_empty());
    h.message(Message::Import(file));
    assert_eq!(h.app.entries.len(), 1);
    assert!(matches!(&h.app.screen, Screen::Notebook(o) if o.id == id));
}

/// A two-page PDF made with the app's own pdfium.
fn two_page_pdf(app: &App) -> Vec<u8> {
    use n0te_pdf::pdfium_render::prelude::*;
    let pdf = app.pdf.as_ref().expect("pdfium (third_party/pdfium) for the PDF tests");
    pdf.worker
        .call(10, |docs| {
            docs.engine().with_raw(|p| {
                let mut doc = p.create_new_pdf().unwrap();
                let font = doc.fonts_mut().helvetica();
                for i in 0..2 {
                    let mut page = doc.pages_mut().create_page_at_end(PdfPagePaperSize::a4()).unwrap();
                    page.objects_mut().create_text_object(PdfPoints::new(72.0), PdfPoints::new(742.0), &format!("Folie {i}"), font, PdfPoints::new(24.0)).unwrap();
                }
                doc.save_to_bytes().unwrap()
            })
        })
        .unwrap()
}

#[test]
fn pdf_import_insert_and_export() {
    let root = temp_root("pdf");
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).unwrap();
    let file = root.join("Vorlesung_03.pdf");
    std::fs::write(&file, two_page_pdf(&h.app)).unwrap();
    // In the library a PDF becomes a notebook named after the file.
    h.message(Message::ImportPdf(file.clone()));
    assert_eq!(h.app.entries.len(), 1);
    assert_eq!(h.app.entries[0].title, "Vorlesung 03");
    let pdf_pages = |h: &Harness| open(h).pages.pages.iter().filter(|p| p.placed.spec.pdf.is_some()).count();
    assert_eq!(pdf_pages(&h), 2);
    // Dropped inside the notebook it asks first ("Wohin?"): appended to this notebook after the
    // page in view is preselected.
    h.message(Message::FileDropped(file));
    assert!(matches!(h.app.incoming.as_ref().map(|i| &i.to), Some(n0te_desktop::importer::To::Append(id)) if *id == open(&h).id));
    h.message(Message::Incoming(n0te_desktop::importer::Msg::Confirm));
    assert_eq!(pdf_pages(&h), 4);
    // Tiles render in the background and show up on a later frame.
    h.events(&[]);
    std::thread::sleep(std::time::Duration::from_millis(400));
    h.events(&[]);
    // Export: whole notebook and the picked pages, into the export folder.
    h.app.export_dir = root.join("out");
    h.message(Message::Export(n0te_desktop::app::ExportWhat::All));
    let all = h.app.last_export.clone().expect("exported");
    let bytes = std::fs::read(&all).unwrap();
    assert!(bytes.starts_with(b"%PDF"));
    // "Seiten teilen" (the map): only the first page.
    use n0te_desktop::share_map::{Msg as Map, Preset};
    h.message(Message::ShareMap(Map::Open));
    h.message(Message::ShareMap(Map::Preset(Preset::None)));
    let first = open(&h).pages.pages[0].placed.sheet_id.clone();
    h.message(Message::ShareMap(Map::Tap(first)));
    h.message(Message::ShareMap(Map::Share));
    let picked = h.app.last_export.clone().unwrap();
    assert_ne!(picked, all, "a free name, not overwritten");
    assert!(std::fs::metadata(&picked).unwrap().len() < bytes.len() as u64);
}


/// Where the menu tests leave pictures of the menus (the test target's own temporary folder).
fn menu_shots() -> std::path::PathBuf {
    let d = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("menu-shots");
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// The zoom menu (0.53.0): − and + step through 50 75 100 150 200 300 and the menu stays; a
/// click on the value is 100 %; the lock is a segmented choice; slides aren't in it any more.
#[test]
fn the_zoom_menu_steps_through_the_presets_and_keeps_open() {
    use n0te_desktop::editor::{self, Menu};
    let mut h = opened("zoom-steps");
    h.message(Message::Zoom(1.0));
    let chip = h.bounds_of(editor::id("chip-zoom")).expect("the zoom chip");
    h.right_click(chip.center());
    assert_eq!(h.app.chrome.menu.map(|(m, _)| m), Some(Menu::Zoom));
    assert!(!shows(&mut h, "Folienmodus") && !shows(&mut h, "Standard beim Öffnen"), "slides have their button, the opening zoom is a setting");
    let row = h.bounds_of(editor::id("zoom-stepper")).expect("the stepper");
    // (Its row: … − [value] + and 8 px to the edge; the round buttons 34 px, the value 58.)
    let y = row.center_y();
    let plus = Point::new(row.x + row.width - 8.0 - 17.0, y);
    let value = Point::new(plus.x - 17.0 - 8.0 - 29.0, y);
    let minus = Point::new(value.x - 29.0 - 8.0 - 17.0, y);
    let zoom = |h: &Harness| (open(h).camera.zoom * 100.0).round();
    h.click(plus);
    assert_eq!(zoom(&h), 150.0);
    h.click(plus);
    assert_eq!(zoom(&h), 200.0);
    h.click(minus);
    assert_eq!(zoom(&h), 150.0);
    assert_eq!(h.app.chrome.menu.map(|(m, _)| m), Some(Menu::Zoom), "stepping keeps the menu open");
    h.click(value);
    assert_eq!(zoom(&h), 100.0, "the value: back to 100 %");
    // Locked and free again in the same menu.
    click_on(&mut h, editor::id("zoom-locked"));
    assert!(open(&h).zoom_lock);
    click_on(&mut h, editor::id("zoom-free"));
    assert!(!open(&h).zoom_lock);
    h.screenshot(menu_shots().join("zoom-menu.png"));
}

/// Präsentieren (0.53.0): its own button in the bar. Its menu starts slide mode or presenting;
/// its switches and choices keep it open; "Folie anpassen" and "Übergang" are smaller menus in
/// its place, with "‹" back; opened again it starts at its main list.
#[test]
fn the_present_button_starts_slides_and_sets_them_up() {
    use n0te_desktop::editor::{self, Menu, Msg as C};
    use n0te_desktop::i18n::tr;
    use n0te_desktop::slides;
    let mut h = opened("present-menu");
    let menu = |h: &Harness| h.app.chrome.menu.map(|(m, _)| m);
    click_on(&mut h, editor::id("present"));
    assert_eq!(menu(&h), Some(Menu::Present));
    for row in ["present", "slides", "fit", "transition", "sides", "hide"] {
        let b = h.bounds_of(slides::menu_id(row)).unwrap_or_else(|| panic!("{row} in the menu"));
        assert!(b.width <= 264.5, "{row}: 264 px wide, {b:?}");
    }
    // A switch: it changes, the menu stays.
    let sides = h.app.settings.slides_sides;
    click_on(&mut h, slides::menu_id("sides"));
    assert_eq!((h.app.settings.slides_sides, menu(&h)), (!sides, Some(Menu::Present)));
    // Folie anpassen: in the menu's place; a pick is ticked and the menu stays.
    click_on(&mut h, slides::menu_id("fit"));
    assert_eq!(h.app.chrome.sub, Some("fit"));
    assert!(h.bounds_of(slides::menu_id("sides")).is_none(), "the main list gave way");
    let height = h.find(tr("An Höhe")).expect("An Höhe");
    h.click(height.center());
    assert_eq!((h.app.settings.slides_fit.as_str(), menu(&h)), ("height", Some(Menu::Present)));
    h.screenshot(menu_shots().join("present-fit.png"));
    let back = h.find(tr("Folie anpassen")).expect("‹ Folie anpassen");
    h.click(back.center());
    assert_eq!(h.app.chrome.sub, None);
    // Übergang: the kinds, then its tempo and direction.
    click_on(&mut h, slides::menu_id("transition"));
    click_on(&mut h, iced::widget::Id::from("n0te-slides-transition-fade"));
    assert_eq!(h.app.settings.slides_transition, "fade");
    assert!(shows(&mut h, "Tempo") && shows(&mut h, "Senkrecht"));
    let down = h.find(n0te_desktop::theme::cased(tr("Senkrecht")).as_str()).expect("Senkrecht");
    h.click(down.center());
    assert!(h.app.settings.slides_vertical);
    h.screenshot(menu_shots().join("present-transition.png"));
    // Closed and opened again: the main list.
    h.message(Message::Chrome(C::Close));
    click_on(&mut h, editor::id("present"));
    assert_eq!(h.app.chrome.sub, None);
    h.screenshot(menu_shots().join("present-menu.png"));
    // Folienmodus: on (the menu closes), and the menu offers to end it.
    click_on(&mut h, slides::menu_id("slides"));
    assert!(open(&h).slides.is_some() && menu(&h).is_none());
    click_on(&mut h, editor::id("present"));
    click_on(&mut h, slides::menu_id("stop"));
    assert!(open(&h).slides.is_none());
    // Presenting from it.
    click_on(&mut h, editor::id("present"));
    click_on(&mut h, slides::menu_id("present"));
    assert!(open(&h).slides.as_ref().is_some_and(|s| s.present));
    h.message(Message::Slides(slides::Msg::Stop(false)));
    h.message(Message::Slides(slides::Msg::Fit(n0te_core::present::Fit::Whole)));
}

/// Live with the tablet (0.53.0): one segmented choice for who follows whom ("Ich folge" ends
/// "Folgt mir" and the other way round), the frame a switch; no tablet: one quiet line.
#[test]
fn the_live_menu_picks_who_follows_whom() {
    use n0te_desktop::editor::{self, Menu, Msg as C};
    let mut h = opened("live-menu");
    let at = h.bounds_of(editor::id("chip-live")).expect("the live chip");
    h.message(Message::Chrome(C::Open(Menu::Live, at)));
    assert!(shows(&mut h, "Tablet · nicht verbunden") && shows(&mut h, "Gerade nicht erreichbar"));
    assert!(!shows(&mut h, "Live starten"), "what can't work isn't offered");
    h.message(Message::Chrome(C::Close));
    h.app.live_session = Some(n0te_desktop::app::LiveSession { device: "tab".into(), name: "Tablet".into(), follow_them: false, they_follow: false });
    h.message(Message::Chrome(C::Open(Menu::Live, at)));
    let l = |h: &Harness| h.app.live_session.as_ref().map(|l| (l.follow_them, l.they_follow)).unwrap();
    click_on(&mut h, editor::id("live-follow"));
    assert_eq!(l(&h), (true, false));
    click_on(&mut h, editor::id("live-lead"));
    assert_eq!(l(&h), (false, true), "one way at a time");
    assert_eq!(h.app.chrome.menu.map(|(m, _)| m), Some(Menu::Live), "the menu stays, showing it");
    h.screenshot(menu_shots().join("live-menu.png"));
    click_on(&mut h, editor::id("live-off"));
    assert_eq!(l(&h), (false, false));
    let frame = h.app.settings.remote_frame;
    let row = h.find(n0te_desktop::i18n::tr("Rahmen des Tablets")).expect("the frame switch");
    h.click(row.center());
    assert_eq!(h.app.settings.remote_frame, !frame);
}

/// Einstellungen › Seiten & Ansicht › "Zoom beim Öffnen": a notebook opens with the page as wide
/// as the view, whole, or at a zoom; 100 % is as it always was.
#[test]
fn a_notebook_opens_at_the_zoom_the_settings_ask_for() {
    let opened_with = |scale: &str| {
        let root = temp_root(&format!("open-zoom-{scale}"));
        let id = demo::save_into(&Library::open(&root).unwrap());
        let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).expect("tiny-skia renderer");
        h.app.settings.page_scale = scale.into();
        h.message(Message::Open(id));
        h.events(&[]);
        h.events(&[]);
        let o = open(&h);
        let first = o.pages.pages.iter().find(|p| p.placed.side == 0).unwrap().placed.rect;
        (o.camera, first)
    };
    let (c, _) = opened_with("100");
    assert_eq!(c.zoom, 1.0, "as before");
    let (c, r) = opened_with("page");
    let v = c.view_rect();
    assert!(v.x0 <= r.x0 && v.x1 >= r.x1 && v.y0 <= r.y0 + 0.5 && v.y1 >= r.y1 - 0.5, "the whole page: {r:?} in {v:?}");
    let (c, r) = opened_with("width");
    assert!((c.viewport.width / c.zoom - (r.width() + 48.0)).abs() < 1.0, "as wide as the view");
    let (c, _) = opened_with("75");
    assert_eq!((c.zoom * 100.0).round(), 75.0);
    // The setting is there.
    let mut h = Harness::new(App::new(&temp_root("open-zoom-settings")), "tiny-skia", Size::new(1600.0, 900.0), 1.0).unwrap();
    h.message(Message::ShowSettings(true));
    h.message(Message::SettingsUi(n0te_desktop::settings_ui::Msg::Section(n0te_desktop::settings_ui::Section::View)));
    h.events(&[]);
    assert!(shows(&mut h, "Zoom beim Öffnen"));
    h.message(Message::SettingsUi(n0te_desktop::settings_ui::Msg::PageScale("page")));
    assert_eq!(h.app.settings.page_scale, "page");
    assert_eq!(n0te_desktop::settings::Settings::parse(&h.app.settings.text()).page_scale, "page", "kept");
}

/// Whether `label` shows, in whatever case the design writes it (headings whisper in the dot
/// designs, buttons shout in the mono ones).
fn shows(h: &mut Harness, label: &str) -> bool {
    [label.to_string(), n0te_desktop::theme::cased(label), label.to_uppercase(), label.to_lowercase()].iter().any(|l| h.find(l.as_str()).is_some())
}

/// "Wohin?": a dropped PDF asks where it goes. In the library the folder open there is
/// preselected; a second file joins the list; a subfolder is made right in the dialog; every
/// file becomes a notebook in it. Inside a notebook, appending to it after the page in view is
/// preselected; another notebook can be picked (at its end); Esc leaves it.
#[test]
fn a_dropped_pdf_asks_where_it_goes() {
    use n0te_desktop::importer::{Msg as I, To};
    use n0te_desktop::shelf::{Msg as S, Pick};
    let root = temp_root("wohin");
    let lib = Library::open(&root).unwrap();
    let uni = lib.create_notebook("Physik").unwrap();
    uni.set_folder("Uni").unwrap();
    lib.save_notebook(&uni).unwrap();
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).unwrap();
    let skript = root.join("Skript_2.pdf");
    let blatt = root.join("Blatt.pdf");
    std::fs::write(&skript, two_page_pdf(&h.app)).unwrap();
    std::fs::write(&blatt, two_page_pdf(&h.app)).unwrap();
    h.message(Message::Shelf(S::Pick(Pick::Folder("Uni".into()))));
    h.message(Message::FileDropped(skript.clone()));
    let inc = h.app.incoming.clone().expect("it asks");
    assert_eq!((inc.folder.as_str(), &inc.to, inc.files[0].title.as_str()), ("Uni", &To::New, "Skript 2"));
    h.frame();
    assert!(shows(&mut h, "Wohin mit „Skript 2“?"), "the dialog shows");
    // A second file dropped joins the list (one dialog for both).
    h.message(Message::FileDropped(blatt.clone()));
    assert_eq!(h.app.incoming.as_ref().unwrap().files.len(), 2);
    // A subfolder of "Uni", made right here.
    h.message(Message::Incoming(I::NewFolder(true)));
    h.message(Message::Incoming(I::NewFolderName("Mathe".into())));
    h.message(Message::Incoming(I::MakeFolder));
    assert_eq!(h.app.incoming.as_ref().unwrap().folder, "Uni/Mathe");
    h.message(Message::Incoming(I::Title(0, "Analysis".into())));
    h.frame();
    h.message(Message::Incoming(I::Confirm));
    assert!(h.app.incoming.is_none());
    let mut made: Vec<&str> = h.app.entries.iter().filter(|e| e.folder == "Uni/Mathe").map(|e| e.title.as_str()).collect();
    made.sort();
    assert_eq!(made, vec!["Analysis", "Blatt"]);
    assert!(matches!(h.app.screen, Screen::Library), "several: the library shows them");
    assert_eq!(h.app.shelf.pick, Pick::Folder("Uni/Mathe".into()));
    // Inside a notebook: appended after the page in view, preselected.
    let analysis = h.app.entries.iter().find(|e| e.title == "Analysis").unwrap().id.clone();
    h.message(Message::Open(analysis.clone()));
    h.events(&[]);
    let pdf_pages = |h: &Harness| open(h).pages.pages.iter().filter(|p| p.placed.spec.pdf.is_some()).count();
    assert_eq!(pdf_pages(&h), 2);
    h.message(Message::FileDropped(blatt.clone()));
    assert_eq!(h.app.incoming.as_ref().unwrap().to, To::Append(analysis.clone()));
    assert_eq!(h.app.incoming.as_ref().unwrap().folder, "Uni/Mathe", "a new notebook would go beside the open one");
    h.frame();
    h.message(Message::Incoming(I::Confirm));
    assert_eq!(pdf_pages(&h), 4);
    // Another notebook, found by the search: its pages at its end; the open one stays as it was.
    h.message(Message::FileDropped(skript.clone()));
    h.message(Message::Incoming(I::Query("phys".into())));
    h.frame();
    h.message(Message::Incoming(I::Append(uni.id())));
    h.message(Message::Incoming(I::Confirm));
    assert_eq!(pdf_pages(&h), 4);
    let physik = Library::open(&root).unwrap().load_notebook(&uni.id()).unwrap();
    assert_eq!(physik.sheet_count(), 2, "both PDF pages went to the end of “Physik”");
    // Esc leaves the dialog, nothing happens.
    h.message(Message::FileDropped(skript));
    assert!(h.app.incoming.is_some());
    let iced::Event::Keyboard(e) = h.key_event(iced::keyboard::Key::Named(Named::Escape), None)[0].clone() else { unreachable!() };
    h.message(Message::Key(e));
    assert!(h.app.incoming.is_none());
    assert_eq!(pdf_pages(&h), 4);
}

/// The library's search finds what the pages say — handwriting as read, typed text, a scanned
/// PDF page's OCR — below the titles, notebook › page; a click opens the notebook at the spot.
#[test]
fn the_library_search_finds_what_the_pages_say() {
    use n0te_core::ink::{Brush, InkPoint, Rect};
    use n0te_core::notebook::{Background, SheetSpec};
    use n0te_core::sheet::IndexLine;
    let root = temp_root("content");
    let lib = Library::open(&root).unwrap();
    let nb = lib.create_notebook("Analysis").unwrap();
    let (_, ink) = nb.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
    let (_, typed) = nb.add_sheet(None, 1, &SheetSpec::a4(Background::Text)).unwrap();
    let (_, scan) = nb.add_sheet(None, 2, &SheetSpec { pdf: Some(("b".repeat(64), 0)), ..SheetSpec::a4(Background::Blank) }).unwrap();
    lib.save_notebook(&nb).unwrap();
    let s = lib.load_sheet(&nb.id(), &ink).unwrap();
    let pts: Vec<InkPoint> = (0..10).map(|i| InkPoint { x: 60.0 + i as f32 * 6.0, y: 400.0, pressure: 0.5, t_ms: 0 }).collect();
    let st = s.add_stroke(Brush::default(), &pts).unwrap();
    s.set_index(&[IndexLine { key: "k".into(), text: "Der Grenzwert ist 2".into(), alts: vec![], strokes: vec![st], x0: 60.0, y0: 395.0, x1: 120.0, y1: 405.0 }], &[]).unwrap();
    lib.save_sheet(&nb.id(), &ink, &s).unwrap();
    let t = lib.load_sheet(&nb.id(), &typed).unwrap();
    t.set_page_text("Grenzwerte von Folgen").unwrap();
    lib.save_sheet(&nb.id(), &typed, &t).unwrap();
    let o = lib.load_sheet(&nb.id(), &scan).unwrap();
    o.set_pdf_ocr(&[("Satz über Grenzwerte".into(), Rect::new(72.0, 300.0, 400.0, 320.0))]).unwrap();
    lib.save_sheet(&nb.id(), &scan, &o).unwrap();
    let chem = lib.create_notebook("Chemie").unwrap();
    chem.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
    lib.save_notebook(&chem).unwrap();
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).unwrap();
    h.message(Message::Shelf(n0te_desktop::shelf::Msg::Query("grenzwert".into())));
    let found = &h.app.lib_search.found;
    assert_eq!(found.len(), 1, "only Analysis says it");
    assert_eq!(found[0].pages.iter().map(|p| p.sheet_id.clone()).collect::<Vec<_>>(), vec![ink.clone(), typed.clone(), scan.clone()]);
    assert!(!h.app.lib_search.busy);
    h.frame();
    assert!(shows(&mut h, "Im Inhalt · 3 Seiten"));
    assert!(shows(&mut h, "Der Grenzwert ist 2"));
    // A click on the hit opens the notebook at that spot.
    let at = h.bounds_of(n0te_desktop::libsearch::hit_id(&nb.id(), &ink)).expect("the hit shows").center();
    h.click(at);
    let o = open(&h);
    assert_eq!(o.id, nb.id());
    h.events(&[]);
    let o = open(&h);
    let page = o.pages.pages.iter().find(|p| p.placed.sheet_id == ink).unwrap().placed.rect;
    let v = o.camera.view_rect();
    assert!(v.contains(page.x0 + 90.0, page.y0 + 400.0), "the spot is in view: {v:?}");
    // Back in the library, another query; emptied, nothing is searched.
    h.message(Message::Back);
    h.message(Message::Shelf(n0te_desktop::shelf::Msg::Query("folgen".into())));
    assert_eq!(h.app.lib_search.found.first().map(|f| f.pages.len()), Some(1));
    h.message(Message::Shelf(n0te_desktop::shelf::Msg::ClearQuery));
    assert!(h.app.lib_search.found.is_empty());
}

/// What the background reader read (handwriting lines, a scanned page's OCR) goes into the
/// sheets without counting as an edit, and the open notebook isn't reloaded for it.
#[test]
fn what_the_background_reader_read_is_stored_quietly() {
    use n0te_core::ink::{Brush, InkPoint, Rect};
    use n0te_core::sheet::IndexLine;
    let mut h = opened("indexer");
    let o = open(&h);
    let id = o.id.clone();
    let sheet = o.pages.pages[0].placed.sheet_id.clone();
    let s = h.app.lib.load_sheet(&id, &sheet).unwrap();
    let pts: Vec<InkPoint> = (0..10).map(|i| InkPoint { x: 60.0 + i as f32 * 6.0, y: 300.0, pressure: 0.5, t_ms: 0 }).collect();
    let st = s.add_stroke(Brush::default(), &pts).unwrap();
    h.app.lib.save_sheet(&id, &sheet, &s).unwrap();
    let file = h.app.lib.sheet_file(&id, &sheet).unwrap();
    let before = std::fs::metadata(&file).unwrap().modified().unwrap();
    let line = IndexLine { key: "neu".into(), text: "Integral".into(), alts: vec![], strokes: vec![st], x0: 60.0, y0: 295.0, x1: 120.0, y1: 305.0 };
    h.message(Message::IndexRead(vec![n0te_desktop::indexer::Read { notebook: id.clone(), sheet: sheet.clone(), put: vec![line], drop: vec![], ocr: Some(vec![("Folie 1".into(), Rect::new(10.0, 10.0, 90.0, 30.0))]) }]));
    let s = h.app.lib.load_sheet(&id, &sheet).unwrap();
    assert!(s.index_lines().iter().any(|l| l.text == "Integral"));
    assert_eq!(s.pdf_ocr().map(|l| l.len()), Some(1));
    assert_eq!(std::fs::metadata(&file).unwrap().modified().unwrap(), before, "stored quietly: the page keeps its time");
}

/// A dropped `.n0te` notebook that is new here asks for its folder; one already here merges
/// without asking.
#[test]
fn a_new_notebook_file_asks_for_its_folder() {
    use n0te_desktop::importer::Msg as I;
    let root = temp_root("wohin-bundle");
    let other = temp_root("wohin-bundle-src");
    let src = Library::open(&other).unwrap();
    let nb = src.create_notebook("Mitgebracht").unwrap();
    nb.add_sheet(None, 0, &n0te_core::notebook::SheetSpec::a4(n0te_core::notebook::Background::Grid)).unwrap();
    src.save_notebook(&nb).unwrap();
    let file = root.join("Mitgebracht.n0te");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(&file, src.export_bundle(&nb.id()).unwrap()).unwrap();
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).unwrap();
    h.message(Message::FileDropped(file.clone()));
    assert!(h.app.incoming.is_some(), "new here: it asks");
    h.message(Message::Incoming(I::NewFolder(true)));
    h.message(Message::Incoming(I::NewFolderName("Archiv".into())));
    h.message(Message::Incoming(I::MakeFolder));
    h.message(Message::Incoming(I::Confirm));
    assert_eq!(h.app.entries.iter().find(|e| e.id == nb.id()).map(|e| e.folder.as_str()), Some("Archiv"));
    // Again: already here, merged at once (its folder stays).
    h.message(Message::Back);
    h.message(Message::FileDropped(file));
    assert!(h.app.incoming.is_none());
    assert_eq!(h.app.entries.iter().find(|e| e.id == nb.id()).map(|e| e.folder.as_str()), Some("Archiv"));
}

/// "In Seiten umwandeln …": the last item of a board's page menu opens the dialog; several
/// pages in a grid take the board's place, the view goes to the first; "Rückgängig" brings the
/// board back; one page around everything.
#[test]
fn a_board_becomes_pages_and_comes_back() {
    use n0te_core::ink::{Brush, InkPoint};
    use n0te_core::notebook::{Background, SheetSpec};
    use n0te_desktop::board_pages::Msg as B;
    let root = temp_root("board-pages");
    let lib = Library::open(&root).unwrap();
    let nb = lib.create_notebook("Ideen").unwrap();
    nb.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
    let (board_node, board) = nb.add_sheet(None, 1, &SheetSpec::board()).unwrap();
    lib.save_notebook(&nb).unwrap();
    let s = lib.load_sheet(&nb.id(), &board).unwrap();
    let line = |x: f32, y: f32| -> Vec<InkPoint> { (0..10).map(|i| InkPoint { x: x + i as f32 * 10.0, y, pressure: 0.5, t_ms: 0 }).collect() };
    s.add_stroke(Brush::default(), &line(0.0, 0.0)).unwrap();
    s.add_stroke(Brush::default(), &line(900.0, 0.0)).unwrap();
    s.add_stroke(Brush::default(), &line(0.0, 1500.0)).unwrap();
    lib.save_sheet(&nb.id(), &board, &s).unwrap();
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).unwrap();
    h.message(Message::Open(nb.id()));
    h.events(&[]);
    h.message(Message::Jump(board.clone()));
    h.message(Message::ShowPage(true));
    h.frame();
    assert!(shows(&mut h, "In Seiten umwandeln …"), "the board's page menu offers it");
    h.message(Message::BoardPages(B::Open(board_node.clone(), board.clone())));
    let d = h.app.board_pages.clone().expect("the dialog");
    let p = d.plan().unwrap();
    assert_eq!((p.pages(), p.rows.len(), p.columns()), (3, 2, 2));
    h.frame();
    assert!(shows(&mut h, "Ergibt 3 Seiten: 2 Reihen, bis zu 2 nebeneinander (Seitenblätter)."));
    h.message(Message::BoardPages(B::Paper(Background::Lines)));
    h.message(Message::BoardPages(B::Convert));
    assert!(h.app.board_pages.is_none());
    let o = open(&h);
    assert!(!o.pages.pages.iter().any(|p| p.placed.sheet_id == board), "the board is gone");
    let mains: Vec<_> = o.pages.pages.iter().filter(|p| p.placed.side == 0).collect();
    assert_eq!(mains.len(), 3);
    assert_eq!(o.pages.pages.iter().filter(|p| p.placed.side > 0).count(), 1, "one side page");
    assert_eq!(mains[1].placed.spec.background, Background::Lines);
    assert_eq!(o.pages.current_number(&o.camera), mains[1].placed.number, "the view went to the first new page");
    // One step back: the board returns, the pages go.
    h.message(Message::Outline(n0te_desktop::sidebar::Msg::Undo));
    let o = open(&h);
    assert!(o.pages.pages.iter().any(|p| p.placed.sheet_id == board));
    assert_eq!(o.pages.pages.len(), 2);
    // One page around everything (the board came back as a node of its own).
    let board_node = open(&h).pages.pages.iter().find(|p| p.placed.sheet_id == board).unwrap().placed.node.clone();
    h.message(Message::BoardPages(B::Open(board_node, board.clone())));
    h.message(Message::BoardPages(B::One(true)));
    assert!(h.app.board_pages.as_ref().unwrap().one);
    h.message(Message::BoardPages(B::Convert));
    let o = open(&h);
    assert_eq!(o.pages.pages.len(), 2);
    let specs: Vec<_> = o.pages.pages.iter().map(|p| (p.placed.sheet_id == board, p.placed.spec.width, p.placed.spec.height)).collect();
    let page = o.pages.pages.iter().find(|p| p.placed.sheet_id != board && p.placed.spec.width > 900.0).unwrap_or_else(|| panic!("one large page: {specs:?} {:?}", h.app.status));
    assert!(page.placed.spec.height > 1500.0, "{:?}", page.placed.spec);
}

#[test]
fn a_pdfs_table_of_contents_becomes_groups_and_its_links_jump() {
    use n0te_core::notebook::OutlineRow;
    let root = temp_root("pdftoc");
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).unwrap();
    let file = root.join("Skript.pdf");
    std::fs::write(&file, harness::chapters_pdf()).unwrap();
    h.message(Message::ImportPdf(file.clone()));
    h.message(Message::Open(h.app.entries[0].id.clone()));
    h.events(&[]);
    let groups: Vec<String> = open(&h).nb.outline(true).into_iter().filter_map(|r| if let OutlineRow::Group { title, .. } = r { Some(title) } else { None }).collect();
    assert_eq!(groups, vec!["Kapitel 1", "Kapitel 2"]);
    // A click on the link of the first page shows the page it links to; Alt+← goes back.
    let first = open(&h).pages.pages.iter().find(|p| p.placed.spec.pdf.as_ref().is_some_and(|p| p.1 == 0)).unwrap().placed.clone();
    let target = open(&h).pages.pages.iter().find(|p| p.placed.spec.pdf.as_ref().is_some_and(|p| p.1 == 2)).unwrap().placed.sheet_id.clone();
    assert_eq!(open(&h).pages.link_at(first.rect.x0 + 150.0, first.rect.y0 + 132.0), Some(n0te_desktop::pages::LinkHit::Sheet { sheet_id: target.clone() }));
    assert_eq!(open(&h).pages.link_at(first.rect.x0 + 150.0, first.rect.y0 + 300.0), None);
    // Beside (the default): the split opens with this notebook at page 3.
    h.message(Message::OpenLink(n0te_desktop::pages::LinkHit::Sheet { sheet_id: target.clone() }));
    let Screen::Notebook(s) = &h.app.screen else { panic!("a notebook") };
    assert_eq!(s.panes.len(), 2, "opened beside");
    assert_eq!(s.panes[1].start.as_deref().or(Some(target.as_str())), Some(target.as_str()));
    h.message(Message::Split(n0te_desktop::split::Msg::Close(s.panes[1].key)));
    // Here (switched off): this view jumps, Alt+← goes back.
    h.message(Message::LinksBeside(false));
    let before = open(&h).camera;
    h.message(Message::OpenLink(n0te_desktop::pages::LinkHit::Sheet { sheet_id: target }));
    assert!(open(&h).camera.y > before.y + 500.0, "jumped down to page 3: {:?}", open(&h).camera);
    h.message(Message::LinkBack);
    assert_eq!(open(&h).camera.y, before.y);
}

#[test]
fn a_notebook_exports_as_a_n0te_file_that_imports_again() {
    let mut h = opened("bundleexport");
    let root = h.app.root.clone();
    h.app.export_dir = root.join("out");
    let id = open(&h).id.clone();
    let pages = open(&h).nb.sheet_order().len();
    h.message(Message::ExportBundle(id.clone()));
    let folder = h.app.last_export.clone().expect("exported");
    let file = std::fs::read_dir(&folder).unwrap().filter_map(Result::ok).map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "n0te")).expect("a .n0te file");
    assert!(!h.app.exporting, "the export is done");
    // Imported into another library it is the same notebook with all its pages.
    let other = n0te_core::store::Library::open(&root.join("other")).unwrap();
    let back = other.import_bundle(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(other.load_notebook(&back).unwrap().sheet_order().len(), pages);
}

#[test]
fn the_page_menu_deletes_the_side_page_in_view_alone_and_undo_brings_it_back() {
    use n0te_desktop::{editor, sidebar, tablet};
    let mut h = opened("sidedelete");
    let side = open(&h).pages.pages.iter().find(|p| p.placed.side > 0).expect("the demo has right side pages").placed.clone();
    let count = open(&h).pages.pages.len();
    // Look at the side page (centred): the page menu is about it, not its row's main page.
    let i = open(&h).pages.pages.iter().position(|p| p.placed.node == side.node).unwrap();
    if let Screen::Notebook(s) = &mut h.app.screen {
        let c = s.pages.camera_for(i, &s.camera);
        s.camera = c;
    }
    h.events(&[]);
    h.message(Message::Chrome(editor::Msg::PageMenu(iced::Rectangle::default(), None)));
    assert!(h.app.page_panel);
    assert_eq!(h.app.page_in_view().map(|p| p.0), Some(side.node.clone()), "the side page in view");
    // Asked, then deleted: only the side page goes.
    h.message(Message::Outline(sidebar::Msg::Delete(side.node.clone())));
    h.message(Message::Outline(sidebar::Msg::Delete(side.node.clone())));
    let after = &open(&h).pages.pages;
    assert_eq!(after.len(), count - 1, "one sheet less");
    assert!(after.iter().all(|p| p.placed.sheet_id != side.sheet_id));
    assert!(after.iter().any(|p| p.placed.node == side.main_node), "its page stays");
    assert_eq!(h.app.status.as_deref(), Some("Seitenblatt gelöscht"));
    // Undo (Ctrl+Z, the bar's button) brings it back; redo takes it again.
    h.message(Message::Tablet(tablet::Msg::Undo));
    assert_eq!(open(&h).pages.pages.len(), count);
    assert!(open(&h).pages.pages.iter().any(|p| p.placed.sheet_id == side.sheet_id));
    h.message(Message::Tablet(tablet::Msg::Redo));
    assert_eq!(open(&h).pages.pages.len(), count - 1);
    h.message(Message::Tablet(tablet::Msg::Undo));
    // The hold menu on another sheet: the menu is about that one.
    let other = open(&h).pages.pages.iter().find(|p| p.placed.side == 0 && p.placed.main_node != side.main_node).unwrap().placed.node.clone();
    h.message(Message::Chrome(editor::Msg::PageMenu(iced::Rectangle::default(), Some(other.clone()))));
    assert_eq!(h.app.page_in_view().map(|p| p.0), Some(other));
}

#[test]
fn a_single_side_page_can_be_exported_on_its_own() {
    let mut h = opened("sideexport");
    let root = h.app.root.clone();
    h.app.export_dir = root.join("out");
    let side = open(&h).pages.pages.iter().find(|p| p.placed.side != 0).expect("the demo has side pages").placed.clone();
    use n0te_desktop::share_map::{Msg as Map, Preset};
    h.message(Message::ShareMap(Map::Open));
    h.message(Message::ShareMap(Map::Preset(Preset::None)));
    h.message(Message::ShareMap(Map::Tap(side.sheet_id.clone())));
    h.message(Message::ShareMap(Map::Share));
    let path = h.app.last_export.clone().expect("exported");
    assert!(std::fs::read(&path).unwrap().starts_with(b"%PDF"));
    // The exporter counts what it wrote: just the side page, without its page.
    let status = h.app.status.clone().unwrap_or_default();
    assert!(status.starts_with("1 Seite exportiert"), "{status}");
}

#[test]
fn a_page_in_a_folded_group_can_be_picked_for_export() {
    use n0te_core::notebook::OutlineRow;
    let mut h = opened("foldexport");
    h.app.export_dir = h.app.root.join("out");
    // Fold the demo's first group: its pages aren't laid out any more.
    let group = open(&h).nb.outline(true).into_iter().find_map(|r| if let OutlineRow::Group { node, .. } = r { Some(node) } else { None }).expect("the demo has groups");
    h.message(Message::Fold(group));
    h.events(&[]);
    let shown: std::collections::HashSet<String> = open(&h).pages.pages.iter().map(|p| p.placed.node.clone()).collect();
    let all = n0te_desktop::library::every_page(open(&h));
    let hidden = all.iter().find(|p| !shown.contains(&p.node)).expect("a page in the folded group").clone();
    // It is on the map and exported (the export dialog listed only the pages laid out).
    use n0te_desktop::share_map::{Msg as Map, Preset};
    h.message(Message::ShareMap(Map::Open));
    assert!(h.app.share_map.as_ref().unwrap().map.tile(&hidden.sheet_id).is_some(), "on the map");
    h.message(Message::ShareMap(Map::Preset(Preset::None)));
    h.message(Message::ShareMap(Map::Tap(hidden.sheet_id.clone())));
    h.message(Message::ShareMap(Map::Share));
    let status = h.app.status.clone().unwrap_or_default();
    assert!(status.starts_with("1 Seite exportiert"), "{status}");
}

/// A one-page PDF of 595 × 842 pt with a full-width blue band at page y 200..400.
fn banded_pdf(app: &App) -> Vec<u8> {
    use n0te_pdf::pdfium_render::prelude::*;
    let pdf = app.pdf.as_ref().expect("pdfium (third_party/pdfium) for the PDF tests");
    pdf.worker
        .call(10, |docs| {
            docs.engine().with_raw(|p| {
                let mut doc = p.create_new_pdf().unwrap();
                let mut page = doc.pages_mut().create_page_at_end(PdfPagePaperSize::from_points(PdfPoints::new(595.0), PdfPoints::new(842.0))).unwrap();
                // (bottom, left, top, right) in PDF space, y up.
                page.objects_mut().create_path_object_rect(PdfRect::new_from_values(842.0 - 400.0, 0.0, 842.0 - 200.0, 595.0), None, None, Some(PdfColor::new(30, 90, 200, 255))).unwrap();
                doc.save_to_bytes().unwrap()
            })
        })
        .unwrap()
}

#[test]
fn a_pdf_page_with_inserted_space_draws_its_pdf_split_there() {
    let root = temp_root("gap");
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).unwrap();
    let pdf = h.app.pdf.clone().expect("pdfium (third_party/pdfium) for the PDF tests");
    let stored = n0te_pdf::notebook::store_pdf(&h.app.lib, &pdf.worker, banded_pdf(&h.app)).unwrap();
    let nb = h.app.lib.create_notebook("Platz").unwrap();
    let sheets = n0te_pdf::notebook::add_pdf_sheets(&nb, &stored, None, 0).unwrap();
    // 150 pt inserted at y 300, through the blue band.
    nb.reshape(&sheets[0].node, 992.0, &[(300.0, 150.0)]).unwrap();
    h.app.lib.save_notebook(&nb).unwrap();
    // A red picture on the moved part of the band: drawn over the PDF.
    let png = root.join("red.png");
    harness::save_png(&png, &[215, 25, 33, 255].repeat(16 * 8), 16, 8);
    let blob = h.app.lib.put_blob(&std::fs::read(&png).unwrap()).unwrap();
    let sheet = h.app.lib.load_sheet(&nb.id(), &sheets[0].sheet_id).unwrap();
    sheet.add_image(&blob, 400.0, 480.0, 100.0, 50.0).unwrap();
    h.app.lib.save_sheet(&nb.id(), &sheets[0].sheet_id, &sheet).unwrap();
    h.message(Message::Open(nb.id()));
    h.events(&[]);
    // The outline floats over the pages' left part: away with it, the page is looked at there.
    h.message(Message::ToggleSidebar);
    h.frame();
    let o = open(&h);
    let rect = o.pages.pages[0].rect();
    assert_eq!((rect.width(), rect.height()), (595.0, 992.0), "the page is as long as the PDF plus the space");
    // Zoom 1 (sharp tiles at scale 2), the page's top-left corner 20 px into the view.
    let cam = n0te_desktop::pages::Camera { x: rect.x0 - 20.0, y: rect.y0 - 20.0, zoom: 1.0, ..o.camera };
    assert!(cam.viewport.height > 600.0, "{cam:?}");
    h.message(Message::Camera(cam));
    let blue = [30u8, 90, 200, 255];
    let px = |rgba: &[u8], x: f32, y: f32| -> [u8; 4] {
        let (sx, sy) = ((cam.origin.x + 20.0 + x) as usize, (cam.origin.y + 20.0 + y) as usize);
        let i = (sy * 1600 + sx) * 4;
        rgba[i..i + 4].try_into().unwrap()
    };
    // Tiles render on the PDF worker and show up on a later frame (a debug frame takes ~1.5 s).
    let mut frame = Vec::new();
    for _ in 0..40 {
        h.events(&[]);
        frame = h.frame_rgba().0;
        if px(&frame, 300.0, 250.0) == blue && px(&frame, 300.0, 500.0) == blue && px(&frame, 20.0, 545.0) == blue {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(px(&frame, 300.0, 250.0), blue, "the band above the line stays where it is");
    assert_eq!(px(&frame, 300.0, 296.0), blue);
    for y in [304.0, 350.0, 399.0, 446.0] {
        assert_ne!(px(&frame, 300.0, y), blue, "blank paper where the space went in (y {y}), no stretched PDF");
    }
    for y in [454.0, 500.0, 546.0] {
        assert_eq!(px(&frame, 300.0, y), blue, "the rest of the band 150 pt lower (y {y})");
        assert_eq!(px(&frame, 20.0, y), blue);
    }
    assert_ne!(px(&frame, 300.0, 556.0), blue, "and it ends 150 pt lower too");
    assert_ne!(px(&frame, 300.0, 180.0), blue);
    assert_eq!(px(&frame, 450.0, 505.0), [215, 25, 33, 255], "pictures stay over the split PDF");
}

#[test]
fn opening_another_notebook_directly_gets_its_own_camera() {
    let root = temp_root("switch");
    let lib = Library::open(&root).unwrap();
    let a = demo::save_into(&lib);
    let other = lib.create_notebook("B").unwrap();
    other.add_sheet(None, 0, &n0te_core::notebook::SheetSpec::a4(n0te_core::notebook::Background::Grid)).unwrap();
    lib.save_notebook(&other).unwrap();
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).unwrap();
    h.message(Message::Open(a));
    h.events(&[]);
    h.message(Message::Zoom(2.0));
    // Straight to B without passing the library (e.g. a dropped .n0te file).
    h.message(Message::Open(other.id()));
    h.events(&[]);
    assert!(open(&h).camera.viewport.width > 0.0, "B got a camera for the view");
}

/// A library with one empty grid page, opened.
fn blank_notebook(tag: &str) -> (Harness, std::path::PathBuf, String) {
    let root = temp_root(tag);
    let lib = Library::open(&root).unwrap();
    let nb = lib.create_notebook("Texte").unwrap();
    nb.add_sheet(None, 0, &n0te_core::notebook::SheetSpec::a4(n0te_core::notebook::Background::Lines)).unwrap();
    lib.save_notebook(&nb).unwrap();
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).unwrap();
    h.message(Message::Open(nb.id()));
    h.events(&[]);
    h.events(&[]);
    (h, root, nb.id())
}

fn stored_texts(root: &std::path::Path, nb: &str) -> Vec<n0te_core::sheet::TextBox> {
    let lib = Library::open(root).unwrap();
    let n = lib.load_notebook(nb).unwrap();
    let sheet = n.sheet_order()[0].clone();
    lib.load_sheet(nb, &sheet).unwrap().text_boxes()
}

#[test]
fn double_click_creates_a_text_box_typing_saves_it() {
    let (mut h, root, nb) = blank_notebook("text");
    let cam = open(&h).camera;
    let page = open(&h).pages.pages[0].placed.rect;
    // Where the page view sits in the window (whatever bars are above or below it).
    let origin = (cam.origin.x, cam.origin.y);
    let at = Point::new(origin.0 + (page.x0 + 60.0 - cam.x) * cam.zoom, origin.1 + (page.y0 + 100.0 - cam.y) * cam.zoom);
    h.click(at);
    h.click(at);
    assert!(h.app.editing.is_some(), "double click opened a text box for editing");
    h.type_text("# Satz 4.2 **wichtig**");
    h.message(Message::DoneText);
    let texts = stored_texts(&root, &nb);
    assert_eq!(texts.len(), 1);
    assert_eq!(texts[0].text, "# Satz 4.2 **wichtig**");
    assert!((texts[0].x - 60.0).abs() < 1.0 && (texts[0].y - 100.0).abs() < 1.0, "{:?}", texts[0]);
    // Edit again: move, widen, bigger, then delete.
    let (sheet, id) = (open(&h).pages.pages[0].placed.sheet_id.clone(), texts[0].id.clone());
    h.message(Message::EditText(sheet, id));
    h.message(Message::MoveText(iced::Vector::new(20.0 * cam.zoom, 10.0 * cam.zoom)));
    h.message(Message::ResizeText(iced::Vector::new(30.0 * cam.zoom, 0.0)));
    h.message(Message::PlaceText);
    h.message(Message::TextSize(2.0));
    let t = &stored_texts(&root, &nb)[0];
    assert!((t.x - 80.0).abs() < 1.0 && (t.y - 110.0).abs() < 1.0 && (t.w - texts[0].w - 30.0).abs() < 1.0 && t.size == 16.0, "{t:?}");
    h.message(Message::DeleteText);
    assert!(stored_texts(&root, &nb).is_empty());
}

#[test]
fn an_empty_box_disappears_and_ctrl_t_makes_one() {
    let (mut h, root, nb) = blank_notebook("ctrlt");
    let ev = match h.key_event(iced::keyboard::Key::Character("t".into()), None)[0].clone() {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modified_key, physical_key, location, text, repeat, .. }) => {
            iced::keyboard::Event::KeyPressed { key, modified_key, physical_key, location, modifiers: iced::keyboard::Modifiers::CTRL, text, repeat }
        }
        _ => unreachable!(),
    };
    h.message(Message::Key(ev));
    assert!(h.app.editing.is_some());
    assert_eq!(stored_texts(&root, &nb).len(), 1);
    h.message(Message::DoneText);
    assert!(stored_texts(&root, &nb).is_empty(), "nothing typed: the box is gone");
}

fn stored_body(root: &std::path::Path, nb: &str, sheet: &str) -> String {
    Library::open(root).unwrap().load_sheet(nb, sheet).unwrap().page_text()
}

#[test]
fn text_page_with_markdown_shortcuts_saves_its_body() {
    let (mut h, root, nb) = blank_notebook("textpage");
    h.message(Message::NewTextPage);
    let sheet = open(&h).text_page.as_ref().expect("text page open").sheet_id.clone();
    assert!(!open(&h).text_page.as_ref().unwrap().docked);
    h.type_text("# Mitschrift");
    h.press(Named::Enter);
    h.type_text("Der Mittelwertsatz.");
    h.message(Message::CloseTextPage);
    assert_eq!(stored_body(&root, &nb, &sheet), "# Mitschrift\n\nDer Mittelwertsatz.");
    // It sits after the first page and shows in the outline as a text page.
    let o = open(&h);
    let p = o.pages.pages.iter().find(|p| p.placed.sheet_id == sheet).unwrap();
    assert_eq!((p.placed.number, p.placed.spec.background), (2, n0te_core::notebook::Background::Text));
    // Opening it again from the canvas shows the stored body as blocks.
    h.message(Message::OpenTextPage(sheet.clone(), false));
    assert_eq!(open(&h).text_page.as_ref().unwrap().doc.blocks.len(), 2);
}

#[test]
fn notes_column_creates_a_side_text_page_and_follows_the_page() {
    let (mut h, root, nb) = blank_notebook("notes");
    h.message(Message::ToggleNotes);
    let t = open(&h).text_page.as_ref().expect("notes open");
    assert!(t.docked);
    let sheet = t.sheet_id.clone();
    let o = open(&h);
    let side = o.pages.pages.iter().find(|p| p.placed.sheet_id == sheet).expect("notes sheet laid out");
    assert_eq!((side.placed.side, side.placed.label()), (1, "1 R1".to_string()));
    h.type_text("Frage: gilt das für komplexe Zahlen?");
    h.message(Message::ToggleNotes);
    assert!(open(&h).text_page.is_none());
    assert_eq!(stored_body(&root, &nb, &sheet), "Frage: gilt das für komplexe Zahlen?");
}

#[test]
fn closing_the_window_stores_what_was_just_typed() {
    let (mut h, root, nb) = blank_notebook("close");
    let sheet = open(&h).pages.pages[0].placed.sheet_id.clone();
    // Notes typed a moment ago (stored after a pause otherwise).
    h.message(Message::ToggleNotes);
    let notes = open(&h).text_page.as_ref().expect("notes open").sheet_id.clone();
    h.type_text("Notiz für später");
    // A text box typed into, its text not stored yet.
    h.message(Message::NewText(sheet, 60.0, 100.0));
    h.type_text("Gerade getippt");
    assert_eq!(stored_texts(&root, &nb)[0].text, "", "not stored yet");
    h.message(Message::CloseRequested(iced::window::Id::unique()));
    assert_eq!(stored_texts(&root, &nb)[0].text, "Gerade getippt");
    assert_eq!(stored_body(&root, &nb, &notes), "Notiz für später");
}

#[test]
fn deleting_a_page_closes_the_notes_docked_beside_it_and_undo_brings_them_back() {
    use n0te_desktop::sidebar::Msg;
    let (mut h, root, nb) = blank_notebook("delnotes");
    h.message(Message::Outline(Msg::AddPage));
    h.message(Message::Jump(open(&h).pages.pages[0].placed.sheet_id.clone()));
    h.message(Message::ToggleNotes);
    let notes = open(&h).text_page.as_ref().expect("notes open").sheet_id.clone();
    h.type_text("Zur ersten Seite");
    let first = open(&h).pages.pages.iter().find(|p| p.placed.side == 0).unwrap().placed.node.clone();
    h.message(Message::Outline(Msg::Delete(first.clone())));
    h.message(Message::Outline(Msg::Delete(first)));
    assert!(open(&h).text_page.is_none(), "the notes of the deleted page close");
    assert!(open(&h).pages.page_of_sheet(&notes).is_none());
    h.message(Message::Outline(Msg::Undo));
    assert!(open(&h).pages.page_of_sheet(&notes).is_some(), "back with its page");
    assert_eq!(stored_body(&root, &nb, &notes), "Zur ersten Seite", "what was typed was kept");
}

#[cfg(unix)]
#[test]
fn a_notebook_that_cannot_be_stored_says_so() {
    use std::os::unix::fs::PermissionsExt;
    use n0te_desktop::sidebar::Msg;
    let (mut h, root, nb) = blank_notebook("readonly");
    let dir = root.join("notebooks").join(&nb);
    let mode = std::fs::metadata(&dir).unwrap().permissions().mode();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    // Someone who may write anyway (root) can't run this.
    let writable = std::fs::write(dir.join("probe"), b"x").is_ok();
    if !writable {
        h.message(Message::Outline(Msg::AddPage));
    }
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).unwrap();
    if writable {
        return;
    }
    let status = h.app.status.clone().unwrap_or_default();
    assert!(status.starts_with("Speichern fehlgeschlagen"), "told: {status:?}");
}

#[test]
fn a_text_page_opens_with_the_cursor_at_its_very_end_also_after_umlauts() {
    let (mut h, _root, _nb) = blank_notebook("cursorend");
    h.message(Message::NewTextPage);
    h.type_text("Größe");
    h.message(Message::CloseTextPage);
    let sheet = open(&h).pages.pages.iter().find(|p| p.placed.spec.background == n0te_core::notebook::Background::Text).unwrap().placed.sheet_id.clone();
    h.message(Message::OpenTextPage(sheet, false));
    let t = open(&h).text_page.as_ref().unwrap();
    let c = t.doc.blocks.last().unwrap().content.cursor();
    assert_eq!((c.position.line, c.position.column), (0, "Größe".len()), "at the end");
    // Typing goes on at the end.
    h.type_text("n");
    assert_eq!(open(&h).text_page.as_ref().unwrap().doc.to_markdown(), "Größen");
}

#[test]
fn ctrl_z_brings_back_the_page_just_deleted_and_the_page_edits_before() {
    use n0te_desktop::sidebar::Msg;
    let (mut h, _root, _nb) = blank_notebook("ctrlz");
    h.message(Message::Outline(Msg::AddPage));
    assert_eq!(open(&h).pages.total_pages, 2);
    let last = open(&h).pages.pages.iter().rfind(|p| p.placed.side == 0).unwrap().placed.node.clone();
    h.message(Message::Outline(Msg::Delete(last.clone())));
    h.message(Message::Outline(Msg::Delete(last)));
    assert_eq!(open(&h).pages.total_pages, 1);
    h.message(ctrl_key(&h, "z"));
    assert_eq!(open(&h).pages.total_pages, 2, "back");
    // Every page edit is a step: the next Ctrl+Z takes back the page added, Ctrl+Y adds it again.
    h.message(ctrl_key(&h, "z"));
    assert_eq!(open(&h).pages.total_pages, 1);
    h.message(ctrl_key(&h, "y"));
    assert_eq!(open(&h).pages.total_pages, 2);
}

#[test]
fn the_import_panel_lists_the_pdfs_there_now() {
    let root = temp_root("importpanel");
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).unwrap();
    h.message(Message::ShowImports(true));
    let names = |v: &[(std::path::PathBuf, std::time::SystemTime)]| v.iter().map(|p| p.0.clone()).collect::<Vec<_>>();
    assert_eq!(names(&h.app.pdfs), names(&n0te_desktop::pdf::recent_pdfs()), "the PDFs beside the bundles are read when it opens");
}

#[test]
fn panels_of_one_notebook_close_when_another_takes_its_place() {
    let (mut h, root, _nb) = blank_notebook("panels");
    let lib = Library::open(&root).unwrap();
    let other = lib.create_notebook("Andere").unwrap();
    other.add_sheet(None, 0, &n0te_core::notebook::SheetSpec::a4(n0te_core::notebook::Background::Grid)).unwrap();
    lib.save_notebook(&other).unwrap();
    // The history and share panels list this notebook's checkpoints and invites.
    h.app.history = Some(vec![(1_700_000_000, "Stand".into())]);
    h.app.share = Some(Vec::new());
    h.app.export = Some(std::collections::HashSet::from([open(&h).pages.pages[0].placed.node.clone()]));
    // The tablet opens another one live here: restoring or revoking must not act on it.
    h.message(Message::Live(n0te_desktop::live::LiveEvent::Open { device: "tab".into(), notebook: other.id() }));
    assert_eq!(open(&h).id, other.id());
    assert!(h.app.history.is_none() && h.app.share.is_none() && h.app.export.is_none(), "the old notebook's panels closed");
}

#[test]
fn creating_a_notebook_takes_its_title_paper_and_size() {
    use n0te_core::notebook::Background;
    let root = temp_root("create");
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).unwrap();
    h.message(Message::StartCreate);
    h.message(Message::NewTitle("  Lineare Algebra ".into()));
    h.message(Message::NewPaper(Background::Dots));
    h.message(Message::NewSize(842.0, 595.0));
    h.message(Message::Create);
    assert_eq!(h.app.entries.len(), 1);
    assert_eq!(h.app.entries[0].title, "Lineare Algebra", "trimmed");
    let p = &open(&h).pages.pages[0].placed.spec;
    assert_eq!((p.background, p.width, p.height), (Background::Dots, 842.0, 595.0));
    assert!(h.app.creating.is_none());
    // Without a title it still gets a name; Esc leaves the dialog without making one.
    h.message(Message::Back);
    h.message(Message::StartCreate);
    h.message(Message::Create);
    assert!(h.app.entries.iter().any(|e| e.title == "Neues Notizbuch"));
    h.message(Message::Back);
    h.message(Message::StartCreate);
    h.message(key(&h, Named::Escape));
    assert!(h.app.creating.is_none());
    assert_eq!(h.app.entries.len(), 2);
}

/// 1.0 (board r4/Neu4): a new notebook lies on a desk first, its title written on its label;
/// the tabs under the desk change cover, paper, format, folder and extras with pictures; a click
/// on it opens it, where the squares' size and the format are dragged on the first page.
#[test]
fn a_new_notebook_is_made_on_the_desk_and_opened_to_drag_its_paper() {
    use n0te_core::notebook::Background;
    use n0te_desktop::new_notebook::{self as nn, Tab};
    use n0te_desktop::shelf::{Msg, Pick};
    let (mut h, root, _ids) = organised("new-desk");
    h.message(Message::Shelf(Msg::Pick(Pick::Folder("Uni/WS26".into()))));
    h.message(Message::StartCreate);
    h.frame();
    assert!(!h.app.shelf.new_open, "on the desk first");
    assert_eq!(h.find(iced_test::selector::is_focused()), h.bounds_of(n0te_desktop::library::create_id()), "the label's title takes the keys at once");
    assert!(h.bounds_of(nn::book_id()).is_some() && h.bounds_of(nn::tab_id(Tab::Paper)).is_some());
    h.type_text("Analysis I");
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("new-desk.png"));
    }
    // Papier: the strip of real papers; the exact rulings only when "Genau" is asked for (the
    // usual 6 mm squares are none of the pictures, and still nothing stands twice).
    let exact = nn::paper_id("exact-Cornell");
    assert!(n0te_core::paper::preset_of(h.app.new_paper, h.app.new_spacing).is_none() && h.bounds_of(exact.clone()).is_none());
    click_on(&mut h, nn::paper_id("exact"));
    assert!(h.bounds_of(exact.clone()).is_some());
    click_on(&mut h, nn::paper_id("exact"));
    assert!(h.bounds_of(exact).is_none());
    click_on(&mut h, nn::paper_id("grid4"));
    assert_eq!(h.app.new_paper, Background::Grid);
    assert!((n0te_core::format::pt_to_mm(h.app.new_spacing) - 4.0).abs() < 0.01);
    // Cover: a colour, then a kind on it.
    click_on(&mut h, nn::tab_id(Tab::Cover));
    click_on(&mut h, nn::colour_id("green"));
    assert_eq!(h.app.shelf.new_cover, "green");
    click_on(&mut h, nn::kind_id("stripes"));
    assert_eq!(h.app.shelf.new_cover, "stripes:green");
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("new-desk-cover.png"));
    }
    // Format: the shapes; "Genau" for a size of its own.
    click_on(&mut h, nn::tab_id(Tab::Format));
    click_on(&mut h, nn::format_id("a5"));
    assert_eq!((h.app.settings.new_w, h.app.settings.new_h), (420.0, 595.0));
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("new-desk-format.png"));
    }
    click_on(&mut h, nn::format_id("exact"));
    assert!(h.app.size_text.is_some() && h.find("Jede Seite zwischen 25 mm und 5 m").is_none());
    // Ordner: the folder open is chosen, a column for every level; "Neuer Ordner" makes one in
    // the column it stands in, its name takes the keys at once.
    click_on(&mut h, nn::tab_id(Tab::Folder));
    assert_eq!(h.app.shelf.new_in, "Uni/WS26");
    assert_eq!(nn::folder_levels("Uni/WS26"), ["", "Uni", "Uni/WS26"]);
    let x = |h: &mut Harness, id| h.bounds_of(id).expect("in a column").x;
    let (top, uni, ws26) = (x(&mut h, nn::folder_id("Uni")), x(&mut h, nn::folder_id("Uni/WS26")), x(&mut h, nn::folder_new_id("Uni/WS26")));
    assert!(top < uni && uni < ws26, "one column per level: {top} {uni} {ws26}");
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("new-desk-folder.png"));
    }
    click_on(&mut h, nn::folder_new_id("Uni/WS26"));
    h.type_text("Übungen");
    h.press(Named::Enter);
    assert_eq!(h.app.shelf.new_in, "Uni/WS26/Übungen");
    // One made in a column further left lies there, not in the folder chosen before.
    h.message(Message::Shelf(Msg::NewInAdd("Uni".into())));
    h.type_text("Labor");
    h.press(Named::Enter);
    assert_eq!(h.app.shelf.new_in, "Uni/Labor");
    // The search finds folders of any level; Enter takes the first, and the columns are back.
    click_on(&mut h, n0te_desktop::library::folder_search_id("new"));
    h.type_text("übung");
    assert!(h.bounds_of(nn::folder_id("Uni/WS26/Übungen")).is_some() && h.bounds_of(nn::folder_id("Uni")).is_none());
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("new-desk-folder-search.png"));
    }
    h.press(Named::Enter);
    assert_eq!(h.app.shelf.new_in, "Uni/WS26/Übungen");
    assert!(h.app.shelf.new_in_query.is_empty() && h.bounds_of(nn::folder_id("Uni")).is_some());
    // Extras: pinned at once, a tag.
    click_on(&mut h, nn::tab_id(Tab::Extras));
    h.message(Message::Shelf(Msg::NewPin(true)));
    h.message(Message::Shelf(Msg::NewTagFlip("Mathe".into())));
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("new-desk-extras.png"));
    }
    // B: a click on the notebook opens it.
    click_on(&mut h, nn::book_id());
    assert!(h.app.shelf.new_open);
    let page = h.bounds_of(nn::page_id()).expect("the first page");
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("new-open.png"));
    }
    // The squares: their handle dragged further, they grow (continuously).
    let before = h.app.new_spacing;
    let end = nn::handle_end(page.width, page.height, Background::Grid, before);
    h.press_at(Point::new(page.x + end.x, page.y + end.y));
    h.move_to(Point::new(page.x + end.x + 30.0, page.y + end.y));
    h.move_to(Point::new(page.x + end.x + 61.0, page.y + end.y));
    h.release();
    let mm = n0te_core::format::pt_to_mm(h.app.new_spacing);
    assert!(mm > 4.9 && mm < 5.1, "about 5 mm now: {mm}");
    // The format's corner dragged near A4: it takes A4.
    let (corner, k) = nn::format_corner(page.width, page.height, Background::Grid, (420.0, 595.0));
    h.press_at(Point::new(page.x + corner.x, page.y + corner.y));
    h.move_to(Point::new(page.x + corner.x - 20.0, page.y + corner.y - 20.0));
    h.move_to(Point::new(page.x + corner.x - (600.0 - 420.0) * k, page.y + corner.y - (835.0 - 595.0) * k));
    h.release();
    assert_eq!((h.app.settings.new_w, h.app.settings.new_h), (595.0, 842.0), "snapped to A4");
    // Anlegen: everything chosen goes into the notebook.
    click_on(&mut h, nn::create_id());
    let made = h.app.entries.iter().find(|e| e.title == "Analysis I").expect("made").id.clone();
    let nb = Library::open(&root).unwrap().load_notebook(&made).unwrap();
    assert_eq!((nb.folder(), nb.cover(), nb.pinned(), nb.tags()), ("Uni/WS26/Übungen".to_string(), "stripes:green".to_string(), true, vec!["Mathe".to_string()]));
    let p = &open(&h).pages.pages[0].placed.spec;
    assert_eq!((p.background, p.width, p.height), (Background::Grid, 595.0, 842.0));
    assert!((n0te_core::format::pt_to_mm(p.spacing) - 5.0).abs() < 0.1);
}

#[test]
fn ctrl_plus_minus_and_zero_zoom_around_the_middle_and_stay_in_bounds() {
    let (mut h, _root, _nb) = blank_notebook("zoomkeys");
    let mid = |h: &Harness| {
        let c = open(h).camera;
        (c.x + c.viewport.width / c.zoom / 2.0, c.y + c.viewport.height / c.zoom / 2.0)
    };
    h.message(ctrl_key(&h, "0"));
    assert!((open(&h).camera.zoom - 1.0).abs() < 1e-4);
    let before = mid(&h);
    h.message(ctrl_key(&h, "+"));
    assert!((open(&h).camera.zoom - 1.25).abs() < 1e-3);
    let after = mid(&h);
    assert!((before.0 - after.0).abs() < 1.0 && (before.1 - after.1).abs() < 1.0, "the middle stays: {before:?} → {after:?}");
    for _ in 0..40 {
        h.message(ctrl_key(&h, "+"));
    }
    assert_eq!(open(&h).camera.zoom, n0te_desktop::pages::MAX_ZOOM);
    for _ in 0..60 {
        h.message(ctrl_key(&h, "-"));
    }
    assert_eq!(open(&h).camera.zoom, n0te_desktop::pages::MIN_ZOOM);
}

#[test]
fn the_outline_hides_and_ctrl_f_brings_it_back_with_the_search() {
    let (mut h, _root, _nb) = blank_notebook("outlinekeys");
    assert!(open(&h).sidebar);
    h.message(ctrl_key(&h, "b"));
    assert!(!open(&h).sidebar && !h.app.sidebar, "hidden, and remembered for the next notebook");
    h.message(ctrl_key(&h, "f"));
    assert!(open(&h).sidebar, "the search needs the outline");
    h.message(Message::SearchQuery("Satz".into()));
    assert!(open(&h).search.active());
    h.message(key(&h, Named::Escape));
    assert!(!open(&h).search.active(), "Esc empties the search first");
    assert!(matches!(h.app.screen, Screen::Notebook(_)), "and stays in the notebook");
}

#[test]
fn the_library_list_follows_changes_from_elsewhere_and_its_own() {
    let root = temp_root("listcache");
    let lib = Library::open(&root).unwrap();
    let a = lib.create_notebook("Alpha").unwrap();
    lib.save_notebook(&a).unwrap();
    let b = lib.create_notebook("Beta").unwrap();
    lib.save_notebook(&b).unwrap();
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).unwrap();
    let titles = |h: &Harness| h.app.entries.iter().map(|e| e.title.clone()).collect::<Vec<_>>();
    assert_eq!(titles(&h), ["Alpha", "Beta"]);
    // Another process (the sync service) renames one and adds a page to it.
    let other = Library::open(&root).unwrap();
    let nb = other.load_notebook(&a.id()).unwrap();
    nb.set_title("Analysis").unwrap();
    nb.add_sheet(None, 0, &n0te_core::notebook::SheetSpec::a4(n0te_core::notebook::Background::Grid)).unwrap();
    other.save_notebook(&nb).unwrap();
    h.message(Message::Live(n0te_desktop::live::LiveEvent::Changed { notebook: a.id(), index: true, sheets: Vec::new() }));
    assert_eq!(titles(&h), ["Analysis", "Beta"]);
    assert_eq!(h.app.entries[0].sheets, 1);
    // Pinned here (organising puts the folder's time back): the list shows it too.
    h.message(Message::Shelf(n0te_desktop::shelf::Msg::Act(n0te_desktop::shelf::Target::Notebooks(vec![b.id()]), n0te_desktop::shelf::Action::Pin)));
    assert!(h.app.entries.iter().any(|e| e.id == b.id() && e.pinned));
    // Gone from the library: gone from the list.
    std::fs::remove_dir_all(root.join("notebooks").join(a.id())).unwrap();
    h.message(Message::Refresh);
    assert_eq!(titles(&h), ["Beta"]);
}

#[test]
fn an_empty_notebook_says_so_and_offers_a_page() {
    let root = temp_root("emptynb");
    let lib = Library::open(&root).unwrap();
    let nb = lib.create_notebook("Leer").unwrap();
    lib.save_notebook(&nb).unwrap();
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).unwrap();
    h.message(Message::Open(nb.id()));
    h.events(&[]);
    // Headings are cased by the design ("noch keine seite" in the dot designs).
    let shows = |h: &mut Harness| ["Noch keine Seite".to_string(), "Noch keine Seite".to_lowercase(), "Noch keine Seite".to_uppercase()].iter().any(|t| h.find(t.as_str()).is_some());
    assert!(shows(&mut h), "the empty state shows");
    let add = n0te_desktop::theme::cased(n0te_desktop::i18n::tr("+ Seite"));
    // The first "+ Seite" is the outline's footer; the empty state's is the last: either adds one.
    let at = h.find(add.as_str()).expect("+ Seite");
    h.click(at.center());
    assert_eq!(open(&h).pages.total_pages, 1, "a first page");
    assert!(!shows(&mut h));
}

#[test]
fn a_long_outline_makes_only_the_rows_in_view_and_still_reaches_every_page() {
    use n0te_core::notebook::{Background, SheetSpec};
    use n0te_desktop::sidebar;
    let root = temp_root("longoutline");
    let lib = Library::open(&root).unwrap();
    let nb = lib.create_notebook("Lang").unwrap();
    for i in 0..300 {
        nb.add_sheet(None, i, &SheetSpec::a4(if i % 50 == 7 { Background::Text } else { Background::Grid })).unwrap();
    }
    lib.save_notebook(&nb).unwrap();
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).unwrap();
    h.message(Message::Open(nb.id()));
    h.events(&[]);
    h.events(&[]);
    let pages = sheet_nodes(&h);
    for pictures in [false, true] {
        h.message(Message::Outline(sidebar::Msg::Pictures(pictures)));
        h.message(Message::Jump(pages[0].1.clone()));
        h.message(Message::ToggleSidebar);
        h.message(Message::ToggleSidebar);
        h.events(&[]);
        assert!(h.bounds_of(sidebar::page_id(&pages[0].0)).is_some(), "the first rows are made");
        assert!(h.bounds_of(sidebar::page_id(&pages[250].0)).is_none(), "far down: not made");
        // A page far down: showing the outline again scrolls there, and its row is made and shows.
        h.message(Message::Jump(pages[250].1.clone()));
        h.message(Message::ToggleSidebar);
        h.message(Message::ToggleSidebar);
        h.events(&[]);
        h.events(&[]);
        let row = h.bounds_of(sidebar::page_id(&pages[250].0)).unwrap_or_else(|| panic!("row 251 made (pictures: {pictures})"));
        // Bounds are where the row lies in the list; the list is scrolled by its offset.
        let (offset, _) = open(&h).outline.scroll.expect("scrolled");
        let y = row.y - offset;
        assert!(y > 60.0 && y + row.height < 880.0, "and in view: {row:?} at {y} (pictures: {pictures})");
        // A click on it shows its page.
        h.message(Message::Jump(pages[0].1.clone()));
        h.click(iced::Point::new(row.center_x(), y + row.height / 2.0));
        assert_eq!(open(&h).pages.current_number(&open(&h).camera), 251);
    }
}

#[test]
fn palette_finds_and_runs_commands_and_pages() {
    let (mut h, _root, _nb) = blank_notebook("palette");
    h.message(Message::OpenPalette);
    assert!(h.app.palette.is_some());
    h.type_text("textseite");
    h.message(Message::PaletteRun(None));
    assert!(h.app.palette.is_none());
    assert!(open(&h).text_page.is_some(), "\"Neue Textseite\" ran");
    h.message(Message::CloseTextPage);
    // Pages by number: go to page 2 (the new text page).
    h.message(Message::OpenPalette);
    h.type_text("seite 2");
    h.message(Message::PaletteRun(None));
    let o = open(&h);
    assert_eq!(o.pages.current_number(&o.camera), 2);
}

#[test]
fn laser_pointers_of_others_show_and_fade_and_l_makes_the_mouse_one() {
    use n0te_desktop::live::LiveEvent;
    let (mut h, _root, nb) = blank_notebook("laser");
    let sheet = open(&h).pages.pages[0].placed.sheet_id.clone();
    // A guest points (passed on by the owner): played back in a guest's colour.
    let samples: Vec<[f32; 3]> = (0..10).map(|i| [100.0 + i as f32 * 5.0, 200.0, 5000.0 + i as f32 * 16.0]).collect();
    h.message(Message::Live(LiveEvent::Laser { notebook: nb.clone(), sheet: sheet.clone(), who: "mia".into(), samples, down: true, guest: true }));
    {
        let o = open(&h);
        let lasers = o.pages.lasers.borrow();
        assert_ne!(lasers["mia"].colour, n0te_core::laser::OWN);
        assert_eq!(lasers["mia"].replay.samples.len(), 10);
    }
    // It lifts, fades, and the frames forget it.
    h.message(Message::Live(LiveEvent::Laser { notebook: nb.clone(), sheet: sheet.clone(), who: "mia".into(), samples: vec![], down: false, guest: true }));
    std::thread::sleep(std::time::Duration::from_millis(700));
    h.message(Message::Glide(std::time::Instant::now()));
    assert!(open(&h).pages.lasers.borrow().is_empty());

    // L held: the mouse points; let go, the pointer lifts and goes out.
    let [press, release] = h.key_event(iced::keyboard::Key::Character("l".into()), Some("l"));
    let (iced::Event::Keyboard(press), iced::Event::Keyboard(release)) = (press, release) else { unreachable!() };
    h.message(Message::Key(press));
    assert!(open(&h).pages.own_laser.borrow().mouse);
    let v = open(&h).camera.viewport;
    let c = open(&h).camera.origin;
    let at = Point::new(c.x + v.width * 0.5, c.y + v.height * 0.3);
    h.move_to(at);
    h.move_to(Point::new(at.x + 30.0, at.y + 10.0));
    assert!(open(&h).pages.own_laser.borrow().samples.len() >= 2, "{:?}", open(&h).pages.own_laser.borrow());
    h.message(Message::Key(release));
    {
        let o = open(&h);
        let own = o.pages.own_laser.borrow();
        assert!(!own.mouse && own.lifted.is_some() && own.lift_out);
    }
    h.message(Message::Glide(std::time::Instant::now()));
    let o = open(&h);
    let own = o.pages.own_laser.borrow();
    assert!(own.out.is_empty() && !own.lift_out, "sent");
}

#[test]
fn others_lasers_show_in_their_look_and_the_own_look_is_set_in_the_settings() {
    use n0te_core::laser::{COLOURS, Pointer, Trail};
    use n0te_desktop::laser_ui::{self, Msg as L};
    use n0te_desktop::live::LiveEvent;
    let (mut h, _root, nb) = blank_notebook("laserlook");
    let sheet = open(&h).pages.pages[0].placed.sheet_id.clone();
    let samples: Vec<[f32; 3]> = (0..10).map(|i| [100.0 + i as f32 * 5.0, 200.0, 5000.0 + i as f32 * 16.0]).collect();
    let point = |who: &str, guest: bool| Message::Live(LiveEvent::Laser { notebook: nb.clone(), sheet: sheet.clone(), who: who.into(), samples: samples.clone(), down: true, guest });
    // The tablet told its look first: green, large, a long trail.
    let green = Pointer::new(COLOURS[1], 1.6, Trail::Long);
    h.message(Message::Live(LiveEvent::LaserLook { who: "tab".into(), look: green }));
    h.message(point("tab", false));
    {
        let lasers = open(&h).pages.lasers.borrow();
        assert_eq!((lasers["tab"].colour, lasers["tab"].style), (COLOURS[1], green.style()));
    }
    // An older app tells nothing: red, the standard size, this app's trail.
    h.message(point("old", false));
    assert_eq!(open(&h).pages.lasers.borrow()["old"].colour, n0te_core::laser::OWN);
    // A guest's "automatic" colour stays its guest colour; a look that comes later applies at once.
    h.message(point("mia", true));
    h.message(Message::Live(LiveEvent::LaserLook { who: "mia".into(), look: Pointer::from_wire(0, 0.7, Trail::Dot.code()) }));
    {
        let lasers = open(&h).pages.lasers.borrow();
        assert_eq!(lasers["mia"].colour, n0te_core::laser::colour("mia", true));
        assert_eq!(lasers["mia"].style, n0te_core::laser::Style::DOT.sized(0.7));
    }

    // Our own look: picked in the settings (Stift › Laserpointer), this app's pointer has it at once.
    h.message(Message::ShowSettings(true));
    h.message(Message::SettingsUi(n0te_desktop::settings_ui::Msg::Section(n0te_desktop::settings_ui::Section::Pen)));
    h.message(Message::SettingsUi(n0te_desktop::settings_ui::Msg::Topic(Some("laser"))));
    h.events(&[]);
    let blue = h.bounds_of(laser_ui::id("colour-2")).expect("the laser's colours in the settings");
    h.click(blue.center());
    let trail = h.bounds_of(laser_ui::id("trail-keep")).expect("the trails");
    h.click(trail.center());
    h.message(Message::Laser(L::Size(n0te_core::laser::SIZES[2])));
    assert_eq!(h.app.settings.laser, Pointer::new(COLOURS[2], 1.6, Trail::Keep));
    assert_eq!(open(&h).pages.own_laser.borrow().look, h.app.settings.laser);
}

#[test]
fn a_scribble_from_elsewhere_goes_and_finished_strokes_dont_stay_for_good() {
    use n0te_desktop::live::LiveEvent;
    let (mut h, _root, nb) = blank_notebook("cancel");
    let sheet = open(&h).pages.pages[0].placed.sheet_id.clone();
    let samples: Vec<u8> = [100.0f32, 600.0, 0.5, 0.0, 140.0, 610.0, 0.5, 8.0].iter().flat_map(|f| f.to_le_bytes()).collect();
    let stroke = |id: u64, done: bool| LiveEvent::Stroke { device: "mia".into(), notebook: nb.clone(), sheet: sheet.clone(), stroke: id, brush: (2.0, 0.5, 0xFF111111, 0), samples: samples.clone(), done };
    // A guest's scribble: drawn live, then dropped; a late piece of it doesn't bring it back.
    h.message(Message::Live(stroke(5, false)));
    assert_eq!(open(&h).pages.live.borrow().len(), 1);
    h.message(Message::Live(LiveEvent::Cancel { device: "mia".into(), notebook: nb.clone(), stroke: 5 }));
    assert!(open(&h).pages.live.borrow().is_empty());
    h.message(Message::Live(stroke(5, true)));
    assert!(open(&h).pages.live.borrow().is_empty(), "late piece ignored");
    // A finished stroke whose stored stroke hasn't come yet stays: writing stored late (a guest
    // behind the laptop) showed only its last letters when it went after 3 s.
    h.message(Message::Live(stroke(6, true)));
    assert_eq!(open(&h).pages.live.borrow().len(), 1);
    let age = |h: &Harness, secs: f32| {
        for l in open(h).pages.live.borrow_mut().values_mut() {
            l.done = l.done.and_then(|t| t.checked_sub(std::time::Duration::from_secs_f32(secs)));
        }
    };
    age(&h, 5.0);
    h.message(Message::Tick);
    assert_eq!(open(&h).pages.live.borrow().len(), 1, "still there after 5 s");
    // One whose stored stroke never comes (an older guest's scribble) goes after the safety
    // net's time, also when nobody draws on.
    age(&h, n0te_desktop::pages::LIVE_DONE_SECS);
    h.message(Message::Tick);
    assert!(open(&h).pages.live.borrow().is_empty());
}

#[test]
fn live_events_show_the_tablet_and_changes_from_it() {
    use n0te_desktop::live::LiveEvent;
    let (mut h, root, nb) = blank_notebook("live");
    let sheet = open(&h).pages.pages[0].placed.sheet_id.clone();
    // The tablet's view and laser pointer appear; following moves the camera there.
    h.app.live_session = Some(n0te_desktop::app::LiveSession { device: "tab".into(), name: "Tablet".into(), follow_them: true, they_follow: false });
    let before = open(&h).camera;
    h.message(Message::Live(LiveEvent::Presence { device: "tab".into(), notebook: nb.clone(), sheet: Some(sheet.clone()), viewport: [100.0, 500.0, 400.0, 700.0], zoom: 2.0, laser: Some([150.0, 550.0]) }));
    settle(&mut h);
    let o = open(&h);
    assert_eq!(o.pages.remote.borrow().len(), 1);
    assert_eq!(o.pages.remote.borrow()[0].laser, Some((150.0, 550.0)));
    assert!(o.camera != before && (o.camera.zoom - o.camera.viewport.width / 300.0).abs() < 0.01, "followed: {:?}", o.camera);
    // A stroke being drawn shows live, until the stored one arrives.
    let samples: Vec<u8> = [100.0f32, 600.0, 0.5, 0.0, 140.0, 610.0, 0.5, 8.0].iter().flat_map(|f| f.to_le_bytes()).collect();
    h.message(Message::Live(LiveEvent::Stroke { device: "tab".into(), notebook: nb.clone(), sheet: sheet.clone(), stroke: 1, brush: (2.0, 0.5, 0xFF111111, 0), samples, done: true }));
    assert_eq!(open(&h).pages.live.borrow().values().next().unwrap().points.len(), 2);
    h.events(&[]);
    // A save from just before the stroke (only a new page): the live stroke stays (it used to
    // vanish here and come back with the next save).
    {
        let lib = Library::open(&root).unwrap();
        let n = lib.load_notebook(&nb).unwrap();
        n.add_sheet(None, 1, &n0te_core::notebook::SheetSpec::a4(n0te_core::notebook::Background::Grid)).unwrap();
        lib.save_notebook(&n).unwrap();
    }
    h.message(Message::Live(LiveEvent::Changed { notebook: nb.clone(), index: true, sheets: vec![sheet.clone()] }));
    let o = open(&h);
    assert_eq!(o.pages.live.borrow().len(), 1, "not stored yet: still shown live");
    assert_eq!(o.pages.total_pages, 2, "the tablet's new page shows up");
    // The stored stroke arrives: the live copy goes.
    {
        let lib = Library::open(&root).unwrap();
        let sh = lib.load_sheet(&nb, &sheet).unwrap();
        let pts = [(100.0, 600.0, 0u32), (140.0, 610.0, 8)].map(|(x, y, t)| n0te_core::ink::InkPoint { x, y, pressure: 0.5, t_ms: t });
        sh.add_stroke(n0te_core::ink::Brush { width: 2.0, thinning: 0.5, color: 0xFF111111, kind: 0 }, &pts).unwrap();
        lib.save_sheet(&nb, &sheet, &sh).unwrap();
    }
    h.message(Message::Live(LiveEvent::Changed { notebook: nb.clone(), index: false, sheets: vec![sheet.clone()] }));
    assert!(open(&h).pages.live.borrow().is_empty(), "stored now: the live copy is gone");
}

#[test]
fn erasing_on_the_tablet_shows_at_once_and_the_frame_can_be_hidden() {
    use n0te_desktop::live::LiveEvent;
    let (mut h, root, nb) = blank_notebook("erase");
    let sheet = open(&h).pages.pages[0].placed.sheet_id.clone();
    let brush = n0te_core::ink::Brush { width: 2.0, thinning: 0.5, color: 0xFF111111, kind: 0 };
    let line = |y: f32| (0..30).map(|i| n0te_core::ink::InkPoint { x: 100.0 + i as f32 * 5.0, y, pressure: 0.5, t_ms: i * 8 }).collect::<Vec<_>>();
    let (a, b) = {
        let lib = Library::open(&root).unwrap();
        let sh = lib.load_sheet(&nb, &sheet).unwrap();
        let a = sh.add_stroke(brush, &line(200.0)).unwrap();
        let b = sh.add_stroke(brush, &line(300.0)).unwrap();
        lib.save_sheet(&nb, &sheet, &sh).unwrap();
        (a, b)
    };
    h.message(Message::Live(LiveEvent::Changed { notebook: nb.clone(), index: false, sheets: vec![sheet.clone()] }));
    // Stroke eraser on a, area eraser through the middle of b: shown before any save.
    h.message(Message::Live(LiveEvent::Erase { notebook: nb.clone(), sheet: sheet.clone(), ids: vec![a.clone()], dabs: vec![[175.0, 300.0, 8.0]] }));
    h.events(&[]);
    {
        let o = open(&h);
        let erasing = o.pages.erasing.borrow();
        let e = erasing.get(&sheet).expect("erasing shown");
        let content: Vec<n0te_core::sheet::Stroke> = Library::open(&root).unwrap().load_sheet(&nb, &sheet).unwrap().strokes();
        let shown = e.apply(&content);
        assert!(shown.iter().all(|s| s.id != a), "the hidden stroke is gone");
        assert_eq!(shown.iter().filter(|s| s.id.starts_with(&format!("{b}#"))).count(), 2, "b is cut in two");
        // A stroke drawn afterwards in the erased spot stays whole.
        let later = n0te_core::sheet::Stroke { id: "later".into(), brush, bounds: n0te_core::ink::Rect::new(160.0, 295.0, 190.0, 305.0), points: line(300.0) };
        assert!(e.apply(&[later]).iter().any(|s| s.id == "later"));
    }
    // The stored result arrives: the live overlay goes.
    {
        let lib = Library::open(&root).unwrap();
        let sh = lib.load_sheet(&nb, &sheet).unwrap();
        sh.remove(&[a.clone()]).unwrap();
        sh.erase_area(&[(175.0, 300.0, 8.0)]).unwrap();
        lib.save_sheet(&nb, &sheet, &sh).unwrap();
    }
    h.message(Message::Live(LiveEvent::Changed { notebook: nb.clone(), index: false, sheets: vec![sheet.clone()] }));
    assert!(open(&h).pages.erasing.borrow().is_empty(), "stored now: overlay dropped");
    // The red frame of the other device can be switched off.
    h.message(Message::RemoteFrame(false));
    assert!(!open(&h).pages.show_remote_frame.get() && !h.app.settings.remote_frame);
}

#[test]
fn following_goes_one_way_and_ends_when_the_tablet_reconnects() {
    use n0te_desktop::live::LiveEvent;
    let (mut h, _root, _nb) = blank_notebook("follow");
    let tab = || n0te_desktop::app::LiveSession { device: "tab".into(), name: "Tablet".into(), follow_them: true, they_follow: false };
    h.app.live_session = Some(tab());
    // "Tablet folgt mir" ends "Ansicht folgt dem Tablet" (both at once chased each other).
    h.message(Message::TheyFollow(true));
    let l = h.app.live_session.clone().unwrap();
    assert!(l.they_follow && !l.follow_them);
    // The tablet asks us to follow it: it leads, so it no longer follows us.
    h.message(Message::Live(LiveEvent::Follow { device: "tab".into(), on: true }));
    let l = h.app.live_session.clone().unwrap();
    assert!(l.follow_them && !l.they_follow);
    // It reconnects (e.g. restarted for an update): no stale follow is left.
    h.message(Message::Live(LiveEvent::Online { id: "tab".into(), name: "Tablet".into() }));
    let l = h.app.live_session.clone().unwrap();
    assert!(!l.follow_them && !l.they_follow);
}

#[test]
fn an_open_request_from_the_tablet_opens_the_notebook_live() {
    use n0te_desktop::live::LiveEvent;
    let (mut h, _root, nb) = blank_notebook("openreq");
    h.message(Message::Back);
    h.message(Message::Live(LiveEvent::Open { device: "tab".into(), notebook: nb.clone() }));
    assert!(matches!(&h.app.screen, Screen::Notebook(o) if o.id == nb));
    assert_eq!(h.app.live_session.as_ref().map(|l| l.device.as_str()), Some("tab"));
}

/// A 32 × 16 px green JPEG.
const GREEN_JPEG: &[u8] = &[255, 216, 255, 224, 0, 16, 74, 70, 73, 70, 0, 1, 1, 0, 0, 1, 0, 1, 0, 0, 255, 219, 0, 67, 0, 3, 2, 2, 2, 2, 2, 3, 2, 2, 2, 3, 3, 3, 3, 4, 6, 4, 4, 4, 4, 4, 8, 6, 6, 5, 6, 9, 8, 10, 10, 9, 8, 9, 9, 10, 12, 15, 12, 10, 11, 14, 11, 9, 9, 13, 17, 13, 14, 15, 16, 16, 17, 16, 10, 12, 18, 19, 18, 16, 19, 15, 16, 16, 16, 255, 219, 0, 67, 1, 3, 3, 3, 4, 3, 4, 8, 4, 4, 8, 16, 11, 9, 11, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 255, 192, 0, 17, 8, 0, 16, 0, 32, 3, 1, 34, 0, 2, 17, 1, 3, 17, 1, 255, 196, 0, 31, 0, 0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 255, 196, 0, 181, 16, 0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 125, 1, 2, 3, 0, 4, 17, 5, 18, 33, 49, 65, 6, 19, 81, 97, 7, 34, 113, 20, 50, 129, 145, 161, 8, 35, 66, 177, 193, 21, 82, 209, 240, 36, 51, 98, 114, 130, 9, 10, 22, 23, 24, 25, 26, 37, 38, 39, 40, 41, 42, 52, 53, 54, 55, 56, 57, 58, 67, 68, 69, 70, 71, 72, 73, 74, 83, 84, 85, 86, 87, 88, 89, 90, 99, 100, 101, 102, 103, 104, 105, 106, 115, 116, 117, 118, 119, 120, 121, 122, 131, 132, 133, 134, 135, 136, 137, 138, 146, 147, 148, 149, 150, 151, 152, 153, 154, 162, 163, 164, 165, 166, 167, 168, 169, 170, 178, 179, 180, 181, 182, 183, 184, 185, 186, 194, 195, 196, 197, 198, 199, 200, 201, 202, 210, 211, 212, 213, 214, 215, 216, 217, 218, 225, 226, 227, 228, 229, 230, 231, 232, 233, 234, 241, 242, 243, 244, 245, 246, 247, 248, 249, 250, 255, 196, 0, 31, 1, 0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 255, 196, 0, 181, 17, 0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 119, 0, 1, 2, 3, 17, 4, 5, 33, 49, 6, 18, 65, 81, 7, 97, 113, 19, 34, 50, 129, 8, 20, 66, 145, 161, 177, 193, 9, 35, 51, 82, 240, 21, 98, 114, 209, 10, 22, 36, 52, 225, 37, 241, 23, 24, 25, 26, 38, 39, 40, 41, 42, 53, 54, 55, 56, 57, 58, 67, 68, 69, 70, 71, 72, 73, 74, 83, 84, 85, 86, 87, 88, 89, 90, 99, 100, 101, 102, 103, 104, 105, 106, 115, 116, 117, 118, 119, 120, 121, 122, 130, 131, 132, 133, 134, 135, 136, 137, 138, 146, 147, 148, 149, 150, 151, 152, 153, 154, 162, 163, 164, 165, 166, 167, 168, 169, 170, 178, 179, 180, 181, 182, 183, 184, 185, 186, 194, 195, 196, 197, 198, 199, 200, 201, 202, 210, 211, 212, 213, 214, 215, 216, 217, 218, 226, 227, 228, 229, 230, 231, 232, 233, 234, 242, 243, 244, 245, 246, 247, 248, 249, 250, 255, 218, 0, 12, 3, 1, 0, 2, 17, 3, 17, 0, 63, 0, 187, 69, 20, 87, 226, 71, 241, 208, 81, 69, 20, 1, 255, 217];

#[test]
fn images_on_a_page_are_drawn() {
    let root = temp_root("images");
    let lib = Library::open(&root).unwrap();
    let nb = lib.create_notebook("Bilder").unwrap();
    let (_, sheet_id) = nb.add_sheet(None, 0, &n0te_core::notebook::SheetSpec::a4(n0te_core::notebook::Background::Blank)).unwrap();
    lib.save_notebook(&nb).unwrap();
    let blob = lib.put_blob(GREEN_JPEG).unwrap();
    let sheet = lib.load_sheet(&nb.id(), &sheet_id).unwrap();
    sheet.add_image(&blob, 100.0, 100.0, 300.0, 150.0).unwrap();
    lib.save_sheet(&nb.id(), &sheet_id, &sheet).unwrap();
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).unwrap();
    h.message(Message::Open(nb.id()));
    h.events(&[]);
    h.frame();
    let (rgba, _) = h.frame_rgba();
    let green = rgba.chunks_exact(4).filter(|p| p[0] < 80 && p[1] > 160 && p[2] < 110).count();
    // 300 × 150 pt at the opening zoom: thousands of pixels.
    assert!(green > 5_000, "the image is drawn: {green} green pixels");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn guests_are_named_their_frames_can_be_hidden_and_the_share_panel_lists_them() {
    use n0te_desktop::live::{Guest, Invite, LiveEvent};
    let mut h = opened("guests");
    let (nb, sheet) = {
        let o = open(&h);
        (o.id.clone(), o.pages.pages[0].placed.sheet_id.clone())
    };
    h.app.guests = vec![Guest { invite: "inv1".into(), notebook: nb.clone(), name: "Mia".into(), device: "dev-mia".into(), write: false }];
    let presence = |sheet: Option<String>| LiveEvent::Presence { device: "dev-mia".into(), notebook: nb.clone(), sheet, viewport: [10.0, 10.0, 200.0, 150.0], zoom: 1.0, laser: None };
    let marks = |h: &Harness| open(h).pages.remote.borrow().iter().map(|m| m.name.clone()).collect::<Vec<_>>();

    // A guest's view shows with the guest's name (it said "Tablet" before).
    h.message(Message::Live(presence(Some(sheet.clone()))));
    assert_eq!(marks(&h), vec!["Mia".to_string()]);
    // Looking nowhere (the guest's owner-side view sharing stopped / it left the page): gone.
    h.message(Message::Live(presence(None)));
    assert!(marks(&h).is_empty());

    // "Ansicht der Gäste zeigen" off: the frame goes and new ones don't come.
    h.message(Message::Live(presence(Some(sheet.clone()))));
    h.message(Message::GuestFrames(false));
    assert!(marks(&h).is_empty());
    h.message(Message::Live(presence(Some(sheet.clone()))));
    assert!(marks(&h).is_empty(), "no guest frames while switched off");
    h.message(Message::GuestFrames(true));
    h.message(Message::Live(presence(Some(sheet))));
    assert_eq!(marks(&h), vec!["Mia".to_string()]);

    // 1.0: the guests menu with who's here and the links, each with its own menu (no service
    // needed) ... with someone at the door, a removed guest, approval and a PIN.
    h.app.waiting = vec![Guest { invite: "inv1".into(), notebook: nb.clone(), name: "Cleo".into(), device: "dev-cleo".into(), write: false }];
    h.app.guest_ui.links = vec![Invite {
        id: "inv1".into(),
        notebook: nb,
        rw: false,
        revoked: false,
        online: 1,
        link: "n0te://invite/x".into(),
        expires: 0,
        approve: true,
        single: false,
        pin: Some("4821".into()),
        members: 2,
        banned: vec![("dev-ben".into(), "Ben".into())],
        person: false,
        days: Some(0),
    }];
    use n0te_desktop::guests::{self, Sub};
    h.app.chrome.menu = Some((n0te_desktop::editor::Menu::Guests, iced::Rectangle::new(Point::new(1300.0, 850.0), Size::new(120.0, 28.0))));
    h.events(&[]);
    for label in ["möchte herein", "Im Notizbuch · 1", "Links · 1", "Nur lesen", "Ohne Ablauf", "Ansicht", "Einladen"] {
        assert!(shows(&mut h, label), "{label}");
    }
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("guests-menu-links.png"));
    }
    // The link's own menu: its rights, validity, safety (the PIN), the removed device to let in.
    click_on(&mut h, guests::id("link-inv1"));
    assert_eq!(h.app.guest_ui.sub, Some(Sub::Link("inv1".into())));
    for label in ["Teilen", "Kopieren", "QR-Code", "Widerrufen", "Gültig", "Sicherheit", "PIN 4821 +1", "Entfernt · 1", "Ben", "Wieder zulassen"] {
        assert!(shows(&mut h, label), "{label}");
    }
    let row = h.bounds_of(guests::id("link-valid")).expect("Gültig");
    assert!(row.width <= n0te_desktop::ui::COMPACT_W + 0.5, "a small menu: {row:?}");
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("guests-link.png"));
    }
    // Revoking asks once: the first click only asks.
    click_on(&mut h, guests::id("link-revoke"));
    assert_eq!(h.app.guest_ui.sure.as_deref(), Some("inv1"));
    assert!(shows(&mut h, "Wirklich?"));
    // Its safety: the PIN shown with "Neue PIN".
    h.message(Message::Guests(guests::Msg::Sub(Some(Sub::LinkSafety("inv1".into())))));
    h.events(&[]);
    for label in ["Erst bestätigen", "Nur ein Gerät", "PIN verlangen", "Neue PIN", "4821"] {
        assert!(shows(&mut h, label), "{label}");
    }
    // The view's switches a step in.
    h.message(Message::Guests(guests::Msg::Sub(Some(Sub::View))));
    h.events(&[]);
    assert!(shows(&mut h, "Zeigen, wo Gäste hinschauen") && shows(&mut h, "Gäste sehen, wo ich hinschaue"));
    // A person: go there, bring here, following, "Entfernen" asking once.
    h.message(Message::Guests(guests::Msg::Sub(Some(Sub::Person("dev-mia".into())))));
    h.events(&[]);
    for label in ["Zu Mia springen", "Zu mir holen", "Frei", "Ich folge", "Folgt mir", "Entfernen"] {
        assert!(shows(&mut h, label), "{label}");
    }
    click_on(&mut h, guests::id("guest-remove"));
    assert_eq!(h.app.guest_ui.sure.as_deref(), Some("dev-mia"));
    assert!(shows(&mut h, "Wirklich entfernen?"));
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("guests-person.png"));
    }
    // (The old way still asks first too: one call only arms it.)
    h.message(Message::RemoveGuest("dev-mia".into()));
    assert_eq!(h.app.removing.as_deref(), Some("dev-mia"));
}

#[test]
fn a_guest_is_summoned_also_with_the_notebook_closed() {
    use n0te_desktop::live::{Joined, LiveEvent};
    let mut h = opened("summonclosed");
    let (nb, sheet) = {
        let o = open(&h);
        (o.id.clone(), o.pages.pages[3].placed.sheet_id.clone())
    };
    h.app.joined = vec![Joined { notebook: nb.clone(), owner: "dev-owner".into(), owner_name: "Alex".into(), write: false, online: true }];
    let summon = |r: [f32; 4]| Message::Live(LiveEvent::Summoned { device: "dev-owner".into(), notebook: nb.clone(), sheet: sheet.clone(), viewport: r });
    // Closed (back in the library): the summons opens it and goes there once the view has its size.
    h.message(Message::Back);
    h.events(&[]);
    assert!(matches!(h.app.screen, Screen::Library));
    h.message(summon([20.0, 700.0, 320.0, 800.0]));
    for _ in 0..3 {
        h.events(&[]);
        h.frame();
    }
    assert!(matches!(&h.app.screen, Screen::Notebook(s) if s.id == nb), "opened");
    assert!(h.app.pending_summon.is_none(), "applied once the view had its size");
    let page = { let o = open(&h); o.pages.pages.iter().find(|p| p.placed.sheet_id == sheet).unwrap().placed.rect };
    let cam = open(&h).camera;
    let y = cam.y + cam.viewport.height / cam.zoom / 2.0;
    assert!((y - (page.y0 + 750.0)).abs() < 2.0, "in the middle of the summoned view: {y} vs {}", page.y0 + 750.0);
    assert_eq!(h.app.status.as_deref(), Some("Alex hat dich zu sich geholt"));
}

#[test]
fn as_a_guest_jump_follow_and_get_summoned_and_the_panels_draw() {
    use n0te_desktop::live::{Guest, Invite, Joined, LiveEvent};
    let mut h = opened("guestview");
    let (nb, sheet) = {
        let o = open(&h);
        (o.id.clone(), o.pages.pages[3].placed.sheet_id.clone())
    };
    h.app.joined = vec![Joined { notebook: nb.clone(), owner: "dev-owner".into(), owner_name: "Alex".into(), write: false, online: true }];
    let cam = |h: &Harness| open(h).camera;
    let presence = |r: [f32; 4]| LiveEvent::Presence { device: "dev-owner".into(), notebook: nb.clone(), sheet: Some(sheet.clone()), viewport: r, zoom: 1.0, laser: None };

    // The owner looks somewhere: jump there once.
    let before = cam(&h);
    h.message(Message::Live(presence([20.0, 30.0, 320.0, 230.0])));
    assert_eq!(cam(&h).y, before.y, "showing a view doesn't move this one");
    h.message(Message::JumpTo("dev-owner".into()));
    let jumped = cam(&h);
    assert!(jumped.y != before.y, "jumped to the owner's page");

    // Follow: the next view moves along; moving by hand ends it.
    h.message(Message::FollowHost(true));
    assert_eq!(h.app.follow_host.as_deref(), Some("dev-owner"));
    h.message(Message::Live(presence([20.0, 400.0, 320.0, 600.0])));
    settle(&mut h);
    let followed = cam(&h);
    assert!(followed.y > jumped.y, "followed further down");
    h.message(Message::Camera(followed));
    assert!(h.app.follow_host.is_none(), "moving by hand stops following");
    h.message(Message::Live(presence([20.0, 30.0, 320.0, 230.0])));
    assert_eq!(cam(&h).y, followed.y, "not following any more");

    // Summoned by the owner: brought to its view.
    h.message(Message::Live(LiveEvent::Summoned { device: "dev-owner".into(), notebook: nb.clone(), sheet: sheet.clone(), viewport: [20.0, 700.0, 320.0, 800.0] }));
    assert!(cam(&h).y > followed.y, "summoned there");

    // The guest's menu (1.0: no window), then the owner's.
    h.app.chrome.menu = Some((n0te_desktop::editor::Menu::Guests, iced::Rectangle::new(Point::new(1300.0, 850.0), Size::new(120.0, 28.0))));
    h.events(&[]);
    assert!(shows(&mut h, "Zu Alex springen") && shows(&mut h, "Alex folgen") && shows(&mut h, "Rahmen von Alex zeigen"));
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("share-guest-side.png"));
    }
    h.app.joined.clear();
    h.app.guests = vec![
        Guest { invite: "inv1".into(), notebook: nb.clone(), name: "Mia".into(), device: "dev-mia".into(), write: false },
        Guest { invite: "inv1".into(), notebook: nb.clone(), name: "Ben".into(), device: "dev-ben".into(), write: true },
    ];
    let inv = |id: &str, rw: bool, pin: Option<&str>| Invite { id: id.into(), notebook: nb.clone(), rw, revoked: false, online: 1, link: format!("n0te://invite/{id}"), expires: 0, approve: pin.is_some(), single: false, pin: pin.map(Into::into), members: 1, banned: vec![], person: false, days: None };
    h.app.guest_ui.links = vec![inv("inv1", false, None), inv("inv2", true, Some("4821"))];
    h.events(&[]);
    assert!(shows(&mut h, "Links · 2") && shows(&mut h, "Mitschreiben"));
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("share-owner-side.png"));
    }
}

/// The guests chip's menu (0.53.0, small): who waits with ✓ / ✕, who is in with a coloured
/// initial; a click on a guest opens that guest's own menu in place, its following one of three.
#[test]
fn the_guests_menu_is_small_and_each_guest_has_a_menu_of_its_own() {
    use n0te_desktop::editor::{self, Menu};
    use n0te_desktop::live::Guest;
    let mut h = opened("guests-menu");
    let nb = open(&h).id.clone();
    let guest = |name: &str, dev: &str, write: bool| Guest { invite: "inv1".into(), notebook: nb.clone(), name: name.into(), device: dev.into(), write };
    h.app.waiting = vec![guest("Cleo Sommerfeld-Langname", "dev-cleo", false)];
    h.app.guests = vec![guest("Mia", "dev-mia", false), guest("Ben", "dev-ben", true)];
    h.app.chrome.menu = Some((Menu::Guests, iced::Rectangle::new(Point::new(1300.0, 850.0), Size::new(120.0, 28.0))));
    h.events(&[]);
    for label in ["möchte herein", "Im Notizbuch · 2", "schreibt", "liest", "Alle folgen mir", "Alle zu mir holen", "Ansicht", "Einladen"] {
        assert!(shows(&mut h, label), "{label}");
    }
    let mia = h.bounds_of(editor::id("guest-dev-mia")).expect("Mia's row");
    assert!(mia.width <= n0te_desktop::ui::COMPACT_W + 0.5, "a small menu: {mia:?}");
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("guests-menu.png"));
    }
    // Mia's own menu, in place: go there, bring her here, following.
    h.click(mia.center());
    assert_eq!(h.app.guest_ui.sub, Some(n0te_desktop::guests::Sub::Person("dev-mia".into())));
    assert!(shows(&mut h, "Zu Mia springen") && h.bounds_of(editor::id("guest-summon")).is_some());
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("guests-menu-mia.png"));
    }
    click_on(&mut h, editor::id("guest-mode-1"));
    assert_eq!(h.app.follow_host.as_deref(), Some("dev-mia"), "Ich folge");
    click_on(&mut h, editor::id("guest-mode-0"));
    assert!(h.app.follow_host.is_none(), "Aus");
    // Opened again: at its first step.
    h.message(Message::Chrome(editor::Msg::Open(Menu::Guests, iced::Rectangle::new(Point::new(1300.0, 850.0), Size::new(120.0, 28.0)))));
    h.message(Message::Chrome(editor::Msg::Open(Menu::Guests, iced::Rectangle::new(Point::new(1300.0, 850.0), Size::new(120.0, 28.0)))));
    assert!(h.app.guest_ui.sub.is_none());
}

/// The guests menu's following: the owner follows a guest (moving by hand ends it, the chip
/// shows it); led by the owner, a guest's view follows and goes back after a hand move, its
/// chip and menu say so and can't end it, until the owner lets go.
#[test]
fn the_owner_follows_a_guest_and_a_led_guest_goes_back_after_moving_by_hand() {
    use n0te_desktop::editor::Menu;
    use n0te_desktop::live::{Guest, Joined, LiveEvent};
    let mut h = opened("lead");
    let (nb, sheet) = {
        let o = open(&h);
        (o.id.clone(), o.pages.pages[3].placed.sheet_id.clone())
    };
    let cam = |h: &Harness| open(h).camera;
    let presence = |dev: &str, r: [f32; 4]| Message::Live(LiveEvent::Presence { device: dev.into(), notebook: nb.clone(), sheet: Some(sheet.clone()), viewport: r, zoom: 1.0, laser: None });
    let guests_menu = |h: &mut Harness| h.app.chrome.menu = Some((Menu::Guests, iced::Rectangle::new(Point::new(1300.0, 850.0), Size::new(120.0, 28.0))));

    // Owner: the menu offers everyone following; each guest's own menu following that guest
    // and being followed (one of three).
    h.app.guests = vec![Guest { invite: "inv1".into(), notebook: nb.clone(), name: "Mia".into(), device: "dev-mia".into(), write: false }];
    guests_menu(&mut h);
    assert!(shows(&mut h, "Alle folgen mir"));
    h.message(Message::Guests(n0te_desktop::guests::Msg::Sub(Some(n0te_desktop::guests::Sub::Person("dev-mia".into())))));
    for label in ["Frei", "Ich folge", "Folgt mir"] {
        assert!(shows(&mut h, label), "{label}");
    }
    h.message(Message::Guests(n0te_desktop::guests::Msg::Sub(None)));
    // Following Mia: there at once, along with her, the chip says so; moving by hand ends it.
    h.message(presence("dev-mia", [20.0, 30.0, 320.0, 230.0]));
    let before = cam(&h);
    h.message(Message::FollowGuest("dev-mia".into(), true));
    assert_eq!(h.app.follow_host.as_deref(), Some("dev-mia"));
    let first = cam(&h);
    assert!(first.y != before.y, "went to Mia's view");
    h.message(presence("dev-mia", [20.0, 400.0, 320.0, 600.0]));
    settle(&mut h);
    let along = cam(&h);
    assert!(along.y > first.y, "followed Mia further down");
    h.app.chrome.menu = None;
    assert!(shows(&mut h, "● Folgt Mia"), "the chip");
    h.message(Message::Camera(along));
    assert!(h.app.follow_host.is_none(), "moving by hand stops following");
    assert_eq!(h.app.status.as_deref(), Some("Folgen beendet"));
    // Following a guest who leaves ends too.
    h.message(Message::FollowGuest("dev-mia".into(), true));
    h.message(Message::Live(LiveEvent::Guest { name: "Mia".into(), notebook: nb.clone(), device: "dev-mia".into(), on: false, quiet: false }));
    assert!(h.app.follow_host.is_none());

    // Guest: the owner leads.
    h.app.guests.clear();
    h.app.joined = vec![Joined { notebook: nb.clone(), owner: "dev-owner".into(), owner_name: "Alex".into(), write: false, online: true }];
    h.message(presence("dev-owner", [20.0, 30.0, 320.0, 230.0]));
    h.message(Message::Live(LiveEvent::Lead { device: "dev-owner".into(), notebook: nb.clone(), on: true }));
    assert_eq!(h.app.status.as_deref(), Some("Alex führt · deine Ansicht geht mit"));
    let led = cam(&h);
    assert!((led.y - first.y).abs() < 1.0, "at the owner's view at once");
    h.message(presence("dev-owner", [20.0, 400.0, 320.0, 600.0]));
    settle(&mut h);
    let there = cam(&h);
    assert!(there.y > led.y, "follows the owner");
    // A hand move doesn't end it: the view goes back when the hand lets go.
    let mut moved = there;
    moved.y += 250.0;
    h.message(Message::Camera(moved));
    assert!(h.app.led.contains_key(&nb), "still led");
    assert!(cam(&h).y > there.y + 100.0, "moved for now");
    h.message(Message::Lifted(true));
    settle(&mut h);
    assert!((cam(&h).y - there.y).abs() < 1.0, "back at the owner's view: {} vs {}", cam(&h).y, there.y);
    // The chip and the menu say who leads, without a way to end it.
    assert!(shows(&mut h, "● Alex führt"), "the chip");
    guests_menu(&mut h);
    assert!(shows(&mut h, "Alex führt"));
    h.message(Message::FollowHost(false));
    h.message(presence("dev-owner", [20.0, 700.0, 320.0, 800.0]));
    settle(&mut h);
    assert!(cam(&h).y > there.y, "still follows (only the owner ends it)");
    h.app.chrome.menu = None;

    // The owner lets go: free again.
    h.message(Message::Live(LiveEvent::Lead { device: "dev-owner".into(), notebook: nb.clone(), on: false }));
    assert_eq!(h.app.status.as_deref(), Some("Alex führt nicht mehr"));
    let free = cam(&h);
    h.message(presence("dev-owner", [20.0, 30.0, 320.0, 230.0]));
    assert_eq!(cam(&h).y, free.y, "not following any more");
    let mut moved = free;
    moved.y -= 200.0;
    h.message(Message::Camera(moved));
    h.message(Message::Lifted(true));
    assert_eq!(cam(&h).y, moved.y, "stays where the hand put it");
}

#[test]
fn pinching_zooms_around_the_fingers_and_a_swipe_glides_until_touched() {
    use n0te_desktop::gestures::Gesture;
    let mut h = opened("pinch");
    let c0 = open(&h).camera;
    assert!(c0.origin.y > 0.0, "the view knows where it sits (under the bar): {c0:?}");
    // Right of the outline (it floats over the pages' left part).
    let fingers = Point::new(c0.origin.x + 600.0, c0.origin.y + 200.0);
    let page_at = |c: n0te_desktop::pages::Camera, p: Point| Point::new(c.x + (p.x - c.origin.x) / c.zoom, c.y + (p.y - c.origin.y) / c.zoom);
    let before = page_at(c0, fingers);
    h.message(Message::Gesture(Gesture::PinchBegin { x: fingers.x, y: fingers.y }));
    h.message(Message::Gesture(Gesture::Pinch { scale: 1.5, dx: 0.0, dy: 0.0 }));
    h.message(Message::Gesture(Gesture::Pinch { scale: 2.0, dx: 0.0, dy: 0.0 }));
    let c1 = open(&h).camera;
    assert!((c1.zoom - c0.zoom * 2.0).abs() < 1e-3, "{} -> {}", c0.zoom, c1.zoom);
    let after = page_at(c1, fingers);
    assert!((before.x - after.x).abs() < 0.5 && (before.y - after.y).abs() < 0.5, "the page stays under the fingers: {before:?} vs {after:?}");
    // Moving both fingers drags the page along.
    h.message(Message::Gesture(Gesture::Pinch { scale: 2.0, dx: 0.0, dy: 40.0 }));
    let c2 = open(&h).camera;
    assert!((c2.y - (c1.y - 40.0 / c1.zoom)).abs() < 0.01, "{c1:?} -> {c2:?}");
    h.message(Message::Gesture(Gesture::PinchEnd));
    // A pinch over the outline does nothing.
    h.message(Message::Gesture(Gesture::PinchBegin { x: 20.0, y: 300.0 }));
    h.message(Message::Gesture(Gesture::Pinch { scale: 3.0, dx: 0.0, dy: 0.0 }));
    assert_eq!(open(&h).camera, c2);
    h.message(Message::Gesture(Gesture::PinchEnd));

    // A swipe that ends in motion glides on, slower and slower; fingers on the pad stop it.
    h.message(Message::Gesture(Gesture::Fling { vx: 0.0, vy: 1200.0 }));
    assert!(h.app.glide.is_some());
    let t0 = std::time::Instant::now();
    h.message(Message::Glide(t0 + std::time::Duration::from_millis(16)));
    h.message(Message::Glide(t0 + std::time::Duration::from_millis(32)));
    let c3 = open(&h).camera;
    assert!(c3.y > c2.y, "glided down: {} -> {}", c2.y, c3.y);
    let (_, _, v, _) = h.app.glide.unwrap();
    assert!(v < 1200.0 && v > 0.0, "slows down: {v}");
    h.message(Message::Gesture(Gesture::Touch));
    assert!(h.app.glide.is_none());
    // Switched off in the settings: no glide.
    h.message(Message::Momentum(false));
    h.message(Message::Gesture(Gesture::Fling { vx: 0.0, vy: 1200.0 }));
    assert!(h.app.glide.is_none());
}

#[test]
fn a_page_turns_takes_a_format_or_its_own_size_and_passes_it_on() {
    let (mut h, root, nb) = blank_notebook("format");
    let spec = |h: &Harness| h.app.page_in_view().unwrap().1;
    assert_eq!((spec(&h).width, spec(&h).height), (595.0, 842.0));
    h.message(Message::RotatePage);
    assert_eq!((spec(&h).width, spec(&h).height), (842.0, 595.0));
    // The page panel: A5 keeps the page lying down, then a size of its own in mm.
    h.message(Message::ShowPage(true));
    h.events(&[]);
    h.message(Message::PageSize(595.0, 420.0));
    assert_eq!(n0te_core::format::describe(spec(&h).width, spec(&h).height), "A5 quer");
    h.message(Message::CustomSize(true));
    assert_eq!(h.app.size_text, Some(("210".into(), "148".into())));
    h.message(Message::SizeWidth("200".into()));
    h.message(Message::SizeHeight("100".into()));
    h.events(&[]);
    h.message(Message::PageSize(n0te_core::format::mm_to_pt(200.0), n0te_core::format::mm_to_pt(100.0)));
    assert_eq!(n0te_core::format::describe(spec(&h).width, spec(&h).height), "200 × 100 mm");
    assert_eq!(h.app.size_text, None, "applying closes the fields");
    // Saved: the library on disk has the new size.
    let lib = Library::open(&root).unwrap();
    let stored = lib.load_notebook(&nb).unwrap().sheet_specs();
    assert!(stored.values().any(|s| (s.width - n0te_core::format::mm_to_pt(200.0)).abs() < 0.01));
    // The notebook gets a second page, then "für alle" gives it this size and paper too.
    h.message(Message::NewTextPage);
    h.message(Message::CloseTextPage);
    // Page 1 is short now: zoom in on it, so it is the page in the middle of the view.
    let o = open(&h);
    let r = o.pages.pages[o.pages.mains()[0]].placed.rect;
    let cam = n0te_desktop::pages::Camera { x: r.x0, y: r.y0, zoom: 4.0, ..o.camera };
    h.message(Message::Camera(cam));
    assert_eq!(n0te_core::format::describe(spec(&h).width, spec(&h).height), "200 × 100 mm");
    h.message(Message::PagePaper(n0te_core::notebook::Background::Dots));
    h.message(Message::PageToAll);
    let o = open(&h);
    assert!(o.pages.pages.iter().all(|p| (p.placed.spec.width - n0te_core::format::mm_to_pt(200.0)).abs() < 0.01), "every page took the size");
    // The text page kept being a text page; the other page took the dots.
    let kinds: Vec<_> = o.pages.pages.iter().map(|p| p.placed.spec.background).collect();
    assert!(kinds.contains(&n0te_core::notebook::Background::Text) && kinds.contains(&n0te_core::notebook::Background::Dots), "{kinds:?}");
}

#[test]
fn turning_a_page_warns_when_content_would_be_cut_off() {
    let (mut h, root, nb) = blank_notebook("cutoff");
    // A stroke low on the portrait page: it would stick out of a landscape one.
    let lib = Library::open(&root).unwrap();
    let book = lib.load_notebook(&nb).unwrap();
    let sheet_id = book.sheet_order()[0].clone();
    let sheet = lib.load_sheet(&nb, &sheet_id).unwrap();
    let p = |x: f32, y: f32| n0te_core::ink::InkPoint { x, y, pressure: 0.5, t_ms: 0 };
    sheet.add_stroke(n0te_core::ink::Brush { width: 2.0, thinning: 0.0, color: 0xFF000000, kind: 0 }, &[p(100.0, 700.0), p(300.0, 760.0)]).unwrap();
    lib.save_sheet(&nb, &sheet_id, &sheet).unwrap();
    let spec = |h: &Harness| h.app.page_in_view().unwrap().1;
    h.message(Message::RotatePage);
    let w = h.app.size_warning.clone().expect("a warning instead of turning");
    assert_eq!((w.what.as_str(), w.pages), ("1 Strich", 1));
    assert_eq!(spec(&h).width, 595.0, "not turned yet");
    h.events(&[]);
    // Leave it: nothing changes. Then turn anyway.
    h.message(Message::ConfirmSize(false));
    assert!(h.app.size_warning.is_none());
    assert_eq!(spec(&h).width, 595.0);
    h.message(Message::RotatePage);
    h.message(Message::ConfirmSize(true));
    assert_eq!((spec(&h).width, spec(&h).height), (842.0, 595.0));
    // Turning back needs no warning: everything fits again.
    h.message(Message::RotatePage);
    assert!(h.app.size_warning.is_none());
    assert_eq!(spec(&h).width, 595.0);
}

// --- search and headings -------------------------------------------------------------------

/// A stroke from (x, y), `w` wide: something the tablet could have read.
fn scribble(sheet: &n0te_core::sheet::Sheet, x: f32, y: f32, w: f32) -> String {
    let pts: Vec<_> = (0..20).map(|i| n0te_core::ink::InkPoint { x: x + i as f32 * w / 19.0, y: y + (i % 3) as f32 * 4.0, pressure: 0.5, t_ms: i * 8 }).collect();
    sheet.add_stroke(n0te_core::ink::Brush { width: 2.0, thinning: 0.0, color: 0xFF111114, kind: 0 }, &pts).unwrap()
}

/// A line of handwriting as the tablet's recogniser read it.
fn read_line(key: &str, text: &str, alts: &[&str], strokes: &[String]) -> n0te_core::sheet::IndexLine {
    n0te_core::sheet::IndexLine {
        key: key.into(),
        text: text.into(),
        alts: alts.iter().map(|a| a.to_string()).collect(),
        strokes: strokes.to_vec(),
        x0: 0.0,
        y0: 0.0,
        x1: 0.0,
        y1: 0.0,
    }
}

struct Searchable {
    h: Harness,
    root: std::path::PathBuf,
    nb: String,
    /// Page 1, the text page beside it, page 2, page 3 (in a folded group).
    sheets: [String; 4],
    /// The headings on page 1 and on page 2.
    headings: [String; 2],
}

/// A notebook to search, opened: page 1 (untitled) with a heading and a line of handwriting
/// the tablet read, a text page beside it; page 2 "Übungen" with a heading and a text box;
/// page 3, in a folded group, with a line read. All made through the core, like the tablet.
fn searchable(tag: &str) -> Searchable {
    use n0te_core::notebook::{Background, SheetSpec, Side};
    let root = temp_root(tag);
    let lib = Library::open(&root).unwrap();
    let nb = lib.create_notebook("Analysis").unwrap();
    let (n1, s1) = nb.add_sheet(None, 0, &SheetSpec::a4(Background::Lines)).unwrap();
    let (_, side) = nb.add_side_sheet(&n1, Side::Right, 0, &SheetSpec::a4(Background::Text)).unwrap();
    let (n2, s2) = nb.add_sheet(None, 1, &SheetSpec::a4(Background::Grid)).unwrap();
    nb.set_title_of(&n2, "Übungen").unwrap();
    let g = nb.add_group(None, 2, "Woche 2").unwrap();
    let (_, s3) = nb.add_sheet(Some(&g), 0, &SheetSpec::a4(Background::Lines)).unwrap();
    nb.set_collapsed(&g, true).unwrap();
    lib.save_notebook(&nb).unwrap();
    let id = nb.id();
    let p1 = lib.load_sheet(&id, &s1).unwrap();
    let a = scribble(&p1, 80.0, 120.0, 220.0);
    let b = scribble(&p1, 80.0, 300.0, 320.0);
    let satz = p1.add_heading("Satz 3: Grenzwerte", &[a]).unwrap();
    p1.set_index(&[read_line("l1", "Der Grenzwert der Folge ist eins", &["Der Grenzwerf der Falge ist eins"], &[b])], &[]).unwrap();
    lib.save_sheet(&id, &s1, &p1).unwrap();
    let notes = lib.load_sheet(&id, &side).unwrap();
    notes.set_page_text("Notiz zum Grenzwert").unwrap();
    lib.save_sheet(&id, &side, &notes).unwrap();
    let p2 = lib.load_sheet(&id, &s2).unwrap();
    let c = scribble(&p2, 80.0, 90.0, 150.0);
    let aufgabe = p2.add_heading("Aufgabe 1", &[c]).unwrap();
    p2.add_text_box(56.0, 400.0, 300.0, 12.0, "Übung: Grenzwert berechnen").unwrap();
    lib.save_sheet(&id, &s2, &p2).unwrap();
    let p3 = lib.load_sheet(&id, &s3).unwrap();
    let d = scribble(&p3, 80.0, 500.0, 300.0);
    p3.set_index(&[read_line("l1", "Grenzwerte im Unendlichen", &[], &[d])], &[]).unwrap();
    lib.save_sheet(&id, &s3, &p3).unwrap();
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).unwrap();
    h.message(Message::Open(id.clone()));
    h.events(&[]);
    h.events(&[]);
    Searchable { h, root, nb: id, sheets: [s1, side, s2, s3], headings: [satz, aufgabe] }
}

/// Ctrl + a key as the keyboard subscription delivers it (the harness doesn't run it).
fn ctrl_key(h: &Harness, c: &str) -> Message {
    match h.key_event(iced::keyboard::Key::Character(c.into()), None)[0].clone() {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modified_key, physical_key, location, text, repeat, .. }) => {
            Message::Key(iced::keyboard::Event::KeyPressed { key, modified_key, physical_key, location, modifiers: iced::keyboard::Modifiers::CTRL, text, repeat })
        }
        _ => unreachable!(),
    }
}

#[test]
fn ctrl_f_searches_the_whole_notebook_and_lists_the_hits_by_page() {
    use n0te_core::search::HitKind;
    use n0te_desktop::sidebar;
    let mut s = searchable("search");
    let h = &mut s.h;
    let m = ctrl_key(h, "f");
    h.message(m);
    let field = h.bounds_of(sidebar::input_id()).expect("a search field in the sidebar");
    assert_eq!(h.find(iced_test::selector::is_focused()), Some(field), "Ctrl+F focuses it");
    h.type_text("Grenzwert");
    let (query, pages) = open(&h).search.found.clone().expect("searched");
    assert_eq!(query, "Grenzwert");
    // Page by page in outline order (side sheets after their page, folded groups too), each
    // page's hits best first, then top to bottom.
    let summary: Vec<(u32, i32, String, Vec<HitKind>)> = pages.iter().map(|p| (p.number, p.side, p.name.clone(), p.hits.iter().map(|h| h.kind).collect())).collect();
    assert_eq!(
        summary,
        vec![
            (1, 0, "Satz 3: Grenzwerte".to_string(), vec![HitKind::Heading, HitKind::Ink]),
            (1, 1, "Notiz zum Grenzwert".to_string(), vec![HitKind::Text]),
            (2, 0, "Übungen".to_string(), vec![HitKind::Text]),
            (3, 0, "Seite".to_string(), vec![HitKind::Ink]),
        ]
    );
    let ink = &pages[0].hits[1];
    assert_eq!(ink.text, "Der Grenzwert der Folge ist eins");
    assert!(ink.x0 < 82.0 && ink.y0 > 290.0 && ink.y1 < 320.0, "where the strokes are: {ink:?}");
    // The sidebar shows them instead of the outline: a row per hit under its page's name.
    assert!(h.bounds_of(sidebar::hit_id(4)).is_some() && h.bounds_of(sidebar::hit_id(5)).is_none());
    assert!(h.find("Übungen").is_some());
    assert!(h.bounds_of(sidebar::heading_id(&s.headings[1])).is_none(), "no outline while searching");
    h.frame();
    // The recogniser's second guess counts too ("Falge" for "Folge" is read as it is).
    h.message(Message::SearchQuery("falge".into()));
    assert_eq!(open(&h).search.hits().map(|(p, _)| p.number).collect::<Vec<_>>(), vec![1]);
    h.message(Message::SearchQuery("Integral".into()));
    assert_eq!(open(&h).search.found.as_ref().map(|(_, p)| p.len()), Some(0), "nothing found");
    h.frame();
    // Escape in the field empties it: the outline again.
    h.press(Named::Escape);
    assert!(!open(&h).search.active() && open(&h).search.found.is_none());
    assert!(h.bounds_of(sidebar::heading_id(&s.headings[1])).is_some());
}

#[test]
fn text_typed_but_not_saved_yet_is_found_too() {
    use n0te_core::search::HitKind;
    let (mut h, root, nb) = blank_notebook("unsaved");
    let sheet = open(&h).pages.pages[0].placed.sheet_id.clone();
    h.message(Message::NewText(sheet.clone(), 60.0, 200.0));
    h.type_text("Konvergenzradius");
    assert!(h.app.editing.as_ref().is_some_and(|e| e.dirty), "typed, not saved yet");
    assert!(stored_texts(&root, &nb).iter().all(|t| t.text.is_empty()));
    h.message(Message::SearchQuery("konvergenzradius".into()));
    let hits: Vec<(String, HitKind, String)> = open(&h).search.hits().map(|(p, h)| (p.sheet_id.clone(), h.kind, h.text.clone())).collect();
    assert_eq!(hits, vec![(sheet, HitKind::Text, "Konvergenzradius".to_string())]);
}

#[test]
fn clicking_a_hit_shows_it_in_the_middle_and_lights_it_up() {
    use n0te_desktop::sidebar;
    let mut s = searchable("reveal");
    let h = &mut s.h;
    let zoom = open(h).camera.zoom;
    h.message(Message::SearchQuery("unendlichen".into()));
    let hit = open(&h).search.hits().next().expect("found").1.clone();
    assert_eq!(open(&h).search.hits().count(), 1);
    assert!(open(h).pages.page_of_sheet(&s.sheets[3]).is_none(), "its group is folded");
    let row = h.bounds_of(sidebar::hit_id(0)).expect("its row");
    h.click(row.center());
    let o = open(h);
    let page = o.pages.pages[o.pages.page_of_sheet(&s.sheets[3]).expect("the group opened for it")].placed.rect;
    let c = o.camera;
    let middle = (c.x + c.viewport.width / c.zoom / 2.0, c.y + c.viewport.height / c.zoom / 2.0);
    let spot = (page.x0 + (hit.x0 + hit.x1) / 2.0, page.y0 + (hit.y0 + hit.y1) / 2.0);
    assert!((middle.0 - spot.0).abs() < 0.5 && (middle.1 - spot.1).abs() < 0.5, "{middle:?} vs {spot:?}");
    assert_eq!(c.zoom, zoom, "the zoom stays");
    let flash = o.pages.flash.clone().expect("it lights up");
    assert_eq!((flash.sheet_id.as_str(), flash.rect.y0), (s.sheets[3].as_str(), hit.y0));
    // In the accent (a warm red in the designs the tests use), around the spot.
    let pad = (4.0 * c.zoom).max(3.0);
    let x = (c.origin.x + (page.x0 + hit.x0 - c.x) * c.zoom - pad).ceil() as usize;
    let y = (c.origin.y + (spot.1 - c.y) * c.zoom) as usize;
    let (rgba, _) = h.frame_rgba();
    let px = &rgba[(y * 1600 + x) * 4..][..4];
    assert!(px[0] as i32 > px[1] as i32 + 50 && px[0] as i32 > px[2] as i32 + 50, "accent frame at ({x}, {y}): {px:?}");
    // It fades: gone after 1.5 s (the frame clock clears it).
    if let Screen::Notebook(o) = &mut h.app.screen {
        o.pages.flash.as_mut().unwrap().at -= std::time::Duration::from_secs(2);
    }
    h.message(Message::Glide(std::time::Instant::now()));
    assert!(open(h).pages.flash.is_none());
    // Enter in the field shows the first hit.
    h.message(Message::Camera(n0te_desktop::pages::Camera { y: 0.0, ..open(h).camera }));
    h.message(Message::SearchSubmit);
    assert_eq!(open(h).pages.flash.as_ref().map(|f| f.sheet_id.clone()), Some(s.sheets[3].clone()));
}

#[test]
fn headings_show_under_their_page_name_untitled_pages_and_follow_the_tablet() {
    use n0te_desktop::live::LiveEvent;
    use n0te_desktop::sidebar;
    let mut s = searchable("headings");
    let h = &mut s.h;
    assert_eq!(h.app.headings.get(&s.sheets[0]).map(Vec::len), Some(1), "read in the background on opening");
    // Page 2 has a title: its heading is listed under it, indented.
    let title = h.find("Übungen").expect("page 2 in the outline");
    let row = h.bounds_of(sidebar::heading_id(&s.headings[1])).expect("its heading under it");
    assert!(row.y > title.y && h.find("Aufgabe 1").is_some_and(|t| t.x > title.x), "below and indented");
    // Page 1 has no title: its first heading names it (and isn't listed again).
    assert!(h.find("Satz 3: Grenzwerte").is_some());
    assert!(h.bounds_of(sidebar::heading_id(&s.headings[0])).is_none());
    // A click shows the heading on its page, lit up.
    h.click(row.center());
    let o = open(h);
    let flash = o.pages.flash.clone().expect("lit up");
    assert_eq!(flash.sheet_id, s.sheets[2]);
    let page = o.pages.pages[o.pages.page_of_sheet(&s.sheets[2]).unwrap()].placed.rect;
    let c = o.camera;
    assert!((c.y + c.viewport.height / c.zoom / 2.0 - (page.y0 + (flash.rect.y0 + flash.rect.y1) / 2.0)).abs() < 0.5);
    // The tablet marks another heading: it shows once the sheet comes in.
    {
        let lib = Library::open(&s.root).unwrap();
        let p2 = lib.load_sheet(&s.nb, &s.sheets[2]).unwrap();
        let e = scribble(&p2, 80.0, 600.0, 120.0);
        p2.add_heading("Lemma 4", &[e]).unwrap();
        lib.save_sheet(&s.nb, &s.sheets[2], &p2).unwrap();
    }
    h.message(Message::Live(LiveEvent::Changed { notebook: s.nb.clone(), index: false, sheets: vec![s.sheets[2].clone()] }));
    assert_eq!(h.app.headings[&s.sheets[2]].iter().map(|h| h.text.as_str()).collect::<Vec<_>>(), vec!["Aufgabe 1", "Lemma 4"]);
    assert!(h.find("Lemma 4").is_some());
    h.frame();
}

#[test]
fn pdf_text_is_found_where_it_lies_on_the_page() {
    use n0te_core::search::HitKind;
    let root = temp_root("pdfsearch");
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).unwrap();
    let pdf = h.app.pdf.clone().expect("pdfium (third_party/pdfium) for the PDF tests");
    let stored = n0te_pdf::notebook::store_pdf(&h.app.lib, &pdf.worker, two_page_pdf(&h.app)).unwrap();
    let nb = h.app.lib.create_notebook("Folien").unwrap();
    let sheets = n0te_pdf::notebook::add_pdf_sheets(&nb, &stored, None, 0).unwrap();
    // 100 pt of space inserted near the top of the second page: its text moved down.
    nb.reshape(&sheets[1].node, 942.0, &[(20.0, 100.0)]).unwrap();
    h.app.lib.save_notebook(&nb).unwrap();
    h.message(Message::Open(nb.id()));
    h.events(&[]);
    h.message(Message::SearchQuery("folie".into()));
    let found = open(&h).search.found.clone().expect("searched").1;
    assert_eq!(found.iter().map(|p| (p.number, p.name.as_str())).collect::<Vec<_>>(), vec![(1, "PDF-Seite 1"), (2, "PDF-Seite 2")]);
    let (a, b) = (&found[0].hits[0], &found[1].hits[0]);
    assert_eq!((a.kind, a.text.as_str(), b.kind, b.text.as_str()), (HitKind::Pdf, "Folie 0", HitKind::Pdf, "Folie 1"));
    assert!(a.y0 > 50.0 && a.y1 < 110.0, "near the top: {a:?}");
    assert!((b.y0 - a.y0 - 100.0).abs() < 0.5, "moved down with the PDF: {a:?} {b:?}");
}

// --- coordinate systems ----------------------------------------------------------------------

/// The green of the test plots' curve.
const CURVE: u32 = 0xFF00_B000;

fn is_curve(p: &[u8]) -> bool {
    p[0] < 70 && p[1] > 130 && p[2] < 70
}

/// f(x) = 2 in thick green, ruler-straight, in a 240 × 160 pt box at (100, 200) with 20 pt to
/// the unit: the curve runs along page y 240 from x 100 to 340.
fn green_plot() -> n0te_core::plot::Plot {
    let mut p = n0te_core::plot::Plot::centered(100.0, 200.0, 240.0, 160.0, 20.0, n0te_desktop::plots::AXES, 4.0);
    p.clean = true;
    let mut p = p.add("f(x) = 2").unwrap();
    p.objs[0].style.color = CURVE;
    p
}

/// A library with one page of `paper` (and a green plot on it), opened at zoom 1 with the
/// page's corner 20 px into the view: (harness, root, notebook, sheet).
fn plot_page(tag: &str, paper: n0te_core::notebook::Background, with_plot: bool) -> (Harness, std::path::PathBuf, String, String) {
    plot_page_on("tiny-skia", tag, paper, with_plot).expect("tiny-skia renderer")
}

/// [`plot_page`] on a renderer (None: not available here).
fn plot_page_on(backend: &str, tag: &str, paper: n0te_core::notebook::Background, with_plot: bool) -> Option<(Harness, std::path::PathBuf, String, String)> {
    let root = temp_root(tag);
    let lib = Library::open(&root).unwrap();
    let nb = lib.create_notebook("Funktionen").unwrap();
    let spec = n0te_core::notebook::SheetSpec { spacing: 17.0, ..n0te_core::notebook::SheetSpec::a4(paper) };
    let (_, sheet_id) = nb.add_sheet(None, 0, &spec).unwrap();
    lib.save_notebook(&nb).unwrap();
    if with_plot {
        let sheet = lib.load_sheet(&nb.id(), &sheet_id).unwrap();
        sheet.add_plot(&green_plot()).unwrap();
        lib.save_sheet(&nb.id(), &sheet_id, &sheet).unwrap();
    }
    let mut h = Harness::new(App::new(&root), backend, Size::new(1600.0, 900.0), 1.0)?;
    h.message(Message::Open(nb.id()));
    h.events(&[]);
    // The outline floats over the pages' left part: away with it, the page is looked at there.
    if open(&h).sidebar {
        h.message(Message::ToggleSidebar);
    }
    let o = open(&h);
    let rect = o.pages.pages[0].rect();
    let cam = n0te_desktop::pages::Camera { x: rect.x0 - 20.0, y: rect.y0 - 20.0, zoom: 1.0, ..o.camera };
    h.message(Message::Camera(cam));
    h.events(&[]);
    Some((h, root, nb.id(), sheet_id))
}

/// Where a sheet point is on the screen (the camera of [`plot_page`]).
fn screen_at(h: &Harness, x: f32, y: f32) -> Point {
    let c = open(h).camera;
    Point::new(c.origin.x + 20.0 + x, c.origin.y + 20.0 + y)
}

fn stored_plots(root: &std::path::Path, nb: &str, sheet: &str) -> Vec<n0te_core::plot::Plot> {
    Library::open(root).unwrap().load_sheet(nb, sheet).unwrap().plots()
}

/// The definitions of a plot's objects.
fn defs(p: &n0te_core::plot::Plot) -> Vec<String> {
    p.objs.iter().map(|o| o.def.clone()).collect()
}

/// The open panel.
fn panel(h: &Harness) -> &n0te_desktop::plots::Editor {
    h.app.plot_edit.as_ref().expect("the panel is open")
}

/// Curve-green pixels of a frame: (in the band along page y 236..244, x 96..344; elsewhere).
fn green_pixels(h: &mut Harness) -> (usize, usize) {
    let (rgba, _) = h.frame_rgba();
    let (a, b) = (screen_at(h, 96.0, 235.0), screen_at(h, 344.0, 245.0));
    let (mut on, mut off) = (0, 0);
    for (i, p) in rgba.chunks_exact(4).enumerate() {
        if !is_curve(p) {
            continue;
        }
        let (x, y) = ((i % 1600) as f32, (i / 1600) as f32);
        if x >= a.x && x <= b.x && y >= a.y && y <= b.y {
            on += 1;
        } else {
            off += 1;
        }
    }
    (on, off)
}

#[test]
fn a_plot_on_a_page_is_drawn_also_when_it_comes_from_the_tablet() {
    // Ink (strokes and plots) is drawn as meshes, which only the GPU renderer draws.
    let gpu = plot_page_on("wgpu", "plotdraw", n0te_core::notebook::Background::Blank, false);
    let pixels = gpu.is_some();
    let (mut h, root, nb, sheet) = gpu.unwrap_or_else(|| plot_page("plotdraw", n0te_core::notebook::Background::Blank, false));
    if pixels {
        assert_eq!(green_pixels(&mut h).0, 0);
    }
    // The tablet adds a plot: the change comes in through the sync service.
    {
        let lib = Library::open(&root).unwrap();
        let s = lib.load_sheet(&nb, &sheet).unwrap();
        s.add_plot(&green_plot()).unwrap();
        lib.save_sheet(&nb, &sheet, &s).unwrap();
    }
    h.message(Message::Live(n0te_desktop::live::LiveEvent::Changed { notebook: nb.clone(), index: false, sheets: vec![sheet.clone()] }));
    let plots = open(&h).pages.plots_of(&sheet);
    assert_eq!(plots.len(), 1, "the page has it");
    if !pixels {
        // No GPU here: what would be drawn — the curve's ink lies along y = 2.
        use iced::advanced::graphics::mesh::Mesh;
        let green = iced::advanced::graphics::color::pack(n0te_desktop::pages::argb(CURVE));
        let meshes = n0te_desktop::plots::meshes(&plots, iced::Rectangle::new(Point::ORIGIN, Size::new(595.0, 842.0))).expect("plot ink");
        let at: Vec<[f32; 2]> = meshes
            .iter()
            .flat_map(|m| match m {
                Mesh::Solid { buffers, .. } => buffers.vertices.iter().filter(|v| v.color == green).map(|v| v.position).collect(),
                _ => Vec::new(),
            })
            .collect();
        assert!(at.len() > 20 && at.iter().all(|p| (p[1] - 240.0).abs() < 3.0 && p[0] > 97.0 && p[0] < 343.0), "{at:?}");
        eprintln!("no wgpu: checked the plot's mesh instead of pixels");
        return;
    }
    let (on, off) = green_pixels(&mut h);
    // 240 pt of a 4 pt line at zoom 1.
    assert!(on > 600, "the curve is drawn along y = 2: {on} green pixels there");
    assert!(off < 20, "and nowhere else: {off}");
    // Its axes in their near-black: the x axis along page y 280.
    let (rgba, _) = h.frame_rgba();
    let at = screen_at(&h, 160.0, 280.0);
    let dark = (-3..=3).any(|d| {
        let i = (((at.y as i32 + d) * 1600) + at.x as i32) as usize * 4;
        rgba[i] < 90 && rgba[i + 1] < 90 && rgba[i + 2] < 90
    });
    assert!(dark, "the x axis is drawn");
}

#[test]
fn clicking_a_plot_opens_its_panel_and_the_input_line_adds_named_objects() {
    use iced::keyboard::key::Named;
    let (mut h, root, nb, sheet) = plot_page("plotclick", n0te_core::notebook::Background::Lines, true);
    let id = stored_plots(&root, &nb, &sheet)[0].id.clone();
    // A click into the box (not a double click: no text box either).
    let at = screen_at(&h, 220.0, 300.0);
    h.click(at);
    let e = panel(&h);
    assert_eq!((e.sheet_id.as_str(), e.plot.id.as_str()), (sheet.as_str(), id.as_str()));
    assert!(h.app.editing.is_none());
    assert!(h.find("Koordinatensystem").is_some() || h.find("KOORDINATENSYSTEM").is_some() || h.find("koordinatensystem").is_some());
    // The algebra view lists the function; the preview draws it (as paths: the software
    // renderer draws those, not the page's ink meshes, so the green is the preview's).
    assert!(h.find("f(x) = 2").is_some(), "its row");
    let green = h.frame_rgba().0.chunks_exact(4).filter(|p| is_curve(p)).count();
    assert!(green > 300, "the preview shows the curve: {green} green pixels");
    // Selected, it is drawn bolder there (only there: the plot stays as it is).
    let f = panel(&h).plot.objs[0].id.clone();
    h.message(Message::Plot(n0te_desktop::plots::Msg::Pick(f)));
    let bold = h.frame_rgba().0.chunks_exact(4).filter(|p| is_curve(p)).count();
    assert!(bold as f32 > green as f32 * 1.6, "the selected curve stands out: {green} -> {bold} green pixels");
    assert_eq!(panel(&h).plot, stored_plots(&root, &nb, &sheet)[0]);
    h.message(Message::Plot(n0te_desktop::plots::Msg::Tab(n0te_desktop::plots::Tab::Graphics)));
    h.task(n0te_desktop::plots::focus(n0te_desktop::plots::input_id(), None));
    // The cursor is in the input line: a point, a function, where they meet.
    assert_eq!(h.find(iced_test::selector::is_focused()), h.bounds_of(n0te_desktop::plots::input_id()));
    for s in ["A = (1|2)", "x^2", "Schneide(f, g)"] {
        h.type_text(s);
        h.press(Named::Enter);
    }
    let e = panel(&h);
    assert_eq!(defs(&e.plot), vec!["f(x) = 2", "A = (1|2)", "g = x^2", "B = Schneide(f, g, 1)", "C = Schneide(f, g, 2)"], "two intersections: two points");
    assert_eq!(e.input, "", "the line is empty again");
    assert_eq!(h.find(iced_test::selector::is_focused()), h.bounds_of(n0te_desktop::plots::input_id()), "and keeps the cursor");
    h.frame();
    for row in ["A = (1 | 2)", "g(x) = x²", "B = (−1,41 | 2)", "C = (1,41 | 2)"] {
        assert!(h.find(row).is_some(), "{row} is listed");
    }
    // Under a point's value, how it came about; not under what its value says.
    assert!(h.find("Schneide(f, g, 1)").is_some() && h.find("Schneide(f, g, 2)").is_some());
    assert!(h.find("A = (1|2)").is_none() && h.find("g = x^2").is_none(), "no definitions as typed");
    let ok = h.find("OK").expect("the OK button");
    h.click(ok.center());
    assert!(h.app.plot_edit.is_none(), "OK closes the panel");
    let p = &stored_plots(&root, &nb, &sheet)[0];
    assert_eq!(defs(p), vec!["f(x) = 2", "A = (1|2)", "g = x^2", "B = Schneide(f, g, 1)", "C = Schneide(f, g, 2)"]);
    assert_eq!((p.x, p.y, p.w, p.h), (100.0, 200.0, 240.0, 160.0), "the box stays");
    assert_eq!(open(&h).pages.plots_of(&sheet)[0].objs.len(), 5, "the page shows them");
}

#[test]
fn a_mistake_is_said_rows_edit_and_esc_and_loeschen_work() {
    use iced::keyboard::key::Named;
    use n0te_desktop::plots::{Msg, Tab};
    let (mut h, root, nb, sheet) = plot_page("plotbad", n0te_core::notebook::Background::Blank, true);
    let before = stored_plots(&root, &nb, &sheet)[0].clone();
    h.message(Message::EditPlot(sheet.clone(), before.id.clone()));
    h.type_text("Schneide(f)");
    h.press(Named::Enter);
    assert!(h.find("So: Schneide(f, g)").is_some(), "the mistake shows under the line");
    assert_eq!(panel(&h).plot.objs.len(), 1);
    // OK waits while the line has a mistake.
    let ok = h.find("OK").unwrap();
    h.click(ok.center());
    assert!(h.app.plot_edit.is_some(), "OK doesn't close it");
    assert_eq!(stored_plots(&root, &nb, &sheet)[0], before, "nothing stored");
    h.message(Message::Plot(Msg::Input(String::new())));
    assert!(h.find("×").is_none(), "no × while nothing is selected");
    // A click on a row: its definition to edit, the cursor in it; Enter takes it.
    let row = h.find("f(x) = 2").expect("the row");
    h.click(row.center());
    assert!(h.find("×").is_some(), "the selected row can be deleted");
    let e = panel(&h);
    assert_eq!(e.editing.as_ref().map(|r| r.text.as_str()), Some("f(x) = 2"));
    assert_eq!(h.find(iced_test::selector::is_focused()), h.bounds_of(n0te_desktop::plots::edit_id()));
    h.message(Message::Plot(Msg::EditText("f(x) = x - 1".into())));
    h.press(Named::Enter);
    assert!(panel(&h).editing.is_none());
    assert!(h.find("f(x) = x − 1").is_some(), "listed as GeoGebra lists it");
    // A range that isn't one: said on the Grafik side, OK waits.
    h.message(Message::Plot(Msg::Tab(Tab::Graphics)));
    h.message(Message::Plot(Msg::Range(1, "-7".into())));
    assert!(h.find("x bis muss größer sein als x von").is_some());
    h.message(Message::Plot(Msg::Ok));
    assert!(h.app.plot_edit.is_some());
    // Fixed (German comma): stored in one go.
    h.message(Message::Plot(Msg::Range(1, "7,5".into())));
    h.message(Message::Plot(Msg::Grid(true)));
    h.message(Message::Plot(Msg::Ok));
    assert!(h.app.plot_edit.is_none());
    let p = stored_plots(&root, &nb, &sheet)[0].clone();
    assert_eq!((p.objs[0].def.as_str(), p.x_max, p.grid), ("f(x) = x - 1", 7.5, true));
    assert_eq!(n0te_core::plot::Plot { objs: before.objs.clone(), x_max: before.x_max, grid: before.grid, ..p.clone() }, before, "nothing else changed");
    // Esc from the input line cancels.
    h.message(Message::EditPlot(sheet.clone(), p.id.clone()));
    h.type_text("x^3");
    h.press(Named::Enter);
    assert_eq!(panel(&h).plot.objs.len(), 2);
    h.press(Named::Escape);
    assert!(h.app.plot_edit.is_none(), "Esc closed it");
    assert_eq!(stored_plots(&root, &nb, &sheet)[0], p, "unchanged");
    // Esc in a row leaves the row only.
    h.message(Message::EditPlot(sheet.clone(), p.id.clone()));
    let row = h.find("f(x) = x − 1").unwrap();
    h.click(row.center());
    h.message(Message::Plot(Msg::EditText("f(x) = x".into())));
    h.press(Named::Escape);
    assert!(h.app.plot_edit.is_some() && panel(&h).editing.is_none(), "the row is left, the panel stays");
    assert_eq!(panel(&h).plot.objs[0].def, "f(x) = x - 1", "what was typed in it is forgotten");
    // Löschen removes the plot.
    h.message(Message::Plot(Msg::Delete));
    assert!(h.app.plot_edit.is_none() && stored_plots(&root, &nb, &sheet).is_empty());
}

#[test]
fn inserting_from_the_palette_puts_an_empty_construction_on_the_squares() {
    use iced::keyboard::key::Named;
    let (mut h, root, nb, sheet) = plot_page("plotinsert", n0te_core::notebook::Background::Grid, false);
    h.message(Message::OpenPalette);
    h.type_text("koordinaten");
    h.message(Message::PaletteRun(None));
    let plots = stored_plots(&root, &nb, &sheet);
    assert_eq!(plots.len(), 1, "stored at once");
    let p = &plots[0];
    assert_eq!((p.w, p.h), (12.0 * 17.0, 8.0 * 17.0), "12 × 8 squares");
    assert_eq!((p.x % 17.0, p.y % 17.0), (0.0, 0.0), "on the squares: {p:?}");
    assert!(p.x >= 0.0 && p.y >= 0.0 && p.x + p.w <= 595.0 && p.y + p.h <= 842.0);
    assert_eq!((p.x_min, p.x_max, p.y_min, p.y_max), (-6.0, 6.0, -4.0, 4.0), "a square is the unit");
    assert_eq!((p.color, p.width), (0xFF20_2428, 1.2));
    assert!(p.objs.is_empty(), "an empty construction");
    // In the middle of the view, as far as the page goes (the view shows more than the page).
    let (c, page) = (open(&h).camera, open(&h).pages.pages[0].rect());
    let mid = (c.x + c.viewport.width / c.zoom / 2.0 - page.x0, c.y + c.viewport.height / c.zoom / 2.0 - page.y0);
    let want = ((mid.0 - p.w / 2.0).clamp(0.0, 595.0 - p.w), (mid.1 - p.h / 2.0).clamp(0.0, 842.0 - p.h));
    assert!((p.x - want.0).abs() <= 17.0 && (p.y - want.1).abs() <= 17.0, "{p:?} around {mid:?}");
    // Its panel is open with the cursor in the input line.
    assert!(panel(&h).plot.objs.is_empty());
    assert_eq!(h.find(iced_test::selector::is_focused()), h.bounds_of(n0te_desktop::plots::input_id()));
    assert!(h.find("Noch leer. Unten eingeben, z. B. f(x) = x^2 oder A = (1|2), und Enter.").is_some());
    h.type_text("sin(x)");
    h.press(Named::Enter);
    h.press(Named::Enter);
    assert_eq!(defs(&panel(&h).plot), vec!["f = sin(x)"], "Enter on an empty line adds nothing");
    // A command button: the command in the line, the cursor between its brackets.
    let tangent = h.find(n0te_desktop::theme::cased("Tangente").as_str()).expect("the Tangente button");
    h.click(tangent.center());
    assert_eq!(panel(&h).input, "Tangente()");
    assert_eq!(panel(&h).hint, Some(n0te_desktop::plots::QUICK[6].2), "the help line says how it goes");
    h.type_text("0, f");
    h.press(Named::Enter);
    assert_eq!(defs(&panel(&h).plot), vec!["f = sin(x)", "g = Tangente(0, f)"]);
    h.frame();
    assert!(h.find("g: y = x").is_some());
    let ok = h.find("OK").unwrap();
    h.click(ok.center());
    assert!(h.app.plot_edit.is_none());
    assert_eq!(defs(&stored_plots(&root, &nb, &sheet)[0]), vec!["f = sin(x)", "g = Tangente(0, f)"]);
}

#[test]
fn typing_a_command_suggests_it_tab_takes_it_and_esc_hides_it() {
    use iced::keyboard::key::Named;
    let (mut h, root, nb, sheet) = plot_page("plotsuggest", n0te_core::notebook::Background::Blank, true);
    let id = stored_plots(&root, &nb, &sheet)[0].id.clone();
    h.message(Message::EditPlot(sheet.clone(), id));
    let names = |h: &Harness| panel(h).suggestions().iter().map(|s| s.name).collect::<Vec<_>>();
    let input = |h: &mut Harness| h.bounds_of(n0te_desktop::plots::input_id());
    h.type_text("x^2");
    h.press(Named::Enter);
    // Two letters of a command: the commands that fit, under the line in place of the buttons.
    h.type_text("S = Sch");
    assert_eq!(names(&h), vec!["Schneide", "Schieberegler"]);
    assert!(h.find("Schneide").is_some() && h.find("die Schnittpunkte").is_some(), "shown with what they make");
    assert!(h.find(n0te_desktop::theme::cased("Punkt").as_str()).is_none(), "the buttons make room");
    // Tab takes the first: its usage with the example arguments selected, typing replaces them.
    h.press(Named::Tab);
    assert_eq!(panel(&h).input, "S = Schneide(f, g)");
    assert_eq!(h.find(iced_test::selector::is_focused()), input(&mut h), "the cursor stays in the line");
    h.type_text("g, f");
    assert_eq!(panel(&h).input, "S = Schneide(g, f)");
    assert!(names(&h).is_empty());
    h.press(Named::Enter);
    let d = defs(&panel(&h).plot);
    assert_eq!(&d[2..], ["S_1 = Schneide(g, f, 1)", "S_2 = Schneide(g, f, 2)"], "Enter adds it");
    // In the middle of the line: the word at the cursor; a click takes a suggestion.
    h.type_text("Tangente()");
    h.press(Named::ArrowLeft);
    h.type_text("Ab");
    assert_eq!((panel(&h).input.as_str(), names(&h)), ("Tangente(Ab)", vec!["Ableitung", "Abstand"]));
    let derivative = h.find("Ableitung").expect("the suggestion");
    h.click(derivative.center());
    assert_eq!(panel(&h).input, "Tangente(Ableitung(f))");
    h.type_text("g");
    assert_eq!(panel(&h).input, "Tangente(Ableitung(g))", "the cursor is back in the line, f selected");
    // Esc hides them first (the line keeps the cursor and what it says), then closes the panel.
    h.message(Message::Plot(n0te_desktop::plots::Msg::Input(String::new())));
    h.type_text("Abs");
    assert_eq!(names(&h), vec!["Abstand"]);
    h.press(Named::Escape);
    assert!(h.app.plot_edit.is_some() && names(&h).is_empty(), "Esc hides the suggestions");
    assert_eq!(panel(&h).input, "Abs");
    assert_eq!(h.find(iced_test::selector::is_focused()), input(&mut h));
    assert!(h.find(n0te_desktop::theme::cased("Punkt").as_str()).is_some(), "the buttons are back");
    h.press(Named::Escape);
    assert!(h.app.plot_edit.is_none(), "then Esc closes the panel");
    assert_eq!(stored_plots(&root, &nb, &sheet)[0].objs.len(), 1, "nothing stored");
}

#[test]
fn ansicht_zuruecksetzen_brings_the_ranges_back() {
    use n0te_desktop::plots::{Msg, Tab};
    let (mut h, root, nb, sheet) = plot_page("plotreset", n0te_core::notebook::Background::Blank, true);
    let before = stored_plots(&root, &nb, &sheet)[0].clone();
    h.message(Message::EditPlot(sheet.clone(), before.id.clone()));
    h.message(Message::Plot(Msg::Tab(Tab::Graphics)));
    let label = n0te_desktop::theme::cased("Ansicht zurücksetzen");
    assert!(h.find(label.as_str()).is_none(), "nothing to reset yet");
    h.message(Message::Plot(Msg::Range(0, "-20".into())));
    h.message(Message::Plot(Msg::EqualUnits));
    let p = &panel(&h).plot;
    assert!(p.x_min == -20.0 && p.y_max != before.y_max, "{p:?}");
    let reset = h.find(label.as_str()).expect("the button, now that the view changed");
    h.click(reset.center());
    let p = &panel(&h).plot;
    assert_eq!((p.x_min, p.x_max, p.y_min, p.y_max), (before.x_min, before.x_max, before.y_min, before.y_max));
    assert_eq!(panel(&h).ranges.iter().map(|f| f.text.as_str()).collect::<Vec<_>>(), vec!["-6", "6", "-4", "4"]);
    assert!(h.find(label.as_str()).is_none(), "and goes");
    h.message(Message::Plot(Msg::Ok));
    assert!(h.app.plot_edit.is_none());
    assert_eq!(stored_plots(&root, &nb, &sheet)[0], before, "nothing changed");
}

#[test]
fn an_axis_dragged_with_the_mouse_stretches_alone_and_new_kinds_show() {
    use n0te_desktop::plots::Msg;
    let (mut h, root, nb, sheet) = plot_page("plotaxis", n0te_core::notebook::Background::Blank, true);
    let id = stored_plots(&root, &nb, &sheet)[0].id.clone();
    h.message(Message::EditPlot(sheet.clone(), id));
    for line in ["g(x) = x^2 / 3, -2 ≤ x < 1", "r = 1 + cos θ", "a = 3b", "B = (1/3, 2/3)"] {
        h.message(Message::Plot(Msg::Input(line.into())));
        h.message(Message::Plot(Msg::InputSubmit));
        assert!(panel(&h).input_error.is_none(), "{line}: {:?}", panel(&h).input_error);
    }
    // g labelled with its formula: x²/3 written stacked on the graph.
    let g = panel(&h).plot.objs.iter().find(|o| o.name() == "g").unwrap().id.clone();
    h.message(Message::Plot(Msg::Pick(g)));
    h.message(Message::Plot(Msg::Label(n0te_core::plot::LabelMode::NameValue)));
    h.events(&[]);
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("graph-panel.png"));
    }
    // The 4 on the x axis (nothing else there), grabbed in the preview and pulled to where the 2 was.
    let before = panel(&h).plot.clone();
    let area = h.bounds_of(n0te_desktop::plots::preview_id()).expect("the preview").shrink(1.0);
    let (o, k) = n0te_desktop::plots::preview_fit(&before, area.size()).expect("drawn");
    let at = |x: f64, y: f64| {
        let (px, py) = before.to_page(x, y);
        Point::new(area.x + o.x + px * k, area.y + o.y + py * k)
    };
    h.press_at(at(4.0, 0.0));
    h.move_to(at(3.0, 0.0));
    h.move_to(at(2.0, 0.0));
    h.release();
    let p = &panel(&h).plot;
    assert!((p.x_max - 2.0 * before.x_max).abs() < 0.05 && (p.x_min - 2.0 * before.x_min).abs() < 0.05, "{} … {}", p.x_min, p.x_max);
    assert_eq!((p.y_min, p.y_max), (before.y_min, before.y_max), "y stays");
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("graph-panel-stretched.png"));
    }
    drop(h);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_pdf_export_has_the_plot_as_ink() {
    let (mut h, root, _nb, _sheet) = plot_page("plotpdf", n0te_core::notebook::Background::Blank, true);
    let pdf = h.app.pdf.clone().expect("pdfium (third_party/pdfium) for the PDF tests");
    h.app.export_dir = root.join("out");
    h.message(Message::Export(n0te_desktop::app::ExportWhat::Current));
    let bytes = std::fs::read(h.app.last_export.clone().expect("exported")).unwrap();
    // The page rendered 1 px per point: the curve along y 240, from x 100 to 340.
    let page = pdf.worker.call(10, move |docs| docs.engine().open(bytes).and_then(|d| d.render_page(0, 595))).unwrap().unwrap();
    let px = |x: u32, y: u32| {
        let i = ((y * page.width + x) * 4) as usize;
        &page.data[i..i + 4]
    };
    let band = (120..320).flat_map(|x| (236..245).map(move |y| (x, y))).filter(|&(x, y)| is_curve(px(x, y))).count();
    assert!(band > 400, "the curve is in the PDF: {band} green pixels");
    assert!(!is_curve(px(200, 300)) && !is_curve(px(450, 240)));
}

/// Stores `p` on the sheet as the tablet would and lets the app know.
fn store_plot_from_tablet(h: &mut Harness, root: &std::path::Path, nb: &str, sheet: &str, p: &n0te_core::plot::Plot) {
    let lib = Library::open(root).unwrap();
    let s = lib.load_sheet(nb, sheet).unwrap();
    s.set_plot(p).unwrap();
    lib.save_sheet(nb, sheet, &s).unwrap();
    h.message(Message::Live(n0te_desktop::live::LiveEvent::Changed { notebook: nb.to_string(), index: false, sheets: vec![sheet.to_string()] }));
}

/// A construction as the tablet makes it (with the core's `add`): a slider, a function with a
/// point on it and its tangent there, a triangle with its circumcircle, styles set by hand.
fn tablet_construction(mut p: n0te_core::plot::Plot) -> n0te_core::plot::Plot {
    use n0te_core::plot::{LabelMode, LineStyle, MARK_EXTREMA};
    p.objs.clear();
    for s in ["a = Schieberegler(-1, 2, 0.1)", "f(x) = 0.5x^2 - 2", "T = Punkt(f, a)", "Tangente(T, f)", "A = (-2, -1)", "B = (3, -1)", "C = (0.5, 2.5)", "Vieleck(A, B, C)", "Kreis(A, B, C)", "M = Mittelpunkt(c)"] {
        p = p.add(s).unwrap();
    }
    let pi = std::f64::consts::PI;
    (p.x_min, p.x_max) = (-pi, 1.5 * pi);
    p.pi = true;
    p.x_name = "t".into();
    p.objs[1].style.special = MARK_EXTREMA;
    p.objs[1].style.coords = true;
    p.objs[3].style.line = LineStyle::Dashed;
    p.objs[8].style.label = LabelMode::Caption;
    p.objs[8].style.caption = "Umkreis".into();
    p.objs[9].style.aux = true;
    p
}

#[test]
fn ok_alone_keeps_a_construction_from_the_tablet_and_what_the_panel_changes_is_stored() {
    use n0te_core::plot::PALETTE;
    use n0te_desktop::plots::Msg;
    let (mut h, root, nb, sheet) = plot_page("plotkeep", n0te_core::notebook::Background::Blank, true);
    let p = tablet_construction(stored_plots(&root, &nb, &sheet)[0].clone());
    store_plot_from_tablet(&mut h, &root, &nb, &sheet, &p);
    assert_eq!(stored_plots(&root, &nb, &sheet)[0], p);
    // Opened (every row drawn, helpers last) and OK: the same plot.
    h.message(Message::EditPlot(sheet.clone(), p.id.clone()));
    h.frame();
    for row in ["a = 1", "f(x) = 0,5x² − 2", "T = (1 | −1,5)", "g: y = x − 2,5", "vieleck1 = 8,75", "c: (x − 0,5)² + (y + ¹⁄₇)² = 6,98", "M = (0,5 | −¹⁄₇)"] {
        assert!(h.find(row).is_some(), "{row} is listed");
    }
    assert!(h.find(n0te_desktop::theme::cased("Hilfsobjekte").as_str()).is_some());
    let ok = h.find("OK").expect("the OK button");
    h.click(ok.center());
    assert!(h.app.plot_edit.is_none());
    assert_eq!(stored_plots(&root, &nb, &sheet)[0], p, "nothing is lost");
    // The slider dragged, f hidden by its dot, the tangent recoloured: stored in one go.
    h.message(Message::EditPlot(sheet.clone(), p.id.clone()));
    h.frame();
    let (a, f, g) = (p.objs[0].id.clone(), p.objs[1].id.clone(), p.objs[3].id.clone());
    let track = h.bounds_of(n0te_desktop::plots::slider_id(&a)).expect("a's slider");
    h.click(Point::new(track.x + track.width * 0.9, track.center_y()));
    let now = panel(&h).plot.objs[0].def.clone();
    assert!(now != "a = 1" && now.trim_start_matches("a = ").parse::<f64>().unwrap() > 1.5, "dragged to the right: {now}");
    let dot = h.bounds_of(n0te_desktop::plots::dot_id(&f)).expect("f's dot");
    h.click(dot.center());
    assert!(!panel(&h).plot.objs[1].style.visible, "hidden");
    h.message(Message::Plot(Msg::Pick(g.clone())));
    h.message(Message::Plot(Msg::Color(PALETTE[4])));
    let ok = h.find("OK").unwrap();
    h.click(ok.center());
    assert!(h.app.plot_edit.is_none());
    let got = stored_plots(&root, &nb, &sheet)[0].clone();
    let mut want = p.clone();
    want.objs[0].def = now;
    want.objs[1].style.visible = false;
    want.objs[3].style.color = PALETTE[4];
    assert_eq!(got, want);
    // Abbrechen keeps what is stored.
    h.message(Message::EditPlot(sheet.clone(), p.id.clone()));
    h.message(Message::Plot(Msg::Remove(p.objs[4].id.clone())));
    h.message(Message::Plot(Msg::Cancel));
    assert!(h.app.plot_edit.is_none());
    assert_eq!(stored_plots(&root, &nb, &sheet)[0], want);
}

#[test]
fn a_function_of_a_plot_is_found_listed_with_the_plot_icon_and_shown() {
    use n0te_core::search::HitKind;
    use n0te_desktop::plots::Msg;
    use n0te_desktop::sidebar;
    let (mut h, root, nb, sheet) = plot_page("plotsearch", n0te_core::notebook::Background::Blank, true);
    let id = stored_plots(&root, &nb, &sheet)[0].id.clone();
    h.message(Message::EditPlot(sheet.clone(), id));
    let f = h.app.plot_edit.as_ref().unwrap().plot.objs[0].id.clone();
    h.message(Message::Plot(Msg::Edit(f)));
    h.message(Message::Plot(Msg::EditText("f(x) = 2sin x".into())));
    h.message(Message::Plot(Msg::Ok));
    assert!(h.app.plot_edit.is_none());
    // Zoomed in on the page's corner: showing the plot moves the view.
    let c = open(&h).camera;
    let page = open(&h).pages.pages[0].rect();
    h.message(Message::Camera(n0te_desktop::pages::Camera { x: page.x0, y: page.y0 + 500.0, zoom: 3.0, ..c }));
    // The outline (put away to look at the page) back, for the search.
    h.message(Message::ToggleSidebar);
    h.message(Message::SearchQuery("sin".into()));
    let hits: Vec<(HitKind, String, [f32; 4])> = open(&h).search.hits().map(|(_, h)| (h.kind, h.text.clone(), [h.x0, h.y0, h.x1, h.y1])).collect();
    assert_eq!(hits, vec![(HitKind::Plot, "f(x) = 2sin x".to_string(), [100.0, 200.0, 340.0, 360.0])], "the plot's box");
    assert_eq!(sidebar::glyph_of(HitKind::Plot), sidebar::PLOT);
    assert!([HitKind::Ink, HitKind::Text, HitKind::Heading, HitKind::Pdf].iter().all(|&k| sidebar::glyph_of(k) != sidebar::PLOT));
    // Its row: the icon is the pair of axes (an L: down the left, along the bottom) with a curve.
    let row = h.bounds_of(sidebar::hit_id(0)).expect("its row");
    let (rgba, _) = h.frame_rgba();
    let px = |x: f32, y: f32| {
        let i = ((y as usize) * 1600 + x as usize) * 4;
        [rgba[i] as i32, rgba[i + 1] as i32, rgba[i + 2] as i32]
    };
    let bg = px(row.x + 30.0, row.y + 4.0);
    let (ix, iy) = (row.x + 38.0, row.y + 7.0);
    let inked = |x: f32, y: f32| px(ix + x, iy + y).iter().zip(bg).map(|(a, b)| (a - b).abs()).sum::<i32>() > 60;
    let left = (2..12).filter(|&y| (1..4).any(|x| inked(x as f32, y as f32))).count();
    let bottom = (4..12).filter(|&x| (10..13).any(|y| inked(x as f32, y as f32))).count();
    let corner = (8..13).flat_map(|x| (1..5).map(move |y| (x, y))).filter(|&(x, y)| inked(x as f32, y as f32)).count();
    assert!(left >= 7 && bottom >= 6, "an L of axes: {left} {bottom}");
    assert!(corner >= 2, "the curve up to the right: {corner}");
    // A click shows the plot in the middle, lit up.
    h.click(row.center());
    let o = open(&h);
    let flash = o.pages.flash.clone().expect("lit up");
    assert_eq!((flash.sheet_id.as_str(), [flash.rect.x0, flash.rect.y0, flash.rect.x1, flash.rect.y1]), (sheet.as_str(), [100.0, 200.0, 340.0, 360.0]));
    let c = o.camera;
    let middle = (c.x + c.viewport.width / c.zoom / 2.0 - page.x0, c.y + c.viewport.height / c.zoom / 2.0 - page.y0);
    assert!((middle.0 - 220.0).abs() < 0.5 && (middle.1 - 280.0).abs() < 0.5, "{middle:?}");
}

// --- organising the library ------------------------------------------------------------------

/// A library filed like the tablet files it: two notebooks in Uni/WS26 (one pinned), one in
/// Uni/SS25, one at the top; tags. Returns the harness on the library and the ids by title.
fn organised(tag: &str) -> (Harness, std::path::PathBuf, std::collections::HashMap<&'static str, String>) {
    let (mut h, root, ids) = organised_start(tag);
    h.message(Message::Shelf(n0te_desktop::shelf::Msg::Pick(n0te_desktop::shelf::Pick::All)));
    (h, root, ids)
}

/// The same library, on the start.
fn organised_start(tag: &str) -> (Harness, std::path::PathBuf, std::collections::HashMap<&'static str, String>) {
    let root = temp_root(tag);
    let lib = Library::open(&root).unwrap();
    let mut ids = std::collections::HashMap::new();
    for (title, folder, tags, pinned) in [
        ("Analysis", "Uni/WS26", &["Mathe"][..], false),
        ("Algebra", "Uni/WS26", &["Mathe", "Prüfung"][..], true),
        ("Physik", "Uni/SS25", &[][..], false),
        ("Ideen", "", &["Privat"][..], false),
    ] {
        let nb = lib.create_notebook(title).unwrap();
        nb.set_folder(folder).unwrap();
        nb.set_tags(&tags.iter().map(|t| t.to_string()).collect::<Vec<_>>()).unwrap();
        nb.set_pinned(pinned).unwrap();
        lib.save_notebook(&nb).unwrap();
        ids.insert(title, nb.id());
    }
    let h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).expect("tiny-skia renderer");
    assert_eq!(h.app.entries.len(), 4);
    assert_eq!(h.app.shelf.pick, n0te_desktop::shelf::Pick::Home, "the library starts at the start");
    (h, root, ids)
}

/// A notebook as stored: (title, folder, tags, pinned).
fn filed(root: &std::path::Path, id: &str) -> (String, String, Vec<String>, bool) {
    let nb = Library::open(root).unwrap().load_notebook(id).unwrap();
    (nb.title(), nb.folder(), nb.tags(), nb.pinned())
}

/// Clicks the middle of the widget with `id`.
fn click_on(h: &mut Harness, id: iced::widget::Id) {
    let b = h.bounds_of(id.clone()).unwrap_or_else(|| panic!("{id:?} shown"));
    h.click(b.center());
}

fn key(h: &Harness, k: Named) -> Message {
    match h.key_event(iced::keyboard::Key::Named(k), None)[0].clone() {
        iced::Event::Keyboard(e) => Message::Key(e),
        _ => unreachable!(),
    }
}

#[test]
fn the_sidebar_picks_a_folder_a_tag_or_the_pinned_ones_and_the_search_filters() {
    use n0te_desktop::shelf::{self, Pick};
    let (mut h, _root, ids) = organised("sidebar");
    let card = |h: &mut Harness, t: &str| h.bounds_of(shelf::card_id(&ids[t]));
    for t in ["Analysis", "Algebra", "Physik", "Ideen"] {
        assert!(card(&mut h, t).is_some(), "all notebooks at first: {t}");
    }
    // Pinned first.
    assert!(card(&mut h, "Algebra").unwrap().x < card(&mut h, "Analysis").unwrap().x);
    // A folder: its subfolders as tiles, only what lies right in it as cards.
    let uni = h.bounds_of(shelf::folder_id("Uni")).expect("Uni in the sidebar");
    h.click(uni.center());
    assert_eq!(h.app.shelf.pick, Pick::Folder("Uni".into()));
    assert!(h.bounds_of(shelf::tile_id("Uni/WS26")).is_some() && h.bounds_of(shelf::tile_id("Uni/SS25")).is_some());
    assert!(card(&mut h, "Ideen").is_none() && card(&mut h, "Analysis").is_none());
    assert!(h.bounds_of(shelf::crumb_id("")).is_some(), "the way back: Start › Uni");
    let tile = h.bounds_of(shelf::tile_id("Uni/WS26")).unwrap();
    h.click(tile.center());
    assert_eq!(h.app.shelf.pick, Pick::Folder("Uni/WS26".into()));
    assert!(card(&mut h, "Analysis").is_some() && card(&mut h, "Algebra").is_some() && card(&mut h, "Physik").is_none());
    // Back by the way at the top: Start › Uni › WS26.
    click_on(&mut h, shelf::crumb_id("Uni"));
    assert_eq!(h.app.shelf.pick, Pick::Folder("Uni".into()));
    click_on(&mut h, shelf::crumb_id(""));
    assert_eq!(h.app.shelf.pick, Pick::Home);
    // A tag (its colour is the tablet's), the pinned ones.
    let mathe = h.bounds_of(shelf::tag_id("Mathe")).expect("the tag in the sidebar");
    h.click(mathe.center());
    assert_eq!(h.app.shelf.pick, Pick::Tag("Mathe".into()));
    assert!(card(&mut h, "Analysis").is_some() && card(&mut h, "Ideen").is_none());
    let pinned = h.find("Angeheftet").expect("Angeheftet, as one is pinned");
    h.click(pinned.center());
    assert!(card(&mut h, "Algebra").is_some() && card(&mut h, "Analysis").is_none());
    h.message(Message::Shelf(shelf::Msg::Pick(Pick::All)));
    // The search: title, folder and tags, ignoring case; Esc empties it.
    let field = h.bounds_of(shelf::search_id()).expect("the search field");
    h.click(field.center());
    h.type_text("SS25");
    assert_eq!(h.app.shelf.query, "SS25");
    assert!(card(&mut h, "Physik").is_some() && card(&mut h, "Analysis").is_none() && card(&mut h, "Ideen").is_none());
    h.press(Named::Escape);
    assert_eq!(h.app.shelf.query, "");
    assert!(card(&mut h, "Ideen").is_some());
    // Ctrl+F goes to the field.
    let m = ctrl_key(&h, "f");
    h.message(m);
    assert_eq!(h.find(iced_test::selector::is_focused()), Some(field));
    // The arrow before a folder folds it.
    let uni = h.bounds_of(shelf::folder_id("Uni")).unwrap();
    h.click(Point::new(uni.x + 17.0, uni.center_y()));
    assert!(h.app.shelf.folded.contains("Uni"));
    assert!(h.bounds_of(shelf::folder_id("Uni/WS26")).is_none(), "folded away");
    assert_eq!(h.app.shelf.pick, Pick::All, "the arrow doesn't open the folder");
}

#[test]
fn a_right_click_opens_a_small_menu_at_the_pointer_and_its_rows_act() {
    use n0te_desktop::shelf::{self, Action, Target};
    let (mut h, root, ids) = organised("menu");
    let ideen = ids["Ideen"].clone();
    let card = h.bounds_of(shelf::card_id(&ideen)).unwrap();
    let was = card.x;
    let at = Point::new(card.x + 60.0, card.y + 80.0);
    h.right_click(at);
    let menu = h.app.shelf.menu.clone().expect("a menu");
    assert_eq!(menu.target, Target::Notebooks(vec![ideen.clone()]));
    let first = h.bounds_of(shelf::menu_id(Action::Rename)).expect("Umbenennen");
    assert!((first.x - at.x).abs() < 12.0 && (first.y - at.y).abs() < 12.0, "at the pointer: {first:?} {at:?}");
    for a in [Action::Rename, Action::Move, Action::Tags, Action::Pin, Action::Cover, Action::Trash] {
        assert!(h.bounds_of(shelf::menu_id(a)).is_some(), "{a:?}");
    }
    assert!(h.bounds_of(shelf::menu_id(Action::Open)).is_none(), "a click opens it, as on the tablet");
    assert!(h.find("Umbenennen").is_some() && h.find("Löschen").is_some(), "the tablet's short labels, no more");
    // Anheften.
    let pin = h.bounds_of(shelf::menu_id(Action::Pin)).unwrap();
    h.click(pin.center());
    assert!(h.app.shelf.menu.is_none());
    assert!(filed(&root, &ideen).3, "pinned in its document");
    // Pinned ones come first: the card moved.
    let card = h.bounds_of(shelf::card_id(&ideen)).unwrap();
    assert!(card.x < was, "moved to the front");
    let at = Point::new(card.x + 60.0, card.y + 80.0);
    // Umbenennen: the title selected in the field, Enter keeps what is typed.
    h.right_click(at);
    let rename = h.bounds_of(shelf::menu_id(Action::Rename)).unwrap();
    h.click(rename.center());
    assert_eq!(h.find(iced_test::selector::is_focused()), h.bounds_of(shelf::field_id()), "the field has the focus");
    h.type_text("Einfälle");
    h.press(Named::Enter);
    assert!(h.app.shelf.dialog.is_none());
    assert_eq!(filed(&root, &ideen).0, "Einfälle");
    // A click beside the menu only closes it (nothing opens); so does Esc.
    let card = h.bounds_of(shelf::card_id(&ideen)).unwrap();
    let at = Point::new(card.x + 60.0, card.y + 80.0);
    h.right_click(at);
    h.click(Point::new(1500.0, 820.0));
    assert!(h.app.shelf.menu.is_none() && matches!(h.app.screen, Screen::Library));
    h.right_click(at);
    let m = key(&h, Named::Escape);
    h.message(m);
    assert!(h.app.shelf.menu.is_none());
    // Right-clicking another card while a menu is open opens that one's at once.
    h.right_click(at);
    let other = h.bounds_of(shelf::card_id(&ids["Physik"])).unwrap();
    h.right_click(other.center());
    assert_eq!(h.app.shelf.menu.as_ref().map(|m| m.target.clone()), Some(Target::Notebooks(vec![ids["Physik"].clone()])));
    h.message(Message::Shelf(shelf::Msg::CloseMenu));
    // ⋯ on the cover opens the same menu, without opening the notebook: at the card's top right
    // corner, 8 px in and 44 down, as on the tablet.
    click_on(&mut h, shelf::dots_id(&ideen));
    assert_eq!(h.app.shelf.menu.as_ref().map(|m| m.target.clone()), Some(Target::Notebooks(vec![ideen.clone()])));
    assert!(matches!(h.app.screen, Screen::Library));
    let m = h.bounds_of(shelf::menu_card_id()).unwrap();
    assert!((m.x + m.width - (card.x + card.width - 8.0)).abs() < 2.0 && (m.y - (card.y + 44.0)).abs() < 2.0, "anchored: {m:?} {card:?}");
    assert!((m.width - n0te_desktop::ui::COMPACT_W).abs() < 0.5, "the small menus' width: {m:?}");
    // (0.53.0) renaming, pinning, exporting and deleting as icons; no more "Nicht mehr anheften".
    assert!(h.bounds_of(shelf::menu_id(Action::Export)).is_some() && h.find("Nicht mehr anheften").is_none());
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("library-card-menu.png"));
    }
    // Löschen (into the trash): the first click asks, the second does it.
    let trash = h.bounds_of(shelf::menu_id(Action::Trash)).unwrap();
    h.click(trash.center());
    assert!(h.app.shelf.menu.is_some() && h.find("Wirklich löschen?").is_some(), "asks first");
    h.click(trash.center());
    assert!(h.app.shelf.menu.is_none());
    assert!(Library::open(&root).unwrap().is_trashed(&ideen));
    assert!(h.app.entries.iter().all(|e| e.id != ideen));
    assert!(h.app.status.as_deref().is_some_and(|s| s.contains("Papierkorb")));
    // A click on a card opens it.
    let card = h.bounds_of(shelf::card_id(&ids["Physik"])).unwrap();
    h.click(card.center());
    assert!(matches!(&h.app.screen, Screen::Notebook(o) if o.id == ids["Physik"]));
}

#[test]
fn renaming_a_folder_a_new_subfolder_and_dissolving_carry_the_notebooks_along() {
    use n0te_desktop::shelf::{self, Action, Pick};
    let (mut h, root, ids) = organised("folders");
    h.message(Message::Shelf(shelf::Msg::Pick(Pick::Folder("Uni/WS26".into()))));
    // A right click opens the folder's menu (holding it does on the tablet, 0.53.0: no dialog
    // at once); Umbenennen there its small dialog, the name in the field, selected. "Uni"
    // becomes "Studium", everything inside goes along (the folder in view too).
    let uni = h.bounds_of(shelf::folder_id("Uni")).unwrap();
    h.right_click(uni.center());
    assert!(h.bounds_of(shelf::menu_id(Action::Dissolve)).is_some() && h.bounds_of(shelf::menu_id(Action::NewNotebook)).is_some(), "the folder's menu");
    assert!(h.bounds_of(shelf::menu_id(Action::Open)).is_none() && h.app.shelf.dialog.is_none());
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("library-folder-menu.png"));
    }
    click_on(&mut h, shelf::menu_id(Action::Rename));
    assert_eq!(h.find(iced_test::selector::is_focused()), h.bounds_of(shelf::field_id()), "the name to type over");
    h.type_text("Studium");
    h.press(Named::Enter);
    assert_eq!(filed(&root, &ids["Analysis"]).1, "Studium/WS26");
    assert_eq!(filed(&root, &ids["Physik"]).1, "Studium/SS25");
    assert_eq!(filed(&root, &ids["Ideen"]).1, "");
    assert_eq!(h.app.shelf.pick, Pick::Folder("Studium/WS26".into()));
    assert!(h.bounds_of(shelf::folder_id("Uni")).is_none() && h.bounds_of(shelf::folder_id("Studium")).is_some());
    // Neuer Unterordner: empty, so only for now (nothing on disk).
    let ws = h.bounds_of(shelf::folder_id("Studium/WS26")).unwrap();
    h.right_click(ws.center());
    let new = h.bounds_of(shelf::menu_id(Action::NewFolder)).unwrap();
    h.click(new.center());
    h.type_text("Klausuren/2");
    h.press(Named::Enter);
    assert!(h.app.shelf.empty.contains("Studium/WS26/Klausuren 2"), "a / in a name doesn't nest: {:?}", h.app.shelf.empty);
    assert!(h.bounds_of(shelf::folder_id("Studium/WS26/Klausuren 2")).is_some(), "listed in the sidebar");
    assert_eq!(h.app.shelf.pick, Pick::Folder("Studium/WS26/Klausuren 2".into()), "and opened");
    assert!(h.find("Hier ist noch nichts.").is_some());
    // Auflösen asks first; then what was in it moves one level up, the empty subfolder too.
    let ws = h.bounds_of(shelf::folder_id("Studium/WS26")).unwrap();
    h.right_click(ws.center());
    let dissolve = h.bounds_of(shelf::menu_id(Action::Dissolve)).unwrap();
    h.click(dissolve.center());
    assert!(h.find("Wirklich auflösen?").is_some());
    assert_eq!(filed(&root, &ids["Analysis"]).1, "Studium/WS26", "not yet");
    click_on(&mut h, shelf::menu_id(Action::Dissolve));
    assert_eq!(filed(&root, &ids["Analysis"]).1, "Studium");
    assert_eq!(filed(&root, &ids["Algebra"]).1, "Studium");
    assert_eq!(filed(&root, &ids["Physik"]).1, "Studium/SS25");
    assert!(h.app.shelf.empty.contains("Studium/Klausuren 2") && !h.app.shelf.empty.iter().any(|f| f.contains("WS26")));
    assert_eq!(h.app.shelf.pick, Pick::Folder("Studium/Klausuren 2".into()), "the folder in view went along");
    // A new folder at the top ("+" by "Ordner" or "Alle Notizbücher"'s menu).
    let all = h.bounds_of(shelf::folder_id("")).unwrap();
    h.right_click(all.center());
    let new = h.bounds_of(shelf::menu_id(Action::NewFolder)).unwrap();
    h.click(new.center());
    h.type_text("Arbeit");
    h.press(Named::Enter);
    assert!(h.bounds_of(shelf::folder_id("Arbeit")).is_some());
    assert_eq!(h.app.shelf.pick, Pick::Folder("Arbeit".into()));
}

#[test]
fn a_tag_is_renamed_or_taken_off_every_notebook_from_its_menu() {
    use n0te_desktop::shelf::{self, Action, Pick};
    let (mut h, root, ids) = organised("tags");
    let mathe = h.bounds_of(shelf::tag_id("Mathe")).unwrap();
    h.click(mathe.center());
    h.right_click(mathe.center());
    assert!(h.bounds_of(shelf::menu_id(Action::Remove)).is_some() && h.bounds_of(shelf::menu_id(Action::Move)).is_none(), "the tag's menu");
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("library-tag-menu.png"));
    }
    click_on(&mut h, shelf::menu_id(Action::Rename));
    assert_eq!(h.find(iced_test::selector::is_focused()), h.bounds_of(shelf::field_id()), "its name to type over");
    h.type_text("Mathematik");
    h.press(Named::Enter);
    assert_eq!(filed(&root, &ids["Analysis"]).2, vec!["Mathematik".to_string()]);
    assert_eq!(filed(&root, &ids["Algebra"]).2, vec!["Mathematik".to_string(), "Prüfung".to_string()]);
    assert_eq!(h.app.shelf.pick, Pick::Tag("Mathematik".into()), "the tag in view went along");
    // Off every notebook: asks first.
    let row = h.bounds_of(shelf::tag_id("Mathematik")).unwrap();
    h.right_click(row.center());
    click_on(&mut h, shelf::menu_id(Action::Remove));
    assert!(filed(&root, &ids["Analysis"]).2.len() == 1, "not yet");
    click_on(&mut h, shelf::menu_id(Action::Remove));
    assert!(filed(&root, &ids["Analysis"]).2.is_empty());
    assert_eq!(filed(&root, &ids["Algebra"]).2, vec!["Prüfung".to_string()]);
    assert_eq!(h.app.shelf.pick, Pick::Home, "nothing has the tag any more: back to the start");
    assert!(h.bounds_of(shelf::tag_id("Mathematik")).is_none());
}

/// A folder's menu (0.53.0): "Neues Notizbuch hier" opens the new notebook for it; "Löschen"
/// asks, then the folder goes and the notebooks in it (subfolders too) to the trash.
#[test]
fn a_folder_menu_makes_a_notebook_in_it_and_deletes_it_into_the_trash() {
    use n0te_desktop::shelf::{self, Action, Pick};
    let (mut h, root, ids) = organised("folder-delete");
    let uni = h.bounds_of(shelf::folder_id("Uni")).unwrap();
    h.right_click(uni.center());
    click_on(&mut h, shelf::menu_id(Action::NewNotebook));
    assert!(h.app.creating.is_some() && h.app.shelf.new_in == "Uni", "the new notebook, in the folder: {:?}", h.app.shelf.new_in);
    assert!(h.app.shelf.menu.is_none());
    let m = key(&h, Named::Escape);
    h.message(m);
    assert!(h.app.creating.is_none());
    h.message(Message::Shelf(shelf::Msg::Pick(Pick::Folder("Uni/WS26".into()))));
    let ws = h.bounds_of(shelf::folder_id("Uni/WS26")).unwrap();
    h.right_click(ws.center());
    click_on(&mut h, shelf::menu_id(Action::Trash));
    assert!(h.app.shelf.menu.is_some() && h.find("Wirklich löschen?").is_some(), "asks first");
    assert!(!Library::open(&root).unwrap().is_trashed(&ids["Analysis"]), "not yet");
    click_on(&mut h, shelf::menu_id(Action::Trash));
    let lib = Library::open(&root).unwrap();
    assert!(lib.is_trashed(&ids["Analysis"]) && lib.is_trashed(&ids["Algebra"]), "into the trash");
    assert!(!lib.is_trashed(&ids["Physik"]) && !lib.is_trashed(&ids["Ideen"]), "the others stay");
    assert!(h.bounds_of(shelf::folder_id("Uni/WS26")).is_none(), "the folder is gone");
    assert_eq!(h.app.shelf.pick, Pick::Folder("Uni".into()), "its parent shown");
    assert!(h.app.status.as_deref().is_some_and(|s| s.contains("Papierkorb")), "{:?}", h.app.status);
}

/// 1.0 (board r2/Ordner): Verschieben, Tags and Cover are smaller menus in the card's menu, no
/// dialogs. A folder tapped moves it at once, the toast offers "Rückgängig"; "Neuer Ordner" makes
/// one in the folder shown with it inside; the tags' one field searches and makes tags.
#[test]
fn verschieben_tags_and_cover_are_small_menus_that_act_at_once() {
    use n0te_desktop::shelf::{self, Action, Msg, Pick, Sub};
    let (mut h, root, ids) = organised("small-menus");
    let ideen = ids["Ideen"].clone();
    let card = h.bounds_of(shelf::card_id(&ideen)).unwrap();
    h.right_click(card.center());
    let menu = h.bounds_of(shelf::menu_card_id()).unwrap();
    click_on(&mut h, shelf::menu_id(Action::Move));
    assert_eq!(h.app.shelf.menu.as_ref().and_then(|m| m.sub), Some(Sub::Move), "in the menu's place");
    assert!(h.app.shelf.dialog.is_none(), "no window any more");
    let small = h.bounds_of(shelf::menu_card_id()).unwrap();
    assert!((small.x - menu.x).abs() < 1.0 && (small.width - n0te_desktop::ui::COMPACT_W).abs() < 0.5, "where the menu was: {small:?} {menu:?}");
    assert!(h.bounds_of(shelf::pick_id("")).is_some() && h.bounds_of(shelf::move_new_id()).is_some(), "Ohne Ordner … Neuer Ordner");
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("library-move-menu.png"));
    }
    // A folder: moved at once, said with "Rückgängig".
    click_on(&mut h, shelf::pick_id("Uni/SS25"));
    assert!(h.app.shelf.menu.is_none());
    assert_eq!(filed(&root, &ideen).1, "Uni/SS25");
    assert_eq!(h.app.status.as_deref(), Some("„Ideen“ liegt in SS25"));
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("library-moved-toast.png"));
    }
    click_on(&mut h, shelf::undo_id());
    assert_eq!(filed(&root, &ideen).1, "", "back where it was");
    assert!(h.app.status.is_none() && h.bounds_of(shelf::undo_id()).is_none());
    // "Neuer Ordner": one in the folder shown, with the notebook in it, its name in the heading.
    h.message(Message::Shelf(Msg::Pick(Pick::Folder("Uni".into()))));
    h.message(Message::Shelf(Msg::Act(n0te_desktop::shelf::Target::Notebooks(vec![ideen.clone()]), Action::Move)));
    click_on(&mut h, shelf::move_new_id());
    assert_eq!(filed(&root, &ideen).1, "Uni/Neuer Ordner");
    assert_eq!(h.app.shelf.pick, Pick::Folder("Uni/Neuer Ordner".into()));
    h.type_text("Labor");
    h.press(Named::Enter);
    assert_eq!(filed(&root, &ideen).1, "Uni/Labor");
    // At any other folder's row: a new one in that folder, wherever the library is.
    h.message(Message::Shelf(Msg::Pick(Pick::All)));
    h.message(Message::Shelf(Msg::Act(n0te_desktop::shelf::Target::Notebooks(vec![ideen.clone()]), Action::Move)));
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("library-move-menu-in.png"));
    }
    click_on(&mut h, shelf::move_new_in_id("Uni/SS25"));
    assert_eq!(filed(&root, &ideen).1, "Uni/SS25/Neuer Ordner");
    // Tags: the field searches, a tap switches, Enter makes a new one; the menu stays.
    h.message(Message::Shelf(Msg::Pick(Pick::All)));
    let physik = ids["Physik"].clone();
    let card = h.bounds_of(shelf::card_id(&physik)).unwrap();
    h.right_click(card.center());
    click_on(&mut h, shelf::menu_id(Action::Tags));
    assert_eq!(h.find(iced_test::selector::is_focused()), h.bounds_of(shelf::tag_field_id()), "the field has the focus");
    click_on(&mut h, shelf::tag_switch_id("mathe"));
    assert_eq!(filed(&root, &physik).2, vec!["Mathe".to_string()]);
    click_on(&mut h, shelf::tag_switch_id("mathe"));
    assert!(filed(&root, &physik).2.is_empty(), "off again");
    click_on(&mut h, shelf::tag_field_id());
    h.type_text("Klausur");
    assert!(h.bounds_of(shelf::tag_switch_id("mathe")).is_none() && h.bounds_of(shelf::tag_new_id()).is_some(), "only what matches, and „Klausur“ neu");
    h.press(Named::Enter);
    assert_eq!(filed(&root, &physik).2, vec!["Klausur".to_string()]);
    assert!(h.app.shelf.menu.as_ref().is_some_and(|m| m.query.is_empty()), "stays open for more");
    h.type_text("mat");
    assert!(h.bounds_of(shelf::tag_switch_id("mathe")).is_some() && h.bounds_of(shelf::tag_new_id()).is_some(), "Mathe found, „mat“ could be made");
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("library-tags-menu.png"));
    }
    h.press(Named::Escape);
    assert_eq!(filed(&root, &physik).2, vec!["Klausur".to_string()], "only searched");
    assert!(h.app.shelf.menu.is_none(), "Esc in the field closes it");
    assert!(h.bounds_of(shelf::tag_id("Klausur")).is_some(), "a new tag in the sidebar");
    // Cover: colours and kinds change it at once, the menu stays.
    h.right_click(card.center());
    click_on(&mut h, shelf::menu_id(Action::Cover));
    click_on(&mut h, shelf::cover_colour_id("purple"));
    let cover = || Library::open(&root).unwrap().load_notebook(&physik).unwrap().cover();
    assert_eq!(cover(), "purple");
    click_on(&mut h, shelf::cover_kind_id("stripes"));
    assert_eq!(cover(), "stripes:purple");
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("library-cover-menu.png"));
    }
    click_on(&mut h, shelf::cover_kind_id("page"));
    assert_eq!(cover(), "page");
    assert!(h.app.shelf.menu.as_ref().is_some_and(|m| m.sub == Some(Sub::Cover)));
    // ‹ back to the menu.
    h.message(Message::Shelf(Msg::Sub(None)));
    assert!(h.bounds_of(shelf::menu_id(Action::Rename)).is_some());
}

/// Several notebooks at once (1.0): the bar's Verschieben and Tags open their small menus above
/// the bar; tags some of them carry show a dash and a tap gives it to all.
#[test]
fn the_select_bar_moves_and_tags_several_from_small_menus_above_it() {
    use n0te_desktop::shelf::{self, Msg, Sub};
    let (mut h, root, ids) = organised("select-menus");
    let (a, p) = (ids["Analysis"].clone(), ids["Physik"].clone());
    h.message(Message::Shelf(Msg::Select(true)));
    h.message(Message::Shelf(Msg::Tick(a.clone())));
    h.message(Message::Shelf(Msg::Tick(p.clone())));
    let bar = h.bounds_of(shelf::bar_id("tags")).expect("Tags in the bar");
    h.click(bar.center());
    assert_eq!(h.app.shelf.menu.as_ref().and_then(|m| m.sub), Some(Sub::Tags));
    let menu = h.bounds_of(shelf::menu_card_id()).unwrap();
    assert!(menu.y + menu.height <= bar.y, "above the bar: {menu:?} {bar:?}");
    assert!(h.find("–").is_some(), "Mathe: one of them has it");
    click_on(&mut h, shelf::tag_switch_id("mathe"));
    assert_eq!((filed(&root, &a).2, filed(&root, &p).2), (vec!["Mathe".to_string()], vec!["Mathe".to_string()]), "now both");
    h.message(Message::Shelf(Msg::CloseMenu));
    let bar = h.bounds_of(shelf::bar_id("move")).unwrap();
    h.click(bar.center());
    assert_eq!(h.app.shelf.menu.as_ref().and_then(|m| m.sub), Some(Sub::Move));
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("library-select-move.png"));
    }
    click_on(&mut h, shelf::pick_id("Uni"));
    assert_eq!((filed(&root, &a).1, filed(&root, &p).1), ("Uni".to_string(), "Uni".to_string()));
    assert!(h.app.shelf.selected.is_none(), "done selecting after a move");
    assert_eq!(h.app.status.as_deref(), Some("2 Notizbücher liegen in Uni"));
    click_on(&mut h, shelf::undo_id());
    assert_eq!((filed(&root, &a).1, filed(&root, &p).1), ("Uni/WS26".to_string(), "Uni/SS25".to_string()), "each back to its own");
}

#[test]
fn auswaehlen_ticks_cards_and_the_bar_acts_on_all_of_them() {
    use n0te_desktop::shelf::{self, Action, Msg, Target};
    let (mut h, root, ids) = organised("select");
    let (a, p) = (ids["Analysis"].clone(), ids["Physik"].clone());
    h.message(Message::Shelf(Msg::Select(true)));
    for id in [&a, &p] {
        let card = h.bounds_of(shelf::card_id(id)).unwrap();
        h.click(card.center());
    }
    assert!(matches!(h.app.screen, Screen::Library), "a click ticks, doesn't open");
    let picked: Vec<String> = h.app.shelf.selected.clone().unwrap().into_iter().collect();
    assert_eq!(picked.len(), 2);
    // The menu of a ticked card is about all of them.
    let card = h.bounds_of(shelf::card_id(&a)).unwrap();
    h.right_click(card.center());
    assert!(matches!(&h.app.shelf.menu, Some(m) if matches!(&m.target, Target::Notebooks(v) if v.len() == 2)));
    assert!(h.bounds_of(shelf::menu_id(Action::Rename)).is_none(), "nothing for one alone");
    h.message(Message::Shelf(Msg::CloseMenu));
    let both = Target::Notebooks(h.app.entries.iter().filter(|e| e.id == a || e.id == p).map(|e| e.id.clone()).collect());
    h.message(Message::Shelf(Msg::Act(both.clone(), Action::Pin)));
    assert!(filed(&root, &a).3 && filed(&root, &p).3);
    h.message(Message::Shelf(Msg::Act(both.clone(), Action::Tags)));
    let both_ids = vec![a.clone(), p.clone()];
    h.message(Message::Shelf(Msg::TagFlip(both_ids.clone(), "Prüfung".into())));
    h.message(Message::Shelf(Msg::CloseMenu));
    assert_eq!(filed(&root, &a).2, vec!["Mathe".to_string(), "Prüfung".to_string()]);
    assert_eq!(filed(&root, &p).2, vec!["Prüfung".to_string()]);
    h.message(Message::Shelf(Msg::Act(both.clone(), Action::Move)));
    h.message(Message::Shelf(Msg::MoveTo(both_ids, "Uni".into())));
    assert_eq!((filed(&root, &a).1, filed(&root, &p).1), ("Uni".to_string(), "Uni".to_string()));
    assert!(h.app.shelf.selected.is_none(), "done selecting after a move");
    assert!(h.app.shelf.empty.contains("Uni/SS25"), "the folder they left stays for now");
    // Papierkorb for all: asks first.
    h.message(Message::Shelf(Msg::Select(true)));
    h.message(Message::Shelf(Msg::SelectAll));
    assert_eq!(h.app.shelf.selected.as_ref().map(|s| s.len()), Some(4));
    h.message(Message::Shelf(Msg::SelectAll));
    assert_eq!(h.app.shelf.selected.as_ref().map(|s| s.len()), Some(0), "all again: none");
    let ideen = ids["Ideen"].clone();
    h.message(Message::Shelf(Msg::Tick(ideen.clone())));
    h.message(Message::Shelf(Msg::Act(Target::Notebooks(vec![ideen.clone()]), Action::Trash)));
    assert!(!Library::open(&root).unwrap().is_trashed(&ideen));
    h.message(Message::Shelf(Msg::Act(Target::Notebooks(vec![ideen.clone()]), Action::Trash)));
    assert!(Library::open(&root).unwrap().is_trashed(&ideen));
    assert_eq!(h.app.entries.len(), 3);
    // Esc leaves "Auswählen".
    let m = key(&h, Named::Escape);
    h.message(m);
    assert!(h.app.shelf.selected.is_none());
}

#[test]
fn dragging_a_card_onto_a_folder_in_the_sidebar_moves_it_there() {
    use n0te_desktop::shelf;
    let (mut h, root, ids) = organised("drag");
    let ideen = ids["Ideen"].clone();
    let card = h.bounds_of(shelf::card_id(&ideen)).unwrap();
    h.press_at(card.center());
    h.move_to(Point::new(card.center_x() - 30.0, card.center_y()));
    assert!(h.app.shelf.drag.as_ref().is_some_and(|d| d.ids == vec![ideen.clone()]), "a drag past a few pixels");
    let ss25 = h.bounds_of(shelf::folder_id("Uni/SS25")).unwrap();
    h.move_to(Point::new(ss25.x + 50.0, ss25.center_y()));
    assert_eq!(h.app.shelf.drag.as_ref().and_then(|d| d.over.clone()), Some(shelf::Drop::Folder("Uni/SS25".into())));
    h.release();
    assert!(h.app.shelf.drag.is_none());
    assert_eq!(filed(&root, &ideen).1, "Uni/SS25");
    assert!(matches!(h.app.screen, Screen::Library), "dropping doesn't open it");
    // Onto "Alle Notizbücher": back to the top.
    let card = h.bounds_of(shelf::card_id(&ideen)).unwrap();
    h.press_at(card.center());
    h.move_to(Point::new(card.center_x() + 20.0, card.center_y() + 20.0));
    let all = h.bounds_of(shelf::folder_id("")).unwrap();
    h.move_to(all.center());
    h.release();
    assert_eq!(filed(&root, &ideen).1, "");
    // Let go over nothing: nothing moves; a short wiggle is still a click.
    let card = h.bounds_of(shelf::card_id(&ideen)).unwrap();
    h.press_at(card.center());
    h.move_to(Point::new(card.center_x() + 40.0, card.center_y()));
    h.move_to(Point::new(1500.0, 820.0));
    h.release();
    assert_eq!(filed(&root, &ideen).1, "");
    assert!(matches!(h.app.screen, Screen::Library));
    h.press_at(card.center());
    h.move_to(Point::new(card.center_x() + 2.0, card.center_y()));
    h.release();
    assert!(matches!(&h.app.screen, Screen::Notebook(o) if o.id == ideen));
}

#[test]
fn the_start_shows_opened_last_pinned_folders_and_what_lies_in_none() {
    use n0te_desktop::shelf::{self, Pick};
    let (mut h, root, ids) = organised_start("start");
    for t in ["Zuletzt geöffnet", "Angeheftet", "Ordner", "Ohne Ordner"] {
        assert!(h.bounds_of(shelf::section_id(t)).is_some(), "section {t}");
    }
    let top = |h: &mut Harness, id: iced::widget::Id| h.bounds_of(id).map(|b| b.y);
    let (recent, pinned, folders, loose) = (top(&mut h, shelf::section_id("Zuletzt geöffnet")).unwrap(), top(&mut h, shelf::section_id("Angeheftet")).unwrap(), top(&mut h, shelf::section_id("Ordner")).unwrap(), top(&mut h, shelf::section_id("Ohne Ordner")).unwrap());
    assert!(recent < pinned && pinned < folders && folders < loose, "in this order");
    // Every notebook in "Zuletzt geöffnet"; pinned ones and the ones in no folder as cards.
    for t in ["Analysis", "Algebra", "Physik", "Ideen"] {
        assert!(h.bounds_of(shelf::recent_id(&ids[t])).is_some(), "{t} opened lately");
    }
    assert!(h.bounds_of(shelf::card_id(&ids["Algebra"])).is_some_and(|b| b.y > pinned && b.y < folders), "pinned");
    assert!(h.bounds_of(shelf::card_id(&ids["Ideen"])).is_some_and(|b| b.y > loose), "in no folder");
    assert!(h.bounds_of(shelf::card_id(&ids["Analysis"])).is_none(), "in a folder: a click on it away");
    assert!(h.bounds_of(shelf::tile_id("Uni")).is_some() && h.bounds_of(shelf::tile_id("Uni/WS26")).is_none(), "the top folders");
    // Opened last comes first (the settings keep when).
    for t in ["Physik", "Analysis"] {
        h.message(Message::Open(ids[t].clone()));
        h.message(Message::Back);
    }
    assert_eq!(h.app.shelf.pick, Pick::Home, "back at the start");
    let order: Vec<String> = n0te_desktop::library::recent(&h.app).iter().map(|e| e.id.clone()).collect();
    assert_eq!(&order[..2], &[ids["Analysis"].clone(), ids["Physik"].clone()]);
    assert_eq!(h.app.settings.lib_opened.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>(), vec![ids["Analysis"].clone(), ids["Physik"].clone()]);
    let x = |h: &mut Harness, t: &str| h.bounds_of(shelf::recent_id(&ids[t])).unwrap().x;
    assert!(x(&mut h, "Analysis") < x(&mut h, "Physik") && x(&mut h, "Physik") < x(&mut h, "Ideen"));
    // "Neuer Ordner" (the tile after the folders): opens it; the settings keep it while it is
    // empty.
    assert!(h.bounds_of(shelf::new_folder_id()).is_some());
    h.message(Message::Shelf(shelf::Msg::Act(shelf::Target::Folder(String::new()), shelf::Action::NewFolder)));
    h.type_text("Projekte");
    h.press(Named::Enter);
    assert_eq!(h.app.shelf.pick, Pick::Folder("Projekte".into()));
    assert_eq!(h.app.settings.lib_folders, vec!["Projekte".to_string()]);
    h.message(Message::Shelf(shelf::Msg::MoveTo(vec![ids["Ideen"].clone()], "Projekte".into())));
    assert_eq!(filed(&root, &ids["Ideen"]).1, "Projekte");
    assert!(h.app.settings.lib_folders.is_empty(), "a notebook keeps it now");
    // Kept folders come back with the settings.
    let settings = n0te_desktop::settings::Settings { lib_folders: vec!["Archiv/2025".into()], ..Default::default() };
    let mut again = Harness::new(App::with_settings(&root, settings), "tiny-skia", Size::new(1600.0, 900.0), 1.0).unwrap();
    assert!(again.bounds_of(shelf::folder_id("Archiv")).is_some() && again.bounds_of(shelf::tile_id("Archiv")).is_some());
    // Three notebooks or fewer: no "Zuletzt geöffnet".
    let small = temp_root("start-small");
    let lib = Library::open(&small).unwrap();
    for t in ["Eins", "Zwei", "Drei"] {
        lib.create_notebook(t).unwrap();
    }
    let mut few = Harness::new(App::new(&small), "tiny-skia", Size::new(1600.0, 900.0), 1.0).unwrap();
    assert!(few.bounds_of(shelf::section_id("Zuletzt geöffnet")).is_none());
    assert!(few.bounds_of(shelf::section_id("Ohne Ordner")).is_some() && few.bounds_of(shelf::section_id("Angeheftet")).is_none());
}

#[test]
fn list_rows_open_tick_show_the_menu_and_drag_like_cards() {
    use n0te_desktop::shelf::{self, Target};
    let (mut h, root, ids) = organised("list");
    click_on(&mut h, iced::widget::Id::new("list"));
    assert!(h.app.settings.lib_list, "the switch");
    let row = h.bounds_of(shelf::card_id(&ids["Physik"])).expect("a row");
    assert!(row.height < 90.0 && row.width > 800.0, "a row across: {row:?}");
    // A right click: its menu.
    h.right_click(row.center());
    assert_eq!(h.app.shelf.menu.as_ref().map(|m| m.target.clone()), Some(Target::Notebooks(vec![ids["Physik"].clone()])));
    h.message(Message::Shelf(shelf::Msg::CloseMenu));
    // ⋯ at its end, too.
    h.click(Point::new(row.x + row.width - 26.0, row.center_y()));
    assert!(h.app.shelf.menu.is_some() && matches!(h.app.screen, Screen::Library));
    h.message(Message::Shelf(shelf::Msg::CloseMenu));
    // Dragged onto a folder.
    let row = h.bounds_of(shelf::card_id(&ids["Ideen"])).unwrap();
    h.press_at(row.center());
    h.move_to(Point::new(row.center_x() - 40.0, row.center_y()));
    let ws = h.bounds_of(shelf::folder_id("Uni/WS26")).unwrap();
    h.move_to(ws.center());
    h.release();
    assert_eq!(filed(&root, &ids["Ideen"]).1, "Uni/WS26");
    // Ticked in "Auswählen", opened otherwise.
    h.message(Message::Shelf(shelf::Msg::Select(true)));
    let row = h.bounds_of(shelf::card_id(&ids["Physik"])).unwrap();
    h.click(row.center());
    assert!(h.app.shelf.selected.as_ref().is_some_and(|s| s.contains(&ids["Physik"])) && matches!(h.app.screen, Screen::Library));
    h.message(Message::Shelf(shelf::Msg::Select(false)));
    let row = h.bounds_of(shelf::card_id(&ids["Physik"])).unwrap();
    h.click(row.center());
    assert!(matches!(&h.app.screen, Screen::Notebook(o) if o.id == ids["Physik"]));
    h.message(Message::Back);
    click_on(&mut h, iced::widget::Id::new("grid"));
    assert!(!h.app.settings.lib_list);
}

#[test]
fn notebooks_dropped_on_angeheftet_ohne_ordner_or_a_tag() {
    use n0te_desktop::shelf::{self, Action, Msg, Target};
    let (mut h, root, ids) = organised("drops");
    // Nothing pinned: "Angeheftet" shows only while dragging.
    h.message(Message::Shelf(Msg::Act(Target::Notebooks(vec![ids["Algebra"].clone()]), Action::Pin)));
    assert!(!filed(&root, &ids["Algebra"]).3);
    assert!(h.bounds_of(shelf::side_id("pinned")).is_none());
    let drag = |h: &mut Harness, id: &str, onto: iced::widget::Id, check: &dyn Fn(&mut Harness)| {
        let card = h.bounds_of(shelf::card_id(id)).unwrap();
        h.press_at(card.center());
        h.move_to(Point::new(card.center_x() - 30.0, card.center_y()));
        check(h);
        let target = h.bounds_of(onto).expect("the target shows while dragging");
        h.move_to(target.center());
        h.release();
    };
    // In no folder: no "Ohne Ordner" row; onto "Angeheftet": pinned.
    drag(&mut h, &ids["Ideen"], shelf::side_id("pinned"), &|h| assert!(h.bounds_of(shelf::side_id("top")).is_none(), "nothing to take out of a folder"));
    assert!(filed(&root, &ids["Ideen"]).3, "pinned");
    // In a folder: onto "Ohne Ordner": to the top.
    drag(&mut h, &ids["Physik"], shelf::side_id("top"), &|_| {});
    assert_eq!(filed(&root, &ids["Physik"]).1, "");
    assert!(h.bounds_of(shelf::side_id("top")).is_none(), "gone after the drag");
    // Onto a tag: it is added.
    drag(&mut h, &ids["Analysis"], shelf::tag_id("Privat"), &|_| {});
    assert_eq!(filed(&root, &ids["Analysis"]).2, vec!["Mathe".to_string(), "Privat".to_string()]);
}

/// 1.0 (boards r3/Ziehen, r4/Ziehen4): the cover lifts and follows, the folder list stays where
/// it is, the way above the heading ends with the folder shown and grows into big targets while
/// dragging, tiles take notebooks and open when held over, a hint says what letting go does, and
/// a toast with "Rückgängig" follows.
#[test]
fn dragging_lifts_the_cover_onto_tiles_and_the_path_and_the_list_stays_put() {
    use n0te_desktop::shelf::{self, Drop, Msg, Pick};
    let (mut h, root, ids) = organised("drag-path");
    let analysis = ids["Analysis"].clone();
    h.message(Message::Shelf(Msg::Pick(Pick::Folder("Uni/WS26".into()))));
    // The way ends with the folder shown (not a link).
    let small = h.bounds_of(shelf::crumb_id("Uni/WS26")).expect("WS26 at the way's end");
    assert!(small.height < 24.0, "small without a drag: {small:?}");
    let uni_row = h.bounds_of(shelf::folder_id("Uni")).unwrap();
    let card = h.bounds_of(shelf::card_id(&analysis)).unwrap();
    h.press_at(card.center());
    h.move_to(Point::new(card.center_x() - 30.0, card.center_y()));
    assert!(h.app.shelf.drag.is_some());
    assert!(h.bounds_of(shelf::lifted_id()).is_some(), "the cover follows");
    assert_eq!(h.bounds_of(shelf::folder_id("Uni")).map(|b| b.y), Some(uni_row.y), "the folder list doesn't slip");
    let top = h.bounds_of(shelf::side_id("top")).expect("Ohne Ordner while dragging");
    let last_tag = h.bounds_of(shelf::tag_id("Privat")).unwrap();
    assert!(top.y > last_tag.y, "at the sidebar's foot: {top:?} {last_tag:?}");
    let uni = h.bounds_of(shelf::crumb_id("Uni")).expect("Uni on the way");
    assert!(uni.height >= 36.0, "a big target while dragging: {uni:?}");
    h.move_to(uni.center());
    assert_eq!(h.app.shelf.drag.as_ref().and_then(|d| d.over.clone()), Some(Drop::Crumb("Uni".into())));
    assert!(h.find("Loslassen: „Analysis“ kommt in „Uni“").is_some(), "the hint");
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("library-drag-path.png"));
    }
    h.release();
    assert!(h.app.shelf.drag.is_none() && h.bounds_of(shelf::lifted_id()).is_none());
    assert_eq!(filed(&root, &analysis).1, "Uni");
    assert_eq!(h.app.status.as_deref(), Some("„Analysis“ liegt in Uni"));
    assert!(h.bounds_of(shelf::undo_id()).is_some(), "with Rückgängig");
    // Onto a tile; held there a moment it opens, the drag goes on inside.
    h.message(Message::Shelf(Msg::Pick(Pick::Folder("Uni".into()))));
    let card = h.bounds_of(shelf::card_id(&analysis)).expect("in Uni now");
    h.press_at(card.center());
    h.move_to(Point::new(card.center_x() + 20.0, card.center_y() - 20.0));
    let tile = h.bounds_of(shelf::tile_id("Uni/SS25")).unwrap();
    // (How it looks over the tile; the harness runs the moment's wait at once.)
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.app.shelf.drag.as_mut().unwrap().over = Some(Drop::Tile("Uni/SS25".into()));
        h.app.shelf.drag.as_mut().unwrap().at = tile.center();
        h.screenshot(std::path::Path::new(&dir).join("library-drag-tile.png"));
        h.app.shelf.drag.as_mut().unwrap().over = None;
    }
    h.move_to(tile.center());
    assert_eq!(h.app.shelf.pick, Pick::Folder("Uni/SS25".into()), "held over the tile, it opened under the pointer");
    assert!(h.app.shelf.spring.is_none());
    assert!(h.app.shelf.drag.is_some(), "still dragging");
    let start = h.bounds_of(shelf::crumb_id("")).expect("Start on the way");
    h.move_to(start.center());
    assert!(h.find("Loslassen: „Analysis“ kommt in keinen Ordner").is_some());
    h.release();
    assert_eq!(filed(&root, &analysis).1, "", "„Start“: in no folder");
    // Several ticked go together, and come back together.
    h.message(Message::Shelf(Msg::Pick(Pick::All)));
    h.message(Message::Shelf(Msg::Select(true)));
    h.message(Message::Shelf(Msg::Tick(analysis.clone())));
    h.message(Message::Shelf(Msg::Tick(ids["Ideen"].clone())));
    let card = h.bounds_of(shelf::card_id(&analysis)).unwrap();
    h.press_at(card.center());
    h.move_to(Point::new(card.center_x() + 30.0, card.center_y()));
    assert_eq!(h.app.shelf.drag.as_ref().map(|d| d.ids.len()), Some(2));
    let ws = h.bounds_of(shelf::folder_id("Uni/WS26")).unwrap();
    h.move_to(ws.center());
    assert!(h.find("Loslassen: 2 Notizbücher kommen in „WS26“").is_some());
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("library-drag-several.png"));
    }
    h.release();
    assert_eq!((filed(&root, &analysis).1, filed(&root, &ids["Ideen"]).1), ("Uni/WS26".to_string(), "Uni/WS26".to_string()));
    click_on(&mut h, shelf::undo_id());
    assert_eq!((filed(&root, &analysis).1, filed(&root, &ids["Ideen"]).1), (String::new(), String::new()));
}

/// The demo notebook open, with its library root.
fn demo_open(tag: &str) -> (Harness, std::path::PathBuf, String) {
    let root = temp_root(tag);
    let id = demo::save_into(&Library::open(&root).unwrap());
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).expect("tiny-skia renderer");
    h.message(Message::Open(id.clone()));
    h.events(&[]);
    h.events(&[]);
    (h, root, id)
}

fn sheet_nodes(h: &Harness) -> Vec<(String, String, String)> {
    open(h).rows.iter().filter_map(|r| if let OutlineRow::Sheet { node, sheet_id, title, .. } = r { Some((node.clone(), sheet_id.clone(), title.clone())) } else { None }).collect()
}

#[test]
fn outline_pages_are_marked_filtered_renamed_and_deleted_from_their_menu() {
    use n0te_desktop::sidebar::{self, Msg};
    let (mut h, root, nb) = demo_open("outline-menu");
    assert!(h.find("Gliederung").is_some() || h.find("GLIEDERUNG").is_some());
    let pages = sheet_nodes(&h);
    let (first, second) = (pages[0].clone(), pages[1].clone());
    // Merken from the page's right-click menu (0.53.0: the page's menu, at the row): a ribbon,
    // the filter.
    let row = h.bounds_of(sidebar::page_id(&first.0)).expect("its row");
    h.right_click(row.center());
    assert!(h.app.page_panel && h.app.chrome.page_outline && open(&h).outline.menu.is_none(), "the page's menu, from the outline");
    assert_eq!(h.app.page_in_view().map(|p| p.0), Some(first.0.clone()), "about that page");
    assert!(h.find("Merken").is_some() && h.find("Löschen").is_some() && h.find("Verschieben").is_some() && h.find("Papier & Format").is_some());
    assert!(h.bounds_of(sidebar::menu_id("device")).is_none(), "the outline's: Merken instead");
    click_on(&mut h, sidebar::menu_id("mark"));
    assert_eq!(open(&h).marked, vec![first.0.clone()]);
    assert!(h.app.page_panel && h.find("Gemerkt").is_some(), "stays open, says so");
    assert_eq!(Library::open(&root).unwrap().load_notebook(&nb).unwrap().marked(), vec![first.0.clone()], "saved");
    h.message(Message::ShowPage(false));
    h.message(Message::Outline(Msg::OnlyMarked(true)));
    assert!(h.bounds_of(sidebar::page_id(&first.0)).is_some() && h.bounds_of(sidebar::page_id(&second.0)).is_none(), "only the marked page");
    h.message(Message::Outline(Msg::Mark(first.0.clone(), false)));
    assert!(open(&h).marked.is_empty() && !open(&h).outline.only_marked, "nothing marked: all again");
    // Umbenennen: the name selected, Enter keeps what is typed.
    let row = h.bounds_of(sidebar::page_id(&second.0)).unwrap();
    h.right_click(row.center());
    click_on(&mut h, sidebar::menu_id("rename"));
    assert_eq!(h.find(iced_test::selector::is_focused()), h.bounds_of(sidebar::rename_id()));
    h.type_text("Einleitung");
    h.press(Named::Enter);
    assert!(open(&h).outline.renaming.is_none());
    assert_eq!(sheet_nodes(&h)[1].2, "Einleitung");
    assert!(h.find("Einleitung").is_some());
    // Löschen asks once, then deletes; "Rückgängig" brings it back.
    let count = pages.len();
    let row = h.bounds_of(sidebar::page_id(&second.0)).unwrap();
    h.right_click(row.center());
    click_on(&mut h, sidebar::menu_id("delete"));
    assert!(h.find("Wirklich löschen?").is_some() && sheet_nodes(&h).len() == count, "asks first");
    click_on(&mut h, sidebar::menu_id("delete"));
    assert_eq!(sheet_nodes(&h).len(), count - 1);
    assert!(h.app.undo_delete.is_some() && h.app.status.as_deref() == Some("Seite gelöscht"));
    h.message(Message::Outline(Msg::Undo));
    assert_eq!(sheet_nodes(&h).len(), count);
    // A group's menu: rename, a page or a group in it, delete, fold, move (no marking).
    let group = open(&h).rows.iter().find_map(|r| if let OutlineRow::Group { node, .. } = r { Some(node.clone()) } else { None }).unwrap();
    let row = h.bounds_of(sidebar::page_id(&group)).unwrap();
    h.right_click(row.center());
    assert!(!h.app.page_panel && open(&h).outline.menu.is_some());
    assert!(h.bounds_of(sidebar::menu_id("fold")).is_some() && h.bounds_of(sidebar::menu_id("mark")).is_none());
    assert!(h.find("Zuklappen").is_some() || h.find("Aufklappen").is_some());
    assert!(h.bounds_of(sidebar::menu_id("new-page")).is_some() && h.bounds_of(sidebar::menu_id("new-group")).is_some());
    let m = key(&h, Named::Escape);
    h.message(m);
    assert!(open(&h).outline.menu.is_none(), "Esc closes it");
}

#[test]
fn the_outline_footer_adds_pages_and_groups_and_folds_every_group() {
    let (mut h, _root, _nb) = demo_open("outline-foot");
    let mains = |h: &Harness| open(h).pages.mains().len();
    let before = mains(&h);
    click_on(&mut h, iced::widget::Id::new("add-page"));
    assert_eq!(mains(&h), before + 1);
    let o = open(&h);
    assert_eq!(o.pages.current_number(&o.camera), 2, "after the page in view, and shown");
    // A group, named right away.
    click_on(&mut h, iced::widget::Id::new("add-group"));
    assert!(open(&h).outline.renaming.as_ref().is_some_and(|(_, t)| t == "Neue Gruppe"));
    h.type_text("Woche 5");
    h.press(Named::Enter);
    assert!(open(&h).rows.iter().any(|r| matches!(r, OutlineRow::Group { title, .. } if title == "Woche 5")));
    // Every group folded, then open again.
    let groups = |h: &Harness| open(h).rows.iter().filter_map(|r| if let OutlineRow::Group { collapsed, .. } = r { Some(*collapsed) } else { None }).collect::<Vec<_>>();
    click_on(&mut h, iced::widget::Id::new("fold-all"));
    assert!(groups(&h).iter().all(|c| *c), "all folded: {:?}", groups(&h));
    // Open again: the groups shown (inner ones stay folded until they show and are opened).
    let shown: Vec<String> = open(&h).rows.iter().filter_map(|r| if let OutlineRow::Group { node, .. } = r { Some(node.clone()) } else { None }).collect();
    click_on(&mut h, iced::widget::Id::new("fold-all"));
    for g in &shown {
        assert!(open(&h).rows.iter().any(|r| matches!(r, OutlineRow::Group { node, collapsed: false, .. } if node == g)), "{g} open again");
    }
}

#[test]
fn page_pictures_and_the_outline_follows_the_page_in_view() {
    use n0te_desktop::sidebar;
    let (mut h, _root, _nb) = demo_open("outline-pics");
    click_on(&mut h, iced::widget::Id::new("pictures"));
    assert!(h.app.settings.outline_pictures);
    let pages = sheet_nodes(&h);
    // (The cover, then a group: its pages two to a row.)
    let pic = h.bounds_of(sidebar::page_id(&pages[1].0)).expect("a picture");
    assert!(pic.width < 130.0 && pic.height > 120.0, "two to a row, page-shaped: {pic:?}");
    let next = h.bounds_of(sidebar::page_id(&pages[2].0)).unwrap();
    assert!((next.y - pic.y).abs() < 1.0 && next.x > pic.x, "side by side");
    let cover = h.bounds_of(sidebar::page_id(&pages[0].0)).unwrap();
    assert!(cover.y < pic.y - pic.height, "a group's heading starts a new row");
    // Further down the notebook: switching the view brings its page into the list's view; a
    // click a third down the list lands on it.
    let o = open(&h);
    let last = *o.pages.mains().last().unwrap();
    let (sheet, number) = (o.pages.pages[last].placed.sheet_id.clone(), o.pages.pages[last].placed.number);
    let back = o.pages.mains()[11];
    let (back_sheet, back_number) = (o.pages.pages[back].placed.sheet_id.clone(), o.pages.pages[back].placed.number);
    h.message(Message::Jump(back_sheet));
    click_on(&mut h, iced::widget::Id::new("outline-list"));
    assert!(!h.app.settings.outline_pictures);
    let list = h.bounds_of(sidebar::list_id()).expect("the list");
    h.click(Point::new(list.x + 120.0, list.y + list.height / 3.0 + 12.0));
    let o = open(&h);
    assert_eq!(o.pages.current_number(&o.camera), back_number, "the row there is the page in view");
    h.message(Message::Jump(sheet));
    let o = open(&h);
    assert_eq!(o.pages.current_number(&o.camera), number);
}

// --- two notebooks side by side ------------------------------------------------------------------

fn split_of(h: &Harness) -> &n0te_desktop::split::Split {
    match &h.app.screen {
        Screen::Notebook(s) => s,
        Screen::Library => panic!("no notebook open"),
    }
}

/// A message for one pane, as its view sends it.
fn in_pane(key: n0te_desktop::split::PaneKey, m: Message) -> Message {
    Message::Pane(key, Box::new(m))
}

/// A library with the demo notebook and a one-page "Übungen"; the demo open.
fn two_notebooks(tag: &str) -> (Harness, std::path::PathBuf, String, String) {
    let root = temp_root(tag);
    let lib = Library::open(&root).unwrap();
    let demo = demo::save_into(&lib);
    let nb = lib.create_notebook("Übungen").unwrap();
    nb.add_sheet(None, 0, &n0te_core::notebook::SheetSpec::a4(n0te_core::notebook::Background::Grid)).unwrap();
    lib.save_notebook(&nb).unwrap();
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).unwrap();
    h.message(Message::Open(demo.clone()));
    h.events(&[]);
    h.events(&[]);
    (h, root, demo, nb.id())
}

#[test]
fn the_same_notebook_twice_shares_one_document_and_one_undo() {
    use n0te_desktop::sidebar::Msg as Outline;
    use n0te_desktop::split;
    let (mut h, _root, demo, _) = two_notebooks("split-same");
    let o = open(&h);
    let last = *o.pages.mains().last().unwrap();
    let (last_sheet, last_number) = (o.pages.pages[last].placed.sheet_id.clone(), o.pages.pages[last].placed.number);
    h.message(Message::Jump(last_sheet));
    // ⧉ in the toolbar, then "Dieses Notizbuch nochmal": beside it, at the page in view.
    click_on(&mut h, split::button_id());
    assert!(split_of(&h).menu.is_some(), "the menu opened");
    click_on(&mut h, split::menu_id("again"));
    h.events(&[]);
    h.events(&[]);
    let s = split_of(&h);
    assert_eq!(s.panes.len(), 2);
    let (a, b) = (s.panes[0].key, s.panes[1].key);
    assert!(std::rc::Rc::ptr_eq(&s.panes[0].nb, &s.panes[1].nb), "one document");
    assert_eq!((s.active, s.main, s.menu.is_none()), (a, a, true), "the first stays active and ★");
    assert!(s.panes[1].camera.viewport.width > 0.0 && !s.panes[1].sidebar);
    assert_eq!(s.panes[1].pages.current_number(&s.panes[1].camera), last_number, "opened at the page in view");
    // A page added in A shows in B at once.
    let before = s.panes[1].pages.mains().len();
    h.message(Message::Outline(Outline::AddPage));
    let s = split_of(&h);
    assert_eq!((s.panes[0].pages.mains().len(), s.panes[1].pages.mains().len()), (before + 1, before + 1));
    // Deleted from B's outline (its own messages), brought back from the status bar: one
    // history for the notebook.
    let node = s.panes[1].rows.iter().find_map(|r| if let OutlineRow::Sheet { node, .. } = r { Some(node.clone()) } else { None }).unwrap();
    let pages = |h: &Harness| split_of(h).panes.iter().map(|p| p.rows.iter().filter(|r| matches!(r, OutlineRow::Sheet { .. })).count()).collect::<Vec<_>>();
    let n = pages(&h)[0];
    h.message(in_pane(b, Message::Outline(Outline::Delete(node.clone()))));
    h.message(in_pane(b, Message::Outline(Outline::Delete(node.clone()))));
    assert_eq!(pages(&h), vec![n - 1, n - 1], "gone in both panes");
    assert_eq!(h.app.undo_delete.as_deref(), Some(demo.as_str()));
    h.message(Message::Outline(Outline::Undo));
    assert_eq!(pages(&h), vec![n, n], "back in both");
    // A text box written in A shows in B.
    let first = split_of(&h).panes[0].pages.pages[0].placed.sheet_id.clone();
    h.message(Message::NewText(first.clone(), 60.0, 100.0));
    assert!(h.app.editing.as_ref().is_some_and(|e| e.pane == a));
    h.type_text("Satz 4.2");
    h.message(Message::DoneText);
    let p = &split_of(&h).panes[1];
    let r = p.pages.pages[p.pages.page_of_sheet(&first).unwrap()].placed.rect;
    let cam = n0te_desktop::pages::Camera { x: r.x0, y: r.y0, zoom: 1.0, viewport: Size::new(r.width(), r.height()), origin: Point::ORIGIN };
    assert!(p.pages.visible_texts(&cam).iter().any(|(_, _, t)| t.text == "Satz 4.2"), "the box shows in B");
    // Each pane searches on its own.
    h.message(in_pane(b, Message::SearchQuery("Grenzwert".into())));
    let s = split_of(&h);
    assert!(s.panes[1].search.active() && !s.panes[0].search.active());
}

#[test]
fn daneben_oeffnen_puts_the_choice_where_the_window_says() {
    use n0te_desktop::split;
    let (mut h, _root, demo, other) = two_notebooks("beside-window");
    // ⧉: the window in the middle; alone it offers the right first. Links, then "Übungen" from "Alle".
    click_on(&mut h, split::button_id());
    assert_eq!(split_of(&h).menu.as_ref().map(|m| m.slot), Some(1));
    click_on(&mut h, split::menu_id("slot-0"));
    click_on(&mut h, split::menu_id("place-all"));
    click_on(&mut h, split::menu_id(&format!("nb-{other}")));
    h.events(&[]);
    h.events(&[]);
    let s = split_of(&h);
    assert!(s.menu.is_none(), "it closes");
    assert_eq!((s.panes[0].id.as_str(), s.panes[1].id.as_str()), (other.as_str(), demo.as_str()), "on the left");
    assert_eq!(s.active, s.panes[1].key, "the notebook it came from stays active");
    assert_eq!(h.app.settings.beside_slot, 0, "the side is remembered");
    // Two open: it replaces the pane not in use. "Seiten von hier": this notebook there, at page 3.
    click_on(&mut h, split::button_id());
    assert_eq!(split_of(&h).menu.as_ref().map(|m| m.slot), Some(0));
    click_on(&mut h, split::menu_id("tab-pages"));
    let me = &split_of(&h).panes[1];
    let third = me.pages.pages[me.pages.mains()[2]].placed.clone();
    click_on(&mut h, split::menu_id(&format!("page-{}", third.sheet_id)));
    h.events(&[]);
    h.events(&[]);
    let s = split_of(&h);
    assert_eq!((s.panes[0].id.as_str(), s.panes[1].id.as_str()), (demo.as_str(), demo.as_str()), "Übungen gave way");
    assert_eq!(s.panes[0].pages.current_number(&s.panes[0].camera), third.number);
    assert_eq!(h.app.settings.beside_tab, "pages", "the tab is remembered");
}

#[test]
fn a_click_makes_a_pane_active_and_the_star_moves_only_when_clicked() {
    use n0te_desktop::split;
    let (mut h, _root, demo, other) = two_notebooks("split-active");
    h.message(Message::Split(split::Msg::Beside(other.clone(), None)));
    h.events(&[]);
    h.events(&[]);
    let s = split_of(&h);
    let (a, b) = (s.panes[0].key, s.panes[1].key);
    assert_eq!((s.panes[0].id.as_str(), s.panes[1].id.as_str()), (demo.as_str(), other.as_str()));
    // Side by side, half each: B's pages start right of the middle and reach the window's edge.
    let cb = s.panes[1].camera;
    assert!(cb.origin.x > 800.0 && (cb.origin.x + cb.viewport.width - 1600.0).abs() < 1.0, "{cb:?}");
    let za = s.panes[0].camera.zoom;
    // A click on B's page makes it the active one: the toolbar works on it.
    h.click(Point::new(cb.origin.x + cb.viewport.width / 2.0, cb.origin.y + 200.0));
    assert_eq!(split_of(&h).active, b);
    h.message(Message::Zoom(2.0));
    let s = split_of(&h);
    assert_eq!((s.panes[0].camera.zoom, s.panes[1].camera.zoom), (za, 2.0));
    // Page down pages B.
    let m = key(&h, Named::PageDown);
    h.message(m);
    let s = split_of(&h);
    assert_eq!(s.panes[0].pages.current_number(&s.panes[0].camera), 1);
    // ★ stays with A until B's star is clicked.
    assert_eq!(s.main, a);
    click_on(&mut h, split::head_id("main", 1));
    assert_eq!(split_of(&h).main, b);
    // Swapped: each pane keeps its ★ and its being active.
    h.message(Message::Split(split::Msg::Swap));
    let s = split_of(&h);
    assert_eq!((s.panes[0].key, s.panes[1].key, s.main, s.active), (b, a, b, b));
    // B alone (⤢); Esc shows both again, then closes the one beside ★, then the library.
    click_on(&mut h, split::head_id("alone", 0));
    assert_eq!(split_of(&h).maxed, Some(b));
    let esc = key(&h, Named::Escape);
    h.message(esc.clone());
    assert_eq!(split_of(&h).maxed, None);
    h.message(esc.clone());
    let s = split_of(&h);
    assert_eq!((s.panes.len(), s.panes[0].key, s.main, s.active), (1, b, b, b));
    h.message(esc);
    assert!(matches!(h.app.screen, Screen::Library));
}

#[test]
fn the_divider_rests_where_it_is_let_go_and_dragged_to_an_edge_closes_that_pane() {
    use n0te_desktop::split;
    let (mut h, _root, _demo, other) = two_notebooks("split-divider");
    h.message(Message::Split(split::Msg::Beside(other.clone(), None)));
    h.events(&[]);
    let a = split_of(&h).panes[0].key;
    // Dragged left of the middle, let go: it rests right there (any size; it snapped to thirds).
    h.press_at(Point::new(800.0, 450.0));
    h.move_to(Point::new(560.0, 450.0));
    assert!(split_of(&h).dragging.is_some());
    h.release();
    let s = split_of(&h);
    assert_eq!(s.dragging, None);
    assert!((s.fraction - 560.0 / 1600.0).abs() < 0.002, "{}", s.fraction);
    h.events(&[]);
    let cb = split_of(&h).panes[1].camera;
    assert!((cb.origin.x - 563.0).abs() < 1.5, "{cb:?}");
    // A finger drags it too: to a quarter.
    use iced::touch::{Event as T, Finger};
    let cut = (1600.0 * split_of(&h).fraction).floor();
    h.events(&[iced::Event::Touch(T::FingerPressed { id: Finger(4), position: Point::new(cut + 8.0, 450.0) })]);
    h.events(&[iced::Event::Touch(T::FingerMoved { id: Finger(4), position: Point::new(400.0, 450.0) })]);
    h.events(&[iced::Event::Touch(T::FingerLifted { id: Finger(4), position: Point::new(400.0, 450.0) })]);
    assert!((split_of(&h).fraction - 0.25).abs() < 0.002, "{}", split_of(&h).fraction);
    // ✕ on the main pane: the other stays, now ★ and active.
    click_on(&mut h, split::head_id("close", 0));
    let s = split_of(&h);
    let b = s.panes[0].key;
    assert_eq!((s.panes.len(), s.main, s.active), (1, b, b));
    assert!(b != a);
    // Again beside it; dragged to the right edge it says it will close, and that pane goes.
    h.message(Message::Split(split::Msg::Beside(other.clone(), None)));
    h.events(&[]);
    let cut = (1600.0 * split_of(&h).fraction).floor();
    assert_eq!(cut, 400.0, "the divider stays where it was left");
    h.press_at(Point::new(cut, 450.0));
    h.move_to(Point::new(1560.0, 450.0));
    assert!(h.find("Loslassen schließt").is_some() || h.find("LOSLASSEN SCHLIESST").is_some(), "the pane says it closes");
    h.release();
    let s = split_of(&h);
    assert_eq!((s.panes.len(), s.panes[0].key, s.main, s.active), (1, b, b, b));
}

#[test]
fn live_events_reach_every_pane_of_their_notebook_and_the_main_pane_leads() {
    use n0te_desktop::live::LiveEvent;
    use n0te_desktop::split;
    let (mut h, root, demo, other) = two_notebooks("split-live");
    h.message(Message::Split(split::Msg::Again));
    h.events(&[]);
    h.events(&[]);
    let s = split_of(&h);
    let (a, b) = (s.panes[0].key, s.panes[1].key);
    let first = s.panes[0].pages.pages[0].placed.sheet_id.clone();
    let last = *s.panes[1].pages.mains().last().unwrap();
    let last_sheet = s.panes[1].pages.pages[last].placed.sheet_id.clone();
    h.message(in_pane(b, Message::Jump(last_sheet.clone())));
    let before_b = split_of(&h).panes[1].camera;
    // A stroke from the tablet and its frame show in both panes; following moves ★'s only.
    h.app.live_session = Some(n0te_desktop::app::LiveSession { device: "tab".into(), name: "Tablet".into(), follow_them: true, they_follow: false });
    let samples: Vec<u8> = [100.0f32, 600.0, 0.5, 0.0, 140.0, 610.0, 0.5, 8.0].iter().flat_map(|f| f.to_le_bytes()).collect();
    h.message(Message::Live(LiveEvent::Stroke { device: "tab".into(), notebook: demo.clone(), sheet: first.clone(), stroke: 1, brush: (2.0, 0.5, 0xFF111111, 0), samples, done: false }));
    h.message(Message::Live(LiveEvent::Presence { device: "tab".into(), notebook: demo.clone(), sheet: Some(first.clone()), viewport: [100.0, 500.0, 400.0, 700.0], zoom: 2.0, laser: None }));
    settle(&mut h);
    let s = split_of(&h);
    for p in &s.panes {
        assert_eq!((p.pages.live.borrow().len(), p.pages.remote.borrow().len()), (1, 1));
    }
    let ca = s.panes[0].camera;
    assert!((ca.zoom - ca.viewport.width / 300.0).abs() < 0.01, "A (★) follows: {ca:?}");
    assert_eq!(s.panes[1].camera, before_b, "B stays");
    // Where I look in the notebook: one frame, the main pane's; ★ on B, B's.
    assert_eq!(h.app.presence_args(&demo).unwrap()[2], first);
    h.message(Message::Split(split::Msg::Main(b)));
    assert_eq!(h.app.presence_args(&demo).unwrap()[2], last_sheet);
    // Summoned to the first page: the main pane goes there, A stays.
    let ca = split_of(&h).panes[0].camera;
    h.message(Message::Live(LiveEvent::Summoned { device: "owner".into(), notebook: demo.clone(), sheet: first.clone(), viewport: [0.0, 0.0, 300.0, 200.0] }));
    let s = split_of(&h);
    assert_eq!((s.panes[1].pages.current_number(&s.panes[1].camera), s.panes[0].camera), (1, ca));
    // The other notebook into B (from A's ⧉): ★ stays in that place, A speaks for the demo now.
    h.message(Message::Split(split::Msg::Beside(other.clone(), None)));
    let s = split_of(&h);
    let b2 = s.panes[1].key;
    assert_eq!((s.panes[1].id.as_str(), s.main, s.active), (other.as_str(), b2, a));
    assert_eq!(h.app.pane_showing(&demo), Some(a));
    // A change to the other notebook reaches its pane only.
    {
        let lib = Library::open(&root).unwrap();
        let n = lib.load_notebook(&other).unwrap();
        n.add_sheet(None, 1, &n0te_core::notebook::SheetSpec::a4(n0te_core::notebook::Background::Grid)).unwrap();
        lib.save_notebook(&n).unwrap();
    }
    let demo_pages = split_of(&h).panes[0].pages.total_pages;
    h.message(Message::Live(LiveEvent::Changed { notebook: other.clone(), index: true, sheets: vec![] }));
    let s = split_of(&h);
    assert_eq!((s.panes[0].pages.total_pages, s.panes[1].pages.total_pages), (demo_pages, 2));
    // The tablet opens the demo live: it comes into the main pane, sharing A's document.
    h.message(Message::Live(LiveEvent::Open { device: "tab".into(), notebook: demo.clone() }));
    let s = split_of(&h);
    assert_eq!((s.panes[0].id.as_str(), s.panes[1].id.as_str(), s.main), (demo.as_str(), demo.as_str(), s.panes[1].key));
    assert!(std::rc::Rc::ptr_eq(&s.panes[0].nb, &s.panes[1].nb));
}

#[test]
fn a_page_dragged_out_of_the_outline_opens_beside_at_that_page() {
    use n0te_desktop::sidebar;
    let (mut h, _root, demo, _) = two_notebooks("split-drag");
    let o = open(&h);
    let i = o.pages.mains()[2];
    let (node, number) = (o.pages.pages[i].placed.node.clone(), o.pages.pages[i].placed.number);
    let row = h.bounds_of(sidebar::page_id(&node)).expect("its row");
    h.press_at(row.center());
    h.move_to(Point::new(row.center().x + 40.0, row.center().y));
    h.move_to(Point::new(1400.0, 450.0));
    assert!(split_of(&h).drag.is_some(), "dragging");
    assert!(h.find("Daneben öffnen").is_some() || h.find("DANEBEN ÖFFNEN").is_some(), "where it would open");
    h.release();
    h.events(&[]);
    h.events(&[]);
    let s = split_of(&h);
    assert!(s.drag.is_none() && s.panes.len() == 2);
    assert_eq!(s.panes[1].id, demo);
    assert_eq!(s.panes[1].pages.current_number(&s.panes[1].camera), number, "at the page dragged");
    assert_eq!(s.panes[0].pages.current_number(&s.panes[0].camera), 1, "the first pane stays where it was");
}

#[test]
fn an_upright_window_stacks_the_panes() {
    let root = temp_root("split-upright");
    let demo = demo::save_into(&Library::open(&root).unwrap());
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(900.0, 1400.0), 1.0).unwrap();
    h.message(Message::Open(demo));
    h.events(&[]);
    h.message(Message::Split(n0te_desktop::split::Msg::Again));
    h.events(&[]);
    h.events(&[]);
    let s = split_of(&h);
    let (a, b) = (s.panes[0].camera, s.panes[1].camera);
    assert!(b.origin.y >= a.origin.y + a.viewport.height, "one above the other: {a:?} {b:?}");
    assert!((b.viewport.width - 900.0).abs() < 1.0 && b.viewport.height > 500.0, "the lower one gets the whole width: {b:?}");
}

// --- the editor's bar, menus and chips (as on Android) -------------------------------------------

#[test]
fn the_bars_plus_adds_pages_and_its_menus_close_by_a_click_beside_or_esc() {
    use n0te_desktop::editor::{self, Menu};
    let (mut h, _root, _nb) = demo_open("bar-plus");
    let menu = |h: &Harness| h.app.chrome.menu.map(|(m, _)| m);
    // +: a page below the one in view, shown.
    let before = open(&h).pages.mains().len();
    click_on(&mut h, editor::id("add"));
    assert_eq!(menu(&h), Some(Menu::Add));
    // 0.53.0: the page icon on top adds below; "Neue Seite" opens the other pages in its place.
    click_on(&mut h, editor::id("add-pages"));
    assert_eq!(menu(&h), Some(Menu::AddPages));
    let below = h.find(n0te_desktop::i18n::tr("Darunter")).expect("Darunter");
    h.click(below.center());
    assert_eq!((open(&h).pages.mains().len(), menu(&h)), (before + 1, None), "added, the menu closed");
    let o = open(&h);
    assert_eq!(o.pages.current_number(&o.camera), 2, "after the page in view, and shown");
    // Paper for new pages: the next one gets dots; a side page goes right of the page.
    click_on(&mut h, editor::id("add"));
    click_on(&mut h, editor::id("add-pages"));
    let dots = h.find(n0te_desktop::i18n::trc("paper", "Punkte")).expect("Punkte");
    h.click(dots.center());
    assert_eq!(h.app.chrome.paper, Some(n0te_core::notebook::Background::Dots));
    let dotted = |h: &Harness| open(h).pages.pages.iter().filter(|p| p.placed.side > 0 && p.placed.spec.background == n0te_core::notebook::Background::Dots).count();
    let side = dotted(&h);
    let right = h.find(n0te_desktop::i18n::tr("Rechts daneben")).expect("Rechts daneben");
    h.click(right.center());
    assert_eq!(dotted(&h), side + 1, "a dotted side page");
    // A click beside a menu closes it and does nothing else; Esc too.
    click_on(&mut h, editor::id("add"));
    let mains = open(&h).pages.mains().len();
    // (Clear of the menu, which grew a row with "Bild".)
    h.click(Point::new(1400.0, 800.0));
    assert_eq!((menu(&h), open(&h).pages.mains().len()), (None, mains));
    click_on(&mut h, editor::id("share"));
    assert_eq!(menu(&h), Some(Menu::Share));
    assert!(h.find(n0te_desktop::i18n::tr("Ganzes PDF")).is_some(), "the share menu");
    h.message(key(&h, Named::Escape));
    assert_eq!(menu(&h), None);
    assert!(matches!(h.app.screen, Screen::Notebook(_)), "Esc closed the menu only");
    // "Gäste einladen" there (1.0): the invite menu in the share menu's place.
    click_on(&mut h, editor::id("share"));
    click_on(&mut h, editor::id("share-guests"));
    assert_eq!((menu(&h), h.app.guest_ui.sub.clone()), (Some(Menu::Share), Some(n0te_desktop::guests::Sub::Invite)));
}

/// Teilen & Exportieren (0.53.0): a small menu at its button — the PDFs as icons, guests,
/// presenting, the notebook's file and the PDF's options a step further in, the sources, the
/// history; nothing wider than the small menus, no explanations.
#[test]
fn the_share_menu_is_small_and_its_steps_work() {
    use n0te_desktop::editor::{self, Menu, ShareSub};
    let mut h = opened("share-menu");
    let menu = |h: &Harness| h.app.chrome.menu.map(|(m, _)| m);
    click_on(&mut h, editor::id("share"));
    assert_eq!(menu(&h), Some(Menu::Share));
    for name in ["share-all", "share-page", "share-pick", "share-guests", "share-present", "share-file", "share-pdf", "share-history"] {
        assert!(h.bounds_of(editor::id(name)).is_some(), "{name}");
    }
    let share = h.bounds_of(editor::id("share")).unwrap();
    let pdf = h.bounds_of(editor::id("share-pdf")).unwrap();
    assert!(pdf.width <= n0te_desktop::ui::COMPACT_W + 0.5, "a small menu: {pdf:?}");
    assert!(pdf.y > share.y, "at its button");
    for gone in ["Exportieren & teilen", "Ganzes Notizbuch", "Schließen", "Ein Link, direkt von diesem Gerät, ohne Server"] {
        assert!(h.find(n0te_desktop::i18n::tr(gone)).is_none(), "{gone}");
    }
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("share-menu.png"));
    }
    // PDF-Optionen: where side pages go, with a check; picked stays (and the menu open).
    click_on(&mut h, editor::id("share-pdf"));
    assert_eq!(h.app.chrome.share_sub, Some(ShareSub::Pdf));
    let was = h.app.settings.export_sides_at_end;
    click_on(&mut h, editor::id(if was { "share-sides-inline" } else { "share-sides-end" }));
    assert_eq!(h.app.settings.export_sides_at_end, !was);
    assert_eq!(menu(&h), Some(Menu::Share), "stays open");
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("share-menu-pdf.png"));
    }
    // Back, and the file's step: "Exportieren" there.
    h.message(Message::Chrome(editor::Msg::ShareSub(None)));
    click_on(&mut h, editor::id("share-file"));
    assert!(h.bounds_of(editor::id("share-export")).is_some());
    // Opened again: at its first step.
    h.message(Message::Chrome(editor::Msg::Close));
    click_on(&mut h, editor::id("share"));
    assert_eq!(h.app.chrome.share_sub, None);
    // "Auswählen": the page picker, the notebook as a map (it shows what goes into the PDF).
    click_on(&mut h, editor::id("share-pick"));
    assert!(h.app.share_map.is_some() && menu(&h).is_none());
}

#[test]
fn the_chips_show_the_page_and_zoom_and_the_zoom_locks() {
    use n0te_desktop::editor::{self, Menu};
    let mut h = opened("chips");
    let o = open(&h);
    let page = format!("1 / {}", o.pages.total_pages);
    assert!(h.find(page.as_str()).is_some(), "the page chip");
    // The page chip: the page's paper and format, at it.
    click_on(&mut h, editor::id("chip-page"));
    assert!(h.app.page_panel);
    assert!(h.find(n0te_desktop::i18n::tr("Papier & Format")).is_some() || h.find(n0te_desktop::i18n::tr("In Seiten umwandeln …")).is_some());
    h.click(Point::new(800.0, 400.0));
    assert!(!h.app.page_panel, "closed by a click beside it");
    // The zoom chip: a right click opens its menu; "Zoom fest" there locks the zoom (the menu
    // stays, showing it): Ctrl + wheel doesn't zoom any more, the wheel still pans.
    let chip = h.bounds_of(editor::id("chip-zoom")).expect("the zoom chip");
    h.right_click(chip.center());
    assert_eq!(h.app.chrome.menu.map(|(m, _)| m), Some(Menu::Zoom));
    let lock = h.bounds_of(editor::id("zoom-locked")).expect("Zoom fest");
    h.click(lock.center());
    assert!(open(&h).zoom_lock && h.app.chrome.menu.is_some());
    h.message(Message::Chrome(editor::Msg::Close));
    let c0 = open(&h).camera;
    h.set_modifiers(iced::keyboard::Modifiers::CTRL);
    h.scroll(Point::new(900.0, 450.0), 0.0, 100.0);
    h.set_modifiers(iced::keyboard::Modifiers::empty());
    assert_eq!(open(&h).camera.zoom, c0.zoom, "locked");
    h.scroll(Point::new(900.0, 450.0), 0.0, -120.0);
    assert!(open(&h).camera.y > c0.y, "the wheel still pans");
    // A click on the chip unlocks it; the menu's zooms zoom.
    click_on(&mut h, editor::id("chip-zoom"));
    assert!(!open(&h).zoom_lock);
    h.message(Message::Chrome(editor::Msg::ZoomTo(2.0)));
    assert_eq!(open(&h).camera.zoom, 2.0);
    // The outline floats over the pages: the pages keep the whole width.
    let w = open(&h).camera.viewport.width;
    h.message(Message::ToggleSidebar);
    h.events(&[]);
    assert_eq!(open(&h).camera.viewport.width, w);
}

#[test]
fn pages_move_into_groups_by_dragging_and_from_their_menu() {
    use n0te_core::notebook::{Background, SheetSpec};
    use n0te_desktop::sidebar::{self, Msg};
    let root = temp_root("outline-move");
    let lib = Library::open(&root).unwrap();
    let nb = lib.create_notebook("Ordnen").unwrap();
    let spec = SheetSpec::a4(Background::Grid);
    let (a, _) = nb.add_sheet(None, 0, &spec).unwrap();
    let (b, _) = nb.add_sheet(None, 1, &spec).unwrap();
    let g = nb.add_group(None, 2, "Kapitel").unwrap();
    let (c, _) = nb.add_sheet(Some(&g), 0, &spec).unwrap();
    lib.save_notebook(&nb).unwrap();
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).unwrap();
    h.message(Message::Open(nb.id()));
    h.events(&[]);
    h.events(&[]);
    let parent_of = |h: &Harness, node: &str| -> Option<String> {
        let mut stack: Vec<(String, u32)> = Vec::new();
        for r in open(h).nb.outline(true) {
            let (n, d, group) = match r {
                OutlineRow::Group { node, depth, .. } => (node, depth, true),
                OutlineRow::Sheet { node, depth, .. } => (node, depth, false),
            };
            while stack.last().is_some_and(|(_, sd)| *sd >= d) {
                stack.pop();
            }
            if n == node {
                return stack.last().map(|(p, _)| p.clone());
            }
            if group {
                stack.push((n, d));
            }
        }
        None
    };
    // Drag page a onto the group's row: it goes in, at the end.
    let from = h.bounds_of(sidebar::page_id(&a)).expect("a's row").center();
    let to = h.bounds_of(sidebar::page_id(&g)).expect("the group's row").center();
    h.press_at(from);
    for k in 1..=6 {
        h.move_to(iced::Point::new(from.x, from.y + (to.y - from.y) * k as f32 / 6.0));
    }
    assert_eq!(open(&h).outline.drop_on.as_deref(), Some(g.as_str()), "over the group");
    h.release();
    assert_eq!(parent_of(&h, &a).as_deref(), Some(g.as_str()), "in the group");
    let order: Vec<String> = sheet_nodes(&h).into_iter().map(|s| s.0).collect();
    assert_eq!(order, vec![b.clone(), c.clone(), a.clone()]);
    assert!(Library::open(&root).unwrap().load_notebook(&nb.id()).unwrap().outline(true).len() == 4, "saved");
    // "Verschieben › In eine Gruppe …" from b's menu: into the group too; then out again.
    let row = h.bounds_of(sidebar::page_id(&b)).unwrap();
    h.right_click(row.center());
    click_on(&mut h, sidebar::menu_id("move"));
    assert!(h.find("Nach oben").is_none() && h.find("In die Gruppe darüber").is_none(), "b is first and has a page above it");
    click_on(&mut h, sidebar::menu_id("move-to"));
    assert!(!h.app.page_panel, "the dialog instead of the menu");
    assert_eq!(open(&h).outline.moving.as_deref(), Some(b.as_str()));
    assert!(h.find("Kapitel").is_some());
    h.message(Message::Outline(Msg::MoveTo(b.clone(), Some(g.clone()))));
    assert_eq!(parent_of(&h, &b).as_deref(), Some(g.as_str()));
    assert!(open(&h).outline.moving.is_none(), "closed after a pick");
    h.message(Message::Outline(Msg::Shift(b.clone(), -1)));
    let order: Vec<String> = sheet_nodes(&h).into_iter().map(|s| s.0).collect();
    assert_eq!(order, vec![c.clone(), b.clone(), a.clone()], "one up within the group");
    h.message(Message::Outline(Msg::MoveTo(b.clone(), None)));
    assert_eq!(parent_of(&h, &b), None, "out of the group, at the end");
}

#[test]
fn a_subfolder_is_made_right_inside_a_folder() {
    use n0te_desktop::shelf::{self, Msg, Pick};
    let (mut h, _root, _ids) = organised("subfolder");
    h.message(Message::Shelf(Msg::Pick(Pick::Folder("Uni".into()))));
    // The tile after its folders, and "+ Ordner" by its heading.
    assert!(h.find("Neuer Unterordner").is_some(), "the tile");
    assert!(h.bounds_of(shelf::new_subfolder_id()).is_some(), "the chip");
    click_on(&mut h, shelf::new_folder_id());
    h.type_text("Klausuren");
    h.press(Named::Enter);
    assert!(h.app.shelf.empty.contains("Uni/Klausuren"), "{:?}", h.app.shelf.empty);
    assert_eq!(h.app.shelf.pick, Pick::Folder("Uni/Klausuren".into()), "and opened");
    // From the chip: one more level down.
    click_on(&mut h, shelf::new_subfolder_id());
    h.type_text("Alt");
    h.press(Named::Enter);
    assert_eq!(h.app.shelf.pick, Pick::Folder("Uni/Klausuren/Alt".into()));
    // At the start the tile still makes a folder at the top.
    h.message(Message::Shelf(Msg::Pick(Pick::Home)));
    assert!(h.find("Neuer Unterordner").is_none() && h.find("Neuer Ordner").is_some());
}

#[test]
fn a_notebook_card_shows_whether_it_reached_the_other_devices() {
    use n0te_desktop::live::SyncMark;
    use n0te_desktop::shelf::{self, Msg, Pick};
    let (mut h, _root, ids) = organised("syncmark");
    h.message(Message::Shelf(Msg::Pick(Pick::All)));
    let (a, b) = (ids["Analysis"].clone(), ids["Physik"].clone());
    assert!(h.bounds_of(shelf::sync_mark_id(&a)).is_none(), "nothing known: no mark");
    h.app.sync_marks.insert(a.clone(), SyncMark { verdict: "behind".into(), behind: vec!["Tablet".into()], cloud: None });
    h.app.sync_marks.insert(b.clone(), SyncMark { verdict: "synced".into(), behind: vec![], cloud: None });
    h.app.sync_marks.insert(ids["Ideen"].clone(), SyncMark { verdict: "none".into(), behind: vec![], cloud: None });
    h.frame();
    assert!(h.bounds_of(shelf::sync_mark_id(&a)).is_some() && h.bounds_of(shelf::sync_mark_id(&b)).is_some());
    assert!(h.bounds_of(shelf::sync_mark_id(&ids["Ideen"])).is_none(), "no other device: no mark");
    // The list shows them too.
    h.message(Message::Shelf(Msg::ListView(true)));
    assert!(h.bounds_of(shelf::sync_mark_id(&a)).is_some());
    // Its tooltip (an overlay the harness doesn't search) says where it is missing.
    assert_eq!(h.app.sync_marks[&a].line(), "Noch nicht auf: Tablet");
}

#[test]
fn n0te_laptop_arranges_its_part_of_the_bar() {
    use n0te_desktop::bar_editor::Msg as B;
    use n0te_desktop::editor;
    let mut h = opened("laptop-bar");
    assert!(h.bounds_of(n0te_desktop::split::button_id()).is_some());
    // ⧉ taken out, share first: as arranged; the pens are none of the laptop's.
    let d = &mut h.app.settings.bars.bars[0];
    d.remove("split");
    let share = d.buttons.iter().position(|b| b.id == "share").unwrap();
    let share = d.buttons.remove(share);
    d.buttons.insert(0, share);
    h.events(&[]);
    assert!(h.bounds_of(n0te_desktop::split::button_id()).is_none(), "a hidden button is gone");
    let (share, back) = (h.bounds_of(editor::id("share")).unwrap(), h.bounds_of(editor::id("back")).unwrap());
    assert!(share.x < back.x, "the order kept");
    assert!(h.bounds_of(n0te_desktop::tablet::toolbar::tool_id("pen")).is_none());
    // The editor lists only what the laptop has.
    h.message(Message::Bar(B::Open(true)));
    h.frame();
    let tile = |h: &mut Harness, k: &str| h.bounds_of(n0te_desktop::bar_editor::id(&format!("tile-{k}"))).is_some();
    assert!(tile(&mut h, "undo") && tile(&mut h, "share"));
    assert!(!tile(&mut h, "eraser") && !tile(&mut h, "loupe") && !tile(&mut h, "pen"), "no pens on the laptop");
    h.message(Message::Bar(B::Open(false)));
    assert!(!n0te_desktop::bar::has("pen") && n0te_desktop::bar::has("board"), "the laptop's part");
}

#[test]
fn a_page_the_owner_shares_shows_beside_the_notebook_and_only_a_writer_uses_it() {
    use n0te_core::webshare::{Button, Key, Phase, WebInput};
    use n0te_desktop::live::{Joined, LiveEvent};
    use n0te_desktop::shared_page::Msg;
    let mut h = opened("sharedpage");
    let nb = open(&h).id.clone();
    let joined = |write: bool| vec![Joined { notebook: nb.clone(), owner: "dev-owner".into(), owner_name: "Alex".into(), write, online: true }];
    h.app.joined = joined(true);
    let share = |on: bool| Message::Live(LiveEvent::WebShare { device: "dev-owner".into(), notebook: nb.clone(), id: 7, on, url: "https://example.org/wiki".into(), title: "Beispiel".into(), w: 800, h: 600, by: "Alex".into() });

    // Shared: it opens beside the notebook, waiting for its picture.
    h.message(share(true));
    h.frame();
    assert!(h.app.shared.viewer.is_some(), "opened beside the notebook");
    assert!(h.find("Warte auf das Bild …").is_some() && h.find("Beispiel").is_some() && h.find("geteilt von Alex · example.org").is_some());
    let jpeg = n0te_desktop::shared_page::jpeg_of(&[180u8; 400 * 300 * 4], 400, 300).unwrap();
    h.message(Message::Live(LiveEvent::WebFrame { notebook: nb.clone(), id: 7, seq: 1, w: 400, h: 300, jpeg: jpeg.clone() }));
    // Another share's picture isn't this one's.
    h.message(Message::Live(LiveEvent::WebFrame { notebook: nb.clone(), id: 8, seq: 1, w: 10, h: 10, jpeg: jpeg.clone() }));
    h.frame();
    assert!(matches!(&h.app.shared.viewer, Some(v) if v.picture.as_ref().is_some_and(|(_, w, _)| *w == 400)), "the picture shows");
    assert!(h.find("Warte auf das Bild …").is_none());
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("shared-page-guest.png"));
    }

    // A click in the middle of the picture (the pane is the window's right part): down and up
    // in the middle of the owner's page.
    let field = h.bounds_of(n0te_desktop::shared_page::field_id()).expect("a writer has the field");
    let middle = Point::new(field.x + field.width / 2.0 + 40.0, (field.y + field.height + 900.0) / 2.0);
    h.click(middle);
    let v = h.app.shared.viewer.as_ref().unwrap();
    assert_eq!(v.sent, 2, "down and up");
    match &v.last {
        Some(WebInput::Pointer { phase: Phase::Up, x, y, button: Button::Left, .. }) => assert!((300.0..500.0).contains(x) && (200.0..400.0).contains(y), "({x}, {y})"),
        other => panic!("{other:?}"),
    }
    // A finger (n0te Tablet, the iPad) does the same.
    h.tap(middle);
    assert_eq!(h.app.shared.viewer.as_ref().unwrap().sent, 4);
    assert!(matches!(h.app.shared.viewer.as_ref().unwrap().last, Some(WebInput::Pointer { phase: Phase::Up, button: Button::Left, .. })));
    // The picture has the focus: keys go to the page (not to the notebook).
    h.type_text("a");
    assert_eq!(h.app.shared.viewer.as_ref().unwrap().last, Some(WebInput::Text("a".into())));
    h.press(Named::Enter);
    assert!(matches!(h.app.shared.viewer.as_ref().unwrap().last, Some(WebInput::Key { key: Key::Enter, down: false, .. })));
    // The field: text for the on-screen keyboard.
    h.message(Message::Shared(Msg::Typed("Hallo".into())));
    h.message(Message::Shared(Msg::SendTyped));
    assert_eq!(h.app.shared.viewer.as_ref().unwrap().last, Some(WebInput::Text("Hallo".into())));
    let sent = h.app.shared.viewer.as_ref().unwrap().sent;

    // Read only: watching, nothing goes, no field.
    h.app.joined = joined(false);
    h.frame();
    assert!(h.bounds_of(n0te_desktop::shared_page::field_id()).is_none());
    assert!(h.find("geteilt von Alex · example.org · nur ansehen").is_some());
    h.click(middle);
    h.message(Message::Shared(Msg::Press(Key::Enter)));
    assert_eq!(h.app.shared.viewer.as_ref().unwrap().sent, sent, "a reader sends nothing");

    // Closed here: a chip offers it again; the owner going on doesn't reopen it by itself.
    h.message(Message::Shared(Msg::Close));
    h.message(share(true));
    h.frame();
    assert!(h.app.shared.viewer.is_none());
    assert!(h.find("Alex teilt eine Webseite · Ansehen").is_some());
    h.message(Message::Shared(Msg::Open(nb.clone())));
    assert!(h.app.shared.viewer.is_some());
    // The owner stops: gone, no chip.
    h.message(share(false));
    h.frame();
    assert!(h.app.shared.viewer.is_none() && h.find("Alex teilt eine Webseite · Ansehen").is_none());
    // Not a guest there: an own device's share isn't shown here.
    h.app.joined.clear();
    h.message(share(true));
    assert!(h.app.shared.viewer.is_none());
}

/// A guest with write rights marks the shared page with the pen: the strip, strokes to the
/// owner in page px (the end last), its own marks cleared; a reader can't.
#[test]
fn a_writer_marks_the_shared_page_and_a_reader_cannot() {
    use n0te_core::webmark::{MarkKind, WebMark};
    use n0te_desktop::live::{Joined, LiveEvent};
    use n0te_desktop::shared_page::Msg;
    let mut h = opened("sharedmark");
    let nb = open(&h).id.clone();
    let joined = |write: bool| vec![Joined { notebook: nb.clone(), owner: "dev-owner".into(), owner_name: "Alex".into(), write, online: true }];
    h.app.joined = joined(true);
    h.message(Message::Live(LiveEvent::WebShare { device: "dev-owner".into(), notebook: nb.clone(), id: 7, on: true, url: "https://example.org/wiki".into(), title: "Beispiel".into(), w: 800, h: 600, by: "Alex".into() }));
    let jpeg = n0te_desktop::shared_page::jpeg_of(&[180u8; 400 * 300 * 4], 400, 300).unwrap();
    h.message(Message::Live(LiveEvent::WebFrame { notebook: nb.clone(), id: 7, seq: 1, w: 400, h: 300, jpeg }));
    h.frame();
    // "Markieren" in the bar: the strip under it.
    let b = h.bounds_of(n0te_desktop::shared_page::mark_id()).expect("a writer can mark");
    h.click(Point::new(b.x + b.width / 2.0, b.y + b.height / 2.0));
    assert!(h.app.shared.viewer.as_ref().unwrap().marking.is_some(), "marking");
    h.frame();
    for what in ["mark-marker", "mark-laser", "mark-colour-2", "mark-clear", "mark-end"] {
        assert!(h.bounds_of(iced::widget::Id::from(format!("n0te-shared-{what}"))).is_some(), "{what}");
    }
    h.message(Message::Shared(Msg::MarkKind(MarkKind::Laser)));
    // A drag over the middle of the picture: a stroke in the owner's page px, nothing clicked.
    let field = h.bounds_of(n0te_desktop::shared_page::field_id()).expect("the field");
    let mid = Point::new(field.x + field.width / 2.0 + 40.0, (field.y + field.height + 900.0) / 2.0);
    h.press_at(mid);
    h.move_to(Point::new(mid.x + 40.0, mid.y));
    h.move_to(Point::new(mid.x + 80.0, mid.y + 10.0));
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("shared-page-marking.png"));
    }
    h.release();
    let v = h.app.shared.viewer.as_ref().unwrap();
    assert_eq!(v.sent, 0, "no input went");
    assert!(v.marks >= 3, "down, moves, up: {}", v.marks);
    match &v.last_mark {
        Some(WebMark::Draw { kind: MarkKind::Laser, done: true, points, .. }) => assert!(points.iter().all(|p| (300.0..600.0).contains(&p[0]) && (200.0..450.0).contains(&p[1])), "{points:?}"),
        other => panic!("{other:?}"),
    }
    // A finger marks too.
    h.finger_down(1, mid);
    h.finger_move(1, Point::new(mid.x, mid.y + 30.0));
    h.finger_up(1, Point::new(mid.x, mid.y + 30.0));
    assert!(matches!(h.app.shared.viewer.as_ref().unwrap().last_mark, Some(WebMark::Draw { done: true, stroke: 2, .. })));
    assert_eq!(h.app.shared.viewer.as_ref().unwrap().sent, 0);
    // "Meine löschen", then ✕: input again.
    h.message(Message::Shared(Msg::ClearMine));
    assert_eq!(h.app.shared.viewer.as_ref().unwrap().last_mark, Some(WebMark::Clear));
    h.message(Message::Shared(Msg::Mark(false)));
    h.click(mid);
    assert_eq!(h.app.shared.viewer.as_ref().unwrap().sent, 2, "a click again");

    // Read only: no button, nothing goes.
    h.app.joined = joined(false);
    h.frame();
    assert!(h.bounds_of(n0te_desktop::shared_page::mark_id()).is_none(), "a reader can't mark");
    let marks = h.app.shared.viewer.as_ref().unwrap().marks;
    h.message(Message::Shared(Msg::Mark(true)));
    h.message(Message::Shared(Msg::Draw(n0te_core::webshare::Phase::Down, 10.0, 10.0)));
    h.message(Message::Shared(Msg::ClearMine));
    assert!(h.app.shared.viewer.as_ref().unwrap().marking.is_none());
    assert_eq!(h.app.shared.viewer.as_ref().unwrap().marks, marks, "a reader sends no marks");
}

/// Following eases to the other view instead of jumping with each update; a newer place on the
/// way changes where it goes; the hand wins at once (following ends, the view stays).
#[test]
fn a_followed_view_eases_there_and_the_hand_wins() {
    use n0te_desktop::live::{Guest, LiveEvent};
    use std::time::Duration;
    let mut h = opened("ease");
    let (nb, sheet) = {
        let o = open(&h);
        (o.id.clone(), o.pages.pages[3].placed.sheet_id.clone())
    };
    let cam = |h: &Harness| open(h).camera;
    let presence = |r: [f32; 4]| Message::Live(LiveEvent::Presence { device: "dev-mia".into(), notebook: nb.clone(), sheet: Some(sheet.clone()), viewport: r, zoom: 1.0, laser: None });
    h.app.guests = vec![Guest { invite: "inv1".into(), notebook: nb.clone(), name: "Mia".into(), device: "dev-mia".into(), write: false }];
    h.message(presence([20.0, 30.0, 320.0, 230.0]));
    h.message(Message::FollowGuest("dev-mia".into(), true));
    let start = cam(&h);
    // She scrolls on: no jump with the update, a part of the way each frame.
    h.message(presence([20.0, 130.0, 320.0, 330.0]));
    assert_eq!(cam(&h).y, start.y, "no jump with the update");
    let t0 = std::time::Instant::now();
    h.message(Message::Glide(t0 + Duration::from_millis(16)));
    let first = cam(&h);
    assert!(first.y > start.y && first.y < start.y + 60.0, "on its way: {} → {}", start.y, first.y);
    // A newer place on the way: it keeps going, now there.
    h.message(presence([20.0, 230.0, 320.0, 430.0]));
    h.message(Message::Glide(t0 + Duration::from_millis(32)));
    assert!(cam(&h).y > first.y, "still on its way");
    settle(&mut h);
    let page = open(&h).pages.pages.iter().find(|p| p.placed.sheet_id == sheet).unwrap().placed.rect;
    let c = cam(&h);
    assert!((c.y + c.viewport.height / c.zoom / 2.0 - (page.y0 + 330.0)).abs() < 1.0, "there: {c:?}");
    assert!(h.app.follow_anim.is_none(), "arrived");
    // On its way again, the hand moves the page: it stays where the hand put it.
    h.message(presence([20.0, 30.0, 320.0, 230.0]));
    h.message(Message::Glide(std::time::Instant::now() + Duration::from_millis(16)));
    let mid = cam(&h);
    h.message(Message::Camera(mid));
    assert!(h.app.follow_anim.is_none() && h.app.follow_host.is_none(), "the hand ended it");
    settle(&mut h);
    assert_eq!(cam(&h).y, mid.y, "no tug of war");
}

/// "Geteilt mit mir": on the start page what can be joined now; in the sidebar everything shared
/// with me, taken back ones greyed; "Beitreten" opens it.
#[test]
fn shared_with_me_lists_what_others_shared_and_joins_it() {
    use n0te_desktop::live::SharedNb;
    use n0te_desktop::shelf::{Msg as S, Pick};
    let root = temp_root("sharedlib");
    let id = demo::save_into(&Library::open(&root).unwrap());
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).expect("tiny-skia renderer");
    let title = h.app.entries[0].title.clone();
    h.app.set_joined(vec![
        SharedNb { notebook: id.clone(), owner: "dev-alex".into(), owner_name: "Alex".into(), write: true, online: true, invite: "i1".into(), title: title.clone(), revoked: false, live: true },
        SharedNb { notebook: "gone".into(), owner: "dev-bea".into(), owner_name: "Bea".into(), invite: "i2".into(), title: "Altes Heft".into(), revoked: true, ..Default::default() },
    ]);
    assert_eq!(h.app.joined.len(), 1, "a taken back one doesn't count as joined");
    h.events(&[]);
    assert!(shows(&mut h, "Geteilt mit mir"), "the section and the sidebar");
    assert!(h.find("von Alex · schreiben · Alex ist gerade drin").is_some());
    assert!(h.find("Altes Heft").is_none(), "only what can be joined now on the start page");
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("shared-with-me-start.png"));
    }
    // Everything shared with me, in the sidebar's place.
    h.message(Message::Shelf(S::Pick(Pick::Shared)));
    h.events(&[]);
    assert!(h.find("Altes Heft").is_some() && h.find("von Bea · nur lesen · zurückgenommen").is_some());
    assert!(shows(&mut h, "Aus der Liste"));
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("shared-with-me.png"));
    }
    let label = "Beitreten";
    let join = [label.to_string(), n0te_desktop::theme::cased(label), label.to_uppercase()].iter().find_map(|l| h.find(l.as_str())).expect("Beitreten");
    h.click(Point::new(join.x + join.width / 2.0, join.y + join.height / 2.0));
    h.events(&[]);
    assert!(matches!(&h.app.screen, Screen::Notebook(s) if s.id == id), "opened");
}

/// "Gäste einladen" (1.0): everything set before anything is sent — rights, for whom (one person
/// said what it means), how long, safety (a PIN shown, a new one) — then Teilen, Kopieren,
/// QR-Code; a link for one person doesn't offer "Nur ein Gerät" (it binds already). "Bestehende
/// Links" lead to the links when there are some.
#[test]
fn an_invite_is_set_up_before_it_is_sent() {
    use n0te_desktop::guests::{self, Msg as G, Sub};
    use n0te_desktop::live::Invite;
    let mut h = opened("person");
    let nb = open(&h).id.clone();
    click_on(&mut h, n0te_desktop::editor::id("share"));
    click_on(&mut h, n0te_desktop::editor::id("share-guests"));
    for label in ["Gäste einladen", "Nur lesen", "Mitschreiben", "Für", "Alle mit Link", "Gültig", "7 Tage", "Sicherheit", "Aus", "Teilen", "Kopieren", "QR-Code"] {
        assert!(shows(&mut h, label), "{label}");
    }
    assert!(h.find("Bestehende Links").is_none(), "no links yet");
    let row = h.bounds_of(guests::id("invite-for")).expect("Für");
    assert!(row.width <= n0te_desktop::ui::COMPACT_W + 0.5, "a small menu: {row:?}");
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("invite-menu.png"));
    }
    click_on(&mut h, guests::id("invite-write"));
    assert!(h.app.guest_ui.draft.write);
    click_on(&mut h, guests::id("invite-for"));
    let hint = "Eine Person: wer den Link als Erstes öffnet, mit den eigenen Geräten – sonst niemand.";
    assert!(shows(&mut h, hint));
    click_on(&mut h, guests::id("for-one"));
    assert!(h.app.guest_ui.draft.person && h.app.guest_ui.sub == Some(Sub::Invite));
    click_on(&mut h, guests::id("invite-valid"));
    click_on(&mut h, guests::id("valid-30"));
    assert_eq!(h.app.guest_ui.draft.days, 30);
    assert!(shows(&mut h, "30 Tage"));
    click_on(&mut h, guests::id("invite-safety"));
    assert!(shows(&mut h, "Erst bestätigen") && shows(&mut h, "PIN verlangen"));
    assert!(h.find("Nur ein Gerät").is_none(), "one person binds already");
    click_on(&mut h, guests::id("safety-pin"));
    let pin = h.app.guest_ui.draft.pin.clone().expect("a PIN");
    assert!(pin.len() == 4 && shows(&mut h, &pin) && shows(&mut h, "Neue PIN"));
    click_on(&mut h, guests::id("safety-new-pin"));
    assert!(h.app.guest_ui.draft.pin.as_ref().is_some_and(|p| p.len() == 4));
    h.message(Message::Guests(G::Sub(Some(Sub::Invite))));
    h.events(&[]);
    let shown_pin = format!("PIN {}", h.app.guest_ui.draft.pin.clone().unwrap());
    assert!(shows(&mut h, "Eine Person") && shows(&mut h, &shown_pin));
    // Nothing is made before Teilen, Kopieren or QR-Code (without the service: it says why).
    assert!(h.app.guest_ui.draft.link.is_none());
    click_on(&mut h, guests::id("invite-copy"));
    assert!(h.app.guest_ui.draft.link.is_none() && h.app.status.as_deref().is_some_and(|s| s.starts_with("Einladen")));
    // With links: "Bestehende Links" a step in; a link's QR code.
    h.app.guest_ui.links = vec![Invite { id: "p1".into(), notebook: nb, rw: true, revoked: false, online: 0, link: "n0te://invite/p1".into(), expires: 0, approve: false, single: false, pin: None, members: 1, banned: vec![], person: true, days: None }];
    h.events(&[]);
    click_on(&mut h, guests::id("invite-links"));
    assert!(shows(&mut h, "Links · 1"));
    click_on(&mut h, guests::id("link-p1"));
    assert!(shows(&mut h, "Für eine Person"));
    assert!(h.find("Nur ein Gerät").is_none());
    click_on(&mut h, guests::id("link-qr"));
    assert_eq!(h.app.guest_ui.sub, Some(Sub::LinkQr("p1".into())));
    assert!(h.app.guest_ui.qr.as_ref().is_some_and(|(l, _)| l == "n0te://invite/p1"));
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("invite-qr.png"));
    }
}

/// As a guest: the owner's connection going while its notebook is open is said (the view would
/// only stand still), and so is its return. Guests listed quietly (an own device's, as it
/// connects) aren't announced.
#[test]
fn a_lost_owner_is_said_and_its_return_and_quiet_guests_are_not() {
    use n0te_desktop::live::{LiveEvent, SharedNb};
    let mut h = opened("hostlost");
    let nb = open(&h).id.clone();
    h.app.set_joined(vec![SharedNb { notebook: nb.clone(), owner: "dev-owner".into(), owner_name: "Alex".into(), online: true, invite: "i".into(), title: "Demo".into(), ..Default::default() }]);
    h.message(Message::Live(LiveEvent::Host { notebook: nb.clone(), on: false }));
    assert_eq!(h.app.status.as_deref(), Some("Verbindung zu Alex unterbrochen · wird wiederhergestellt …"));
    assert!(h.app.host_lost.contains(&nb));
    h.message(Message::Live(LiveEvent::Host { notebook: nb.clone(), on: true }));
    assert_eq!(h.app.status.as_deref(), Some("Wieder verbunden mit Alex"));
    assert!(h.app.host_lost.is_empty());
    // Online again without having been lost: nothing to say.
    h.app.status = None;
    h.message(Message::Live(LiveEvent::Host { notebook: nb.clone(), on: true }));
    assert!(h.app.status.is_none());
    h.message(Message::Live(LiveEvent::Guest { name: "Mia".into(), notebook: nb.clone(), device: "dev-mia".into(), on: true, quiet: true }));
    assert!(h.app.status.is_none(), "quiet");
    h.message(Message::Live(LiveEvent::Guest { name: "Mia".into(), notebook: nb.clone(), device: "dev-mia".into(), on: true, quiet: false }));
    assert_eq!(h.app.status.as_deref(), Some("Mia ist dazugekommen"));
}

// --- 0.53.0: the page's and the group's menus (page_menu.rs), the pick bar ----------------------

/// A notebook a, b, Kapitel{ c }, opened: the harness and the nodes.
fn arranged(tag: &str) -> (Harness, [String; 4]) {
    use n0te_core::notebook::{Background, SheetSpec};
    let root = temp_root(tag);
    let lib = Library::open(&root).unwrap();
    let nb = lib.create_notebook("Ordnen").unwrap();
    let spec = SheetSpec::a4(Background::Grid);
    let (a, _) = nb.add_sheet(None, 0, &spec).unwrap();
    let (b, _) = nb.add_sheet(None, 1, &spec).unwrap();
    let g = nb.add_group(None, 2, "Kapitel").unwrap();
    let (c, _) = nb.add_sheet(Some(&g), 0, &spec).unwrap();
    lib.save_notebook(&nb).unwrap();
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).unwrap();
    h.message(Message::Open(nb.id()));
    h.events(&[]);
    h.events(&[]);
    (h, [a, b, g, c])
}

/// The whole outline's nodes in order (folded groups' too).
fn order(h: &Harness) -> Vec<String> {
    open(h).nb.outline(true).into_iter().map(|r| match r {
        OutlineRow::Group { node, .. } | OutlineRow::Sheet { node, .. } => node,
    }).collect()
}

fn spec_of_node(h: &Harness, node: &str) -> n0te_core::notebook::SheetSpec {
    open(h).pages.pages.iter().find(|p| p.placed.node == node).expect("laid out").placed.spec.clone()
}

#[test]
fn the_page_menu_has_its_icons_and_three_smaller_menus_in_its_place() {
    use n0te_core::notebook::Background;
    use n0te_desktop::page_menu::Sub;
    use n0te_desktop::sidebar::{self, Msg};
    use n0te_desktop::editor;
    let (mut h, [a, b, g, c]) = arranged("pagemenu");
    // The chip: the page in view, its heading says what it is.
    click_on(&mut h, editor::id("chip-page"));
    assert!(h.app.page_panel && !h.app.chrome.page_outline);
    assert!(shows(&mut h, "Seite 1 · A4 hoch · Kästchen"), "the heading");
    for id in ["rename", "beside", "delete", "paper", "turn", "move"] {
        assert!(h.bounds_of(sidebar::menu_id(id)).is_some(), "{id}");
    }
    assert!(h.bounds_of(sidebar::menu_id("mark")).is_none(), "Merken is the outline's");
    h.message(Message::ShowPage(false));
    // From the outline: about that page, Merken instead of another device.
    h.message(Message::Outline(Msg::Menu(a.clone(), Point::new(200.0, 200.0))));
    assert!(h.app.page_panel && h.app.chrome.page_outline);
    assert!(shows(&mut h, "Seite 1") && h.bounds_of(sidebar::menu_id("mark")).is_some());
    // Papier & Format in its place: a paper, its distance, landscape, back.
    click_on(&mut h, sidebar::menu_id("paper"));
    assert_eq!(open(&h).outline.sub, Some(Sub::Paper));
    assert!(h.find("Für alle Seiten").is_some() && h.bounds_of(sidebar::menu_id("rename")).is_none(), "in its place");
    h.message(Message::PagePaper(Background::Lines));
    assert_eq!(spec_of_node(&h, &a).background, Background::Lines);
    h.message(Message::Outline(Msg::Spacing(30.0)));
    assert_eq!(spec_of_node(&h, &a).spacing, 22.0, "only when let go");
    h.message(Message::Outline(Msg::SpacingDone));
    assert_eq!(spec_of_node(&h, &a).spacing, 30.0);
    click_on(&mut h, sidebar::menu_id("landscape"));
    let s = spec_of_node(&h, &a);
    assert!(s.width > s.height, "sideways");
    assert!(h.app.page_panel, "stays open");
    h.message(Message::Outline(Msg::Sub(None)));
    assert!(h.bounds_of(sidebar::menu_id("rename")).is_some(), "back");
    // Drehen: with what is on it.
    click_on(&mut h, sidebar::menu_id("turn"));
    assert!(h.find("Nach rechts drehen").is_some() && h.find("Nach links drehen").is_some());
    click_on(&mut h, sidebar::menu_id("turn-right"));
    let t = spec_of_node(&h, &a);
    assert!(t.width < t.height, "turned upright again");
    h.message(Message::Outline(Msg::Sub(None)));
    // Verschieben: only the ways there are; a step down, into the group above.
    click_on(&mut h, sidebar::menu_id("move"));
    assert!(h.bounds_of(sidebar::menu_id("up")).is_none() && h.bounds_of(sidebar::menu_id("out")).is_none());
    click_on(&mut h, sidebar::menu_id("down"));
    assert_eq!(order(&h), vec![b.clone(), a.clone(), g.clone(), c.clone()]);
    h.message(Message::Outline(Msg::Step(a.clone(), n0te_desktop::page_menu::Move::Down)));
    assert_eq!(order(&h), vec![b.clone(), g.clone(), c.clone(), a.clone()], "after the group");
    h.frame();
    click_on(&mut h, sidebar::menu_id("into"));
    assert_eq!(order(&h), vec![b.clone(), g.clone(), c.clone(), a.clone()]);
    let depth = open(&h).nb.outline(true).into_iter().find_map(|r| if let OutlineRow::Sheet { node, depth, .. } = r { (node == a).then_some(depth) } else { None });
    assert_eq!(depth, Some(1), "in the group, at its end");
    h.frame();
    click_on(&mut h, sidebar::menu_id("out"));
    assert_eq!(order(&h), vec![b.clone(), g.clone(), c.clone(), a.clone()]);
    let depth = open(&h).nb.outline(true).into_iter().find_map(|r| if let OutlineRow::Sheet { node, depth, .. } = r { (node == a).then_some(depth) } else { None });
    assert_eq!(depth, Some(0), "out again, right after the group");
    // Esc closes the menu (and goes back to the first level next time).
    let m = key(&h, Named::Escape);
    h.message(m);
    assert!(!h.app.page_panel);
    h.message(Message::Outline(Msg::Menu(a.clone(), Point::new(200.0, 200.0))));
    assert_eq!(open(&h).outline.sub, None);
}

#[test]
fn the_group_menu_adds_folds_and_moves_also_from_the_title_on_the_page() {
    use n0te_desktop::page_menu::Move;
    use n0te_desktop::sidebar::{self, Msg};
    use n0te_desktop::editor;
    let (mut h, [_a, _b, g, c]) = arranged("groupmenu");
    let kids = |h: &Harness| open(h).nb.outline(true).into_iter().filter(|r| matches!(r, OutlineRow::Sheet { depth: 1, .. })).count();
    // The title of the group on the page, right-clicked (a finger held on the tablet): its menu.
    let at = {
        let o = open(&h);
        let head = o.pages.headers.iter().find(|x| x.node == g).expect("the group's title on the page");
        o.camera.to_screen(iced::Rectangle::new(o.camera.origin, o.camera.viewport), head.rect.x0 + head.rect.width() / 2.0, head.rect.y0 + head.rect.height() / 2.0)
    };
    h.message(Message::Chrome(editor::Msg::Hold(at)));
    assert_eq!(open(&h).outline.menu.as_ref().map(|m| m.0.clone()), Some(g.clone()), "the group's menu, not the hold bar");
    assert!(h.app.chrome.menu.is_none());
    assert!(shows(&mut h, "Gruppe · Kapitel") && h.find("Zuklappen").is_some());
    // Neue Seite: at the group's end.
    click_on(&mut h, sidebar::menu_id("new-page"));
    assert_eq!(kids(&h), 2);
    assert!(open(&h).outline.menu.is_none(), "closed");
    // Untergruppe: named right away.
    h.message(Message::Outline(Msg::Menu(g.clone(), Point::new(200.0, 300.0))));
    click_on(&mut h, sidebar::menu_id("new-group"));
    assert!(open(&h).outline.renaming.as_ref().is_some_and(|(_, v)| v == "Neue Gruppe"));
    h.message(Message::Outline(Msg::CloseRename));
    // Verschieben in its place: up (the group goes before b).
    h.message(Message::Outline(Msg::Menu(g.clone(), Point::new(200.0, 300.0))));
    click_on(&mut h, sidebar::menu_id("move"));
    assert!(h.bounds_of(sidebar::menu_id("up")).is_some() && h.bounds_of(sidebar::menu_id("fold")).is_none());
    click_on(&mut h, sidebar::menu_id("up"));
    assert_eq!(order(&h).iter().position(|n| *n == g), Some(1));
    // Zuklappen.
    h.message(Message::Outline(Msg::CloseMenu));
    h.message(Message::Outline(Msg::Menu(g.clone(), Point::new(200.0, 300.0))));
    click_on(&mut h, sidebar::menu_id("fold"));
    assert!(open(&h).rows.iter().any(|r| matches!(r, OutlineRow::Group { node, collapsed: true, .. } if *node == g)));
    // A page out of its group, right after it.
    h.message(Message::Outline(Msg::Step(c.clone(), Move::Out)));
    let o = order(&h);
    assert!(o.iter().position(|n| *n == c) > o.iter().position(|n| *n == g));
}

#[test]
fn picked_pages_turn_right_or_left_in_words() {
    use n0te_desktop::sidebar::Msg;
    let (mut h, [a, b, _g, _c]) = arranged("pickturn");
    let sheets: Vec<(String, String)> = open(&h).rows.iter().filter_map(|r| if let OutlineRow::Sheet { node, sheet_id, .. } = r { Some((node.clone(), sheet_id.clone())) } else { None }).collect();
    h.message(Message::Outline(Msg::Picking(true)));
    for (node, sheet) in sheets.iter().filter(|(n, _)| *n == a || *n == b) {
        h.message(Message::Outline(Msg::Click(node.clone(), sheet.clone())));
    }
    h.frame();
    assert!(h.find("Drehen").is_some() && h.find("Verschieben").is_some() && h.find("↺").is_none() && h.find("Drehen ↻").is_none());
    assert!(h.find("Nach rechts drehen").is_none(), "asked first which way");
    click_on(&mut h, iced::widget::Id::new("pick-turn"));
    click_on(&mut h, iced::widget::Id::new("pick-turn-right"));
    let (sa, sb) = (spec_of_node(&h, &a), spec_of_node(&h, &b));
    assert!(sa.width > sa.height && sb.width > sb.height, "both turned");
    click_on(&mut h, iced::widget::Id::new("pick-turn-left"));
    let sa = spec_of_node(&h, &a);
    assert!(sa.width < sa.height, "and back");
    h.message(Message::Outline(Msg::Picking(false)));
    assert!(!open(&h).outline.pick_turn);
}

/// "Einladung öffnen" (1.0, pkg M): a link shows as a card with what it says (title, from whom,
/// rights, until when) and "Beitreten"; a link that asks for a PIN asks right there (Beitreten
/// waits for four digits); "Anderen Link einfügen" gives the field; what isn't a link says so.
#[test]
fn an_invite_says_what_it_is_before_joining() {
    use n0te_desktop::guests::{self, Facts};
    let root = temp_root("joincard");
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).expect("tiny-skia renderer");
    let link = "https://discoveryfox.github.io/n0te/j#AAAABBBB";
    h.message(Message::JoinLink(link.into()));
    // (No service in tests: the facts as it would give them.)
    h.app.guest_ui.join = Some((link.into(), Some(Facts { title: "Handschrift".into(), owner: "Max".into(), write: false, expires: 0, pin: true, approve: false })));
    h.app.guest_ui.join_typing = false;
    h.events(&[]);
    for label in ["Einladung", "Handschrift", "von Max · nur lesen", "ohne Ablauf", "Beitreten", "Anderen Link einfügen"] {
        assert!(shows(&mut h, label), "{label}");
    }
    let card = h.bounds_of(guests::id("join-card")).expect("the card");
    assert!(card.width <= 380.0, "{card:?}");
    assert!(h.bounds_of(guests::id("join-pin")).is_some(), "the PIN asked here");
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("join-card.png"));
    }
    h.message(Message::JoinPin("48".into()));
    h.events(&[]);
    let go = h.bounds_of(guests::id("join-go")).unwrap();
    h.click(go.center());
    assert!(h.app.joining.is_some(), "not with two digits");
    // Another link: the field; something else says it isn't one.
    click_on(&mut h, guests::id("join-other"));
    assert_eq!(h.app.joining.as_deref(), Some(""));
    assert!(h.bounds_of(guests::id("join-field")).is_some());
    h.message(Message::JoinLink("hallo".into()));
    h.events(&[]);
    assert!(shows(&mut h, "Das ist kein n0te-Einladungslink."));
    if let Some(dir) = std::env::var_os("N0TE_UI_SHOTS") {
        h.screenshot(std::path::Path::new(&dir).join("join-field.png"));
    }
    h.message(Message::CancelJoin);
    assert!(h.app.joining.is_none());
}
