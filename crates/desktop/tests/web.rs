//! The web pane (web/): a real page from a server on 127.0.0.1 (never the internet) in the
//! platform's engine — on Linux the system's WebKitGTK — its pictures and input injected the way
//! the pane and guests send it; and the pane beside a notebook in the app (harness).

mod harness;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::Duration;

use n0te_desktop::web::{self, Button, Key, Mods, Options, Phase, WebInput, WebView};

/// Serves the test pages on 127.0.0.1 (a port of its own) for as long as the test runs.
fn serve() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a local port");
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { continue };
            std::thread::spawn(move || {
                let mut buf = [0u8; 4096];
                let n = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
                let (kind, body) = match path.as_str() {
                    "/" => ("text/html; charset=utf-8", PAGE.to_string()),
                    "/two" => ("text/html; charset=utf-8", "<html><head><title>Zwei</title></head><body style='background:#c33'>zwei</body></html>".to_string()),
                    "/file.zip" => ("application/zip", "PK".to_string()),
                    _ => ("text/plain", "?".to_string()),
                };
                let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            });
        }
    });
    format!("http://{addr}/")
}

/// Blue page, a field at (40..340, 100..140), links below it; the title tells what the page
/// saw: the field's text and how far it is scrolled.
const PAGE: &str = r#"<!doctype html><html><head><meta charset="utf-8"><title>v=;y=0</title>
<style>body{margin:0;background:#3366cc;height:3000px;font:16px sans-serif}
input{position:absolute;left:40px;top:100px;width:300px;height:40px;font-size:20px}
a{position:absolute;left:40px;display:block;width:200px;height:30px;background:#fff}</style></head>
<body><input id="i"><a id="two" href="/two" style="top:200px">zwei</a>
<a href="mailto:x@example.org" style="top:250px">mail</a>
<a href="file:///etc/passwd" style="top:300px">datei</a>
<a href="/two" target="_blank" style="top:350px">neu</a>
<a href="/file.zip" style="top:400px">zip</a>
<script>
const i = document.getElementById('i');
const show = () => document.title = 'v=' + i.value + ';y=' + Math.round(scrollY);
i.addEventListener('input', show); addEventListener('scroll', show);
</script></body></html>"#;

/// One page engine at a time: several starting at once take longer than the tests wait on a
/// small Windows runner (WebView2), and fail now and then.
static ENGINE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Whether this machine can show pages here (a display, and WebKitGTK on Linux): tests that
/// need it say so and stop where there is none (a CI runner without a display). While the guard
/// is held, no other test of this file runs an engine.
fn engine_here() -> Option<std::sync::MutexGuard<'static, ()>> {
    if cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_none() {
        eprintln!("no display: the web engine isn't tried");
        return None;
    }
    Some(ENGINE.lock().unwrap_or_else(|p| p.into_inner()))
}

const WAIT: Duration = Duration::from_secs(60);

fn click(v: &WebView, x: f32, y: f32) {
    v.input(WebInput::Pointer { phase: Phase::Down, x, y, button: Button::Left, mods: Mods::NONE });
    v.input(WebInput::Pointer { phase: Phase::Up, x, y, button: Button::Left, mods: Mods::NONE });
}

#[test]
fn a_local_page_shows_and_takes_clicks_typing_scrolling_and_links() {
    let Some(_engine) = engine_here() else {
        return;
    };
    let url = serve();
    let wakes = web::wakes();
    let v = WebView::open(&url, &Options { data_dir: None, width: 640, height: 480, scale: 1.0, private: false, media: false }).expect("the engine opens a page");
    assert!(v.wait_until(WAIT, |s| s.title == "v=;y=0" && s.frame.as_ref().is_some_and(|f| !f.is_blank())), "a picture of the page: {:?}", v.state());
    assert!(web::wakes() > wakes, "the engine told the app");
    // The picture shows the page: blue where nothing else is.
    let f = v.frame().unwrap();
    let (pw, ph) = f.info.page_size();
    assert!((pw - 640.0).abs() < 1.0 && (ph - 480.0).abs() < 1.0, "{:?}", f.info);
    let s = f.info.scale;
    let px = f.pixel((500.0 * s) as u32, (50.0 * s) as u32).unwrap();
    assert!(px[2] > 150 && px[0] < 100, "blue: {px:?}");

    // A click into the field, then typing (umlauts too) and Backspace.
    click(&v, 150.0, 120.0);
    v.input(WebInput::Text("Grüße 1".into()));
    assert!(v.wait_until(WAIT, |s| s.title == "v=Grüße 1;y=0"), "typed into the field: {:?}", v.state().title);
    assert!(v.wait_until(WAIT, |s| s.editable), "the field takes text (the on-screen keyboard may show)");
    v.input(WebInput::Key { key: Key::Backspace, down: true, mods: Mods::NONE });
    v.input(WebInput::Key { key: Key::Backspace, down: false, mods: Mods::NONE });
    assert!(v.wait_until(WAIT, |s| s.title == "v=Grüße ;y=0"), "{:?}", v.state().title);

    // The wheel scrolls (page px), a new picture comes with it.
    let seq = v.frame_seq();
    v.input(WebInput::Wheel { x: 300.0, y: 300.0, dx: 0.0, dy: 400.0, mods: Mods::NONE });
    assert!(v.wait_until(WAIT, |s| s.title.starts_with("v=Grüße ;y=") && !s.title.ends_with("y=0")), "scrolled: {:?}", v.state().title);
    assert!(v.wait_until(WAIT, |s| s.frame.as_ref().is_some_and(|f| f.info.seq > seq)), "a new picture after scrolling");
    v.input(WebInput::Wheel { x: 300.0, y: 300.0, dx: 0.0, dy: -4000.0, mods: Mods::NONE });
    assert!(v.wait_until(WAIT, |s| s.title.ends_with("y=0")), "back up: {:?}", v.state().title);

    // A mail link goes to the system, a file link nowhere, a web link here.
    click(&v, 100.0, 265.0);
    assert!(v.wait_until(WAIT, |s| s.outside.iter().any(|o| o.url == "mailto:x@example.org" && !o.download)), "{:?}", v.state().outside);
    let links = v.take_outside();
    assert_eq!(links.iter().map(|o| o.url.as_str()).collect::<Vec<_>>(), ["mailto:x@example.org"]);
    assert!(v.owner_gesture(&links[0]), "after the owner's own click");
    click(&v, 100.0, 315.0);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(v.url(), url, "a file link isn't followed");
    assert!(v.take_outside().is_empty());
    click(&v, 100.0, 215.0);
    assert!(v.wait_until(WAIT, |s| s.title == "Zwei" && s.can_back && !s.loading), "followed the link: {:?}", v.state());
    let red = v.wait_until(WAIT, |s| s.frame.as_ref().and_then(|f| f.pixel(10, 10)).is_some_and(|p| p[0] > 150 && p[2] < 100));
    assert!(red, "the new page's picture");
    v.back();
    assert!(v.wait_until(WAIT, |s| s.url == url && s.can_forward), "back: {:?}", v.state());
    // A link that wants a new window: a new tab for the pane (this page stays).
    // (And shows again: a click into a page not painted yet is dropped.)
    let blue = v.wait_until(WAIT, |s| s.title.starts_with("v=") && s.frame.as_ref().and_then(|f| f.pixel(10, 10)).is_some_and(|p| p[2] > 150 && p[0] < 100));
    assert!(blue, "{:?}", v.state());
    click(&v, 100.0, 365.0);
    assert!(v.wait_until(WAIT, |s| s.new_tabs.iter().any(|u| u.ends_with("/two"))), "a new tab asked for: {:?}", v.state().new_tabs);
    assert_eq!(v.take_new_tabs().len(), 1);
    assert!(v.title().starts_with("v="), "the page stays: {}", v.title());
    // Only web addresses are asked for.
    assert!(!v.navigate("file:///etc/passwd"));
    assert!(v.navigate(&format!("{url}two#x")));
    // A download is handed to the browser.
    assert!(v.navigate(&format!("{url}file.zip")));
    assert!(v.wait_until(WAIT, |s| s.outside.iter().any(|o| o.download && o.url.ends_with("/file.zip"))), "{:?}", v.state().outside);
}

#[test]
fn the_page_follows_the_panes_size() {
    let Some(_engine) = engine_here() else {
        return;
    };
    let url = serve();
    let v = WebView::open(&url, &Options { data_dir: None, width: 400, height: 300, scale: 1.0, private: false, media: false }).expect("the engine opens a page");
    assert!(v.wait_until(WAIT, |s| s.frame.as_ref().is_some_and(|f| (f.info.page_size().0 - 400.0).abs() < 1.0)), "{:?}", v.frame());
    v.resize(700, 500, 1.0);
    assert!(v.wait_until(WAIT, |s| s.frame.as_ref().is_some_and(|f| (f.info.page_size().0 - 700.0).abs() < 1.0 && (f.info.page_size().1 - 500.0).abs() < 1.0)), "{:?}", v.frame());
}

// --- the pane in the app -------------------------------------------------------------------------

use harness::Harness;
use iced::{Point, Rectangle, Size};
use n0te_core::store::Library;
use n0te_desktop::app::{Message, Screen};
use n0te_desktop::pages::LinkHit;
use n0te_desktop::split::{self, Split};
use n0te_desktop::web::pane::{self, Msg};
use n0te_desktop::{App, demo};

/// The demo notebook open in a 1600 × 900 window.
fn notebook(tag: &str) -> Harness {
    let root = std::env::temp_dir().join(format!("n0te-web-{tag}-{}-{}", std::process::id(), n0te_core::ids::new_id(9)));
    let id = demo::save_into(&Library::open(&root).unwrap());
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).expect("tiny-skia renderer");
    h.message(Message::Open(id));
    h.events(&[]);
    h.events(&[]);
    h
}

fn split_of(h: &Harness) -> &Split {
    match &h.app.screen {
        Screen::Notebook(s) => s,
        Screen::Library => panic!("no notebook open"),
    }
}

fn page_of(h: &Harness) -> &WebView {
    split_of(h).web.as_ref().expect("a web pane").view.as_ref().expect("a page")
}

fn middle(r: Rectangle) -> Point {
    Point::new(r.x + r.width / 2.0, r.y + r.height / 2.0)
}

/// Whether `label` shows, in whatever case the design writes it.
fn shows(h: &mut Harness, label: &str) -> bool {
    [label.to_string(), n0te_desktop::theme::cased(label), label.to_uppercase(), label.to_lowercase()].iter().any(|l| h.find(l.as_str()).is_some())
}

/// A click in the middle of the control `id`.
fn click_on(h: &mut Harness, id: iced::widget::Id) {
    let r = h.bounds_of(id.clone()).unwrap_or_else(|| panic!("{id:?} on screen"));
    h.click(middle(r));
}

fn pixel(rgba: &[u8], w: f32, x: f32, y: f32) -> [u8; 4] {
    let i = ((y as usize) * (w as usize) + x as usize) * 4;
    [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
}

#[test]
fn a_web_link_opens_beside_the_notebook_shows_the_page_and_takes_the_panes_input() {
    let Some(_engine) = engine_here() else {
        return;
    };
    let url = serve();
    let mut h = notebook("pane");
    h.message(Message::OpenLink(LinkHit::Uri(url.clone())));
    let s = split_of(&h);
    assert!(s.web.as_ref().is_some_and(|w| w.slot == 1 && w.view.is_ok()), "the page beside, on the right");
    assert_eq!(s.panes.len(), 1, "the notebook stays alone in its place");
    h.events(&[]);
    // Android's bar: back, forward, reload, the address, into the notes, ⋮, close ("Im Browser
    // öffnen" and "Seiten tauschen" are in ⋮ since 0.51: the address needs the room).
    for what in ["back", "forward", "reload", "address", "notes", "more", "close"] {
        assert!(h.bounds_of(pane::id(what)).is_some(), "{what} in the bar");
    }
    assert!(h.bounds_of(pane::id("swap")).is_none(), "swap is in ⋮ now");
    let card = h.bounds_of(pane::page_id()).expect("the page card");
    assert!(card.x > 800.0 && card.width > 500.0, "right of the notebook: {card:?}");
    // The page fills the card (its size follows it) and shows in the app's picture.
    assert!(page_of(&h).wait_until(WAIT, |s| s.title == "v=;y=0" && s.frame.as_ref().is_some_and(|f| (f.info.page_size().0 - card.width).abs() < 2.0 && !f.is_blank())), "{:?} for {card:?}", page_of(&h).frame());
    h.message(Message::Web(Msg::Changed));
    let (rgba, _) = h.frame_rgba();
    let px = pixel(&rgba, 1600.0, card.x + 500.0, card.y + 50.0);
    assert!(px[2] > 150 && px[0] < 100, "the page's blue in the pane: {px:?}");
    // A picture to look at (N0TE_WEB_SHOT=path.png).
    if let Some(path) = std::env::var_os("N0TE_WEB_SHOT") {
        h.screenshot(path);
    }

    // The pane's own mouse and keyboard go into the page: a click into the field, typing.
    h.click(Point::new(card.x + 150.0, card.y + 120.0));
    h.type_text("Hallo");
    assert!(page_of(&h).wait_until(WAIT, |s| s.title == "v=Hallo;y=0"), "typed: {:?}", page_of(&h).title());
    // Ctrl+V: the clipboard as typed text; Backspace.
    h.clipboard.standard = Some(" Welt".into());
    h.ctrl('v');
    assert!(page_of(&h).wait_until(WAIT, |s| s.title == "v=Hallo Welt;y=0"), "pasted: {:?}", page_of(&h).title());
    h.press(iced::keyboard::key::Named::Backspace);
    assert!(page_of(&h).wait_until(WAIT, |s| s.title == "v=Hallo Wel;y=0"), "{:?}", page_of(&h).title());
    // The wheel over the page scrolls the page, not the notebook.
    let cam = split_of(&h).panes[0].camera;
    h.scroll(middle(card), 0.0, -120.0);
    assert!(page_of(&h).wait_until(WAIT, |s| s.title.starts_with("v=Hallo Wel;y=") && !s.title.ends_with("y=0")), "{:?}", page_of(&h).title());
    assert_eq!(split_of(&h).panes[0].camera.y, cam.y, "the notebook stayed");
    // A finger drag scrolls too (here: back to the top).
    let at = Point::new(card.x + 600.0, card.y + 400.0);
    h.finger_down(1, at);
    h.finger_move(1, Point::new(at.x, at.y + 60.0));
    h.finger_move(1, Point::new(at.x, at.y + 300.0));
    h.finger_up(1, Point::new(at.x, at.y + 300.0));
    assert!(page_of(&h).wait_until(WAIT, |s| s.title.ends_with("y=0")), "scrolled back up by finger: {:?}", page_of(&h).title());

    // The bar: the address opens for typing (the address in it), Enter goes there; swap; close.
    click_on(&mut h, pane::id("address"));
    assert_eq!(split_of(&h).web.as_ref().and_then(|w| w.editing.clone()), Some(page_of(&h).url()));
    h.events(&[]);
    assert!(h.bounds_of(pane::id("address-input")).is_some(), "the field");
    h.message(Message::Web(Msg::Typed(format!("{url}two"))));
    h.message(Message::Web(Msg::Go));
    assert!(split_of(&h).web.as_ref().is_some_and(|w| w.editing.is_none()), "closed again");
    assert!(page_of(&h).wait_until(WAIT, |s| s.title == "Zwei"), "went there: {:?}", page_of(&h).title());
    click_on(&mut h, pane::id("more"));
    h.events(&[]);
    click_on(&mut h, pane::id("more-page"));
    h.events(&[]);
    click_on(&mut h, pane::id("swap"));
    assert_eq!(split_of(&h).web.as_ref().map(|w| w.slot), Some(0));
    assert!(split_of(&h).web.as_ref().is_some_and(|w| w.more.is_none()), "⋮ closed");
    h.events(&[]);
    assert!(h.bounds_of(pane::page_id()).unwrap().x < 400.0, "now on the left");
    click_on(&mut h, pane::id("close"));
    assert!(split_of(&h).web.is_none(), "closed");
}

#[test]
fn the_web_pane_gives_way_to_a_notebook_and_closes_at_its_edge() {
    let Some(_engine) = engine_here() else {
        return;
    };
    let url = serve();
    let mut h = notebook("pane-split");
    // Let go at its edge it closes; at the notebook's edge the notebook keeps a little room.
    h.message(Message::OpenLink(LinkHit::Uri(url.clone())));
    h.message(Message::Split(split::Msg::Release(0.05)));
    assert!(split_of(&h).web.is_some());
    assert_eq!(split_of(&h).fraction, split::CLOSE_AT);
    h.message(Message::Split(split::Msg::Release(0.95)));
    assert!(split_of(&h).web.is_none(), "dragged to its edge: closed");
    // A notebook to open beside takes the web page's place …
    h.message(Message::OpenLink(LinkHit::Uri(url.clone())));
    assert!(split_of(&h).web.is_some());
    let id = split_of(&h).panes[0].id.clone();
    h.message(Message::Split(split::Msg::Beside(id, None)));
    assert!(split_of(&h).web.is_none());
    assert_eq!(split_of(&h).panes.len(), 2);
    // … and a web page a second notebook's.
    h.message(Message::OpenLink(LinkHit::Uri(url.clone())));
    assert!(split_of(&h).web.is_some());
    assert_eq!(split_of(&h).panes.len(), 1);
    // Another link goes into the same pane.
    let two = format!("{url}two");
    h.message(Message::OpenLink(LinkHit::Uri(two.clone())));
    assert!(page_of(&h).wait_until(WAIT, |s| s.title == "Zwei"), "{:?}", page_of(&h).state().title);
    // Links set to open here: not in n0te (the browser).
    h.message(Message::Web(Msg::Close));
    h.message(Message::LinksBeside(false));
    h.message(Message::OpenLink(LinkHit::Uri(url.clone())));
    assert!(split_of(&h).web.is_none());
    assert_eq!(h.app.status, Some(format!("Öffne {url}")));
}

#[test]
fn without_an_engine_the_pane_says_so_and_offers_the_browser() {
    let mut h = notebook("pane-missing");
    web::pretend_missing(Some("WebKitGTK fehlt (Paket webkit2gtk-4.1)"));
    h.message(Message::OpenLink(LinkHit::Uri("https://example.org/x".into())));
    web::pretend_missing(None);
    assert!(split_of(&h).web.as_ref().is_some_and(|w| w.view.is_err()));
    h.events(&[]);
    assert!(shows(&mut h, "Webseiten gehen hier nicht"));
    assert!(shows(&mut h, "WebKitGTK fehlt (Paket webkit2gtk-4.1)"));
    click_on(&mut h, pane::id("missing-browser"));
    assert_eq!(h.app.status.as_deref(), Some("Öffne https://example.org/x"));
    // Only web pages come into the pane: a file link never does.
    h.message(Message::Web(Msg::Close));
    h.message(Message::OpenLink(LinkHit::Uri("file:///etc/passwd".into())));
    assert!(split_of(&h).web.is_none());
}

#[test]
fn a_picture_a_cut_out_and_the_link_of_the_page_go_into_the_notes() {
    let Some(_engine) = engine_here() else {
        return;
    };
    let url = serve();
    let mut h = notebook("pane-notes");
    h.message(Message::OpenLink(LinkHit::Uri(url.clone())));
    h.events(&[]);
    assert!(page_of(&h).wait_until(WAIT, |s| s.title == "v=;y=0" && s.frame.as_ref().is_some_and(|f| !f.is_blank())));
    let count = |h: &Harness| -> usize {
        let id = split_of(h).panes[0].id.clone();
        let nb = h.app.lib.load_notebook(&id).unwrap();
        nb.sheet_order().iter().map(|s| h.app.lib.load_sheet(&id, s).map(|sh| sh.images().len() + sh.text_boxes().len()).unwrap_or(0)).sum()
    };
    let before = count(&h);
    // "In die Notizen" opens below its button.
    click_on(&mut h, pane::id("notes"));
    assert!(split_of(&h).web.as_ref().unwrap().tools.is_some());
    assert!(h.bounds_of(pane::id("snip")).is_some() && h.bounds_of(pane::id("link")).is_some());
    click_on(&mut h, pane::id("picture"));
    assert!(split_of(&h).web.as_ref().unwrap().tools.is_none());
    assert_eq!(count(&h), before + 1, "a picture of the page on the page in view: {:?}", h.app.status);
    // (pkg2 Q: a link card by default, a text box with the plain link beside its card.)
    h.message(Message::Web(Msg::LinkToNotes));
    assert_eq!(h.app.status.as_deref(), Some("Link-Karte in den Notizen"));
    assert_eq!(count(&h), before + 2, "the link as a card (a text box)");
    // A cut-out: a frame dragged over the page.
    h.message(Message::Web(Msg::Snip(true)));
    let card = h.bounds_of(pane::page_id()).unwrap();
    h.press_at(Point::new(card.x + 20.0, card.y + 20.0));
    h.move_to(Point::new(card.x + 220.0, card.y + 120.0));
    h.release();
    assert!(!split_of(&h).web.as_ref().unwrap().snip);
    assert_eq!(count(&h), before + 3, "the cut-out: {:?}", h.app.status);
}

#[test]
fn the_owner_shares_the_page_pictures_go_out_and_only_a_writers_input_comes_in() {
    use n0te_desktop::live::{Guest, LiveEvent};
    let Some(_engine) = engine_here() else {
        return;
    };
    let url = serve();
    let mut h = notebook("pane-share");
    h.message(Message::OpenLink(LinkHit::Uri(url.clone())));
    h.events(&[]);
    assert!(page_of(&h).wait_until(WAIT, |s| s.title == "v=;y=0" && s.frame.as_ref().is_some_and(|f| !f.is_blank())));
    // No one to share it with: no button.
    assert!(h.bounds_of(pane::id("share")).is_none());
    let nb = split_of(&h).panes[0].id.clone();
    let guest = |device: &str, write: bool| Guest { invite: "inv".into(), notebook: nb.clone(), name: device.into(), device: device.into(), write };
    h.app.guests = vec![guest("writer", true), guest("reader", false)];
    h.events(&[]);
    // A guest who may write is there: asked first ("Mit Gästen teilen?"); cancelled, nothing.
    click_on(&mut h, pane::id("share"));
    assert!(split_of(&h).web.as_ref().unwrap().asking);
    assert!(shows(&mut h, "Mit Gästen teilen?"));
    h.message(Message::Web(Msg::ShareOk(false)));
    assert!(split_of(&h).web.as_ref().unwrap().sharing.is_none() && !h.app.settings.web_share_ok);
    click_on(&mut h, pane::id("share"));
    h.message(Message::Web(Msg::ShareOk(true)));
    assert!(h.app.settings.web_share_ok, "asked once on this device");
    let frames = |h: &Harness| split_of(h).web.as_ref().and_then(|w| w.sharing.as_ref()).map_or(0, |s| s.sharer.frames());
    // (Pictures are encoded on a thread of their own.)
    let settle = |h: &Harness, n: u64| {
        let end = std::time::Instant::now() + WAIT;
        while frames(h) < n && std::time::Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    settle(&h, 1);
    assert_eq!(frames(&h), 1, "shared: the first picture went out");
    h.events(&[]);
    assert!(shows(&mut h, "Geteilt") && !shows(&mut h, "● Geteilt · Gäste mit Schreibrecht können bedienen"), "a small badge, no banner");
    if let Some(path) = std::env::var_os("N0TE_WEB_SHARE_SHOT") {
        h.message(Message::Web(Msg::Changed));
        h.screenshot(path);
    }

    // A write guest's input reaches the page: a click into the field, typing.
    let send = |h: &mut Harness, who: &str, input: WebInput| h.message(Message::Live(LiveEvent::WebInput { notebook: nb.clone(), guest: who.into(), input }));
    send(&mut h, "writer", WebInput::Pointer { phase: Phase::Down, x: 150.0, y: 120.0, button: Button::Left, mods: Mods::NONE });
    send(&mut h, "writer", WebInput::Pointer { phase: Phase::Up, x: 150.0, y: 120.0, button: Button::Left, mods: Mods::NONE });
    send(&mut h, "writer", WebInput::Text("Gast".into()));
    // The badge says who typed (for a moment).
    h.events(&[]);
    assert!(shows(&mut h, "writer tippt"), "who is typing");
    assert!(page_of(&h).wait_until(WAIT, |s| s.title == "v=Gast;y=0"), "the writer typed: {:?}", page_of(&h).title());
    // The owner's input method stays away from the guest's field.
    assert!(!page_of(&h).owners_focus(), "the guest's press: their focus");
    // "Gäste dürfen tippen" off (the badge's menu): their keys and text are dropped.
    click_on(&mut h, pane::id("badge"));
    assert!(h.bounds_of(pane::id("badge-typing")).is_some(), "the badge's menu");
    click_on(&mut h, pane::id("badge-typing"));
    assert!(!split_of(&h).web.as_ref().unwrap().sharing.as_ref().unwrap().typing);
    send(&mut h, "writer", WebInput::Text("Q".into()));
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(page_of(&h).title(), "v=Gast;y=0", "typing is off");
    h.message(Message::Web(Msg::GuestsType(true)));
    h.message(Message::Web(Msg::Badge(None)));
    assert!(split_of(&h).web.as_ref().unwrap().badge.is_none(), "the menu closed");
    // A read-only guest's doesn't; nor input for another notebook, nor a paste shortcut.
    send(&mut h, "reader", WebInput::Text("X".into()));
    h.message(Message::Live(LiveEvent::WebInput { notebook: "anderes".into(), guest: "writer".into(), input: WebInput::Text("Y".into()) }));
    send(&mut h, "writer", WebInput::Key { key: Key::Char('v'), down: true, mods: Mods { ctrl: true, ..Mods::NONE } });
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(page_of(&h).title(), "v=Gast;y=0", "nothing else came in");

    // The page changed (the typing): a new picture goes out (at the core's pace, ticks bring it).
    std::thread::sleep(Duration::from_millis(150));
    h.message(Message::Web(Msg::Changed));
    h.message(Message::Web(Msg::Tick));
    settle(&h, 2);
    assert!(frames(&h) >= 2, "the changed page went out: {}", frames(&h));

    // Stopped: the guests' copies close; shared again, nothing is asked.
    click_on(&mut h, pane::id("share"));
    assert!(split_of(&h).web.as_ref().unwrap().sharing.is_none());
    send(&mut h, "writer", WebInput::Text("Z".into()));
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(page_of(&h).title(), "v=Gast;y=0", "not shared: no guest input");
    click_on(&mut h, pane::id("share"));
    assert!(split_of(&h).web.as_ref().unwrap().sharing.is_some() && !split_of(&h).web.as_ref().unwrap().asking);
}

#[test]
fn while_shared_a_guests_mail_link_and_download_ask_the_owner_first() {
    use n0te_desktop::live::{Guest, LiveEvent};
    let Some(_engine) = engine_here() else {
        return;
    };
    let url = serve();
    // Where this run's downloads go (the app's choice without a window): emptied, since a
    // process id used before (Windows reuses them soon) would leave its file.zip there.
    let downloads = std::env::temp_dir().join(format!("n0te-test-downloads-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&downloads);
    let mut h = notebook("pane-ask");
    h.message(Message::OpenLink(LinkHit::Uri(url.clone())));
    h.events(&[]);
    // (Clicked once the page shows: Chromium drops input to a page that hasn't painted yet.)
    assert!(page_of(&h).wait_until(WAIT, |s| s.title == "v=;y=0" && s.frame.as_ref().is_some_and(|f| !f.is_blank())), "painted: {:?}", page_of(&h).state());
    let nb = split_of(&h).panes[0].id.clone();
    h.app.guests = vec![Guest { invite: "inv".into(), notebook: nb.clone(), name: "Gast".into(), device: "writer".into(), write: true }];
    h.app.settings.web_share_ok = true;
    h.events(&[]);
    click_on(&mut h, pane::id("share"));
    assert!(split_of(&h).web.as_ref().unwrap().sharing.is_some());
    let asks = |h: &Harness| split_of(h).web.as_ref().map(|w| w.asks.iter().map(|o| (o.url.clone(), o.download)).collect::<Vec<_>>()).unwrap_or_default();
    let guest_click = |h: &mut Harness, y: f32| {
        for phase in [Phase::Down, Phase::Up] {
            h.message(Message::Live(LiveEvent::WebInput { notebook: nb.clone(), guest: "writer".into(), input: WebInput::Pointer { phase, x: 100.0, y, button: Button::Left, mods: Mods::NONE } }));
        }
    };
    let opened = |h: &Harness| h.app.status.as_deref().is_some_and(|s| s.starts_with("Öffne"));

    // The guest clicks the mail link: not opened, the owner is asked.
    guest_click(&mut h, 265.0);
    assert!(page_of(&h).wait_until(WAIT, |s| !s.outside.is_empty()), "the page asked: {:?}", page_of(&h).state());
    h.message(Message::Web(Msg::Changed));
    assert_eq!(asks(&h), vec![("mailto:x@example.org".to_string(), false)]);
    assert!(!opened(&h), "nothing opened by itself: {:?}", h.app.status);
    assert!(shows(&mut h, "Die Seite möchte mailto:x@example.org öffnen"));
    click_on(&mut h, pane::id("ask-no"));
    assert!(asks(&h).is_empty() && !opened(&h), "no: nothing opens");

    // The guest clicks a download: asked too; the owner says yes, n0te downloads it (pkg2 T: into
    // the Downloads folder; a test's own folder here).
    guest_click(&mut h, 415.0);
    assert!(page_of(&h).wait_until(WAIT, |s| s.outside.iter().any(|o| o.download)), "the download came");
    h.message(Message::Web(Msg::Changed));
    assert_eq!(asks(&h), vec![(format!("{url}file.zip"), true)]);
    assert!(!opened(&h));
    assert!(shows(&mut h, &format!("Die Seite möchte {url}file.zip herunterladen")));
    click_on(&mut h, pane::id("ask-open"));
    assert_eq!(h.app.status.as_deref(), Some("Heruntergeladen: file.zip"));
    assert!(asks(&h).is_empty());

    // Not shared any more: the owner's own click on the mail link opens it at once …
    click_on(&mut h, pane::id("share"));
    assert!(split_of(&h).web.as_ref().unwrap().sharing.is_none());
    h.events(&[]);
    std::thread::sleep(Duration::from_millis(200));
    let card = h.bounds_of(pane::page_id()).unwrap();
    h.click(Point::new(card.x + 100.0, card.y + 265.0));
    assert!(page_of(&h).wait_until(WAIT, |s| !s.outside.is_empty()));
    h.message(Message::Web(Msg::Changed));
    assert_eq!(h.app.status.as_deref(), Some("Öffne mailto:x@example.org"));
    assert!(asks(&h).is_empty());
    // … but a download the owner didn't click (the page's own doing) is asked about.
    std::thread::sleep(GESTURE_WAIT);
    assert!(page_of(&h).navigate(&format!("{url}file.zip")));
    assert!(page_of(&h).wait_until(WAIT, |s| s.outside.iter().any(|o| o.download)));
    h.message(Message::Web(Msg::Changed));
    assert_eq!(asks(&h), vec![(format!("{url}file.zip"), true)]);
    let _ = std::fs::remove_dir_all(&downloads);
}

/// Past the owner's gesture window.
const GESTURE_WAIT: Duration = Duration::from_millis(3200);

#[test]
fn a_flood_of_injected_input_stays_bounded_and_the_page_still_answers() {
    let Some(_engine) = engine_here() else {
        return;
    };
    let url = serve();
    let v = WebView::open(&url, &Options { data_dir: None, width: 640, height: 480, scale: 1.0, private: false, media: false }).expect("the engine opens a page");
    // (Clicked once the page shows: Chromium drops input to a page that hasn't painted yet.)
    assert!(v.wait_until(WAIT, |s| s.title == "v=;y=0" && s.frame.as_ref().is_some_and(|f| !f.is_blank())), "{:?}", v.state());
    // Clicked into the field, again if the page didn't take the click (a painted page can still
    // drop one on a loaded machine): the flood comes once the field has the page's focus.
    let started = std::time::Instant::now();
    loop {
        click(&v, 150.0, 120.0);
        if v.wait_until(Duration::from_secs(2), |s| s.editable) {
            break;
        }
        assert!(started.elapsed() < WAIT, "the field takes the focus: {:?}", v.state());
    }
    // Far more than the engine takes at once, as fast as it goes (a guest's flood).
    for n in 0..30_000 {
        v.guest_input(WebInput::Pointer { phase: Phase::Move, x: (n % 600) as f32, y: 300.0, button: Button::None, mods: Mods::NONE });
    }
    v.input(WebInput::Text("ok".into()));
    assert!(web::backlog_peak() <= web::MAX_BACKLOG, "the backlog stayed bounded: {}", web::backlog_peak());
    assert!(v.wait_until(WAIT, |s| s.title == "v=ok;y=0"), "the page still answers: {:?}", v.title());
}

/// The same with the wheel, and with clicks between the moves: more than Windows keeps messages
/// for a thread (10 000), whatever a guest's hands or a fast mouse send. The field has the focus
/// before and keeps it, so the text at the end needs no further click.
#[test]
fn floods_of_scrolling_and_of_moves_with_clicks_leave_the_page_answering() {
    let Some(_engine) = engine_here() else {
        return;
    };
    let url = serve();
    for wheel in [true, false] {
        let v = WebView::open(&url, &Options { data_dir: None, width: 640, height: 480, scale: 1.0, private: false, media: false }).expect("the engine opens a page");
        assert!(v.wait_until(WAIT, |s| s.title == "v=;y=0" && s.frame.as_ref().is_some_and(|f| !f.is_blank())), "{:?}", v.state());
        let started = std::time::Instant::now();
        loop {
            click(&v, 150.0, 120.0);
            if v.wait_until(Duration::from_secs(2), |s| s.editable) {
                break;
            }
            assert!(started.elapsed() < WAIT, "the field takes the focus: {:?}", v.state());
        }
        for n in 0..30_000 {
            if wheel {
                v.guest_input(WebInput::Wheel { x: 600.0, y: 300.0, dx: 0.0, dy: if n % 2 == 0 { 3.0 } else { -3.0 }, mods: Mods::NONE });
            } else {
                v.guest_input(WebInput::Pointer { phase: Phase::Move, x: (n % 600) as f32, y: 300.0, button: Button::None, mods: Mods::NONE });
                if n % 100 == 0 {
                    click(&v, 150.0, 120.0);
                }
            }
        }
        v.input(WebInput::Text("ok".into()));
        // (With the clicks the "o" may be gone: hundreds at one spot select the field's text as a
        // double click does, and WebKit may handle the last one between the two letters.)
        let came = |t: &str| t.starts_with("v=ok;") || (!wheel && t.starts_with("v=k;"));
        assert!(v.wait_until(WAIT, |s| came(&s.title)), "wheel {wheel}: the page still answers: {:?}", v.title());
    }
}

#[test]
fn the_pane_has_tabs_new_ones_from_plus_and_from_links_and_sharing_follows_the_one_shown() {
    let Some(_engine) = engine_here() else {
        return;
    };
    let url = serve();
    let mut h = notebook("pane-tabs");
    // (A new tab starts at the search's page: here this test's own page, never the internet.)
    h.app.web_start = url.clone();
    h.message(Message::OpenLink(LinkHit::Uri(url.clone())));
    h.events(&[]);
    assert!(page_of(&h).wait_until(WAIT, |s| s.title == "v=;y=0" && s.frame.is_some()));
    // One tab: no strip.
    assert!(h.bounds_of(pane::id("tab-0")).is_none());
    // "+": a new tab at the start page, shown, the address bar ready; the strip with both.
    click_on(&mut h, pane::id("new-tab"));
    h.events(&[]);
    let p = split_of(&h).web.as_ref().unwrap();
    assert_eq!((p.tab_count(), p.at), (2, 1));
    assert_eq!(p.editing.as_deref(), Some(""), "ready for typing");
    h.message(Message::Web(Msg::Edit(false)));
    assert!(h.bounds_of(pane::id("tab-0")).is_some() && h.bounds_of(pane::id("tab-1")).is_some(), "the strip");
    // A link that wants a new window opens a third tab (clicked once the new tab shows its page:
    // Chromium drops input to a page that hasn't painted yet, and the title comes before that).
    assert!(page_of(&h).wait_until(WAIT, |s| s.title == "v=;y=0" && s.frame.as_ref().is_some_and(|f| !f.is_blank())), "{:?}", page_of(&h).state());
    page_of(&h).input(WebInput::Pointer { phase: Phase::Down, x: 100.0, y: 365.0, button: Button::Left, mods: Mods::NONE });
    page_of(&h).input(WebInput::Pointer { phase: Phase::Up, x: 100.0, y: 365.0, button: Button::Left, mods: Mods::NONE });
    assert!(page_of(&h).wait_until(WAIT, |s| !s.new_tabs.is_empty()), "no new tab, the page: {:?}", page_of(&h).title());
    h.message(Message::Web(Msg::Changed));
    let p = split_of(&h).web.as_ref().unwrap();
    assert_eq!((p.tab_count(), p.at), (3, 2), "a new tab right of the one shown");
    assert!(page_of(&h).wait_until(WAIT, |s| s.title == "Zwei"), "{:?}", page_of(&h).title());
    // Shared: the one shown goes out; another shown, its address is announced.
    let nb = split_of(&h).panes[0].id.clone();
    h.app.guests = vec![n0te_desktop::live::Guest { invite: "inv".into(), notebook: nb, name: "Mia".into(), device: "mia".into(), write: false }];
    h.events(&[]);
    click_on(&mut h, pane::id("share"));
    assert!(split_of(&h).web.as_ref().unwrap().sharing.is_some());
    h.message(Message::Web(Msg::ShowTab(0)));
    let p = split_of(&h).web.as_ref().unwrap();
    assert_eq!(p.at, 0);
    assert!(p.url().starts_with(&url) && !p.url().ends_with("two"), "{}", p.url());
    // Closing tabs: the shown one gives way to its neighbour, the last one closes the pane.
    h.message(Message::Web(Msg::CloseTab(0)));
    assert_eq!(split_of(&h).web.as_ref().unwrap().tab_count(), 2);
    h.message(Message::Web(Msg::CloseTab(1)));
    h.message(Message::Web(Msg::CloseTab(0)));
    assert!(split_of(&h).web.is_none(), "the last tab closed the pane");
}

#[test]
fn the_browser_opens_from_plus_takes_addresses_and_suggests_pages_seen() {
    let Some(_engine) = engine_here() else {
        return;
    };
    let url = serve();
    let mut h = notebook("pane-start");
    // (The search's page in the app; here this test's own page, never the internet.)
    h.app.web_start = url.clone();
    // "+" → Browser: the start page beside the notebook, the address bar open and empty.
    h.message(Message::Web(Msg::Start));
    let p = split_of(&h).web.as_ref().expect("the pane beside");
    assert_eq!((p.editing.as_deref(), p.tab_count()), (Some(""), 1));
    assert!(page_of(&h).wait_until(WAIT, |s| s.title == "v=;y=0"), "{:?}", page_of(&h).title());
    h.events(&[]);
    assert!(h.bounds_of(pane::id("address-input")).is_some(), "the field");
    // It grows over the whole bar, the controls slide away.
    std::thread::sleep(pane::BAR_GROW + Duration::from_millis(30));
    h.events(&[]);
    assert!(h.bounds_of(pane::id("new-tab")).is_none() && h.bounds_of(pane::id("back")).is_none(), "the field has the whole bar");
    let field = h.bounds_of(pane::id("address")).unwrap();
    let card = h.bounds_of(pane::page_id()).unwrap();
    assert!(field.width > card.width * 0.85, "{field:?} in {card:?}");
    // Nothing typed: Enter keeps it open.
    h.message(Message::Web(Msg::Go));
    assert!(split_of(&h).web.as_ref().is_some_and(|w| w.editing.is_some()));
    // An address typed: there, and kept among the recent pages once it loaded.
    h.message(Message::Web(Msg::Typed(format!("{url}two"))));
    h.message(Message::Web(Msg::Go));
    assert!(page_of(&h).wait_until(WAIT, |s| s.title == "Zwei" && !s.loading), "{:?}", page_of(&h).title());
    h.message(Message::Web(Msg::Changed));
    assert_eq!(h.app.settings.web_history.first().map(|v| (v.url.clone(), v.title.clone())), Some((format!("{url}two"), "Zwei".to_string())));
    // Typing again: the page seen fits and shows under the bar; a click goes there.
    click_on(&mut h, pane::id("address"));
    h.message(Message::Web(Msg::Typed("127.0.0.1".into())));
    h.events(&[]);
    assert!(h.bounds_of(pane::id("suggest-0")).is_some(), "a suggestion");
    h.message(Message::Web(Msg::Typed("nothing-like-it".into())));
    h.events(&[]);
    assert!(h.bounds_of(pane::id("suggest-0")).is_none(), "none fits");
    h.message(Message::Web(Msg::GoTo(url.clone())));
    assert!(page_of(&h).wait_until(WAIT, |s| s.title == "v=;y=0"), "{:?}", page_of(&h).title());
    // Closed: the controls are back at once.
    h.events(&[]);
    assert!(h.bounds_of(pane::id("new-tab")).is_some() && h.bounds_of(pane::id("back")).is_some(), "the controls are back");
    // "+" again with the page open: a second tab, ready for typing.
    h.message(Message::Web(Msg::Start));
    let p = split_of(&h).web.as_ref().unwrap();
    assert_eq!((p.tab_count(), p.at, p.editing.as_deref()), (2, 1, Some("")));
}

/// Whether the page's own picture is red (a red mark) at (`x`, `y`) page px.
fn red_at(s: &web::State, x: f32, y: f32) -> bool {
    s.frame.as_ref().and_then(|f| f.pixel((x * f.info.scale) as u32, (y * f.info.scale) as u32)).is_some_and(|p| p[0] > 190 && p[1] < 120 && p[2] < 120)
}

/// Where the page's picture is red (for a failing test's message).
fn where_red(s: &web::State) -> String {
    let Some(f) = s.frame.as_ref() else { return "no picture".into() };
    let mut out = format!("{:?}; red:", f.info);
    let mut n = 0;
    for y in (0..f.info.height).step_by(2) {
        for x in (0..f.info.width).step_by(2) {
            if f.pixel(x, y).is_some_and(|p| p[0] > 190 && p[1] < 120 && p[2] < 120) {
                n += 1;
                if n < 12 {
                    out += &format!(" ({x},{y})");
                }
            }
        }
    }
    format!("{out} … {n} in all")
}

/// A drag of the mouse over the page card from `a` to `b` (card px), in steps.
fn drag(h: &mut Harness, card: Rectangle, a: (f32, f32), b: (f32, f32)) {
    h.press_at(Point::new(card.x + a.0, card.y + a.1));
    for i in 1..=8 {
        let t = i as f32 / 8.0;
        h.move_to(Point::new(card.x + a.0 + (b.0 - a.0) * t, card.y + a.1 + (b.1 - a.1) * t));
    }
    h.release();
}

#[test]
fn marking_draws_into_the_page_scrolls_with_it_clicks_nothing_and_goes_with_the_address() {
    let Some(_engine) = engine_here() else {
        return;
    };
    let url = serve();
    let mut h = notebook("pane-mark");
    h.message(Message::OpenLink(LinkHit::Uri(url.clone())));
    h.events(&[]);
    assert!(page_of(&h).wait_until(WAIT, |s| s.title == "v=;y=0" && s.frame.as_ref().is_some_and(|f| !f.is_blank())), "{:?}", page_of(&h).title());
    // "Markieren": the strip under the bar (how, the colours, clear, end).
    click_on(&mut h, pane::id("mark"));
    assert!(split_of(&h).web.as_ref().unwrap().marking.is_some(), "marking");
    h.events(&[]);
    for what in ["mark-marker", "mark-pen", "mark-laser", "mark-colour-0", "mark-colour-4", "mark-clear", "mark-end"] {
        assert!(h.bounds_of(pane::id(what)).is_some(), "{what} in the strip");
    }
    // A red pen, across the field and the link (neither is used: no focus, no new page).
    click_on(&mut h, pane::id("mark-pen"));
    click_on(&mut h, pane::id("mark-colour-1"));
    let card = h.bounds_of(pane::page_id()).unwrap();
    let drawn = std::time::Instant::now();
    drag(&mut h, card, (60.0, 120.0), (420.0, 120.0));
    // At once over the page (n0te draws it, for a quarter of a second: a machine that took
    // longer for this picture can't tell), then in the page's own picture.
    let (rgba, _) = h.frame_rgba();
    let px = pixel(&rgba, 1600.0, card.x + 380.0, card.y + 120.0);
    assert!((px[0] > 190 && px[2] < 140) || drawn.elapsed() > Duration::from_millis(200), "the stroke shows at once: {px:?}");
    assert!(page_of(&h).wait_until(WAIT, |s| red_at(s, 380.0, 120.0)), "the stroke is in the page: {}", where_red(&page_of(&h).state()));
    drag(&mut h, card, (60.0, 215.0), (420.0, 215.0));
    assert!(page_of(&h).wait_until(WAIT, |s| red_at(s, 380.0, 215.0)), "the second one too");
    std::thread::sleep(Duration::from_millis(400));
    let s = page_of(&h).state();
    assert_eq!((s.title.as_str(), s.url.as_str(), s.editable), ("v=;y=0", url.as_str(), false), "nothing was clicked or typed into");
    // It is part of the page: it scrolls with it.
    page_of(&h).input(WebInput::Wheel { x: 300.0, y: 300.0, dx: 0.0, dy: 40.0, mods: Mods::NONE });
    assert!(page_of(&h).wait_until(WAIT, |s| s.title.starts_with("v=;y=") && !s.title.ends_with("y=0")), "{:?}", page_of(&h).title());
    // (The page settles where the engine's scrolling ends.)
    std::thread::sleep(Duration::from_millis(600));
    let dy: f32 = page_of(&h).title().trim_start_matches("v=;y=").parse().unwrap();
    assert!((20.0..=200.0).contains(&dy), "scrolled by {dy}");
    let (a, b) = (120.0 - dy, 215.0 - dy);
    assert!(page_of(&h).wait_until(WAIT, |s| (a < 4.0 || red_at(s, 380.0, a)) && red_at(s, 380.0, b) && !red_at(s, 380.0, 215.0) && !red_at(s, 380.0, 120.0)), "moved up with the page by {dy}: {}", where_red(&page_of(&h).state()));
    // "Alle löschen".
    click_on(&mut h, pane::id("mark-clear"));
    assert!(page_of(&h).wait_until(WAIT, |s| !red_at(s, 380.0, a.max(4.0)) && !red_at(s, 380.0, b)), "cleared");
    page_of(&h).input(WebInput::Wheel { x: 300.0, y: 300.0, dx: 0.0, dy: -4000.0, mods: Mods::NONE });
    assert!(page_of(&h).wait_until(WAIT, |s| s.title == "v=;y=0"), "back at the top: {:?}", page_of(&h).title());

    // The laser fades by itself.
    click_on(&mut h, pane::id("mark-laser"));
    drag(&mut h, card, (60.0, 300.0), (420.0, 300.0));
    assert!(page_of(&h).wait_until(WAIT, |s| red_at(s, 380.0, 300.0)), "the laser in the page");
    assert!(page_of(&h).wait_until(Duration::from_secs(6), |s| !red_at(s, 380.0, 300.0)), "and gone a moment later");

    // Another address (here within the page): the marks go.
    click_on(&mut h, pane::id("mark-pen"));
    drag(&mut h, card, (60.0, 300.0), (420.0, 300.0));
    assert!(page_of(&h).wait_until(WAIT, |s| red_at(s, 380.0, 300.0)));
    assert!(page_of(&h).navigate(&format!("{url}#weiter")));
    assert!(page_of(&h).wait_until(WAIT, |s| s.url.ends_with("#weiter")), "{:?}", page_of(&h).url());
    h.message(Message::Web(Msg::Changed));
    assert!(page_of(&h).wait_until(WAIT, |s| !red_at(s, 380.0, 300.0)), "gone with the address");

    // Esc ends marking; the mouse uses the page again.
    h.press(iced::keyboard::key::Named::Escape);
    assert!(split_of(&h).web.as_ref().unwrap().marking.is_none(), "marking ended");
    h.events(&[]);
    assert!(h.bounds_of(pane::id("mark-clear")).is_none(), "the strip went");
}

#[test]
fn a_writers_marks_go_into_the_shared_page_a_readers_dont() {
    use n0te_core::webmark::{COLOURS, MarkKind, WebMark};
    use n0te_desktop::live::{Guest, LiveEvent};
    let Some(_engine) = engine_here() else {
        return;
    };
    let url = serve();
    let mut h = notebook("pane-mark-guests");
    h.message(Message::OpenLink(LinkHit::Uri(url.clone())));
    h.events(&[]);
    assert!(page_of(&h).wait_until(WAIT, |s| s.title == "v=;y=0" && s.frame.as_ref().is_some_and(|f| !f.is_blank())));
    let nb = split_of(&h).panes[0].id.clone();
    let guest = |device: &str, write: bool| Guest { invite: "inv".into(), notebook: nb.clone(), name: device.into(), device: device.into(), write };
    h.app.guests = vec![guest("writer", true), guest("reader", false)];
    h.app.settings.web_share_ok = true;
    let line = |y: f32, done: bool| WebMark::Draw { stroke: 1, kind: MarkKind::Pen, colour: COLOURS[1], points: vec![[60.0, y], [240.0, y], [420.0, y]], done };
    let send = |h: &mut Harness, who: &str, mark: WebMark| h.message(Message::Live(LiveEvent::WebMark { notebook: nb.clone(), guest: who.into(), mark }));
    // Not shared: nothing goes in.
    send(&mut h, "writer", line(120.0, true));
    std::thread::sleep(Duration::from_millis(500));
    assert!(!red_at(&page_of(&h).state(), 380.0, 120.0), "not shared");
    click_on(&mut h, pane::id("share"));
    assert!(split_of(&h).web.as_ref().unwrap().sharing.is_some());
    // The writer's stroke (in pieces, the end last), then the reader's.
    send(&mut h, "writer", line(120.0, false));
    send(&mut h, "writer", WebMark::Draw { stroke: 1, kind: MarkKind::Pen, colour: COLOURS[1], points: vec![], done: true });
    assert!(page_of(&h).wait_until(WAIT, |s| red_at(s, 380.0, 120.0)), "the writer's mark in the page");
    send(&mut h, "reader", line(300.0, true));
    send(&mut h, "writer", WebMark::Draw { stroke: 2, kind: MarkKind::Pen, colour: COLOURS[1], points: vec![[60.0, 200.0], [420.0, 200.0]], done: true });
    assert!(page_of(&h).wait_until(WAIT, |s| red_at(s, 380.0, 200.0)), "the writer's next one");
    assert!(!red_at(&page_of(&h).state(), 380.0, 300.0), "not the reader's");
    // The writer clears its own; the owner's stay.
    click_on(&mut h, pane::id("mark"));
    click_on(&mut h, pane::id("mark-pen"));
    click_on(&mut h, pane::id("mark-colour-1"));
    let card = h.bounds_of(pane::page_id()).unwrap();
    drag(&mut h, card, (60.0, 400.0), (420.0, 400.0));
    assert!(page_of(&h).wait_until(WAIT, |s| red_at(s, 380.0, 400.0)), "the owner's");
    send(&mut h, "writer", WebMark::Clear);
    assert!(page_of(&h).wait_until(WAIT, |s| !red_at(s, 380.0, 120.0) && !red_at(s, 380.0, 200.0) && red_at(s, 380.0, 400.0)), "the writer's went, the owner's stayed");
}
