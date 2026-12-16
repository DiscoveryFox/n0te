//! From the web into the notebook with its source (pkg2 Q; web/fromweb.rs): quotes from a
//! selection, pictures in full size (with the page's cookies), link cards from the page or its
//! server, the whole page's text for the search, the "Quellen", dragging out of the page. Real
//! pages from a server on 127.0.0.1 (never the internet) in the platform's engine.

mod harness;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::Duration;

use harness::Harness;
use iced::{Point, Size};
use n0te_core::store::Library;
use n0te_desktop::app::{Message, Screen};
use n0te_desktop::pages::LinkHit;
use n0te_desktop::split::Split;
use n0te_desktop::web::WebView;
use n0te_desktop::web::fromweb::{Msg as Q, Quellen};
use n0te_desktop::web::pane::{self, Msg};
use n0te_desktop::{App, demo};

/// An 800 × 400 PNG, left half red, right half blue.
fn png() -> Vec<u8> {
    let img = image::RgbImage::from_fn(800, 400, |x, _| if x < 400 { image::Rgb([220, 20, 20]) } else { image::Rgb([20, 20, 220]) });
    let mut out = Vec::new();
    image::DynamicImage::ImageRgb8(img).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
    out
}

/// `/artikel`: a paragraph at the top, the picture (shown 200 × 100) below it, a link below that;
/// Open Graph tags. The picture only for whoever has the page's cookie. `/andere`: another page
/// with its own tags.
fn serve() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a local port");
    let addr = listener.local_addr().unwrap();
    let pic = std::sync::Arc::new(png());
    let artikel = "<!doctype html><html><head><meta charset='utf-8'><title>Artikel</title>\
        <meta property='og:title' content='Der Satz des Pythagoras'><meta property='og:description' content='Ein Satz über rechtwinklige Dreiecke.'>\
        <meta property='og:site_name' content='Mathebuch'><meta property='og:image' content='/bild.png'>\
        <style>body{margin:0;font:20px sans-serif}#t{position:absolute;top:0;left:0;margin:0;height:40px}#i{position:absolute;top:60px;left:0;width:200px;height:100px}#l{position:absolute;top:200px;left:0}</style></head>\
        <body><p id='t'>Die Hypotenuse ist die längste Seite.</p><img id='i' src='/bild.png'><a id='l' href='/andere'>Weiter lesen</a></body></html>";
    let andere = "<!doctype html><html><head><meta charset='utf-8'><title>Andere</title>\
        <meta property='og:title' content='Kathete und Hypotenuse'><meta name='description' content='Die Seiten im Dreieck.'>\
        <meta property='og:image' content='http://ADDR/bild.png'></head><body>Andere Seite</body></html>"
        .replace("ADDR", &addr.to_string());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { continue };
            let (pic, andere) = (pic.clone(), andere.clone());
            std::thread::spawn(move || {
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
                let cookie = req.lines().any(|l| l.to_ascii_lowercase().starts_with("cookie:") && l.contains("s=7"));
                let (status, head, body): (&str, String, Vec<u8>) = match path.as_str() {
                    "/artikel" => ("200 OK", "Content-Type: text/html; charset=utf-8\r\nSet-Cookie: s=7; Path=/\r\n".into(), artikel.as_bytes().to_vec()),
                    "/andere" => ("200 OK", "Content-Type: text/html; charset=utf-8\r\n".into(), andere.into_bytes()),
                    // The engine itself sends the cookie; so does n0te when it downloads.
                    "/bild.png" if cookie || !req.contains("n0te") => ("200 OK", "Content-Type: image/png\r\n".into(), pic.to_vec()),
                    "/bild.png" => ("403 Forbidden", "Content-Type: text/plain\r\n".into(), b"no".to_vec()),
                    _ => ("404 Not Found", "Content-Type: text/plain\r\n".into(), b"?".to_vec()),
                };
                let _ = write!(s, "HTTP/1.1 {status}\r\n{head}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = s.write_all(&body);
            });
        }
    });
    format!("http://{addr}/")
}

static ENGINE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn engine_here() -> Option<std::sync::MutexGuard<'static, ()>> {
    if cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_none() {
        eprintln!("no display: the web engine isn't tried");
        return None;
    }
    Some(ENGINE.lock().unwrap_or_else(|p| p.into_inner()))
}

const WAIT: Duration = Duration::from_secs(20);

fn notebook(tag: &str) -> (Harness, std::path::PathBuf) {
    let root = std::env::temp_dir().join(format!("n0te-fromweb-{tag}-{}-{}", std::process::id(), n0te_core::ids::new_id(9)));
    let id = demo::save_into(&Library::open(&root).unwrap());
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).expect("tiny-skia renderer");
    h.message(Message::Open(id));
    h.events(&[]);
    (h, root)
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

/// The article open beside the notebook, loaded and drawn.
fn open_article(h: &mut Harness, url: &str) {
    h.message(Message::OpenLink(LinkHit::Uri(format!("{url}artikel"))));
    assert!(page_of(h).wait_until(WAIT, |s| !s.loading && s.title == "Artikel" && s.frame.as_ref().is_some_and(|f| !f.is_blank())), "{:?}", page_of(h).state().title);
    h.events(&[]);
}

/// Runs `js` in the page shown; its answer.
fn run(h: &Harness, js: &str) -> String {
    page_of(h).script_job(js.to_string(), std::time::Duration::from_secs(15))().unwrap_or_default()
}

/// Every sheet of the notebook beside, as stored.
fn sheets(h: &Harness, root: &std::path::Path) -> Vec<n0te_core::sheet::Sheet> {
    assert!(n0te_desktop::saver::flush());
    let o = &split_of(h).panes[0];
    let lib = Library::open(root).unwrap();
    o.nb.sheet_order().iter().filter_map(|s| lib.load_sheet(&o.id, s).ok()).collect()
}

fn wait_picture_loaded(h: &Harness) {
    let deadline = std::time::Instant::now() + WAIT;
    while run(h, "(function(){var i=document.getElementById('i');return JSON.stringify(i.complete&&i.naturalWidth);})()").trim_matches('"') != "800" {
        assert!(std::time::Instant::now() < deadline, "the picture never loaded");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn selected_text_goes_in_as_a_quote_with_its_source() {
    let Some(_engine) = engine_here() else { return };
    let url = serve();
    let (mut h, root) = notebook("quote");
    open_article(&mut h, &url);
    // Nothing selected (a finger can't select here): held or right-clicked, the paragraph is offered.
    h.message(Message::Web(Msg::Q(Q::Context(30.0, 20.0))));
    h.events(&[]);
    let what = split_of(&h).web.as_ref().unwrap().q.menu.clone().expect("the menu").1;
    assert_eq!(what.paragraph.trim(), "Die Hypotenuse ist die längste Seite.");
    assert!(h.bounds_of(pane::id("q-paragraph")).is_some(), "Absatz als Zitat in the menu");
    h.message(Message::Web(Msg::Q(Q::CloseMenu)));
    // Select the paragraph; the mouse comes up: the chip "Ins Notizbuch" at its end.
    run(&h, "(function(){var s=getSelection();s.removeAllRanges();var r=document.createRange();r.selectNodeContents(document.getElementById('t'));s.addRange(r);return '1';})()");
    h.message(Message::Web(Msg::Q(Q::Released)));
    h.events(&[]);
    let chip = split_of(&h).web.as_ref().unwrap().q.chip.clone().expect("the chip");
    assert_eq!(chip.1.trim(), "Die Hypotenuse ist die längste Seite.");
    assert!(h.bounds_of(pane::id("q-chip")).is_some(), "the chip shows");
    // A right click on it: n0te's menu offers the quote.
    h.message(Message::Web(Msg::Q(Q::Context(30.0, 20.0))));
    h.events(&[]);
    assert!(h.bounds_of(pane::id("q-quote")).is_some(), "Zitat ins Notizbuch in the menu");
    h.message(Message::Web(Msg::Q(Q::Quote(chip.1.clone(), None))));
    let all = sheets(&h, &root);
    let (sheet, tb) = all.iter().flat_map(|s| s.text_boxes().into_iter().map(move |t| (s, t))).find(|(_, t)| t.text.contains("Hypotenuse")).expect("the quote on a page");
    assert_eq!(tb.text, "> „Die Hypotenuse ist die längste Seite.“");
    let src = sheet.source_of(&tb.id).expect("its source");
    assert_eq!((src.title.as_str(), src.url.as_str()), ("Artikel", format!("{url}artikel").as_str()));
    assert_eq!(src.day.len(), 10);
    assert!(sheet.source_lines().iter().any(|l| l.id == tb.id), "with its line under it");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_picture_comes_in_full_size_with_the_pages_cookies_and_its_source() {
    let Some(_engine) = engine_here() else { return };
    let url = serve();
    let (mut h, root) = notebook("picture");
    open_article(&mut h, &url);
    wait_picture_loaded(&h);
    h.message(Message::Web(Msg::Q(Q::Context(100.0, 110.0))));
    h.events(&[]);
    let what = split_of(&h).web.as_ref().unwrap().q.menu.clone().expect("the menu").1;
    let img = what.image.clone().expect("a picture there");
    assert_eq!((img.w, img.h), (800, 400));
    assert!(h.bounds_of(pane::id("q-picture")).is_some());
    h.message(Message::Web(Msg::Q(Q::Picture(img, Some((100.0, 110.0)), None))));
    let lib = Library::open(&root).unwrap();
    let all = sheets(&h, &root);
    let (sheet, pic) = all.iter().flat_map(|s| s.images().into_iter().map(move |i| (s, i))).find(|(s, i)| s.source_of(&i.id).is_some()).unwrap_or_else(|| panic!("the picture: {:?}", h.app.status));
    let stored = image::load_from_memory(&lib.blob(&pic.blob).unwrap()).unwrap();
    assert_eq!((stored.width(), stored.height()), (800, 400), "the picture itself, not a screenshot of it");
    assert!((pic.w / pic.h - 2.0).abs() < 0.01);
    assert_eq!(sheet.source_of(&pic.id).unwrap().url, format!("{url}artikel"));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn links_become_cards_from_the_page_or_its_server_or_plain_links() {
    let Some(_engine) = engine_here() else { return };
    let url = serve();
    let (mut h, root) = notebook("card");
    open_article(&mut h, &url);
    // "In die Notizen › Link": the page shown, its words from its DOM, its picture.
    h.message(Message::Web(Msg::LinkToNotes));
    // A link on the page (right click): from its own server.
    h.message(Message::Web(Msg::Q(Q::Context(20.0, 212.0))));
    h.events(&[]);
    let link = split_of(&h).web.as_ref().unwrap().q.menu.clone().expect("the menu").1.link.expect("a link there");
    assert_eq!(link, format!("{url}andere"));
    assert!(h.bounds_of(pane::id("q-card")).is_some());
    h.message(Message::Web(Msg::Q(Q::Card(link, None))));
    let all = sheets(&h, &root);
    let cards: Vec<n0te_core::sheet::Card> = all.iter().flat_map(|s| s.cards()).collect();
    assert_eq!(cards.len(), 2, "{:?}", h.app.status);
    let here = cards.iter().find(|c| c.info.url.ends_with("/artikel")).expect("the page's card");
    assert_eq!((here.info.title.as_str(), here.info.site.as_str(), here.info.description.as_str()), ("Der Satz des Pythagoras", "Mathebuch", "Ein Satz über rechtwinklige Dreiecke."));
    assert!(here.info.has_picture(), "its picture");
    let other = cards.iter().find(|c| c.info.url.ends_with("/andere")).expect("the link's card");
    assert_eq!((other.info.title.as_str(), other.info.description.as_str()), ("Kathete und Hypotenuse", "Die Seiten im Dreieck."));
    assert!(other.info.has_picture());
    // Drawn as cards (pictures to look at: N0TE_FROMWEB_SHOT=dir).
    if let Some(dir) = std::env::var_os("N0TE_FROMWEB_SHOT") {
        h.events(&[]);
        h.pictures_settle();
        h.screenshot(std::path::Path::new(&dir).join("cards.png"));
    }
    // A web address pasted onto the page: a card too.
    h.message(Message::Web(Msg::Q(Q::Pasted(Some(format!(" {url}andere "))))));
    assert_eq!(sheets(&h, &root).iter().map(|s| s.cards().len()).sum::<usize>(), 3);
    // Cards off: the plain link, its source kept (no line under it).
    h.app.settings.web_cards = false;
    h.message(Message::Web(Msg::LinkToNotes));
    let all = sheets(&h, &root);
    let plain = all.iter().flat_map(|s| s.text_boxes().into_iter().map(move |t| (s, t))).find(|(s, t)| t.text.contains("/artikel") && !s.is_card(&t.id)).expect("the plain link");
    assert!(plain.0.source_of(&plain.1.id).is_some() && plain.0.source_lines().iter().all(|l| l.id != plain.1.id));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn the_whole_pages_text_is_found_and_the_quellen_list_it() {
    let Some(_engine) = engine_here() else { return };
    let url = serve();
    let (mut h, root) = notebook("whole");
    open_article(&mut h, &url);
    let before = split_of(&h).panes[0].nb.sheet_order();
    h.message(Message::Web(Msg::Into(n0te_desktop::web::into::Msg::Open)));
    h.message(Message::Web(Msg::Into(n0te_desktop::web::into::Msg::Take)));
    let nb = split_of(&h).panes[0].id.clone();
    let new: Vec<String> = split_of(&h).panes[0].nb.sheet_order().into_iter().filter(|s| !before.contains(s)).collect();
    assert_eq!(new.len(), 1, "{:?}", h.app.status);
    assert!(n0te_desktop::saver::flush());
    let lib = Library::open(&root).unwrap();
    let page = lib.load_sheet(&nb, &new[0]).unwrap();
    assert_eq!(page.page_source().map(|s| s.title), Some("Artikel".into()));
    let hits = page.search("hypotenuse längste", 595.0);
    assert_eq!(hits.len(), 1, "the web page's text: {:?}", page.web_lines());
    assert_eq!(hits[0].kind, n0te_core::search::HitKind::Web);
    assert!(hits[0].y0 > 30.0 && hits[0].y0 < 120.0, "about where it shows on the page: {:?}", hits[0]);
    // The "Quellen" (in Exportieren & teilen): the page once; as a page at the end.
    h.message(Message::Quellen(Quellen::Open));
    h.events(&[]);
    let list = h.app.quellen.clone().expect("the dialog");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].source.url, format!("{url}artikel"));
    assert!(h.bounds_of(pane::id("quellen-page")).is_some());
    h.message(Message::Quellen(Quellen::AsPage));
    assert!(h.app.quellen.is_none());
    let last = split_of(&h).panes[0].nb.sheet_order().last().cloned().unwrap();
    assert!(n0te_desktop::saver::flush());
    let text = Library::open(&root).unwrap().load_sheet(&nb, &last).unwrap().page_text();
    assert!(text.starts_with("# Quellen\n\n1. Artikel — ["), "{text}");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_picture_dragged_out_of_the_page_lands_where_it_is_dropped() {
    let Some(_engine) = engine_here() else { return };
    let url = serve();
    let (mut h, root) = notebook("drag");
    open_article(&mut h, &url);
    wait_picture_loaded(&h);
    let card = h.bounds_of(pane::page_id()).expect("the page card");
    assert!(card.width > 0.0, "the page card is laid out");
    // The notebook is on the left: pressed on the picture, out of the page, over the notebook.
    let over = Point::new(300.0, 400.0);
    assert!(over.x < card.x);
    h.message(Message::Web(Msg::Q(Q::DragOut(100.0, 110.0, false, over))));
    let d = split_of(&h).web.as_ref().unwrap().q.drag.clone().expect("dragging");
    assert!(d.what.as_ref().is_some_and(|w| w.image.is_some()), "a picture: {d:?}");
    h.events(&[]);
    h.message(Message::Web(Msg::Q(Q::DragDrop(over))));
    let all = sheets(&h, &root);
    let pic = all.iter().flat_map(|s| s.images().into_iter().map(move |i| (s, i))).find(|(s, i)| s.source_of(&i.id).is_some()).map(|(_, i)| i).unwrap_or_else(|| panic!("dropped: {:?}", h.app.status));
    // Centred on the drop point (page points under it).
    let o = &split_of(&h).panes[0];
    let at = o.camera.to_page(iced::Rectangle::new(o.camera.origin, o.camera.viewport), over);
    let page = o.pages.sheet_at(at.x, at.y).unwrap();
    let (cx, cy) = (pic.x + pic.w / 2.0 + page.rect.x0, pic.y + pic.h / 2.0 + page.rect.y0);
    assert!((cx - at.x).abs() < 30.0 && (cy - at.y).abs() < 30.0, "at the drop point: {:?} vs {at:?}", (cx, cy));
    // Dropped back onto the page itself: nothing.
    let count = |h: &Harness| sheets(h, &root).iter().map(|s| s.images().len()).sum::<usize>();
    let before = count(&h);
    h.message(Message::Web(Msg::Q(Q::DragOut(100.0, 110.0, false, over))));
    h.message(Message::Web(Msg::Q(Q::DragDrop(Point::new(card.x + 50.0, card.y + 50.0)))));
    assert_eq!(count(&h), before);
    assert!(split_of(&h).web.as_ref().unwrap().q.drag.is_none());
    let _ = std::fs::remove_dir_all(root);
}
