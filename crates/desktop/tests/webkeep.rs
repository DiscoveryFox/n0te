//! Package K of the browser's second round (2026-12-15): the blocker (a fixture list, never a
//! downloaded one), marks that snap to text and come back after a reload, in the platform's
//! engine (Linux: WebKitGTK) with pages from a server on 127.0.0.1 (never the internet); and in
//! the app: the ⋮ menu's switch, the pane keeping and bringing back marks.

mod harness;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

use harness::Harness;
use iced::{Point, Size};
use n0te_core::blocker::Prefs;
use n0te_core::store::Library;
use n0te_core::webmark::{self, Kept, MarkKind, WebMark};
use n0te_desktop::app::{Message, Screen};
use n0te_desktop::pages::LinkHit;
use n0te_desktop::web::pane::{self, Msg};
use n0te_desktop::web::{self, Options, Phase, WebView};
use n0te_desktop::{App, demo};

/// Serves the test pages on 127.0.0.1 for as long as the test runs.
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
                let (kind, body) = match path.as_str() {
                    "/ads" => (html, ADS_PAGE.to_string()),
                    "/n0te-ad/banner.js" => ("text/javascript", "window.adLoaded = true;".to_string()),
                    "/text" => (html, text_page("")),
                    "/moved" => (html, text_page("<p>Ein neuer Absatz ganz oben, der alles nach unten schiebt.</p>")),
                    _ => ("text/plain", "?".to_string()),
                };
                let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            });
        }
    });
    format!("http://{addr}/")
}

/// Its title says whether the ad's script ran and whether the ad's box shows.
const ADS_PAGE: &str = r#"<!doctype html><html><head><meta charset="utf-8"><title>wait</title></head>
<body style="margin:0;font:16px sans-serif"><div class="n0te-ad-box" id="box" style="height:60px;background:#f80">Werbung</div><p>Inhalt</p>
<script>window.adLoaded = false;</script><script src="/n0te-ad/banner.js"></script>
<script>setTimeout(function(){document.title='ad='+(window.adLoaded?'yes':'no')+';box='+(getComputedStyle(document.getElementById('box')).display==='none'?'hidden':'shown');},300);</script>
</body></html>"#;

/// The fixture list: a path the ad comes from, the ad's box.
const ADS: &str = "[Adblock Plus 2.0]\n/n0te-ad/*\n##.n0te-ad-box\n";

/// Big black text on white, "Licht" in a span of its own; `before` above it.
fn text_page(before: &str) -> String {
    format!(
        r#"<!doctype html><html><head><meta charset="utf-8"><title>text</title>
<style>body{{margin:0;background:#fff;color:#000;font:40px/60px sans-serif}}p{{margin:20px 40px}}img{{display:block;margin:20px 40px;width:200px;height:120px;background:#ccc}}</style></head>
<body>{before}<p>Die Photosynthese wandelt <span id="licht">Licht</span> in Energie um.</p><img id="bild" alt=""><p>Noch mehr Text hier unten.</p></body></html>"#
    )
}

/// One page engine at a time.
static ENGINE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn engine_here() -> Option<std::sync::MutexGuard<'static, ()>> {
    if cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_none() {
        eprintln!("no display: the web engine isn't tried");
        return None;
    }
    Some(ENGINE.lock().unwrap_or_else(|p| p.into_inner()))
}

const WAIT: Duration = Duration::from_secs(20);

fn opts() -> Options {
    Options { data_dir: None, width: 800, height: 600, scale: 1.0, private: false, media: false }
}

/// A script's answer as text (WebView2 hands strings over JSON-quoted).
fn js(v: &WebView, code: &str) -> String {
    let a = v.eval(code).unwrap_or_default();
    if a.starts_with('"') { serde_json::from_str::<String>(&a).unwrap_or(a) } else { a }
}

fn until(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + WAIT;
    while !f() {
        assert!(Instant::now() < end, "waited in vain: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The page box of the element with `id` (page px of the view): x, y, w, h.
fn rect_of(v: &WebView, id: &str) -> [f32; 4] {
    let a = js(v, &format!("(function(){{var r=document.getElementById('{id}').getBoundingClientRect();return JSON.stringify([r.left,r.top,r.width,r.height]);}})()"));
    let r: Vec<f32> = serde_json::from_str(&a).unwrap_or_else(|_| panic!("a box: {a:?}"));
    [r[0], r[1], r[2], r[3]]
}

/// What of the marks shows: highlights (CSS or rectangles) and strokes.
fn marks_shown(v: &WebView) -> (usize, usize) {
    let a = js(v, "(function(){var g=document.querySelector('svg[data-n0te-marks]');if(!g)return '0,0';return g.querySelectorAll('g[data-k]').length+','+g.querySelectorAll('path[data-k]').length;})()");
    let mut it = a.split(',').map(|n| n.trim().parse::<usize>().unwrap_or(0));
    (it.next().unwrap_or(0), it.next().unwrap_or(0))
}

/// A marker stroke along the middle of `r` (one piece, ended).
fn stroke_over(v: &WebView, stroke: u32, kind: MarkKind, r: [f32; 4]) {
    let y = r[1] + r[3] / 2.0;
    let points: Vec<[f32; 2]> = (0..=20).map(|i| [r[0] + 2.0 + (r[2] - 4.0) * i as f32 / 20.0, y]).collect();
    v.mark(0, &WebMark::Draw { stroke, kind, colour: webmark::COLOURS[0], points, done: true });
}

#[test]
fn the_blocker_blocks_listed_requests_hides_elements_and_stays_off_where_turned_off() {
    let Some(_engine) = engine_here() else {
        return;
    };
    let url = serve();
    web::block::use_rules(&[ADS.to_string()], &[], Prefs { ads: true, cookies: false, off: Vec::new() });
    let v = WebView::open(&format!("{url}ads"), &opts()).expect("the engine opens a page");
    // WebKitGTK compiles the rules aside (the first page starts that): then the page anew.
    until("the rules compiled", web::block_ready);
    v.reload();
    assert!(v.wait_until(WAIT, |s| s.title == "ad=no;box=hidden"), "blocked and hidden: {:?}", v.title());
    if cfg!(windows) {
        assert!(v.state().blocked.is_some_and(|n| n >= 1), "WebView2 counts: {:?}", v.state().blocked);
    }
    // "Blocker auf dieser Seite" off: everything comes.
    let mut off = Vec::new();
    n0te_core::blocker::set_off(&mut off, &url, true);
    web::block::use_rules(&[ADS.to_string()], &[], Prefs { ads: true, cookies: false, off });
    v.reload();
    assert!(v.wait_until(WAIT, |s| s.title == "ad=yes;box=shown"), "off here: {:?}", v.title());
    // On again: blocked again.
    web::block::use_rules(&[ADS.to_string()], &[], Prefs { ads: true, cookies: false, off: Vec::new() });
    v.reload();
    assert!(v.wait_until(WAIT, |s| s.title == "ad=no;box=hidden"), "on again: {:?}", v.title());
}

#[test]
fn a_marker_over_text_snaps_to_its_words_and_comes_back_after_a_reload() {
    let Some(_engine) = engine_here() else {
        return;
    };
    let url = serve();
    let v = WebView::open(&format!("{url}text"), &opts()).expect("the engine opens a page");
    assert!(v.wait_until(WAIT, |s| s.title == "text" && !s.loading && s.frame.is_some()), "{:?}", v.title());
    let word = rect_of(&v, "licht");
    assert!(word[2] > 40.0, "{word:?}");
    // A marker across the word: it snaps to it.
    stroke_over(&v, 1, MarkKind::Marker, [word[0] + 6.0, word[1], word[2] - 12.0, word[3]]);
    let job = v.finish_mark(0, 1, true, true).expect("a job: keep is on");
    let kept = job().expect("something to keep");
    let Kept::Text { q, p, s, .. } = &kept else { panic!("a highlight: {kept:?}") };
    assert_eq!(q, "Licht", "the whole word, though the stroke left its ends out");
    assert!(p.ends_with("wandelt ") && s.starts_with(" in Energie"), "{p:?} {s:?}");
    assert_eq!(marks_shown(&v), (1, 0), "a highlight, the stroke gone");
    // It shows: the word's background is yellow now (in a picture of the page soon).
    until("a yellow highlight over the word", || {
        let Some(f) = v.frame() else { return false };
        let k = f.info.scale;
        (0..word[2] as u32).step_by(2).filter_map(|dx| f.pixel(((word[0] + dx as f32) * k) as u32, ((word[1] + 4.0) * k) as u32)).any(|px| px[0] > 200 && px[1] > 180 && px[2] < 170)
    });

    // A pen stroke over the picture: kept on its element.
    let pic = rect_of(&v, "bild");
    stroke_over(&v, 2, MarkKind::Pen, [pic[0] + 20.0, pic[1] + 30.0, 100.0, 20.0]);
    let ink = v.finish_mark(0, 2, true, true).expect("a job")().expect("kept");
    let Kept::Ink { i, e, k: 1, .. } = &ink else { panic!("a stroke: {ink:?}") };
    assert!(i == "bild" && e.is_empty(), "on the picture (its id): {i:?} {e:?}");
    assert_eq!(marks_shown(&v), (1, 1));

    // Reloaded: gone; brought back: both there.
    let loads = v.state().loads;
    v.reload();
    assert!(v.wait_until(WAIT, |s| s.loads > loads && !s.loading), "loaded anew");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(marks_shown(&v), (0, 0));
    let placed = v.restore_marks(vec![kept.clone(), ink.clone()])();
    assert_eq!(placed, 2);
    assert_eq!(marks_shown(&v), (1, 1));
    // Again: the same ones, not twice.
    assert_eq!(v.restore_marks(vec![kept.clone(), ink.clone()])(), 2);
    assert_eq!(marks_shown(&v), (1, 1));

    // The page changed (a paragraph above): the highlight finds its word again.
    v.navigate(&format!("{url}moved"));
    assert!(v.wait_until(WAIT, |s| s.url.ends_with("/moved") && !s.loading));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(v.restore_marks(vec![kept])(), 1);
    let check = js(&v, "(function(){var h=CSS&&CSS.highlights;if(h&&h.size){var r=Array.from(h.values())[0];return Array.from(r)[0].toString();}var g=document.querySelector('svg[data-n0te-marks] g rect');return g?'rect':'';})()");
    assert!(check == "Licht" || check == "rect", "{check:?}");
}

// --- in the app ----------------------------------------------------------------------------------

fn notebook(tag: &str) -> (Harness, String) {
    let root = std::env::temp_dir().join(format!("n0te-webkeep-{tag}-{}-{}", std::process::id(), n0te_core::ids::new_id(9)));
    let id = demo::save_into(&Library::open(&root).unwrap());
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).expect("tiny-skia renderer");
    h.message(Message::Open(id.clone()));
    h.events(&[]);
    h.events(&[]);
    (h, id)
}

fn pane_of(h: &Harness) -> &pane::Pane {
    match &h.app.screen {
        Screen::Notebook(s) => s.web.as_ref().expect("a web pane"),
        Screen::Library => panic!("no notebook open"),
    }
}

fn page_of(h: &Harness) -> &WebView {
    pane_of(h).view.as_ref().expect("a page")
}

fn settle(h: &mut Harness, title: &str) {
    assert!(page_of(h).wait_until(WAIT, |s| s.title.starts_with(title) && !s.loading), "{:?}", page_of(h).title());
    h.message(Message::Web(Msg::Changed));
    h.events(&[]);
}

#[test]
fn the_pane_keeps_a_pages_marks_brings_them_back_and_forgets_them() {
    let Some(_engine) = engine_here() else {
        return;
    };
    let url = serve();
    let dir = std::env::temp_dir().join(format!("n0te-webkeep-marks-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    web::set_marks_dir(Some(dir.clone()));
    let (mut h, nb) = notebook("marks");
    assert!(h.app.settings.web_mark_snap && h.app.settings.web_mark_keep, "on by default");
    let page = format!("{url}text");
    h.message(Message::OpenLink(LinkHit::Uri(page.clone())));
    h.events(&[]);
    settle(&mut h, "text");
    let word = rect_of(page_of(&h), "licht");
    // Markieren: a marker stroke across the word, as the mouse draws it.
    h.message(Message::Web(Msg::Mark(true)));
    let y = word[1] + word[3] / 2.0;
    h.message(Message::Web(Msg::Draw(Phase::Down, word[0] + 4.0, y)));
    for i in 1..=10 {
        h.message(Message::Web(Msg::Draw(Phase::Move, word[0] + 4.0 + (word[2] - 8.0) * i as f32 / 10.0, y)));
    }
    h.message(Message::Web(Msg::Draw(Phase::Up, word[0] + word[2] - 4.0, y)));
    let store = web::marks_store().unwrap();
    until("the mark kept", || store.marks(&nb, &page).len() == 1);
    assert!(matches!(&store.marks(&nb, &page)[0], Kept::Text { q, .. } if q == "Licht"));
    // Loaded anew: the pane brings it back.
    let loads = page_of(&h).state().loads;
    h.message(Message::Web(Msg::Reload));
    assert!(page_of(&h).wait_until(WAIT, |s| s.loads > loads), "loaded anew");
    settle(&mut h, "text");
    until("the mark back", || marks_shown(page_of(&h)).0 == 1);
    // "Markierungen dieser Seite löschen": off the page and forgotten.
    h.message(Message::Web(Msg::ClearMarks));
    assert!(store.marks(&nb, &page).is_empty());
    until("the mark gone", || marks_shown(page_of(&h)) == (0, 0));
    // Not kept with the setting off.
    h.app.settings.web_mark_keep = false;
    h.message(Message::Web(Msg::Draw(Phase::Down, word[0] + 4.0, y)));
    h.message(Message::Web(Msg::Draw(Phase::Up, word[0] + word[2] - 4.0, y)));
    until("a highlight again", || marks_shown(page_of(&h)).0 == 1);
    std::thread::sleep(Duration::from_millis(300));
    assert!(store.marks(&nb, &page).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = Point::ORIGIN;
}

#[test]
fn the_more_menu_turns_the_blocker_off_for_the_site_and_settings_turn_it_off_everywhere() {
    let Some(_engine) = engine_here() else {
        return;
    };
    let url = serve();
    let (mut h, _) = notebook("block");
    // The app's switches reach the blocker (the lists stay the fixture's: nothing downloaded).
    web::block::use_rules(&[ADS.to_string()], &[], Prefs { ads: true, cookies: true, off: Vec::new() });
    h.message(Message::OpenLink(LinkHit::Uri(format!("{url}ads"))));
    h.events(&[]);
    until("the rules compiled", web::block_ready);
    h.message(Message::Web(Msg::Reload));
    settle(&mut h, "ad=");
    h.message(Message::Web(Msg::More(Some(iced::Rectangle::new(Point::new(1500.0, 60.0), Size::new(30.0, 30.0))))));
    h.events(&[]);
    // (Since 0.51.1 under ⋮ › "Diese Seite".)
    h.message(Message::Web(Msg::MorePage(true)));
    h.events(&[]);
    assert!(h.bounds_of(pane::id("more-block")).is_some(), "the switch in ⋮ › Diese Seite");
    h.message(Message::Web(Msg::BlockHere(false)));
    let host = n0te_core::blocker::site_of(&url);
    assert_eq!(h.app.settings.web_block_off, vec![host], "kept per host");
    assert!(web::block::active().is_some_and(|a| n0te_core::blocker::off_here(&a.prefs.off, &url)), "the engines know");
    h.message(Message::Web(Msg::BlockHere(true)));
    assert!(h.app.settings.web_block_off.is_empty());
    // Einstellungen › Browser: off everywhere.
    h.message(Message::SettingsUi(n0te_desktop::settings_ui::Msg::WebBlockAds(false)));
    h.message(Message::SettingsUi(n0te_desktop::settings_ui::Msg::WebBlockCookies(false)));
    assert!(web::block::active().is_some_and(|a| !a.prefs.ads && !a.prefs.cookies));
}

// --- the library's cards (item 30) ---------------------------------------------------------------

/// A picture of one colour, `w` × `h`, as PNG bytes.
fn png(rgb: [u8; 3], w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbImage::from_pixel(w, h, image::Rgb(rgb));
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(img).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// How many pixels of the window are close to `rgb`.
fn count(rgba: &[u8], rgb: [u8; 3]) -> usize {
    rgba.as_chunks::<4>().0.iter().filter(|p| (0..3).all(|i| (p[i] as i32 - rgb[i] as i32).abs() < 40)).count()
}

#[test]
fn the_library_cards_of_picture_pages_and_live_web_pages_show_their_pictures() {
    use n0te_core::notebook::{Background, SheetSpec};
    let root = std::env::temp_dir().join(format!("n0te-webkeep-library-{}-{}", std::process::id(), n0te_core::ids::new_id(9)));
    let lib = Library::open(&root).unwrap();
    // A page with nothing but a picture (as "Ganze Seite als Seiten" makes them): magenta.
    let nb = lib.create_notebook("Bilder").unwrap();
    let (_, sheet) = nb.add_sheet(None, 0, &SheetSpec::a4(Background::Blank)).unwrap();
    lib.save_notebook(&nb).unwrap();
    let sh = lib.load_sheet(&nb.id(), &sheet).unwrap();
    let blob = lib.put_blob(&png([255, 0, 255], 60, 80)).unwrap();
    sh.add_image(&blob, 0.0, 0.0, 595.0, 842.0).unwrap();
    lib.save_sheet(&nb.id(), &sheet, &sh).unwrap();
    // A live web page with its picture: teal.
    let web = lib.create_notebook("Web").unwrap();
    let spec = n0te_core::webpage::new_spec("https://example.org/", "tablet").unwrap();
    let (_, wsheet) = web.add_sheet(None, 0, &spec).unwrap();
    lib.save_notebook(&web).unwrap();
    let ws = lib.load_sheet(&web.id(), &wsheet).unwrap();
    let wblob = lib.put_blob(&png([0, 160, 160], 96, 60)).unwrap();
    ws.set_web_snapshot(&wblob, spec.width, spec.height).unwrap();
    lib.save_sheet(&web.id(), &wsheet, &ws).unwrap();

    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1400.0, 900.0), 1.0).expect("tiny-skia renderer");
    h.task(n0te_desktop::library::load_pictures(&h.app));
    h.events(&[]);
    let recent = &h.app.shelf.pictures.recent;
    assert_eq!(recent.len(), 2, "both pages among the recent ones");
    assert!(recent.iter().all(|r| r.pic.images.len() == 1), "with their pictures");
    let (rgba, _) = h.frame_rgba();
    assert!(count(&rgba, [255, 0, 255]) > 2000, "the picture page's card shows the picture");
    assert!(count(&rgba, [0, 160, 160]) > 2000, "the web page's card shows its picture");
    let _ = std::fs::remove_dir_all(&root);
}
