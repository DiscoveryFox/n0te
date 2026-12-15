//! Into the notebook from the web pane (web/into.rs): the whole page as picture pages, and a
//! PDF the page leads to downloaded by n0te and handed to the import dialog. Real pages from a
//! server on 127.0.0.1 (never the internet) in the platform's engine (on Linux WebKitGTK).

mod harness;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::time::Duration;

use harness::Harness;
use iced::Size;
use n0te_core::store::Library;
use n0te_core::webnotes::{self, Format};
use n0te_desktop::app::{Message, Screen};
use n0te_desktop::importer::To;
use n0te_desktop::pages::LinkHit;
use n0te_desktop::split::Split;
use n0te_desktop::web::WebView;
use n0te_desktop::web::into::Msg as Into;
use n0te_desktop::web::pane::{self, Msg};
use n0te_desktop::{App, demo};

/// The bands of the long page, top to bottom (500 px each): red, green, blue, yellow, magenta, cyan.
const BANDS: [[u8; 3]; 6] = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 0], [255, 0, 255], [0, 255, 255]];

/// A page 3000 px long of coloured bands, a black bar fixed at its top (it must show once), a
/// cookie for the PDF; the PDF only for whoever has that cookie (n0te downloads with the page's).
fn serve() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a local port");
    let addr = listener.local_addr().unwrap();
    let pdf = Arc::new(harness::chapters_pdf());
    let bands: String = BANDS.iter().map(|c| format!("<div style='height:500px;background:rgb({},{},{})'></div>", c[0], c[1], c[2])).collect();
    let long = format!(
        "<!doctype html><html><head><meta charset='utf-8'><title>Lang y=0</title><style>body{{margin:0}}#bar{{position:fixed;top:0;left:0;right:0;height:40px;background:#000}}</style></head><body><div id='bar'></div>{bands}<script>addEventListener('scroll',()=>document.title='Lang y='+Math.round(scrollY))</script></body></html>"
    );
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { continue };
            let (pdf, long) = (pdf.clone(), long.clone());
            std::thread::spawn(move || {
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
                let cookie = req.lines().any(|l| l.to_ascii_lowercase().starts_with("cookie:") && l.contains("s=42"));
                let (status, head, body): (&str, String, Vec<u8>) = match path.as_str() {
                    "/long" => ("200 OK", "Content-Type: text/html; charset=utf-8\r\nSet-Cookie: s=42; Path=/\r\n".into(), long.into_bytes()),
                    "/Folien%2003.pdf" if cookie => ("200 OK", "Content-Type: application/pdf\r\n".into(), pdf.to_vec()),
                    "/Folien%2003.pdf" => ("403 Forbidden", "Content-Type: text/plain\r\n".into(), b"no".to_vec()),
                    _ => ("404 Not Found", "Content-Type: text/plain\r\n".into(), b"?".to_vec()),
                };
                let _ = write!(s, "HTTP/1.1 {status}\r\n{head}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = s.write_all(&body);
            });
        }
    });
    format!("http://{addr}/")
}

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

const WAIT: Duration = Duration::from_secs(20);

/// The demo notebook open in a 1600 × 900 window.
fn notebook(tag: &str) -> (Harness, std::path::PathBuf) {
    let root = std::env::temp_dir().join(format!("n0te-webinto-{tag}-{}-{}", std::process::id(), n0te_core::ids::new_id(9)));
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

/// Which band a colour is (None: none of them, e.g. the black bar).
fn band_of(p: [u8; 3]) -> Option<usize> {
    BANDS.iter().position(|b| b.iter().zip(p).all(|(c, v)| (*c as i32 - v as i32).abs() < 60))
}

#[test]
fn the_whole_page_goes_into_the_notebook_as_pages_cut_at_the_format_in_order() {
    let Some(_engine) = engine_here() else {
        return;
    };
    let url = serve();
    let (mut h, root) = notebook("whole");
    h.message(Message::OpenLink(LinkHit::Uri(format!("{url}long"))));
    assert!(page_of(&h).wait_until(WAIT, |s| s.title == "Lang y=0" && s.frame.as_ref().is_some_and(|f| !f.is_blank())), "{:?}", page_of(&h).state().title);
    let nb = split_of(&h).panes[0].id.clone();
    let before = split_of(&h).panes[0].nb.sheet_order();
    // The camera menu has it; it opens the dialog: A4 hoch, no lines, after the page in view.
    h.message(Message::Web(Msg::Tools(Some(iced::Rectangle::new(iced::Point::new(1200.0, 60.0), Size::new(40.0, 40.0))))));
    h.events(&[]);
    assert!(h.bounds_of(pane::id("whole")).is_some(), "Ganze Seite als Seiten in the menu");
    h.message(Message::Web(Msg::Into(Into::Open)));
    let d = split_of(&h).web.as_ref().unwrap().into.dialog.clone().expect("the dialog");
    assert_eq!((d.format, d.paper), (Format::A4, n0te_core::notebook::Background::Blank));
    h.events(&[]);
    assert!(h.bounds_of(pane::id("whole-go")).is_some() && h.bounds_of(pane::id("whole-format-lang")).is_some());
    // Pictures to look at (N0TE_WEBINTO_SHOT=dir).
    if let Some(dir) = std::env::var_os("N0TE_WEBINTO_SHOT") {
        h.screenshot(std::path::Path::new(&dir).join("whole-dialog.png"));
    }
    // Einfügen: photographed (the page scrolls through), cut, stored, inserted, shown.
    h.message(Message::Web(Msg::Into(Into::Take)));
    let p = split_of(&h).web.as_ref().unwrap();
    assert!(p.into.busy.is_none() && p.into.dialog.is_none(), "done: {:?}", h.app.status);
    let after = split_of(&h).panes[0].nb.sheet_order();
    let new: Vec<String> = after.iter().filter(|s| !before.contains(s)).cloned().collect();
    // The card is about 780 px wide: an A4 page holds about 1100 px of it, so 3 pages.
    assert!((2..=4).contains(&new.len()), "{} new pages: {:?}", new.len(), h.app.status);
    assert!(h.app.status.as_deref().is_some_and(|s| s.contains("Seiten eingefügt")), "{:?}", h.app.status);
    if let Some(dir) = std::env::var_os("N0TE_WEBINTO_SHOT") {
        h.events(&[]);
        h.pictures_settle();
        h.screenshot(std::path::Path::new(&dir).join("whole-pages.png"));
    }
    // The pages follow each other; their pictures show the bands in order, the bar once.
    let lib = Library::open(&root).unwrap();
    let mut seen: Vec<Option<usize>> = Vec::new();
    for (i, sheet) in new.iter().enumerate() {
        let sh = lib.load_sheet(&nb, sheet).unwrap();
        let spec = split_of(&h).panes[0].nb.sheet_specs()[sheet].clone();
        assert_eq!((spec.width, spec.height), (595.0, 842.0));
        if i == 0 {
            assert!(sh.text_boxes().iter().any(|t| t.text.contains("/long")), "the address on the first page: {:?}", sh.text_boxes());
        }
        for img in sh.images() {
            let jpeg = lib.blob(&img.blob).unwrap();
            let pic = image::load_from_memory(&jpeg).unwrap().to_rgb8();
            for y in (0..pic.height()).step_by(10) {
                let px = pic.get_pixel(pic.width() / 2, y).0;
                let b = band_of(px);
                if seen.last() != Some(&b) {
                    seen.push(b);
                }
            }
        }
    }
    let bands: Vec<usize> = seen.iter().flatten().copied().collect();
    let mut order = bands.clone();
    order.dedup();
    assert_eq!(order, vec![0, 1, 2, 3, 4, 5], "every band, in order, once: {seen:?}");
    assert_eq!(seen.iter().filter(|b| b.is_none()).count(), 1, "the fixed bar only once (and nothing else): {seen:?}");
    // The page is back as it was: at the top, its bar showing again.
    assert!(
        page_of(&h).wait_until(WAIT, |s| s.title == "Lang y=0" && s.frame.as_ref().and_then(|f| f.pixel(20, 10)).is_some_and(|p| p[0] < 40 && p[1] < 40 && p[2] < 40)),
        "restored: {:?}",
        page_of(&h).state().title
    );
    // One step of the page undo takes them all back.
    assert!(split_of(&h).panes[0].nb.undo().unwrap());
    assert_eq!(split_of(&h).panes[0].nb.sheet_order(), before);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_pdf_the_page_leads_to_is_asked_about_downloaded_with_its_cookies_and_imported() {
    let Some(_engine) = engine_here() else {
        return;
    };
    let url = serve();
    let (mut h, root) = notebook("pdf");
    let downloads = root.join("Downloads");
    h.app.export_dir = downloads.clone();
    // The page sets the cookie the PDF needs.
    h.message(Message::OpenLink(LinkHit::Uri(format!("{url}long"))));
    assert!(page_of(&h).wait_until(WAIT, |s| s.title == "Lang y=0" && !s.loading), "{:?}", page_of(&h).state().title);
    let pdf = format!("{url}Folien%2003.pdf");
    assert!(page_of(&h).navigate(&pdf));
    assert!(page_of(&h).wait_until(WAIT, |s| s.outside.iter().any(|o| o.pdf && o.url == pdf)), "{:?}", page_of(&h).state().outside);
    h.message(Message::Web(Msg::Changed));
    let p = split_of(&h).web.as_ref().unwrap();
    assert_eq!(p.into.pdf.as_deref(), Some(pdf.as_str()), "asked about, not handed to the browser");
    assert!(p.asks.is_empty());
    h.events(&[]);
    for what in ["pdf-into", "pdf-download", "pdf-no"] {
        assert!(h.bounds_of(pane::id(what)).is_some(), "{what}");
    }
    if let Some(dir) = std::env::var_os("N0TE_WEBINTO_SHOT") {
        h.screenshot(std::path::Path::new(&dir).join("pdf-question.png"));
    }
    // Abbrechen: gone. Asked again: "Ins Notizbuch einfügen" downloads it (with the page's
    // cookie: else the server says no) and opens the import dialog with it, for this notebook.
    h.message(Message::Web(Msg::Into(Into::PdfNo)));
    assert!(split_of(&h).web.as_ref().unwrap().into.pdf.is_none());
    assert!(page_of(&h).navigate(&pdf));
    assert!(page_of(&h).wait_until(WAIT, |s| s.outside.iter().any(|o| o.pdf)), "{:?}", page_of(&h).state().outside);
    h.message(Message::Web(Msg::Changed));
    h.message(Message::Web(Msg::Into(Into::PdfInto)));
    let inc = h.app.incoming.clone().unwrap_or_else(|| panic!("the import dialog: {:?}", h.app.status));
    let file = &inc.files[0].path;
    assert_eq!(file, &downloads.join("Folien 03.pdf"));
    assert!(std::fs::read(file).unwrap().starts_with(b"%PDF-"));
    assert_eq!(inc.to, To::Append(split_of(&h).panes[0].id.clone()), "into the notebook open");
    assert!(split_of(&h).web.as_ref().unwrap().into.busy.is_none());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_pdf_that_fails_to_download_says_why() {
    // Not a web address, a server that says no: a German reason, no file left behind.
    let dir = std::env::temp_dir().join(format!("n0te-webinto-fail-{}", std::process::id()));
    let (p, s) = (std::sync::atomic::AtomicU32::new(0), std::sync::atomic::AtomicBool::new(false));
    let e = n0te_desktop::web::into::fetch_pdf("file:///etc/passwd", "", "", &dir, &p, &s).unwrap_err();
    assert!(e.contains("Keine Webadresse"), "{e}");
    let url = serve();
    let e = n0te_desktop::web::into::fetch_pdf(&format!("{url}Folien%2003.pdf"), "", "", &dir, &p, &s).unwrap_err();
    assert!(e.contains("403"), "without the cookie: {e}");
    let e = n0te_desktop::web::into::fetch_pdf(&format!("{url}long"), "", "", &dir, &p, &s).unwrap_err();
    assert_eq!(e, "Das ist kein PDF");
    assert!(std::fs::read_dir(&dir).map(|d| d.count()).unwrap_or(0) == 0, "nothing left behind");
    let _ = std::fs::remove_dir_all(dir);
    assert_eq!(webnotes::pdf_name(&format!("{url}Folien%2003.pdf"), ""), "Folien 03");
}
