//! Into the notebook from the web pane (both programs, as the Android app):
//!
//! - "Ganze Seite als Seiten" (the camera menu "In die Notizen"): a small dialog — the format
//!   (A4 hoch, A4 quer, Tablet 16:10, eine lange Seite), the paper (no lines at first) and where
//!   the pages go (after the page in view, as "PDF einfügen" asks) — then the WHOLE page, not
//!   only what shows, is photographed step by step in the background (the page scrolls through
//!   once and back; fixed headers only once; core `webnotes::Walk`), cut into pages at gaps
//!   between lines (`webnotes::plan`) and put into the notebook as picture pages, the page's
//!   title and address as a small text on the first one. A chip over the page says how far it
//!   is (✕ stops); the notebook can be written in meanwhile. Static: the pages never change.
//! - PDFs: a link or download that is a PDF (the engines say so: `Outside::pdf`) asks
//!   "Ins Notizbuch einfügen" | "Herunterladen" (the system's browser, as before) |
//!   "Abbrechen". Inserting, n0te downloads it itself — with the page's cookies where the engine
//!   hands them out (WebKitGTK, WebView2; not the iPad), web addresses only, at most 200 MB —
//!   into the Downloads folder and opens the import dialog with it (which notebook, where).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use iced::widget::{Space, button, column, container, opaque, row, stack, text};
use iced::{Alignment, Border, Element, Length, Padding, Task};
use n0te_core::import::Place;
use n0te_core::notebook::Background;
use n0te_core::webnotes::{self, Format, Measure, Walk};
use n0te_core::webshare;

use super::pane::{Msg as PaneMsg, Pane, id};
use super::{Answer, Command, Engine, WebView};
use crate::app::{App, Message, Screen};
use crate::i18n::{tr, trf};
use crate::pdf_pick::PageRef;
use crate::theme;
use crate::ui::{self, Glyph, Kind};

/// What the pane keeps for this (in [`Pane::into`]).
#[derive(Default)]
pub struct State {
    /// "Ganze Seite als Seiten" is open: what is chosen.
    pub dialog: Option<Choice>,
    /// The whole page is being photographed, or a PDF downloaded.
    pub busy: Option<Busy>,
    /// A PDF the page leads to, waiting for the owner's word.
    pub pdf: Option<String>,
    /// The format and paper chosen last (the dialog starts with them).
    last: Option<(Format, Background)>,
}

/// The dialog's choices.
#[derive(Debug, Clone)]
pub struct Choice {
    pub format: Format,
    pub paper: Background,
    pub place: Place,
    /// The notebook's main pages (for "after page …").
    pub pages: Vec<PageRef>,
}

/// Work in the background: what, how far (per mille), and its stop.
pub struct Busy {
    pub what: Doing,
    pub progress: Arc<AtomicU32>,
    pub stop: Arc<AtomicBool>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Doing {
    /// The whole page is photographed.
    Taking,
    /// A PDF is downloaded (its name).
    Fetching(String),
}

/// The paper choices: blank (the default), lines, squares, dots.
pub const PAPERS: [Background; 4] = [Background::Blank, Background::Lines, Background::Grid, Background::Dots];

fn paper_label(b: Background) -> &'static str {
    match b {
        Background::Lines => tr("Linien"),
        Background::Grid => tr("Kästchen"),
        Background::Dots => tr("Punkte"),
        _ => tr("Leer"),
    }
}

fn format_label(f: Format) -> &'static str {
    match f {
        Format::A4 => tr("A4 hoch"),
        Format::A4Landscape => tr("A4 quer"),
        Format::Tablet => tr("Tablet 16:10"),
        Format::Long => tr("Eine lange Seite"),
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// "Ganze Seite als Seiten": the dialog opens, closes.
    Open,
    Close,
    Format(Format),
    Paper(Background),
    Place(Place),
    /// "Einfügen": the whole page is photographed (in the background).
    Take,
    /// Photographed and stored: into the notebook (or why not).
    Taken(Result<Arc<Taken>, String>),
    /// ✕ on the chip: stop photographing or downloading.
    Stop,
    /// The PDF question: into the notebook, download it (the system's browser), no.
    PdfInto,
    PdfDownload,
    PdfNo,
    /// The PDF downloaded (where it is now), or why not.
    Fetched(Result<PathBuf, String>),
}

/// The pictures of the whole page, stored, and what goes with them.
pub struct Taken {
    pub plan: webnotes::Plan,
    pub blobs: Vec<String>,
    pub caption: String,
    pub paper: Background,
    pub place: Place,
    /// pkg2 Q: where the web page came from, and its text on each page (for the search).
    pub source: Option<n0te_core::websource::Source>,
    pub lines: Vec<Vec<(String, n0te_core::ink::Rect)>>,
}

impl std::fmt::Debug for Taken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Taken").field("pages", &self.plan.pages.len()).field("cut", &self.plan.cut).finish()
    }
}

fn im(m: Msg) -> Message {
    Message::Web(PaneMsg::Into(m))
}

impl State {
    /// The page leads to a PDF: asked about (one question at a time; not while it downloads).
    pub fn pdf_asked(&mut self, url: String) {
        let fetching = matches!(&self.busy, Some(Busy { what: Doing::Fetching(_), .. }));
        if self.pdf.is_none() && !fetching {
            self.pdf = Some(url);
        }
    }

    /// Whether the page is being photographed (it scrolls by itself: hands off).
    pub fn taking(&self) -> bool {
        matches!(&self.busy, Some(Busy { what: Doing::Taking, .. }))
    }
}

// --- the whole page: photographed step by step ------------------------------------------------------

/// The whole page as one picture (RGBA, rows top to bottom), at most
/// [`webnotes::MAX_WIDTH`] px wide.
pub struct WholePage {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// The page went on beyond what the format allows (the rest is left out).
    pub cut: bool,
    /// pkg2 Q: the page's text where it stands (CSS px of the document) and picture px per CSS px.
    pub lines: Vec<n0te_core::websource::WebLine>,
    pub px_per_css: f32,
}

/// How long an engine may take to answer one question.
const ANSWER: Duration = Duration::from_secs(15);
/// After each scroll: a moment for the page to draw what came into view.
const SETTLE: Duration = Duration::from_millis(180);

fn ask<T>(engine: &dyn Engine, make: impl FnOnce(Answer<T>) -> Command) -> Result<T, String> {
    let (tx, rx) = mpsc::channel();
    engine.send(make(tx));
    rx.recv_timeout(ANSWER).map_err(|_| tr("Die Seite antwortet nicht").to_string())?
}

impl WebView {
    /// The job (for a thread of its own) that photographs the whole page for `format`:
    /// `progress` counts per mille, `stop` ends it. The page scrolls through once and back to
    /// where it was.
    pub fn whole_page(&self, format: Format, progress: Arc<AtomicU32>, stop: Arc<AtomicBool>) -> impl FnOnce() -> Result<WholePage, String> + Send + 'static {
        let engine = self.engine.clone();
        move || whole(&*engine, format, &progress, &stop)
    }

    /// The job that asks the page's engine for its cookies for `url` ("" without any).
    pub fn cookies_job(&self, url: &str) -> impl FnOnce() -> String + Send + 'static {
        let (engine, url) = (self.engine.clone(), url.to_string());
        move || ask(&*engine, |a| Command::Cookies(url, a)).unwrap_or_default()
    }
}

fn whole(engine: &dyn Engine, format: Format, progress: &AtomicU32, stop: &AtomicBool) -> Result<WholePage, String> {
    let script = |js: String| ask(engine, |a| Command::Script(js, a));
    let m = Measure::parse(&script(webnotes::MEASURE_JS.to_string())?).ok_or_else(|| tr("Die Seite lässt sich nicht aufnehmen").to_string())?;
    // pkg2 Q: its text with where it stands, before anything moves (for the notebook's search).
    let lines = script(n0te_core::websource::text_script(false)).map(|a| n0te_core::websource::parse_lines(&a)).unwrap_or_default();
    let mut walk = Walk::new(&m, f32::MAX);
    let mut out: Vec<u8> = Vec::new();
    let mut width = 0u32;
    let mut first = true;
    let mut steps = || -> Result<(), String> {
        while let Some(y) = walk.next() {
            if stop.load(Ordering::Relaxed) {
                return Err(tr("Abgebrochen").to_string());
            }
            let at = webnotes::answered_number(&script(webnotes::scroll_js(y))?).unwrap_or(y);
            std::thread::sleep(SETTLE);
            let (rgba, w, h) = ask(engine, Command::Shot)?;
            let (rgba, w, h) = narrower(rgba, w, h, webnotes::MAX_WIDTH);
            if first {
                width = w;
                // As many rows as the format allows (picture px per page px: h / view_h).
                let per = h as f32 / m.view_h.max(1.0);
                walk.limit(webnotes::max_height(format, w) as f32 / per.max(0.01));
            } else if w != width {
                return Err(tr("Die Seite hat ihre Größe geändert").to_string());
            }
            let (from, to) = walk.take(at, h);
            let row = w as usize * 4;
            out.extend_from_slice(&rgba[from as usize * row..to as usize * row]);
            if first {
                // Fixed headers and buttons: only in the first picture.
                let _ = script(webnotes::HIDE_FIXED_JS.to_string());
                first = false;
            }
            progress.store((walk.progress() * 1000.0) as u32, Ordering::Relaxed);
        }
        Ok(())
    };
    let done = steps();
    // Back as it was (also after a failure).
    let _ = script(webnotes::restore_js(m.scroll_y));
    done?;
    if width == 0 || out.is_empty() {
        return Err(tr("Die Seite lässt sich nicht aufnehmen").to_string());
    }
    let height = (out.len() / (width as usize * 4)) as u32;
    Ok(WholePage { rgba: out, width, height, cut: walk.cut(m.doc_h), lines, px_per_css: width as f32 / m.view_w.max(1.0) })
}

/// A picture at most `max` px wide (made smaller when it is wider).
fn narrower(rgba: Vec<u8>, w: u32, h: u32, max: u32) -> (Vec<u8>, u32, u32) {
    if w <= max || w == 0 {
        return (rgba, w, h);
    }
    let nh = ((h as u64 * max as u64) / w as u64).max(1) as u32;
    match ::image::RgbaImage::from_raw(w, h, rgba) {
        Some(img) => (::image::imageops::resize(&img, max, nh, ::image::imageops::FilterType::Triangle).into_raw(), max, nh),
        None => (Vec::new(), 0, 0),
    }
}

/// The whole page cut into pages of `format`: the plan and each tile as a JPEG, in order.
pub fn cut_into_pages(page: &WholePage, format: Format) -> Result<(webnotes::Plan, Vec<Vec<u8>>), String> {
    let keys = webnotes::row_keys(&page.rgba, page.width);
    let mut plan = webnotes::plan(format, page.width, page.height, &keys, true);
    plan.cut |= page.cut;
    let row = page.width as usize * 4;
    let mut jpegs = Vec::new();
    for t in plan.tiles() {
        let part = &page.rgba[t.src_y as usize * row..(t.src_y + t.src_h) as usize * row];
        jpegs.push(super::encode_jpeg(part, page.width, t.src_h, page.width, 90).ok_or_else(|| tr("Kein Bild von der Seite möglich").to_string())?);
    }
    Ok((plan, jpegs))
}

// --- PDFs: downloaded by n0te itself ------------------------------------------------------------------

/// Downloads the PDF at `url` into `dir` (a free name: the server's or the address's), at most
/// [`webnotes::MAX_PDF_BYTES`], with the page's `cookies` and the page as referer; `progress`
/// counts per mille (when the size is known), `stop` ends it. Web addresses only, redirects too.
#[cfg(any(target_os = "linux", windows, target_os = "ios"))]
pub fn fetch_pdf(url: &str, referer: &str, cookies: &str, dir: &Path, progress: &AtomicU32, stop: &AtomicBool) -> Result<PathBuf, String> {
    use std::io::{Read, Write};
    if !webshare::is_web(url) {
        return Err(trf("Keine Webadresse: {}", &[&url]));
    }
    let _ = rustls::crypto::ring::default_provider().install_default();
    let policy = reqwest::redirect::Policy::custom(|a| if a.previous().len() >= 10 || !webshare::is_web(a.url().as_str()) { a.stop() } else { a.follow() });
    let client = reqwest::blocking::Client::builder()
        .user_agent(concat!("Mozilla/5.0 (n0te ", env!("CARGO_PKG_VERSION"), ")"))
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(900))
        .redirect(policy)
        .build()
        .map_err(|e| e.to_string())?;
    let mut req = client.get(url).header("Accept", "application/pdf,*/*;q=0.8");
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
    let total = resp.content_length().unwrap_or(0);
    let too_big = || trf("Das PDF ist zu groß (höchstens {} MB)", &[&(webnotes::MAX_PDF_BYTES / 1024 / 1024)]);
    if total > webnotes::MAX_PDF_BYTES {
        return Err(too_big());
    }
    let disposition = resp.headers().get("content-disposition").and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
    let name = webnotes::pdf_name(resp.url().as_str(), &disposition);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = crate::app::free_path(dir, &name, "pdf");
    let part = path.with_extension("pdf.part");
    let mut file = std::fs::File::create(&part).map_err(|e| trf("Speichern fehlgeschlagen: {}", &[&e]))?;
    let fail = |e: String| {
        let _ = std::fs::remove_file(&part);
        e
    };
    let mut got = 0u64;
    let mut head: Vec<u8> = Vec::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(fail(tr("Abgebrochen").to_string()));
        }
        let n = resp.read(&mut buf).map_err(|e| fail(trf("Nicht geladen: {}", &[&e])))?;
        if n == 0 {
            break;
        }
        got += n as u64;
        if got > webnotes::MAX_PDF_BYTES {
            return Err(fail(too_big()));
        }
        if head.len() < 1024 {
            head.extend_from_slice(&buf[..n.min(1024 - head.len())]);
        }
        file.write_all(&buf[..n]).map_err(|e| fail(trf("Speichern fehlgeschlagen: {}", &[&e])))?;
        if let Some(per_mille) = (got * 1000).checked_div(total) {
            progress.store(per_mille.min(1000) as u32, Ordering::Relaxed);
        }
    }
    drop(file);
    if !webnotes::looks_like_pdf(&head) {
        return Err(fail(tr("Das ist kein PDF").to_string()));
    }
    std::fs::rename(&part, &path).map_err(|e| fail(trf("Speichern fehlgeschlagen: {}", &[&e])))?;
    Ok(path)
}

#[cfg(not(any(target_os = "linux", windows, target_os = "ios")))]
pub fn fetch_pdf(_url: &str, _referer: &str, _cookies: &str, _dir: &Path, _progress: &AtomicU32, _stop: &AtomicBool) -> Result<PathBuf, String> {
    Err(tr("Auf diesem System kann n0te keine Webseiten zeigen").to_string())
}

// --- how it looks ---------------------------------------------------------------------------------------

/// Over the page while something runs: what, how far, ✕. While the page is photographed it takes
/// no input (it scrolls by itself).
pub fn chip<'a>(p: &'a Pane) -> Option<Element<'a, Message>> {
    let b = p.into.busy.as_ref()?;
    let pct = b.progress.load(Ordering::Relaxed) / 10;
    let line = match &b.what {
        Doing::Taking => trf("Ganze Seite wird aufgenommen … {} %", &[&pct]),
        Doing::Fetching(name) => trf("{}.pdf wird geladen … {} %", &[&crate::library::fit(name, 40), &pct]),
    };
    let on = theme::p().on_accent;
    let chip = row![
        ui::glyph(if b.what == Doing::Taking { Glyph::Page } else { Glyph::Pdf }, on, 16.0),
        text(line).size(13).color(on),
        container(button(container(ui::glyph(Glyph::Close, on, 16.0)).center(32)).padding(0).width(32).height(32).on_press(im(Msg::Stop)).style(ui::item_style(false))).id(id("into-stop")),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let chip = container(chip).padding(Padding { top: 4.0, right: 4.0, bottom: 4.0, left: 14.0 }).style(|_| container::Style { background: Some(theme::p().accent.into()), border: Border { radius: 16.0.into(), ..Default::default() }, ..Default::default() });
    let chip = container(opaque(chip)).padding(Padding { top: 14.0, ..Padding::ZERO }).center_x(Length::Fill);
    Some(if p.into.taking() {
        // Hands off the page while it scrolls by itself.
        stack![opaque(container(Space::new()).width(Length::Fill).height(Length::Fill)), chip].into()
    } else {
        chip.into()
    })
}

/// Over everything: the dialog, or the PDF question (None: neither is open).
pub fn layer<'a>(p: &'a Pane) -> Option<Element<'a, Message>> {
    if let Some(c) = &p.into.dialog {
        return Some(stack![ui::scrim_layer(im(Msg::Close)), container(opaque(dialog(p, c))).center(Length::Fill)].into());
    }
    let url = p.into.pdf.as_ref()?;
    Some(stack![ui::scrim_layer(im(Msg::PdfNo)), container(opaque(pdf_question(url))).center(Length::Fill)].into())
}

/// "Ganze Seite als Seiten": format, paper, where; Abbrechen / Einfügen.
fn dialog<'a>(p: &'a Pane, c: &'a Choice) -> Element<'a, Message> {
    let head = row![theme::heading(tr("Ganze Seite als Seiten"), 22.0), Space::new().width(Length::Fill), ui::btn(tr("Schließen"), Kind::Quiet).on_press(im(Msg::Close))].align_y(Alignment::Center);
    let title: String = p.title().chars().take(70).collect();
    let what = text(format!("{} · {}", title, webshare::shown(&p.url()))).size(13).color(theme::p().muted).wrapping(text::Wrapping::None);
    let mut formats = row![].spacing(6);
    for f in Format::ALL {
        formats = formats.push(container(ui::small_choice(format_label(f), c.format == f).on_press(im(Msg::Format(f)))).id(id(&format!("whole-format-{}", f.key()))));
    }
    let mut papers = row![].spacing(6);
    for b in PAPERS {
        papers = papers.push(container(ui::small_choice(paper_label(b), c.paper == b).on_press(im(Msg::Paper(b)))).id(id(&format!("whole-paper-{}", b.as_str()))));
    }
    let places = crate::pdf_pick::places(&c.place, &c.pages, None, |pl| im(Msg::Place(pl)));
    let note = text(trf("Die ganze Seite, nicht nur was zu sehen ist: höchstens {} Seiten.", &[&webnotes::MAX_PAGES])).size(12).color(theme::p().muted);
    let buttons = row![ui::btn(tr("Abbrechen"), Kind::Quiet).on_press(im(Msg::Close)), Space::new().width(Length::Fill), container(ui::btn(tr("Einfügen"), Kind::Primary).on_press(im(Msg::Take))).id(id("whole-go"))].align_y(Alignment::Center);
    let col = column![head, what, theme::caption(tr("Format")), formats, theme::caption(tr("Papier")), papers, places, note, buttons].spacing(12);
    container(col).padding(24).width(600).style(theme::panel).into()
}

/// A PDF the page leads to: into the notebook, download, no.
fn pdf_question<'a>(url: &'a str) -> Element<'a, Message> {
    let name = format!("{}.pdf", webnotes::pdf_name(url, ""));
    let col = column![
        row![ui::glyph(Glyph::Pdf, theme::p().text, 26.0), theme::heading(tr("Ein PDF"), 22.0)].spacing(12).align_y(Alignment::Center),
        text(crate::library::fit(&name, 60)).size(15).color(theme::p().text),
        text(webshare::shown(url)).size(13).color(theme::p().muted),
        text(tr("Ins Notizbuch: n0te lädt es herunter, dann wählst du, wohin die Seiten kommen.")).size(13).color(theme::p().muted),
        row![
            container(ui::btn(tr("Abbrechen"), Kind::Quiet).on_press(im(Msg::PdfNo))).id(id("pdf-no")),
            Space::new().width(Length::Fill),
            // pkg2 T: n0te saves it to Downloads itself (with the page's login).
            container(ui::btn(tr("Speichern"), Kind::Secondary).on_press(im(Msg::PdfDownload))).id(id("pdf-download")),
            container(ui::btn(tr("Ins Notizbuch einfügen"), Kind::Primary).on_press(im(Msg::PdfInto))).id(id("pdf-into")),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(10);
    container(col).padding(24).width(520).style(theme::panel).into()
}

// --- what it does ---------------------------------------------------------------------------------------

impl App {
    pub(crate) fn on_into(&mut self, m: Msg) -> Task<Message> {
        // Done in the background: the pages go in, the PDF to the import dialog (also when the
        // pane was closed meanwhile).
        if let Msg::Taken(_) | Msg::Fetched(_) = m {
            if let Screen::Notebook(s) = &mut self.screen
                && let Some(p) = s.web.as_mut()
            {
                p.into.busy = None;
            }
            return match m {
                Msg::Taken(Ok(t)) => self.put_whole(&t),
                // The import dialog with it: which notebook (this one), where.
                Msg::Fetched(Ok(path)) => self.handle(Message::Incoming(crate::importer::Msg::Add(path))),
                Msg::Taken(Err(e)) => {
                    self.say(trf("Nicht eingefügt: {}", &[&e]));
                    Task::none()
                }
                Msg::Fetched(Err(e)) => {
                    self.say(trf("PDF nicht geladen: {}", &[&e]));
                    Task::none()
                }
                _ => Task::none(),
            };
        }
        let read_only = self.read_only();
        let (root, dir) = (self.lib.root().to_path_buf(), self.export_dir.clone());
        let Screen::Notebook(s) = &mut self.screen else { return Task::none() };
        // The notebook beside the page: where the pages go, its main pages for "after …".
        let here = s.panes.first().map(|o| (crate::pdf_pick::page_refs(&o.nb), o.pages.index_of_number(o.pages.current_number(&o.camera)).map(|i| o.pages.pages[i].placed.node.clone())));
        let Some(p) = s.web.as_mut() else { return Task::none() };
        let mut say: Option<String> = None;
        let mut task = Task::none();
        match m {
            Msg::Open => {
                p.tools = None;
                if read_only {
                    say = Some(tr("Nur lesen: hier kommt nichts dazu").into());
                } else if p.into.busy.is_some() {
                    say = Some(tr("Das läuft noch …").into());
                } else if p.view.is_ok() {
                    let (format, paper) = p.into.last.unwrap_or((Format::A4, Background::Blank));
                    let (pages, node) = here.unwrap_or_default();
                    p.into.dialog = Some(Choice { format, paper, place: crate::pdf_pick::default_place(node.as_deref()), pages });
                }
            }
            Msg::Close => p.into.dialog = None,
            Msg::Format(f) => {
                if let Some(c) = p.into.dialog.as_mut() {
                    c.format = f;
                }
            }
            Msg::Paper(b) => {
                if let Some(c) = p.into.dialog.as_mut() {
                    c.paper = b;
                }
            }
            Msg::Place(pl) => {
                if let Some(c) = p.into.dialog.as_mut() {
                    c.place = pl;
                }
            }
            Msg::Take => {
                let (Some(c), Ok(view)) = (p.into.dialog.take(), p.view.as_ref()) else { return Task::none() };
                p.into.last = Some((c.format, c.paper));
                let caption = webshare::share_text(&view.title(), &view.url());
                let source = super::fromweb::source_now(&view.title(), &view.url());
                let (progress, stop) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicBool::new(false)));
                let job = view.whole_page(c.format, progress.clone(), stop.clone());
                p.into.busy = Some(Busy { what: Doing::Taking, progress, stop });
                let (format, paper, place) = (c.format, c.paper, c.place);
                task = Task::perform(
                    crate::dialogs::off_thread(move || -> Result<Arc<Taken>, String> {
                        let page = job()?;
                        let (plan, jpegs) = cut_into_pages(&page, format)?;
                        let lines = n0te_core::websource::lines_on_pages(&page.lines, &plan, page.px_per_css);
                        drop(page);
                        let lib = n0te_core::store::Library::open(&root).map_err(|e| e.to_string())?;
                        let blobs = jpegs.iter().map(|j| lib.put_blob(j).map_err(|e| trf("Speichern fehlgeschlagen: {}", &[&e]))).collect::<Result<Vec<_>, _>>()?;
                        Ok(Arc::new(Taken { plan, blobs, caption, paper, place, source, lines }))
                    }),
                    |r| im(Msg::Taken(r)),
                );
            }
            Msg::Taken(_) | Msg::Fetched(_) => {}
            Msg::Stop => {
                if let Some(b) = &p.into.busy {
                    b.stop.store(true, Ordering::Relaxed);
                }
            }
            Msg::PdfNo => p.into.pdf = None,
            Msg::PdfDownload => {
                // "Speichern": into the Downloads folder, listed in ⋮ › Downloads (pkg2 T).
                if let Some(u) = p.into.pdf.take().filter(|u| webshare::is_web(u)) {
                    task = Task::done(Message::Web(PaneMsg::Files(super::files::Msg::Start(u))));
                }
            }
            Msg::PdfInto => {
                let (Some(url), Ok(view)) = (p.into.pdf.take(), p.view.as_ref()) else { return Task::none() };
                if read_only {
                    say = Some(tr("Nur lesen: hier kommt nichts dazu").into());
                } else if p.into.busy.is_none() {
                    let (progress, stop) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicBool::new(false)));
                    p.into.busy = Some(Busy { what: Doing::Fetching(webnotes::pdf_name(&url, "")), progress: progress.clone(), stop: stop.clone() });
                    let cookies = view.cookies_job(&url);
                    let referer = view.url();
                    task = Task::perform(crate::dialogs::off_thread(move || fetch_pdf(&url, &referer, &cookies(), &dir, &progress, &stop)), |r| im(Msg::Fetched(r)));
                }
            }
        }
        if let Some(t) = say {
            self.say(t);
        }
        task
    }

    /// The pages of the whole page into the notebook beside it (one step of the page undo),
    /// then shown.
    fn put_whole(&mut self, t: &Taken) -> Task<Message> {
        let Some(o) = self.pane() else { return Task::none() };
        let id = o.id.clone();
        let (parent, index) = n0te_core::import::position(&o.nb.outline(true), &t.place);
        let lib = self.lib.clone();
        let mut made: Vec<(String, String)> = Vec::new();
        self.edit_notebook(|nb| {
            made = webnotes::add_pages_from(&lib, nb, &id, parent.as_deref(), index, &t.plan, &t.blobs, t.paper, &t.caption, t.source.as_ref(), &t.lines)?;
            Ok(())
        });
        if made.is_empty() {
            return Task::none();
        }
        let sheets: Vec<String> = made.iter().map(|(_, s)| s.clone()).collect();
        self.changed(&id, Some(&sheets));
        let n = made.len();
        let said = match (n, t.plan.cut) {
            (1, false) => tr("1 Seite eingefügt").to_string(),
            (n, false) => trf("{} Seiten eingefügt", &[&n]),
            (n, true) => trf("{} Seiten eingefügt · die Seite war länger, der Rest fehlt", &[&n]),
        };
        let first = sheets[0].clone();
        let task = self.handle(Message::Jump(first));
        self.say(said);
        task
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wide_picture_is_made_narrower_and_cut_into_tiles_as_jpegs() {
        // 2000 px wide, 100 rows: red above, blue below.
        let mut rgba = Vec::new();
        for y in 0..100 {
            for _ in 0..2000 {
                rgba.extend_from_slice(if y < 50 { &[255, 0, 0, 255] } else { &[0, 0, 255, 255] });
            }
        }
        let (small, w, h) = narrower(rgba, 2000, 100, 1600);
        assert_eq!((w, h), (1600, 80));
        assert_eq!(small.len(), 1600 * 80 * 4);
        let page = WholePage { rgba: small, width: w, height: h, cut: true, lines: Vec::new(), px_per_css: 1.0 };
        let (plan, jpegs) = cut_into_pages(&page, Format::A4).unwrap();
        assert_eq!(plan.pages.len(), 1);
        assert!(plan.cut, "said so when the page was longer");
        assert_eq!(jpegs.len(), 1);
        assert!(jpegs[0].starts_with(&[0xff, 0xd8]));
    }

    #[test]
    fn a_pdf_asked_about_waits_once_and_not_while_one_downloads() {
        let mut s = State::default();
        s.pdf_asked("https://x.org/a.pdf".into());
        s.pdf_asked("https://x.org/b.pdf".into());
        assert_eq!(s.pdf.as_deref(), Some("https://x.org/a.pdf"));
        s.pdf = None;
        s.busy = Some(Busy { what: Doing::Fetching("a".into()), progress: Arc::default(), stop: Arc::default() });
        s.pdf_asked("https://x.org/c.pdf".into());
        assert!(s.pdf.is_none());
        assert!(!s.taking());
    }
}
