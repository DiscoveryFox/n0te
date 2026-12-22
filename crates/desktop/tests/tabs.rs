//! pkg2 T of the browser round 2 (0.51): the notebook's own tabs, tabs closed lately, private
//! tabs, Schnellzugriff, downloads into the Downloads folder and "Aus n0te" for a page's file
//! field — in the platform's engine (Linux: WebKitGTK) with pages from 127.0.0.1, never the
//! internet.

mod harness;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::Duration;

use harness::Harness;
use iced::{Point, Rectangle, Size};
use n0te_core::quick::Scope;
use n0te_core::store::Library;
use n0te_desktop::app::{Message, Screen};
use n0te_desktop::split::Split;
use n0te_desktop::web::pane::{self, Msg};
use n0te_desktop::web::{Button, Mods, Phase, WebInput, WebView, files, tabbing};
use n0te_desktop::{App, demo};

/// Serves the test pages on 127.0.0.1 for as long as the test runs.
fn serve() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a local port");
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { continue };
            std::thread::spawn(move || {
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
                let html = "text/html; charset=utf-8";
                let (kind, extra, body): (&str, &str, Vec<u8>) = match path.as_str() {
                    "/" => (html, "", b"<html><head><title>Eins</title></head><body><p>eins</p></body></html>".to_vec()),
                    "/two" => (html, "", b"<html><head><title>Zwei</title></head><body>zwei</body></html>".to_vec()),
                    "/blank" => (html, "", BLANK.as_bytes().to_vec()),
                    "/upload" => (html, "", UPLOAD.as_bytes().to_vec()),
                    "/get" => ("application/zip", "Content-Disposition: attachment; filename=\"Blatt 3.zip\"\r\n", b"PK\x03\x04 n0te test".to_vec()),
                    _ => ("text/plain", "", b"?".to_vec()),
                };
                let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = s.write_all(&body);
            });
        }
    });
    format!("http://{addr}/")
}

/// A link that opens a new window, and a link to a download.
const BLANK: &str = r#"<!doctype html><html><head><title>blank</title></head><body style="margin:0">
<a id="b" href="/two" target="_blank" style="display:block;width:300px;height:60px;background:#cfc">neu</a>
<a id="d" href="/get" style="display:block;width:300px;height:60px;background:#ccf">laden</a></body></html>"#;

/// Moodle's hand-in as far as it matters: a file field; what it got shows in the title.
const UPLOAD: &str = r#"<!doctype html><html><head><title>upload</title></head><body style="margin:0">
<input id="f" type="file" accept=".pdf,application/pdf" style="position:absolute;left:0;top:0;width:400px;height:80px">
<script>document.getElementById('f').addEventListener('change',async e=>{const f=e.target.files[0];const b=new Uint8Array(await f.arrayBuffer());
document.title='got:'+f.name+':'+String.fromCharCode(...b.slice(0,5));});</script></body></html>"#;

static ENGINE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn engine_here() -> Option<std::sync::MutexGuard<'static, ()>> {
    if cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_none() {
        eprintln!("no display: the web engine isn't tried");
        return None;
    }
    Some(ENGINE.lock().unwrap_or_else(|p| p.into_inner()))
}

const WAIT: Duration = Duration::from_secs(20);

fn notebook(tag: &str) -> Harness {
    let root = std::env::temp_dir().join(format!("n0te-tabs-{tag}-{}-{}", std::process::id(), n0te_core::ids::new_id(9)));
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

/// Waits for the page shown to have `title` (and a picture), then lets the app look.
fn settle(h: &mut Harness, title: &str) {
    assert!(page_of(h).wait_until(WAIT, |s| s.title.starts_with(title) && !s.loading && s.frame.as_ref().is_some_and(|f| !f.is_blank())), "{:?}", page_of(h).title());
    h.message(Message::Web(Msg::Changed));
    h.events(&[]);
}

/// The owner's click into the page at (`x`, `y`) page px.
fn click_page(h: &Harness, x: f32, y: f32) {
    let v = page_of(h);
    v.input(WebInput::Pointer { phase: Phase::Down, x, y, button: Button::Left, mods: Mods::NONE });
    v.input(WebInput::Pointer { phase: Phase::Up, x, y, button: Button::Left, mods: Mods::NONE });
}

fn t(m: tabbing::Msg) -> Message {
    Message::Web(Msg::Tabs(m))
}

#[test]
fn the_notebooks_own_tabs_come_back_and_closed_tabs_reopen() {
    let Some(_engine) = engine_here() else { return };
    let url = serve();
    let mut h = notebook("own");
    h.app.web_start = url.clone();
    let nb = split_of(&h).panes[0].id.clone();
    h.message(Message::Web(Msg::Start));
    h.message(Message::Web(Msg::Edit(false)));
    settle(&mut h, "Eins");
    h.message(Message::Web(Msg::NewTab));
    h.message(Message::Web(Msg::Typed(format!("{url}two"))));
    h.message(Message::Web(Msg::Go));
    settle(&mut h, "Zwei");
    // ⋮ → "Tab ins Notizbuch": the tab is the notebook's, after the general one, kept with it.
    click_on(&mut h, pane::id("more"));
    click_on(&mut h, pane::id("more-page"));
    click_on(&mut h, pane::id("more-move-tab"));
    let p = pane_of(&h);
    assert!(p.nb && (0..p.tab_count()).map(|i| tabbing::tab_nb(p, i)).eq([false, true]));
    h.message(Message::Web(Msg::Changed));
    let kept = n0te_core::webtabs::tabs_of(&h.app.settings.web_nb_tabs, &nb).expect("the notebook's tabs kept");
    assert_eq!((kept.urls.clone(), kept.shown), (vec![format!("{url}two")], Some(0)));
    // The strip names the notebook before its tabs.
    assert!(h.bounds_of(pane::id("strip-notebook")).is_some());
    // Closed: both remembered; "+ → Browser" brings the notebook's tab back (no restore set).
    h.message(Message::Web(Msg::Close));
    assert_eq!(h.app.browse.closed.len(), 2);
    h.message(Message::Web(Msg::Start));
    let p = pane_of(&h);
    assert_eq!((p.tab_count(), p.nb, p.tab_url(0)), (1, true, format!("{url}two")));
    // Ctrl+Shift+T in the overview's list: the general page closed before comes back as a tab.
    h.message(t(tabbing::Msg::Overview(true)));
    h.events(&[]);
    assert!(h.bounds_of(pane::id("overview-card-0")).is_some() && h.bounds_of(pane::id("closed-0")).is_some());
    h.message(t(tabbing::Msg::Reopen(None)));
    let p = pane_of(&h);
    assert_eq!(p.tab_count(), 2);
    assert!(!p.t.overview);
    assert!((0..p.tab_count()).any(|i| p.tab_url(i) == url || p.tab_url(i) == format!("{url}two")));
    // Closing a tab remembers it; the overview's ✕ closes too.
    let before = h.app.browse.closed.len();
    h.message(Message::Web(Msg::CloseTab(0)));
    assert_eq!(h.app.browse.closed.len(), before + 1);
}

#[test]
fn a_private_tab_keeps_no_history_and_isnt_kept_to_bring_back() {
    let Some(_engine) = engine_here() else { return };
    let url = serve();
    let mut h = notebook("private");
    h.app.web_start = url.clone();
    h.app.settings.web_restore = true;
    h.message(Message::Web(Msg::Start));
    h.message(Message::Web(Msg::Edit(false)));
    settle(&mut h, "Eins");
    h.message(t(tabbing::Msg::NewPrivate));
    assert!(pane_of(&h).private && pane_of(&h).editing.is_some());
    h.message(Message::Web(Msg::Typed(format!("{url}two"))));
    h.message(Message::Web(Msg::Go));
    settle(&mut h, "Zwei");
    assert!(h.app.settings.web_history.iter().all(|v| !v.url.ends_with("/two")), "no history from a private tab");
    assert_eq!(h.app.settings.web_tabs.0, vec![url.clone()], "only the general tab is kept");
    h.message(Message::Web(Msg::Close));
    assert!(h.app.browse.closed.iter().all(|c| !c.url.ends_with("/two")), "never remembered");
}

#[test]
fn schnellzugriff_tiles_show_where_their_scope_applies() {
    let Some(_engine) = engine_here() else { return };
    let url = serve();
    let mut h = notebook("quick");
    h.app.web_start = url.clone();
    h.message(Message::OpenLink(n0te_desktop::pages::LinkHit::Uri(format!("{url}two"))));
    h.events(&[]);
    settle(&mut h, "Zwei");
    // ⋮ → "Zum Schnellzugriff …", only in this notebook.
    click_on(&mut h, pane::id("more"));
    click_on(&mut h, pane::id("more-page"));
    click_on(&mut h, pane::id("more-quick"));
    assert_eq!(pane_of(&h).t.quick.as_ref().map(|q| q.name.as_str()), Some("Zwei"));
    let nb = split_of(&h).panes[0].id.clone();
    h.message(t(tabbing::Msg::QuickScope(Scope::Notebook(nb.clone()))));
    click_on(&mut h, pane::id("quick-save"));
    assert_eq!(h.app.settings.web_quick.len(), 1);
    assert_eq!(h.app.settings.web_quick[0].scope, Scope::Notebook(nb.clone()));
    // A new tab: the tile under the empty address bar; a click opens it.
    h.message(Message::Web(Msg::NewTab));
    h.events(&[]);
    assert!(h.bounds_of(pane::id("quick-0")).is_some(), "the tile shows");
    click_on(&mut h, pane::id("quick-0"));
    settle(&mut h, "Zwei");
    // Typing: it comes first among the suggestions.
    h.message(Message::Web(Msg::Edit(true)));
    h.message(Message::Web(Msg::Typed("zw".into())));
    h.events(&[]);
    assert!(h.bounds_of(pane::id("suggest-quick-0")).is_some());
    h.message(Message::Web(Msg::Edit(false)));
    // In another notebook's scope it doesn't show.
    let shown = n0te_core::quick::shown(&h.app.settings.web_quick, "another", "");
    assert!(shown.is_empty());
    // Right click on the tile: edit; "Entfernen" takes it out (and remembers that for the sync).
    h.message(Message::Web(Msg::NewTab));
    h.events(&[]);
    let r = h.bounds_of(pane::id("quick-0")).expect("the tile");
    h.right_click(middle(r));
    assert!(pane_of(&h).t.quick.as_ref().is_some_and(|q| q.key.is_some()));
    click_on(&mut h, pane::id("quick-remove"));
    assert!(h.app.settings.web_quick.is_empty());
    assert_eq!(h.app.settings.web_ledger.gone.len(), 1);
}

#[test]
fn new_windows_become_tabs_and_downloads_land_in_the_downloads_folder() {
    let Some(_engine) = engine_here() else { return };
    let url = serve();
    let dir = std::env::temp_dir().join(format!("n0te-tabs-dl-{}-{}", std::process::id(), n0te_core::ids::new_id(6)));
    // SAFETY: this test binary's only test that reads it.
    unsafe { std::env::set_var("N0TE_DOWNLOADS", &dir) };
    let mut h = notebook("dl");
    h.app.web_start = url.clone();
    h.message(Message::OpenLink(n0te_desktop::pages::LinkHit::Uri(format!("{url}blank"))));
    h.events(&[]);
    settle(&mut h, "blank");
    // target=_blank: a new tab.
    click_page(&h, 100.0, 30.0);
    assert!(page_of(&h).wait_until(WAIT, |s| !s.new_tabs.is_empty()), "a new window asked for");
    h.message(Message::Web(Msg::Changed));
    assert_eq!(pane_of(&h).tab_count(), 2);
    h.message(Message::Web(Msg::ShowTab(0)));
    settle(&mut h, "blank");
    // A download after the owner's click: into the folder, listed.
    click_page(&h, 100.0, 90.0);
    assert!(page_of(&h).wait_until(WAIT, |s| !s.outside.is_empty()), "the page asks for a download");
    h.message(Message::Web(Msg::Changed));
    let file = dir.join("Blatt 3.zip");
    assert!(std::fs::read(&file).is_ok_and(|b| b.starts_with(b"PK")), "{file:?}");
    assert_eq!(h.app.settings.web_downloads.first().map(|d| d.name.as_str()), Some("Blatt 3.zip"));
    h.message(Message::Web(Msg::Files(files::Msg::List(true))));
    h.events(&[]);
    assert!(h.bounds_of(pane::id("download-0")).is_some());
    // The same again: a free name.
    click_page(&h, 100.0, 90.0);
    assert!(page_of(&h).wait_until(WAIT, |s| !s.outside.is_empty()));
    h.message(Message::Web(Msg::Changed));
    assert!(dir.join("Blatt 3 (2).zip").exists());
}

#[test]
fn a_file_field_gets_the_notebooks_pages_as_a_pdf() {
    let Some(_engine) = engine_here() else { return };
    if !cfg!(target_os = "linux") {
        // (Windows answers through DevTools: checked on the Yoga.)
        return;
    }
    let url = serve();
    let mut h = notebook("upload");
    h.app.web_start = url.clone();
    h.message(Message::OpenLink(n0te_desktop::pages::LinkHit::Uri(format!("{url}upload"))));
    h.events(&[]);
    settle(&mut h, "upload");
    click_page(&h, 100.0, 40.0);
    assert!(page_of(&h).wait_until(WAIT, |s| s.file_ask.is_some()), "the field asks n0te");
    h.message(Message::Web(Msg::Changed));
    h.events(&[]);
    assert!(pane_of(&h).t.file.as_ref().is_some_and(|a| a.accept.contains("pdf")), "{:?}", pane_of(&h).t.file);
    assert!(h.bounds_of(pane::id("upload-pdf")).is_some());
    // "Aus n0te: Seiten als PDF": the page picker (the map, 1.0), all pages, into the field.
    click_on(&mut h, pane::id("upload-pdf"));
    assert!(h.app.share_map.as_ref().is_some_and(|p| p.upload), "the page picker");
    h.message(Message::ShareMap(n0te_desktop::share_map::Msg::Preset(n0te_desktop::share_map::Preset::All)));
    h.message(Message::ShareMap(n0te_desktop::share_map::Msg::Share));
    let title = n0te_core::webfiles::upload_name(&split_of(&h).panes[0].nb.title(), "pdf");
    assert!(page_of(&h).wait_until(WAIT, |s| s.title.starts_with(&format!("got:{title}:%PDF-"))), "{:?}", page_of(&h).title());
    assert!(pane_of(&h).t.file.is_none());
}

#[test]
fn the_tiles_the_notebook_tabs_the_sync_switches_and_downloads_survive_a_save() {
    use n0te_desktop::settings::Settings;
    let mut s = Settings { web_sync_history: false, ..Settings::default() };
    assert!(s.web_sync_marks && Settings::default().web_sync_history, "both on by default");
    n0te_core::quick::pin(&mut s.web_quick, "https://mathe.de/", "Mathe = Plattform", Scope::Folder("Schule/Mathe".into()), "Mathe", 5);
    n0te_core::webtabs::set_tabs(&mut s.web_nb_tabs, "nb-1", &["https://buch.de/5".to_string()], Some(0), 6);
    s.web_ledger.starred("https://a.de/", false, 7);
    n0te_core::webfiles::downloaded(&mut s.web_downloads, n0te_core::webfiles::Download { name: "a=b.zip".into(), path: "/home/x/Downloads/a=b.zip".into(), url: "https://a.de/a.zip".into(), bytes: 3, at: 4 });
    let back = Settings::parse(&s.text());
    assert_eq!((back.web_quick.clone(), back.web_nb_tabs.clone(), back.web_ledger.clone(), back.web_sync_marks, back.web_sync_history, back.web_downloads.clone()), (s.web_quick, s.web_nb_tabs, s.web_ledger, true, false, s.web_downloads));
}
