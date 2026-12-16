//! Live web pages as pages of the notebook (core `webpage`) in n0te Laptop and n0te Tablet: a
//! page of a fixed format (A4, a tablet's or a laptop's screen, a square) whose paper is a web
//! page, as on the Android tablet.
//!
//! - Each web page in or near the view runs a [`WebView`] of its own off screen (at most
//!   [`webpage::MAX_LIVE`], the ones nearest the middle of the view; the page open full screen
//!   always), laid out at the format's CSS size ([`webpage::viewport`]); the page view draws its
//!   newest picture over the page, under the ink ([`crate::pages`]). The others show their last
//!   picture (the sheet's web snapshot), as do other devices before theirs has loaded.
//! - The mouse and one finger use the web page (click, scroll inside it, type into its fields);
//!   the pen writes on it (n0te Tablet: the real pen comes on its own way, see
//!   `tablet::pen`); two fingers move and zoom the notebook as everywhere.
//! - Its bar above the page's top right corner: Vollbild (the page fills the pane, as a board
//!   opens on its own: `Pages::enter_board`), Aktualisieren, Zurück / Vor in the page, and "…":
//!   Adresse ändern, Im Browser daneben, Im Browser öffnen, Als Bild festhalten.
//! - "Webseite" in "+" and "Als Live-Seite einfügen" in the web pane's "In die Notizen" open
//!   the dialog that makes one (an address, the format): it comes after the page in view and
//!   shows.
//! - A picture of the page is kept in the notebook (JPEG blob, `Sheet::set_web_snapshot`): taken
//!   once it has settled, when it stops running and on "Aktualisieren", at most every 30 s
//!   otherwise. Where the page goes inside (a link clicked, back, forward) becomes the page's
//!   address, so every device shows the same page.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use iced::widget::{button, column, container, pin, row, text};
use iced::{Alignment, Element, Length, Rectangle, Task};
use n0te_core::webpage::{self, Snap};

use crate::app::{App, Message, Screen};
use crate::i18n::{tr, trf};
use crate::split::PaneKey;
use crate::ui::{self, Glyph, Kind};
use crate::web::{Frame, Options, WebInput, WebView};
use crate::{theme, widgets};

/// One web page running here.
pub struct Live {
    pub view: Result<WebView, String>,
    /// Its address as the notebook has it (a page another device moves elsewhere goes along).
    pub url: String,
    /// The CSS size it is laid out at.
    pub css: (u32, u32),
    /// The newest picture's number when it last changed, and when.
    seq: u64,
    changed: Instant,
    opened: Instant,
    /// When this device last kept a picture of it.
    snapped: Option<Instant>,
    /// A picture is wanted as soon as it settles ("Aktualisieren", a new address).
    asked: bool,
    /// A picture of it is being made.
    busy: bool,
}

/// The web pages of a notebook pane that run (in `Pages`, read while drawing and taking input).
#[derive(Default)]
pub struct Webs {
    live: RefCell<HashMap<String, Live>>,
    /// The web page the keyboard goes to (pressed last), by sheet id.
    focus: RefCell<Option<String>>,
}

impl Webs {
    /// The newest picture of web page `sheet` (None: not running, or nothing drawn yet).
    pub fn frame(&self, sheet: &str) -> Option<Frame> {
        self.live.borrow().get(sheet).and_then(|l| l.view.as_ref().ok()).and_then(|v| v.frame())
    }

    /// Whether web page `sheet` runs here (its picture may not have come yet).
    pub fn is_live(&self, sheet: &str) -> bool {
        self.live.borrow().get(sheet).is_some_and(|l| l.view.is_ok())
    }

    /// How many web pages run.
    pub fn running(&self) -> usize {
        self.live.borrow().len()
    }

    /// What web page `sheet`'s engine said last.
    pub fn state(&self, sheet: &str) -> Option<crate::web::State> {
        self.live.borrow().get(sheet).and_then(|l| l.view.as_ref().ok()).map(|v| v.state())
    }

    /// The CSS size web page `sheet` runs at.
    pub fn css(&self, sheet: &str) -> Option<(u32, u32)> {
        self.live.borrow().get(sheet).map(|l| l.css)
    }

    /// The owner's own input for web page `sheet` (CSS px of the page).
    pub fn input(&self, sheet: &str, i: WebInput) {
        if let Some(v) = self.live.borrow().get(sheet).and_then(|l| l.view.as_ref().ok()) {
            v.input(i);
        }
    }

    /// The web page the keyboard goes to.
    pub fn focus(&self) -> Option<String> {
        self.focus.borrow().clone()
    }

    /// The keyboard goes to web page `sheet` now (None: to none of them).
    pub fn set_focus(&self, sheet: Option<&str>) {
        let mut f = self.focus.borrow_mut();
        if f.as_deref() == sheet {
            return;
        }
        let live = self.live.borrow();
        if let Some(v) = f.as_deref().and_then(|s| live.get(s)).and_then(|l| l.view.as_ref().ok()) {
            v.focus(false);
        }
        if let Some(v) = sheet.and_then(|s| live.get(s)).and_then(|l| l.view.as_ref().ok()) {
            v.focus(true);
        }
        *f = sheet.map(str::to_string);
    }

    /// Whether the focused web page has a field to type into (the input method may come).
    pub fn typing(&self) -> bool {
        self.focus().and_then(|s| self.state(&s)).is_some_and(|s| s.editable)
    }

    fn view_of<R>(&self, sheet: &str, f: impl FnOnce(&WebView) -> R) -> Option<R> {
        self.live.borrow().get(sheet).and_then(|l| l.view.as_ref().ok()).map(f)
    }
}

/// What the app keeps of web pages beside the panes: the dialog and the bar's menu.
#[derive(Default)]
pub struct Ui {
    pub dialog: Option<Dialog>,
    /// The "…" menu of a web page's bar: its pane, the page's sheet and node, the button (window).
    pub menu: Option<(PaneKey, String, String, Rectangle)>,
    /// Last pictures of pages that stopped running, to keep (made at the next tick).
    leaving: Vec<(String, String, Frame, (u32, u32))>,
}

/// "Webseite einfügen" (a new web page) or "Adresse ändern" (one there): an address or a search,
/// the format.
#[derive(Debug, Clone, PartialEq)]
pub struct Dialog {
    pub pane: PaneKey,
    pub typed: String,
    pub format: &'static str,
    /// Changing this page (node, sheet id); None: a new one.
    pub page: Option<(String, String)>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// A web page changed (a new picture, loaded …), from the engines.
    Changed,
    /// Every second while web pages run: pages to start and stop, pictures due.
    Tick,
    /// A picture of page (notebook, sheet) made: JPEG, or nothing.
    Snapped(String, String, Option<Vec<u8>>),
    /// pkg2 Q: what web page `sheet` of notebook `nb` is (its source) and the text it shows
    /// (`websource::TEXT_JS`'s answer, its view's CSS width), read with its picture.
    Read(String, String, Option<(n0te_core::websource::Source, String, f32)>),
    /// "Webseite" in "+": the dialog, empty.
    New,
    /// "Als Live-Seite einfügen" in the web pane: the dialog with the pane's page.
    FromPane,
    /// The dialog: what is typed, the format, make it / change it, close it.
    Typed(String),
    Format(&'static str),
    Insert,
    Cancel,
    /// A web page's bar (sheet id): full screen on / off, reload, back, forward.
    Full(String, bool),
    Reload(String),
    Back(String),
    Forward(String),
    /// Its "…" menu at the button (sheet, node), or closed.
    Menu(Option<(String, String, Rectangle)>),
    /// From the menu: change the address (node, sheet), the page in the web pane beside, in the
    /// system's browser, the page as a picture for good (node, sheet).
    Address(String, String),
    Beside(String),
    Browser(String),
    Freeze(String, String),
}

pub fn wm(m: Msg) -> Message {
    Message::WebPage(m)
}

/// A control of a web page's bar ("full", "reload", "back", "forward", "more") or of the
/// dialog ("address", "insert", "format-<id>") or menu ("address-change", "beside", "browser",
/// "freeze").
pub fn id(what: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-webpage-{what}"))
}

/// What the app listens to while web pages run: their news and a tick each second.
pub fn subscription(app: &App) -> iced::Subscription<Message> {
    let any = matches!(&app.screen, Screen::Notebook(s) if s.panes.iter().any(|o| o.pages.webs.running() > 0 || o.pages.pages.iter().any(|p| p.placed.spec.is_web())));
    if !any {
        return iced::Subscription::none();
    }
    iced::Subscription::batch([crate::web::subscription().map(|_| wm(Msg::Changed)), iced::Subscription::run(ticks).map(|_| wm(Msg::Tick))])
}

/// A tick each second.
fn ticks() -> iced::futures::channel::mpsc::UnboundedReceiver<()> {
    let (tx, rx) = iced::futures::channel::mpsc::unbounded();
    std::thread::spawn(move || {
        while tx.unbounded_send(()).is_ok() {
            std::thread::sleep(Duration::from_secs(1));
        }
    });
    rx
}

/// "Webseite" in "+".
pub fn add_item() -> (Glyph, String, Option<Message>) {
    (Glyph::WebPage, tr("Webseite").to_string(), Some(wm(Msg::New)))
}

/// "Als Live-Seite einfügen" in the web pane's "In die Notizen".
pub fn pane_item<'a>() -> Element<'a, Message> {
    let words = column![text(tr("Als Live-Seite einfügen")).size(15), text(tr("Die Webseite als Seite im Notizbuch, die mitläuft")).size(12).color(theme::p().muted)].spacing(2);
    container(button(row![ui::glyph(Glyph::WebPage, theme::p().text, 22.0), words].spacing(14).align_y(Alignment::Center)).padding([10, 16]).width(Length::Fill).on_press(wm(Msg::FromPane)).style(ui::item_style(false))).id(crate::web::pane::id("live-page")).into()
}

// --- the bar on each web page --------------------------------------------------------------------

/// The bar's size (px; Android's LivePages.BAR_W_DP / BAR_H_DP).
const BAR_W: f32 = 270.0;
const BAR_H: f32 = 44.0;
/// A page narrower than this on the screen (px) gets no bar.
const MIN_PAGE: f32 = 220.0;

/// Over the pages of pane `o`: each web page's bar above its top right corner (while the page
/// is large enough to use), in the pane's own coordinates.
pub fn layers<'a>(app: &'a App, o: &'a crate::app::Open) -> Vec<Element<'a, Message>> {
    let full = o.pages.board.as_ref().map(|b| b.sheet_id.as_str());
    let mut out = Vec::new();
    for (p, at) in bar_places(o) {
        let state = o.pages.webs.state(&p.sheet_id);
        let on_full = full.is_some();
        let tool = |g: Glyph, on: bool, enabled: bool, m: Option<Msg>, what: &str, tip: &'static str| -> Element<'a, Message> {
            widgets::tip(container(ui::tool(g, on, enabled).on_press_maybe(m.filter(|_| enabled).map(wm))).id(id(what)), tr(tip))
        };
        let sheet = p.sheet_id.clone();
        let node = p.node.clone();
        let more = {
            let (s, n) = (sheet.clone(), node.clone());
            widgets::tip(container(widgets::anchored(ui::tool(Glyph::Menu, app.webpages.menu.as_ref().is_some_and(|m| m.1 == sheet), true), move |at| wm(Msg::Menu(Some((s.clone(), n.clone(), at)))))).id(id("more")), tr("Mehr"))
        };
        let loading = state.as_ref().is_some_and(|s| s.loading);
        let host = container(text(webpage::title(p.spec.web.as_deref().unwrap_or_default())).size(12).color(theme::p().muted).wrapping(text::Wrapping::None)).width(Length::Fill).clip(true).padding(iced::Padding { left: 6.0, ..iced::Padding::ZERO });
        let bar = row![
            host,
            tool(Glyph::Back, false, state.as_ref().is_some_and(|s| s.can_back), Some(Msg::Back(sheet.clone())), "back", "Zurück"),
            tool(Glyph::Forward, false, state.as_ref().is_some_and(|s| s.can_forward), Some(Msg::Forward(sheet.clone())), "forward", "Vor"),
            tool(Glyph::Reload, loading, state.is_some(), Some(Msg::Reload(sheet.clone())), "reload", "Aktualisieren"),
            if on_full { tool(Glyph::Restore, true, true, Some(Msg::Full(sheet.clone(), false)), "full", "Vollbild beenden") } else { tool(Glyph::Maximize, false, true, Some(Msg::Full(sheet.clone(), true)), "full", "Vollbild") },
            more,
        ]
        .spacing(0)
        .align_y(Alignment::Center);
        let bar = container(bar).padding([3, 3]).width(Length::Fixed(BAR_W)).height(Length::Fixed(BAR_H)).style(|_| container::Style { background: Some(theme::alpha(theme::p().surface, 0.94).into()), border: iced::Border { radius: 22.0.into(), ..Default::default() }, ..Default::default() });
        // (Solid to the pointer: a press on it never reaches the page under it.)
        out.push(pin(iced::widget::opaque(bar)).x(at.x).y(at.y).into());
    }
    out
}

/// Each web page's bar in pane `o` and where it goes (pane coordinates): right-aligned to the
/// page just above it (on it while its top is out of view), for pages in view large enough to
/// use (the one full screen alone).
fn bar_places(o: &crate::app::Open) -> Vec<(&n0te_core::layout::Placed, iced::Point)> {
    let cam = o.camera;
    if cam.viewport.width <= 0.0 || o.slides.is_some() {
        return Vec::new();
    }
    let view = cam.view_rect();
    let full = o.pages.board.as_ref().map(|b| b.sheet_id.as_str());
    o.pages
        .pages
        .iter()
        .map(|p| &p.placed)
        .filter(|p| p.spec.is_web() && full.is_none_or(|f| f == p.sheet_id) && p.rect.intersects(&view) && p.rect.width() * cam.zoom >= MIN_PAGE)
        .map(|p| {
            let right = (p.rect.x1 - cam.x) * cam.zoom;
            let top = (p.rect.y0 - cam.y) * cam.zoom;
            let bottom = (p.rect.y1 - cam.y) * cam.zoom;
            let x = (right - BAR_W).clamp(4.0, (cam.viewport.width - BAR_W - 4.0).max(4.0));
            let y = (top - BAR_H - 2.0).clamp(4.0, (bottom - BAR_H).max(4.0));
            (p, iced::Point::new(x, y))
        })
        .collect()
}

/// Where the web pages' bars are in the window: the pen taps them like a finger (n0te Tablet's
/// ink areas leave them out).
pub fn bar_rects(o: &crate::app::Open) -> Vec<Rectangle> {
    bar_places(o).into_iter().map(|(_, at)| Rectangle::new(iced::Point::new(o.camera.origin.x + at.x, o.camera.origin.y + at.y), iced::Size::new(BAR_W, BAR_H))).collect()
}

/// Whether the web pages' dialog or a bar's menu is open (the pen writes nowhere meanwhile).
pub fn asking(app: &App) -> bool {
    app.webpages.dialog.is_some() || app.webpages.menu.is_some()
}

/// The open "…" menu of a web page's bar and where (window), for the editor's layers.
pub fn menu(app: &App) -> Option<(Element<'_, Message>, Rectangle)> {
    let (key, sheet, node, at) = app.webpages.menu.clone()?;
    let to = |m: Msg| Message::Pane(key, Box::new(wm(m)));
    let item = |g: Glyph, title: &'static str, sub: &'static str, m: Message, what: &str| -> Element<'_, Message> {
        let words = column![text(tr(title)).size(15), text(tr(sub)).size(12).color(theme::p().muted)].spacing(2);
        container(button(row![ui::glyph(g, theme::p().text, 22.0), words].spacing(14).align_y(Alignment::Center)).padding([10, 16]).width(Length::Fill).on_press(m).style(ui::item_style(false))).id(id(what)).into()
    };
    let mut items = vec![ui::section(tr("Webseite"))];
    let read_only = match &app.screen {
        Screen::Notebook(s) => s.pane(key).is_some_and(|o| app.read_only_nb(&o.id)),
        Screen::Library => true,
    };
    if !read_only {
        items.push(item(Glyph::Link, "Adresse ändern", "Eine andere Seite oder ein anderes Format", to(Msg::Address(node.clone(), sheet.clone())), "address-change"));
    }
    items.push(item(Glyph::Split, "Im Browser daneben", "Die Seite im Browser neben dem Notizbuch", to(Msg::Beside(sheet.clone())), "beside"));
    items.push(item(Glyph::Globe, "Im Browser öffnen", "Im Browser des Systems", to(Msg::Browser(sheet.clone())), "browser"));
    if !read_only {
        items.push(ui::divider());
        items.push(item(Glyph::Picture, "Als Bild festhalten", "Die Seite bleibt, wie sie jetzt ist (ein Bild)", to(Msg::Freeze(node, sheet)), "freeze"));
    }
    Some((ui::menu(320.0, items), at))
}

/// The dialog: an address or a search, the format.
pub fn dialog(d: &Dialog) -> Element<'_, Message> {
    let title = if d.page.is_some() { tr("Adresse ändern") } else { tr("Webseite einfügen") };
    let field = ui::field(tr("Adresse oder Suche"), &d.typed).id(id("address")).on_input(|t| wm(Msg::Typed(t))).on_submit(wm(Msg::Insert));
    let mut formats = row![].spacing(6).align_y(Alignment::Center);
    for f in webpage::FORMATS {
        formats = formats.push(container(ui::small_choice(tr(f.name), d.format == f.id).on_press(wm(Msg::Format(f.id)))).id(id(&format!("format-{}", f.id))));
    }
    let ok = webpage_address(&d.typed).is_some();
    let go = container(ui::btn(if d.page.is_some() { tr("Ändern") } else { tr("Einfügen") }, Kind::Primary).on_press_maybe(ok.then(|| wm(Msg::Insert)))).id(id("insert"));
    let col = column![
        theme::heading(title, 22.0),
        field,
        column![theme::caption(tr("Format")), formats.wrap().vertical_spacing(8)].spacing(8),
        text(tr("Die Seite läuft im Notizbuch mit: mit Maus oder Finger bedienen, mit dem Stift darauf schreiben.")).size(12).color(theme::p().muted),
        crate::shelf::buttons(vec![ui::btn(tr("Abbrechen"), Kind::Quiet).on_press(wm(Msg::Cancel)).into(), go.into()]),
    ]
    .spacing(14);
    container(col).padding(26).width(Length::Fixed(560.0)).style(theme::panel).into()
}

/// What the dialog's address field makes of what is typed: a web address (a host or a search
/// becomes one), or None.
fn webpage_address(typed: &str) -> Option<String> {
    n0te_core::webshare::address(typed)
}

// --- what it does --------------------------------------------------------------------------------

/// How long a page may keep changing before its picture is taken anyway (a page that never
/// rests: a video, an animation).
const RESTLESS: Duration = Duration::from_secs(20);

impl App {
    pub(crate) fn on_web_page(&mut self, m: Msg) -> Task<Message> {
        match m {
            Msg::Changed => {
                crate::web::seen();
                self.web_pages_follow();
                self.web_pages_tick()
            }
            Msg::Tick => {
                self.web_pages_follow();
                self.web_pages_tick()
            }
            Msg::Snapped(nb, sheet, jpeg) => {
                self.web_snapped(&nb, &sheet, jpeg);
                Task::none()
            }
            Msg::Read(nb, sheet, info) => {
                self.web_read(&nb, &sheet, info);
                Task::none()
            }
            Msg::New => {
                self.chrome.menu = None;
                self.open_web_dialog(String::new(), None)
            }
            Msg::FromPane => {
                let url = match &mut self.screen {
                    Screen::Notebook(s) => s.web.as_mut().map(|p| {
                        p.tools = None;
                        p.url()
                    }),
                    Screen::Library => None,
                };
                self.open_web_dialog(url.filter(|u| n0te_core::webshare::is_web(u)).unwrap_or_default(), None)
            }
            Msg::Typed(t) => {
                if let Some(d) = &mut self.webpages.dialog {
                    d.typed = t;
                }
                Task::none()
            }
            Msg::Format(f) => {
                if let Some(d) = &mut self.webpages.dialog {
                    d.format = f;
                }
                Task::none()
            }
            Msg::Cancel => {
                self.webpages.dialog = None;
                Task::none()
            }
            Msg::Insert => self.web_dialog_done(),
            Msg::Full(sheet, on) => {
                self.webpages.menu = None;
                self.web_full(&sheet, on);
                Task::none()
            }
            Msg::Reload(sheet) => {
                let o = self.pane();
                if let Some(o) = o {
                    o.pages.webs.view_of(&sheet, |v| v.reload());
                    if let Some(l) = o.pages.webs.live.borrow_mut().get_mut(&sheet) {
                        l.asked = true;
                    }
                }
                Task::none()
            }
            Msg::Back(sheet) => {
                if let Some(o) = self.pane() {
                    o.pages.webs.view_of(&sheet, |v| v.back());
                }
                Task::none()
            }
            Msg::Forward(sheet) => {
                if let Some(o) = self.pane() {
                    o.pages.webs.view_of(&sheet, |v| v.forward());
                }
                Task::none()
            }
            Msg::Menu(at) => {
                let key = match &self.screen {
                    Screen::Notebook(s) => s.key(),
                    Screen::Library => return Task::none(),
                };
                self.webpages.menu = match at {
                    Some((sheet, node, r)) if self.webpages.menu.as_ref().is_none_or(|m| m.1 != sheet) => Some((key, sheet, node, r)),
                    _ => None,
                };
                Task::none()
            }
            Msg::Address(node, sheet) => {
                self.webpages.menu = None;
                let Some(o) = self.pane() else { return Task::none() };
                let Some(p) = o.pages.pages.iter().find(|p| p.placed.sheet_id == sheet).map(|p| p.placed.clone()) else { return Task::none() };
                let format = webpage::format_of(p.spec.width, p.spec.height).map_or(webpage::DEFAULT_FORMAT, |f| f.id);
                let url = o.pages.webs.state(&sheet).map(|s| s.url).filter(|u| n0te_core::webshare::is_web(u)).or(p.spec.web.clone()).unwrap_or_default();
                let task = self.open_web_dialog(url, Some((node, sheet)));
                if let Some(d) = &mut self.webpages.dialog {
                    d.format = format;
                }
                task
            }
            Msg::Beside(sheet) => {
                self.webpages.menu = None;
                let url = self.web_page_url(&sheet);
                match url {
                    Some(u) => self.open_web(&u),
                    None => Task::none(),
                }
            }
            Msg::Browser(sheet) => {
                self.webpages.menu = None;
                if let Some(u) = self.web_page_url(&sheet) {
                    // (Tests have no service and open nothing outside.)
                    if !self.offline {
                        let _ = n0te_platform::open_path(&u);
                    }
                    self.say(trf("Öffne {}", &[&u]));
                }
                Task::none()
            }
            Msg::Freeze(node, sheet) => {
                self.webpages.menu = None;
                self.web_freeze(&node, &sheet);
                Task::none()
            }
        }
    }

    /// Where web page `sheet` of the pane is now (the engine's address once it runs).
    fn web_page_url(&self, sheet: &str) -> Option<String> {
        let o = self.pane()?;
        let live = o.pages.webs.state(sheet).map(|s| s.url).filter(|u| n0te_core::webshare::is_web(u));
        live.or_else(|| o.pages.pages.iter().find(|p| p.placed.sheet_id == sheet).and_then(|p| p.placed.spec.web.clone()))
    }

    fn open_web_dialog(&mut self, typed: String, page: Option<(String, String)>) -> Task<Message> {
        let Screen::Notebook(s) = &self.screen else { return Task::none() };
        if page.is_none() && self.read_only() {
            self.say(tr("Nur lesen: hier kommt nichts dazu"));
            return Task::none();
        }
        self.webpages.dialog = Some(Dialog { pane: s.key(), typed, format: webpage::DEFAULT_FORMAT, page });
        Task::batch([iced::widget::operation::focus(id("address")), iced::widget::operation::select_all(id("address"))])
    }

    /// "Einfügen" / "Ändern" in the dialog.
    fn web_dialog_done(&mut self) -> Task<Message> {
        let Some(d) = self.webpages.dialog.clone() else { return Task::none() };
        let Some(url) = webpage_address(&d.typed) else { return Task::none() };
        self.webpages.dialog = None;
        let key = d.pane;
        self.in_pane(key, |app| match &d.page {
            Some((node, sheet)) => app.web_change(node, sheet, &url, d.format),
            None => {
                app.web_insert(&url, d.format);
            }
        });
        Task::none()
    }

    /// A new web page at `url` in format `format`, after the page in view (shown); its sheet id.
    pub(crate) fn web_insert(&mut self, url: &str, format: &str) -> Option<String> {
        let spec = webpage::new_spec(url, format)?;
        let o = self.pane()?;
        let at = o.pages.index_of_number(o.pages.current_number(&o.camera)).map(|i| o.pages.pages[i].placed.clone());
        let (parent, index) = crate::pdf::position_after(&o.nb, at.as_ref().map(|p| p.node.as_str()));
        let mut made = None;
        self.edit_notebook(|nb| {
            made = Some(nb.add_sheet(parent.as_deref(), index, &spec)?.1);
            Ok(())
        });
        let sheet = made?;
        if let Some(o) = self.pane_mut()
            && let Some(i) = o.pages.page_of_sheet(&sheet)
        {
            let r = o.pages.pages[i].placed.rect;
            o.camera = whole_page(o.camera, r);
        }
        self.web_pages_follow();
        self.say(tr("Webseite eingefügt"));
        Some(sheet)
    }

    /// "Adresse ändern": web page `node` shows `url` in `format` now (every device follows).
    fn web_change(&mut self, node: &str, sheet: &str, url: &str, format: &str) {
        let f = webpage::format(format).copied();
        self.edit_notebook(|nb| {
            nb.set_web(node, Some(url))?;
            if let Some(f) = f {
                nb.set_size(node, f.width, f.height)?;
            }
            Ok(())
        });
        if let Some(o) = self.pane() {
            let navigated = o.pages.webs.view_of(sheet, |v| v.navigate(url)).unwrap_or(false);
            if let Some(l) = o.pages.webs.live.borrow_mut().get_mut(sheet)
                && navigated
            {
                l.url = url.to_string();
                l.asked = true;
            }
        }
        self.web_pages_follow();
    }

    /// "Als Bild festhalten": the web page becomes an ordinary page with its last picture on it.
    fn web_freeze(&mut self, node: &str, sheet: &str) {
        if self.read_only() {
            self.say(tr("Nur lesen: hier kommt nichts dazu"));
            return;
        }
        // Its picture as it is now, if it runs (else the one kept).
        let nb = self.notebook_id().unwrap_or_default();
        let fresh = self.pane().and_then(|o| {
            let f = o.pages.webs.frame(sheet)?;
            let css = o.pages.webs.css(sheet)?;
            let (w, _) = webpage::snapshot_size(css.0, css.1);
            crate::web::encode_jpeg(&f.rgba, f.info.width, f.info.height, w, webpage::SNAPSHOT_QUALITY)
        });
        if let Some(j) = fresh {
            self.web_snapped(&nb, sheet, Some(j));
        }
        if let Some(o) = self.pane_mut() {
            if o.pages.board.as_ref().is_some_and(|b| b.sheet_id == sheet)
                && let Some(c) = o.pages.exit_board(o.camera)
            {
                o.camera = c;
            }
            o.pages.webs.live.borrow_mut().remove(sheet);
            o.pages.webs.set_focus(None);
        }
        self.edit_sheet(sheet, |s| s.freeze_web_snapshot().map(|_| ()));
        self.edit_notebook(|n| n.set_web(node, None));
        self.say(tr("Als Bild festgehalten"));
    }

    /// Full screen for web page `sheet` (as a board opens on its own), or back to the pages.
    fn web_full(&mut self, sheet: &str, on: bool) {
        if crate::mode() == crate::Mode::Tablet {
            self.tablet.selection = None;
            if on {
                self.set_loupe(false);
            }
        }
        let Some(o) = self.pane_mut() else { return };
        if !on || o.pages.board.is_some() {
            if let Some(c) = o.pages.exit_board(o.camera) {
                o.camera = c;
            }
            if !on {
                return;
            }
        }
        if let Some(c) = o.pages.enter_board(sheet, o.camera) {
            o.camera = c;
        }
        self.web_pages_follow();
    }

    /// Esc: closes the dialog or the bar's menu, or leaves a web page's full screen; false when
    /// there was none of them.
    pub(crate) fn web_page_escape(&mut self) -> bool {
        if self.webpages.dialog.take().is_some() || self.webpages.menu.take().is_some() {
            return true;
        }
        let Some(o) = self.pane_mut() else { return false };
        let web = o.pages.board.as_ref().is_some_and(|b| o.pages.pages.iter().any(|p| p.placed.sheet_id == b.sheet_id && p.placed.spec.is_web()));
        if !web || o.pages.webs.focus().is_some() {
            return false;
        }
        if let Some(c) = o.pages.exit_board(o.camera) {
            o.camera = c;
        }
        true
    }

    /// Starts the web pages in or near each pane's view and stops the others (their last
    /// picture waits to be kept); a page another device moved elsewhere goes there.
    pub(crate) fn web_pages_follow(&mut self) {
        let data = self.persist_settings.then(crate::web::data_dir);
        let Screen::Notebook(s) = &self.screen else { return };
        for o in s.panes.iter() {
            let webs = &o.pages.webs;
            let pages: Vec<(String, n0te_core::ink::Rect)> = o.pages.pages.iter().filter(|p| p.placed.spec.is_web()).map(|p| (p.placed.sheet_id.clone(), p.placed.rect)).collect();
            if pages.is_empty() && webs.running() == 0 {
                continue;
            }
            let keep = o.pages.board.as_ref().map(|b| b.sheet_id.clone()).or_else(|| webs.focus());
            let want = if o.camera.viewport.width > 0.0 && o.slides.is_none() { webpage::live_pages(&pages, o.camera.view_rect(), webpage::MAX_LIVE, keep.as_deref()) } else { Vec::new() };
            // The others stop (the last picture of each kept, once it has one).
            let gone: Vec<String> = webs.live.borrow().keys().filter(|k| !want.contains(k)).cloned().collect();
            for sheet in gone {
                let Some(l) = webs.live.borrow_mut().remove(&sheet) else { continue };
                if webs.focus().as_deref() == Some(sheet.as_str()) {
                    *webs.focus.borrow_mut() = None;
                }
                let has_one = o.pages.has_web_snapshot(&sheet);
                if let Ok(v) = &l.view
                    && let Some(f) = v.frame()
                    && webpage::snapshot_due(Snap::Leaving, l.snapped.map(|t| t.elapsed().as_millis() as i64), has_one)
                {
                    self.webpages.leaving.push((o.id.clone(), sheet.clone(), f, l.css));
                }
            }
            for sheet in want {
                let Some(p) = o.pages.pages.iter().find(|p| p.placed.sheet_id == sheet) else { continue };
                let Some(url) = p.placed.spec.web.clone() else { continue };
                let css = webpage::viewport(p.placed.spec.width, p.placed.spec.height);
                let mut live = webs.live.borrow_mut();
                match live.get_mut(&sheet) {
                    Some(l) => {
                        if let Ok(v) = &l.view {
                            // Another format: laid out anew.
                            if l.css != css {
                                l.css = css;
                                v.resize(css.0, css.1, 0.0);
                            }
                            // Moved elsewhere (another device, "Adresse ändern"): it goes there.
                            if l.url != url {
                                v.navigate(&url);
                                l.url = url;
                                l.asked = true;
                            }
                        }
                    }
                    None => {
                        let view = WebView::open(&url, &Options { data_dir: data.clone(), width: css.0, height: css.1, scale: 0.0, private: false });
                        let now = Instant::now();
                        live.insert(sheet.clone(), Live { view, url, css, seq: 0, changed: now, opened: now, snapped: None, asked: false, busy: false });
                    }
                }
            }
        }
    }

    /// Pictures due (settled, or kept from pages that stopped), and where a page went inside
    /// (a link, back, forward) becomes its address.
    pub(crate) fn web_pages_tick(&mut self) -> Task<Message> {
        let mut tasks: Vec<Task<Message>> = std::mem::take(&mut self.webpages.leaving).into_iter().map(|(nb, sheet, f, css)| snap_task(nb, sheet, f, css)).collect();
        let mut moved: Vec<(String, String, String)> = Vec::new();
        let read_only: Vec<String> = self.joined.iter().filter(|j| !j.write).map(|j| j.notebook.clone()).collect();
        let Screen::Notebook(s) = &self.screen else { return Task::batch(tasks) };
        for o in s.panes.iter() {
            let mine = !read_only.contains(&o.id);
            let mut live = o.pages.webs.live.borrow_mut();
            for (sheet, l) in live.iter_mut() {
                let Ok(v) = &l.view else { continue };
                let st = v.state();
                let seq = st.frame.as_ref().map_or(0, |f| f.info.seq);
                if seq != l.seq {
                    l.seq = seq;
                    l.changed = Instant::now();
                }
                let Some(page) = o.pages.pages.iter().find(|p| p.placed.sheet_id == *sheet) else { continue };
                // Gone somewhere else inside the page: its address now (every device follows).
                if mine && !st.loading && n0te_core::webshare::is_web(&st.url) && st.url != l.url && !moved.iter().any(|m| m.1 == *sheet) {
                    l.url = st.url.clone();
                    moved.push((o.id.clone(), sheet.clone(), page.placed.node.clone()));
                }
                let Some(f) = st.frame.filter(|_| !st.loading && !l.busy && mine) else { continue };
                let quiet = l.changed.elapsed() >= Duration::from_millis(webpage::SETTLE_MS as u64);
                let restless = l.snapped.unwrap_or(l.opened).elapsed() >= RESTLESS;
                if !(quiet || restless) {
                    continue;
                }
                let why = if l.asked { Snap::Asked } else { Snap::Settled };
                if webpage::snapshot_due(why, l.snapped.map(|t| t.elapsed().as_millis() as i64), o.pages.has_web_snapshot(sheet)) && !f.is_blank() {
                    l.asked = false;
                    l.busy = true;
                    l.snapped = Some(Instant::now());
                    tasks.push(snap_task(o.id.clone(), sheet.clone(), f, l.css));
                    // pkg2 Q: its source and text with it (the "Quellen", the search).
                    tasks.push(read_task(o.id.clone(), sheet.clone(), v, l.css.0 as f32));
                }
            }
        }
        // Where the pages went: their addresses, quietly (no step to undo).
        for (nb, sheet, node) in moved {
            let url = match &self.screen {
                Screen::Notebook(s) => s.panes.iter().find(|o| o.id == nb).and_then(|o| o.pages.webs.live.borrow().get(&sheet).map(|l| l.url.clone())),
                Screen::Library => None,
            };
            if let Some(u) = url
                && let Some(key) = self.key_of_notebook(&nb)
            {
                self.in_pane(key, |app| app.edit_notebook_quietly(|n| n.set_web(&node, Some(&u))));
            }
        }
        Task::batch(tasks)
    }

    fn key_of_notebook(&self, nb: &str) -> Option<PaneKey> {
        match &self.screen {
            Screen::Notebook(s) => s.panes.iter().find(|o| o.id == nb).map(|o| o.key),
            Screen::Library => None,
        }
    }

    /// A picture of web page `sheet` of notebook `nb` made: kept as the page's picture (not a
    /// step to undo; nothing for guests who only read).
    fn web_snapped(&mut self, nb: &str, sheet: &str, jpeg: Option<Vec<u8>>) {
        if let Screen::Notebook(s) = &self.screen {
            for o in s.panes.iter().filter(|o| o.id == nb) {
                if let Some(l) = o.pages.webs.live.borrow_mut().get_mut(sheet) {
                    l.busy = false;
                }
            }
        }
        let Some(jpeg) = jpeg else { return };
        if self.read_only_nb(nb) {
            return;
        }
        let size = match &self.screen {
            Screen::Notebook(s) => s.panes.iter().find(|o| o.id == nb).and_then(|o| o.pages.pages.iter().find(|p| p.placed.sheet_id == sheet)).map(|p| (p.placed.spec.width, p.placed.spec.height)),
            Screen::Library => None,
        };
        let Some((w, h)) = size else { return };
        let Ok(blob) = self.lib.put_blob(&jpeg) else { return };
        if crate::mode() == crate::Mode::Tablet {
            self.edit_kept(nb, sheet, |s| s.set_web_snapshot(&blob, w, h).map(|_| ()));
            return;
        }
        let Ok(s) = self.lib.load_sheet(nb, sheet) else { return };
        if s.set_web_snapshot(&blob, w, h).unwrap_or(false) {
            self.store_sheet(nb, sheet, &s);
        }
    }
}

impl App {
    /// pkg2 Q: web page `sheet`'s source and the text it showed, kept with it (no step to undo;
    /// nothing for guests who only read).
    fn web_read(&mut self, nb: &str, sheet: &str, info: Option<(n0te_core::websource::Source, String, f32)>) {
        let Some((src, json, css_w)) = info else { return };
        if self.read_only_nb(nb) {
            return;
        }
        let size = match &self.screen {
            Screen::Notebook(s) => s.panes.iter().find(|o| o.id == nb).and_then(|o| o.pages.pages.iter().find(|p| p.placed.sheet_id == sheet)).map(|p| (p.placed.spec.width, p.placed.spec.height)),
            Screen::Library => None,
        };
        let Some((w, h)) = size else { return };
        let lines = n0te_core::websource::lines_in_view(&n0te_core::websource::parse_lines(&json), css_w, w, h);
        let keep = |s: &n0te_core::sheet::Sheet| -> n0te_core::Result<bool> { Ok(s.set_page_source(&src)? | s.set_web_lines(&lines)?) };
        if crate::mode() == crate::Mode::Tablet {
            self.edit_kept(nb, sheet, |s| keep(s).map(|_| ()));
            return;
        }
        let Ok(s) = self.lib.load_sheet(nb, sheet) else { return };
        if keep(&s).unwrap_or(false) {
            self.store_sheet(nb, sheet, &s);
        }
    }
}

/// The camera that shows page `r` whole with its bar above it (below the top of the view),
/// in the middle of what is left.
pub fn whole_page(c: crate::pages::Camera, r: n0te_core::ink::Rect) -> crate::pages::Camera {
    let top = BAR_H + 12.0;
    let room_h = (c.viewport.height - top - 16.0).max(1.0);
    let zoom = ((c.viewport.width - 48.0).max(1.0) / r.width().max(1.0)).min(room_h / r.height().max(1.0)).clamp(crate::pages::MIN_ZOOM, crate::pages::MAX_ZOOM);
    let below = top + ((room_h - r.height() * zoom).max(0.0)) / 2.0;
    crate::pages::Camera { x: r.x0 + r.width() / 2.0 - c.viewport.width / zoom / 2.0, y: r.y0 - below / zoom, zoom, ..c }
}

/// pkg2 Q: reads what web page `sheet` shows (its title, address, the text in view) off the
/// UI thread.
fn read_task(nb: String, sheet: String, v: &WebView, css_w: f32) -> Task<Message> {
    let (title, url) = (v.title(), v.url());
    let job = v.script_job(n0te_core::websource::text_script(true), std::time::Duration::from_secs(15));
    Task::perform(
        crate::dialogs::off_thread(move || crate::web::fromweb::source_now(&title, &url).map(|src| (src, job().unwrap_or_default(), css_w))),
        move |r| wm(Msg::Read(nb.clone(), sheet.clone(), r)),
    )
}

/// Makes the JPEG of a web page's picture off the UI thread.
fn snap_task(nb: String, sheet: String, f: Frame, css: (u32, u32)) -> Task<Message> {
    let (w, _) = webpage::snapshot_size(css.0, css.1);
    Task::perform(crate::dialogs::off_thread(move || crate::web::encode_jpeg(&f.rgba, f.info.width, f.info.height, w, webpage::SNAPSHOT_QUALITY)), move |j| wm(Msg::Snapped(nb.clone(), sheet.clone(), j)))
}
