//! pkg2 T, files: downloads (a file that isn't a page goes to the Downloads folder, with the
//! page's cookies, listed in ⋮ › Downloads: how far, open, show in the folder, out of the list)
//! and "Aus n0te" (a page's file field — Moodle's "Datei hochladen" — gets pages of the notebook
//! as a PDF, the page in view as a picture, or a file chosen as usual), plus n0te Tablet's
//! swipes from the page's edges (back, forward).
//!
//! Uploads per engine: Linux answers WebKit's own file chooser request; Windows takes the file
//! chooser over through DevTools (`Page.setInterceptFileChooserDialog`) and fills the field with
//! `DOM.setFileInputFiles`; the iPad (input emulated: a file field never opens by itself) notes a
//! press on a file field with n0te's own script and fills it with the file through `DataTransfer`
//! (core `webfiles::UPLOAD_JS`; untested on a real iPad).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use iced::widget::{Space, button, column, container, opaque, row, scrollable, stack, text};
use iced::{Alignment, Element, Length, Padding, Task};

use super::pane::{Msg as PaneMsg, Pane, id};
use crate::app::{App, Message, Screen};
use crate::i18n::{tr, trf};
use crate::ui::{self, Glyph};
use crate::{theme, widgets};
use n0te_core::webfiles::{self, Download};
use n0te_core::webshare;

/// A page's file field asks for a file: what it accepts, whether several.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub accept: String,
    pub multiple: bool,
}

/// Downloads running now.
#[derive(Default)]
pub struct Files {
    pub running: Vec<Running>,
    next: u64,
    /// "Aus n0te: Seiten als PDF" is being made for the page's file field (its export dialog).
    pub upload: bool,
}

pub struct Running {
    pub id: u64,
    pub name: String,
    pub url: String,
    pub got: Arc<AtomicU64>,
    pub total: Arc<AtomicU64>,
    pub stop: Arc<AtomicBool>,
}

impl Files {
    pub fn busy(&self) -> bool {
        !self.running.is_empty()
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// ⋮ › Downloads over the page (or closed).
    List(bool),
    /// Download `url` (the page asked, or "Speichern" on a PDF).
    Start(String),
    /// A download done: where it is and how big, or why not.
    Done(u64, Result<(PathBuf, u64), String>),
    /// ✕ on a running one.
    Cancel(u64),
    /// A finished one: open it, show it in its folder, take it out of the list.
    Open(String),
    Show(String),
    Forget(String),
    /// The page's file field: pages as a PDF, the page in view as a picture, a file of one's
    /// own, nothing.
    UploadPdf,
    UploadPng,
    UploadFile,
    UploadNo,
    /// What goes into the field (made or chosen), or nothing.
    Upload(Option<Vec<PathBuf>>),
}

fn fm(m: Msg) -> Message {
    Message::Web(PaneMsg::Files(m))
}

/// Where downloads go: `$N0TE_DOWNLOADS` (tests), else the system's Downloads folder.
pub fn downloads_dir() -> PathBuf {
    std::env::var_os("N0TE_DOWNLOADS").map(PathBuf::from).or_else(n0te_platform::paths::downloads).unwrap_or_else(|| std::env::temp_dir().join("n0te-downloads"))
}

/// Downloads `url` into `dir` (a free name: the server's, else the address's), at most
/// [`webfiles::DOWNLOAD_MAX`], with the page's `cookies` and the page as referer; `got` and
/// `total` count bytes, `stop` ends it. Web addresses only, redirects too.
#[cfg(any(target_os = "linux", windows, target_os = "ios"))]
pub fn fetch_file(url: &str, referer: &str, cookies: &str, dir: &Path, got: &AtomicU64, total: &AtomicU64, stop: &AtomicBool) -> Result<(PathBuf, u64), String> {
    use std::io::{Read, Write};
    if !webshare::is_web(url) {
        return Err(trf("Keine Webadresse: {}", &[&url]));
    }
    let _ = rustls::crypto::ring::default_provider().install_default();
    let policy = reqwest::redirect::Policy::custom(|a| if a.previous().len() >= 10 || !webshare::is_web(a.url().as_str()) { a.stop() } else { a.follow() });
    let client = reqwest::blocking::Client::builder()
        .user_agent(concat!("Mozilla/5.0 (n0te ", env!("CARGO_PKG_VERSION"), ")"))
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(3600))
        .redirect(policy)
        .build()
        .map_err(|e| e.to_string())?;
    let mut req = client.get(url);
    if !cookies.is_empty() {
        req = req.header("Cookie", cookies);
    }
    if webshare::is_web(referer) {
        req = req.header("Referer", referer);
    }
    let mut resp = req.send().map_err(|e| trf("Nicht geladen: {}", &[&e]))?;
    if !resp.status().is_success() {
        return Err(trf("Der Server sagt {}", &[&resp.status()]));
    }
    let size = resp.content_length().unwrap_or(0);
    let too_big = || trf("Die Datei ist zu groß (höchstens {} GB)", &[&(webfiles::DOWNLOAD_MAX >> 30)]);
    if size > webfiles::DOWNLOAD_MAX {
        return Err(too_big());
    }
    total.store(size, Ordering::Relaxed);
    let header = |k: &str| resp.headers().get(k).and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
    let name = webfiles::download_name(resp.url().as_str(), &header("content-disposition"), &header("content-type"));
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let name = webfiles::free_name(&name, |n| dir.join(n).exists() || dir.join(format!("{n}.part")).exists());
    let path = dir.join(&name);
    let part = dir.join(format!("{name}.part"));
    let mut file = std::fs::File::create(&part).map_err(|e| trf("Speichern fehlgeschlagen: {}", &[&e]))?;
    let fail = |e: String| {
        let _ = std::fs::remove_file(&part);
        e
    };
    let mut n_got = 0u64;
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(fail(tr("Abgebrochen").to_string()));
        }
        let n = resp.read(&mut buf).map_err(|e| fail(trf("Nicht geladen: {}", &[&e])))?;
        if n == 0 {
            break;
        }
        n_got += n as u64;
        if n_got > webfiles::DOWNLOAD_MAX {
            return Err(fail(too_big()));
        }
        file.write_all(&buf[..n]).map_err(|e| fail(trf("Speichern fehlgeschlagen: {}", &[&e])))?;
        got.store(n_got, Ordering::Relaxed);
    }
    drop(file);
    std::fs::rename(&part, &path).map_err(|e| fail(trf("Speichern fehlgeschlagen: {}", &[&e])))?;
    Ok((path, n_got))
}

#[cfg(not(any(target_os = "linux", windows, target_os = "ios")))]
pub fn fetch_file(_url: &str, _referer: &str, _cookies: &str, _dir: &Path, _got: &AtomicU64, _total: &AtomicU64, _stop: &AtomicBool) -> Result<(PathBuf, u64), String> {
    Err(tr("Auf diesem System kann n0te keine Webseiten zeigen").to_string())
}

/// The id of the notebook in view.
fn o_id(app: &App) -> String {
    app.pane().map(|o| o.id.clone()).unwrap_or_default()
}

// --- how it looks -------------------------------------------------------------------------------

/// ⋮ › Downloads over the page: the running ones (how far, ✕), the finished ones (open, show in
/// the folder, out of the list).
pub fn list<'a>(app: &'a App, p: &'a Pane) -> Option<Element<'a, Message>> {
    if p.list.is_some() || !p.t.downloads {
        return None;
    }
    let close = widgets::tip(container(button(container(ui::glyph(Glyph::Close, theme::p().muted, 14.0)).center(30)).padding(0).width(30).height(30).on_press(fm(Msg::List(false))).style(ui::item_style(false))).id(id("downloads-close")), tr("Schließen"));
    let mut col = column![row![text(tr("Downloads")).size(16).color(theme::p().text).width(Length::Fill), close].align_y(Alignment::Center)].spacing(4);
    let mut items = column![].spacing(2);
    let files = &app.browse.files;
    for r in &files.running {
        let (got, total) = (r.got.load(Ordering::Relaxed), r.total.load(Ordering::Relaxed));
        let how = if total > 0 { format!("{} / {}", webfiles::size_text(got), webfiles::size_text(total)) } else { webfiles::size_text(got) };
        let bar = container(Space::new())
            .width(Length::FillPortion(((if total > 0 { got as f32 / total as f32 } else { 0.3 }) * 1000.0).max(1.0) as u16))
            .height(3)
            .style(|_| container::Style { background: Some(theme::p().accent.into()), border: iced::Border { radius: 1.5.into(), ..Default::default() }, ..Default::default() });
        let rest = Space::new().width(Length::FillPortion(((if total > 0 { 1.0 - got as f32 / total as f32 } else { 0.7 }) * 1000.0).max(1.0) as u16));
        let words = column![text(r.name.clone()).size(14).color(theme::p().text).wrapping(text::Wrapping::None), row![bar, rest].width(Length::Fill), text(how).size(12).color(theme::p().muted)].spacing(3);
        let x = widgets::tip(button(container(ui::glyph(Glyph::Close, theme::p().muted, 12.0)).center(28)).padding(0).width(28).height(28).on_press(fm(Msg::Cancel(r.id))).style(ui::item_style(false)), tr("Abbrechen"));
        items = items.push(row![ui::glyph(Glyph::Down, theme::p().accent, 15.0), container(words).width(Length::Fill).clip(true), x].spacing(10).align_y(Alignment::Center).padding([6, 10]));
    }
    let done = &app.settings.web_downloads;
    if files.running.is_empty() && done.is_empty() {
        items = items.push(container(text(tr("Noch keine Downloads: Dateien von Webseiten kommen in den Ordner Downloads")).size(13).color(theme::p().muted)).padding([10, 12]));
    }
    for (i, d) in done.iter().enumerate().take(50) {
        let exists = Path::new(&d.path).exists();
        let sub = if exists { format!("{} · {}", webfiles::size_text(d.bytes), webshare::shown(&d.url)) } else { tr("Gelöscht oder verschoben").to_string() };
        let words = column![text(d.name.clone()).size(14).color(if exists { theme::p().text } else { theme::p().muted }).wrapping(text::Wrapping::None), text(sub).size(12).color(theme::p().muted).wrapping(text::Wrapping::None)].spacing(1);
        // A file that could run a program is never opened from here: only its folder.
        let open = button(row![ui::glyph(Glyph::Page, theme::p().muted, 15.0), container(words).clip(true).width(Length::Fill)].spacing(10).align_y(Alignment::Center))
            .padding([6, 10])
            .width(Length::Fill)
            .on_press_maybe((exists && !webfiles::risky(&d.name)).then(|| fm(Msg::Open(d.path.clone()))))
            .style(ui::item_style(false));
        let small = |g: Glyph, label: &'static str, m: Option<Message>| widgets::tip(button(container(ui::glyph(g, theme::p().muted, 13.0)).center(28)).padding(0).width(28).height(28).on_press_maybe(m).style(ui::item_style(false)), label);
        let show = small(Glyph::Folder, tr("Im Ordner zeigen"), exists.then(|| fm(Msg::Show(d.path.clone()))));
        let x = small(Glyph::Close, tr("Aus der Liste nehmen"), Some(fm(Msg::Forget(d.path.clone()))));
        items = items.push(container(row![open, show, x].spacing(4).align_y(Alignment::Center)).id(id(&format!("download-{i}"))));
    }
    col = col.push(scrollable(items).height(Length::Shrink));
    col = col.push(text(trf("In {}", &[&crate::app::shown_path(&downloads_dir())])).size(11).color(theme::p().muted));
    let panel = container(col).padding(10).max_width(520).max_height(520).style(ui::menu_style);
    Some(container(opaque(panel)).padding(Padding { top: 4.0, right: 12.0, bottom: 12.0, left: 12.0 }).width(Length::Fill).align_x(Alignment::End).id(id("downloads")).into())
}

/// A page's file field asks: "Aus n0te" (the notebook's pages as a PDF, the page in view as a
/// picture) next to choosing a file as usual.
pub fn ask_layer<'a>(p: &'a Pane) -> Option<Element<'a, Message>> {
    let a = p.t.file.as_ref()?;
    let offer = webfiles::offer(&a.accept);
    let item = |g: Glyph, title: &str, sub: String, m: Option<Message>, what: &str| -> Element<'a, Message> {
        let words = column![text(title.to_string()).size(15), text(sub).size(12).color(theme::p().muted)].spacing(2);
        container(button(row![ui::glyph(g, theme::p().text, 22.0), words].spacing(14).align_y(Alignment::Center)).padding([10, 16]).width(Length::Fill).on_press_maybe(m).style(ui::item_style(false))).id(id(what)).into()
    };
    let title = if p.notebook.title.is_empty() { tr("Notizbuch").to_string() } else { p.notebook.title.clone() };
    let mut items: Vec<Element<'a, Message>> = vec![ui::section(tr("Die Seite möchte eine Datei"))];
    if !p.notebook.id.is_empty() {
        items.push(item(Glyph::Pdf, tr("Aus n0te: Seiten als PDF"), if offer.pdf { trf("Seiten aus „{}“ wählen", &[&title]) } else { tr("Das Feld nimmt keine PDFs").to_string() }, offer.pdf.then(|| fm(Msg::UploadPdf)), "upload-pdf"));
        if offer.png || !offer.pdf {
            items.push(item(Glyph::Picture, tr("Aus n0te: Seite als Bild"), if offer.png { tr("Die Seite im Blick als PNG").to_string() } else { tr("Das Feld nimmt keine Bilder").to_string() }, offer.png.then(|| fm(Msg::UploadPng)), "upload-png"));
        }
        items.push(ui::divider());
    }
    items.push(item(Glyph::Folder, tr("Datei auswählen …"), tr("Von diesem Gerät").into(), Some(fm(Msg::UploadFile)), "upload-file"));
    items.push(item(Glyph::Close, tr("Abbrechen"), String::new(), Some(fm(Msg::UploadNo)), "upload-no"));
    Some(stack![ui::scrim_layer(fm(Msg::UploadNo)), ui::centered(ui::menu(360.0, items))].into())
}

// --- what it does --------------------------------------------------------------------------------

impl App {
    /// A download the page asked for (after the owner's own click, or yes to the question).
    pub(crate) fn download(&mut self, url: &str) -> Task<Message> {
        self.on_files(Msg::Start(url.to_string()))
    }

    pub(crate) fn on_files(&mut self, m: Msg) -> Task<Message> {
        let mut say: Option<String> = None;
        let mut task = Task::none();
        match m {
            Msg::List(on) => {
                if let Screen::Notebook(s) = &mut self.screen
                    && let Some(p) = &mut s.web
                {
                    p.more = None;
                    p.list = None;
                    p.t.overview = false;
                    p.t.downloads = on;
                }
            }
            Msg::Start(url) => {
                if !webshare::is_web(&url) {
                    return Task::none();
                }
                let Screen::Notebook(s) = &mut self.screen else { return Task::none() };
                let Some(p) = &mut s.web else { return Task::none() };
                let referer = p.url();
                let cookies = p.view.as_ref().ok().filter(|_| !p.private).map(|v| v.cookies_job(&url));
                let files = &mut self.browse.files;
                files.next += 1;
                let id = files.next;
                let r = Running { id, name: webfiles::download_name(&url, "", ""), url: url.clone(), got: Arc::new(AtomicU64::new(0)), total: Arc::new(AtomicU64::new(0)), stop: Arc::new(AtomicBool::new(false)) };
                let (got, total, stop) = (r.got.clone(), r.total.clone(), r.stop.clone());
                files.running.push(r);
                // (Tests never write into the person's Downloads: a folder of their own.)
                let dir = if self.offline && std::env::var_os("N0TE_DOWNLOADS").is_none() { std::env::temp_dir().join(format!("n0te-test-downloads-{}", std::process::id())) } else { downloads_dir() };
                say = Some(trf("Lädt herunter: {}", &[&webfiles::download_name(&url, "", "")]));
                task = Task::perform(
                    crate::dialogs::off_thread(move || {
                        let cookies = cookies.map(|job| job()).unwrap_or_default();
                        fetch_file(&url, &referer, &cookies, &dir, &got, &total, &stop)
                    }),
                    move |r| fm(Msg::Done(id, r)),
                );
            }
            Msg::Done(id, r) => {
                let files = &mut self.browse.files;
                let url = files.running.iter().find(|d| d.id == id).map(|d| d.url.clone()).unwrap_or_default();
                files.running.retain(|d| d.id != id);
                match r {
                    Ok((path, bytes)) => {
                        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
                        webfiles::downloaded(&mut self.settings.web_downloads, Download { name: name.clone(), path: path.to_string_lossy().into_owned(), url, bytes, at });
                        if self.persist_settings {
                            self.settings.save();
                        }
                        say = Some(trf("Heruntergeladen: {}", &[&name]));
                    }
                    Err(e) => say = Some(trf("Download fehlgeschlagen: {}", &[&e])),
                }
            }
            Msg::Cancel(id) => {
                if let Some(r) = self.browse.files.running.iter().find(|d| d.id == id) {
                    r.stop.store(true, Ordering::Relaxed);
                }
            }
            Msg::Open(path) => {
                if !webfiles::risky(&path) && !self.offline {
                    let _ = n0te_platform::open_path(&path);
                }
            }
            Msg::Show(path) => {
                if !self.offline {
                    let folder = Path::new(&path).parent().map(Path::to_path_buf).unwrap_or_default();
                    let _ = n0te_platform::open_path(&folder);
                }
            }
            Msg::Forget(path) => {
                self.settings.web_downloads.retain(|d| d.path != path);
                if self.persist_settings {
                    self.settings.save();
                }
            }
            Msg::UploadNo => return self.on_files(Msg::Upload(None)),
            Msg::UploadFile => {
                let multiple = matches!(&self.screen, Screen::Notebook(s) if s.web.as_ref().and_then(|p| p.t.file.as_ref()).is_some_and(|a| a.multiple));
                return Task::perform(crate::dialogs::off_thread(move || crate::dialogs::pick_files(tr("Datei für die Webseite"), &[], multiple)), |v| fm(Msg::Upload(Some(v).filter(|v| !v.is_empty()))));
            }
            Msg::UploadPdf => {
                // The export dialog (the page picker with its preview), its PDF for the page.
                self.browse.files.upload = true;
                return Task::batch([self.handle(Message::ShowExport(true)), self.handle(Message::ExportMode(crate::app::ExportWhat::Picked))]);
            }
            Msg::UploadPng => {
                let r = match self.page_png() {
                    Ok(path) => Some(vec![path]),
                    Err(e) => {
                        self.say(trf("Kein Bild: {}", &[&e]));
                        None
                    }
                };
                return self.on_files(Msg::Upload(r));
            }
            Msg::Upload(paths) => {
                let Screen::Notebook(s) = &mut self.screen else { return Task::none() };
                let Some(p) = &mut s.web else { return Task::none() };
                p.t.file = None;
                // At most UPLOAD_MAX of n0te's own (a file chosen goes as it is: the page decides).
                if let Ok(v) = &p.view {
                    v.files(paths.clone());
                }
                if let Some(first) = paths.as_ref().and_then(|v| v.first()) {
                    say = Some(trf("An die Seite gegeben: {}", &[&first.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()]));
                }
            }
        }
        if let Some(t) = say {
            self.say(t);
        }
        task
    }

    /// "Aus n0te: Seiten als PDF" made (the export dialog's PDF): to the page's file field.
    /// False when no upload waited for it (a normal export).
    pub(crate) fn exported_for_upload(&mut self, r: &Result<(PathBuf, usize), String>) -> Option<Task<Message>> {
        if !std::mem::take(&mut self.browse.files.upload) {
            return None;
        }
        Some(match r {
            Ok((path, _)) if std::fs::metadata(path).is_ok_and(|m| m.len() <= webfiles::UPLOAD_MAX) => self.on_files(Msg::Upload(Some(vec![path.clone()]))),
            Ok(_) => {
                self.say(trf("Das PDF ist zu groß für die Seite (höchstens {} MB)", &[&(webfiles::UPLOAD_MAX >> 20)]));
                self.on_files(Msg::Upload(None))
            }
            Err(e) => {
                self.say(trf("Export fehlgeschlagen: {}", &[&e]));
                self.on_files(Msg::Upload(None))
            }
        })
    }

    /// Where "Aus n0te" puts the PDF it makes for a page (a folder of its own, emptied as it goes).
    pub(crate) fn upload_dir(&self) -> Option<PathBuf> {
        self.browse.files.upload.then(|| std::env::temp_dir().join(format!("n0te-upload-{}", std::process::id())))
    }

    /// The page in view as a PNG (for a page's file field), as its PDF export looks.
    fn page_png(&mut self) -> Result<PathBuf, String> {
        let Some(o) = self.pane() else { return Err(tr("Keine Seite im Blick").into()) };
        let title = o.nb.title();
        let c = o.camera;
        let (cx, cy) = (c.x + c.viewport.width / c.zoom / 2.0, c.y + c.viewport.height / c.zoom / 2.0);
        let page = o.pages.sheet_at(cx, cy).or_else(|| o.pages.index_of_number(o.pages.current_number(&c)).map(|i| &o.pages.pages[i].placed)).cloned().ok_or_else(|| tr("Keine Seite im Blick").to_string())?;
        // The page as the PDF export makes it (the same look), drawn once.
        let pdf = self.pdf.clone().ok_or_else(|| trf("PDF geht nicht: {} fehlt", &[&crate::pdf::PDFIUM]))?;
        self.save_all();
        crate::saver::flush();
        let nb = self.lib.load_notebook(&o_id(self)).map_err(|e| e.to_string())?;
        let (bytes, _) = pdf.export(&self.lib, &nb, Some(std::slice::from_ref(&page.sheet_id)), n0te_pdf::notebook::ExportOrder::Inline)?;
        let px = pdf.render_bytes(bytes, 1600).ok_or_else(|| tr("Die Seite ließ sich nicht zeichnen").to_string())?;
        let img = ::image::RgbaImage::from_raw(px.width, px.height, px.data).ok_or_else(|| tr("Die Seite ließ sich nicht zeichnen").to_string())?;
        let dir = std::env::temp_dir().join(format!("n0te-upload-{}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join(webfiles::upload_name(&title, "png"));
        img.save(&path).map_err(|e| e.to_string())?;
        Ok(path)
    }
}
