//! n0te Tablet end to end (headless, no window): the mouse and pen events write strokes that
//! are stored in the library, undo / redo, the eraser, the lasso, finger pan and pinch.
//! This test binary runs the app as n0te Tablet (its own process, so the mode is set once).

mod harness;

use harness::Harness;
use iced::{Point, Rectangle, Size};
use n0te_core::store::Library;
use n0te_desktop::app::{Message, Screen};
use n0te_desktop::tablet::pen::{PenEvent, Phase, Sample};
use n0te_desktop::tablet::{Msg, Tool};
use n0te_desktop::{App, Mode, demo};

fn temp_root(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("n0te-tablet-{tag}-{}-{}", std::process::id(), n0te_core::ids::new_id(9)))
}

fn opened(tag: &str) -> Harness {
    assert!(n0te_desktop::set_mode(Mode::Tablet));
    let root = temp_root(tag);
    let id = demo::save_into(&Library::open(&root).unwrap());
    // wgpu draws ink meshes (tiny-skia doesn't); without a GPU the logic still runs on tiny-skia.
    let size = Size::new(1400.0, 900.0);
    let mut h = Harness::new(App::new(&root), "wgpu", size, 1.0).or_else(|| Harness::new(App::new(&root), "tiny-skia", size, 1.0)).expect("a renderer");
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

/// A click in the middle of the control with this id.
fn click_on(h: &mut Harness, id: iced::widget::Id) {
    let b = h.bounds_of(id.clone()).unwrap_or_else(|| panic!("{id:?} shown"));
    h.click(b.center());
}

/// The first main page: (notebook, sheet id, window point at page point (fx, fy) of its size).
fn first_page(h: &Harness, fx: f32, fy: f32) -> (String, String, Point) {
    let o = open(h);
    let p = o.pages.pages.iter().find(|p| p.placed.side == 0 && !p.placed.is_board()).expect("a page");
    let r = p.placed.rect;
    let cam = o.camera;
    let at = cam.to_screen(Rectangle::new(cam.origin, cam.viewport), r.x0 + r.width() * fx, r.y0 + r.height() * fy);
    (o.id.clone(), p.placed.sheet_id.clone(), at)
}

/// The strokes stored on a sheet (after the background saves are done).
fn strokes(h: &Harness, nb: &str, sheet: &str) -> Vec<n0te_core::sheet::Stroke> {
    assert!(n0te_desktop::saver::flush(), "pages stored");
    h.app.lib.load_sheet(nb, sheet).unwrap().strokes()
}

fn drag(h: &mut Harness, from: Point, to: Point, steps: usize) {
    h.press_at(from);
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        h.move_to(Point::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t));
    }
    h.release();
}

fn shots() -> std::path::PathBuf {
    let d = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("tablet-shots");
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn a_mouse_drag_writes_a_stroke_undo_and_redo() {
    let mut h = opened("ink");
    let (nb, sheet, a) = first_page(&h, 0.3, 0.6);
    let before = strokes(&h, &nb, &sheet).len();
    drag(&mut h, a, Point::new(a.x + 160.0, a.y + 30.0), 12);
    let after = strokes(&h, &nb, &sheet);
    assert_eq!(after.len(), before + 1, "one stroke stored");
    let s = after.iter().max_by_key(|s| s.points.len()).unwrap();
    assert!(s.points.len() >= 8, "samples kept: {}", s.points.len());
    h.screenshot(shots().join("tablet-01-ink.png"));
    h.message(Message::Tablet(Msg::Undo));
    assert_eq!(strokes(&h, &nb, &sheet).len(), before, "undo takes it back");
    h.message(Message::Tablet(Msg::Redo));
    assert_eq!(strokes(&h, &nb, &sheet).len(), before + 1, "redo brings it again");
}

#[test]
fn pen_events_carry_pressure_and_the_eraser_end_erases() {
    let mut h = opened("pen");
    let (nb, sheet, a) = first_page(&h, 0.5, 0.75);
    let old: Vec<String> = strokes(&h, &nb, &sheet).into_iter().map(|s| s.id).collect();
    let before = old.len();
    let sample = |x: f32, p: f32, t: u32| Sample { x: a.x + x, y: a.y, pressure: p, tilt: (0.0, 0.0), t_ms: t };
    let ev = |phase, samples: Vec<Sample>, eraser| PenEvent { phase, samples, eraser, barrel: false, button2: false, real: true };
    // A ballpoint, so the stored pressure is the pen's (the fountain pen reshapes it).
    h.message(Message::Tablet(Msg::Pen(n0te_core::pens::PenType::Ballpoint)));
    h.message(Message::Pen(ev(Phase::Down, vec![sample(0.0, 0.2, 1000)], false)));
    h.message(Message::Pen(ev(Phase::Move, (1..20).map(|i| sample(i as f32 * 6.0, 0.2 + i as f32 * 0.04, 1000 + i * 8)).collect(), false)));
    h.message(Message::Pen(ev(Phase::Up, vec![sample(120.0, 0.95, 1170)], false)));
    let after = strokes(&h, &nb, &sheet);
    assert_eq!(after.len(), before + 1);
    let s = after.iter().find(|s| !old.contains(&s.id)).expect("the new stroke");
    let (p0, p1) = (s.points.first().unwrap().pressure, s.points.last().unwrap().pressure);
    assert!(p0 < 0.3 && p1 > 0.8, "pressure follows the pen: {p0} → {p1}");
    assert!(s.points[5].t_ms > s.points[1].t_ms, "times count up");
    // The eraser end across it takes the whole stroke.
    h.message(Message::Pen(ev(Phase::Down, vec![sample(60.0, 0.5, 2000)], true)));
    h.message(Message::Pen(ev(Phase::Move, vec![sample(61.0, 0.5, 2010)], true)));
    h.message(Message::Pen(ev(Phase::Up, vec![sample(62.0, 0.5, 2020)], true)));
    assert_eq!(strokes(&h, &nb, &sheet).len(), before, "erased");
}

#[test]
fn the_barrel_button_does_what_it_is_set_to() {
    let mut h = opened("barrel");
    let (nb, sheet, a) = first_page(&h, 0.5, 0.75);
    let old: Vec<String> = strokes(&h, &nb, &sheet).into_iter().map(|s| s.id).collect();
    let sample = |x: f32, t: u32| Sample { x: a.x + x, y: a.y, pressure: 0.5, tilt: (0.0, 0.0), t_ms: t };
    let stroke = |h: &mut Harness, barrel: bool, t0: u32| {
        let ev = |phase, samples: Vec<Sample>| PenEvent { phase, samples, eraser: false, barrel, button2: false, real: true };
        h.message(Message::Pen(ev(Phase::Down, vec![sample(0.0, t0)])));
        h.message(Message::Pen(ev(Phase::Move, (1..12).map(|i| sample(i as f32 * 8.0, t0 + i * 8)).collect())));
        h.message(Message::Pen(ev(Phase::Up, vec![sample(100.0, t0 + 100)])));
    };
    // Set to mark: held, the pen draws with the marker for that stroke; the tool stays the pen.
    h.message(Message::Tablet(Msg::Barrel("mark")));
    assert_eq!(h.app.tablet.barrel, "mark");
    stroke(&mut h, true, 1000);
    let s = strokes(&h, &nb, &sheet);
    let new = s.iter().find(|st| !old.contains(&st.id)).expect("drawn");
    assert_eq!(new.brush.base_kind(), n0te_core::ink::KIND_MARKER, "with the marker");
    assert_eq!(h.app.tablet.tool, Tool::Pen, "the pen is still the tool");
    // Set to nothing: held, the pen just writes.
    h.message(Message::Tablet(Msg::Barrel("none")));
    let before = strokes(&h, &nb, &sheet).len();
    stroke(&mut h, true, 3000);
    assert_eq!(strokes(&h, &nb, &sheet).len(), before + 1, "written, nothing erased");
    // Set to erase (as it always did): held, it takes the strokes it crosses.
    h.message(Message::Tablet(Msg::Barrel("erase")));
    stroke(&mut h, true, 5000);
    assert!(strokes(&h, &nb, &sheet).len() < before + 1, "erased");
}

#[test]
fn a_finger_tap_follows_a_link_in_a_pdf() {
    use iced::touch::{Event as T, Finger};
    // The mouse writes in n0te Tablet (it stands in for the pen); a finger tap follows a link,
    // as on the tablet where fingers don't write. Links did nothing in n0te Tablet.
    let mut h = opened("pdflink");
    let file = h.app.root.join("Skript.pdf");
    std::fs::write(&file, harness::chapters_pdf()).unwrap();
    // From the library: a notebook of its own (into an open one it would go as pages).
    h.message(Message::Back);
    h.events(&[]);
    h.message(Message::ImportPdf(file));
    let id = h.app.entries.iter().find(|e| e.title.contains("Skript")).expect("imported").id.clone();
    h.message(Message::Open(id));
    h.events(&[]);
    h.frame();
    let first = open(&h).pages.pages.iter().find(|p| p.placed.spec.pdf.as_ref().is_some_and(|p| p.1 == 0)).unwrap().placed.clone();
    let cam = open(&h).camera;
    let view = Rectangle::new(cam.origin, cam.viewport);
    let at = cam.to_screen(view, first.rect.x0 + 150.0, first.rect.y0 + 132.0);
    h.events(&[iced::Event::Touch(T::FingerPressed { id: Finger(7), position: at })]);
    h.events(&[iced::Event::Touch(T::FingerLifted { id: Finger(7), position: at })]);
    // Followed: beside, in a second pane (the default; "here" jumps, see tests/ui.rs).
    assert!(matches!(&h.app.screen, Screen::Notebook(s) if s.panes.len() == 2), "the link opened beside");
}

#[test]
fn the_lasso_selects_and_delete_removes() {
    let mut h = opened("lasso");
    // Low on the page but on screen (the tool bar may take two rows).
    let (nb, sheet, a) = first_page(&h, 0.4, 0.75);
    let before = strokes(&h, &nb, &sheet).len();
    drag(&mut h, a, Point::new(a.x + 80.0, a.y), 6);
    assert_eq!(strokes(&h, &nb, &sheet).len(), before + 1);
    h.message(Message::Tablet(Msg::Tool(Tool::Lasso)));
    // A loop around the new stroke.
    let pts = [(-20.0, -20.0), (100.0, -20.0), (100.0, 20.0), (-20.0, 20.0), (-20.0, -19.0)];
    h.press_at(Point::new(a.x + pts[0].0, a.y + pts[0].1));
    for (x, y) in &pts[1..] {
        h.move_to(Point::new(a.x + x, a.y + y));
    }
    h.release();
    let sel = h.app.tablet.selection.clone().expect("something selected");
    assert_eq!(sel.ids.len(), 1, "just the new stroke");
    h.screenshot(shots().join("tablet-02-lasso.png"));
    h.message(Message::Tablet(Msg::DeleteSelection));
    assert_eq!(strokes(&h, &nb, &sheet).len(), before, "deleted");
}

#[test]
fn a_rectangle_selects_what_it_covers() {
    let mut h = opened("rect");
    let (nb, sheet, a) = first_page(&h, 0.4, 0.75);
    let old: Vec<String> = strokes(&h, &nb, &sheet).into_iter().map(|s| s.id).collect();
    drag(&mut h, a, Point::new(a.x + 80.0, a.y), 6);
    drag(&mut h, Point::new(a.x, a.y + 60.0), Point::new(a.x + 80.0, a.y + 60.0), 6);
    let new: Vec<String> = strokes(&h, &nb, &sheet).into_iter().map(|s| s.id).filter(|id| !old.contains(id)).collect();
    assert_eq!(new.len(), 2);
    h.message(Message::Tablet(Msg::Tool(Tool::Rect)));
    // A box around the upper stroke only, dragged corner to corner.
    drag(&mut h, Point::new(a.x - 20.0, a.y - 20.0), Point::new(a.x + 100.0, a.y + 25.0), 4);
    let sel = h.app.tablet.selection.clone().expect("something selected");
    assert_eq!(sel.ids.len(), 1, "just the upper stroke: {:?}", sel.ids);
    assert!(new.contains(&sel.ids[0]));
    assert_eq!(h.app.tablet.tool, Tool::Rect, "the tool stays the rectangle");
    assert_eq!(h.app.chrome.select_last, Some(Tool::Rect), "the selection button remembers it");
    h.screenshot(shots().join("tablet-02b-rect.png"));
}

#[test]
fn one_finger_pans_two_fingers_zoom() {
    use iced::touch::{Event as T, Finger};
    let mut h = opened("touch");
    let c0 = open(&h).camera;
    let mid = Point::new(c0.origin.x + c0.viewport.width / 2.0, c0.origin.y + c0.viewport.height / 2.0);
    h.events(&[iced::Event::Touch(T::FingerPressed { id: Finger(1), position: mid })]);
    h.events(&[iced::Event::Touch(T::FingerMoved { id: Finger(1), position: Point::new(mid.x, mid.y - 120.0) })]);
    h.events(&[iced::Event::Touch(T::FingerLifted { id: Finger(1), position: Point::new(mid.x, mid.y - 120.0) })]);
    let c1 = open(&h).camera;
    assert!((c1.y - c0.y) * c0.zoom > 100.0, "panned down the page: {} → {}", c0.y, c1.y);
    let (a, b) = (Point::new(mid.x - 50.0, mid.y), Point::new(mid.x + 50.0, mid.y));
    h.events(&[iced::Event::Touch(T::FingerPressed { id: Finger(2), position: a }), iced::Event::Touch(T::FingerPressed { id: Finger(3), position: b })]);
    h.events(&[iced::Event::Touch(T::FingerMoved { id: Finger(3), position: Point::new(mid.x + 150.0, mid.y) })]);
    h.events(&[iced::Event::Touch(T::FingerLifted { id: Finger(2), position: a }), iced::Event::Touch(T::FingerLifted { id: Finger(3), position: b })]);
    let c2 = open(&h).camera;
    assert!(c2.zoom > c1.zoom * 1.5, "zoomed in: {} → {}", c1.zoom, c2.zoom);
}

#[test]
fn a_selection_moves_copies_and_pastes() {
    let mut h = opened("move");
    let (nb, sheet, a) = first_page(&h, 0.3, 0.8);
    let old: Vec<String> = strokes(&h, &nb, &sheet).into_iter().map(|s| s.id).collect();
    drag(&mut h, a, Point::new(a.x + 60.0, a.y), 6);
    let new_id = strokes(&h, &nb, &sheet).into_iter().find(|s| !old.contains(&s.id)).unwrap().id;
    h.message(Message::Tablet(Msg::Tool(Tool::Lasso)));
    let pts = [(-15.0, -15.0), (75.0, -15.0), (75.0, 15.0), (-15.0, 15.0), (-15.0, -14.0)];
    h.press_at(Point::new(a.x + pts[0].0, a.y + pts[0].1));
    for (x, y) in &pts[1..] {
        h.move_to(Point::new(a.x + x, a.y + y));
    }
    h.release();
    assert!(h.app.tablet.selection.is_some());
    let x_before = strokes(&h, &nb, &sheet).into_iter().find(|s| s.id == new_id).unwrap().bounds.x0;
    // Drag from inside the selection: it moves 50 px right (zoom 1 here: 50 points, roughly).
    drag(&mut h, Point::new(a.x + 30.0, a.y), Point::new(a.x + 80.0, a.y), 5);
    let zoom = open(&h).camera.zoom;
    let x_after = strokes(&h, &nb, &sheet).into_iter().find(|s| s.id == new_id).unwrap().bounds.x0;
    assert!(((x_after - x_before) - 50.0 / zoom).abs() < 2.0, "moved by 50 px: {x_before} → {x_after} (zoom {zoom})");
    let n = strokes(&h, &nb, &sheet).len();
    h.message(Message::Tablet(Msg::Copy));
    h.message(Message::Tablet(Msg::Paste));
    let total: usize = open(&h).pages.pages.iter().map(|p| strokes(&h, &nb, &p.placed.sheet_id).len()).sum();
    assert!(total > n, "pasted somewhere in view");
    // Undo the paste, the move: back to where it was.
    h.message(Message::Tablet(Msg::Undo));
    h.message(Message::Tablet(Msg::Undo));
    let x_back = strokes(&h, &nb, &sheet).into_iter().find(|s| s.id == new_id).unwrap().bounds.x0;
    assert!((x_back - x_before).abs() < 0.5, "undo moves it back: {x_back} vs {x_before}");
}

/// Lassos the strokes in the box (window points) around `a`.
fn lasso_around(h: &mut Harness, a: Point, w: f32) {
    h.message(Message::Tablet(Msg::Tool(Tool::Lasso)));
    let pts = [(-15.0, -15.0), (w + 15.0, -15.0), (w + 15.0, 15.0), (-15.0, 15.0), (-15.0, -14.0)];
    h.press_at(Point::new(a.x + pts[0].0, a.y + pts[0].1));
    for (x, y) in &pts[1..] {
        h.move_to(Point::new(a.x + x, a.y + y));
    }
    h.release();
}

#[test]
fn a_move_the_system_cancels_leaves_the_selection_and_the_next_stroke_is_stored() {
    let mut h = opened("cancelmove");
    let (nb, sheet, a) = first_page(&h, 0.3, 0.8);
    drag(&mut h, a, Point::new(a.x + 60.0, a.y), 6);
    lasso_around(&mut h, a, 60.0);
    assert!(h.app.tablet.selection.is_some());
    let before = strokes(&h, &nb, &sheet);
    // The pen goes down on the selection and moves it, then Windows takes the pen away.
    let ev = |phase, x: f32, y: f32, t: u32| Message::Pen(PenEvent { phase, samples: vec![Sample { x, y, pressure: 0.5, tilt: (0.0, 0.0), t_ms: t }], eraser: false, barrel: false, button2: false, real: true });
    h.message(ev(Phase::Down, a.x + 30.0, a.y, 100));
    h.message(ev(Phase::Move, a.x + 60.0, a.y + 20.0, 120));
    h.message(Message::Pen(PenEvent { phase: Phase::Cancel, samples: Vec::new(), eraser: false, barrel: false, button2: false, real: true }));
    assert!(!h.app.tablet.busy(), "nothing under way after the cancel");
    assert!(open(&h).pages.erasing.borrow().is_empty() && open(&h).pages.live.borrow().is_empty(), "the selection shows where it was");
    let unchanged = strokes(&h, &nb, &sheet);
    assert_eq!(unchanged.iter().map(|s| (s.id.clone(), s.bounds.x0)).collect::<Vec<_>>(), before.iter().map(|s| (s.id.clone(), s.bounds.x0)).collect::<Vec<_>>(), "nothing moved");
    // The next stroke (elsewhere) is written as usual.
    h.message(Message::Tablet(Msg::Tool(Tool::Pen)));
    let b = Point::new(a.x, a.y - 120.0);
    drag(&mut h, b, Point::new(b.x + 80.0, b.y), 6);
    assert_eq!(strokes(&h, &nb, &sheet).len(), before.len() + 1, "the new stroke is stored");
}

#[test]
fn undo_and_a_selection_stay_with_their_notebook() {
    let mut h = opened("forget");
    let (nb, sheet, a) = first_page(&h, 0.3, 0.8);
    drag(&mut h, a, Point::new(a.x + 60.0, a.y), 6);
    lasso_around(&mut h, a, 60.0);
    assert!(h.app.tablet.selection.is_some());
    let n = strokes(&h, &nb, &sheet).len();
    // Another notebook: Delete and undo there must not touch the first one.
    let other = {
        let lib = &h.app.lib;
        let o = lib.create_notebook("Zweites").unwrap();
        o.add_sheet(None, 0, &n0te_core::notebook::SheetSpec::a4(n0te_core::notebook::Background::Grid)).unwrap();
        lib.save_notebook(&o).unwrap();
        o.id()
    };
    h.message(Message::Back);
    h.message(Message::Open(other));
    h.events(&[]);
    let delete = match h.key_event(iced::keyboard::Key::Named(iced::keyboard::key::Named::Delete), None)[0].clone() {
        iced::Event::Keyboard(e) => e,
        _ => unreachable!(),
    };
    h.message(Message::Key(delete));
    h.message(Message::Tablet(Msg::Undo));
    h.message(Message::Tablet(Msg::Undo));
    assert_eq!(strokes(&h, &nb, &sheet).len(), n, "the first notebook is as it was");
    assert!(h.app.tablet.selection.is_none() && !h.app.tablet.can_undo());
}

#[test]
fn a_graph_inserted_and_changed_on_the_tablet_is_undone_step_by_step() {
    let mut h = opened("plotundo");
    let (nb, sheet, _) = first_page(&h, 0.5, 0.5);
    let plots = |h: &Harness| {
        assert!(n0te_desktop::saver::flush());
        h.app.lib.load_sheet(&nb, &sheet).unwrap().plots()
    };
    let before = plots(&h).len();
    h.message(Message::InsertPlot);
    assert!(h.app.plot_edit.is_some(), "its panel opened");
    h.message(Message::Plot(n0te_desktop::plots::Msg::Cancel));
    assert_eq!(plots(&h).len(), before + 1, "stored at once");
    // The new graph opens again from the page at once (its file may still be on its way).
    let id = plots(&h).last().unwrap().id.clone();
    h.message(Message::EditPlot(sheet.clone(), id));
    assert!(h.app.plot_edit.is_some());
    h.message(Message::Plot(n0te_desktop::plots::Msg::Cancel));
    h.message(Message::Tablet(Msg::Undo));
    assert_eq!(plots(&h).len(), before, "undo takes the graph away again");
    h.message(Message::Tablet(Msg::Redo));
    assert_eq!(plots(&h).len(), before + 1);
}

#[test]
fn a_selection_shows_its_actions_beside_it_and_they_act() {
    let mut h = opened("selbar");
    let (nb, sheet, a) = first_page(&h, 0.3, 0.6);
    drag(&mut h, a, Point::new(a.x + 60.0, a.y), 6);
    let n = strokes(&h, &nb, &sheet).len();
    lasso_around(&mut h, a, 60.0);
    let (_, bar) = h.app.selection_bar().expect("the selection's bar");
    assert!(bar.y + bar.height < a.y, "above the selection: {bar:?} vs {a:?}");
    // Icons with a small label under them, as on the tablet.
    let at = h.find(n0te_desktop::i18n::tr("Löschen")).expect("Löschen in the bar");
    assert!(bar.contains(at.center()), "it is the bar's");
    h.click(at.center());
    assert_eq!(strokes(&h, &nb, &sheet).len(), n - 1, "deleted");
    assert!(h.app.tablet.selection.is_none() && h.app.selection_bar().is_none());
}

/// 0.53.0: the bar keeps the colours, copy, cut, delete and the picture; the rest is in "Mehr",
/// only what applies (no line for a marker, no video without one), and an action closes it.
#[test]
fn the_selections_more_menu_holds_the_rest() {
    use n0te_desktop::editor::{self, Menu};
    use n0te_desktop::i18n::tr;
    use n0te_desktop::tablet::toolbar::tool_id;
    let mut h = opened("selmore");
    let (_, _, a) = first_page(&h, 0.3, 0.6);
    drag(&mut h, a, Point::new(a.x + 60.0, a.y), 6);
    lasso_around(&mut h, a, 60.0);
    let (_, bar) = h.app.selection_bar().expect("the selection's bar");
    for gone in ["Formel", "Linie", "Pfeil", "Begradigen"] {
        assert!(h.find(tr(gone)).is_none_or(|r| !bar.contains(r.center())), "{gone} is in Mehr now");
    }
    let more = h.bounds_of(tool_id("more")).expect("Mehr in the bar");
    assert!(bar.contains(more.center()));
    h.click(more.center());
    assert_eq!(h.app.chrome.menu.map(|(m, _)| m), Some(Menu::SelMore));
    for there in ["Als Formel (LaTeX)", "Begradigen", "Linie", "Pfeil"] {
        assert!(h.find(tr(there)).is_some(), "{there} in Mehr");
    }
    assert!(h.find(tr("Zur Videostelle")).is_none(), "not written at a video");
    // "Pfeil" opens the arrowheads in its place, "‹" goes back.
    let arrows = h.bounds_of(tool_id("arrows")).unwrap();
    h.click(arrows.center());
    assert_eq!(h.app.chrome.menu.map(|(m, _)| m), Some(Menu::Arrows));
    assert!(h.find(tr("An beiden Enden")).is_some());
    let back = h.find(tr("Pfeil")).expect("the back row");
    h.click(back.center());
    assert_eq!(h.app.chrome.menu.map(|(m, _)| m), Some(Menu::SelMore));
    // An action closes the menu.
    let straighten = h.find(tr("Begradigen")).unwrap();
    h.click(straighten.center());
    assert_eq!(h.app.chrome.menu, None);
    // A marker's stroke can't take a line: no "Linie".
    h.message(Message::Chrome(editor::Msg::Close));
    h.message(Message::Tablet(Msg::ClearSelection));
    h.message(Message::Tablet(Msg::Tool(Tool::Marker)));
    let b = Point::new(a.x, a.y + 80.0);
    drag(&mut h, b, Point::new(b.x + 60.0, b.y), 6);
    lasso_around(&mut h, b, 60.0);
    let more = h.bounds_of(tool_id("more")).expect("Mehr");
    h.click(more.center());
    assert!(h.find(tr("Pfeil")).is_some() && h.find(tr("Linie")).is_none(), "no line for the marker");
}

/// Recolouring what is selected (its bar's colours or the bar's) changes only the selection:
/// the pen keeps its colour and the tool stays.
#[test]
fn recolouring_a_selection_leaves_the_pens_colour_alone() {
    let mut h = opened("recolour");
    let (nb, sheet, a) = first_page(&h, 0.3, 0.6);
    h.message(Message::Tablet(Msg::Color(0)));
    drag(&mut h, a, Point::new(a.x + 60.0, a.y), 6);
    lasso_around(&mut h, a, 60.0);
    let sel = h.app.tablet.selection.clone().expect("selected");
    let ink = h.app.tablet.ink();
    // The selection's own swatches.
    h.message(Message::Tablet(Msg::Recolor(0xFF1E5BD8)));
    let colour_of = |h: &Harness| strokes(h, &nb, &sheet).into_iter().filter(|s| sel.ids.contains(&s.id)).map(|s| s.brush.color & 0x00FF_FFFF).collect::<Vec<_>>();
    assert!(colour_of(&h).iter().all(|c| *c == 0x1E5BD8), "recoloured: {:?}", colour_of(&h));
    assert_eq!((h.app.tablet.ink(), h.app.tablet.set().color), (ink, 0), "the pen keeps its colour");
    // A colour of the bar while something is selected: the same.
    h.message(Message::Tablet(Msg::Color(2)));
    let red = h.app.tablet.slot_ink(2) & 0x00FF_FFFF;
    assert!(colour_of(&h).iter().all(|c| *c == red), "recoloured again");
    assert_eq!(h.app.tablet.set().color, 0, "the bar's colour stays");
    assert_eq!(h.app.tablet.tool, Tool::Lasso, "and the tool");
    assert!(h.app.tablet.selection.is_some());
    // Nothing selected: a colour picks the pen's again.
    h.message(Message::Tablet(Msg::ClearSelection));
    h.message(Message::Tablet(Msg::Color(2)));
    assert_eq!((h.app.tablet.set().color, h.app.tablet.tool), (2, Tool::Pen));
}

#[test]
fn a_slanted_line_of_writing_is_put_level() {
    let mut h = opened("straighten");
    let (nb, sheet, a) = first_page(&h, 0.2, 0.75);
    // Eight "letters" (zigzags 12 px tall) along a line 10° down to the right.
    let tilt = 10f32.to_radians();
    let at = |x: f32, y: f32| Point::new(a.x + x * tilt.cos() - y * tilt.sin(), a.y + x * tilt.sin() + y * tilt.cos());
    let before: Vec<String> = strokes(&h, &nb, &sheet).into_iter().map(|s| s.id).collect();
    for i in 0..8 {
        let x = i as f32 * 16.0;
        let pts = [(0.0, 0.0), (3.0, -12.0), (6.0, 0.0), (9.0, -12.0), (12.0, 0.0)];
        h.press_at(at(x + pts[0].0, pts[0].1));
        for &(dx, dy) in &pts[1..] {
            h.move_to(at(x + dx, dy));
        }
        h.release();
    }
    let mine = |h: &Harness| -> Vec<n0te_core::sheet::Stroke> { strokes(h, &nb, &sheet).into_iter().filter(|s| !before.contains(&s.id)).collect() };
    let slope_of = |ss: &[n0te_core::sheet::Stroke]| {
        let refs: Vec<&[n0te_core::ink::InkPoint]> = ss.iter().map(|s| s.points.as_slice()).collect();
        n0te_core::inklines::slope(&refs).unwrap().to_degrees()
    };
    assert!((slope_of(&mine(&h)) - 10.0).abs() < 2.0, "written at 10°: {}", slope_of(&mine(&h)));
    // A lasso around all of it, then "Gerade".
    h.message(Message::Tablet(Msg::Tool(Tool::Lasso)));
    let ring = [at(-20.0, -40.0), at(150.0, -40.0), at(150.0, 25.0), at(-20.0, 25.0), at(-20.0, -39.0)];
    h.press_at(ring[0]);
    for p in &ring[1..] {
        h.move_to(*p);
    }
    h.release();
    assert_eq!(h.app.tablet.selection.as_ref().map(|s| s.ids.len()), Some(8), "the eight letters");
    h.message(Message::Tablet(Msg::Straighten));
    let level = slope_of(&mine(&h));
    assert!(level.abs() < 1.0, "level now: {level}°");
}

#[test]
fn selected_lines_get_arrowheads_and_lose_them_again() {
    let mut h = opened("arrowheads");
    let (nb, sheet, a) = first_page(&h, 0.3, 0.6);
    // A straight line, 160 px long (zoom 1: 160 pt).
    drag(&mut h, a, Point::new(a.x + 160.0, a.y), 10);
    let before: Vec<String> = strokes(&h, &nb, &sheet).into_iter().map(|s| s.id).collect();
    let n = before.len();
    h.message(Message::Tablet(Msg::Tool(Tool::Lasso)));
    lasso_around(&mut h, a, 160.0);
    let picked = h.app.tablet.selection.as_ref().expect("the line is selected").ids.clone();
    assert_eq!(picked.len(), 1, "just the line");
    h.message(Message::Tablet(Msg::SetSelectionArrows(3)));
    let after = strokes(&h, &nb, &sheet);
    assert_eq!(after.len(), n + 2, "a head at each end");
    // The heads point out of the line: their points at its ends.
    let line = after.iter().find(|s| s.id == picked[0]).expect("the line stays");
    let e = n0te_core::arrows::ends(&line.points).unwrap();
    let made: Vec<&n0te_core::sheet::Stroke> = after.iter().filter(|s| !before.contains(&s.id)).collect();
    assert_eq!(made.len(), 2);
    let mid = ((e.start.x + e.end.x) / 2.0, (e.start.y + e.end.y) / 2.0);
    let dist = |p: &n0te_core::ink::InkPoint| (p.x - mid.0).hypot(p.y - mid.1);
    for (x, y) in [(e.start.x, e.start.y), (e.end.x, e.end.y)] {
        let h = made.iter().find(|s| (s.points[6].x - x).hypot(s.points[6].y - y) < 1.0).unwrap_or_else(|| panic!("a head's point at ({x}, {y})"));
        // Pointing out: its legs reach back toward the middle of the line.
        assert!(dist(&h.points[0]) < dist(&h.points[6]) && dist(&h.points[13]) < dist(&h.points[6]), "the head at ({x}, {y}) points out of the line");
    }
    // Selected again with its heads, "Keine" takes them away.
    lasso_around(&mut h, Point::new(a.x - 30.0, a.y), 220.0);
    h.message(Message::Tablet(Msg::SetSelectionArrows(0)));
    assert_eq!(strokes(&h, &nb, &sheet).len(), n, "the heads are gone, the line stays");
}

#[test]
fn picking_a_line_keeps_the_menu_open_and_ticks_it_at_once() {
    use n0te_desktop::editor::Menu;
    use n0te_desktop::tablet::toolbar::{selection_line, tool_id};
    let mut h = opened("linemenu");
    let (nb, sheet, a) = first_page(&h, 0.3, 0.6);
    drag(&mut h, a, Point::new(a.x + 60.0, a.y), 6);
    lasso_around(&mut h, a, 60.0);
    // 0.53.0: "Mehr" in the selection's bar, "Linie" in it opens the lines in its place.
    let more = h.bounds_of(tool_id("more")).expect("Mehr in the selection's bar");
    h.click(more.center());
    assert_eq!(h.app.chrome.menu.map(|(m, _)| m), Some(Menu::SelMore));
    let b = h.bounds_of(tool_id("line")).expect("Linie in Mehr");
    h.click(b.center());
    assert_eq!(h.app.chrome.menu.map(|(m, _)| m), Some(Menu::Line), "in the menu's place");
    assert_eq!(selection_line(&h.app), (1, 0, Some(0)), "a solid pen stroke");
    let picked = h.app.tablet.selection.as_ref().expect("a selection").ids.clone();
    let dotted = h.find(n0te_desktop::i18n::tr("Gepunktet")).expect("Gepunktet in the menu");
    h.click(dotted.center());
    // Still open, and it says the selection is dotted now (the page too).
    assert_eq!(h.app.chrome.menu.map(|(m, _)| m), Some(Menu::Line), "the menu stays open");
    assert_eq!(selection_line(&h.app).2, Some(2), "ticked at once");
    let s: Vec<_> = strokes(&h, &nb, &sheet).into_iter().filter(|st| picked.contains(&st.id)).collect();
    assert!(s.len() == 1 && s[0].brush.dash() == 2, "the stroke is dotted");
}

#[test]
fn the_tool_bar_fits_a_small_pen_laptop() {
    use n0te_desktop::editor;
    use n0te_desktop::tablet::toolbar::tool_id;
    let mut h = opened("narrowbar");
    // Wide: the whole bar in one row, as on the tablet.
    h.events(&[]);
    let one_row = open(&h).camera.origin.y;
    let width = 1200.0;
    h.size = Size::new(width, 800.0);
    h.events(&[]);
    h.events(&[]);
    let controls = || [tool_id("pen"), tool_id("eraser"), tool_id("select"), tool_id("laser"), tool_id("text"), tool_id("color-5"), tool_id("width-3"), editor::id("back"), editor::id("undo"), editor::id("ruler"), editor::id("loupe"), editor::id("add"), editor::id("share"), n0te_desktop::split::button_id()];
    for tool in [Tool::Pen, Tool::Eraser, Tool::Lasso, Tool::Text] {
        h.message(Message::Tablet(Msg::Tool(tool)));
        h.events(&[]);
        for id in controls() {
            let r = h.bounds_of(id.clone()).unwrap_or_else(|| panic!("{id:?} shows"));
            assert!(r.x >= 0.0 && r.x + r.width <= width, "{id:?} fits: {r:?}");
        }
    }
    // Too narrow for one row: two bars (the pens in the second), and they keep their height
    // whatever the tool: the pages don't jump.
    let top = open(&h).camera.origin.y;
    assert!(top > one_row + 30.0, "two bars: {top} vs {one_row}");
    let pen = h.bounds_of(tool_id("pen")).unwrap();
    let back = h.bounds_of(editor::id("back")).unwrap();
    assert!(pen.y > back.y + back.height, "the pens below the first bar");
    h.message(Message::Tablet(Msg::Tool(Tool::Pen)));
    h.events(&[]);
    assert_eq!(open(&h).camera.origin.y, top);
}

#[test]
fn the_pen_tools_open_their_menus_on_a_second_click_or_a_right_click() {
    use n0te_desktop::editor::{self, Menu};
    use n0te_desktop::tablet::toolbar::tool_id;
    let mut h = opened("toolmenus");
    let menu = |h: &Harness| h.app.chrome.menu.map(|(m, _)| m);
    let pen = h.bounds_of(tool_id("pen")).expect("the pen");
    // The pen is chosen: a click opens its menu, a click beside it closes it.
    h.click(pen.center());
    assert_eq!(menu(&h), Some(Menu::Pen));
    assert!(h.find(n0te_desktop::i18n::tr("Füller einstellen")).is_some(), "the fountain pen's options a step in");
    h.click(Point::new(900.0, 600.0));
    assert_eq!(menu(&h), None);
    // The eraser: the first click picks it, the second opens its menu; a way in it closes it.
    let eraser = h.bounds_of(tool_id("eraser")).unwrap();
    h.click(eraser.center());
    assert_eq!((h.app.tablet.tool, menu(&h)), (Tool::Eraser, None));
    h.click(eraser.center());
    assert_eq!(menu(&h), Some(Menu::Eraser));
    let area = h.bounds_of(tool_id("eraser-area")).expect("the area eraser");
    h.click(area.center());
    assert_eq!((h.app.tablet.eraser_mode, menu(&h)), (n0te_desktop::tablet::EraserMode::Area, None));
    // A right click on a width opens its slider; on the ruler, the instruments.
    let width = h.bounds_of(tool_id("width-2")).unwrap();
    h.right_click(width.center());
    assert_eq!(menu(&h), Some(Menu::Width(2)));
    h.message(Message::Chrome(editor::Msg::Close));
    let ruler = h.bounds_of(editor::id("ruler")).unwrap();
    h.right_click(ruler.center());
    assert_eq!(menu(&h), Some(Menu::Instrument));
    let geo = h.find(n0te_desktop::i18n::tr("Geodreieck")).expect("Geodreieck");
    h.click(geo.center());
    assert_eq!((h.app.tablet.instrument, menu(&h)), (1, None));
    assert!(h.app.tablet.ruler.is_some(), "laid down");
    // While a menu is open the pen doesn't write: the page under it takes no ink.
    h.right_click(width.center());
    assert!(h.app.ink_areas().is_empty());
}

#[test]
fn the_laser_clicked_again_or_right_clicked_opens_its_look_and_points_in_it() {
    use n0te_core::laser::{COLOURS, Trail};
    use n0te_desktop::editor::{self, Menu};
    use n0te_desktop::laser_ui;
    use n0te_desktop::tablet::toolbar::tool_id;
    let mut h = opened("lasermenu");
    let menu = |h: &Harness| h.app.chrome.menu.map(|(m, _)| m);
    let laser = h.bounds_of(tool_id("laser")).expect("the laser");
    // The first click picks it, the second opens its look.
    h.click(laser.center());
    assert_eq!((h.app.tablet.tool, menu(&h)), (Tool::Laser, None));
    h.click(laser.center());
    assert_eq!(menu(&h), Some(Menu::Laser));
    let yellow = h.bounds_of(laser_ui::id("colour-3")).expect("the colours");
    h.click(yellow.center());
    let long = h.bounds_of(laser_ui::id("trail-long")).expect("the trails");
    h.click(long.center());
    let big = h.bounds_of(laser_ui::id("size-2")).expect("the sizes");
    h.click(big.center());
    assert_eq!(menu(&h), Some(Menu::Laser), "it stays open while choosing");
    let look = h.app.settings.laser;
    assert_eq!((look.colour, look.trail, look.size), (COLOURS[3], Trail::Long, n0te_core::laser::SIZES[2]));
    h.message(Message::Chrome(editor::Msg::Close));
    // A right click opens it too (with another tool chosen).
    h.message(Message::Tablet(Msg::Tool(Tool::Pen)));
    let laser = h.bounds_of(tool_id("laser")).unwrap();
    h.right_click(laser.center());
    assert_eq!(menu(&h), Some(Menu::Laser));
    h.message(Message::Chrome(editor::Msg::Close));
    // Pointing: the pointer has the look.
    h.message(Message::Tablet(Msg::Tool(Tool::Laser)));
    let (_, _, at) = first_page(&h, 0.5, 0.4);
    h.message(Message::Tablet(Msg::Tool(Tool::Laser)));
    drag(&mut h, at, Point::new(at.x + 60.0, at.y + 20.0), 6);
    let o = open(&h);
    let own = o.pages.own_laser.borrow();
    assert!(own.sheet_id.is_some(), "it pointed");
    assert_eq!(own.look, look);
}

/// "Bis Taste": every stroke of the laser stays (no dot, unfaded) until a key, the pen's button
/// or the laser button lets go of them; "Solange der Stift da ist": until the pen leaves.
#[test]
fn laser_strokes_stay_until_a_key_or_the_pen_leaves() {
    use n0te_core::laser::Trail;
    use n0te_desktop::tablet::toolbar::tool_id;
    let mut h = opened("laserstays");
    h.message(Message::Laser(n0te_desktop::laser_ui::Msg::Trail(Trail::Hold)));
    h.message(Message::Tablet(Msg::Tool(Tool::Laser)));
    let (_, _, at) = first_page(&h, 0.5, 0.4);
    drag(&mut h, at, Point::new(at.x + 60.0, at.y + 20.0), 6);
    drag(&mut h, Point::new(at.x, at.y + 60.0), Point::new(at.x + 60.0, at.y + 80.0), 6);
    let held = |h: &Harness| open(h).pages.own_laser.borrow().marks.held();
    assert_eq!(held(&h), 1, "the first stroke stays (the second is the current one)");
    assert!(h.app.laser_held());
    let now = n0te_desktop::pages::laser_now() + 30_000.0;
    let looks = open(&h).pages.own_laser.borrow_mut().looks(now);
    assert_eq!(looks.len(), 2, "both still drawn half a minute on");
    assert!(looks.iter().all(|(_, l)| l.dot.is_none() && l.pieces.iter().all(|p| p.alpha == 1.0)));
    // A key lets go of them: they fade, the others are told.
    let [press, _] = h.key_event(iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape), None);
    let iced::Event::Keyboard(press) = press else { unreachable!() };
    h.message(Message::Key(press));
    assert!(!h.app.laser_held());
    assert_eq!(open(&h).pages.own_laser.borrow().release_out, 3);
    assert!(open(&h).pages.own_laser.borrow_mut().looks(n0te_desktop::pages::laser_now() + 5000.0).iter().all(|(_, l)| l.pieces.is_empty()), "faded");
    // The laser button with strokes held lets go of them too (instead of opening its menu).
    drag(&mut h, at, Point::new(at.x + 60.0, at.y + 20.0), 6);
    drag(&mut h, Point::new(at.x, at.y + 60.0), Point::new(at.x + 60.0, at.y + 80.0), 6);
    assert!(h.app.laser_held());
    h.frame();
    let button = h.bounds_of(tool_id("laser")).unwrap();
    h.click(button.center());
    assert!(!h.app.laser_held() && h.app.chrome.menu.is_none());
    // "Solange der Stift da ist": the pen out of reach lets go.
    h.message(Message::Laser(n0te_desktop::laser_ui::Msg::Trail(Trail::Hover)));
    let ev = |phase, x: f32, t: u32| Message::Pen(PenEvent { phase, samples: vec![Sample { x: at.x + x, y: at.y, pressure: 0.5, tilt: (0.0, 0.0), t_ms: t }], eraser: false, barrel: false, button2: false, real: true });
    for k in 0..2u32 {
        h.message(ev(Phase::Down, 0.0, 100 + k * 100));
        h.message(ev(Phase::Move, 40.0, 120 + k * 100));
        h.message(ev(Phase::Up, 60.0, 140 + k * 100));
        h.message(ev(Phase::Hover, 70.0, 150 + k * 100));
    }
    assert!(h.app.laser_held(), "hovering: it stays");
    h.message(Message::Pen(PenEvent { phase: Phase::Leave, samples: Vec::new(), eraser: false, barrel: false, button2: false, real: true }));
    assert!(!h.app.laser_held(), "gone with the pen");
}

#[test]
fn n0te_tablet_writes_with_a_peer_id_of_its_own() {
    // n0te Laptop and n0te Tablet may run at once on one machine: one Loro peer id for both
    // would make clashing edits.
    let h = opened("peer");
    let laptop = Library::open(&h.app.root).unwrap().peer();
    assert_ne!(h.app.lib.peer(), laptop);
    assert_eq!(h.app.lib.peer(), Library::open_as(&h.app.root, "tablet").unwrap().peer());
}

#[test]
fn the_text_tool_makes_a_text_box_where_tapped() {
    let mut h = opened("text");
    let (_, _, a) = first_page(&h, 0.5, 0.5);
    h.message(Message::Tablet(Msg::Tool(Tool::Text)));
    h.click(a);
    h.events(&[]);
    assert!(h.app.editing.is_some(), "a text box is being edited");
}

#[test]
fn a_right_click_on_the_page_offers_what_can_go_there_and_typing_shows_the_text_tools() {
    use n0te_desktop::editor::{self, Menu};
    let mut h = opened("hold");
    let (nb, sheet, a) = first_page(&h, 0.5, 0.7);
    let before = strokes(&h, &nb, &sheet).len();
    h.right_click(a);
    assert_eq!(h.app.chrome.menu.map(|(m, _)| m), Some(Menu::Hold), "Android's hold menu");
    assert_eq!(strokes(&h, &nb, &sheet).len(), before, "no ink");
    let text = h.find(n0te_desktop::i18n::tr("Text")).expect("Text in the hold menu");
    h.click(text.center());
    h.events(&[]);
    assert!(h.app.chrome.menu.is_none() && h.app.editing.is_some(), "a text box there");
    // While it is typed in, the bar has the text tools instead of the pens.
    assert!(h.bounds_of(n0te_desktop::tablet::toolbar::tool_id("pen")).is_none());
    assert!(h.find("A+").is_some());
    h.message(Message::Chrome(editor::Msg::Wrap("**")));
    h.message(Message::DoneText);
    assert!(h.bounds_of(n0te_desktop::tablet::toolbar::tool_id("pen")).is_some(), "the pens are back");
}

#[test]
fn holding_the_pen_still_makes_a_wobbly_line_straight() {
    let mut h = opened("shape");
    let (nb, sheet, a) = first_page(&h, 0.2, 0.7);
    let old: Vec<String> = strokes(&h, &nb, &sheet).into_iter().map(|s| s.id).collect();
    h.press_at(a);
    for i in 1..=30 {
        let wobble = if i % 2 == 0 { 2.5 } else { -2.5 };
        h.move_to(Point::new(a.x + i as f32 * 8.0, a.y + wobble));
    }
    // Rest: after 0.5 s the hold check runs (frames while drawing) and the line snaps.
    std::thread::sleep(std::time::Duration::from_millis(650));
    h.message(Message::Tablet(Msg::Frame));
    h.release();
    let s = strokes(&h, &nb, &sheet).into_iter().find(|s| !old.contains(&s.id)).expect("stored");
    let (y0, y1) = s.points.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p.y), hi.max(p.y)));
    assert!(y1 - y0 < 1.0, "straight: y spread {} over {} points", y1 - y0, s.points.len());
    let (x0, x1) = s.points.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p.x), hi.max(p.x)));
    assert!(x1 - x0 > 150.0 / open(&h).camera.zoom, "as long as drawn");
}

/// A rectangle drawn and held forms while the pen is still down (a ring pulses out from the pen:
/// no buzz on a pen laptop) and is stored clean; a stroke that is no shape is looked at again
/// while the pen rests on (every 0.1 s, not once per rest).
#[test]
fn a_held_shape_forms_before_the_pen_lifts_and_a_resting_pen_is_looked_at_again() {
    let mut h = opened("held-shape");
    let (nb, sheet, a) = first_page(&h, 0.3, 0.55);
    let old: Vec<String> = strokes(&h, &nb, &sheet).into_iter().map(|s| s.id).collect();
    let corners = [(0.0, 0.0), (160.0, 0.0), (160.0, 100.0), (0.0, 100.0), (0.0, 0.0)];
    h.press_at(a);
    for w in corners.windows(2) {
        for i in 1..=10 {
            let t = i as f32 / 10.0;
            h.move_to(Point::new(a.x + w[0].0 + (w[1].0 - w[0].0) * t, a.y + w[0].1 + (w[1].1 - w[0].1) * t + if i % 2 == 0 { 1.5 } else { -1.5 }));
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(600));
    h.message(Message::Tablet(Msg::Frame));
    assert!(h.app.tablet.pulse.is_some(), "snapped while held: the ring pulses");
    h.release();
    let s = strokes(&h, &nb, &sheet).into_iter().find(|s| !old.contains(&s.id)).expect("stored");
    let (x0, x1) = s.points.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p.x), hi.max(p.x)));
    let (y0, y1) = s.points.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p.y), hi.max(p.y)));
    assert!(s.points.iter().all(|p| (p.x - x0).abs().min((p.x - x1).abs()).min((p.y - y0).abs()).min((p.y - y1).abs()) < 0.01), "a clean rectangle");
    // The ring fades by itself.
    std::thread::sleep(n0te_desktop::tablet::PULSE);
    h.message(Message::Tablet(Msg::Frame));
    assert!(h.app.tablet.pulse.is_none());

    // A wave is no shape: nothing snaps, and the check comes again soon (not only at the arrow hold).
    let b = Point::new(a.x, a.y + 160.0);
    h.press_at(b);
    for i in 1..=40 {
        h.move_to(Point::new(b.x + i as f32 * 6.0, b.y + 25.0 * (i as f32 / 3.0).sin()));
    }
    std::thread::sleep(std::time::Duration::from_millis(560));
    h.message(Message::Tablet(Msg::Frame));
    assert!(h.app.tablet.pulse.is_none(), "no shape");
    let next = h.app.tablet_due().expect("still looking");
    assert!(next <= std::time::Instant::now() + std::time::Duration::from_millis(160), "again within a tenth of a second or so");
    h.release();
}

/// Like [`opened`], with `prep` changing the library first (before anything is kept open).
fn opened_after(tag: &str, prep: impl FnOnce(&Library, &str)) -> Harness {
    assert!(n0te_desktop::set_mode(Mode::Tablet));
    let root = temp_root(tag);
    let lib = Library::open(&root).unwrap();
    let id = demo::save_into(&lib);
    prep(&lib, &id);
    drop(lib);
    let size = Size::new(1400.0, 900.0);
    let mut h = Harness::new(App::new(&root), "wgpu", size, 1.0).or_else(|| Harness::new(App::new(&root), "tiny-skia", size, 1.0)).expect("a renderer");
    h.message(Message::Open(id));
    h.events(&[]);
    h.events(&[]);
    h
}

/// The first main page that is no board, as the library has it: (sheet id, width, height).
fn first_plain(lib: &Library, nb: &str) -> (String, f32, f32) {
    let book = lib.load_notebook(nb).unwrap();
    book.outline(false)
        .into_iter()
        .find_map(|r| match r {
            n0te_core::notebook::OutlineRow::Sheet { sheet_id, spec, .. } if !spec.is_board() => Some((sheet_id, spec.width, spec.height)),
            _ => None,
        })
        .unwrap()
}

#[test]
fn a_selection_with_a_picture_and_text_turns_with_its_knob_and_undo_turns_it_back() {
    let mut h = opened_after("knob", |lib, nb| {
        let (sheet, w, hh) = first_plain(lib, nb);
        let s = lib.load_sheet(nb, &sheet).unwrap();
        s.add_image("b".repeat(64).as_str(), w * 0.3, hh * 0.78, 60.0, 30.0).unwrap();
        s.add_text_box(w * 0.3, hh * 0.84, 120.0, 14.0, "Drehen").unwrap();
        lib.save_sheet(nb, &sheet, &s).unwrap();
    });
    let (nb, sheet, a) = first_page(&h, 0.27, 0.75);
    let (_, _, b) = first_page(&h, 0.6, 0.9);
    h.message(Message::Tablet(Msg::Tool(Tool::Rect)));
    drag(&mut h, a, b, 4);
    let sel = h.app.tablet.selection.clone().expect("selected");
    assert!(n0te_desktop::saver::flush());
    let s = h.app.lib.load_sheet(&nb, &sheet).unwrap();
    let (img, txt) = (s.images()[0].id.clone(), s.text_boxes().iter().find(|t| t.text == "Drehen").unwrap().id.clone());
    assert!(sel.ids.contains(&img) && sel.ids.contains(&txt), "the picture and the text box are taken: {:?}", sel.ids);
    // The knob above the frame, dragged a quarter turn round its middle (it snaps to 90°).
    let page = open(&h).pages.pages.iter().find(|p| p.placed.sheet_id == sheet).unwrap().placed.rect;
    let zoom = open(&h).camera.zoom;
    let (kx, ky) = n0te_desktop::tablet::knob_at(&sel.bounds, zoom);
    let (cx, cy) = ((sel.bounds.x0 + sel.bounds.x1) / 2.0, (sel.bounds.y0 + sel.bounds.y1) / 2.0);
    let r = (ky - cy).abs();
    h.press_at(win(&h, page.x0 + kx, page.y0 + ky));
    for i in 1..=8 {
        let t = -std::f32::consts::FRAC_PI_2 + std::f32::consts::FRAC_PI_2 * (i as f32 / 8.0) * 1.02;
        h.move_to(win(&h, page.x0 + cx + r * t.cos(), page.y0 + cy + r * t.sin()));
    }
    h.screenshot(shots().join("tablet-12-turning.png"));
    h.release();
    let angle = |h: &Harness| {
        let s = { assert!(n0te_desktop::saver::flush()); h.app.lib.load_sheet(&nb, &sheet).unwrap() };
        (s.images().iter().find(|i| i.id == img).unwrap().angle, s.text_boxes().iter().find(|t| t.id == txt).unwrap().angle)
    };
    let (ai, at) = angle(&h);
    assert!((ai - std::f32::consts::FRAC_PI_2).abs() < 1e-3 && (at - std::f32::consts::FRAC_PI_2).abs() < 1e-3, "a quarter turn: {ai} {at}");
    h.screenshot(shots().join("tablet-13-turned.png"));
    h.message(Message::Tablet(Msg::Undo));
    assert_eq!(angle(&h), (0.0, 0.0), "undo turns them back");
}

/// A red picture (16 × 8 px PNG) put on the first plain page at (x, y), w × h points: its id.
fn red_picture(lib: &Library, nb: &str, at: (f32, f32), size: (f32, f32)) -> String {
    let (sheet, ..) = first_plain(lib, nb);
    let png = std::env::temp_dir().join(format!("n0te-red-{}-{}.png", std::process::id(), n0te_core::ids::new_id(9)));
    harness::save_png(&png, &[215, 25, 33, 255].repeat(16 * 8), 16, 8);
    let blob = lib.put_blob(&std::fs::read(&png).unwrap()).unwrap();
    let _ = std::fs::remove_file(&png);
    let s = lib.load_sheet(nb, &sheet).unwrap();
    let id = s.add_image(&blob, at.0, at.1, size.0, size.1).unwrap();
    lib.save_sheet(nb, &sheet, &s).unwrap();
    id
}

/// How many pixels of the frame inside the window rectangle `r` are the red picture's.
fn red_pixels(h: &mut Harness, r: Rectangle) -> usize {
    let (rgba, _) = h.frame_rgba();
    let w = (h.size.width * h.scale).round() as usize;
    let mut n = 0;
    for y in r.y.max(0.0) as usize..(r.y + r.height).min(h.size.height) as usize {
        for x in r.x.max(0.0) as usize..(r.x + r.width).min(h.size.width) as usize {
            let p = &rgba[(y * w + x) * 4..(y * w + x) * 4 + 4];
            n += (p[0] > 180 && p[1] < 70 && p[2] < 80) as usize;
        }
    }
    n
}

/// The colour at window point `at`.
fn pixel(h: &mut Harness, at: Point) -> [u8; 3] {
    let (rgba, _) = h.frame_rgba();
    let i = ((at.y * h.scale) as usize * (h.size.width * h.scale).round() as usize + (at.x * h.scale) as usize) * 4;
    [rgba[i], rgba[i + 1], rgba[i + 2]]
}

/// A picture whose file hasn't come from the other device yet has its place on the page.
#[test]
fn a_picture_not_there_yet_shows_its_place() {
    let shown = |there: bool| {
        let mut h = opened_after(if there { "picwait" } else { "picwait-none" }, |lib, nb| {
            if there {
                let (sheet, w, hh) = first_plain(lib, nb);
                let s = lib.load_sheet(nb, &sheet).unwrap();
                s.add_image(&"ab".repeat(32), w * 0.3, hh * 0.78, 160.0, 80.0).unwrap();
                lib.save_sheet(nb, &sheet, &s).unwrap();
            }
        });
        let (_, sheet, _) = first_page(&h, 0.27, 0.75);
        let page = open(&h).pages.pages.iter().find(|p| p.placed.sheet_id == sheet).unwrap().placed.rect;
        let at = win(&h, page.x0 + page.width() * 0.3 + 83.0, page.y0 + page.height() * 0.78 + 43.0);
        h.frame();
        pixel(&mut h, at)
    };
    assert_ne!(shown(true), shown(false), "its place shows");
}

#[test]
fn a_deleted_picture_goes_from_the_screen_at_once() {
    let mut h = opened_after("delpic", |lib, nb| {
        let (_, w, hh) = first_plain(lib, nb);
        red_picture(lib, nb, (w * 0.3, hh * 0.78), (160.0, 80.0));
    });
    let (nb, sheet, a) = first_page(&h, 0.27, 0.75);
    let (_, _, b) = first_page(&h, 0.6, 0.9);
    assert!(n0te_desktop::saver::flush());
    let pic = h.app.lib.load_sheet(&nb, &sheet).unwrap().images()[0].clone();
    let page = open(&h).pages.pages.iter().find(|p| p.placed.sheet_id == sheet).unwrap().placed.rect;
    let (p0, p1) = (win(&h, page.x0 + pic.x, page.y0 + pic.y), win(&h, page.x0 + pic.x + pic.w, page.y0 + pic.y + pic.h));
    let area = Rectangle::new(p0, Size::new(p1.x - p0.x, p1.y - p0.y));
    // (It is decoded beside the frames: on a busy machine it comes a little later.)
    let mut before = 0;
    for _ in 0..200 {
        h.frame();
        before = red_pixels(&mut h, area);
        if before as f32 > area.width * area.height * 0.5 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    assert!(before as f32 > area.width * area.height * 0.5, "the picture shows: {before} red pixels in {area:?}");
    // Selected with the rectangle and deleted: gone from the screen at once (it stayed until
    // the notebook was opened again: the page kept the pictures it had read).
    h.message(Message::Tablet(Msg::Tool(Tool::Rect)));
    drag(&mut h, a, b, 4);
    assert!(h.app.tablet.selection.as_ref().is_some_and(|s| s.ids.contains(&pic.id)), "the picture is selected");
    h.message(Message::Tablet(Msg::DeleteSelection));
    h.events(&[]);
    h.frame();
    assert_eq!(red_pixels(&mut h, area), 0, "the deleted picture is gone from the screen");
    let paper = pixel(&mut h, area.center());
    assert!(n0te_desktop::saver::flush());
    assert!(h.app.lib.load_sheet(&nb, &sheet).unwrap().images().is_empty());
    // Undo brings it back on the screen too.
    h.message(Message::Tablet(Msg::Undo));
    h.events(&[]);
    let mut back = 0;
    // The GPU renderer reads it again beside the frames: its place shows from the first one.
    h.frame();
    assert_ne!(pixel(&mut h, area.center()), paper, "never an empty frame where the picture comes back");
    for _ in 0..200 {
        h.frame();
        back = red_pixels(&mut h, area);
        if back > before / 2 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
        h.events(&[]);
    }
    assert!(back > before / 2, "undo shows it again: {back} of {before} red pixels");
}

#[test]
fn a_big_turned_picture_is_drawn_in_one_piece() {
    // 2600 × 800 px: wider than the GPU's image atlas (2048), so it is split into fragments.
    // Red, green, then past the split blue above yellow: every part has its place.
    let (pw, ph) = (2600u32, 800u32);
    let colour = |x: u32, y: u32| -> [u8; 4] {
        match (x, y) {
            (x, _) if x < 1300 => [215, 25, 33, 255],
            (x, _) if x < 2048 => [30, 160, 60, 255],
            (_, y) if y < 400 => [30, 60, 200, 255],
            _ => [230, 200, 20, 255],
        }
    };
    let (iw, ih) = (520.0f32, 160.0f32);
    let angle = 0.5f32;
    let mut h = opened_after("bigturn", |lib, nb| {
        let (sheet, sw, sh) = first_plain(lib, nb);
        let png = std::env::temp_dir().join(format!("n0te-big-{}-{}.png", std::process::id(), n0te_core::ids::new_id(9)));
        let rgba: Vec<u8> = (0..ph).flat_map(|y| (0..pw).flat_map(move |x| colour(x, y))).collect();
        harness::save_png(&png, &rgba, pw, ph);
        let blob = lib.put_blob(&std::fs::read(&png).unwrap()).unwrap();
        let _ = std::fs::remove_file(&png);
        let s = lib.load_sheet(nb, &sheet).unwrap();
        // Below the demo page's writing (ink on it would hide parts of it).
        let (x, y) = (sw / 2.0 - iw / 2.0, sh * 0.56);
        let id = s.add_image(&blob, x, y, iw, ih).unwrap();
        s.spin(&[id], x + iw / 2.0, y + ih / 2.0, angle.cos(), angle.sin()).unwrap();
        lib.save_sheet(nb, &sheet, &s).unwrap();
    });
    let (nb, sheet, _) = first_page(&h, 0.5, 0.5);
    assert!(n0te_desktop::saver::flush());
    let pic = h.app.lib.load_sheet(&nb, &sheet).unwrap().images()[0].clone();
    assert!((pic.angle - angle).abs() < 1e-4);
    let page = open(&h).pages.pages.iter().find(|p| p.placed.sheet_id == sheet).unwrap().placed.rect;
    let t = pic.turned();
    let stride = (h.size.width * h.scale).round() as usize;
    // Points of the picture away from its edges and colour borders: each where it belongs.
    // (The renderer reads a big picture beside the frames: until then its place shows.)
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let (checked, wrong) = loop {
        h.frame();
        let (rgba, _) = h.frame_rgba();
        let (mut checked, mut wrong) = (0, Vec::new());
        for i in 0..40 {
            for j in 0..12 {
                let (u, v) = ((i as f32 + 0.5) / 40.0, (j as f32 + 0.5) / 12.0);
                let (x, y) = ((u * pw as f32) as u32, (v * ph as f32) as u32);
                let near = |a: u32, b: u32| a.abs_diff(b) < 60;
                if near(x, 1300) || near(x, 2048) || (x >= 2048 && near(y, 400)) || near(x, 0) || near(x, pw) || near(y, 0) || near(y, ph) {
                    continue;
                }
                let (px, py) = t.to_page(u * iw, v * ih);
                let at = win(&h, page.x0 + px, page.y0 + py);
                if at.x < 0.0 || at.y < 0.0 || at.x >= h.size.width || at.y >= h.size.height {
                    continue;
                }
                let k = (at.y as usize * stride + at.x as usize) * 4;
                let got = &rgba[k..k + 3];
                let want = colour(x, y);
                checked += 1;
                if (0..3).any(|c| got[c].abs_diff(want[c]) > 50) {
                    wrong.push(((u, v), got.to_vec(), want));
                }
            }
        }
        if wrong.is_empty() || std::time::Instant::now() > until {
            break (checked, wrong);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    h.screenshot(shots().join("tablet-13b-big-turned.png"));
    assert!(checked > 200, "the picture is in view: {checked} points looked at");
    assert!(wrong.is_empty(), "{} of {checked} points of the turned picture are off ({}): {:?}", wrong.len(), h.backend(), &wrong[..wrong.len().min(6)]);
}

#[test]
fn one_turned_picture_selected_has_a_turned_frame_its_corner_and_knob_follow_it() {
    use std::f32::consts::FRAC_PI_2;
    let mut h = opened_after("turnframe", |lib, nb| {
        let (sheet, w, hh) = first_plain(lib, nb);
        let id = red_picture(lib, nb, (w * 0.35, hh * 0.8), (120.0, 40.0));
        let s = lib.load_sheet(nb, &sheet).unwrap();
        // A quarter turn clockwise: the side that was its top faces right.
        s.spin(&[id], w * 0.35 + 60.0, hh * 0.8 + 20.0, FRAC_PI_2.cos(), FRAC_PI_2.sin()).unwrap();
        lib.save_sheet(nb, &sheet, &s).unwrap();
    });
    let (nb, sheet, a) = first_page(&h, 0.3, 0.72);
    let (_, _, b) = first_page(&h, 0.6, 0.92);
    h.message(Message::Tablet(Msg::Tool(Tool::Rect)));
    drag(&mut h, a, b, 4);
    let sel = h.app.tablet.selection.clone().expect("selected");
    assert_eq!(sel.ids.len(), 1, "just the picture: {:?}", sel.ids);
    let f = sel.frame.expect("one turned picture: a turned frame");
    assert!((f.angle - FRAC_PI_2).abs() < 1e-3 && (f.w - 120.0).abs() < 0.1 && (f.h - 40.0).abs() < 0.1, "its own box: {f:?}");
    let zoom = open(&h).camera.zoom;
    let page = open(&h).pages.pages.iter().find(|p| p.placed.sheet_id == sheet).unwrap().placed.rect;
    let (cx, cy) = f.middle();
    let (kx, ky) = sel.knob(zoom);
    assert!(kx > cx + 20.0 + 20.0 / zoom && (ky - cy).abs() < 0.5, "the knob is beyond the side that was its top (right): {:?} vs middle {:?}", (kx, ky), (cx, cy));
    h.screenshot(shots().join("tablet-13c-turned-frame.png"));
    let pic = |h: &Harness| {
        assert!(n0te_desktop::saver::flush());
        h.app.lib.load_sheet(&nb, &sheet).unwrap().images()[0].turned()
    };
    let before = pic(&h);
    // Its corner (the one that was bottom-right) dragged out: 1.5 times as big, along its sides;
    // the opposite corner stays.
    let g = f.grown(n0te_desktop::tablet::FRAME_PAD_PX / zoom);
    let (gx, gy) = g.to_page(g.w, g.h);
    let (tx, ty) = f.to_page(f.w * 1.5, f.h * 1.5);
    h.press_at(win(&h, page.x0 + gx, page.y0 + gy));
    for i in 1..=6 {
        let t = i as f32 / 6.0;
        h.move_to(win(&h, page.x0 + gx + (tx - gx) * t, page.y0 + gy + (ty - gy) * t));
    }
    h.release();
    let after = pic(&h);
    assert!((after.w - 180.0).abs() < 1.5 && (after.h - 60.0).abs() < 1.0 && (after.angle - FRAC_PI_2).abs() < 1e-3, "scaled along its sides: {after:?}");
    let (c0, c1) = (before.corners()[0], after.corners()[0]);
    assert!((c0.0 - c1.0).abs() < 1.0 && (c0.1 - c1.1).abs() < 1.0, "its top-left corner stays: {c0:?} → {c1:?}");
    let sel = h.app.tablet.selection.clone().unwrap();
    assert!(sel.frame.is_some_and(|f| (f.w - 180.0).abs() < 1.5), "the frame follows: {:?}", sel.frame);
    // The knob dragged a quarter turn back (from the right to the top): upright again, and so
    // is the frame.
    let (kx, ky) = sel.knob(zoom);
    let (cx, cy) = ((sel.bounds.x0 + sel.bounds.x1) / 2.0, (sel.bounds.y0 + sel.bounds.y1) / 2.0);
    let r = (kx - cx).hypot(ky - cy);
    h.press_at(win(&h, page.x0 + kx, page.y0 + ky));
    for i in 1..=8 {
        let t = -FRAC_PI_2 * (i as f32 / 8.0) * 1.02;
        h.move_to(win(&h, page.x0 + cx + r * t.cos(), page.y0 + cy + r * t.sin()));
    }
    h.release();
    assert!(pic(&h).angle.abs() < 1e-3, "upright again: {}", pic(&h).angle);
    assert!(h.app.tablet.selection.as_ref().is_some_and(|s| s.frame.is_none()), "an upright picture has the upright frame");
}

#[test]
fn a_held_finger_or_pen_on_a_picture_or_typed_text_selects_it_with_its_bar() {
    let mut h = opened_after("holdsel", |lib, nb| {
        let (sheet, w, hh) = first_plain(lib, nb);
        red_picture(lib, nb, (w * 0.3, hh * 0.7), (120.0, 60.0));
        let s = lib.load_sheet(nb, &sheet).unwrap();
        s.add_text_box(w * 0.3, hh * 0.86, 160.0, 14.0, "Getippt").unwrap();
        lib.save_sheet(nb, &sheet, &s).unwrap();
    });
    let (nb, sheet, _) = first_page(&h, 0.5, 0.5);
    assert!(n0te_desktop::saver::flush());
    let s = h.app.lib.load_sheet(&nb, &sheet).unwrap();
    let pic = s.images()[0].clone();
    let text = s.text_boxes().into_iter().find(|t| t.text == "Getippt").unwrap();
    let page = open(&h).pages.pages.iter().find(|p| p.placed.sheet_id == sheet).unwrap().placed.rect;
    // A finger held on the picture (the right click): it is selected and its bar shows, no hold menu.
    h.right_click(win(&h, page.x0 + pic.x + pic.w / 2.0, page.y0 + pic.y + pic.h / 2.0));
    let sel = h.app.tablet.selection.clone().expect("the picture is selected");
    assert_eq!(sel.ids, vec![pic.id.clone()]);
    assert!(h.app.chrome.menu.is_none(), "no hold menu over it");
    assert!(h.app.selection_bar().is_some(), "its bar shows right away");
    h.screenshot(shots().join("tablet-13d-held-picture.png"));
    h.message(Message::Tablet(Msg::ClearSelection));
    // On empty paper the hold menu as before.
    h.right_click(win(&h, page.x0 + page.width() * 0.8, page.y0 + page.height() * 0.6));
    assert!(h.app.tablet.selection.is_none() && h.app.chrome.menu.is_some(), "empty paper: the hold menu");
    h.app.chrome.menu = None;
    // The pen held still on the typed text: no dot, the box is selected and the pen carries it.
    let at = win(&h, page.x0 + text.x + 10.0, page.y0 + text.y + 6.0);
    let zoom = open(&h).camera.zoom;
    let before = strokes(&h, &nb, &sheet).len();
    let sample = |x: f32, t: u32| Sample { x: at.x + x, y: at.y, pressure: 0.5, tilt: (0.0, 0.0), t_ms: t };
    let ev = |phase, samples: Vec<Sample>| PenEvent { phase, samples, eraser: false, barrel: false, button2: false, real: true };
    h.message(Message::Pen(ev(Phase::Down, vec![sample(0.0, 1000)])));
    h.message(Message::Pen(ev(Phase::Move, vec![sample(0.5, 1010)])));
    std::thread::sleep(std::time::Duration::from_millis(n0te_desktop::tablet::HOLD_SELECT_MS as u64 + 60));
    h.message(Message::Tablet(Msg::Frame));
    let sel = h.app.tablet.selection.clone().expect("the text box is selected");
    assert_eq!(sel.ids, vec![text.id.clone()]);
    h.message(Message::Pen(ev(Phase::Move, (1..=8).map(|i| sample(i as f32 * 10.0, 1600 + i * 10)).collect())));
    h.message(Message::Pen(ev(Phase::Up, vec![sample(80.0, 1700)])));
    let moved = { assert!(n0te_desktop::saver::flush()); h.app.lib.load_sheet(&nb, &sheet).unwrap().text_boxes().into_iter().find(|t| t.id == text.id).unwrap() };
    assert!((moved.x - (text.x + 80.0 / zoom)).abs() < 1.5, "carried along: {} → {}", text.x, moved.x);
    assert_eq!(strokes(&h, &nb, &sheet).len(), before, "no dot was written");
    assert!(h.app.selection_bar().is_some(), "still selected, its bar there");
}

#[test]
fn a_selected_text_box_gets_wider_or_narrower_by_its_grip() {
    let mut h = opened_after("widen", |lib, nb| {
        let (sheet, w, hh) = first_plain(lib, nb);
        let s = lib.load_sheet(nb, &sheet).unwrap();
        s.add_text_box(w * 0.3, hh * 0.8, 120.0, 14.0, "Ein Text, der umbricht, wenn das Feld schmal ist").unwrap();
        lib.save_sheet(nb, &sheet, &s).unwrap();
    });
    let (nb, sheet, _) = first_page(&h, 0.5, 0.5);
    assert!(n0te_desktop::saver::flush());
    let text = h.app.lib.load_sheet(&nb, &sheet).unwrap().text_boxes().into_iter().find(|t| t.text.starts_with("Ein Text")).unwrap();
    let page = open(&h).pages.pages.iter().find(|p| p.placed.sheet_id == sheet).unwrap().placed.rect;
    let zoom = open(&h).camera.zoom;
    h.right_click(win(&h, page.x0 + text.x + 20.0, page.y0 + text.y + 5.0));
    let sel = h.app.tablet.selection.clone().expect("the text box is selected");
    assert!(sel.text, "one text box: it has a width grip");
    let (gx, gy) = sel.width_grip(zoom).expect("its grip");
    assert!(gx > text.x + 120.0 && gy > text.y, "on its right side: {:?}", (gx, gy));
    h.screenshot(shots().join("tablet-13e-text-width-grip.png"));
    // Dragged 60 px to the right: 60 px wider, its letters the same size, its corner where it was.
    let a = win(&h, page.x0 + gx, page.y0 + gy);
    drag(&mut h, a, Point::new(a.x + 60.0, a.y + 3.0), 6);
    let now = { assert!(n0te_desktop::saver::flush()); h.app.lib.load_sheet(&nb, &sheet).unwrap().text_boxes().into_iter().find(|t| t.id == text.id).unwrap() };
    assert!((now.w - (text.w + 60.0 / zoom + (gx - text.x - text.w))).abs() < 2.0, "wider: {} → {}", text.w, now.w);
    assert_eq!((now.x, now.y, now.size), (text.x, text.y, text.size));
    // Undo gives it its width back.
    h.message(Message::Tablet(Msg::Undo));
    let back = { assert!(n0te_desktop::saver::flush()); h.app.lib.load_sheet(&nb, &sheet).unwrap().text_boxes().into_iter().find(|t| t.id == text.id).unwrap() };
    assert_eq!(back.w, text.w);
    // Typed into (its editor, with the grips to move it and to set its width above it): the pen
    // taps and drags there, it doesn't write over it (the pen of a Windows tablet did).
    h.message(Message::Tablet(Msg::ClearSelection));
    h.message(Message::EditText(sheet.clone(), text.id.clone()));
    assert!(h.app.editing.is_some(), "typing into it");
    let at = win(&h, page.x0 + text.x, page.y0 + text.y);
    let areas = h.app.ink_areas();
    let writes = |p: Point| areas.iter().any(|a| a.contains(p));
    assert!(!writes(Point::new(at.x + 8.0, at.y - 16.0)), "its move grip");
    assert!(!writes(Point::new(at.x + text.w * zoom - 8.0, at.y - 16.0)), "its width grip");
    assert!(!writes(Point::new(at.x + 20.0, at.y + 8.0)), "its text");
    assert!(writes(Point::new(at.x + 20.0, at.y - 200.0)), "well above it the pen writes");
}

#[test]
fn a_jump_from_the_outline_far_out_marks_that_page_and_zooms_in_as_set() {
    let mut h = opened("jumpmark");
    let far = |h: &mut Harness| {
        let c = open(h).camera;
        h.message(Message::Camera(n0te_desktop::pages::Camera { zoom: 0.12, ..c }));
    };
    far(&mut h);
    let (sheet, number, width, height) = {
        let o = open(&h);
        let p = &o.pages.pages[o.pages.mains()[3]].placed;
        (p.sheet_id.clone(), p.number, p.rect.width(), p.rect.height())
    };
    // The zoom kept: the page jumped to is at the top and is the one marked, though several
    // pages are in view and another one is in the middle.
    h.app.settings.jump_zoom = 0.0;
    h.message(Message::Jump(sheet.clone()));
    let o = open(&h);
    assert!((o.camera.zoom - 0.12).abs() < 1e-4, "the zoom stays: {}", o.camera.zoom);
    assert_eq!(o.pages.current_number(&o.camera), number, "the page jumped to is the current one");
    let mid = o.camera.y + o.camera.viewport.height / o.camera.zoom / 2.0;
    assert!(o.pages.pages.iter().any(|p| p.placed.side == 0 && p.placed.number != number && p.placed.rect.y0 <= mid && p.placed.rect.y1 >= mid - 40.0), "another page is in the middle");
    // Moved a little: still that page (the core's rule: the top one, mostly in view).
    let nudged = n0te_desktop::pages::Camera { y: o.camera.y + 5.0, ..o.camera };
    assert_eq!(o.pages.current_number(&nudged), number);
    // Zooming in as set: the page at least three quarters of the whole page fitting the view.
    far(&mut h);
    h.app.settings.jump_zoom = 0.75;
    h.message(Message::Jump(sheet));
    let o = open(&h);
    let fit = (o.camera.viewport.width / width).min(o.camera.viewport.height / height);
    assert!(o.camera.zoom >= 0.75 * fit - 1e-3, "zoomed in: {} for a fit of {fit}", o.camera.zoom);
    assert_eq!(o.pages.current_number(&o.camera), number);
}

#[test]
fn pages_turn_with_what_is_on_them_and_undo_turns_them_back() {
    let mut h = opened("turnpage");
    let (nb, sheet, a) = first_page(&h, 0.3, 0.2);
    let old: Vec<String> = strokes(&h, &nb, &sheet).into_iter().map(|s| s.id).collect();
    drag(&mut h, a, Point::new(a.x + 60.0, a.y), 6);
    let mine = |h: &Harness| strokes(h, &nb, &sheet).into_iter().find(|s| !old.contains(&s.id)).unwrap().bounds;
    let before = spec_of(&h, &sheet);
    let b0 = mine(&h);
    let node = open(&h).pages.pages.iter().find(|p| p.placed.sheet_id == sheet).unwrap().placed.node.clone();
    h.message(Message::TurnPages(vec![node], 1));
    let after = spec_of(&h, &sheet);
    assert_eq!((after.width, after.height), (before.height, before.width), "the page lies across");
    let b1 = mine(&h);
    // Near the top on the upright page, near the right edge on the turned one.
    assert!((b1.x1 - (before.height - b0.y0)).abs() < 1.0 && (b1.y0 - b0.x0).abs() < 1.0, "the ink turned with it: {b0:?} → {b1:?}");
    h.screenshot(shots().join("tablet-14-page-turned.png"));
    h.message(Message::Tablet(Msg::Undo));
    let back = spec_of(&h, &sheet);
    assert_eq!((back.width, back.height), (before.width, before.height));
    let b2 = mine(&h);
    assert!((b2.x0 - b0.x0).abs() < 0.1 && (b2.y0 - b0.y0).abs() < 0.1, "undo turned it back: {b2:?}");
    // The undo before that takes back the stroke (the turn is no step of the page's own undo),
    // and the page stays upright.
    h.message(Message::Tablet(Msg::Undo));
    assert!(strokes(&h, &nb, &sheet).iter().all(|s| old.contains(&s.id)), "the second undo takes back the stroke");
    assert_eq!(spec_of(&h, &sheet).width, before.width, "the page stays upright");
    let others: Vec<n0te_core::ink::Rect> = strokes(&h, &nb, &sheet).iter().map(|s| s.bounds).collect();
    // Redo: the stroke again, then the turn again.
    h.message(Message::Tablet(Msg::Redo));
    let b3 = mine(&h);
    assert!((b3.x0 - b0.x0).abs() < 0.1 && (b3.y0 - b0.y0).abs() < 0.1, "the stroke is back where it was: {b3:?}");
    h.message(Message::Tablet(Msg::Redo));
    assert_eq!(spec_of(&h, &sheet).width, before.height, "redo turns it again");
    let b4 = mine(&h);
    assert!((b4.x1 - (before.height - b0.y0)).abs() < 1.0, "turned with the page: {b4:?}");
    assert!(!others.is_empty());
}

#[test]
fn picked_pages_in_the_outline_turn_and_go_together() {
    use n0te_desktop::sidebar::Msg as O;
    let mut h = opened("pick");
    let plain: Vec<(String, String, f32)> = open(&h)
        .rows
        .iter()
        .filter_map(|r| match r {
            n0te_core::notebook::OutlineRow::Sheet { node, sheet_id, spec, .. } if !spec.is_board() && spec.gaps.is_empty() && spec.background != n0te_core::notebook::Background::Text => Some((node.clone(), sheet_id.clone(), spec.width)),
            _ => None,
        })
        .take(2)
        .collect();
    assert_eq!(plain.len(), 2, "two pages to pick");
    let pages = open(&h).rows.len();
    h.message(Message::Outline(O::Picking(true)));
    for (node, sheet, _) in &plain {
        h.message(Message::Outline(O::Click(node.clone(), sheet.clone())));
    }
    assert_eq!(open(&h).outline.picked.len(), 2);
    h.message(Message::Outline(O::TurnPicked(1)));
    for (_, sheet, w) in &plain {
        assert_ne!(spec_of(&h, sheet).width, *w, "turned");
    }
    h.message(Message::Tablet(Msg::Undo));
    for (_, sheet, w) in &plain {
        assert_eq!(spec_of(&h, sheet).width, *w, "both back with one undo");
    }
    // Deleting asks first, then both go as one step.
    h.message(Message::Outline(O::DeletePicked));
    assert_eq!(open(&h).rows.len(), pages, "asked first");
    h.message(Message::Outline(O::DeletePicked));
    assert_eq!(open(&h).rows.len(), pages - 2);
    h.message(Message::Tablet(Msg::Undo));
    assert_eq!(open(&h).rows.len(), pages, "one undo brings both back");
}

#[test]
fn a_cut_out_pastes_as_a_picture_and_saves_as_a_png() {
    let mut h = opened("snip");
    h.app.export_dir = h.app.root.join("out");
    let (nb, sheet, a) = first_page(&h, 0.3, 0.6);
    drag(&mut h, a, Point::new(a.x + 80.0, a.y + 10.0), 6);
    h.message(Message::Tablet(Msg::Tool(Tool::Snip)));
    drag(&mut h, Point::new(a.x - 20.0, a.y - 20.0), Point::new(a.x + 120.0, a.y + 40.0), 4);
    assert!(!h.app.tablet.clip_is_empty(), "the cut-out is on n0te's clipboard");
    assert!(h.app.tablet.snipped.is_some(), "the toast offers \"Als Bild speichern\"");
    assert!(h.app.status.as_deref().unwrap_or("").contains("Ausschnitt"), "{:?}", h.app.status);
    h.message(Message::Tablet(Msg::SavePicture));
    let files: Vec<_> = std::fs::read_dir(h.app.root.join("out")).unwrap().flatten().map(|e| e.path()).collect();
    assert_eq!(files.len(), 1, "{files:?}");
    let png = std::fs::read(&files[0]).unwrap();
    assert!(files[0].extension().is_some_and(|e| e == "png") && png.starts_with(&[0x89, b'P', b'N', b'G']));
    // Pasted: a picture in the middle of the view.
    let count = |h: &Harness| open(h).pages.pages.iter().map(|p| { assert!(n0te_desktop::saver::flush()); h.app.lib.load_sheet(&nb, &p.placed.sheet_id).unwrap().images().len() }).sum::<usize>();
    let before = count(&h);
    h.message(Message::Tablet(Msg::Paste));
    assert_eq!(count(&h), before + 1, "pasted as a picture");
    let _ = sheet;
}

/// The notebook's sheet spec as laid out now.
fn spec_of(h: &Harness, sheet: &str) -> n0te_core::notebook::SheetSpec {
    open(h).pages.pages.iter().find(|p| p.placed.sheet_id == sheet).expect("page").placed.spec.clone()
}

/// The window point at page point (x, y).
fn win(h: &Harness, x: f32, y: f32) -> Point {
    let cam = open(h).camera;
    cam.to_screen(Rectangle::new(cam.origin, cam.viewport), x, y)
}

#[test]
fn the_pen_follows_the_rulers_edge_and_fingers_move_and_turn_it() {
    use iced::touch::{Event as T, Finger};
    let mut h = opened("ruler");
    h.message(Message::Tablet(Msg::Ruler(true)));
    let r = h.app.tablet.ruler.expect("ruler on").1;
    let (nb, sheet, _) = first_page(&h, 0.5, 0.5);
    let old: Vec<String> = strokes(&h, &nb, &sheet).into_iter().map(|s| s.id).collect();
    let page = open(&h).pages.pages.iter().find(|p| p.placed.sheet_id == sheet).unwrap().placed.rect;
    // Down just under the bottom edge, wobbling along: the stroke lies on the edge.
    let edge = r.cy + n0te_desktop::tablet::tools::RULER_W / 2.0;
    h.press_at(win(&h, r.cx - 150.0, edge + 6.0));
    for i in 1..=20 {
        let wob = if i % 2 == 0 { 7.0 } else { 2.0 };
        h.move_to(win(&h, r.cx - 150.0 + i as f32 * 15.0, edge + wob));
    }
    h.release();
    let s = strokes(&h, &nb, &sheet).into_iter().find(|s| !old.contains(&s.id)).expect("stored");
    let want = edge + s.brush.width / 2.0 - page.y0;
    assert!(s.points.iter().all(|p| (p.y - want).abs() < 0.05), "on the edge: {want} vs {:?}", s.points.iter().map(|p| p.y).collect::<Vec<_>>());
    assert!(s.points.last().unwrap().x - s.points[0].x > 250.0, "as long as drawn");
    h.screenshot(shots().join("tablet-03-ruler.png"));

    // One finger on it moves it.
    let zoom = open(&h).camera.zoom;
    let c = win(&h, r.cx, r.cy);
    h.events(&[iced::Event::Touch(T::FingerPressed { id: Finger(1), position: c })]);
    h.events(&[iced::Event::Touch(T::FingerMoved { id: Finger(1), position: Point::new(c.x + 60.0, c.y + 20.0) })]);
    let moved = h.app.tablet.ruler.unwrap().1;
    assert!((moved.cx - (r.cx + 60.0 / zoom)).abs() < 0.01 && (moved.cy - (r.cy + 20.0 / zoom)).abs() < 0.01, "moved: {moved:?}");
    let cam_before = open(&h).camera;
    // A second finger turns it: 44° comes out as 45°.
    let a = Point::new(c.x + 60.0, c.y + 20.0);
    let b0 = Point::new(a.x + 100.0, a.y);
    h.events(&[iced::Event::Touch(T::FingerPressed { id: Finger(2), position: b0 })]);
    let turn = 44.0f32.to_radians();
    h.events(&[iced::Event::Touch(T::FingerMoved { id: Finger(2), position: Point::new(a.x + 100.0 * turn.cos(), a.y + 100.0 * turn.sin()) })]);
    let turned = h.app.tablet.ruler.unwrap().1;
    assert!((turned.angle - 45.0f32.to_radians()).abs() < 1e-4, "snapped to 45°: {}", turned.angle.to_degrees());
    h.events(&[iced::Event::Touch(T::FingerLifted { id: Finger(1), position: a }), iced::Event::Touch(T::FingerLifted { id: Finger(2), position: b0 })]);
    assert_eq!(open(&h).camera, cam_before, "the pages didn't move meanwhile");
    h.message(Message::Tablet(Msg::Ruler(false)));
    assert!(h.app.tablet.ruler.is_none());
}

/// The Geodreieck made larger by its grip (pen), smaller by a pinch, and fitted to the view far
/// zoomed in; each size is kept for that instrument.
#[test]
fn an_instrument_is_resized_by_its_grip_a_pinch_and_fit_to_the_view() {
    use iced::touch::{Event as T, Finger};
    let mut h = opened("instrument-size");
    h.message(Message::Tablet(Msg::Instrument(1)));
    let r = h.app.tablet.ruler.expect("laid down").1;
    assert_eq!(r.size(), 1.0);
    // The grip dragged outwards along the long side: larger.
    let g = r.page(r.grip().0, r.grip().1);
    let gs = win(&h, g.0, g.1);
    drag(&mut h, gs, Point::new(gs.x + 120.0, gs.y), 8);
    let big = h.app.tablet.ruler.unwrap().1;
    assert!(big.size() > 1.2, "larger: {}", big.size());
    assert!((big.cx - r.cx).abs() < 1e-3 && (big.cy - r.cy).abs() < 1e-3, "about its 0");
    assert_eq!(h.app.tablet.instrument_scales[1], big.size(), "kept");
    // Two fingers on it pinched together: smaller (turning alone didn't resize it, above).
    let c = win(&h, big.cx, big.cy - 40.0);
    let (a0, b0) = (Point::new(c.x - 80.0, c.y), Point::new(c.x + 80.0, c.y));
    h.events(&[iced::Event::Touch(T::FingerPressed { id: Finger(1), position: a0 })]);
    h.events(&[iced::Event::Touch(T::FingerPressed { id: Finger(2), position: b0 })]);
    h.events(&[iced::Event::Touch(T::FingerMoved { id: Finger(1), position: Point::new(c.x - 30.0, c.y) })]);
    h.events(&[iced::Event::Touch(T::FingerMoved { id: Finger(2), position: Point::new(c.x + 30.0, c.y) })]);
    let small = h.app.tablet.ruler.unwrap().1;
    assert!(small.size() < big.size() * 0.5, "smaller: {} from {}", small.size(), big.size());
    h.events(&[iced::Event::Touch(T::FingerLifted { id: Finger(1), position: a0 }), iced::Event::Touch(T::FingerLifted { id: Finger(2), position: b0 })]);
    // Far zoomed in, "An Ansicht anpassen": whole in the view.
    h.message(Message::Chrome(n0te_desktop::editor::Msg::ZoomTo(8.0)));
    h.events(&[]);
    h.message(Message::Tablet(Msg::InstrumentFit));
    let fit = h.app.tablet.ruler.unwrap().1;
    let v = open(&h).camera.view_rect();
    assert!(fit.outline().iter().all(|&(x, y)| {
        let (px, py) = fit.page(x, y);
        px >= v.x0 && px <= v.x1 && py >= v.y0 && py <= v.y1
    }), "in view: {fit:?} {v:?}");
    assert_eq!(h.app.tablet.instrument_scales[1], fit.size());
    // Laid down again: as large as it was made.
    h.message(Message::Tablet(Msg::Instrument(0)));
    h.message(Message::Tablet(Msg::Instrument(1)));
    assert_eq!(h.app.tablet.ruler.unwrap().1.size(), fit.size());
}

/// A finger tapping the Geodreieck opens its angle field: typed degrees and the usual angles turn
/// it about its 0, reading counter-clockwise as on paper. A finger that moves it is no tap.
#[test]
fn a_tap_on_the_geodreieck_sets_its_angle() {
    use iced::touch::{Event as T, Finger};
    use n0te_desktop::editor::{Menu, Msg as C};
    let mut h = opened("instrument-angle");
    h.message(Message::Tablet(Msg::Instrument(1)));
    let r = h.app.tablet.ruler.expect("laid down").1;
    // Inside the body, above its 0.
    let c = win(&h, r.cx, r.cy - 40.0);
    h.events(&[iced::Event::Touch(T::FingerPressed { id: Finger(1), position: c })]);
    h.events(&[iced::Event::Touch(T::FingerLifted { id: Finger(1), position: c })]);
    assert_eq!(h.app.chrome.menu.map(|(m, _)| m), Some(Menu::Angle), "the angle field opens");
    assert_eq!(h.app.tablet.angle_text, "0");
    h.screenshot(shots().join("tablet-instrument-angle.png"));
    h.message(Message::Tablet(Msg::AngleText("30".into())));
    let t = h.app.tablet.ruler.unwrap().1;
    assert_eq!(t.shown_degrees(), 30);
    assert_eq!((t.cx, t.cy, t.size()), (r.cx, r.cy, r.size()), "turned about its 0");
    let (x, y) = t.page(100.0, 0.0);
    assert!(x > r.cx && y < r.cy, "30° rises to the right");
    h.message(Message::Tablet(Msg::AngleText("30x".into())));
    assert_eq!(h.app.tablet.ruler.unwrap().1.shown_degrees(), 30, "no number: it stays");
    // The usual angles: segments under the field.
    click_on(&mut h, n0te_desktop::tablet::toolbar::tool_id("angle-45"));
    assert_eq!(h.app.tablet.ruler.unwrap().1.shown_degrees(), 45);
    assert_eq!(h.app.tablet.angle_text, "45");
    h.message(Message::Tablet(Msg::Angle(-1.0)));
    assert_eq!(h.app.tablet.ruler.unwrap().1.shown_degrees(), 359);
    h.message(Message::Chrome(C::Close));
    // Moved by a finger: no angle field.
    let c = win(&h, r.cx, r.cy - 40.0);
    h.events(&[iced::Event::Touch(T::FingerPressed { id: Finger(1), position: c })]);
    h.events(&[iced::Event::Touch(T::FingerMoved { id: Finger(1), position: Point::new(c.x + 60.0, c.y) })]);
    h.events(&[iced::Event::Touch(T::FingerLifted { id: Finger(1), position: Point::new(c.x + 60.0, c.y) })]);
    assert_eq!(h.app.chrome.menu, None);
    // Its menu has the angle too.
    h.message(Message::Chrome(C::Open(Menu::Instrument, Rectangle::new(Point::new(400.0, 60.0), Size::new(38.0, 38.0)))));
    assert_eq!(h.app.tablet.angle_text, "359");
}

/// The instruments' menu (0.53.0): the four as icons on top, the one on the page chosen; the
/// angle as one row (− field +) and the usual angles as segments (180° only for the
/// protractor); the opacity in a smaller menu. How to use one is said once, the first time it
/// comes onto the page, not in the menu.
#[test]
fn the_instrument_menu_has_icons_an_angle_row_and_the_opacity_inside() {
    use n0te_desktop::editor::{self, Menu, Msg as C};
    use n0te_desktop::tablet::toolbar::tool_id;
    let mut h = opened("instrument-menu");
    let menu = |h: &Harness| h.app.chrome.menu.map(|(m, _)| m);
    assert_eq!(h.app.tablet.instrument_hints, 0);
    let ruler = h.bounds_of(editor::id("ruler")).unwrap();
    h.right_click(ruler.center());
    assert_eq!(menu(&h), Some(Menu::Instrument));
    assert!(h.find(n0te_desktop::i18n::tr("Ein Finger schiebt, zwei drehen und ziehen groß oder klein; der Stift folgt jeder Kante")).is_none(), "no help in the menu");
    // Picked from the icons: laid down, the hint said once.
    click_on(&mut h, tool_id("instrument-1"));
    assert_eq!((h.app.tablet.instrument, menu(&h)), (1, None));
    assert_eq!(h.app.tablet.instrument_hints, 0b10);
    assert!(h.app.status.as_deref().is_some_and(|s| s.starts_with("Ein Finger schiebt")), "{:?}", h.app.status);
    h.app.status = None;
    h.message(Message::Tablet(Msg::Ruler(false)));
    h.message(Message::Tablet(Msg::Ruler(true)));
    assert_eq!(h.app.status, None, "only the first time");
    // Open again: the Geodreieck chosen, its angle, the usual ones without 180°.
    h.right_click(ruler.center());
    for k in 0..4 {
        let cell = h.bounds_of(tool_id(&format!("instrument-{k}"))).expect("four icons");
        assert!(cell.width < 70.0, "four in a row: {cell:?}");
    }
    assert!(h.bounds_of(tool_id("angle-45")).is_some() && h.bounds_of(tool_id("angle-180")).is_none());
    click_on(&mut h, tool_id("angle-45"));
    assert_eq!(h.app.tablet.ruler.unwrap().1.shown_degrees(), 45);
    assert_eq!(menu(&h), Some(Menu::Instrument), "an angle keeps the menu");
    h.screenshot(shots().join("tablet-instrument-menu.png"));
    // The opacity: a smaller menu in its place, "‹" back.
    click_on(&mut h, tool_id("instrument-opacity"));
    assert_eq!(h.app.chrome.sub, Some("opacity"));
    assert!(h.bounds_of(tool_id("instrument-1")).is_none());
    h.screenshot(shots().join("tablet-instrument-opacity.png"));
    h.message(Message::Chrome(C::Sub(None)));
    assert!(h.bounds_of(tool_id("instrument-1")).is_some());
    h.message(Message::Chrome(C::Close));
    // The protractor: 180° too; the compass: no angle, its own hint.
    h.message(Message::Tablet(Msg::Instrument(2)));
    h.message(Message::Chrome(C::Open(Menu::Instrument, ruler)));
    assert!(h.bounds_of(tool_id("angle-180")).is_some());
    h.message(Message::Chrome(C::Close));
    h.message(Message::Tablet(Msg::Instrument(3)));
    assert!(h.app.status.as_deref().is_some_and(|s| s.starts_with("Zirkel")));
    h.message(Message::Chrome(C::Open(Menu::Instrument, ruler)));
    assert!(h.bounds_of(tool_id("angle")).is_none(), "no angle for the compass");
}

#[test]
fn space_goes_in_downwards_and_sideways_and_undo_takes_it_out() {
    let mut h = opened("space");
    let (nb, sheet, mid) = first_page(&h, 0.5, 0.2);
    let page = open(&h).pages.pages.iter().find(|p| p.placed.sheet_id == sheet).unwrap().placed.rect;
    let cam = open(&h).camera;
    let line = (mid.y - cam.origin.y) / cam.zoom + cam.y - page.y0;
    let before = strokes(&h, &nb, &sheet);
    let below: Vec<&n0te_core::sheet::Stroke> = before.iter().filter(|s| (s.bounds.y0 + s.bounds.y1) / 2.0 >= line).collect();
    assert!(!below.is_empty(), "something below the line");
    h.message(Message::Tablet(Msg::Tool(Tool::Space)));
    // Down 80 px: everything below moves down by about that (whole millimetres on blank paper).
    h.press_at(mid);
    for i in 1..=8 {
        h.move_to(Point::new(mid.x + (i % 2) as f32, mid.y + i as f32 * 10.0));
    }
    assert!(open(&h).pages.space.borrow().as_ref().is_some_and(|p| p.d > 70.0 / cam.zoom), "the preview shows it");
    h.screenshot(shots().join("tablet-04-space.png"));
    h.release();
    assert!(open(&h).pages.space.borrow().is_none());
    let after = strokes(&h, &nb, &sheet);
    let y_of = |id: &str, s: &[n0te_core::sheet::Stroke]| s.iter().find(|x| x.id == id).unwrap().bounds.y0;
    let d = y_of(&below[0].id, &after) - below[0].bounds.y0;
    assert!((d - 80.0 / cam.zoom).abs() < 3.0, "moved down {d}");
    for s in &below {
        assert!((y_of(&s.id, &after) - s.bounds.y0 - d).abs() < 0.05, "all below by the same: {} vs {d}, middle {} line {line}", y_of(&s.id, &after) - s.bounds.y0, (s.bounds.y0 + s.bounds.y1) / 2.0);
    }
    let above = before.iter().find(|s| (s.bounds.y0 + s.bounds.y1) / 2.0 < line - 5.0).expect("above");
    assert_eq!(y_of(&above.id, &after), above.bounds.y0, "above stays");
    assert!(spec_of(&h, &sheet).height >= 842.0, "the page as long or longer");
    // One undo takes it all back.
    h.message(Message::Tablet(Msg::Undo));
    assert!((y_of(&below[0].id, &strokes(&h, &nb, &sheet)) - below[0].bounds.y0).abs() < 0.05, "undone");
    assert_eq!(spec_of(&h, &sheet).height, 842.0);
    // Redo puts it back, undo takes it out again, and that was its only step: one more undo
    // leaves the page alone (it used to bring back the longer page without the ink moving).
    h.message(Message::Tablet(Msg::Redo));
    assert!((y_of(&below[0].id, &strokes(&h, &nb, &sheet)) - below[0].bounds.y0 - d).abs() < 0.05, "redone");
    h.message(Message::Tablet(Msg::Undo));
    h.message(Message::Tablet(Msg::Undo));
    assert_eq!(spec_of(&h, &sheet).height, 842.0, "no leftover step");
    assert!((y_of(&below[0].id, &strokes(&h, &nb, &sheet)) - below[0].bounds.y0).abs() < 0.05);

    // Sideways: what lies right of the line moves right, the page gets wider if pushed.
    let start = win(&h, page.x0 + 300.0, page.y0 + 400.0);
    let right: Vec<n0te_core::sheet::Stroke> = strokes(&h, &nb, &sheet).into_iter().filter(|s| (s.bounds.x0 + s.bounds.x1) / 2.0 >= 300.0).collect();
    drag(&mut h, start, Point::new(start.x + 120.0, start.y + 2.0), 10);
    let now = strokes(&h, &nb, &sheet);
    let r0 = right.iter().max_by(|a, b| a.bounds.x1.total_cmp(&b.bounds.x1)).expect("something right");
    let dx = now.iter().find(|s| s.id == r0.id).unwrap().bounds.x0 - r0.bounds.x0;
    assert!((dx - 120.0 / cam.zoom).abs() < 3.0, "moved right {dx}");
    let w = spec_of(&h, &sheet).width;
    assert!(w >= r0.bounds.x1 + dx, "the page holds it: {w}");
    h.message(Message::Tablet(Msg::Undo));
    assert_eq!(spec_of(&h, &sheet).width, 595.0, "undo: as wide as before");

    // Nothing below: the page itself gets longer.
    let last = strokes(&h, &nb, &sheet).iter().map(|s| s.bounds.y1).fold(0.0f32, f32::max);
    let bottom = win(&h, page.x0 + 300.0, page.y0 + last + 30.0);
    drag(&mut h, bottom, Point::new(bottom.x, bottom.y + 60.0), 6);
    let grown = spec_of(&h, &sheet).height;
    assert!(grown > 842.0 + 50.0 / cam.zoom, "longer: {grown}");
    let status = h.app.status.clone().unwrap_or_default();
    assert!(status.starts_with("Platz eingefügt"), "told: {status}");
}

#[test]
fn a_scribble_over_ink_deletes_it() {
    let mut h = opened("scribble");
    let (nb, sheet, a) = first_page(&h, 0.3, 0.8);
    let before = strokes(&h, &nb, &sheet).len();
    drag(&mut h, a, Point::new(a.x + 120.0, a.y), 8);
    assert_eq!(strokes(&h, &nb, &sheet).len(), before + 1);
    // A quick zigzag over all of it.
    h.press_at(Point::new(a.x - 10.0, a.y - 12.0));
    for i in 1..=34 {
        let x = a.x - 10.0 + i as f32 * 4.0;
        let y = if i % 2 == 0 { a.y - 12.0 } else { a.y + 12.0 };
        h.move_to(Point::new(x, y));
    }
    h.release();
    assert_eq!(strokes(&h, &nb, &sheet).len(), before, "the line and the scribble are gone");
    assert_eq!(h.app.status.as_deref(), Some("1 Strich weggekritzelt"));
    // Undo brings the line back.
    h.message(Message::Tablet(Msg::Undo));
    assert_eq!(strokes(&h, &nb, &sheet).len(), before + 1);
    // Colouring in next to it with the same zigzag, touching the line only at its ends, keeps
    // the line and keeps the colouring as ink.
    h.press_at(Point::new(a.x + 10.0, a.y + 2.0));
    for i in 1..=24 {
        let x = a.x + 10.0 + i as f32 * 4.0;
        let y = if i % 2 == 0 { a.y + 2.0 } else { a.y + 40.0 };
        h.move_to(Point::new(x, y));
    }
    h.release();
    assert_eq!(strokes(&h, &nb, &sheet).len(), before + 2, "the line stays, the colouring is ink");
}

#[test]
fn the_plus_adds_a_page_below_and_side_pages() {
    use n0te_desktop::tablet::tools::HandleDir;
    let mut h = opened("handles");
    // The whole page in view (its "+" below too).
    h.message(Message::Zoom(0.5));
    h.events(&[]);
    let count = |h: &Harness| open(h).pages.pages.len();
    let handles = |h: &Harness| {
        let o = open(h);
        let g = h.app.settings.layout();
        n0te_desktop::tablet::tools::handles(&o.pages, &o.camera, g.side_gap, g.row_gap)
    };
    let hs = handles(&h);
    assert_eq!(hs.len(), 3, "left, right, below");
    h.screenshot(shots().join("tablet-05-plus.png"));
    let n = count(&h);
    let main = hs[0].main_node.clone();
    // A tap on the "+" below: a page after this one.
    let below = hs.iter().find(|x| x.dir == HandleDir::Below).unwrap().at;
    h.click(win(&h, below.x, below.y));
    assert_eq!(count(&h), n + 1, "a page added");
    let o = open(&h);
    let i = o.pages.pages.iter().position(|p| p.placed.node == main).unwrap();
    let next = o.pages.pages[i + 1..].iter().find(|p| p.placed.side == 0).unwrap();
    assert!(!next.placed.is_board() && next.placed.spec.pdf.is_none());
    // Back to the first page; drag the right "+" outwards: a side page on the right.
    let first = o.pages.pages[i].placed.sheet_id.clone();
    h.message(Message::Jump(first.clone()));
    h.events(&[]);
    let right = handles(&h).into_iter().find(|x| x.dir == HandleDir::Right).unwrap();
    let p = win(&h, right.at.x, right.at.y);
    drag(&mut h, p, Point::new(p.x + 80.0, p.y), 4);
    assert_eq!(count(&h), n + 2);
    assert!(open(&h).pages.pages.iter().any(|q| q.placed.main_node == right.main_node && q.placed.side == 1), "a right side page");
    // Dragged back: nothing.
    h.message(Message::Jump(first));
    h.events(&[]);
    let left = handles(&h).into_iter().find(|x| x.dir == HandleDir::Left).unwrap();
    let p = win(&h, left.at.x, left.at.y);
    drag(&mut h, p, Point::new(p.x + 70.0, p.y), 4);
    assert_eq!(count(&h), n + 2, "dragged back: no page");
    // A finger tap on a "+" adds its page too (fingers elsewhere move the pages).
    use iced::touch::{Event as T, Finger};
    let below = handles(&h).into_iter().find(|x| x.dir == HandleDir::Below).unwrap();
    let p = win(&h, below.at.x, below.at.y);
    h.events(&[iced::Event::Touch(T::FingerPressed { id: Finger(7), position: p })]);
    h.events(&[iced::Event::Touch(T::FingerLifted { id: Finger(7), position: p })]);
    assert_eq!(count(&h), n + 3, "a finger on the +");
}

#[test]
fn a_board_opens_on_its_own_endless_and_back() {
    assert!(n0te_desktop::set_mode(Mode::Tablet));
    let root = temp_root("board");
    let lib = Library::open(&root).unwrap();
    let id = demo::save_into(&lib);
    let nb = lib.load_notebook(&id).unwrap();
    let (_, end) = n0te_desktop::pdf::position_after(&nb, None);
    let (_, board) = nb.add_sheet(None, end, &n0te_core::notebook::SheetSpec::board()).unwrap();
    lib.save_notebook(&nb).unwrap();
    let size = Size::new(1400.0, 900.0);
    let mut h = Harness::new(App::new(&root), "wgpu", size, 1.0).or_else(|| Harness::new(App::new(&root), "tiny-skia", size, 1.0)).expect("a renderer");
    h.message(Message::Open(id.clone()));
    h.events(&[]);
    h.message(Message::Jump(board.clone()));
    h.events(&[]);
    let column = open(&h).camera;
    h.message(Message::Tablet(Msg::Board(true)));
    h.events(&[]);
    assert!(open(&h).pages.board.is_some(), "open on its own");
    // Endless: the view goes far beyond the frame, the pen writes there.
    for _ in 0..4 {
        h.scroll(Point::new(700.0, 500.0), 0.0, 1500.0);
    }
    let cam = open(&h).camera;
    let frame = open(&h).pages.pages.iter().find(|p| p.placed.sheet_id == board).unwrap().placed.rect;
    assert!(cam.y + cam.viewport.height / cam.zoom < frame.y0, "far above the frame: {} vs {}", cam.y, frame.y0);
    let a = Point::new(600.0, 500.0);
    drag(&mut h, a, Point::new(a.x + 100.0, a.y + 30.0), 8);
    let s = strokes(&h, &id, &board);
    assert_eq!(s.len(), 1);
    assert!(s[0].bounds.y1 < 0.0, "written above the frame: {:?}", s[0].bounds);
    h.screenshot(shots().join("tablet-06-board.png"));
    h.message(Message::Tablet(Msg::Board(false)));
    assert!(open(&h).pages.board.is_none());
    assert_eq!((open(&h).camera.x, open(&h).camera.y, open(&h).camera.zoom), (column.x, column.y, column.zoom), "back where it was");
}

#[test]
fn the_writing_magnifier_writes_into_its_frame_and_moves_on() {
    let mut h = opened("loupe");
    h.message(Message::Tablet(Msg::Loupe(true)));
    let l = h.app.tablet.loupe.clone().expect("open");
    let (_, strip, cam) = h.app.loupe_view().expect("strip");
    h.events(&[]);
    h.screenshot(shots().join("tablet-07-loupe.png"));
    let nb = open(&h).id.clone();
    let old: Vec<String> = strokes(&h, &nb, &l.sheet).into_iter().map(|s| s.id).collect();
    // Writing in the strip lands in the frame, small.
    let a = Point::new(strip.x + strip.width * 0.1, strip.y + strip.height * 0.6);
    drag(&mut h, a, Point::new(a.x + strip.width * 0.3, a.y + 5.0), 12);
    let s = strokes(&h, &nb, &l.sheet).into_iter().find(|s| !old.contains(&s.id)).expect("written");
    let len = s.points.last().unwrap().x - s.points[0].x;
    assert!((len - strip.width * 0.3 / cam.zoom).abs() < 2.0, "as long as in the strip / its zoom: {len}");
    assert!((s.points[0].x - (l.x + strip.width * 0.1 / cam.zoom)).abs() < 2.0, "at the frame's place: {} vs {}", s.points[0].x, l.x);
    // A tap in the strip's right part moves the frame on (and writes no dot).
    let n = strokes(&h, &nb, &l.sheet).len();
    h.click(Point::new(strip.x + strip.width * 0.92, strip.y + strip.height * 0.5));
    let moved = h.app.tablet.loupe.clone().unwrap();
    assert!(moved.x > l.x + l.w * 0.5, "moved on: {} → {}", l.x, moved.x);
    assert_eq!(strokes(&h, &nb, &l.sheet).len(), n, "no dot");
    // The next line: down, back to where lines begin.
    h.message(Message::Tablet(Msg::LoupeNewLine));
    let next = h.app.tablet.loupe.clone().unwrap();
    assert!(next.y > moved.y && next.x == next.line_x, "next line: {:?}", (next.x, next.y));
    h.message(Message::Tablet(Msg::Loupe(false)));
    assert!(h.app.tablet.loupe.is_none());
}

#[test]
fn mitwandern_moves_the_page_on_after_a_lift_in_the_band() {
    let mut h = opened("flow");
    h.message(Message::Tablet(Msg::WriteFlow(true)));
    // A squared page, zoomed in past its width (the view's: the outline floats over it).
    let grid = open(&h).pages.pages.iter().find(|p| p.placed.side == 0 && p.placed.spec.background == n0te_core::notebook::Background::Grid).unwrap().placed.clone();
    h.message(Message::Jump(grid.sheet_id.clone()));
    h.message(Message::Zoom(3.0));
    h.events(&[]);
    let cam = open(&h).camera;
    assert!(h.app.flow_page(open(&h).key).is_some(), "Mitwandern acts here");
    let band = h.app.flow_band(open(&h).key, &grid).expect("a band");
    // A word ending in the band: a moment later the page slides left under the pen.
    let end = Point::new(band.x + band.width / 2.0, band.y + band.height * 0.5);
    drag(&mut h, Point::new(end.x - 80.0, end.y), end, 8);
    assert_eq!(open(&h).camera, cam, "not at once");
    std::thread::sleep(std::time::Duration::from_millis(450));
    h.message(Message::Tablet(Msg::Frame));
    let slid = open(&h).camera;
    assert!(slid.x > cam.x + 50.0 / cam.zoom, "slid on: {} → {}", cam.x, slid.x);
    // At the page's right edge: a tap in the band goes a line down, back to its left edge.
    for _ in 0..40 {
        let c = open(&h).camera;
        if grid.rect.x1 < c.x + c.viewport.width / c.zoom - 40.0 / c.zoom {
            break;
        }
        h.scroll(Point::new(700.0, 500.0), -60.0, 0.0);
    }
    let at_edge = open(&h).camera;
    let band = h.app.flow_band(open(&h).key, &grid).expect("a band");
    h.click(Point::new(band.x + band.width / 2.0, band.y + band.height * 0.4));
    let next = open(&h).camera;
    assert!(next.y > at_edge.y && next.x < at_edge.x, "next line: {:?} → {:?}", (at_edge.x, at_edge.y), (next.x, next.y));
    assert!((next.x - (grid.rect.x0 - 12.0 / next.zoom)).abs() < 1.0, "back to the left edge");
}

#[test]
fn favourite_pens_are_kept_picked_and_let_go() {
    use n0te_desktop::tablet::{Msg, Tool};
    let mut h = opened("favs");
    h.message(Message::Tablet(Msg::Color(3)));
    h.message(Message::Tablet(Msg::Width(2)));
    h.message(Message::Tablet(Msg::AddFavourite));
    h.message(Message::Tablet(Msg::Tool(Tool::Marker)));
    h.message(Message::Tablet(Msg::Color(1)));
    h.message(Message::Tablet(Msg::AddFavourite));
    h.message(Message::Tablet(Msg::AddFavourite)); // the same again: still two
    assert_eq!(h.app.tablet.favourites.len(), 2);
    // Each shows the line its pen draws (kind, colour, width, line).
    h.frame();
    h.screenshot(shots().join("tablet-favourites.png"));
    // Picking the first gives the pen back as it was kept.
    h.message(Message::Tablet(Msg::Tool(Tool::Eraser)));
    h.message(Message::Tablet(Msg::Favourite(0)));
    assert_eq!((h.app.tablet.tool, h.app.tablet.set().color, h.app.tablet.set().width), (Tool::Pen, 3, 2));
    // Key 2: the marker.
    let [press, _] = h.key_event(iced::keyboard::Key::Character("2".into()), Some("2"));
    let iced::Event::Keyboard(press) = press else { unreachable!() };
    h.message(Message::Key(press));
    assert_eq!((h.app.tablet.tool, h.app.tablet.set().color), (Tool::Marker, 1));
    h.message(Message::Tablet(Msg::RemoveFavourite(0)));
    assert_eq!(h.app.tablet.favourites.len(), 1);
}

/// Every tool can be a favourite (the eraser with its mode and size, a way to select, the laser,
/// filling with a colour), six to a page; a swipe across them pages on.
#[test]
fn favourites_keep_any_tool_and_page_by_a_swipe() {
    use n0te_desktop::tablet::{EraserMode, Favourite, Msg, Tool};
    let mut h = opened("favs-tools");
    h.message(Message::Tablet(Msg::Tool(Tool::Eraser)));
    h.message(Message::Tablet(Msg::EraserMode(EraserMode::Area)));
    h.message(Message::Tablet(Msg::EraserSize(24.0)));
    h.message(Message::Tablet(Msg::AddFavourite));
    h.message(Message::Tablet(Msg::Tool(Tool::Space)));
    h.message(Message::Tablet(Msg::AddFavourite));
    h.message(Message::Tablet(Msg::Tool(Tool::Laser)));
    h.message(Message::Tablet(Msg::AddFavourite));
    h.message(Message::Tablet(Msg::Color(4)));
    h.message(Message::Tablet(Msg::FillHatch(true)));
    h.message(Message::Tablet(Msg::AddFillFavourite));
    assert_eq!(
        h.app.tablet.favourites[..3],
        [Favourite::Eraser { area: true, size: 24 }, Favourite::Select(Tool::Space), Favourite::Laser]
    );
    assert_eq!(h.app.tablet.favourites[3], Favourite::Fill { color: h.app.tablet.slot_ink(4), hatch: true });
    // Picking the eraser favourite from the pen: the area eraser, that big.
    h.message(Message::Tablet(Msg::EraserMode(EraserMode::Stroke)));
    h.message(Message::Tablet(Msg::Tool(Tool::Pen)));
    h.message(Message::Tablet(Msg::Favourite(0)));
    assert_eq!((h.app.tablet.tool, h.app.tablet.eraser_mode, h.app.tablet.eraser_size), (Tool::Eraser, EraserMode::Area, 24.0));
    h.message(Message::Tablet(Msg::Favourite(1)));
    assert_eq!(h.app.tablet.tool, Tool::Space);
    h.message(Message::Tablet(Msg::Favourite(3)));
    assert_eq!((h.app.tablet.tool, h.app.tablet.fill_hatch), (Tool::Fill, true));
    // Pens up to a second page; the bar shows six, a swipe across them shows the rest.
    h.message(Message::Tablet(Msg::Tool(Tool::Pen)));
    for c in 0..4 {
        h.message(Message::Tablet(Msg::Color(c)));
        h.message(Message::Tablet(Msg::AddFavourite));
    }
    assert_eq!(h.app.tablet.favourites.len(), 8);
    assert_eq!(h.app.tablet.favourite_pages(), (1, 2), "the page the new one went on");
    h.frame();
    let row = h.bounds_of(n0te_desktop::tablet::toolbar::tool_id("favourites")).expect("the favourites in the bar");
    let (from, to) = (Point::new(row.x + row.width * 0.2, row.center_y()), Point::new(row.x + row.width * 0.2 + 80.0, row.center_y()));
    drag(&mut h, from, to, 6);
    assert_eq!(h.app.tablet.favourite_pages().0, 0, "swiped back to the first page");
}

#[test]
fn the_geodreieck_guides_the_pen_and_the_compass_draws_round_its_needle() {
    use n0te_desktop::tablet::Msg;
    let mut h = opened("instruments");
    let (nb, sheet, a) = first_page(&h, 0.4, 0.5);
    let ids = |h: &Harness| strokes(h, &nb, &sheet).into_iter().map(|st| st.id).collect::<std::collections::HashSet<_>>();
    let new_one = |h: &Harness, old: &std::collections::HashSet<String>| strokes(h, &nb, &sheet).into_iter().find(|st| !old.contains(&st.id)).expect("a new stroke");
    let old = ids(&h);
    let before = old.len();
    // The Geodreieck: a line drawn wobbly just below its long side lies straight along it.
    h.message(Message::Tablet(Msg::Instrument(1)));
    let (r, cam) = { let o = open(&h); (h.app.tablet.ruler.expect("laid down").1, o.camera) };
    assert_eq!(r.kind, n0te_core::instruments::Kind::SetSquare);
    let below = |dx: f32, wob: f32| cam.to_screen(Rectangle::new(cam.origin, cam.viewport), r.cx + dx, r.cy + 4.0 / cam.zoom + wob);
    h.press_at(below(-60.0, 0.0));
    for i in 1..=12 {
        h.move_to(below(-60.0 + i as f32 * 10.0, if i % 2 == 0 { 3.0 } else { -3.0 } / cam.zoom));
    }
    h.release();
    let s = strokes(&h, &nb, &sheet);
    assert_eq!(s.len(), before + 1);
    let line = new_one(&h, &old).points;
    let ys: Vec<f32> = line.iter().map(|p| p.y).collect();
    let spread = ys.iter().cloned().fold(f32::MIN, f32::max) - ys.iter().cloned().fold(f32::MAX, f32::min);
    assert!(spread < 0.5, "straight along the edge: {spread}");

    // The compass: needle, radius, then round it.
    let old = ids(&h);
    h.message(Message::Tablet(Msg::Instrument(3)));
    assert!(h.app.tablet.compass.is_some() && h.app.tablet.ruler.is_none());
    let n = Point::new(a.x, a.y + 150.0);
    drag(&mut h, n, Point::new(n.x + 80.0, n.y), 6);
    let c = h.app.tablet.compass.clone().unwrap();
    assert_eq!(c.stage, 2);
    assert!(c.c.r > 10.0);
    // Draw a quarter round it (the pen anywhere outside the needle).
    h.press_at(Point::new(n.x + 120.0, n.y));
    for i in 1..=10 {
        let t = (i as f32 * 9.0).to_radians();
        h.move_to(Point::new(n.x + 120.0 * t.cos(), n.y + 120.0 * t.sin()));
    }
    h.release();
    let s = strokes(&h, &nb, &sheet);
    assert_eq!(s.len(), before + 2);
    let arc = new_one(&h, &old);
    let origin = { let o = open(&h); o.pages.pages.iter().find(|p| p.placed.sheet_id == sheet).unwrap().placed.rect };
    let off: f32 = arc.points.iter().map(|p| ((p.x + origin.x0 - c.c.cx).hypot(p.y + origin.y0 - c.c.cy) - c.c.r).abs()).fold(0.0, f32::max);
    assert!(off < 0.5, "on the circle: {off}");
}

#[test]
fn the_paint_bucket_fills_a_closed_box_and_not_an_open_page() {
    use n0te_desktop::tablet::{Msg, Tool};
    let mut h = opened("bucket");
    let (nb, sheet, a) = first_page(&h, 0.5, 0.6);
    // A box drawn in one stroke.
    let corners = [(0.0, 0.0), (140.0, 0.0), (140.0, 90.0), (0.0, 90.0), (0.0, 0.0)];
    h.press_at(Point::new(a.x, a.y));
    for w in corners.windows(2) {
        for i in 1..=8 {
            let t = i as f32 / 8.0;
            h.move_to(Point::new(a.x + w[0].0 + (w[1].0 - w[0].0) * t, a.y + w[0].1 + (w[1].1 - w[0].1) * t));
        }
    }
    h.release();
    let before = strokes(&h, &nb, &sheet).len();
    // No bucket in the bar: a colour is dragged out of it into the box.
    assert!(h.bounds_of(n0te_desktop::tablet::toolbar::tool_id("fill")).is_none(), "no bucket tool");
    let drag = |h: &mut Harness, to: Point| {
        let from = h.bounds_of(n0te_desktop::tablet::toolbar::tool_id("color-2")).expect("the third colour").center();
        h.press_at(from);
        for i in 1..=10 {
            let t = i as f32 / 10.0;
            h.move_to(Point::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t));
        }
        assert!(h.app.chrome.color_drag.is_some(), "the colour follows the pointer");
        h.release();
        assert!(h.app.chrome.color_drag.is_none());
    };
    let tool = h.app.tablet.tool;
    drag(&mut h, Point::new(a.x + 70.0, a.y + 45.0));
    let s = strokes(&h, &nb, &sheet);
    assert_eq!(s.len(), before + 1, "filled");
    let fill = s.iter().find(|st| st.brush.base_kind() == n0te_core::ink::KIND_FILL).expect("a fill");
    let third = h.app.tablet.slot_ink(2) & 0x00FF_FFFF;
    assert_eq!(fill.brush.color & 0x00FF_FFFF, third, "in the colour dragged, not the pen's");
    assert_eq!(h.app.tablet.tool, tool, "the tool stays");
    // Let go outside the box, on an open page: nothing, and it says why.
    drag(&mut h, Point::new(a.x - 150.0, a.y + 200.0));
    assert_eq!(strokes(&h, &nb, &sheet).len(), before + 1);
    assert_eq!(h.app.status.as_deref(), Some("Die Fläche ist nicht geschlossen"));
    // A click on a colour still just picks it.
    h.frame();
    let c4 = h.bounds_of(n0te_desktop::tablet::toolbar::tool_id("color-4")).unwrap().center();
    h.click(c4);
    assert_eq!(h.app.tablet.set().color, 4);
    assert_eq!(strokes(&h, &nb, &sheet).len(), before + 1);
    let _ = Msg::Tool(Tool::Pen);
}

#[test]
fn the_settings_of_n0te_tablet_have_the_pen_and_the_laptop() {
    use n0te_desktop::settings_ui::{self, Msg as S, Section};
    let mut h = opened("settings");
    h.message(Message::ShowSettings(true));
    h.message(Message::SettingsUi(S::Section(Section::Pen)));
    h.frame();
    assert_eq!(settings_ui::label(Section::Pen), "Stift");
    assert_eq!(settings_ui::label(Section::Devices), "Geräte & Freunde");
    assert!(settings_ui::sections().contains(&Section::Devices));
    // Writing with a finger: its row, picked, offers An / Aus under it (the right side is the pen's).
    let row = h.find("Mit dem Finger schreiben").expect("the finger switch");
    let before = h.app.tablet.finger_draws;
    h.click(row.center());
    assert_eq!(h.app.settings_page.picked, Some("finger_draws"));
    h.frame();
    let choice = h.find(if before { "Aus" } else { "An" }).expect("its choices under the row");
    h.click(choice.center());
    assert_eq!(h.app.tablet.finger_draws, !before, "switched");
    assert!(h.find("Seite wandert beim Schreiben mit").is_some());
    assert!(h.find("Stifttaste 1").is_some() && h.find("Radierer-Ende").is_some() && h.find("Dieser Stift").is_some());
    h.message(Message::SettingsUi(S::Close));
    assert!(!h.app.show_settings && matches!(h.app.screen, Screen::Notebook(_)), "back in the notebook");
}

/// The CI tour (`N0TE_TOUR=1`, what the iPad simulator runs while CI takes screenshots) at iPad
/// sizes: it fills an empty library with the demo notebook, opens it, draws with the pen and the
/// highlighter, shows the settings and an invite link. Screenshots of each step in landscape
/// (iPad Air, 1180 × 820 points at 2×) and portrait.
#[test]
fn the_ci_tour_walks_through_the_app_at_ipad_sizes() {
    assert!(n0te_desktop::set_mode(Mode::Tablet));
    for (name, size) in [("landscape", Size::new(1180.0, 820.0)), ("portrait", Size::new(820.0, 1180.0))] {
        let root = temp_root(&format!("tour-{name}"));
        std::fs::create_dir_all(&root).unwrap();
        let mut h = Harness::new(App::new(&root), "wgpu", size, 2.0).or_else(|| Harness::new(App::new(&root), "tiny-skia", size, 2.0)).expect("a renderer");
        // What the window reports when it opens (the harness has no window).
        h.message(Message::WindowSize(size));
        h.events(&[]);
        let shot = |h: &mut Harness, step: usize| h.screenshot(shots().join(format!("tour-{name}-{step}.png")));
        h.message(Message::Tour(0));
        h.events(&[]);
        assert!(!h.app.entries.is_empty(), "{name}: the demo notebook is in the library");
        shot(&mut h, 0);
        h.message(Message::Tour(1));
        h.events(&[]);
        h.events(&[]);
        assert!(matches!(h.app.screen, Screen::Notebook(_)), "{name}: a notebook is open");
        shot(&mut h, 1);
        let nb = open(&h).id.clone();
        let count = |h: &Harness| -> usize {
            assert!(n0te_desktop::saver::flush());
            assert!(n0te_desktop::saver::flush());
            open(h).pages.pages.iter().map(|p| h.app.lib.load_sheet(&nb, &p.placed.sheet_id).map(|s| s.strokes().len()).unwrap_or(0)).sum()
        };
        let before = count(&h);
        h.message(Message::Tour(2));
        h.events(&[]);
        assert_eq!(count(&h), before + 3, "{name}: three pen strokes stored");
        shot(&mut h, 2);
        h.message(Message::Tour(3));
        h.events(&[]);
        assert_eq!(count(&h), before + 6, "{name}: three highlighter strokes stored");
        assert_eq!(h.app.tablet.tool, Tool::Marker);
        shot(&mut h, 3);
        h.message(Message::Tour(4));
        h.events(&[]);
        assert!(h.app.show_settings, "{name}: settings shown");
        shot(&mut h, 4);
        h.message(Message::Tour(5));
        h.events(&[]);
        assert!(!h.app.show_settings);
        assert_eq!(h.app.tablet.tool, Tool::Pen);
        h.message(Message::Tour(6));
        h.events(&[]);
        assert!(h.app.joining.as_deref().is_some_and(|l| l.contains("AAECAwQF")), "{name}: the join dialog has the link");
        assert!(matches!(h.app.screen, Screen::Library), "{name}: an invite link opened in a notebook goes to the library, where its dialog is");
        shot(&mut h, 6);
        h.message(Message::Tour(7));
        h.events(&[]);
        assert!(h.app.joining.is_none() && matches!(h.app.screen, Screen::Library) && h.app.show_imports, "{name}: the import list in the library");
        // The PDF CI puts into the app's Documents (here a made-up one, not the machine's own).
        let pdf = root.join("Skript.pdf");
        std::fs::write(&pdf, harness::chapters_pdf()).unwrap();
        h.app.pdfs = vec![(pdf, std::time::SystemTime::now())];
        shot(&mut h, 7);
        let before = h.app.entries.len();
        h.message(Message::Tour(8));
        h.events(&[]);
        h.events(&[]);
        assert!(matches!(h.app.screen, Screen::Notebook(_)), "{name}: the imported PDF is open");
        assert_eq!(h.app.entries.len(), before + 1, "{name}: a new notebook");
        shot(&mut h, 8);
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// Fingers on the iPad (and touch screens): iced brings them as touches only. A finger held
/// still on the page opens the hold menu (Android's long press, the mouse's right click); a
/// short tap doesn't; a finger that wanders pans instead. With "write with a finger" on, a
/// resting finger is writing and opens nothing.
#[test]
fn a_finger_held_on_the_page_opens_the_hold_menu() {
    let mut h = opened("finger-hold");
    let (_, _, at) = first_page(&h, 0.5, 0.7);
    h.tap(at);
    assert!(h.app.chrome.menu.is_none(), "a tap opens nothing");
    h.finger_down(1, at);
    std::thread::sleep(n0te_desktop::widgets::HOLD + std::time::Duration::from_millis(80));
    h.events(&[]);
    assert!(matches!(h.app.chrome.menu, Some((n0te_desktop::editor::Menu::Hold, _))), "held: the hold menu");
    h.finger_up(1, at);
    assert!(matches!(h.app.chrome.menu, Some((n0te_desktop::editor::Menu::Hold, _))), "lifting after the hold keeps it open");
    h.message(Message::Chrome(n0te_desktop::editor::Msg::Close));
    assert!(h.app.chrome.menu.is_none());
    // A finger that wanders: no menu.
    h.finger_down(1, at);
    h.finger_move(1, Point::new(at.x + 40.0, at.y + 30.0));
    std::thread::sleep(n0te_desktop::widgets::HOLD + std::time::Duration::from_millis(80));
    h.events(&[]);
    h.finger_up(1, Point::new(at.x + 40.0, at.y + 30.0));
    assert!(h.app.chrome.menu.is_none(), "panning opens nothing");
    // Writing with the finger: resting is part of writing.
    h.message(Message::Tablet(Msg::FingerDraws(true)));
    h.finger_down(1, at);
    std::thread::sleep(n0te_desktop::widgets::HOLD + std::time::Duration::from_millis(80));
    h.events(&[]);
    h.finger_up(1, at);
    assert!(h.app.chrome.menu.is_none(), "a writing finger opens no menu");
}

/// The bar with fingers (the iPad): a tap on the chosen pen opens its menu, a tap beside closes
/// it, a tap on another tool picks it; a held finger on a width opens its slider (the right
/// click), a held zoom chip its menu without toggling the lock.
#[test]
fn fingers_work_the_bar_like_the_mouse() {
    use n0te_desktop::editor::{self, Menu};
    use n0te_desktop::tablet::toolbar::tool_id;
    let mut h = opened("finger-bar");
    let menu = |h: &Harness| h.app.chrome.menu.map(|(m, _)| m);
    let hold = |h: &mut Harness, p: Point| {
        h.finger_down(1, p);
        std::thread::sleep(n0te_desktop::widgets::HOLD + std::time::Duration::from_millis(80));
        h.events(&[]);
        h.finger_up(1, p);
    };
    let pen = h.bounds_of(tool_id("pen")).expect("the pen");
    h.tap(pen.center());
    assert_eq!(menu(&h), Some(Menu::Pen), "a tap on the chosen pen opens its menu");
    h.tap(Point::new(900.0, 600.0));
    assert_eq!(menu(&h), None, "a tap beside closes it");
    let eraser = h.bounds_of(tool_id("eraser")).unwrap();
    h.tap(eraser.center());
    assert_eq!((h.app.tablet.tool, menu(&h)), (Tool::Eraser, None), "a tap picks the eraser");
    let width = h.bounds_of(tool_id("width-2")).unwrap();
    hold(&mut h, width.center());
    assert_eq!(menu(&h), Some(Menu::Width(2)), "a held finger is the right click");
    h.tap(Point::new(900.0, 600.0));
    let zoom = h.bounds_of(editor::id("chip-zoom")).expect("the zoom chip");
    let locked = open(&h).zoom_lock;
    hold(&mut h, zoom.center());
    assert_eq!((menu(&h), open(&h).zoom_lock), (Some(Menu::Zoom), locked), "held: its menu, the lock as it was");
    h.tap(Point::new(900.0, 600.0));
    h.tap(zoom.center());
    assert_eq!(open(&h).zoom_lock, !locked, "a tap toggles the lock");
}

/// A swipe sideways across the bar's colours switches the palette (as on the tablet); it neither
/// picks a colour nor drags one out, and the colours click as before afterwards.
#[test]
fn a_swipe_across_the_colours_switches_the_palette() {
    use n0te_desktop::tablet::toolbar::tool_id;
    let mut h = opened("swipe");
    h.message(Message::Tablet(Msg::Color(1)));
    let before = h.app.tablet.set().palette;
    let n = h.app.tablet.set().palettes.len();
    let swipe = |h: &mut Harness, dx: f32| {
        let from = h.bounds_of(tool_id("color-3")).expect("a colour").center();
        h.press_at(from);
        for i in 1..=8 {
            h.move_to(Point::new(from.x + dx * i as f32 / 8.0, from.y + i as f32 * 0.5));
        }
        assert!(h.app.chrome.color_drag.is_none(), "not a colour dragged out");
        h.release();
        h.frame();
    };
    swipe(&mut h, -70.0);
    assert_eq!(h.app.tablet.set().palette, (before + 1) % n, "to the left: the next palette");
    assert_eq!(h.app.tablet.set().color, 1, "no colour picked by the swipe");
    swipe(&mut h, 70.0);
    assert_eq!(h.app.tablet.set().palette, before, "to the right: back");
    // Nothing stays pressed or half dragged: the mouse moves on without a colour, a click picks.
    h.move_to(Point::new(700.0, 600.0));
    assert!(h.app.chrome.color_drag.is_none());
    let c4 = h.bounds_of(tool_id("color-4")).unwrap().center();
    h.click(c4);
    assert_eq!(h.app.tablet.set().color, 4);
}

/// Pen and marker each have their own palettes, colour and width: the marker writes in
/// highlighter colours at its own width, and picking the pen again brings its colour back.
#[test]
fn pen_and_marker_keep_their_own_colours_and_widths() {
    use n0te_core::pens;
    let mut h = opened("inks");
    let (nb, sheet, a) = first_page(&h, 0.3, 0.7);
    h.message(Message::Tablet(Msg::Tool(Tool::Pen)));
    h.message(Message::Tablet(Msg::Color(2)));
    h.message(Message::Tablet(Msg::Width(3)));
    h.message(Message::Tablet(Msg::Tool(Tool::Marker)));
    assert_eq!(h.app.tablet.set().colors(), pens::MARKER_PALETTES[0], "the marker's colours in the bar");
    assert_eq!((h.app.tablet.set().color, h.app.tablet.set().width), (0, 1), "its own colour and width");
    h.message(Message::Tablet(Msg::Color(4)));
    let old: Vec<String> = strokes(&h, &nb, &sheet).into_iter().map(|s| s.id).collect();
    drag(&mut h, a, Point::new(a.x + 120.0, a.y), 8);
    let s = strokes(&h, &nb, &sheet).into_iter().find(|s| !old.contains(&s.id)).expect("a marker stroke");
    assert_eq!(s.brush.color & 0x00FF_FFFF, pens::MARKER_PALETTES[0][4] & 0x00FF_FFFF);
    assert_eq!(s.brush.width, pens::MARKER_WIDTHS[1] * pens::MARKER_WIDTH_MUL);
    // Back to the pen: its colour and width as left; the eraser after it shows the pen's.
    h.message(Message::Tablet(Msg::Tool(Tool::Pen)));
    assert_eq!((h.app.tablet.set().color, h.app.tablet.set().width, h.app.tablet.ink()), (2, 3, pens::PALETTES[0][2]));
    h.message(Message::Tablet(Msg::Tool(Tool::Eraser)));
    assert!(!h.app.tablet.marker_shown());
    // The marker's palettes switch on their own.
    h.message(Message::Tablet(Msg::Tool(Tool::Marker)));
    h.message(Message::Tablet(Msg::Palette(2)));
    h.message(Message::Tablet(Msg::Tool(Tool::Pen)));
    assert_eq!(h.app.tablet.set().palette, 0, "the pen's palette stays");
    assert_eq!(h.app.tablet.inks[1].palette, 2);
}

/// The colour menu (1.0, pkg M: a right click or a hold on a colour; tap and done, 264 px): a
/// preset applies to the slot and closes; another slot is edited from the menu; "Eigene Farbe" a
/// step in applies at once, keeps it on letting go (recent), "Zurück" goes back to the old one;
/// the palette's own menu resets it and keeps the colour as a favourite pen; "Füllen" a step in.
#[test]
fn the_colour_menu_sets_a_slot_of_the_palette_shown() {
    use n0te_desktop::editor::{self, Menu};
    use n0te_desktop::tablet::toolbar::tool_id;
    let mut h = opened("colourmenu");
    h.message(Message::Tablet(Msg::Tool(Tool::Pen)));
    let b = h.bounds_of(tool_id("color-1")).expect("a colour");
    h.message(Message::Chrome(editor::Msg::Open(Menu::Color(1), b)));
    h.frame();
    h.screenshot(shots().join("tablet-colour-menu.png"));
    let own = h.bounds_of(tool_id("color-own")).expect("Eigene Farbe");
    assert!(own.width <= n0te_desktop::ui::COMPACT_W + 0.5, "a small menu: {own:?}");
    assert!(h.find(format!("#{:06X}", n0te_core::pens::PALETTES[0][1] & 0x00FF_FFFF)).is_some(), "the slot's colour at Eigene Farbe");
    assert!(h.find(n0te_desktop::i18n::tr("Standard")).is_some() && h.bounds_of(tool_id("palette-menu")).is_some());
    // "Eigene Farbe": the picker applies at once; letting go keeps it (recent); "Zurück".
    h.message(Message::Chrome(editor::Msg::Sub(Some("own"))));
    h.frame();
    h.screenshot(shots().join("tablet-colour-own.png"));
    let old = h.app.tablet.set().slot(1);
    h.message(Message::Tablet(Msg::ColorHsv(1, 200.0, 0.6, 0.7)));
    let want = n0te_core::pens::from_hsv(200.0, 0.6, 0.7) | 0xFF00_0000;
    h.frame();
    assert!(h.find(format!("#{:06X}", want & 0x00FF_FFFF)).is_some(), "the new colour's hex");
    assert_eq!((h.app.tablet.set().slot(1), h.app.tablet.set().color), (want, 1), "applied at once");
    assert!(h.app.chrome.menu.is_some(), "and still open");
    h.message(Message::Tablet(Msg::ColorDone(1)));
    assert_eq!(h.app.tablet.recent.first(), Some(&want));
    let back = h.bounds_of(tool_id("color-back")).expect("Zurück");
    h.click(back.center());
    assert_eq!(h.app.tablet.set().slot(1), old, "back to the old colour");
    assert_eq!(h.app.chrome.sub, None, "the menu's first step again");
    // The colours used last that the palette doesn't hold.
    h.frame();
    let recent = n0te_desktop::i18n::tr("Zuletzt benutzt");
    assert!(h.bounds_of(tool_id("color-recent")).is_some(), "the recent row");
    assert!([recent.to_string(), n0te_desktop::theme::cased(recent), recent.to_uppercase()].iter().any(|t| h.find(t.as_str()).is_some()), "its caption");
    // A preset: this slot gets it, the menu closes (tap and done).
    h.message(Message::Tablet(Msg::SetColor(1, n0te_core::pens::PRESETS[4])));
    assert_eq!(h.app.tablet.set().slot(1), n0te_core::pens::PRESETS[4] | 0xFF00_0000);
    assert!(h.app.chrome.menu.is_none(), "closed");
    // Another slot from the menu: it stays open on that one.
    h.message(Message::Chrome(editor::Msg::Open(Menu::Color(1), b)));
    h.message(Message::Tablet(Msg::EditSlot(3)));
    assert!(matches!(h.app.chrome.menu, Some((Menu::Color(3), _))));
    h.message(Message::Tablet(Msg::SetColor(3, n0te_core::pens::PRESETS[16])));
    assert_eq!(h.app.tablet.set().slot(3), n0te_core::pens::PRESETS[16]);
    // The palette's menu: reset, a favourite pen with this colour; the marker's palette is its own.
    h.message(Message::Chrome(editor::Msg::Open(Menu::Color(3), b)));
    h.message(Message::Chrome(editor::Msg::Sub(Some("palette"))));
    h.frame();
    h.screenshot(shots().join("tablet-colour-palette.png"));
    let pens = n0te_desktop::i18n::tr("Paletten des Stifts");
    assert!([pens.to_string(), n0te_desktop::theme::cased(pens), pens.to_uppercase()].iter().any(|t| h.find(t.as_str()).is_some()), "the pen's palettes");
    let favs = h.app.tablet.favourites.len();
    click_on(&mut h, tool_id("palette-favourite"));
    assert_eq!(h.app.tablet.favourites.len(), favs + 1, "a favourite pen");
    assert!(matches!(h.app.tablet.favourites.last(), Some(n0te_desktop::tablet::Favourite::Pen { color, marker: false, .. }) if *color == n0te_core::pens::PRESETS[16] | 0xFF00_0000));
    assert_eq!(h.app.tablet.inks[1].palettes[0], n0te_core::pens::MARKER_PALETTES[0]);
    h.message(Message::Tablet(Msg::ResetPalette));
    assert_eq!(h.app.tablet.set().colors(), n0te_core::pens::PALETTES[0]);
    // "Füllen": area or hatching, as a favourite.
    h.message(Message::Chrome(editor::Msg::Open(Menu::Color(0), b)));
    click_on(&mut h, tool_id("color-fill"));
    click_on(&mut h, tool_id("fill-hatch"));
    assert!(h.app.tablet.fill_hatch);
    assert!(h.bounds_of(tool_id("fill-favourite")).is_some());
    // The pipette: the next touch on a page takes the ink there into the slot.
    h.message(Message::Chrome(editor::Msg::Close));
    let (_, _, a) = first_page(&h, 0.4, 0.75);
    h.message(Message::Tablet(Msg::Color(2)));
    drag(&mut h, a, Point::new(a.x + 80.0, a.y), 6);
    h.message(Message::Tablet(Msg::Pipette(0)));
    h.press_at(Point::new(a.x + 40.0, a.y));
    h.release();
    assert_eq!(h.app.tablet.set().slot(0), n0te_core::pens::PALETTES[0][2], "the stroke's colour");
    assert!(h.app.tablet.pipette.is_none());
}

/// The pen menu (1.0, pkg M: 264 px like every menu): the four pens, the lines, "Füller
/// einstellen" a step in with pressure, tempo, nib and pointed ends (nothing lost).
#[test]
fn the_pen_menu_is_small_and_the_fountain_pen_is_a_step_in() {
    use n0te_desktop::editor::{self, Menu};
    use n0te_desktop::tablet::toolbar::tool_id;
    let mut h = opened("penmenu");
    h.message(Message::Tablet(Msg::Pen(n0te_core::pens::PenType::Fountain)));
    let pen = h.bounds_of(tool_id("pen")).expect("the pen");
    h.message(Message::Chrome(editor::Msg::Open(Menu::Pen, pen)));
    h.frame();
    h.screenshot(shots().join("tablet-pen-menu.png"));
    let row = h.bounds_of(tool_id("fountain")).expect("Füller einstellen");
    assert!(row.width <= n0te_desktop::ui::COMPACT_W + 0.5, "264: {row:?}");
    for p in n0te_core::pens::PenType::ALL {
        assert!(h.bounds_of(tool_id(&format!("pen-{}", p.key()))).is_some(), "{p:?}");
    }
    click_on(&mut h, tool_id("dash-2"));
    assert_eq!(h.app.tablet.dash, 2);
    click_on(&mut h, tool_id("fountain"));
    assert_eq!(h.app.chrome.sub, Some("fountain"));
    h.frame();
    h.screenshot(shots().join("tablet-pen-fountain.png"));
    for t in ["Druck", "Tempo", "Rund", "Schräg", "Breit", "Spitze Enden"] {
        assert!(h.find(n0te_desktop::i18n::tr(t)).is_some() || h.find(n0te_desktop::theme::cased(n0te_desktop::i18n::tr(t))).is_some(), "{t}");
    }
    let taper = h.app.tablet.fountain.taper;
    click_on(&mut h, tool_id("taper"));
    assert_eq!(h.app.tablet.fountain.taper, !taper);
    click_on(&mut h, tool_id("nib-2"));
    assert_eq!(h.app.tablet.fountain.nib, n0te_core::pens::Nib::Flat);
    // A pencil has no line choice.
    h.message(Message::Chrome(editor::Msg::Sub(None)));
    h.message(Message::Tablet(Msg::Pen(n0te_core::pens::PenType::Pencil)));
    h.message(Message::Chrome(editor::Msg::Open(Menu::Pen, pen)));
    h.frame();
    assert!(h.bounds_of(tool_id("dash-0")).is_none());
}

/// The hold menu (1.0, pkg M): the card by default (tiles four to a row, the page's row, "Mehr"
/// in its place), the bar, the ring (dragged towards a tile and let go); only what works there;
/// the settings piece picks the style and the tiles, and tries them on its paper.
#[test]
fn the_hold_menu_is_a_card_a_bar_or_a_ring() {
    use n0te_core::hold::{Style, Tile};
    use n0te_desktop::editor::Menu;
    use n0te_desktop::hold::{self, Msg as H, id};
    let mut h = opened("holdmenus");
    let (_, _, a) = first_page(&h, 0.5, 0.7);
    let menu = |h: &Harness| h.app.chrome.menu.map(|(m, _)| m);
    // The card: the standard eight, the page's row.
    h.right_click(a);
    assert_eq!(menu(&h), Some(Menu::Hold));
    h.frame();
    h.screenshot(shots().join("hold-card.png"));
    for t in Tile::DEFAULT {
        assert!(h.bounds_of(id(&format!("tile-{}", t.key()))).is_some(), "{t:?}");
    }
    let tile = h.bounds_of(id("tile-text")).unwrap();
    assert!(tile.height >= 70.0, "big tiles: {tile:?}");
    assert!(h.bounds_of(id("page-new")).is_some() && h.bounds_of(id("page-mark")).is_some() && h.bounds_of(id("page-turn")).is_some());
    // Mehr: the tiles not picked, in the menu's place.
    click_on(&mut h, id("more"));
    assert!(h.app.hold.more);
    assert!(h.bounds_of(id("more-pdf")).is_some() && h.bounds_of(id("more-laser")).is_some() && h.bounds_of(id("more-text")).is_none());
    h.frame();
    h.screenshot(shots().join("hold-more.png"));
    // A page after this one from the page's row.
    h.message(n0te_desktop::app::Message::Chrome(n0te_desktop::editor::Msg::Close));
    let pages = open(&h).pages.pages.len();
    h.right_click(a);
    click_on(&mut h, id("page-new"));
    assert_eq!(open(&h).pages.pages.len(), pages + 1, "a new page");
    assert_eq!(menu(&h), None);
    // Marked from the hold menu.
    h.right_click(a);
    click_on(&mut h, id("page-mark"));
    assert!(!open(&h).nb.marked().is_empty(), "marked");
    // The bar.
    h.message(Message::Hold(H::Style(Style::Bar)));
    h.right_click(a);
    h.frame();
    h.screenshot(shots().join("hold-bar.png"));
    assert!(h.bounds_of(id("tile-select")).is_some() && h.bounds_of(id("tile-video")).is_none(), "six in the bar");
    h.message(Message::Chrome(n0te_desktop::editor::Msg::Close));
    // The ring: centred on the finger; dragging right lights the first wedge, letting go runs it.
    h.message(Message::Hold(H::Style(Style::Ring)));
    h.right_click(a);
    h.frame();
    h.screenshot(shots().join("hold-ring.png"));
    // What was said before ("Seite gemerkt") waits: it would lie over the ring's page row.
    h.app.status = Some("Seite gemerkt".into());
    h.frame();
    assert!(n0te_desktop::library::toast(&h.app).is_none(), "no toast over the hold menu");
    let ring = h.bounds_of(id("ring")).expect("the ring");
    assert!((ring.center_x() - a.x).abs() < 2.0 && (ring.center_y() - a.y).abs() < 2.0, "centred on the finger: {ring:?} {a:?}");
    h.message(Message::Hold(H::Ring(Point::new(a.x, a.y + 110.0), false)));
    assert_eq!(h.app.hold.lit, Some(2), "down: the third wedge");
    h.message(Message::Hold(H::Ring(Point::new(a.x + 110.0, a.y), true)));
    assert_eq!(h.app.tablet.tool, Tool::Lasso, "Auswählen ran");
    assert_eq!(menu(&h), None);
    // Let go in the middle: the ring stays for a tap.
    h.right_click(a);
    h.message(Message::Hold(H::Ring(Point::new(a.x + 3.0, a.y + 2.0), true)));
    assert_eq!(menu(&h), Some(Menu::Hold));
    h.message(Message::Chrome(n0te_desktop::editor::Msg::Close));
    // The settings piece: the three pictures, the tiles to pick and sort, the pen; its paper.
    h.message(Message::Hold(H::Style(Style::Card)));
    h.message(Message::Hold(H::Toggle(Tile::Laser)));
    h.message(Message::Hold(H::Move(8, -8)));
    assert_eq!(n0te_core::hold::parse(&h.app.settings.hold_tiles).first(), Some(&Tile::Laser));
    h.right_click(a);
    assert!(h.bounds_of(id("tile-laser")).is_some());
    h.message(Message::Chrome(n0te_desktop::editor::Msg::Close));
    h.message(Message::Hold(H::Reset));
    assert_eq!(n0te_core::hold::parse(&h.app.settings.hold_tiles), Tile::DEFAULT.to_vec());
    h.message(Message::ShowSettings(true));
    // Einstellungen › Finger & Gesten › Kacheln und Vorschau (package E's place for it).
    h.message(Message::SettingsUi(n0te_desktop::settings_ui::Msg::Goto("hold_tiles")));
    assert_eq!(h.app.settings_page.topic, Some("hold_tiles"));
    h.message(Message::Hold(H::Sorting(true)));
    h.frame();
    // (The piece fills the topic's page: scrolled down it.)
    h.scroll(Point::new(700.0, 500.0), 0.0, -990.0);
    h.frame();
    h.screenshot(shots().join("hold-settings.png"));
    for name in ["style-card", "style-bar", "style-ring", "sort", "pen", "off-select", "on-pdf"] {
        assert!(h.bounds_of(id(name)).is_some(), "{name}");
    }
    assert!(h.find(n0te_desktop::i18n::trf("{} von {}", &[&8, &14])).is_some(), "8 von 14");
    h.message(Message::Hold(H::Pen(true)));
    assert!(h.app.settings.hold_pen);
    h.scroll(Point::new(700.0, 500.0), 0.0, -4000.0);
    h.frame();
    h.screenshot(shots().join("hold-settings-end.png"));
    h.message(Message::Hold(H::Try(Some(Point::new(500.0, 500.0)))));
    h.frame();
    h.screenshot(shots().join("hold-try.png"));
    click_on(&mut h, id("tile-graph"));
    assert_eq!(h.app.hold.said.as_deref(), Some(n0te_desktop::i18n::tr("Graph")));
    assert!(h.app.hold.trying.is_none());
    let _ = hold::CARD_W;
}

#[test]
fn the_palette_menu_stays_open_while_paging_through_palettes() {
    use n0te_desktop::editor::{self, Menu};
    let mut h = opened("palette");
    let b = Rectangle::new(Point::new(600.0, 20.0), Size::new(38.0, 38.0));
    h.message(Message::Chrome(editor::Msg::Open(Menu::Color(0), b)));
    assert!(h.app.chrome.menu.is_some());
    let before = h.app.tablet.set().palette;
    // An arrow, a name or a swipe pages on: the menu stays.
    h.message(Message::Tablet(Msg::Palette(before + 1)));
    assert_eq!(h.app.tablet.set().palette, before + 1);
    assert!(h.app.chrome.menu.is_some(), "still open after picking a palette");
    // A finger on the card (not on a button) doesn't close it either.
    let (x, y) = (b.center_x(), b.y + b.height + 40.0);
    h.finger_down(7, Point::new(x, y));
    h.finger_up(7, Point::new(x, y));
    assert!(h.app.chrome.menu.is_some(), "a tap on the card keeps it open");
}

#[test]
fn a_toast_goes_by_itself_and_a_tap_closes_it() {
    let mut h = opened("toast");
    h.message(Message::Tablet(Msg::Tool(Tool::Pen)));
    h.app.status = Some("13 Striche weggekritzelt".into());
    h.app.status_at = Some(std::time::Instant::now());
    h.message(Message::TickRest);
    assert!(h.app.status.is_some(), "not yet");
    h.app.status_at = Some(std::time::Instant::now() - std::time::Duration::from_secs(8));
    h.message(Message::TickRest);
    assert!(h.app.status.is_none(), "gone after its time");
    assert_eq!(n0te_desktop::app::flash_ms("kurz", false), 2000);
    assert_eq!(n0te_desktop::app::flash_ms("kurz", true), 8000);
    // Where the toast is, the pen doesn't write: that place is cut out of the ink areas.
    h.app.status = Some("13 Striche weggekritzelt".into());
    let toast = n0te_desktop::library::toast_rect(&h.app, h.app.window).expect("a toast");
    let c = Point::new(toast.center_x(), toast.center_y());
    assert!(!h.app.ink_areas().iter().any(|a| a.contains(c)), "the pen taps the toast");
}

#[test]
fn the_tools_wrap_onto_more_rows_in_a_window_snapped_to_half_the_screen() {
    use n0te_desktop::editor::id;
    use n0te_desktop::tablet::toolbar::tool_id;
    assert!(n0te_desktop::set_mode(Mode::Tablet));
    for size in [Size::new(480.0, 600.0), Size::new(640.0, 800.0), Size::new(720.0, 900.0)] {
        let root = temp_root("halfscreen");
        let nb = demo::save_into(&Library::open(&root).unwrap());
        let mut h = Harness::new(App::new(&root), "tiny-skia", size, 1.0).expect("a renderer");
        h.message(Message::Open(nb.clone()));
        h.message(Message::WindowSize(size));
        h.events(&[]);
        h.events(&[]);
        // Every tool and button of the bar lies in the window (rows wrap instead of being cut off).
        let ids = [tool_id("pen"), tool_id("eraser"), tool_id("laser"), tool_id("color-5"), tool_id("width-3"), id("back"), id("undo"), id("add"), id("share")];
        for t in ids {
            let b = h.bounds_of(t.clone()).unwrap_or_else(|| panic!("{t:?} shows at {size:?}"));
            assert!(b.x >= 0.0 && b.x + b.width <= size.width + 0.5 && b.y + b.height <= size.height, "{t:?} at {b:?} is cut off at {size:?}");
        }
        let c = open(&h).camera;
        assert!(c.viewport.height > size.height * 0.5, "the pages keep room under the bar: {c:?}");
    }
}

#[test]
fn button_2_and_the_eraser_end_do_what_they_are_set_to() {
    let mut h = opened("pen-buttons");
    let (nb, sheet, a) = first_page(&h, 0.5, 0.75);
    let old: Vec<String> = strokes(&h, &nb, &sheet).into_iter().map(|s| s.id).collect();
    let sample = |x: f32, t: u32| Sample { x: a.x + x, y: a.y, pressure: 0.5, tilt: (0.0, 0.0), t_ms: t };
    let stroke = |h: &mut Harness, eraser: bool, button2: bool, t0: u32| {
        let ev = |phase, samples: Vec<Sample>| PenEvent { phase, samples, eraser, barrel: false, button2, real: true };
        h.message(Message::Pen(ev(Phase::Down, vec![sample(0.0, t0)])));
        h.message(Message::Pen(ev(Phase::Move, (1..12).map(|i| sample(i as f32 * 8.0, t0 + i * 8)).collect())));
        h.message(Message::Pen(ev(Phase::Up, vec![sample(100.0, t0 + 100)])));
    };
    // Button 2 set to mark: the marker for that stroke.
    h.message(Message::Tablet(Msg::Barrel2("mark")));
    stroke(&mut h, false, true, 1000);
    let s = strokes(&h, &nb, &sheet);
    let new = s.iter().find(|st| !old.contains(&st.id)).expect("drawn");
    assert_eq!(new.brush.base_kind(), n0te_core::ink::KIND_MARKER, "with the marker");
    assert_eq!(h.app.tablet.tool, Tool::Pen);
    // The eraser end set to nothing: it writes like the tip.
    h.message(Message::Tablet(Msg::EraserEnd("none")));
    let before = strokes(&h, &nb, &sheet).len();
    stroke(&mut h, true, false, 3000);
    assert_eq!(strokes(&h, &nb, &sheet).len(), before + 1, "written with the eraser end");
    // Back to erasing (the default): it takes the strokes it crosses.
    h.message(Message::Tablet(Msg::EraserEnd("erase")));
    stroke(&mut h, true, false, 5000);
    assert!(strokes(&h, &nb, &sheet).len() < before + 1, "erased");
    assert_eq!((h.app.tablet.barrel2, h.app.tablet.eraser_end), ("mark", "erase"));
}

#[test]
fn the_pen_pane_in_the_settings_shows_what_the_pen_does() {
    use n0te_desktop::settings_ui::{Msg as S, Section};
    let mut h = opened("pen-test");
    h.message(Message::ShowSettings(true));
    h.message(Message::SettingsUi(S::Section(Section::Pen)));
    h.frame();
    h.events(&[]);
    let pad = h.bounds_of(n0te_desktop::tablet::pentest::pad_id()).expect("the page shows on the right");
    let test = h.app.tablet.pen_test.as_ref().expect("the pane takes the pen");
    assert!(test.bounds.is_some(), "it said where it is");
    assert_eq!(h.app.ink_areas(), vec![test.bounds.unwrap()], "the pen writes on its page only");
    assert_eq!(test.doing(&h.app.tablet).0, n0te_core::pen_picture::Doing::Waiting, "halte ihn hierher");
    // Button 1 marks (set here): a stroke with it held is marked on the page, its row lights up.
    h.message(Message::SettingsUi(S::Set("pen_button", "mark".into())));
    assert_eq!(h.app.tablet.barrel, "mark");
    let c = pad.center();
    let s = |x: f32, p: f32| Sample { x: c.x + x, y: c.y, pressure: p, tilt: (20.0, -10.0), t_ms: 0 };
    let ev = |phase, samples| Message::Pen(PenEvent { phase, samples, eraser: false, barrel: true, button2: false, real: true });
    h.message(ev(Phase::Down, vec![s(0.0, 0.3)]));
    h.message(ev(Phase::Move, vec![s(10.0, 0.5), s(20.0, 0.8)]));
    let test = h.app.tablet.pen_test.as_ref().unwrap();
    assert_eq!(test.trail.len(), 2);
    assert!(test.trail.iter().all(|g| g.mark), "marked");
    assert_eq!(test.doing(&h.app.tablet).0, n0te_core::pen_picture::Doing::Input(1, "mark"));
    h.frame();
    h.message(ev(Phase::Up, vec![s(20.0, 0.0)]));
    // All readings: what n0te does with it.
    h.message(Message::SettingsUi(S::Readings(true)));
    h.frame();
    assert!(h.find("n0te macht daraus").is_some() && h.find("Stift, abgehoben").is_some() && h.find("Stifttaste 1").is_some(), "what the pen reports, what n0te makes of it");
    assert!(h.find("Werkzeug").is_some() && h.find("Messungen").is_some());
    h.message(Message::SettingsUi(S::Readings(false)));
    h.message(Message::Tablet(Msg::PenTestClear));
    assert!(h.app.tablet.pen_test.as_ref().unwrap().trail.is_empty(), "Leeren");
    // Another area: the pane lets the pen go.
    h.message(Message::SettingsUi(S::Section(Section::View)));
    assert!(h.app.ink_areas().is_empty());
    if let Ok(dir) = std::env::var("N0TE_SETTINGS_SHOTS") {
        h.message(Message::SettingsUi(S::Section(Section::Pen)));
        h.frame();
        h.events(&[]);
        let pad = h.bounds_of(n0te_desktop::tablet::pentest::pad_id()).expect("the page");
        let c = pad.center();
        let s = |x: f32, y: f32, p: f32| Sample { x: c.x - 100.0 + x, y: c.y - 60.0 + y, pressure: p, tilt: (0.0, 0.0), t_ms: 0 };
        let ev = |phase, samples, barrel| Message::Pen(PenEvent { phase, samples, eraser: false, barrel, button2: false, real: true });
        h.message(ev(Phase::Down, vec![s(0.0, 0.0, 0.3)], false));
        h.message(ev(Phase::Move, (0..60).map(|i| s(i as f32 * 3.0, 20.0 * (i as f32 / 4.0).sin(), 0.2 + 0.6 * (i as f32 / 60.0))).collect(), false));
        h.message(ev(Phase::Up, vec![s(180.0, 0.0, 0.0)], false));
        h.message(ev(Phase::Down, vec![s(20.0, 80.0, 0.5)], true));
        h.message(ev(Phase::Move, vec![s(30.0, 80.0, 0.5)], true));
        h.screenshot(std::path::Path::new(&dir).join("pen-tablet.png"));
        h.message(Message::SettingsUi(S::Readings(true)));
        h.screenshot(std::path::Path::new(&dir).join("pen-readings.png"));
    }
}

/// Presenting: the slide's sheet, its rectangle (page points) and where it lies on the screen.
fn presented(h: &Harness) -> (String, String, n0te_core::ink::Rect, Rectangle) {
    let o = open(h);
    let sheet = o.slides.as_ref().expect("slide mode").sheet.clone();
    let r = o.pages.pages[o.pages.page_of_sheet(&sheet).unwrap()].placed.rect;
    (o.id.clone(), sheet, r, n0te_desktop::slides::screen_rect(o))
}

/// Presenting with Strecken: the slide fills the screen exactly, distorted; the pen (and the
/// mouse standing in for it) writes where it is, stored in page points (so undistorted when
/// the page is seen as ever).
#[test]
fn presenting_stretched_the_pen_writes_where_it_is() {
    use n0te_core::present::Fit;
    use n0te_desktop::slides::{self, Msg as S};
    slides::SOFTWARE_STRETCH.store(true, std::sync::atomic::Ordering::Relaxed);
    let mut h = opened("present-stretch");
    h.message(Message::Tablet(Msg::Tool(Tool::Pen)));
    h.message(Message::Tablet(Msg::Pen(n0te_core::pens::PenType::Ballpoint)));
    h.message(Message::Slides(S::Start(true)));
    h.message(Message::Slides(S::Fit(Fit::Stretch)));
    h.events(&[]);
    h.events(&[]);
    let k = open(&h).slides.as_ref().unwrap().stretch.get();
    assert!(k.0 > 1.05 || k.1 > 1.05, "stretched: {k:?}");
    let (nb, sheet, r, area) = presented(&h);
    // The slide fills the area: a window point is this point of the page.
    let page = |p: Point| ((p.x - area.x) / area.width * r.width(), (p.y - area.y) / area.height * r.height());
    let at = |fx: f32, fy: f32| Point::new(area.x + area.width * fx, area.y + area.height * fy);
    let old: Vec<String> = strokes(&h, &nb, &sheet).into_iter().map(|s| s.id).collect();
    // The mouse, the pen's stand-in: through the page view.
    let (a, b) = (at(0.3, 0.3), at(0.6, 0.35));
    drag(&mut h, a, b, 12);
    // The pen from the system, in window coordinates.
    let (c, d) = (at(0.3, 0.7), at(0.6, 0.75));
    let ev = |phase, p: Point, t: u32| Message::Pen(PenEvent { phase, samples: vec![Sample { x: p.x, y: p.y, pressure: 0.5, tilt: (0.0, 0.0), t_ms: t }], eraser: false, barrel: false, button2: false, real: true });
    h.message(ev(Phase::Down, c, 1000));
    for i in 1..=10u32 {
        let t = i as f32 / 10.0;
        h.message(ev(Phase::Move, Point::new(c.x + (d.x - c.x) * t, c.y + (d.y - c.y) * t), 1000 + i * 12));
    }
    h.message(ev(Phase::Up, d, 1130));
    let mut new: Vec<_> = strokes(&h, &nb, &sheet).into_iter().filter(|s| !old.contains(&s.id)).collect();
    assert_eq!(new.len(), 2, "both strokes on the slide");
    h.screenshot(shots().join("tablet-present-stretch.png"));
    new.sort_by(|x, y| x.points[0].y.total_cmp(&y.points[0].y));
    for (s, (from, to)) in new.iter().zip([(a, b), (c, d)]) {
        let (p0, p1) = (s.points.first().unwrap(), s.points.last().unwrap());
        let (e0, e1) = (page(from), page(to));
        assert!((p0.x - e0.0).abs() < 3.0 && (p0.y - e0.1).abs() < 3.0, "starts where the pen went down: {:?} vs {e0:?}", (p0.x, p0.y));
        assert!((p1.x - e1.0).abs() < 3.0 && (p1.y - e1.1).abs() < 3.0, "ends where it lifted: {:?} vs {e1:?}", (p1.x, p1.y));
    }
    // Where the pen writes on the screen: the stretched slide (less the toast's place).
    let areas = h.app.ink_areas();
    let (x0, y0) = (areas.iter().map(|a| a.x).fold(f32::MAX, f32::min), areas.iter().map(|a| a.y).fold(f32::MAX, f32::min));
    let (x1, y1) = (areas.iter().map(|a| a.x + a.width).fold(0.0, f32::max), areas.iter().map(|a| a.y + a.height).fold(0.0, f32::max));
    assert!((x0 - area.x).abs() < 1.0 && (y0 - area.y).abs() < 1.0 && (x1 - area.x - area.width).abs() < 1.0 && (y1 - area.y - area.height).abs() < 1.0, "{areas:?} vs {area:?}");
    slides::SOFTWARE_STRETCH.store(false, std::sync::atomic::Ordering::Relaxed);
}

/// Presenting: the pen writes at the slide's edges too; a finger tap there turns the slide (not
/// one in the middle); the controls lie outside the slide; picking the pen again opens its
/// colours and widths, and a colour picked there is the pen's.
#[test]
fn presenting_the_pen_writes_at_the_edges_a_finger_there_turns_and_the_pen_shows_its_colours() {
    use n0te_core::present::Fit;
    use n0te_desktop::slides::{self, Msg as S};
    let mut h = opened("present-edges");
    h.message(Message::Tablet(Msg::Tool(Tool::Pen)));
    h.message(Message::Slides(S::Start(true)));
    // The page fills the width: its edges are the screen's.
    h.message(Message::Slides(S::Fit(Fit::Width)));
    h.events(&[]);
    h.events(&[]);
    let (nb, sheet, _, area) = presented(&h);
    let y = area.y + area.height * 0.5;
    let x = area.x + area.width * 0.03;
    let before = strokes(&h, &nb, &sheet).len();
    drag(&mut h, Point::new(x, y), Point::new(x + 20.0, y + 30.0), 8);
    assert_eq!(strokes(&h, &nb, &sheet).len(), before + 1, "the pen wrote in the edge zone");
    assert_eq!(presented(&h).1, sheet, "and didn't turn");
    h.screenshot(shots().join("tablet-present-width.png"));
    // The controls: a row below the slide, not over it.
    let row = h.bounds_of(slides::controls_id(false)).expect("the row");
    assert!(row.y >= area.y + area.height - 0.5, "below the slide: {row:?} vs {area:?}");
    // A finger: the middle doesn't turn, the right edge does.
    h.tap(Point::new(area.x + area.width * 0.5, y));
    assert_eq!(presented(&h).1, sheet, "a tap in the middle");
    h.tap(Point::new(area.x + area.width * 0.97, y));
    let next = presented(&h).1;
    assert_ne!(next, sheet, "a tap at the right edge turns on");
    h.tap(Point::new(area.x + area.width * 0.02, y));
    assert_eq!(presented(&h).1, sheet, "at the left edge back");
    // The pen picked again: its colours and widths; a colour picked closes the card.
    h.events(&[]);
    let pen = h.bounds_of(slides::button_id("pen", false)).expect("the pen");
    h.click(pen.center());
    assert!(open(&h).slides.as_ref().unwrap().menu.is_some(), "the pen's card");
    h.events(&[]);
    let color = h.bounds_of(iced::widget::Id::from("n0te-present-color-2")).expect("a colour");
    h.click(color.center());
    assert_eq!(h.app.tablet.set().color, 2);
    assert!(open(&h).slides.as_ref().unwrap().menu.is_none(), "closed");
    h.events(&[]);
    h.click(pen.center());
    h.events(&[]);
    let width = h.bounds_of(iced::widget::Id::from("n0te-present-width-3")).expect("a width");
    h.click(width.center());
    assert_eq!(h.app.tablet.set().width, 3);
    assert_eq!(h.app.tablet.tool, Tool::Pen);
}

/// The bar in use of the settings.
fn bar_now(h: &Harness) -> &n0te_core::bars::BarDef {
    h.app.settings.bars.active()
}

/// Something of the bar editor by its name.
fn ed(name: &str) -> iced::widget::Id {
    n0te_desktop::bar_editor::id(name)
}

/// Mouse down on `from`, over to `to`, let go (what is dragged starts moving on the way).
fn pull(h: &mut Harness, from: Point, to: Point) {
    drag(h, from, to, 8);
    h.events(&[]);
}

#[test]
fn the_bar_shows_what_was_arranged() {
    use n0te_desktop::bar_editor::Msg as B;
    use n0te_desktop::editor;
    use n0te_desktop::tablet::toolbar::tool_id;
    let mut h = opened("bar-arranged");
    h.message(Message::WindowSize(h.size));
    let shown = |h: &mut Harness, id: iced::widget::Id| h.bounds_of(id).is_some();
    assert!(shown(&mut h, tool_id("marker")) && shown(&mut h, tool_id("color-5")) && shown(&mut h, tool_id("width-3")));
    // The marker and ⧉ taken out, undo first, three colours, two widths.
    h.message(Message::Bar(B::Open(true)));
    for id in ["marker", "split"] {
        h.message(Message::Bar(B::Pick(Some(id.into()))));
        h.message(Message::Bar(B::TakeOut));
    }
    h.message(Message::Bar(B::Colors(3)));
    h.message(Message::Bar(B::Widths(2)));
    let buttons = &mut h.app.settings.bars.bars[0].buttons;
    let undo = buttons.iter().position(|b| b.id == "undo").unwrap();
    let undo = buttons.remove(undo);
    buttons.insert(0, undo);
    h.message(Message::Bar(B::Open(false)));
    h.events(&[]);
    assert!(!shown(&mut h, tool_id("marker")), "a button taken out is gone");
    assert!(!shown(&mut h, n0te_desktop::split::button_id()));
    assert!(shown(&mut h, tool_id("color-2")) && !shown(&mut h, tool_id("color-3")), "three colours");
    assert!(shown(&mut h, tool_id("width-1")) && !shown(&mut h, tool_id("width-2")), "two widths");
    let (undo, back) = (h.bounds_of(editor::id("undo")).unwrap(), h.bounds_of(editor::id("back")).unwrap());
    assert!(undo.x < back.x, "the order kept: {undo:?} before {back:?}");
    // Back can't be taken out.
    h.message(Message::Bar(B::Open(true)));
    h.message(Message::Bar(B::Pick(Some("back".into()))));
    h.message(Message::Bar(B::TakeOut));
    assert!(bar_now(&h).holds("back"));
    // Reset can be undone too; the marker taken out while it is in use: the pen instead.
    h.message(Message::Bar(B::Reset));
    assert!(bar_now(&h).holds("marker"));
    h.message(Message::Bar(B::Undo));
    assert!(!bar_now(&h).holds("marker"));
    h.message(Message::Bar(B::Reset));
    h.message(Message::Tablet(Msg::Tool(Tool::Marker)));
    h.message(Message::Bar(B::Pick(Some("marker".into()))));
    h.message(Message::Bar(B::TakeOut));
    h.message(Message::Bar(B::Open(false)));
    assert_eq!(h.app.tablet.tool, Tool::Pen);
    // Back to the start.
    h.message(Message::Bar(B::Reset));
    assert_eq!(bar_now(&h).buttons, n0te_core::bars::Bars::default().active().buttons);
    h.events(&[]);
    assert!(shown(&mut h, tool_id("marker")) && shown(&mut h, tool_id("color-5")));
}

#[test]
fn always_one_bar_gives_one_row_where_two_were() {
    use n0te_core::bars::Rows;
    use n0te_desktop::bar_editor::Msg as B;
    use n0te_desktop::editor;
    use n0te_desktop::tablet::toolbar::tool_id;
    let mut h = opened("bar-one-row");
    h.message(Message::WindowSize(h.size));
    h.size = Size::new(1000.0, 800.0);
    h.events(&[]);
    h.events(&[]);
    let (pen, back) = (h.bounds_of(tool_id("pen")).unwrap(), h.bounds_of(editor::id("back")).unwrap());
    assert!(pen.y > back.y + back.height, "too narrow for one: two bars");
    let two_top = open(&h).camera.origin.y;
    // The eraser moved up into the first bar.
    h.message(Message::Bar(B::Pick(Some("eraser".into()))));
    h.message(Message::Bar(B::Lower(false)));
    h.events(&[]);
    let (eraser, back) = (h.bounds_of(tool_id("eraser")).unwrap(), h.bounds_of(editor::id("back")).unwrap());
    assert!((eraser.center_y() - back.center_y()).abs() < 4.0, "the eraser beside back: {eraser:?} {back:?}");
    // "Eine Reihe": one bar (it slides sideways), the pages higher up.
    h.message(Message::Bar(B::Rows(Rows::One)));
    h.events(&[]);
    h.events(&[]);
    let (pen, back) = (h.bounds_of(tool_id("pen")).unwrap(), h.bounds_of(editor::id("back")).unwrap());
    assert!((pen.center_y() - back.center_y()).abs() < 4.0, "one row: {pen:?} {back:?}");
    assert!(open(&h).camera.origin.y < two_top - 30.0, "one bar is lower than two");
    // Its far end (share) is past the window's edge and reached by sliding it.
    let share = h.bounds_of(editor::id("share")).unwrap();
    assert!(share.x + share.width > 1000.0, "cut off at first: {share:?}");
    let end = Point::new(1000.0 - 16.0 - 19.0, share.center_y());
    let back = h.bounds_of(editor::id("back")).unwrap();
    h.scroll(back.center(), -2000.0, 0.0);
    h.events(&[]);
    h.click(end);
    assert_eq!(h.app.chrome.menu.map(|(m, _)| m), Some(editor::Menu::Share), "share slid into reach");
    // For left-handed people it is mirrored and begins at the right, with "Zurück" in sight.
    let mut h = opened("bar-one-row-left");
    h.app.settings.left_handed = true;
    h.message(Message::Bar(B::Pick(Some("back".into()))));
    h.message(Message::Bar(B::Rows(Rows::One)));
    h.size = Size::new(1000.0, 800.0);
    h.events(&[]);
    h.events(&[]);
    let back = h.bounds_of(editor::id("back")).unwrap();
    assert!(back.x > 900.0, "at the right end: {back:?}");
}

/// The iPad's keyboard is up while the drawer is searched, and its corners take a little: the
/// drawer goes up with its tiles, and what is dragged lands where the finger is.
#[test]
fn the_bar_editor_keeps_clear_of_the_keyboard() {
    use n0te_desktop::bar_editor::Msg as B;
    let mut h = opened("bar-keyboard");
    h.message(Message::WindowSize(h.size));
    let size = h.size;
    h.message(Message::Bar(B::Open(true)));
    h.app.edges = iced::Padding { top: 24.0, right: 0.0, bottom: 410.0, left: 0.0 };
    h.message(Message::Bar(B::Query("timer".into())));
    h.events(&[]);
    h.screenshot(shots().join("bar-editor-keyboard.png"));
    let low = size.height - 410.0;
    let (drawer, tile) = (h.bounds_of(ed("drawer")).unwrap(), h.bounds_of(ed("tile-timer")).unwrap());
    assert!(drawer.y + drawer.height <= low && tile.y + 60.0 < drawer.y + drawer.height, "{drawer:?} {tile:?}");
    assert!(!bar_now(&h).holds("timer"));
    // (No room for both: the bar gives way to the drawer, and is back as soon as a tile is dragged.)
    let covered = h.bounds_of(ed("button-redo")).is_none();
    let from = tile.center();
    h.press_at(from);
    h.move_to(Point::new(from.x + 6.0, from.y - 12.0));
    h.events(&[]);
    h.screenshot(shots().join("bar-editor-keyboard-drag.png"));
    let redo = h.bounds_of(ed("button-redo")).unwrap_or_else(|| panic!("the bar while a tile is dragged (covered: {covered})"));
    h.move_to(Point::new(redo.x + 2.0, redo.center_y()));
    h.release();
    let ids: Vec<&str> = bar_now(&h).buttons.iter().map(|b| b.kind.as_str()).collect();
    let at = ids.iter().position(|k| *k == "timer").expect("in the bar");
    assert_eq!(ids[at + 1], "redo", "where the finger let go: {ids:?}");
    // The cross empties the search again.
    h.events(&[]);
    click_on(&mut h, ed("clear"));
    assert!(h.app.bar_edit.query.is_empty());
    h.events(&[]);
    assert!(h.bounds_of(ed("clear")).is_none());
}

#[test]
fn the_bar_editor_opens_from_the_bar() {
    use n0te_desktop::bar_editor::Msg as B;
    use n0te_desktop::editor;
    let mut h = opened("bar-editor");
    h.message(Message::WindowSize(h.size));
    // A right click on ⚙ (a button without a menu of its own): the editor over the notebook.
    let gear = h.bounds_of(editor::id("settings")).unwrap();
    h.right_click(gear.center());
    assert!(h.app.bar_edit.open, "the editor opened");
    assert!(!h.app.show_settings, "not the settings");
    h.events(&[]);
    assert!(h.bounds_of(ed("done")).is_some() && h.bounds_of(ed("tile-timer")).is_some());
    assert!(h.app.ink_areas().is_empty(), "the pen doesn't write under it");
    // (Esc as the keyboard subscription delivers it.)
    let iced::Event::Keyboard(esc) = h.key_event(iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape), None)[0].clone() else { unreachable!() };
    h.message(Message::Key(esc));
    assert!(!h.app.bar_edit.open, "Esc closes it");
    // A right click on a button with a menu of its own still opens that menu.
    h.events(&[]);
    let ruler = h.bounds_of(editor::id("ruler")).unwrap();
    h.right_click(ruler.center());
    assert!(!h.app.bar_edit.open);
    assert_eq!(h.app.chrome.menu.map(|(m, _)| m), Some(editor::Menu::Instrument));
    h.message(Message::Chrome(editor::Msg::Close));
    // A finger held on a free spot of the bar (beside ⚙) opens it too.
    let title_end = h.bounds_of(editor::id("settings")).unwrap();
    let spot = Point::new(title_end.x - 4.0, title_end.center_y());
    h.finger_down(7, spot);
    std::thread::sleep(n0te_desktop::widgets::HOLD + std::time::Duration::from_millis(50));
    h.events(&[iced::Event::Window(iced::window::Event::RedrawRequested(std::time::Instant::now()))]);
    h.finger_up(7, spot);
    assert!(h.app.bar_edit.open, "held on the bar");
    // ⚙ taken out: the outline carries it.
    h.message(Message::Bar(B::Pick(Some("settings".into()))));
    h.message(Message::Bar(B::TakeOut));
    h.events(&[]);
    click_on(&mut h, ed("done"));
    assert!(!h.app.bar_edit.open, "Fertig closes it");
    h.events(&[]);
    assert!(h.bounds_of(editor::id("settings")).is_none());
    if !open(&h).sidebar {
        h.message(Message::ToggleSidebar);
    }
    h.events(&[]);
    h.events(&[]);
    assert!(h.bounds_of(iced::widget::Id::from("settings")).is_some(), "⚙ in the outline's head");
    h.message(Message::Bar(B::Reset));
    h.events(&[]);
    assert!(h.bounds_of(iced::widget::Id::from("settings")).is_none(), "back in the bar, not the outline");
}

/// The editor with the mouse: a tile into a gap, a button along the bar, out of it, into a Fach;
/// the bar by its grip to another edge and into the middle.
#[test]
fn the_bar_is_built_by_dragging() {
    use n0te_core::bars::Place;
    use n0te_desktop::bar_editor::Msg as B;
    let mut h = opened("bar-drag");
    h.message(Message::WindowSize(h.size));
    h.message(Message::Bar(B::Open(true)));
    h.events(&[]);
    h.screenshot(shots().join("bar-editor.png"));
    let order = |h: &Harness| bar_now(h).buttons.iter().map(|b| b.id.clone()).collect::<Vec<_>>();
    let was = order(&h);
    // "Seite merken" dragged between undo and redo: half way the gap and the hint show.
    let tile = h.bounds_of(ed("tile-mark")).expect("the tile").center();
    let redo = h.bounds_of(ed("button-redo")).expect("redo");
    let gap = Point::new(redo.x + 2.0, redo.center_y());
    h.press_at(tile);
    h.move_to(Point::new(tile.x, tile.y - 40.0));
    h.move_to(gap);
    h.events(&[]);
    assert!(h.app.bar_edit.drag.is_some(), "dragged");
    h.screenshot(shots().join("bar-editor-drag.png"));
    h.release();
    h.events(&[]);
    let now = order(&h);
    assert_eq!(now.len(), was.len() + 1);
    let k = now.iter().position(|i| i == "redo").unwrap();
    assert_eq!(bar_now(&h).buttons[k - 1].kind, "mark", "in the gap before redo: {now:?}");
    let mark = now[k - 1].clone();
    // Along the bar: behind the hand.
    let (from, hand) = (h.bounds_of(ed(&format!("button-{mark}"))).unwrap().center(), h.bounds_of(ed("button-hand")).unwrap());
    pull(&mut h, from, Point::new(hand.x + hand.width - 2.0, hand.center_y()));
    let now = order(&h);
    assert_eq!(now.iter().position(|i| *i == mark), now.iter().position(|i| i == "hand").map(|k| k + 1), "{now:?}");
    // Down and out of it.
    let from = h.bounds_of(ed(&format!("button-{mark}"))).unwrap().center();
    pull(&mut h, from, Point::new(from.x, from.y + 260.0));
    assert_eq!(order(&h), was);
    // "Zurück" comes back to its place.
    let from = h.bounds_of(ed("button-back")).unwrap().center();
    pull(&mut h, from, Point::new(from.x, from.y + 260.0));
    assert_eq!(order(&h), was);
    // Every step can be undone.
    h.events(&[]);
    click_on(&mut h, ed("undo"));
    assert!(bar_now(&h).holds("mark"));
    click_on(&mut h, ed("undo"));
    click_on(&mut h, ed("undo"));
    assert_eq!(order(&h), was);
    // By its grip to the right, then into the middle: it floats, smaller.
    for (to, place, shot) in [(Point::new(1370.0, 450.0), Place::Right, "bar-editor-right.png"), (Point::new(700.0, 420.0), Place::Float, "bar-editor-float.png"), (Point::new(700.0, 880.0), Place::Bottom, "bar-editor-bottom.png")] {
        h.events(&[]);
        let grip = h.bounds_of(ed("grip")).expect("a grip").center();
        h.press_at(grip);
        h.move_to(Point::new(grip.x + 20.0, grip.y + 20.0));
        h.move_to(to);
        h.events(&[]);
        // It follows the finger, whole in the window.
        let small = h.bounds_of(ed("moving")).expect("the bar under way");
        assert!(small.width > 200.0 && small.height > 40.0 && small.x >= 0.0 && small.x + small.width <= h.size.width, "{small:?}");
        if place == Place::Right {
            h.screenshot(shots().join("bar-editor-docks.png"));
        }
        h.release();
        h.events(&[]);
        assert_eq!(bar_now(&h).place, place);
        h.screenshot(shots().join(shot));
    }
}

/// A button's settings: a pen of its own, what its touches do, size and name; a Fach filled by
/// dragging, an Ablauf's steps.
#[test]
fn buttons_are_set_where_they_stand() {
    use n0te_core::bars::Event;
    use n0te_desktop::bar_editor::Msg as B;
    let mut h = opened("bar-popover");
    h.message(Message::WindowSize(h.size));
    h.message(Message::Bar(B::Open(true)));
    h.events(&[]);
    click_on(&mut h, ed("tile-own"));
    h.events(&[]);
    let id = h.app.bar_edit.picked.clone().expect("its settings open");
    assert!(bar_now(&h).button(&id).unwrap().pen.is_some());
    assert!(h.bounds_of(ed("popover")).is_some());
    h.screenshot(shots().join("bar-editor-pen.png"));
    h.message(Message::Bar(B::Name("Rot".into())));
    click_on(&mut h, ed("size-2"));
    h.events(&[]);
    click_on(&mut h, ed("label"));
    h.events(&[]);
    click_on(&mut h, ed("event-hold"));
    h.events(&[]);
    h.screenshot(shots().join("bar-editor-hold.png"));
    click_on(&mut h, ed("action-undo"));
    let b = bar_now(&h).button(&id).unwrap();
    assert_eq!((b.name.as_str(), b.size, b.label, b.action(Event::Hold)), ("Rot", n0te_core::bars::Size::L, true, "undo"));
    h.events(&[]);
    click_on(&mut h, ed("duplicate"));
    assert_eq!(bar_now(&h).buttons.iter().filter(|b| b.name == "Rot").count(), 2);
    h.events(&[]);
    click_on(&mut h, ed("out"));
    assert_eq!(bar_now(&h).buttons.iter().filter(|b| b.name == "Rot").count(), 1);
    // "Messen": the Fach comes with the instruments; one more is dragged in.
    h.events(&[]);
    click_on(&mut h, ed("tile-fach"));
    h.events(&[]);
    let fach = h.app.bar_edit.picked.clone().expect("the Fach's settings");
    let had = bar_now(&h).button(&fach).unwrap().inner.len();
    h.screenshot(shots().join("bar-editor-fach.png"));
    let (tile, pop) = (h.bounds_of(ed("tile-mark")).unwrap().center(), h.bounds_of(ed("popover")).unwrap());
    // (A tile under the popover isn't there to grab: "Seite merken" may be, then it is tapped in.)
    if pop.contains(tile) {
        h.message(Message::Bar(B::Query("merken".into())));
        h.events(&[]);
    }
    let tile = h.bounds_of(ed("tile-mark")).unwrap().center();
    pull(&mut h, tile, pop.center());
    assert_eq!(bar_now(&h).button(&fach).unwrap().inner.len(), had + 1, "dragged into the Fach");
    h.message(Message::Bar(B::Query(String::new())));
    // "Neue Vorlesung": four steps as drawn, one more.
    h.message(Message::Bar(B::Pick(None)));
    h.events(&[]);
    click_on(&mut h, ed("tile-flow"));
    h.events(&[]);
    let flow = h.app.bar_edit.picked.clone().expect("the Ablauf's settings");
    assert_eq!(bar_now(&h).button(&flow).unwrap().steps.len(), 4);
    h.screenshot(shots().join("bar-editor-flow.png"));
    click_on(&mut h, ed("add-step"));
    h.events(&[]);
    h.screenshot(shots().join("bar-editor-newstep.png"));
    click_on(&mut h, ed("new-step-tool"));
    h.events(&[]);
    assert_eq!(bar_now(&h).button(&flow).unwrap().steps.len(), 5);
    h.screenshot(shots().join("bar-editor-step.png"));
}

/// The bar in use: docked at each edge the pages make room, floating it is smaller; folded it is
/// one button; an own pen, a Fach, an Ablauf and the timer work from it.
#[test]
fn the_bar_works_wherever_it_sits() {
    use n0te_core::bars::{self, Pen, Place};
    use n0te_desktop::tablet::toolbar::tool_id;
    let mut h = opened("bar-places");
    h.message(Message::WindowSize(h.size));
    let on = n0te_core::settings_index::on::TABLET;
    let pen = Pen { kind: "BALLPOINT".into(), color: 0xD93636, width: 2.0, dash: 0 };
    let d = &mut h.app.settings.bars.bars[0];
    let own = d.insert(&["back"], 1, Some(true), bars::fresh("pen", Some(pen.clone()), on, false));
    let fach = d.insert(&["back"], 1, Some(false), bars::fresh("fach", None, on, false));
    let flow = d.insert(&["back"], 1, Some(false), bars::fresh("flow", None, on, false));
    for place in [Place::Bottom, Place::Left, Place::Right, Place::Float, Place::Top] {
        h.app.settings.bars.bars[0].place = place;
        h.events(&[]);
        h.events(&[]);
        let r = h.app.bar.rect.get();
        let (w, hh) = (h.size.width, h.size.height);
        let ok = match place {
            Place::Top => r.y < 40.0 && r.width > r.height,
            Place::Bottom => r.y + r.height > hh - 40.0,
            Place::Left => r.x < 40.0 && r.height > r.width,
            Place::Right => r.x + r.width > w - 40.0 && r.height > r.width,
            Place::Float => r.width < w,
        };
        assert!(ok, "{place:?}: {r:?}");
        h.screenshot(shots().join(format!("bar-{}.png", place.key())));
        // Its buttons work there. (The pen tapped while it is in use would open its menu.)
        click_on(&mut h, tool_id("eraser"));
        assert_eq!(h.app.tablet.tool, Tool::Eraser, "{place:?}");
        click_on(&mut h, tool_id("pen"));
        let plain = (h.app.tablet.pen, h.app.tablet.inks[0].ink(), h.app.tablet.inks[0].width_now());
        assert_ne!(plain.1 & 0xFF_FFFF, pen.color);
        click_on(&mut h, tool_id(&own));
        click_on(&mut h, tool_id("pen"));
        assert_eq!((h.app.tablet.pen, h.app.tablet.inks[0].ink(), h.app.tablet.inks[0].width_now()), plain, "the plain pen as it was");
        click_on(&mut h, tool_id(&own));
        assert_eq!((h.app.tablet.tool, h.app.tablet.inks[0].ink() & 0xFF_FFFF, h.app.tablet.inks[0].width_now()), (Tool::Pen, pen.color, pen.width), "{place:?}");
        h.events(&[]);
    }
    // The Fach opens; the set square in it is put on the page.
    click_on(&mut h, n0te_desktop::editor::id(&fach));
    h.events(&[]);
    h.events(&[]);
    h.screenshot(shots().join("bar-fach.png"));
    let inner = bar_now(&h).button(&fach).unwrap().inner.iter().find(|i| i.kind == "set_square").unwrap().id.clone();
    let at = h.bounds_of(n0te_desktop::editor::id(&inner)).expect("in the open Fach").center();
    h.click(at);
    assert!(h.app.tablet.ruler.is_some() && h.app.tablet.instrument == 1, "the set square lies on the page");
    h.events(&[]);
    // The Ablauf: a new page with the date, the blue fountain pen, a timer.
    let sheets = open(&h).pages.pages.len();
    click_on(&mut h, n0te_desktop::editor::id(&flow));
    h.events(&[]);
    h.events(&[]);
    assert!(open(&h).pages.pages.len() > sheets, "a new page");
    assert_eq!(h.app.bar.timer.map(|t| t.minutes), Some(90));
    assert_eq!(h.app.tablet.pen.key(), "FOUNTAIN");
    h.screenshot(shots().join("bar-flow.png"));
    // Folded: one round button; tapped it opens.
    h.app.settings.bars.bars[0].folded = true;
    h.events(&[]);
    h.events(&[]);
    assert!(h.bounds_of(tool_id("eraser")).is_none());
    assert!(h.app.bar.rect.get().width < 60.0);
    h.screenshot(shots().join("bar-folded.png"));
    let r = h.app.bar.rect.get();
    h.click(r.center());
    h.events(&[]);
    assert!(h.bounds_of(tool_id("eraser")).is_some(), "open again");
}

/// Two fingers tapped take a step back, three bring it again; a pen tapped twice goes back to the
/// tool before and leaves no dots.
#[test]
fn taps_are_gestures() {
    let mut h = opened("bar-gestures");
    h.message(Message::WindowSize(h.size));
    let (nb, sheet, a) = first_page(&h, 0.3, 0.6);
    let before = strokes(&h, &nb, &sheet).len();
    drag(&mut h, a, Point::new(a.x + 160.0, a.y + 30.0), 12);
    assert_eq!(strokes(&h, &nb, &sheet).len(), before + 1);
    let b = Point::new(a.x + 60.0, a.y + 10.0);
    h.finger_down(1, a);
    h.finger_down(2, b);
    h.finger_up(1, a);
    h.finger_up(2, b);
    assert_eq!(strokes(&h, &nb, &sheet).len(), before, "two fingers: undone");
    let c = Point::new(a.x + 120.0, a.y + 20.0);
    for (k, p) in [(3, a), (4, b), (5, c)] {
        h.finger_down(k, p);
    }
    for (k, p) in [(3, a), (4, b), (5, c)] {
        h.finger_up(k, p);
    }
    assert_eq!(strokes(&h, &nb, &sheet).len(), before + 1, "three: again");
    // The other hand: the order runs from the right.
    use n0te_desktop::editor;
    let (back, undo) = (h.bounds_of(editor::id("back")).unwrap(), h.bounds_of(editor::id("undo")).unwrap());
    assert!(back.x < undo.x);
    h.message(Message::Bar(n0te_desktop::bar_editor::Msg::Set("left_handed", "1".into())));
    h.events(&[]);
    let (back, undo) = (h.bounds_of(editor::id("back")).unwrap(), h.bounds_of(editor::id("undo")).unwrap());
    assert!(back.x > undo.x, "mirrored");
}

/// "Wann welche Leiste": the editor's panel and the settings; a rule for typing keeps the pens.
#[test]
fn rules_say_when_which_bar() {
    use n0te_desktop::bar_editor::Msg as B;
    let mut h = opened("bar-rules");
    h.message(Message::WindowSize(h.size));
    h.message(Message::Bar(B::Open(true)));
    h.message(Message::Bar(B::Add("draw")));
    let draw = bar_now(&h).id.clone();
    h.message(Message::Bar(B::Bar(h.app.settings.bars.bars[0].id.clone())));
    h.message(Message::Bar(B::Rules(true)));
    h.events(&[]);
    h.screenshot(shots().join("bar-rules.png"));
    click_on(&mut h, ed("rule-add"));
    h.events(&[]);
    h.screenshot(shots().join("bar-rules-add.png"));
    let when = h.bounds_of(ed("when-split")).expect("the situation");
    h.click(when.center());
    let rule = h.app.settings.bars.rules.last().expect("a rule").clone();
    assert_eq!(rule.when, "split");
    h.message(Message::Bar(B::RuleSet(h.app.settings.bars.rules.len() - 1, n0te_core::bars::Rule { bar: draw.clone(), small: true, ..rule })));
    h.message(Message::Bar(B::Open(false)));
    h.events(&[]);
    assert_eq!(n0te_desktop::bar::shown(&h.app).id, h.app.settings.bars.bars[0].id);
}

#[test]
fn the_settings_list_the_bars() {
    use n0te_desktop::bar_editor::Msg as B;
    let mut h = opened("bar-settings");
    h.message(Message::WindowSize(h.size));
    h.message(Message::Bar(B::Open(true)));
    h.message(Message::Bar(B::Add("draw")));
    h.message(Message::Bar(B::Open(false)));
    h.message(Message::ShowSettings(true));
    h.message(Message::SettingsUi(n0te_desktop::settings_ui::Msg::Section(n0te_desktop::settings_ui::Section::Bar)));
    h.frame();
    h.events(&[]);
    h.screenshot(shots().join("bar-settings.png"));
    let first = h.app.settings.bars.bars[0].id.clone();
    click_on(&mut h, ed(&format!("list-{first}")));
    assert!(h.app.bar_edit.open, "a bar of the list opens in the editor");
    assert_eq!(bar_now(&h).id, first);
    h.events(&[]);
    h.screenshot(shots().join("bar-settings-editor.png"));
    h.message(Message::Bar(B::Open(false)));
    assert!(h.app.show_settings, "back in the settings");
}

#[test]
fn a_web_page_beside_the_notebook_leaves_the_pen_bar_where_it_was() {
    use n0te_desktop::editor;
    use n0te_desktop::pages::LinkHit;
    use n0te_desktop::tablet::toolbar::tool_id;
    let mut h = opened("bar-web");
    h.message(Message::WindowSize(h.size));
    h.events(&[]);
    let (pen, back) = (h.bounds_of(tool_id("pen")).unwrap(), h.bounds_of(editor::id("back")).unwrap());
    assert!((pen.center_y() - back.center_y()).abs() < 4.0, "one bar across the window: {pen:?} {back:?}");
    // A web page opens right of the notebook (no engine needed for the bar).
    n0te_desktop::web::pretend_missing(Some("kein Browser im Test"));
    h.message(Message::OpenLink(LinkHit::Uri("https://example.org/x".into())));
    n0te_desktop::web::pretend_missing(None);
    h.events(&[]);
    h.events(&[]);
    let Screen::Notebook(s) = &h.app.screen else { panic!("notebook") };
    assert!(s.web.as_ref().is_some_and(|w| w.slot == 1), "the page on the right");
    let (pen2, back2) = (h.bounds_of(tool_id("pen")).unwrap(), h.bounds_of(editor::id("back")).unwrap());
    assert!((pen2.center_y() - back2.center_y()).abs() < 4.0, "still one bar (not two for half the window): {pen2:?} {back2:?}");
    assert!((pen2.x - pen.x).abs() < 1.0 && (pen2.y - pen.y).abs() < 1.0, "the pens stay put: {pen:?} → {pen2:?}");
}

/// "Zu breite Reihen seitlich schieben": in a narrow window a row of the bar that doesn't fit
/// slides sideways instead of flowing onto another row (the pages start higher).
#[test]
fn rows_too_wide_slide_sideways_when_chosen() {
    use n0te_desktop::bar_editor::Msg as B;
    use n0te_desktop::tablet::toolbar::tool_id;
    let mut h = opened("bar-slide");
    h.message(Message::WindowSize(h.size));
    h.size = Size::new(520.0, 800.0);
    h.events(&[]);
    h.events(&[]);
    let (pen, w) = (h.bounds_of(tool_id("pen")).unwrap(), h.bounds_of(tool_id("width-3")).unwrap());
    assert!(w.center_y() > pen.center_y() + 20.0, "as it comes the pens flow onto another row: {pen:?} {w:?}");
    let flowing_top = open(&h).camera.origin.y;
    h.message(Message::Bar(B::Fit(n0te_core::bars::Fit::Scroll)));
    assert_eq!(h.app.settings.bars.active().fit, n0te_core::bars::Fit::Scroll);
    h.events(&[]);
    h.events(&[]);
    let (pen, w) = (h.bounds_of(tool_id("pen")).unwrap(), h.bounds_of(tool_id("width-3")).unwrap());
    assert!((w.center_y() - pen.center_y()).abs() < 4.0, "one row that slides: {pen:?} {w:?}");
    assert!(open(&h).camera.origin.y < flowing_top - 20.0, "the pages higher up");
}

/// pkg G on n0te Tablet: as the laptop's writing surface it keeps its own zoom and turns the
/// page with the big screen; the pen on the chip taps it instead of writing.
#[test]
fn the_laptops_writing_surface_turns_the_page_with_it() {
    use n0te_core::together::Role;
    use n0te_desktop::live::{Device, LiveEvent};
    let mut h = opened("schreibflaeche");
    h.app.devices = vec![Device { id: "lap".into(), name: "Laptop".into(), online: true }];
    let (nb, first, _) = first_page(&h, 0.5, 0.5);
    let other = open(&h).pages.pages.iter().filter(|p| p.placed.side == 0 && !p.placed.is_board()).map(|p| p.placed.sheet_id.clone()).find(|s| *s != first).expect("a second page");
    h.message(Message::Live(LiveEvent::Together { device: "lap".into(), notebook: nb.clone(), mode: Role::Screen.mode(), on: true }));
    h.frame();
    assert_eq!(h.app.together.pair.as_ref().map(|p| p.role), Some(Role::Pen));
    assert!(!open(&h).sidebar, "the page has the room");
    let label = h.find("Trennen").or_else(|| h.find(n0te_desktop::theme::cased("Trennen").as_str())).expect("the pair's chip");
    let chips = n0te_desktop::together::rects(&h.app, Size::new(1400.0, 900.0));
    assert!(chips.iter().any(|r| r.contains(label.center())), "the pen's taps count there: {chips:?}");
    h.screenshot(shots().join("schreibflaeche.png"));
    let zoom = open(&h).camera.zoom;
    // Its page, scrolled: this one stays. Another page: along, at this one's own zoom.
    let there = |sheet: &str, y: f32| LiveEvent::Presence { device: "lap".into(), notebook: nb.clone(), sheet: Some(sheet.into()), viewport: [0.0, y, 595.0, y + 370.0], zoom: 2.0, laser: None };
    h.message(Message::Live(there(&first, 300.0)));
    assert!(h.app.follow_anim.is_none(), "the big screen scrolled on the same page");
    h.message(Message::Live(there(&other, 0.0)));
    for _ in 0..200 {
        if h.app.follow_anim.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(8));
        h.message(Message::Glide(std::time::Instant::now()));
    }
    h.frame();
    let o = open(&h);
    let v = o.camera.view_rect();
    let on = o.pages.sheet_at((v.x0 + v.x1) / 2.0, (v.y0 + v.y1) / 2.0).map(|p| p.sheet_id.clone());
    assert_eq!(on.as_deref(), Some(other.as_str()));
    assert!((o.camera.zoom - zoom).abs() < 0.02, "its own zoom: {zoom} → {}", o.camera.zoom);
}
