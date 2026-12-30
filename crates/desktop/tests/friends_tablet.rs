//! Freunde on n0te Tablet (its own process: the mode is set once): the real pen on the sheet of
//! a message, a cut-out for a friend that doesn't touch the clipboard, a note where the page is
//! held.

mod friends_world;
mod harness;

use friends_world::*;
use harness::Harness;
use iced::{Point, Rectangle, Size};
use n0te_core::friends::Part;
use n0te_desktop::Mode;
use n0te_desktop::app::{Message, Screen};
use n0te_desktop::friends::{Msg as F, View, chat, give};
use n0te_desktop::tablet::pen::{PenEvent, Phase, Sample};

fn opened(tag: &str) -> (Harness, String) {
    assert!(n0te_desktop::set_mode(Mode::Tablet));
    let (mut h, id) = start(tag, Size::new(1400.0, 900.0));
    people(&id);
    reload(&mut h);
    h.message(Message::Open(id.clone()));
    settle(&mut h);
    (h, id)
}

/// A window point on the first page, and that page's sheet.
fn on_page(h: &Harness, fx: f32, fy: f32) -> (String, Point) {
    let Screen::Notebook(o) = &h.app.screen else { panic!("no notebook") };
    let p = &o.pages.pages[0].placed;
    let cam = o.camera;
    (p.sheet_id.clone(), cam.to_screen(Rectangle::new(cam.origin, cam.viewport), p.rect.x0 + p.rect.width() * fx, p.rect.y0 + p.rect.height() * fy))
}

fn pen(h: &mut Harness, phase: Phase, at: Point, t: u32) {
    h.message(Message::Pen(PenEvent { phase, samples: vec![Sample { x: at.x, y: at.y, pressure: 0.6, tilt: (0.0, 0.0), t_ms: t }], eraser: false, barrel: false, button2: false, real: true }));
}

#[test]
fn the_pen_writes_a_message_and_not_on_the_page() {
    let _t = turn();
    let (mut h, id) = opened("pen");
    h.message(fm(F::Beside(true)));
    h.message(fm(F::Show(View::Chat("c-lea".into()))));
    settle(&mut h);
    tap(&mut h, "by-hand");
    let b = h.bounds_of(n0te_desktop::friends::id("ink")).unwrap();
    assert!(h.app.ink_areas().iter().any(|a| a.contains(b.center())), "the pen writes there");
    let (sheet, _) = on_page(&h, 0.5, 0.5);
    let before = h.app.lib.load_sheet(&id, &sheet).unwrap().strokes().len();
    let c = b.center();
    pen(&mut h, Phase::Down, c, 0);
    for i in 1..20 {
        pen(&mut h, Phase::Move, Point::new(c.x + 4.0 * i as f32, c.y + (i as f32).sin() * 20.0), 8 * i);
    }
    pen(&mut h, Phase::Up, Point::new(c.x + 80.0, c.y), 170);
    shot(&mut h, "tablet-ink");
    tap(&mut h, "send");
    let sent = with(|w| w.threads["c-lea"].last().unwrap().parts.clone());
    assert!(matches!(sent.as_slice(), [Part::Ink { strokes, .. }] if strokes.len() == 1), "{sent:?}");
    assert!(n0te_desktop::saver::flush());
    assert_eq!(h.app.lib.load_sheet(&id, &sheet).unwrap().strokes().len(), before);
}

#[test]
fn a_cut_out_goes_to_the_conversation_and_the_next_one_to_the_clipboard() {
    let _t = turn();
    let (mut h, _) = opened("cut");
    h.message(fm(F::Beside(true)));
    h.message(fm(F::Show(View::Chat("c-lea".into()))));
    settle(&mut h);
    let frame = |h: &mut Harness| {
        let (_, a) = on_page(h, 0.2, 0.2);
        h.press_at(a);
        for i in 1..6 {
            h.move_to(Point::new(a.x + 30.0 * i as f32, a.y + 16.0 * i as f32));
        }
        h.release();
        settle(h);
    };
    tap(&mut h, "cutting");
    frame(&mut h);
    assert!(h.app.tablet.clip_is_empty(), "not on the clipboard");
    let parts = &h.app.friends.drafts["c-lea"].parts;
    assert!(matches!(parts.as_slice(), [Part::Place { at, picture, .. }] if at.len() == 2 && !picture.is_empty()), "{}", parts.len());
    shot(&mut h, "tablet-cut");
    // Asked for, then another tool: the next cut-out is an ordinary one.
    h.message(fm(F::Chat(chat::Msg::Cutting("c-lea".into()))));
    h.message(Message::Tablet(n0te_desktop::tablet::Msg::Tool(n0te_desktop::tablet::Tool::Pen)));
    h.message(Message::Tablet(n0te_desktop::tablet::Msg::Tool(n0te_desktop::tablet::Tool::Snip)));
    frame(&mut h);
    assert!(!h.app.tablet.clip_is_empty());
    assert_eq!(h.app.friends.drafts["c-lea"].parts.len(), 1);
}

#[test]
fn a_note_is_stuck_where_the_page_was_held() {
    let _t = turn();
    let (mut h, _) = opened("hold");
    let (sheet, at) = on_page(&h, 0.3, 0.3);
    h.message(Message::Chrome(n0te_desktop::editor::Msg::Hold(at)));
    h.message(Message::Hold(n0te_desktop::hold::Msg::More(true)));
    settle(&mut h);
    click(&mut h, "Zettel kleben");
    let g = h.app.friends.give.clone().expect("the note");
    assert!(g.note);
    let Part::Place { sheet: s, at, .. } = &g.part else { panic!() };
    assert_eq!((s, at.len()), (&sheet, 2));
    h.message(fm(F::Give(give::Msg::To("c-lea".into()))));
    write(&mut h, "give-text", "Hier fehlt etwas");
    click(&mut h, "Kleben");
    assert_eq!(heard("stick")[1], "c-lea");
    let t = n0te_desktop::friends::tick(&mut h.app);
    h.task(t);
    settle(&mut h);
    assert_shows(&mut h, &["Für Lea"]);
    // The pen taps a note instead of writing over it.
    let n = with(|w| w.threads["c-lea"].last().unwrap().id.clone());
    let b = h.bounds_of(n0te_desktop::friends::id(&format!("note-{n}"))).unwrap();
    assert!(!h.app.ink_areas().iter().any(|a| a.contains(b.center())));
    shot(&mut h, "tablet-note");
}

#[test]
fn the_pen_taps_a_message_over_the_page_and_writes_beside_it() {
    let _t = turn();
    let (mut h, _) = opened("quick");
    let open = |h: &Harness, p: Point| h.app.ink_areas().iter().any(|a| a.contains(p));
    let before = Point::new(1150.0, 790.0);
    assert!(open(&h, before), "the page is there");
    with(|w| w.say("c-lea", "lea", now(), say("Hallo")));
    news(&mut h, n0te_core::friends::News::Message { chat: "c-lea".into(), id: "z".into(), person: "lea".into(), name: "Lea".into(), title: String::new(), text: "Hallo".into(), quiet: false, ask: false, notebook: String::new(), sheet: String::new() });
    let b = h.bounds_of(n0te_desktop::friends::id("quick")).expect("the message");
    assert!(!open(&h, b.center()), "the pen taps it");
    assert!(open(&h, Point::new(b.x - 20.0, b.center_y())), "and writes right beside it");
    let chip = h.bounds_of(n0te_desktop::friends::id("chip")).unwrap();
    assert!(!open(&h, chip.center()));
    shot(&mut h, "tablet-quick");
    tap(&mut h, "quick-close");
    assert!(open(&h, b.center()), "gone: the page again");
}
