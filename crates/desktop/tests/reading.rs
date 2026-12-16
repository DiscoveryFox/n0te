//! Reading in the web pane (pkg2 R of the browser round 2): the reader view on Readability,
//! reading aloud, looking up — in the platform's engine (Linux: WebKitGTK) with fixture pages
//! from a server on 127.0.0.1 (a news article, a Wikipedia-like article, a blog with a side bar,
//! a page of tables and code, a shop page that isn't an article), never the internet: lookups
//! get a stand-in for Wikipedia, reading aloud a silent voice.

mod harness;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::Duration;

use harness::Harness;
use iced::{Point, Rectangle, Size};
use n0te_core::reader;
use n0te_core::store::Library;
use n0te_desktop::app::{Message, Screen};
use n0te_desktop::pages::LinkHit;
use n0te_desktop::split::Split;
use n0te_desktop::web::pane::{self, Msg};
use n0te_desktop::web::reading::{self, Msg as R};
use n0te_desktop::web::{Options, WebView};
use n0te_desktop::{App, demo};

/// A 2 × 2 PNG.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x02, 0x08, 0x02, 0x00, 0x00, 0x00, 0xfd, 0xd4, 0x9a, 0x73, 0x00, 0x00, 0x00, 0x10, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63,
    0xf8, 0xcf, 0xc0, 0x00, 0x44, 0x0c, 0x10, 0x0a, 0x00, 0x1f, 0xee, 0x03, 0xfd, 0x8b, 0x5f, 0x14, 0xd4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

fn para(topic: &str, n: usize) -> String {
    (0..n)
        .map(|i| format!("<p>Absatz {i} über {topic}. Hier steht ein langer, ruhiger Satz mit vielen Wörtern, der erklärt, warum {topic} wichtig ist und wie Menschen damit im Alltag umgehen. Dann folgt noch ein zweiter Satz, damit der Absatz lang genug für einen richtigen Artikel ist. Und ein dritter Satz schließt ihn ab.</p>"))
        .collect()
}

fn news() -> String {
    format!(
        r#"<!doctype html><html lang="de"><head><meta charset="utf-8"><title>Die Katze im Haus | Tagblatt</title>
<meta name="author" content="Anna Autorin"><meta property="og:site_name" content="Tagblatt"><meta property="og:image" content="/img.png">
<style>body{{font:16px sans-serif}} nav a{{margin:4px}}</style></head><body>
<nav><a href="/">Start</a> <a href="/politik">Politik</a> <a href="/sport">Sport</a> <a href="/kultur">Kultur</a></nav>
<aside class="sidebar ad">Werbung: Kaufen Sie jetzt! Sonderangebot nur heute.</aside>
<article><h1>Die Katze im Haus</h1><p class="byline">Von Anna Autorin</p>
{}<figure><img src="/img.png" width="400" height="300" alt="Eine Katze"><figcaption>Die Katze am Fenster.</figcaption></figure>{}
<script>document.title = document.title;</script></article>
<footer style="padding-bottom:1500px">© Tagblatt · Impressum · Datenschutz</footer></body></html>"#,
        para("Katzen", 3),
        para("Häuser", 3)
    )
}

fn wiki() -> String {
    format!(
        r#"<!doctype html><html lang="de"><head><meta charset="utf-8"><title>Rust (Programmiersprache) – Wikipedia</title></head><body>
<div id="mw-navigation"><a href="/wiki/Hauptseite">Hauptseite</a></div>
<div id="content"><h1 id="firstHeading">Rust (Programmiersprache)</h1><div id="bodyContent">
<table class="infobox"><tr><th>Paradigmen</th><td>imperativ, funktional</td></tr><tr><th>Erscheinungsjahr</th><td>2010</td></tr></table>
{}<h2>Geschichte</h2>{}<p>Die Formel <span class="mwe-math-element"><img class="mwe-math-fallback-image-inline" src="/img.png" style="vertical-align: -0.8ex; width:5ex; height:2ex" alt="a^2"></span> steht im Text.</p>
<h2>Einzelnachweise</h2><ol class="references"><li>Quelle eins</li><li>Quelle zwei</li></ol></div></div></body></html>"#,
        para("Rust", 2),
        para("Mozilla", 2)
    )
}

fn blog() -> String {
    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><title>My trip to the sea</title></head><body>
<div class="sidebar"><h3>Archive</h3><ul><li><a href="/a">January</a></li><li><a href="/b">February</a></li><li><a href="/c">March</a></li></ul></div>
<div class="post"><h2>My trip to the sea</h2><div class="entry-content">{}</div></div>
<div class="comments"><h3>Comments</h3><p>Nice!</p></div></body></html>"#,
        (0..4).map(|i| format!("<p>Day {i} at the sea. The water was cold but the sun was warm, and we walked along the beach for hours while the gulls were crying above us. In the evening we ate fish and watched the waves until it was dark.</p>")).collect::<String>()
    )
}

fn tables() -> String {
    format!(
        r#"<!doctype html><html lang="de"><head><meta charset="utf-8"><title>Messwerte und Code</title></head><body><main><article><h1>Messwerte und Code</h1>{}
<table><caption>Messungen</caption><thead><tr><th>Ort</th><th>Wert</th></tr></thead><tbody><tr><td>Berg</td><td>12</td></tr><tr><td colspan="2">Tal 7</td></tr></tbody></table>
<pre><code>fn main() {{ println!("&lt;hallo&gt;"); }}</code></pre>{}</article></main></body></html>"#,
        para("Messungen", 2),
        para("Programme", 2)
    )
}

const SHOP: &str = r#"<!doctype html><html><head><meta charset="utf-8"><title>Shop</title></head><body>
<nav><a href="/">Start</a><a href="/cart">Warenkorb</a></nav><h1>Angebote</h1>
<div class="grid"><div>Tasse 5 €</div><div>Teller 7 €</div><div>Löffel 2 €</div></div>
<form><input name="user"><input type="password" name="pw"><button>Anmelden</button></form></body></html>"#;

/// Serves the fixture pages on 127.0.0.1 for as long as the test runs.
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
                let html = "text/html; charset=utf-8";
                let (kind, body): (&str, Vec<u8>) = match path.as_str() {
                    "/news" => (html, news().into_bytes()),
                    "/wiki" => (html, wiki().into_bytes()),
                    "/blog" => (html, blog().into_bytes()),
                    "/tables" => (html, tables().into_bytes()),
                    "/shop" => (html, SHOP.as_bytes().to_vec()),
                    "/img.png" => ("image/png", PNG.to_vec()),
                    _ => (html, b"<html><head><title>other</title></head><body>other</body></html>".to_vec()),
                };
                let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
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

fn open(url: &str) -> WebView {
    let v = WebView::open(url, &Options { data_dir: None, width: 800, height: 700, scale: 1.0, private: false, media: false }).expect("the engine opens a page");
    assert!(v.wait_until(WAIT, |s| !s.loading && s.finished >= 1), "{url}: {:?}", v.state().title);
    v
}

fn check(v: &WebView) -> reader::Check {
    reader::parse_check(&v.ask(reader::check_script()).expect("an answer")).expect("a check")
}

/// Whether `ok` comes true within [`WAIT`] (asked again and again; not inside `wait_until`, which
/// holds the page's state while it asks: a script's answer needs that state too).
fn eventually(ok: impl Fn() -> bool) -> bool {
    let end = std::time::Instant::now() + WAIT;
    while std::time::Instant::now() < end {
        if ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

/// A script's answer as text.
fn ask(v: &WebView, js: &str) -> String {
    match v.ask(js.to_string()) {
        Ok(a) => reader::answer_text(&a),
        Err(e) => panic!("{js}: {e} ({:?})", v.state().title),
    }
}

#[test]
fn only_article_pages_offer_the_reader_view() {
    let Some(_engine) = engine_here() else { return };
    let url = serve();
    for (path, readable, lang) in [("news", true, "de"), ("wiki", true, "de"), ("blog", true, "en"), ("tables", true, "de"), ("shop", false, "")] {
        let v = open(&format!("{url}{path}"));
        let c = check(&v);
        assert_eq!(c.readable, readable, "{path}: {c:?}");
        assert!(!c.reader, "{path}");
        assert_eq!(c.lang, lang, "{path}");
    }
}

#[test]
fn the_reader_page_is_clean_shows_the_article_and_the_page_comes_back() {
    let Some(_engine) = engine_here() else { return };
    let url = serve();
    for path in ["news", "wiki", "blog", "tables"] {
        let v = open(&format!("{url}{path}"));
        // Scrolled down a bit: back comes back there.
        let a = reader::parse_article(&v.ask(reader::extract_script()).expect("an answer")).unwrap_or_else(|| panic!("{path}: an article"));
        assert!(a.words > 100, "{path}: {}", a.words);
        assert!(!a.content.contains("<script") && !a.content.contains("<form") && !a.content.contains("<nav"), "{path}");
        match path {
            "news" => {
                assert!(a.title.starts_with("Die Katze im Haus"), "{:?}", a.title);
                assert!(a.byline.contains("Anna Autorin"), "{:?}", a.byline);
                assert!(a.content.contains("<figcaption>Die Katze am Fenster.</figcaption>") && a.content.contains("<img"), "{}", a.content);
                assert!(!a.content.contains("Werbung") && !a.content.contains("Impressum") && !a.content.contains("Politik"), "no side bar, footer, navigation");
            }
            "wiki" => {
                // (Readability takes inline styles off; a formula picture keeps its own size.)
                assert!(a.content.contains("<h2>Geschichte</h2>") && a.content.contains("alt=\"a^2\""), "headings and the formula picture: {}", a.content);
            }
            "blog" => assert!(!a.content.contains("February"), "no archive in the side bar"),
            "tables" => assert!(a.content.contains("<caption>Messungen</caption>") && a.content.contains("colspan=\"2\"") && a.content.contains("<pre><code>") && a.content.contains("&lt;hallo&gt;"), "{}", a.content),
            _ => {}
        }
        let loads = v.state().finished;
        let html = reader::page(&a, &reader::Look::default(), &reader::Paper::default(), false, None);
        v.show_html(html, a.url.clone());
        assert!(v.wait_until(WAIT, |s| !s.loading && s.finished > loads), "{path}: the reader page loads");
        let c = check(&v);
        assert!(c.reader && !c.readable, "{path}: {c:?}");
        // Title, paragraphs, pictures from the article's server (the base works); no scripts.
        let shown = ask(&v, "JSON.stringify([document.querySelector('h1.n0te-title').textContent, document.querySelectorAll('article.n0te-body p').length, document.scripts.length, Array.from(document.images).filter(function(i){return i.complete&&i.naturalWidth>0;}).length])");
        let shown: (String, usize, usize, usize) = serde_json::from_str(&shown).unwrap_or_else(|e| panic!("{path}: {shown}: {e}"));
        assert!(!shown.0.is_empty() && shown.1 >= 3 && shown.2 == 0, "{path}: {shown:?}");
        // "Ganze Seite als Seiten" measures the reader page as any other (the whole article).
        let m = n0te_core::webnotes::Measure::parse(&v.ask(n0te_core::webnotes::MEASURE_JS.to_string()).expect("an answer")).expect("measured");
        assert!(m.doc_h > 300.0, "{path}: {m:?}");
        if path == "news" {
            assert!(eventually(|| ask(&v, "String(Array.from(document.images).filter(function(i){return i.complete&&i.naturalWidth>0;}).length)") != "0"), "the picture loads through the base");
            // Its look changes in place.
            v.run_script(reader::look_script(&reader::Look { theme: reader::Theme::Sepia, ..reader::Look::default() }));
            assert!(eventually(|| ask(&v, "document.documentElement.getAttribute('data-theme')") == "sepia"));
        }
        // The article's page again (WebKitGTK puts the reader page in its place in the history:
        // the app loads it again, see the app's test).
        let loads = v.state().finished;
        assert!(v.navigate(&a.url));
        assert!(v.wait_until(WAIT, |s| !s.loading && s.loads > loads), "{path}: the page again");
        let c = check(&v);
        assert!(c.readable && !c.reader, "{path}: back to the page: {c:?}");
    }
}

// --- in the app ----------------------------------------------------------------------------------

fn notebook(tag: &str) -> Harness {
    let root = std::env::temp_dir().join(format!("n0te-reading-{tag}-{}-{}", std::process::id(), n0te_core::ids::new_id(9)));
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

fn pane_of(h: &Harness) -> &pane::Pane {
    split_of(h).web.as_ref().expect("a web pane")
}

fn page_of(h: &Harness) -> &WebView {
    pane_of(h).view.as_ref().expect("a page")
}

fn middle(r: Rectangle) -> Point {
    Point::new(r.x + r.width / 2.0, r.y + r.height / 2.0)
}

fn click_on(h: &mut Harness, id: iced::widget::Id) {
    let r = h.bounds_of(id.clone()).unwrap_or_else(|| panic!("{id:?} on screen"));
    h.click(middle(r));
}

/// Waits until the page shown finished `loads` loads at least, then lets the app look (the
/// check whether it has an article runs then).
fn settle(h: &mut Harness, loads: u64) {
    assert!(page_of(h).wait_until(WAIT, |s| !s.loading && s.loads >= loads), "{:?}", page_of(h).state().title);
    h.message(Message::Web(Msg::Changed));
    h.events(&[]);
}

fn count_notes(h: &Harness) -> usize {
    let id = split_of(h).panes[0].id.clone();
    let nb = h.app.lib.load_notebook(&id).unwrap();
    nb.sheet_order().iter().map(|s| h.app.lib.load_sheet(&id, s).map(|sh| sh.text_boxes().len()).unwrap_or(0)).sum()
}

#[test]
fn the_book_shows_on_articles_opens_the_reader_and_brings_the_page_back() {
    let Some(_engine) = engine_here() else { return };
    let url = serve();
    let mut h = notebook("book");
    h.app.web_start = format!("{url}shop");
    h.message(Message::OpenLink(LinkHit::Uri(format!("{url}shop"))));
    h.events(&[]);
    settle(&mut h, 1);
    assert!(!page_of(&h).reading().readable && h.bounds_of(pane::id("reader")).is_none(), "no book on a shop");
    h.message(Message::Web(Msg::GoTo(format!("{url}news"))));
    settle(&mut h, 2);
    // Scrolled down a bit: leaving the reader page comes back there.
    assert_eq!(ask(page_of(&h), "window.scrollTo(0,200);String(Math.round(window.scrollY))"), "200");
    assert!(page_of(&h).reading().readable, "{:?}", page_of(&h).reading());
    assert!(h.bounds_of(pane::id("reader-look")).is_none());
    click_on(&mut h, pane::id("reader"));
    settle(&mut h, 3);
    let r = page_of(&h).reading();
    assert!(r.reader && r.article.ends_with("/news"), "{r:?}");
    assert!(pane_of(&h).url().ends_with("/news"), "the bar shows the article's address");
    // "Aa": sepia, bigger: kept in the settings, the page follows in place.
    click_on(&mut h, pane::id("reader-look"));
    assert!(pane_of(&h).reading.look_menu.is_some());
    click_on(&mut h, pane::id("look-theme-sepia"));
    click_on(&mut h, pane::id("look-bigger"));
    assert_eq!(h.app.settings.web_reader_look, "5 serif normal sepia");
    assert!(eventually(|| ask(page_of(&h), "document.documentElement.getAttribute('data-theme')+' '+document.documentElement.style.getPropertyValue('--size')") == "sepia 20px"));
    h.message(Message::Web(Msg::Read(R::LookMenu(None))));
    // Ctrl+Alt+R (the book again): the page as it was.
    h.message(Message::Web(Msg::Shortcut(pane::Shortcut::Reader)));
    settle(&mut h, 4);
    let r = page_of(&h).reading();
    assert!(!r.reader && r.readable, "{r:?}");
    assert!(page_of(&h).title().contains("Tagblatt") && pane_of(&h).url().ends_with("/news"), "{}", page_of(&h).title());
    assert!(eventually(|| ask(page_of(&h), "String(Math.round(window.scrollY))") == "200"), "where it was: {}", ask(page_of(&h), "String(window.scrollY)"));
}

#[test]
fn reading_aloud_marks_each_sentence_and_stops_with_the_tab() {
    let Some(_engine) = engine_here() else { return };
    reading::pretend_silent_voice(true);
    let url = serve();
    let mut h = notebook("say");
    h.message(Message::OpenLink(LinkHit::Uri(format!("{url}tables"))));
    h.events(&[]);
    settle(&mut h, 1);
    // ⋮ → Vorlesen.
    click_on(&mut h, pane::id("more"));
    click_on(&mut h, pane::id("more-say"));
    let n = pane_of(&h).reading.speaking.as_ref().map(|s| s.sentences.len()).expect("reading aloud");
    assert!(n > 10, "{n} sentences");
    assert!(h.bounds_of(pane::id("say-strip")).is_some());
    let marked = || "String(document.querySelectorAll('div[data-n0te-say-hl] div').length)";
    assert!(eventually(|| ask(page_of(&h), marked()) != "0"), "the first sentence is marked");
    // A sentence passes by itself (the silent voice); next, back, pause.
    std::thread::sleep(Duration::from_millis(300));
    h.message(Message::Web(Msg::Read(R::Tick)));
    assert_eq!(pane_of(&h).reading.speaking.as_ref().unwrap().at, 1);
    click_on(&mut h, pane::id("say-next"));
    assert_eq!(pane_of(&h).reading.speaking.as_ref().unwrap().at, 2);
    click_on(&mut h, pane::id("say-prev"));
    assert_eq!(pane_of(&h).reading.speaking.as_ref().unwrap().at, 1);
    click_on(&mut h, pane::id("say-pause"));
    assert!(!pane_of(&h).reading.speaking.as_ref().unwrap().playing);
    click_on(&mut h, pane::id("say-speed"));
    assert_eq!(h.app.settings.web_say_speed, 1.25);
    click_on(&mut h, pane::id("say-play"));
    assert!(pane_of(&h).reading.speaking.as_ref().unwrap().playing);
    // Another tab: it stops.
    h.message(Message::Web(Msg::NewTab));
    assert!(pane_of(&h).reading.speaking.is_none());
    h.message(Message::Web(Msg::ShowTab(0)));
    assert!(eventually(|| ask(page_of(&h), marked()) == "0"), "the mark went");
    reading::pretend_silent_voice(false);
}

fn fake_wikipedia(url: &str) -> Option<String> {
    url.starts_with("https://de.wikipedia.org/").then(|| {
        r#"{"query":{"pages":[{"title":"Katze","description":"Haustier","extract":"Die Katze ist ein Raubtier.","fullurl":"https://de.wikipedia.org/wiki/Katze"}]}}"#.to_string()
    })
}

#[test]
fn a_selection_offers_looking_up_and_reading_it_aloud() {
    let Some(_engine) = engine_here() else { return };
    reading::pretend_fetch(Some(fake_wikipedia));
    reading::pretend_silent_voice(true);
    let url = serve();
    let mut h = notebook("lookup");
    h.message(Message::OpenLink(LinkHit::Uri(format!("{url}news"))));
    h.events(&[]);
    settle(&mut h, 1);
    let before = count_notes(&h);
    // A word selected on the page (as a double click would), then the mouse let go.
    let select = "(function(){var p=document.querySelector('article h1');var r=document.createRange();r.setStart(p.firstChild,4);r.setEnd(p.firstChild,9);var s=getSelection();s.removeAllRanges();s.addRange(r);return String(s);})()";
    assert_eq!(ask(page_of(&h), select), "Katze");
    h.message(Message::Web(Msg::Read(R::Released)));
    h.events(&[]);
    assert_eq!(pane_of(&h).reading.selection.as_ref().map(|s| s.text.as_str()), Some("Katze"));
    assert!(h.bounds_of(pane::id("sel-lookup")).is_some() && h.bounds_of(pane::id("sel-say")).is_some());
    click_on(&mut h, pane::id("sel-lookup"));
    let card = pane_of(&h).reading.card.as_ref().expect("the card");
    let found = card.found.as_ref().expect("found");
    assert_eq!(found.summary.as_ref().map(|s| s.title.as_str()), Some("Katze"));
    assert!(h.bounds_of(pane::id("card-note")).is_some() && h.bounds_of(pane::id("card-open")).is_some());
    click_on(&mut h, pane::id("card-note"));
    assert_eq!(count_notes(&h), before + 1, "{:?}", h.app.status);
    assert!(pane_of(&h).reading.card.is_none());
    // The selection read aloud: only its sentence.
    assert_eq!(ask(page_of(&h), select), "Katze");
    h.message(Message::Web(Msg::Read(R::Released)));
    h.events(&[]);
    click_on(&mut h, pane::id("sel-say"));
    let s = pane_of(&h).reading.speaking.as_ref().expect("reading aloud");
    assert_eq!(s.sentences.len(), 1);
    assert_eq!(s.sentences[0].text, "Katze");
    // Looking up switched off: it doesn't ask.
    h.message(Message::Web(Msg::Read(R::Hush)));
    h.message(Message::Web(Msg::Read(R::Set(reading::Set::Lookup(false)))));
    assert!(!h.app.settings.web_lookup);
    reading::pretend_fetch(None);
    reading::pretend_silent_voice(false);
}
