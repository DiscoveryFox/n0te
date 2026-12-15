//! Live web pages as pages of the notebook (webpages.rs): a page from a server on 127.0.0.1
//! (never the internet) made from "+" and from the web pane, running on its page (its pictures
//! drawn there), the mouse and fingers using it, the pen writing on it, full screen, its address
//! changed, its picture kept, turned into a picture for good; only a few run at once.
//! This test binary runs the app as n0te Tablet (pen events; the mouse and fingers use a web page
//! there as in n0te Laptop).

mod harness;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

use harness::Harness;
use iced::{Point, Rectangle, Size};
use n0te_core::layout::Placed;
use n0te_core::store::Library;
use n0te_desktop::app::{Message, Screen};
use n0te_desktop::tablet::pen::{PenEvent, Phase, Sample};
use n0te_desktop::webpages::{self, Msg};
use n0te_desktop::{App, Mode, demo};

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
                let body = match path.as_str() {
                    "/" => PAGE.to_string(),
                    "/two" => "<html><head><title>Zwei</title></head><body style='background:#c33;height:3000px'>zwei</body></html>".to_string(),
                    _ => "?".to_string(),
                };
                let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            });
        }
    });
    format!("http://{addr}/")
}

/// Blue page (a desktop layout: its own width), a field at (40..340, 100..140) CSS px; the
/// title tells what the page saw: the field's text and how far it is scrolled.
const PAGE: &str = r#"<!doctype html><html><head><meta charset="utf-8"><title>v=;y=0</title>
<style>body{margin:0;background:#3366cc;height:3000px;font:16px sans-serif}
input{position:absolute;left:40px;top:100px;width:300px;height:40px;font-size:20px}</style></head>
<body><input id="i"><script>
const i = document.getElementById('i');
const show = () => document.title = 'v=' + i.value + ';y=' + Math.round(scrollY);
i.addEventListener('input', show); addEventListener('scroll', show);
</script></body></html>"#;

/// One page engine at a time: several starting at once take longer than the tests wait on a
/// small Windows runner (WebView2), and fail now and then.
static ENGINE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Whether this machine can show pages here (a display on Linux); while the guard is held, no
/// other test of this file runs an engine.
fn engine_here() -> Option<std::sync::MutexGuard<'static, ()>> {
    if cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_none() {
        eprintln!("no display: the web engine isn't tried");
        return None;
    }
    Some(ENGINE.lock().unwrap_or_else(|p| p.into_inner()))
}

const WAIT: Duration = Duration::from_secs(25);

fn opened(tag: &str) -> Harness {
    assert!(n0te_desktop::set_mode(Mode::Tablet));
    let root = std::env::temp_dir().join(format!("n0te-webpage-{tag}-{}-{}", std::process::id(), n0te_core::ids::new_id(9)));
    let id = demo::save_into(&Library::open(&root).unwrap());
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1400.0, 900.0), 1.0).expect("tiny-skia renderer");
    h.message(Message::Open(id));
    h.events(&[]);
    h.events(&[]);
    // The outline floats over the pages' left side: out of the way of the clicks.
    if open(&h).sidebar {
        h.message(Message::ToggleSidebar);
        h.events(&[]);
    }
    h
}

fn open(h: &Harness) -> &n0te_desktop::app::Open {
    match &h.app.screen {
        Screen::Notebook(o) => o,
        Screen::Library => panic!("no notebook open"),
    }
}

/// The notebook's web pages.
fn web_pages(h: &Harness) -> Vec<Placed> {
    open(h).pages.pages.iter().map(|p| p.placed.clone()).filter(|p| p.spec.is_web()).collect()
}

/// Where a page lies on the screen.
fn on_screen(h: &Harness, p: &Placed) -> Rectangle {
    let o = open(h);
    let cam = o.camera;
    let view = Rectangle::new(cam.origin, cam.viewport);
    let a = cam.to_screen(view, p.rect.x0, p.rect.y0);
    let b = cam.to_screen(view, p.rect.x1, p.rect.y1);
    Rectangle::new(a, Size::new(b.x - a.x, b.y - a.y))
}

/// The window point of CSS point (x, y) of web page `p` (laid out 1280 CSS px wide).
fn css_point(h: &Harness, p: &Placed, x: f32, y: f32) -> Point {
    let r = on_screen(h, p);
    let (cw, ch) = n0te_core::webpage::viewport(p.spec.width, p.spec.height);
    Point::new(r.x + x / cw as f32 * r.width, r.y + y / ch as f32 * r.height)
}

/// Waits (the engines' news going through the app) until `done`.
fn wait(h: &mut Harness, what: &str, mut done: impl FnMut(&mut Harness) -> bool) {
    let end = Instant::now() + WAIT;
    while !done(h) {
        assert!(Instant::now() < end, "waited for {what}");
        std::thread::sleep(Duration::from_millis(50));
        h.message(Message::WebPage(Msg::Changed));
    }
}

fn state(h: &Harness, sheet: &str) -> n0te_desktop::web::State {
    open(h).pages.webs.state(sheet).expect("the page runs")
}

fn pixel(rgba: &[u8], w: f32, x: f32, y: f32) -> [u8; 4] {
    let i = ((y as usize) * (w as usize) + x as usize) * 4;
    [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
}

/// A pen stroke (the real pen's events) from `a` to `b`.
fn pen_stroke(h: &mut Harness, a: Point, b: Point) {
    let s = |p: Point, t: u32| Sample { x: p.x, y: p.y, pressure: 0.5, tilt: (0.0, 0.0), t_ms: t };
    let ev = |phase, samples: Vec<Sample>| Message::Pen(PenEvent { phase, samples, eraser: false, barrel: false, button2: false, real: true });
    h.message(ev(Phase::Down, vec![s(a, 1000)]));
    h.message(ev(Phase::Move, (1..=12).map(|i| s(Point::new(a.x + (b.x - a.x) * i as f32 / 12.0, a.y + (b.y - a.y) * i as f32 / 12.0), 1000 + i * 12)).collect()));
    h.message(ev(Phase::Up, vec![s(b, 1200)]));
}

/// The picture kept of web page `sheet` (stored), once the page settled.
fn wait_snapshot(h: &mut Harness, nb: &str, sheet: &str) -> n0te_core::sheet::ImageObj {
    let end = Instant::now() + WAIT;
    loop {
        h.message(Message::WebPage(Msg::Tick));
        assert!(n0te_desktop::saver::flush(), "pages stored");
        if let Some(i) = h.app.lib.load_sheet(nb, sheet).unwrap().web_snapshot() {
            return i;
        }
        assert!(Instant::now() < end, "a picture of the page kept");
        std::thread::sleep(Duration::from_millis(300));
    }
}

#[test]
fn a_web_page_from_plus_runs_on_its_page_takes_mouse_and_keys_the_pen_writes_and_its_picture_is_kept() {
    let Some(_engine) = engine_here() else {
        return;
    };
    let url = serve();
    let mut h = opened("plus");
    let nb = open(&h).id.clone();
    let pages = open(&h).pages.pages.len();
    // "+" → Webseite: an address and the format.
    h.message(Message::WebPage(Msg::New));
    assert!(h.app.webpages.dialog.is_some(), "the dialog");
    h.events(&[]);
    assert!(h.bounds_of(webpages::id("address")).is_some() && h.bounds_of(webpages::id("format-laptop")).is_some(), "address and formats");
    h.message(Message::WebPage(Msg::Typed(url.clone())));
    h.message(Message::WebPage(Msg::Format("laptop")));
    h.message(Message::WebPage(Msg::Insert));
    assert!(h.app.webpages.dialog.is_none());
    assert_eq!(open(&h).pages.pages.len(), pages + 1, "a page more");
    let web = web_pages(&h);
    assert_eq!(web.len(), 1);
    let p = web[0].clone();
    assert_eq!((p.spec.width, p.spec.height, p.spec.web.as_deref()), (960.0, 540.0, Some(url.as_str())));
    // Shown whole, and running.
    let r = on_screen(&h, &p);
    assert!(r.x >= 0.0 && r.y >= 0.0 && r.x + r.width <= 1400.0 && r.y + r.height <= 900.0, "in view: {r:?}");
    assert!(open(&h).pages.webs.is_live(&p.sheet_id), "it runs");
    wait(&mut h, "the page's picture", |h| state(h, &p.sheet_id).title == "v=;y=0" && state(h, &p.sheet_id).frame.is_some_and(|f| !f.is_blank()));
    let f = state(&h, &p.sheet_id).frame.unwrap();
    let (fw, fh) = f.info.page_size();
    assert!((fw - 1280.0).abs() < 2.0 && (fh - 720.0).abs() < 2.0, "laid out at its CSS size: {:?}", f.info);

    // Its picture on its page (blue where the page has nothing else).
    let (rgba, _) = h.frame_rgba();
    let at = css_point(&h, &p, 900.0, 400.0);
    let px = pixel(&rgba, 1400.0, at.x, at.y);
    assert!(px[2] > 150 && px[0] < 100, "the page's blue on the notebook page: {px:?} at {at:?}");
    if let Some(path) = std::env::var_os("N0TE_WEBPAGE_SHOT") {
        h.screenshot(path);
    }
    // Its bar above it, all of it in view (the page shown whole below it).
    let bar = h.bounds_of(webpages::id("full")).expect("the bar");
    let r = on_screen(&h, &p);
    assert!(bar.y >= open(&h).camera.origin.y && bar.y + bar.height <= r.y + 1.0, "the bar above the page, in view: {bar:?} over {r:?}");
    // (The pen taps it, as a finger would: no ink there.)
    for what in ["back", "forward", "reload", "full", "more"] {
        let b = h.bounds_of(webpages::id(what)).unwrap_or_else(|| panic!("{what} on the page's bar"));
        let mid = Point::new(b.x + b.width / 2.0, b.y + b.height / 2.0);
        assert!(!h.app.ink_areas().iter().any(|a| a.contains(mid)), "{what}: the pen doesn't write there");
    }

    // The mouse uses the page: a click into the field, typing.
    h.click(css_point(&h, &p, 150.0, 120.0));
    assert_eq!(open(&h).pages.webs.focus().as_deref(), Some(p.sheet_id.as_str()), "the page has the keyboard");
    h.type_text("Hallo");
    wait(&mut h, "typing into the field", |h| state(h, &p.sheet_id).title == "v=Hallo;y=0");
    // The wheel over it scrolls the page, not the notebook.
    let cam = open(&h).camera;
    h.scroll(css_point(&h, &p, 700.0, 400.0), 0.0, -120.0);
    wait(&mut h, "scrolling the page", |h| state(h, &p.sheet_id).title.starts_with("v=Hallo;y=") && !state(h, &p.sheet_id).title.ends_with("y=0"));
    assert_eq!(open(&h).camera, cam, "the notebook stayed");
    // A finger drag scrolls it too (back to the top).
    let a = css_point(&h, &p, 700.0, 200.0);
    h.finger_down(1, a);
    h.finger_move(1, Point::new(a.x, a.y + 40.0));
    h.finger_move(1, Point::new(a.x, a.y + 300.0));
    h.finger_up(1, Point::new(a.x, a.y + 300.0));
    wait(&mut h, "a finger scrolling the page", |h| state(h, &p.sheet_id).title.ends_with("y=0"));
    assert_eq!(open(&h).camera, cam, "the notebook stayed");
    // A finger on the desk above it (clear of its bar and of the "+" beside the row): the
    // keyboard is the notebook's again.
    let r = on_screen(&h, &p);
    h.tap(Point::new(r.x + 20.0, r.y - 20.0));
    assert!(open(&h).pages.webs.focus().is_none());
    assert_eq!(open(&h).camera, cam, "the notebook stayed");

    // The pen writes on the page (the ink belongs to the page; the page doesn't see it).
    let ink = |h: &Harness| {
        assert!(n0te_desktop::saver::flush());
        h.app.lib.load_sheet(&nb, &p.sheet_id).unwrap().strokes().len()
    };
    let before = ink(&h);
    let (a, b) = (css_point(&h, &p, 400.0, 500.0), css_point(&h, &p, 800.0, 560.0));
    pen_stroke(&mut h, a, b);
    assert_eq!(web_pages(&h).len(), 1, "no page more");
    assert_eq!(ink(&h), before + 1, "a stroke on the web page: {:?}", h.app.status);
    std::thread::sleep(Duration::from_millis(300));
    assert!(state(&h, &p.sheet_id).title.starts_with("v=Hallo;"), "the page took nothing of it: {}", state(&h, &p.sheet_id).title);

    // Its picture is kept in the notebook (a JPEG, the page's size).
    let snap = wait_snapshot(&mut h, &nb, &p.sheet_id);
    assert_eq!((snap.w, snap.h), (960.0, 540.0));
    let jpeg = std::fs::read(h.app.lib.blob_path(&snap.blob).unwrap()).unwrap();
    assert_eq!(&jpeg[..2], &[0xFF, 0xD8], "a JPEG");
    assert!(h.app.lib.image_blobs(&nb).contains(&snap.blob), "synced with the notebook's pictures");

    // Full screen: the page fills the pane, still live; back where it was.
    let cam = open(&h).camera;
    h.message(Message::WebPage(Msg::Full(p.sheet_id.clone(), true)));
    assert!(open(&h).pages.board.as_ref().is_some_and(|b| b.sheet_id == p.sheet_id));
    let full = on_screen(&h, &p);
    let view = open(&h).camera.viewport;
    assert!(full.width >= view.width - 20.0 || full.height >= view.height - 60.0, "fills the view: {full:?} in {view:?}");
    assert!(open(&h).pages.webs.is_live(&p.sheet_id));
    h.events(&[]);
    assert!(h.bounds_of(webpages::id("full")).is_some(), "its bar, to go back");
    h.click(css_point(&h, &p, 150.0, 120.0));
    h.type_text("!");
    wait(&mut h, "typing full screen", |h| state(h, &p.sheet_id).title.starts_with("v=Hallo!;"));
    h.message(Message::WebPage(Msg::Full(p.sheet_id.clone(), false)));
    assert!(open(&h).pages.board.is_none());
    assert_eq!(open(&h).camera, cam, "back where it was");
}

#[test]
fn a_page_from_the_web_pane_moves_elsewhere_and_becomes_a_picture() {
    let Some(_engine) = engine_here() else {
        return;
    };
    let url = serve();
    let mut h = opened("pane");
    let nb = open(&h).id.clone();
    h.app.web_start = url.clone();
    h.message(Message::Web(n0te_desktop::web::pane::Msg::Start));
    let shows = |h: &Harness| match &h.app.screen {
        Screen::Notebook(s) => s.web.as_ref().and_then(|w| w.view.as_ref().ok()).is_some_and(|v| v.title() == "v=;y=0"),
        Screen::Library => false,
    };
    let end = Instant::now() + WAIT;
    while !shows(&h) {
        assert!(Instant::now() < end, "the pane's page");
        std::thread::sleep(Duration::from_millis(50));
        h.message(Message::Web(n0te_desktop::web::pane::Msg::Changed));
    }
    // "In die Notizen" → "Als Live-Seite einfügen": the pane's page, the format picked.
    h.message(Message::Web(n0te_desktop::web::pane::Msg::Tools(Some(Rectangle::new(Point::new(1300.0, 40.0), Size::new(38.0, 38.0))))));
    h.events(&[]);
    assert!(h.bounds_of(n0te_desktop::web::pane::id("live-page")).is_some(), "the item in the menu");
    h.message(Message::WebPage(Msg::FromPane));
    assert_eq!(h.app.webpages.dialog.as_ref().map(|d| d.typed.clone()), Some(url.clone()));
    h.message(Message::WebPage(Msg::Insert));
    let p = web_pages(&h).pop().expect("a web page");
    assert_eq!((p.spec.width, p.spec.height), (960.0, 600.0), "the tablet's format unless another is picked");
    wait(&mut h, "it runs", |h| open(h).pages.webs.state(&p.sheet_id).is_some_and(|s| s.title == "v=;y=0"));

    // "Adresse ändern": another page and format; it goes there.
    h.message(Message::WebPage(Msg::Address(p.node.clone(), p.sheet_id.clone())));
    assert!(h.app.webpages.dialog.as_ref().is_some_and(|d| d.typed == url && d.format == "tablet" && d.page.is_some()));
    h.message(Message::WebPage(Msg::Typed(format!("{url}two"))));
    h.message(Message::WebPage(Msg::Format("a4")));
    h.message(Message::WebPage(Msg::Insert));
    let q = web_pages(&h).into_iter().find(|q| q.sheet_id == p.sheet_id).unwrap();
    assert_eq!((q.spec.width, q.spec.height, q.spec.web.clone()), (595.0, 842.0, Some(format!("{url}two"))));
    wait(&mut h, "the new address", |h| open(h).pages.webs.state(&q.sheet_id).is_some_and(|s| s.title == "Zwei" && !s.loading));
    assert_eq!(open(&h).pages.webs.css(&q.sheet_id), Some((1000, 1415)), "laid out anew for A4");

    // "Als Bild festhalten": an ordinary page with the page's picture on it.
    wait_snapshot(&mut h, &nb, &q.sheet_id);
    h.message(Message::WebPage(Msg::Freeze(q.node.clone(), q.sheet_id.clone())));
    assert!(web_pages(&h).is_empty(), "no web page any more");
    assert!(!open(&h).pages.webs.is_live(&q.sheet_id));
    assert!(n0te_desktop::saver::flush());
    let s = h.app.lib.load_sheet(&nb, &q.sheet_id).unwrap();
    assert!(s.web_snapshot().is_none());
    assert!(s.images().iter().any(|i| (i.w, i.h) == (595.0, 842.0)), "the picture, as big as the page");
}

#[test]
fn only_a_few_web_pages_run_at_once_the_nearest_to_the_view() {
    // Without an engine (as on a computer without one): the pages are tried all the same.
    n0te_desktop::web::pretend_missing(Some("kein Browser"));
    let mut h = opened("few");
    for _ in 0..5 {
        h.message(Message::WebPage(Msg::New));
        h.message(Message::WebPage(Msg::Typed("https://example.org/".into())));
        h.message(Message::WebPage(Msg::Format("laptop")));
        h.message(Message::WebPage(Msg::Insert));
    }
    let web = web_pages(&h);
    assert_eq!(web.len(), 5);
    let running = |h: &Harness| web_pages(h).iter().filter(|p| open(h).pages.webs.state(&p.sheet_id).is_some() || open(h).pages.webs.css(&p.sheet_id).is_some()).count();
    h.message(Message::WebPage(Msg::Tick));
    assert!(running(&h) <= n0te_core::webpage::MAX_LIVE, "at most {} at once: {}", n0te_core::webpage::MAX_LIVE, running(&h));
    assert!(running(&h) >= 1, "the one in view at least");
    // Far away from all of them: none.
    let first = web.iter().map(|p| p.rect.y0).fold(f32::INFINITY, f32::min);
    match &mut h.app.screen {
        Screen::Notebook(s) => {
            let o = &mut ***s;
            o.camera.y = first - 20000.0;
        }
        Screen::Library => unreachable!(),
    }
    h.message(Message::WebPage(Msg::Tick));
    assert_eq!(running(&h), 0, "nothing runs out of view");
    n0te_desktop::web::pretend_missing(None);
}
