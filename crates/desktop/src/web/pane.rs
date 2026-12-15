//! The web pane's look and what its controls do, as the Android app's WebPane: beside the
//! notebook in the split (in place of a second notebook), its bar at the top — back, forward,
//! reload (stop while it loads), the address (lock + host; a click opens it for typing an
//! address or a search, the recent pages that fit under it), "Geteilt" while shared, + (a new
//! tab at the search's page, ready for typing; two or more show as a strip under the bar),
//! "In die Notizen"
//! (a picture of the page, a cut-out of it, its link), the browser, swap, close — a thin line
//! under it while the page loads, and the page below as a card (16 px corners, 8 px from the
//! edges). The page is a picture ([`super::Frame`]); the pane's mouse, fingers, pen and keys go
//! into it as [`WebInput`] (a finger drag scrolls, a tap clicks).

use std::time::Instant;

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, mouse};
use iced::keyboard::{self, Key as IKey, key::Named};
use iced::widget::{Space, button, column, container, opaque, row, stack, text};
use iced::{Alignment, Border, Color, Element, Event, Length, Padding, Point, Rectangle, Size, Task, Theme};

use super::{Button, Cursor, Frame, Key, Mods, Options, Outside, Phase, WebInput, WebView};
use crate::app::{App, Message, Screen};
use crate::i18n::{tr, trf};
use crate::ui::{self, Glyph};
use crate::shared_page::{SharedPane, Sharer};
use crate::{theme, widgets};
use n0te_core::webmark::{self, Drawing, MarkKind, WebMark};
use n0te_core::webshare;

/// A web page beside the notebook, with tabs: the one shown is `view` (also what is shared),
/// the others wait in `tabs`.
pub struct Pane {
    /// The page shown, or why this computer can't show it here.
    pub view: Result<WebView, String>,
    /// The address it was opened at (what "Im Browser öffnen" opens without an engine).
    pub asked: String,
    /// The other tabs in the strip's order; the one shown has place `at` among them.
    pub tabs: Vec<Tab>,
    pub at: usize,
    /// Where cookies and logins stay (new tabs open with it).
    data_dir: Option<std::path::PathBuf>,
    /// Its place: 0 left (top when upright), 1 right (bottom).
    pub slot: usize,
    /// "In die Notizen" is open, at this control (window).
    pub tools: Option<Rectangle>,
    /// A cut-out is being framed.
    pub snip: bool,
    /// When a link last went to the system (one every 2 s at most: a page can't flood it).
    handed: Option<Instant>,
    /// Shared with the notebook's guests (shared_page.rs), while it is.
    pub sharing: Option<Sharing>,
    /// "Mit Gästen teilen?" is asked (guests who may write would use the page).
    pub asking: bool,
    /// The notebook's invites (asked when the page opened): who it could be shared with.
    pub invites: Vec<crate::live::Invite>,
    /// What the page asked to open outside n0te that waits for the owner's word (one shown at a
    /// time, at most [`MAX_ASKS`] waiting).
    pub asks: std::collections::VecDeque<Outside>,
    /// When the page finished loading while no picture of it had come (cleared by a picture).
    pub loaded_at: Option<Instant>,
    /// Who typed into the shared page last and when (the badge says "… tippt" for a moment).
    pub typist: Option<(String, Instant)>,
    /// The shared badge's menu is open, at the badge (window).
    pub badge: Option<Rectangle>,
    /// The guest whose press on the shared page came last (their field, their keyboard).
    pub pressed_by: Option<String>,
    /// The address bar open for typing: what is typed so far (None: it shows the host).
    pub editing: Option<String>,
    /// The page last kept among the recent addresses (each kept once it has loaded).
    kept: String,
    /// Marking the page with the pen ("Markieren"), while it is on (core `webmark`).
    pub marking: Option<Marking>,
    /// How it marked last (kept while the pane is open).
    pub mark_look: (MarkKind, u32),
    /// Guests' numbers in the page's marks.
    markers: webmark::Markers,
    /// The address the page's marks are on (another one clears them).
    marks_url: String,
    /// Where the page card is (window): the pen marks there (n0te Tablet).
    pub card: std::cell::Cell<Rectangle>,
}

/// Marking a page (the owner's pane, a guest's view of a shared page): what is drawn now, and
/// the last stroke's points with when each came (shown over the page at once, until its
/// picture has them).
pub struct Marking {
    pub drawing: Drawing,
    pub tail: Tail,
}

impl Marking {
    pub fn new(kind: MarkKind, colour: u32) -> Marking {
        Marking { drawing: Drawing::new(kind, colour), tail: Tail::default() }
    }

    /// A point of the pen (page px): what goes out ([`Drawing::point`]), the tail following.
    pub fn point(&mut self, phase: Phase, x: f32, y: f32) -> Vec<WebMark> {
        let marks = self.drawing.point(phase, x, y);
        if phase == Phase::Down {
            // (A stroke still on ends first: the new one's pieces come last.)
            let id = match marks.last() {
                Some(WebMark::Draw { stroke, .. }) => Some(*stroke),
                _ => None,
            };
            self.tail = Tail { id, kind: self.drawing.kind, colour: self.drawing.colour, ..Tail::default() };
        }
        let now = Instant::now();
        for m in &marks {
            if let WebMark::Draw { stroke, points, .. } = m
                && Some(*stroke) == self.tail.id
            {
                self.tail.pts.extend_from_slice(points);
                self.tail.at.extend(std::iter::repeat_n(now, points.len()));
            }
        }
        marks
    }

    /// The stroke being drawn is given up: its number (to take it off the page).
    pub fn cancel(&mut self) -> Option<u32> {
        self.tail = Tail::default();
        self.drawing.cancel()
    }
}

/// The newest stroke's points as they came (page px), shown over the page until its picture
/// has them.
#[derive(Debug, Clone, Default)]
pub struct Tail {
    id: Option<u32>,
    pub pts: Vec<[f32; 2]>,
    at: Vec<Instant>,
    pub kind: MarkKind,
    pub colour: u32,
}

impl Tail {
    /// Its points that came within `within` (and the one before, to join them), if any.
    pub fn newest(&self, within: std::time::Duration) -> Option<(Vec<[f32; 2]>, MarkKind, u32)> {
        let since = self.at.iter().position(|t| t.elapsed() < within)?;
        Some((self.pts.get(since.saturating_sub(1)..)?.to_vec(), self.kind, self.colour))
    }

    /// Whether some of it still shows (a redraw is due once it is gone).
    pub fn showing(&self, within: std::time::Duration) -> bool {
        self.at.last().is_some_and(|t| t.elapsed() < within + std::time::Duration::from_millis(150))
    }
}

/// How long the stroke being drawn shows over the page as n0te draws it (the page's picture
/// has it by then).
const TAIL: std::time::Duration = std::time::Duration::from_millis(250);

/// How long the badge says who typed after their last key.
pub const TYPING: std::time::Duration = std::time::Duration::from_millis(2500);

/// A tab not shown: its page (running on behind) and the address it was opened at.
pub struct Tab {
    pub view: Result<WebView, String>,
    pub asked: String,
}

/// At most this many tabs in a pane.
pub const MAX_TABS: usize = 8;

impl Tab {
    fn title(&self) -> String {
        self.view.as_ref().map(|v| v.title()).unwrap_or_else(|_| self.asked.clone())
    }
}

/// The page shared with the guests of a notebook: what goes out ([`Sharer`], to the sync
/// service), the last picture handed over.
pub struct Sharing {
    pub sharer: Sharer,
    seen: u64,
    /// Guests with write rights may type into the page ("Gäste dürfen tippen", on by default):
    /// off, their keys and text are dropped here (clicks and scrolling still go).
    pub typing: bool,
}

/// The pane's page as sharing sees it (shared_page's [`SharedPane`]).
struct Shared<'a> {
    view: &'a WebView,
    seen: &'a mut u64,
}

impl SharedPane for Shared<'_> {
    fn url(&self) -> String {
        self.view.url()
    }
    fn title(&self) -> String {
        self.view.title()
    }
    fn page_size(&self) -> (u32, u32) {
        self.view.size()
    }
    fn take_frame(&mut self) -> Option<(bytes::Bytes, u32, u32)> {
        let f = self.view.frame().filter(|f| f.info.seq != *self.seen)?;
        *self.seen = f.info.seq;
        Some((f.rgba.clone(), f.info.width, f.info.height))
    }
    fn input(&mut self, input: WebInput) {
        // Checked by the sync engine already; made safe here once more.
        let (w, h) = self.view.size();
        if let Some(i) = webshare::for_guest(input, w, h) {
            self.view.guest_input(i);
        }
    }
}

impl Drop for Pane {
    /// Closed (or replaced, or the notebook left): the guests' copies close too.
    fn drop(&mut self) {
        if let Some(mut s) = self.sharing.take() {
            s.sharer.stop();
        }
    }
}

impl Pane {
    /// Opens `url` in a new page (cookies and logins kept in `data_dir`, None: kept nowhere).
    pub fn open(url: &str, data_dir: Option<std::path::PathBuf>) -> Pane {
        let opts = Options { data_dir: data_dir.clone(), width: 800, height: 700, scale: 0.0 };
        Pane { view: WebView::open(url, &opts), asked: url.trim().to_string(), tabs: Vec::new(), at: 0, data_dir, slot: 1, tools: None, snip: false, handed: None, sharing: None, asking: false, invites: Vec::new(), asks: std::collections::VecDeque::new(), loaded_at: None, typist: None, badge: None, pressed_by: None, editing: None, kept: String::new(), marking: None, mark_look: (MarkKind::Marker, webmark::COLOURS[0]), markers: webmark::Markers::default(), marks_url: url.trim().to_string(), card: std::cell::Cell::new(Rectangle::default()) }
    }

    /// Sends what changed to the guests (address, title, a picture when one is due).
    fn tick(&mut self) {
        let (Some(sh), Ok(view)) = (self.sharing.as_mut(), self.view.as_ref()) else { return };
        let mut seen = sh.seen;
        let mut pane = Shared { view, seen: &mut seen };
        sh.sharer.tick(&mut pane, Instant::now());
        sh.seen = seen;
        // Its state for the viewers: may they type, whose field has the focus, who typed.
        let field = if view.state().editable && !view.owners_focus() { self.pressed_by.clone().unwrap_or_default() } else { String::new() };
        let typist = self.typist.as_ref().filter(|(_, t)| t.elapsed() < TYPING).map(|(n, _)| n.clone()).unwrap_or_default();
        sh.sharer.state(sh.typing, &field, &typist);
    }

    /// How many tabs (the one shown among them).
    pub fn tab_count(&self) -> usize {
        self.tabs.len() + 1
    }

    /// The title of the tab at strip place `i`.
    pub fn tab_title(&self, i: usize) -> String {
        match i.cmp(&self.at) {
            std::cmp::Ordering::Equal => self.title(),
            std::cmp::Ordering::Less => self.tabs.get(i).map(Tab::title).unwrap_or_default(),
            std::cmp::Ordering::Greater => self.tabs.get(i - 1).map(Tab::title).unwrap_or_default(),
        }
    }

    /// The tab shown, taken out (its place stays `at`).
    fn take_shown(&mut self, with: Tab) -> Tab {
        let old = Tab { view: std::mem::replace(&mut self.view, with.view), asked: std::mem::replace(&mut self.asked, with.asked) };
        // A new page: its own pictures, its own questions.
        self.loaded_at = None;
        self.asks.clear();
        self.tools = None;
        self.snip = false;
        if let Some(sh) = self.sharing.as_mut() {
            sh.seen = 0;
        }
        // (Its marks stay on its page; a stroke being drawn ends.)
        if let Some(m) = self.marking.as_mut() {
            m.cancel();
        }
        self.marks_url = self.url();
        old
    }

    /// The pen (or the mouse) marking at (`x`, `y`), page px: what it drew goes into the page.
    pub fn draw(&mut self, phase: Phase, x: f32, y: f32) {
        let (Some(m), Ok(view)) = (self.marking.as_mut(), self.view.as_ref()) else { return };
        let (w, h) = view.size();
        let (x, y) = (x.clamp(0.0, w as f32), y.clamp(0.0, h as f32));
        let marks = m.point(phase, x, y);
        for mk in &marks {
            view.mark(0, mk);
        }
    }

    /// The stroke being drawn is given up (the system took the pen): off the page.
    pub fn draw_cancel(&mut self) {
        if let (Some(m), Ok(view)) = (self.marking.as_mut(), self.view.as_ref())
            && let Some(id) = m.cancel()
        {
            view.drop_mark(0, id);
        }
    }

    /// What of the stroke being drawn shows over the page (its newest points: the page's
    /// picture has the rest), page px.
    fn tail(&self) -> Option<(Vec<[f32; 2]>, MarkKind, u32)> {
        self.marking.as_ref()?.tail.newest(TAIL)
    }

    /// A guest's mark (from the sync service, checked there) into the page, as theirs.
    fn guest_mark(&mut self, guest: &str, mark: WebMark) {
        let Ok(view) = self.view.as_ref() else { return };
        let (w, h) = view.size();
        if let Some(m) = webmark::for_guest(mark, w, h) {
            view.mark(self.markers.of(guest), &m);
        }
    }

    /// Where the pen marks (the page card, window), while marking.
    pub fn ink_area(&self) -> Option<Rectangle> {
        self.marking.as_ref().map(|_| self.card.get()).filter(|r| r.width > 0.0 && r.height > 0.0)
    }

    /// The marking strip over the card (window), where the pen taps instead of marking.
    pub fn strip_area(&self) -> Option<Rectangle> {
        let c = self.ink_area()?;
        Some(Rectangle { x: c.x + (c.width - PILL.width) / 2.0 - 8.0, y: c.y + c.height - PILL_ROOM - 8.0, width: PILL.width + 16.0, height: PILL.height + 16.0 })
    }

    /// A new tab with `url` right of the one shown, shown (false: too many already).
    pub fn new_tab(&mut self, url: &str) -> bool {
        if self.tab_count() >= MAX_TABS {
            return false;
        }
        let opts = Options { data_dir: self.data_dir.clone(), width: 800, height: 700, scale: 0.0 };
        let fresh = Tab { view: WebView::open(url, &opts), asked: url.trim().to_string() };
        // The size the shown one has (the new one takes its place).
        if let (Ok(old), Ok(new)) = (&self.view, &fresh.view) {
            let (w, h) = old.size();
            new.resize(w, h, 0.0);
        }
        let old = self.take_shown(fresh);
        self.tabs.insert(self.at, old);
        self.at += 1;
        true
    }

    /// Shows the tab at strip place `i`.
    pub fn show_tab(&mut self, i: usize) {
        if i == self.at || i >= self.tab_count() {
            return;
        }
        let k = if i < self.at { i } else { i - 1 };
        let next = self.tabs.remove(k);
        let old = self.take_shown(next);
        let k = if i < self.at { self.at - 1 } else { self.at };
        self.tabs.insert(k, old);
        self.at = i;
    }

    /// Closes the tab at strip place `i`; false when it was the last (the pane closes then).
    pub fn close_tab(&mut self, i: usize) -> bool {
        if self.tabs.is_empty() {
            return false;
        }
        if i == self.at {
            // Its right neighbour shows (the left one at the end).
            let k = if self.at < self.tabs.len() { self.at } else { self.at - 1 };
            let next = self.tabs.remove(k);
            self.at = k;
            drop(self.take_shown(next));
        } else if i < self.tab_count() {
            let k = if i < self.at { i } else { i - 1 };
            self.tabs.remove(k);
            if i < self.at {
                self.at -= 1;
            }
        }
        true
    }

    /// The page's address now (what was asked for while there is no page).
    pub fn url(&self) -> String {
        self.view.as_ref().map(|v| v.url()).unwrap_or_else(|_| self.asked.clone())
    }

    pub fn title(&self) -> String {
        self.view.as_ref().map(|v| v.title()).unwrap_or_else(|_| self.asked.clone())
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// The page changed (a new picture, its title …): from the engines (web::subscription).
    Changed,
    Back,
    Forward,
    Reload,
    Stop,
    /// The press of a control that opens a menu (its anchor says where: [`Msg::Tools`]).
    Pressed,
    /// "In die Notizen" opened at a control (window) or closed.
    Tools(Option<Rectangle>),
    /// A picture of the page onto the notebook's page in view.
    Picture,
    /// Framing a cut-out: start, stop.
    Snip(bool),
    /// The cut-out's frame (page px in the page card).
    Snipped(Rectangle),
    /// The page's title and address as a text box onto the page in view.
    LinkToNotes,
    CopyLink,
    /// The page in the system's browser.
    Browser,
    Swap,
    Close,
    /// "Mit Gästen teilen" / "Teilen beenden" (asks first when guests may write).
    Share,
    /// The question answered: share (and don't ask again on this device), or not.
    ShareOk(bool),
    /// While shared: time to send what changed (a picture held back by the pace).
    Tick,
    /// The page's request to open a link or a download outside n0te: yes or no.
    Outside(bool),
    /// The shared badge's menu opened at the badge (window) or closed.
    Badge(Option<Rectangle>),
    /// "Gäste dürfen tippen" on or off (while shared).
    GuestsType(bool),
    /// A new tab (at the search's page, the address bar ready), show the tab at a strip
    /// place, close one.
    NewTab,
    ShowTab(usize),
    CloseTab(usize),
    /// "+" → Browser: the search's page beside the notebook (a new tab if a page is open), the
    /// address bar ready for typing.
    Start,
    /// The address bar opened for typing (the address there, selected) or closed.
    Edit(bool),
    /// What is typed into the address bar.
    Typed(String),
    /// Enter in the address bar: the address, or a search for what was typed.
    Go,
    /// A recent page picked under the address bar.
    GoTo(String),
    /// "Markieren" on or off: the pen (the mouse) marks the page instead of using it.
    Mark(bool),
    /// How it marks: marker, pen or laser; the colour.
    MarkKind(MarkKind),
    MarkColour(u32),
    /// "Alle löschen": every mark off the page.
    ClearMarks,
    /// The mouse (or the pen) marking at a point of the page (page px).
    Draw(Phase, f32, f32),
}

fn wm(m: Msg) -> Message {
    Message::Web(m)
}

/// A control of the bar ("back", "forward", "reload", "address", "notes", "browser", "swap",
/// "close") or of the menu ("picture", "snip", "link", "copy").
pub fn id(what: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-web-{what}"))
}

/// The page card.
pub fn page_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-web-page")
}

/// What the pane listens to: its page's news (new pictures, title, address) and, while it is
/// shared, a tick ten times a second (a picture the pace held back still goes out).
pub fn subscription(app: &App) -> iced::Subscription<Message> {
    let Screen::Notebook(s) = &app.screen else { return iced::Subscription::none() };
    // A stroke shown over a page (the owner's, a guest's) goes once its picture has it: a redraw then.
    let tail = s.web.as_ref().and_then(|p| p.marking.as_ref()).is_some_and(|m| m.tail.showing(TAIL)) || app.shared.viewer.as_ref().and_then(|v| v.marking.as_ref()).is_some_and(|m| m.tail.showing(crate::shared_page::TAIL));
    let ticks = || iced::Subscription::run(share_ticks).map(|_| wm(Msg::Tick));
    let Some(p) = &s.web else { return if tail { ticks() } else { iced::Subscription::none() } };
    let news = super::subscription().map(|_| wm(Msg::Changed));
    match p.sharing.is_some() || tail {
        true => iced::Subscription::batch([news, ticks()]),
        false => news,
    }
}

fn share_ticks() -> iced::futures::channel::mpsc::UnboundedReceiver<()> {
    let (tx, rx) = iced::futures::channel::mpsc::unbounded();
    std::thread::spawn(move || {
        while tx.unbounded_send(()).is_ok() {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    });
    rx
}

// --- how it looks ---------------------------------------------------------------------------------

/// The pane: bar, loading line, the page card (or why there is none).
pub fn view<'a>(app: &'a App, p: &'a Pane) -> Element<'a, Message> {
    let state = p.view.as_ref().ok().map(|v| v.state());
    // Sharing with the notebook's guests: the button when someone could see it (only in our own
    // notebooks), a small badge while it is shared.
    let nb = beside(app).unwrap_or_default();
    let owner = !app.joined.iter().any(|j| j.notebook == nb);
    let share = (p.sharing.is_some() || (owner && state.is_some() && crate::shared_page::anyone(&app.guests, &p.invites, &nb))).then_some(p.sharing.is_some());
    // Shared: a small badge in the address (who types, what guests can do).
    let typing = p.typist.as_ref().filter(|(_, t)| t.elapsed() < TYPING).map(|(who, _)| who.as_str());
    let badge = p.sharing.as_ref().map(|_| crate::shared_page::shared_badge(crate::shared_page::writers(&app.guests, &p.invites, &nb), typing));
    let bar = bar(p, state.as_ref(), share, badge);
    let loading = state.as_ref().is_some_and(|s| s.loading && s.progress > 0.0 && s.progress < 1.0);
    let progress = state.as_ref().map_or(0.0, |s| s.progress);
    // Loading: a thin line under the bar.
    let line: Element<'a, Message> = if loading {
        let red = container(Space::new()).width(Length::FillPortion(((progress * 1000.0) as u16).max(1))).height(2).style(|_| container::Style {
            background: Some(theme::p().accent.into()),
            border: Border { radius: 1.0.into(), ..Default::default() },
            ..Default::default()
        });
        row![red, Space::new().width(Length::FillPortion((((1.0 - progress) * 1000.0) as u16).max(1)))].into()
    } else {
        Space::new().height(2).into()
    };
    let card: Element<'a, Message> = match (&p.view, state) {
        (Ok(_), Some(s)) if s.failed.is_some() => missing(p, s.failed.unwrap_or_default()),
        // Loaded, but the engine gives no picture of it: the browser instead of a blank page.
        (Ok(_), Some(s)) if no_pictures(p.loaded_at.map(|t| t.elapsed()), s.frame.is_some()) => missing(p, tr("Der Browser dieses Systems gibt kein Bild der Seite").into()),
        (Ok(v), Some(s)) => {
            // A field a guest tapped is theirs: the owner's keyboard stays away.
            let page = Element::from(Page { view: v, frame: s.frame, cursor: s.cursor, editable: s.editable && v.owners_focus(), marking: p.marking.is_some(), tail: p.tail(), card: &p.card });
            let page = container(page).id(page_id());
            if p.snip { stack![page, Element::from(Snip { from: None }), snip_hint()].into() } else { page.into() }
        }
        (Err(why), _) => missing(p, why.clone()),
        (Ok(_), None) => Space::new().into(),
    };
    // Marking: its strip floats over the page's bottom (the page keeps its size).
    let card = match marking(p) {
        Some(strip) => stack![card, strip].into(),
        None => card,
    };
    // Typing an address: the recent pages that fit, over the top of the page.
    let card = match suggestions(app, p) {
        Some(list) => stack![card, list].into(),
        None => card,
    };
    column![
        container(bar).padding(Padding { top: 8.0, right: 10.0, bottom: 0.0, left: 10.0 }),
        strip(p),
        container(line).padding([0, 22]),
        ask(p),
        container(card).padding(Padding { top: 6.0, right: 8.0, bottom: 8.0, left: 8.0 }).width(Length::Fill).height(Length::Fill),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// How many recent pages show under the address bar.
const SUGGESTED: usize = 6;

/// Under the address bar while it is open: the recent pages that fit what is typed (a click
/// goes there).
fn suggestions<'a>(app: &'a App, p: &'a Pane) -> Option<Element<'a, Message>> {
    let typed = p.editing.as_deref()?;
    let fits = webshare::suggest(&app.settings.web_recent, typed, SUGGESTED);
    if fits.is_empty() {
        return None;
    }
    let mut col = column![].spacing(2);
    for (i, u) in fits.into_iter().enumerate() {
        let shown = webshare::shown_full(&u);
        let line = row![ui::glyph(Glyph::Globe, theme::p().muted, 14.0), text(shown).size(13).color(theme::p().text).wrapping(text::Wrapping::None)].spacing(10).align_y(Alignment::Center);
        let b = button(container(line).clip(true)).padding([7, 12]).width(Length::Fill).on_press(wm(Msg::GoTo(u))).style(ui::item_style(false));
        col = col.push(container(b).id(id(&format!("suggest-{i}"))));
    }
    let panel = container(col).padding(6).max_width(560).style(ui::menu_style);
    Some(container(opaque(panel)).padding(Padding { top: 4.0, right: 12.0, bottom: 0.0, left: 12.0 }).width(Length::Fill).into())
}

/// The tabs under the bar (two or more): each its title and ✕; the one shown stands out.
fn strip<'a>(p: &'a Pane) -> Element<'a, Message> {
    if p.tab_count() < 2 {
        return Space::new().into();
    }
    let mut tabs = row![].spacing(4).align_y(Alignment::Center);
    for i in 0..p.tab_count() {
        let on = i == p.at;
        let title: String = p.tab_title(i).chars().take(24).collect();
        let close = widgets::tip(
            button(container(ui::glyph(Glyph::Close, theme::p().muted, 12.0)).center(20)).padding(0).width(20).height(20).on_press(wm(Msg::CloseTab(i))).style(ui::item_style(false)),
            tr("Tab schließen"),
        );
        let pill = button(row![text(title).size(12).wrapping(text::Wrapping::None), close].spacing(4).align_y(Alignment::Center))
            .padding(Padding { top: 3.0, right: 4.0, bottom: 3.0, left: 10.0 })
            .on_press(wm(Msg::ShowTab(i)))
            .style(move |_, status| button::Style {
                background: Some(if on { theme::p().surface } else { theme::alpha(theme::p().chrome, if matches!(status, button::Status::Hovered) { 0.9 } else { 0.6 }) }.into()),
                text_color: if on { theme::p().text } else { theme::p().muted },
                border: Border { radius: 12.0.into(), ..Default::default() },
                ..Default::default()
            });
        tabs = tabs.push(container(pill).id(id(&format!("tab-{i}"))).max_width(220));
    }
    let tabs = iced::widget::scrollable(tabs).direction(iced::widget::scrollable::Direction::Horizontal(iced::widget::scrollable::Scrollbar::new().width(2).scroller_width(2)));
    container(tabs).padding(Padding { top: 5.0, right: 16.0, bottom: 0.0, left: 16.0 }).into()
}

/// While marking: how (marker, pen, laser), the colour, "Alle löschen", end — a strip floating
/// over the page's bottom (Android's), [`PILL`] wide, [`PILL_ROOM`] from the bottom.
fn marking<'a>(p: &'a Pane) -> Option<Element<'a, Message>> {
    let m = p.marking.as_ref()?;
    let strip = strip_of(m.drawing.kind, m.drawing.colour, tr("Alle löschen"), |k| wm(Msg::MarkKind(k)), |c| wm(Msg::MarkColour(c)), wm(Msg::ClearMarks), wm(Msg::Mark(false)), &id, Length::Fixed(PILL.width));
    Some(container(opaque(strip)).align_bottom(Length::Fill).center_x(Length::Fill).padding(Padding { bottom: PILL_ROOM - PILL.height, ..Padding::ZERO }).into())
}

/// The floating marking strip's size (px) and how far its top is above the card's bottom.
const PILL: Size = Size::new(448.0, 44.0);
const PILL_ROOM: f32 = 60.0;

/// The marking strip (the owner's and a guest's): kinds, colours, clear, end; ids from `id_of`
/// ("mark-marker", "mark-colour-0", "mark-clear", "mark-end" …), `width` wide.
#[allow(clippy::too_many_arguments)]
pub fn strip_of<'a, M: Clone + 'a>(kind: MarkKind, colour: u32, clear: &'a str, on_kind: impl Fn(MarkKind) -> M, on_colour: impl Fn(u32) -> M, on_clear: M, on_end: M, id_of: &dyn Fn(&str) -> iced::widget::Id, width: Length) -> Element<'a, M> {
    let mut r = row![].spacing(2).align_y(Alignment::Center);
    for (k, g, label) in [(MarkKind::Marker, Glyph::Marker, tr("Marker")), (MarkKind::Pen, Glyph::Pen, tr("Stift")), (MarkKind::Laser, Glyph::Laser, tr("Laser"))] {
        r = r.push(widgets::tip(container(ui::tool(g, k == kind, true).on_press(on_kind(k))).id(id_of(&format!("mark-{}", k.name()))), label));
    }
    r = r.push(ui::bar_divider());
    for (i, c) in webmark::COLOURS.iter().enumerate() {
        r = r.push(container(ui::swatch(mark_colour(*c), *c == colour).on_press(on_colour(*c))).id(id_of(&format!("mark-colour-{i}"))));
    }
    r = r.push(ui::bar_divider());
    r = r.push(widgets::tip(container(ui::tool(Glyph::Trash, false, true).on_press(on_clear)).id(id_of("mark-clear")), clear));
    r = r.push(Space::new().width(Length::Fill));
    r = r.push(widgets::tip(container(ui::tool(Glyph::Close, false, true).on_press(on_end)).id(id_of("mark-end")), tr("Markieren beenden")));
    container(r).padding([3, 6]).width(width).style(ui::bar_style(24.0)).into()
}

/// A mark's colour (0xAARRGGBB) for iced.
pub fn mark_colour(c: u32) -> Color {
    Color::from_rgb8((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// What the page asked to open outside n0te, while it waits for the owner's word: "Die Seite
/// möchte … öffnen / herunterladen", Nein / Öffnen (one at a time).
fn ask<'a>(p: &'a Pane) -> Element<'a, Message> {
    let Some(o) = p.asks.front() else { return Space::new().into() };
    let what: String = o.url.chars().take(80).collect();
    let line = if o.download { trf("Die Seite möchte {} herunterladen", &[&what]) } else { trf("Die Seite möchte {} öffnen", &[&what]) };
    let row = row![
        ui::glyph(if o.download { Glyph::Down } else { Glyph::Link }, theme::p().text, 18.0),
        text(line).size(13).color(theme::p().text).width(Length::Fill),
        container(ui::btn(tr("Nein"), ui::Kind::Quiet).on_press(wm(Msg::Outside(false)))).id(id("ask-no")),
        container(ui::btn(tr("Öffnen"), ui::Kind::Primary).on_press(wm(Msg::Outside(true)))).id(id("ask-open")),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    container(container(row).padding([6, 12]).style(ui::menu_style)).padding(Padding { top: 6.0, right: 10.0, bottom: 0.0, left: 10.0 }).into()
}

/// The notebook beside the web page (the one its guests see it in).
fn beside(app: &App) -> Option<String> {
    match &app.screen {
        Screen::Notebook(s) => s.panes.first().map(|o| o.id.clone()),
        Screen::Library => None,
    }
}

/// The bar, as a browser's (WebBar).
fn bar<'a>(p: &'a Pane, s: Option<&super::State>, share: Option<bool>, badge: Option<Element<'a, Message>>) -> Element<'a, Message> {
    let ok = s.is_some();
    let tool = |g: Glyph, label: &'static str, what: &str, on: Option<Msg>, selected: bool| -> Element<'a, Message> {
        let mut b = ui::tool(g, selected, on.is_some());
        if let Some(m) = on {
            b = b.on_press(wm(m));
        }
        widgets::tip(container(b).id(id(what)), label)
    };
    let back = tool(Glyph::Back, tr("Zurück"), "back", s.filter(|s| s.can_back).map(|_| Msg::Back), false);
    let forward = tool(Glyph::Forward, tr("Vor"), "forward", s.filter(|s| s.can_forward).map(|_| Msg::Forward), false);
    let reload = if s.is_some_and(|s| s.loading) { tool(Glyph::Close, tr("Laden abbrechen"), "reload", Some(Msg::Stop), false) } else { tool(Glyph::Reload, tr("Neu laden"), "reload", ok.then_some(Msg::Reload), false) };
    // The address: a lock for https, the host; a click opens it for typing (an address or a
    // search; Enter goes there, ✕ closes it).
    let address: Element<'a, Message> = match &p.editing {
        Some(typed) => {
            let field = iced::widget::text_input(tr("Adresse oder Suche"), typed)
                .id(id("address-input"))
                .on_input(|t| wm(Msg::Typed(t)))
                .on_submit(wm(Msg::Go))
                .size(14)
                .padding([9, 14])
                .style(theme::field);
            let cancel = widgets::tip(
                button(container(ui::glyph(Glyph::Close, theme::p().muted, 14.0)).center(30)).padding(0).width(30).height(30).on_press(wm(Msg::Edit(false))).style(ui::item_style(false)),
                tr("Abbrechen"),
            );
            container(row![field, cancel].spacing(4).align_y(Alignment::Center)).padding([0, 4]).width(Length::Fill).id(id("address")).into()
        }
        None => {
            let url = p.url();
            let secure = url.trim().to_ascii_lowercase().starts_with("https://");
            let shown = row![
                ui::glyph(if secure { Glyph::Lock } else { Glyph::Globe }, theme::p().muted, 15.0),
                text(webshare::shown(&url)).size(14).color(theme::p().text).wrapping(text::Wrapping::None),
            ]
            .spacing(7)
            .align_y(Alignment::Center);
            let shown = button(container(shown).padding([0, 12]).center_y(38).clip(true))
                .padding(0)
                .width(Length::Fill)
                .on_press(wm(Msg::Edit(true)))
                .style(|_, status| button::Style {
                    background: Some(theme::alpha(theme::p().chrome, if matches!(status, button::Status::Hovered | button::Status::Pressed) { 0.85 } else { 0.7 }).into()),
                    text_color: theme::p().text,
                    border: Border { radius: 19.0.into(), ..Default::default() },
                    ..Default::default()
                });
            widgets::tip(container(shown).padding([0, 4]).width(Length::Fill).id(id("address")), tr("Adresse oder Suche eingeben"))
        }
    };
    // Marking with the pen (on: the strip under the bar).
    let mark = tool(Glyph::Marker, tr("Markieren"), "mark", ok.then_some(Msg::Mark(p.marking.is_none())), p.marking.is_some());
    // Into the notes: opens its menu below it.
    let notes = widgets::tip(container(widgets::anchored(ui::tool(Glyph::Camera, p.tools.is_some(), ok).on_press_maybe(ok.then_some(wm(Msg::Pressed))), |r| wm(Msg::Tools(Some(r))))).id(id("notes")), tr("In die Notizen"));
    // Shared: the small badge after the address (a click: guests may type, stop sharing).
    let badge: Element<'a, Message> = match badge {
        Some(b) => container(widgets::anchored(button(b).padding(0).on_press(wm(Msg::Pressed)).style(|_, _| button::Style::default()), |r| wm(Msg::Badge(Some(r))))).id(id("badge")).into(),
        None => Space::new().into(),
    };
    let row = row![
        back,
        forward,
        reload,
        address,
        badge,
        tool(Glyph::Plus, tr("Neuer Tab"), "new-tab", ok.then_some(Msg::NewTab), false),
        mark,
        notes,
        // With guests to share it with: "Mit Gästen teilen" (Android's place, after the notes).
        share.map_or_else(|| Space::new().into(), |on| Element::from(container(crate::shared_page::share_button(on, wm(Msg::Share))).id(id("share")))),
        tool(Glyph::Globe, tr("Im Browser öffnen"), "browser", Some(Msg::Browser), false),
        tool(Glyph::Swap, tr("Seiten tauschen"), "swap", Some(Msg::Swap), false),
        tool(Glyph::Close, tr("Schließen"), "close", Some(Msg::Close), false),
    ]
    .spacing(2)
    .align_y(Alignment::Center);
    container(row).padding([5, 6]).width(Length::Fill).style(ui::bar_style(24.0)).into()
}

/// No page: why, and the browser instead.
fn missing<'a>(p: &'a Pane, why: String) -> Element<'a, Message> {
    let col = column![
        ui::glyph(Glyph::Globe, theme::p().muted, 40.0),
        theme::heading(tr("Webseiten gehen hier nicht"), 20.0),
        text(why).size(14).color(theme::p().muted).align_x(Alignment::Center),
        text(webshare::shown(&p.asked)).size(13).color(theme::p().muted),
        container(button(theme::btn(tr("Im Browser öffnen"))).padding(theme::pad()).on_press(wm(Msg::Browser)).style(theme::accent_button)).id(id("missing-browser")),
    ]
    .spacing(12)
    .align_x(Alignment::Center)
    .max_width(420);
    container(col).center(Length::Fill).style(|_| container::Style { background: Some(theme::p().surface.into()), border: Border { radius: 16.0.into(), ..Default::default() }, ..Default::default() }).into()
}

/// While framing a cut-out: what to do, and ✕.
fn snip_hint<'a>() -> Element<'a, Message> {
    let chip = row![
        text(tr("Rahmen um den Teil ziehen, der in die Notizen soll")).size(13).color(theme::p().on_accent),
        button(container(ui::glyph(Glyph::Close, theme::p().on_accent, 16.0)).center(32)).padding(0).width(32).height(32).on_press(wm(Msg::Snip(false))).style(ui::item_style(false)),
    ]
    .spacing(4)
    .align_y(Alignment::Center);
    let chip = container(chip).padding(Padding { top: 4.0, right: 4.0, bottom: 4.0, left: 14.0 }).style(|_| container::Style { background: Some(theme::p().accent.into()), border: Border { radius: 16.0.into(), ..Default::default() }, ..Default::default() });
    container(opaque(chip)).padding(Padding { top: 14.0, ..Padding::ZERO }).center_x(Length::Fill).into()
}

/// Over everything: "In die Notizen" while it is open.
pub fn layer<'a>(p: &'a Pane) -> Element<'a, Message> {
    // "Mit Gästen teilen?" before the first share to guests who may write.
    if p.asking {
        return stack![crate::ui::scrim_layer(wm(Msg::ShareOk(false))), crate::shared_page::confirm(wm(Msg::ShareOk(false)), wm(Msg::ShareOk(true)))].into();
    }
    // The shared badge's menu: guests may type, stop sharing.
    if let (Some(at), Some(sh)) = (p.badge, p.sharing.as_ref()) {
        let stop = container(button(row![ui::glyph(Glyph::Cast, theme::p().text, 20.0), text(tr("Teilen beenden")).size(15)].spacing(14).align_y(Alignment::Center)).padding([10, 16]).width(Length::Fill).on_press(wm(Msg::Share)).style(ui::item_style(false))).id(id("badge-stop"));
        let menu = ui::menu(
            320.0,
            vec![
                ui::section(tr("Geteilt")),
                container(ui::switch_row(tr("Gäste dürfen tippen"), Some(tr("Gäste mit Schreibrecht tippen in Felder der Seite")), sh.typing, wm(Msg::GuestsType(!sh.typing)))).id(id("badge-typing")).into(),
                ui::divider(),
                stop.into(),
            ],
        );
        return stack![widgets::dismiss(wm(Msg::Badge(None))), widgets::popup(at, opaque(menu))].into();
    }
    let Some(at) = p.tools else { return Space::new().into() };
    let item = |g: Glyph, title: &str, sub: String, m: Msg, what: &str| -> Element<'a, Message> {
        let words = column![text(title.to_string()).size(15), text(sub).size(12).color(theme::p().muted)].spacing(2);
        container(button(row![ui::glyph(g, theme::p().text, 22.0), words].spacing(14).align_y(Alignment::Center)).padding([10, 16]).width(Length::Fill).on_press(wm(m)).style(ui::item_style(false))).id(id(what)).into()
    };
    let menu = ui::menu(
        320.0,
        vec![
            ui::section(tr("In die Notizen")),
            item(Glyph::Camera, tr("Bildschirmfoto"), tr("Was du von der Seite siehst, als Bild auf die Seite im Blick").into(), Msg::Picture, "picture"),
            item(Glyph::Crop, tr("Ausschnitt"), tr("Einen Rahmen um einen Teil der Webseite ziehen").into(), Msg::Snip(true), "snip"),
            item(Glyph::Link, tr("Link"), tr("Titel und Adresse als Text auf die Seite").into(), Msg::LinkToNotes, "link"),
            ui::divider(),
            item(Glyph::Copy, tr("Link kopieren"), webshare::shown(&p.url()), Msg::CopyLink, "copy"),
        ],
    );
    stack![widgets::dismiss(wm(Msg::Tools(None))), widgets::popup(at, opaque(menu))].into()
}

// --- the page --------------------------------------------------------------------------------------

/// How far a finger moves before it scrolls instead of tapping (px).
const SLOP: f32 = 8.0;
/// One line of a mouse wheel (page px).
const LINE: f32 = 40.0;
const RADIUS: f32 = 16.0;
/// At most this many of the page's requests to open something outside wait for an answer.
const MAX_ASKS: usize = 4;
/// A page that finished loading and gave no picture within this long can't be shown here.
pub const FRAME_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// Whether the pane gives up on showing the page (and offers the browser): it finished loading
/// `loaded_for` ago and no picture came within [`FRAME_WAIT`].
pub fn no_pictures(loaded_for: Option<std::time::Duration>, has_frame: bool) -> bool {
    !has_frame && loaded_for.is_some_and(|d| d >= FRAME_WAIT)
}

/// The page's picture, taking the pane's input into the page — or, while marking, the mouse's
/// drags as marks (a finger still scrolls, nothing is clicked), with the newest part of the
/// stroke drawn over the picture at once.
struct Page<'a> {
    view: &'a WebView,
    frame: Option<Frame>,
    cursor: Cursor,
    editable: bool,
    marking: bool,
    /// The stroke being drawn's newest points (page px), its kind and colour.
    tail: Option<(Vec<[f32; 2]>, MarkKind, u32)>,
    /// Where the card is (window), told when it is drawn.
    card: &'a std::cell::Cell<Rectangle>,
}

#[derive(Default)]
struct PageState {
    /// The keyboard goes to the page.
    focused: bool,
    /// A mouse button held since it went down on the page.
    pressed: Option<Button>,
    /// A finger on the page: which, where it went down, where it was last, whether it scrolls.
    finger: Option<(iced::touch::Finger, Point, Point, bool)>,
}

fn mods(m: keyboard::Modifiers) -> Mods {
    Mods { shift: m.shift(), ctrl: m.control(), alt: m.alt(), meta: m.logo() }
}

/// The key a pressed iced key stands for (None: text, or nothing for the page).
fn key_of(key: &IKey, m: keyboard::Modifiers) -> Option<Key> {
    Some(match key.as_ref() {
        IKey::Named(Named::Enter) => Key::Enter,
        IKey::Named(Named::Tab) => Key::Tab,
        IKey::Named(Named::Backspace) => Key::Backspace,
        IKey::Named(Named::Delete) => Key::Delete,
        IKey::Named(Named::Escape) => Key::Escape,
        IKey::Named(Named::ArrowLeft) => Key::Left,
        IKey::Named(Named::ArrowRight) => Key::Right,
        IKey::Named(Named::ArrowUp) => Key::Up,
        IKey::Named(Named::ArrowDown) => Key::Down,
        IKey::Named(Named::Home) => Key::Home,
        IKey::Named(Named::End) => Key::End,
        IKey::Named(Named::PageUp) => Key::PageUp,
        IKey::Named(Named::PageDown) => Key::PageDown,
        IKey::Character(c) if m.control() || m.alt() || m.logo() => Key::Char(c.chars().next()?),
        _ => return None,
    })
}

fn button_of(b: mouse::Button) -> Option<Button> {
    match b {
        mouse::Button::Left => Some(Button::Left),
        mouse::Button::Middle => Some(Button::Middle),
        mouse::Button::Right => Some(Button::Right),
        _ => None,
    }
}

impl Page<'_> {
    fn at(bounds: Rectangle, p: Point) -> (f32, f32) {
        (p.x - bounds.x, p.y - bounds.y)
    }

    fn set_focus(&self, st: &mut PageState, on: bool) {
        if st.focused != on {
            st.focused = on;
            self.view.focus(on);
        }
    }
}

impl Widget<Message, Theme, iced::Renderer> for Page<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<PageState>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(PageState::default())
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }
    fn layout(&mut self, _tree: &mut Tree, _renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let size = limits.max();
        // The page's visible area is the card (a new size only when it changed).
        if size.width >= 16.0 && size.height >= 16.0 && size.width.is_finite() && size.height.is_finite() {
            self.view.resize(size.width.round() as u32, size.height.round() as u32, 0.0);
        }
        layout::Node::new(size)
    }
    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, _renderer: &iced::Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, _viewport: &Rectangle) {
        let st = tree.state.downcast_mut::<PageState>();
        let b = layout.bounds();
        let send = |i: WebInput| self.view.input(i);
        if self.marking && self.mark(st, event, b, cursor, shell) {
            return;
        }
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(btn)) => {
                let Some(pos) = cursor.position_over(b) else {
                    self.set_focus(st, false);
                    return;
                };
                let Some(button) = button_of(*btn) else { return };
                self.set_focus(st, true);
                let (x, y) = Self::at(b, pos);
                st.pressed = Some(button);
                send(WebInput::Pointer { phase: Phase::Down, x, y, button, mods: Mods::NONE });
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(btn)) => {
                let Some(button) = button_of(*btn) else { return };
                if st.pressed == Some(button) {
                    st.pressed = None;
                    let pos = cursor.position().unwrap_or(b.position());
                    let (x, y) = Self::at(b, pos);
                    send(WebInput::Pointer { phase: Phase::Up, x, y, button, mods: Mods::NONE });
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if st.pressed.is_some() || b.contains(*position) {
                    let (x, y) = Self::at(b, *position);
                    send(WebInput::Pointer { phase: Phase::Move, x, y, button: st.pressed.unwrap_or(Button::None), mods: Mods::NONE });
                }
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let Some(pos) = cursor.position_over(b) else { return };
                let (x, y) = Self::at(b, pos);
                let (dx, dy) = match delta {
                    mouse::ScrollDelta::Lines { x, y } => (-x * LINE, -y * LINE),
                    mouse::ScrollDelta::Pixels { x, y } => (-x, -y),
                };
                send(WebInput::Wheel { x, y, dx, dy, mods: Mods::NONE });
                shell.capture_event();
            }
            // A finger (or the pen, which comes as one): a tap clicks, a drag scrolls.
            Event::Touch(iced::touch::Event::FingerPressed { id, position }) => {
                if !b.contains(*position) {
                    self.set_focus(st, false);
                    return;
                }
                if st.finger.is_none() {
                    st.finger = Some((*id, *position, *position, false));
                    self.set_focus(st, true);
                }
                shell.capture_event();
            }
            Event::Touch(iced::touch::Event::FingerMoved { id, position }) => {
                let Some((f, start, last, moving)) = st.finger.as_mut().filter(|f| f.0 == *id) else { return };
                let _ = f;
                if !*moving && start.distance(*position) > SLOP {
                    *moving = true;
                }
                if *moving {
                    let (x, y) = Self::at(b, *position);
                    send(WebInput::Wheel { x, y, dx: last.x - position.x, dy: last.y - position.y, mods: Mods::NONE });
                    *last = *position;
                }
                shell.capture_event();
            }
            Event::Touch(iced::touch::Event::FingerLifted { id, position }) => {
                let Some((_, start, _, moving)) = st.finger.filter(|f| f.0 == *id) else { return };
                st.finger = None;
                // (Marking: a finger scrolls only, it never clicks.)
                if !moving && !self.marking {
                    let (x, y) = Self::at(b, start);
                    send(WebInput::Pointer { phase: Phase::Down, x, y, button: Button::Left, mods: Mods::NONE });
                    send(WebInput::Pointer { phase: Phase::Up, x, y, button: Button::Left, mods: Mods::NONE });
                }
                let _ = position;
                shell.capture_event();
            }
            Event::Touch(iced::touch::Event::FingerLost { id, .. }) => {
                if st.finger.is_some_and(|f| f.0 == *id) {
                    st.finger = None;
                }
            }
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, text, .. }) if st.focused => {
                let m = mods(*modifiers);
                // Paste: the system's clipboard as typed text (the page's own engine can't reach
                // it from off screen).
                if (m.ctrl || m.meta) && !m.alt && matches!(key.as_ref(), IKey::Character("v")) {
                    if let Some(t) = clipboard.read(iced::advanced::clipboard::Kind::Standard).filter(|t| !t.is_empty()) {
                        send(WebInput::Text(t));
                    }
                    shell.capture_event();
                    return;
                }
                if let Some(k) = key_of(key, *modifiers) {
                    send(WebInput::Key { key: k, down: true, mods: m });
                } else if let Some(t) = text.as_ref().filter(|t| !t.is_empty() && !t.chars().any(char::is_control)) {
                    send(WebInput::Text(t.to_string()));
                } else {
                    return;
                }
                shell.capture_event();
            }
            Event::Keyboard(keyboard::Event::KeyReleased { key, modifiers, .. }) if st.focused => {
                if let Some(k) = key_of(key, *modifiers) {
                    send(WebInput::Key { key: k, down: false, mods: mods(*modifiers) });
                    shell.capture_event();
                }
            }
            Event::InputMethod(iced::advanced::input_method::Event::Commit(t)) if st.focused && !t.is_empty() => {
                send(WebInput::Text(t.clone()));
                shell.capture_event();
            }
            _ => {}
        }
        // A field of the page has the focus: the input method (and the on-screen keyboard) may come.
        if st.focused && self.editable {
            shell.request_input_method::<&str>(&iced::advanced::InputMethod::Enabled { cursor: Rectangle::new(Point::new(b.x + 20.0, b.y + 20.0), Size::new(1.0, 20.0)), purpose: iced::advanced::input_method::Purpose::Normal, preedit: None });
        }
    }
    fn mouse_interaction(&self, _tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, _viewport: &Rectangle, _renderer: &iced::Renderer) -> mouse::Interaction {
        if !cursor.is_over(layout.bounds()) {
            return mouse::Interaction::None;
        }
        if self.marking {
            return mouse::Interaction::Crosshair;
        }
        match self.cursor {
            Cursor::Pointer => mouse::Interaction::Pointer,
            Cursor::Text => mouse::Interaction::Text,
            Cursor::Default => mouse::Interaction::Idle,
        }
    }
    fn draw(&self, _tree: &Tree, renderer: &mut iced::Renderer, _theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, _cursor: mouse::Cursor, _viewport: &Rectangle) {
        let b = layout.bounds();
        // White until the first picture (a page's own background is white too).
        renderer.fill_quad(renderer::Quad { bounds: b, border: Border { radius: RADIUS.into(), ..Default::default() }, ..Default::default() }, Color::WHITE);
        if let Some(f) = &self.frame {
            // At its own size from the top left (while the card is being resized, no stretching).
            let (w, h) = f.info.page_size();
            let image = iced::advanced::image::Image { handle: f.handle.clone(), filter_method: iced::advanced::image::FilterMethod::Linear, rotation: iced::Radians(0.0), border_radius: RADIUS.into(), opacity: 1.0, snap: true };
            iced::advanced::image::Renderer::draw_image(renderer, image, Rectangle::new(b.position(), Size::new(w, h)), b);
            // Round corners on every renderer: the pane's background over what lies outside
            // them (a ring whose inner edge is the card's rounded edge).
            let m = 6.0;
            let ring = Rectangle { x: b.x - m, y: b.y - m, width: b.width + 2.0 * m, height: b.height + 2.0 * m };
            renderer.fill_quad(renderer::Quad { bounds: ring, border: Border { color: theme::p().chrome, width: m, radius: (RADIUS + m).into() }, ..Default::default() }, Color::TRANSPARENT);
        }
        self.card.set(b);
        // The stroke being drawn, at once (the page's picture follows).
        if let Some((pts, kind, colour)) = &self.tail {
            draw_tail(renderer, b, pts, *kind, *colour);
        }
    }
}

/// A stroke's newest points (page px) over the page card at `b`, as the page draws marks.
pub fn draw_tail(renderer: &mut iced::Renderer, b: Rectangle, pts: &[[f32; 2]], kind: MarkKind, colour: u32) {
    draw_tail_scaled(renderer, b, pts, 1.0, 1.0, kind, colour);
}

/// The same for a page shown `kx` × `ky` px per page px (a guest's picture).
pub fn draw_tail_scaled(renderer: &mut iced::Renderer, b: Rectangle, pts: &[[f32; 2]], kx: f32, ky: f32, kind: MarkKind, colour: u32) {
    use iced::advanced::graphics::geometry::Renderer as _;
    use iced::widget::canvas;
    let Some(first) = pts.first() else { return };
    let path = canvas::Path::new(|p| {
        p.move_to(Point::new(first[0] * kx, first[1] * ky));
        // (A lone point: a dot.)
        p.line_to(Point::new(first[0] * kx + 0.01, first[1] * ky));
        for q in &pts[1..] {
            p.line_to(Point::new(q[0] * kx, q[1] * ky));
        }
    });
    let c = mark_colour(colour);
    // (As wide as the page draws it, shown at its size here.)
    let k = (kx + ky) / 2.0;
    let line = |w: f32, a: f32| canvas::Stroke::default().with_color(Color { a, ..c }).with_width((w * k).max(1.0)).with_line_cap(canvas::LineCap::Round).with_line_join(canvas::LineJoin::Round);
    let mut frame = canvas::Frame::new(renderer, b.size());
    if kind == MarkKind::Laser {
        frame.stroke(&path, line(kind.width() * 3.2, 0.25));
    }
    frame.stroke(&path, line(kind.width(), kind.opacity()));
    let geometry = frame.into_geometry();
    renderer.with_layer(b, |r| r.with_translation(iced::Vector::new(b.x, b.y), |r| r.draw_geometry(geometry)));
}

impl Page<'_> {
    /// While marking: the mouse's press, drag and lift on the page are a mark (the wheel and a
    /// finger still scroll); Esc ends marking. True when the event was the mark's.
    fn mark(&self, st: &mut PageState, event: &Event, b: Rectangle, cursor: mouse::Cursor, shell: &mut Shell<'_, Message>) -> bool {
        let at = |p: Point| Self::at(b, p);
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(btn)) => {
                let Some(pos) = cursor.position_over(b) else { return false };
                if *btn == mouse::Button::Left {
                    st.pressed = Some(Button::Left);
                    let (x, y) = at(pos);
                    shell.publish(wm(Msg::Draw(Phase::Down, x, y)));
                }
                // (Other buttons: nothing, no menu.)
                shell.capture_event();
                true
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if st.pressed.is_some() {
                    let (x, y) = at(*position);
                    shell.publish(wm(Msg::Draw(Phase::Move, x, y)));
                    shell.capture_event();
                }
                // (Hovering: not into the page either.)
                true
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if st.pressed.is_some() => {
                st.pressed = None;
                let (x, y) = at(cursor.position().unwrap_or(b.position()));
                shell.publish(wm(Msg::Draw(Phase::Up, x, y)));
                shell.capture_event();
                true
            }
            Event::Keyboard(keyboard::Event::KeyPressed { key: IKey::Named(Named::Escape), .. }) => {
                shell.publish(wm(Msg::Mark(false)));
                shell.capture_event();
                true
            }
            _ => false,
        }
    }
}

impl<'a> From<Page<'a>> for Element<'a, Message> {
    fn from(p: Page<'a>) -> Self {
        Element::new(p)
    }
}

/// Framing a cut-out over the page: a drag draws the frame (the rest dims), letting go sends
/// it; a tap without dragging stops.
struct Snip {
    from: Option<Point>,
}

#[derive(Default)]
struct SnipState {
    from: Option<Point>,
    to: Option<Point>,
}

impl Widget<Message, Theme, iced::Renderer> for Snip {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<SnipState>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(SnipState { from: self.from, to: None })
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }
    fn layout(&mut self, _tree: &mut Tree, _renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }
    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, _renderer: &iced::Renderer, _clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, _viewport: &Rectangle) {
        let st = tree.state.downcast_mut::<SnipState>();
        let b = layout.bounds();
        let event = widgets::as_mouse(event).unwrap_or_else(|| event.clone());
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(p) = cursor.position_over(b) {
                    st.from = Some(p);
                    st.to = Some(p);
                    shell.capture_event();
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) if st.from.is_some() => {
                st.to = Some(Point::new(position.x.clamp(b.x, b.x + b.width), position.y.clamp(b.y, b.y + b.height)));
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if st.from.is_some() => {
                let (Some(a), Some(c)) = (st.from.take(), st.to.take()) else { return };
                let r = Rectangle::new(Point::new(a.x.min(c.x) - b.x, a.y.min(c.y) - b.y), Size::new((a.x - c.x).abs(), (a.y - c.y).abs()));
                shell.publish(wm(if r.width >= 8.0 && r.height >= 8.0 { Msg::Snipped(r) } else { Msg::Snip(false) }));
                shell.capture_event();
            }
            _ => {}
        }
    }
    fn mouse_interaction(&self, _tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, _viewport: &Rectangle, _renderer: &iced::Renderer) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) { mouse::Interaction::Crosshair } else { mouse::Interaction::None }
    }
    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, _theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, _cursor: mouse::Cursor, _viewport: &Rectangle) {
        let st = tree.state.downcast_ref::<SnipState>();
        let b = layout.bounds();
        let dim = Color { a: 0.35, ..Color::BLACK };
        let quad = |r: &mut iced::Renderer, x: f32, y: f32, w: f32, h: f32| {
            if w > 0.0 && h > 0.0 {
                r.fill_quad(renderer::Quad { bounds: Rectangle::new(Point::new(x, y), Size::new(w, h)), ..Default::default() }, dim);
            }
        };
        let (Some(a), Some(c)) = (st.from, st.to) else {
            renderer.fill_quad(renderer::Quad { bounds: b, border: Border { radius: RADIUS.into(), ..Default::default() }, ..Default::default() }, dim);
            return;
        };
        let (l, t, r, bt) = (a.x.min(c.x), a.y.min(c.y), a.x.max(c.x), a.y.max(c.y));
        // Dimmed around the frame, the frame in the accent.
        quad(renderer, b.x, b.y, b.width, t - b.y);
        quad(renderer, b.x, bt, b.width, b.y + b.height - bt);
        quad(renderer, b.x, t, l - b.x, bt - t);
        quad(renderer, r, t, b.x + b.width - r, bt - t);
        renderer.fill_quad(renderer::Quad { bounds: Rectangle::new(Point::new(l, t), Size::new(r - l, bt - t)), border: Border { color: theme::p().accent, width: 2.0, radius: 0.0.into() }, ..Default::default() }, Color::TRANSPARENT);
    }
}

impl<'a> From<Snip> for Element<'a, Message> {
    fn from(s: Snip) -> Self {
        Element::new(s)
    }
}

// --- what it does ------------------------------------------------------------------------------------

impl App {
    /// Opens web page `url` beside the notebook (a link with "daneben" set): in the web pane if
    /// one is open, else a new one; a second notebook gives way to it.
    pub(crate) fn open_web(&mut self, url: &str) -> Task<Message> {
        let data = self.persist_settings.then(super::data_dir);
        let Screen::Notebook(s) = &mut self.screen else { return Task::none() };
        s.maxed = None;
        s.menu = None;
        if let Some(w) = &mut s.web {
            w.tools = None;
            w.snip = false;
            match &w.view {
                Ok(v) => {
                    v.navigate(url);
                }
                Err(_) => *w = Pane::open(url, data),
            }
            return Task::none();
        }
        if s.panes.len() > 1 {
            let other = s.other(s.key());
            if let Some(k) = other {
                self.close_pane(k);
            }
        }
        // Who it could be shared with: the notebook's invites, asked once now (tests: none).
        let invites = match (&self.screen, self.offline) {
            (Screen::Notebook(s), false) => crate::live::invites().into_iter().filter(|i| s.panes.first().is_some_and(|o| o.id == i.notebook)).collect(),
            _ => Vec::new(),
        };
        let Screen::Notebook(s) = &mut self.screen else { return Task::none() };
        let mut p = Pane::open(url, data);
        p.invites = invites;
        s.web = Some(p);
        Task::none()
    }

    /// A guest's input for the page shared in notebook `nb` (from the sync service, which lets
    /// only guests with write rights through): into the page while it is shared there. A guest
    /// known here as one who may only read is turned away here too.
    /// The sync engine: someone watching the page shared in `nb` takes whole pictures only
    /// (`on`, an older guest or an own device passing them on), or changed parts are fine again.
    pub(crate) fn web_whole(&mut self, nb: &str, on: bool) {
        if let Screen::Notebook(s) = &mut self.screen
            && let Some(sh) = s.web.as_mut().and_then(|p| p.sharing.as_mut()).filter(|sh| sh.sharer.notebook == nb)
        {
            sh.sharer.whole(on);
        }
    }

    /// A guest's mark for the page shared in notebook `nb` (from the sync service: guests with
    /// write rights only): into the page while it is shared there, as that guest's.
    pub(crate) fn guest_mark(&mut self, nb: &str, guest: &str, mark: WebMark) {
        if self.guests.iter().any(|g| g.device == guest && g.notebook == nb && !g.write) {
            return;
        }
        let Screen::Notebook(s) = &mut self.screen else { return };
        let Some(p) = s.web.as_mut().filter(|p| p.sharing.as_ref().is_some_and(|sh| sh.sharer.notebook == nb)) else { return };
        p.guest_mark(guest, mark);
    }

    /// The pen while the web page is being marked (n0te Tablet: Windows, the iPad): a stroke that
    /// goes down on the page card is a mark (its moves and lift too). None: not the page's.
    pub(crate) fn web_pen(&mut self, e: &crate::tablet::pen::PenEvent) -> Option<Task<Message>> {
        use crate::tablet::pen::Phase as P;
        let Screen::Notebook(s) = &mut self.screen else { return None };
        let p = s.web.as_mut()?;
        let m = p.marking.as_ref()?;
        let card = p.card.get();
        let at = |x: f32, y: f32| (x - card.x, y - card.y);
        match e.phase {
            P::Down => {
                let s0 = e.last()?;
                if !card.contains(Point::new(s0.x, s0.y)) {
                    return None;
                }
                let (x, y) = at(s0.x, s0.y);
                p.draw(Phase::Down, x, y);
            }
            P::Move | P::Up if m.drawing.drawing() => {
                for s0 in &e.samples {
                    let (x, y) = at(s0.x, s0.y);
                    p.draw(Phase::Move, x, y);
                }
                if e.phase == P::Up {
                    let (x, y) = e.last().map_or((0.0, 0.0), |s0| at(s0.x, s0.y));
                    p.draw(Phase::Up, x, y);
                }
            }
            P::Cancel if m.drawing.drawing() => p.draw_cancel(),
            _ => return None,
        }
        Some(Task::none())
    }

    pub(crate) fn guest_input(&mut self, nb: &str, guest: &str, input: WebInput) {
        if self.guests.iter().any(|g| g.device == guest && g.notebook == nb && !g.write) {
            return;
        }
        let name = self.guests.iter().find(|g| g.device == guest).map_or_else(|| tr("Gast").to_string(), |g| g.name.clone());
        let Screen::Notebook(s) = &mut self.screen else { return };
        let Some(p) = s.web.as_mut() else { return };
        let (Some(sh), Ok(view)) = (p.sharing.as_mut(), p.view.as_ref()) else { return };
        if matches!(input, WebInput::Pointer { phase: super::Phase::Down, .. }) && sh.sharer.notebook == nb {
            p.pressed_by = Some(guest.to_string());
        }
        if matches!(input, WebInput::Key { .. } | WebInput::Text(_)) && sh.sharer.notebook == nb {
            // "Gäste dürfen tippen" off: clicks and scrolling only.
            if !sh.typing {
                return;
            }
            p.typist = Some((name, Instant::now()));
        }
        let mut pane = Shared { view, seen: &mut sh.seen };
        sh.sharer.input(&mut pane, nb, input);
    }

    pub(crate) fn on_web(&mut self, m: Msg) -> Task<Message> {
        if let Msg::Changed = m {
            super::seen();
        }
        if let Msg::Start = m {
            return self.start_browser();
        }
        let start = self.web_start.clone();
        let read_only = self.read_only();
        // Sharing: guests who may write would use the page (asks first, once per device).
        let writers = matches!(m, Msg::Share) && matches!(&self.screen, Screen::Notebook(s) if s.web.as_ref().zip(s.panes.first()).is_some_and(|(p, o)| crate::shared_page::writers(&self.guests, &p.invites, &o.id)));
        let (asked_ok, session) = (self.settings.web_share_ok, self.sync.clone());
        let Screen::Notebook(s) = &mut self.screen else { return Task::none() };
        let nb = s.panes.first().map(|o| o.id.clone()).unwrap_or_default();
        let Some(p) = &mut s.web else { return Task::none() };
        let view = p.view.as_ref().ok();
        // What the app does once the pane is let go of.
        let mut say: Option<String> = None;
        let mut out: Option<String> = None;
        let mut note: Option<String> = None;
        let mut confirmed = false;
        let mut task = Task::none();
        // A page that loaded: among the recent addresses (once the pane is let go of).
        let mut visited: Option<String> = None;
        match m {
            Msg::Start => {}
            Msg::Edit(true) => {
                // The address to change (nothing at the search's own page), all of it selected.
                let url = p.url();
                p.editing = Some(if url == start { String::new() } else { url });
                p.tools = None;
                task = Task::batch([iced::widget::operation::focus(id("address-input")), iced::widget::operation::select_all(id("address-input"))]);
            }
            Msg::Edit(false) => p.editing = None,
            Msg::Typed(t) => {
                if let Some(e) = p.editing.as_mut() {
                    *e = t;
                }
            }
            Msg::Go | Msg::GoTo(_) => {
                let typed = match m {
                    Msg::GoTo(u) => Some(u),
                    _ => p.editing.clone(),
                };
                // (Nothing typed: the bar stays open.)
                if let Some(u) = typed.as_deref().and_then(webshare::address) {
                    p.editing = None;
                    if !view.is_some_and(|v| v.navigate(&u)) {
                        p.asked = u;
                    }
                    p.tick();
                }
            }
            Msg::Changed => {
                // Another address (also within the page): its marks go.
                if let Some(v) = view {
                    let url = v.url();
                    if url != p.marks_url {
                        p.marks_url = url;
                        v.clear_marks();
                        if let Some(m) = p.marking.as_mut() {
                            m.cancel();
                        }
                    }
                }
                if let Some(v) = view
                    && !v.state().loading
                {
                    let url = v.url();
                    if url != p.kept && webshare::is_web(&url) {
                        p.kept = url.clone();
                        visited = Some(url);
                    }
                }
                // Clicks that asked for a new window: new tabs (after the rest is done).
                let fresh = view.map(|v| v.take_new_tabs()).unwrap_or_default();
                // Links and downloads the page asks to hand to the system: at once only after
                // the owner's own click or key and while the page isn't shared (one every 2 s at
                // most); else the owner is asked.
                for o in view.map(|v| v.take_outside()).unwrap_or_default() {
                    let theirs = p.sharing.is_none() && view.is_some_and(|v| v.owner_gesture(&o));
                    let now = Instant::now();
                    if !theirs {
                        if p.asks.len() < MAX_ASKS && !p.asks.iter().any(|a| a.url == o.url) {
                            p.asks.push_back(o);
                        }
                    } else if p.handed.is_none_or(|t| now.duration_since(t).as_secs_f32() >= 2.0) {
                        p.handed = Some(now);
                        out = Some(o.url);
                    }
                }
                // Loaded without a picture: since when (the pane gives up after [`FRAME_WAIT`]).
                if let Some(s) = view.map(|v| v.state()) {
                    match (s.frame.is_some(), !s.loading && s.progress >= 1.0) {
                        (true, _) => p.loaded_at = None,
                        (false, true) => p.loaded_at = p.loaded_at.or(Some(Instant::now())),
                        (false, false) => {}
                    }
                }
                // A new picture for the guests.
                p.tick();
                for u in fresh {
                    p.new_tab(&u);
                }
            }
            Msg::Tick => p.tick(),
            Msg::Mark(on) => {
                p.tools = None;
                if on && view.is_some() {
                    let (kind, colour) = p.mark_look;
                    p.marking = Some(Marking::new(kind, colour));
                    p.snip = false;
                    p.editing = None;
                } else if !on {
                    p.draw_cancel();
                    p.marking = None;
                }
            }
            Msg::MarkKind(k) => {
                p.mark_look.0 = k;
                if let Some(m) = p.marking.as_mut() {
                    m.drawing.kind = k;
                }
            }
            Msg::MarkColour(c) => {
                p.mark_look.1 = c;
                if let Some(m) = p.marking.as_mut() {
                    m.drawing.colour = c;
                }
            }
            Msg::ClearMarks => view.into_iter().for_each(|v| v.clear_marks()),
            Msg::Draw(phase, x, y) => p.draw(phase, x, y),
            // The owner's word on what the page asked to open.
            Msg::Outside(yes) => {
                if let Some(o) = p.asks.pop_front()
                    && yes
                    && (webshare::is_web(&o.url) || webshare::goes_outside(&o.url))
                {
                    out = Some(o.url);
                }
            }
            Msg::Share | Msg::ShareOk(_) => {
                p.tools = None;
                p.badge = None;
                if let Some(mut sh) = p.sharing.take_if(|_| matches!(m, Msg::Share)) {
                    sh.sharer.stop();
                } else {
                    let start = match m {
                        Msg::Share if view.is_some() && writers && !asked_ok => {
                            p.asking = true;
                            false
                        }
                        Msg::Share => view.is_some(),
                        _ => {
                            p.asking = false;
                            confirmed = matches!(m, Msg::ShareOk(true));
                            confirmed && view.is_some()
                        }
                    };
                    if start {
                        let sink: crate::shared_page::Sink = std::sync::Arc::new(move |c: Vec<String>| {
                            if let Some(se) = &session {
                                se.send(&c);
                            }
                        });
                        p.sharing = Some(Sharing { sharer: Sharer::new(&nb, sink), seen: 0, typing: true });
                        p.tick();
                        say = Some(tr("Geteilt: deine Gäste sehen die Seite").into());
                    }
                }
            }
            Msg::Back => view.into_iter().for_each(|v| v.back()),
            Msg::Forward => view.into_iter().for_each(|v| v.forward()),
            Msg::Reload => view.into_iter().for_each(|v| v.reload()),
            Msg::Stop => view.into_iter().for_each(|v| v.stop()),
            Msg::Tools(at) => p.tools = if p.tools.is_some() || view.is_none() { None } else { at },
            Msg::Badge(at) => p.badge = if p.badge.is_some() || p.sharing.is_none() { None } else { at },
            Msg::NewTab => {
                if p.new_tab(&start) {
                    p.editing = Some(String::new());
                    task = iced::widget::operation::focus(id("address-input"));
                } else {
                    say = Some(trf("Höchstens {} Tabs", &[&MAX_TABS]));
                }
                p.tick();
            }
            Msg::ShowTab(i) => {
                p.editing = None;
                p.show_tab(i);
                p.tick();
            }
            Msg::CloseTab(i) => {
                p.editing = None;
                if !p.close_tab(i) {
                    s.web = None;
                    s.dragging = None;
                } else {
                    p.tick();
                }
            }
            Msg::GuestsType(on) => {
                if let Some(sh) = p.sharing.as_mut() {
                    sh.typing = on;
                }
            }
            Msg::Pressed => {}
            Msg::Snip(on) => {
                p.tools = None;
                p.snip = on && view.is_some_and(|v| v.frame().is_some());
            }
            Msg::Browser => {
                p.tools = None;
                out = Some(p.url()).filter(|u| webshare::is_web(u));
            }
            Msg::CopyLink => {
                p.tools = None;
                say = Some(tr("Link kopiert").into());
                task = iced::clipboard::write(p.url());
            }
            Msg::Swap => {
                p.slot = 1 - p.slot;
                s.fraction = 1.0 - s.fraction;
            }
            Msg::Close => {
                s.web = None;
                s.dragging = None;
            }
            Msg::Picture | Msg::Snipped(_) => {
                p.tools = None;
                p.snip = false;
                let frame = view.and_then(|v| v.frame());
                let part = if let Msg::Snipped(r) = m { Some(r) } else { None };
                match frame {
                    _ if read_only => say = Some(tr("Nur lesen: hier kommt nichts dazu").into()),
                    None => say = Some(tr("Kein Bild von der Seite möglich").into()),
                    Some(f) => task = Task::perform(crate::dialogs::off_thread(move || picture(&f, part)), |r| Message::Picture(crate::images::Msg::Ready(vec![r]))),
                }
            }
            Msg::LinkToNotes => {
                p.tools = None;
                if read_only {
                    say = Some(tr("Nur lesen: hier kommt nichts dazu").into());
                } else {
                    note = Some(webshare::share_text(&p.title(), &p.url()));
                }
            }
        }
        // Asked once on this device.
        if confirmed {
            self.settings.web_share_ok = true;
            if self.persist_settings {
                self.settings.save();
            }
        }
        if let Some(u) = visited {
            webshare::remember(&mut self.settings.web_recent, &u);
            if self.persist_settings {
                self.settings.save();
            }
        }
        if let Some(n) = note {
            say = Some(if self.put_text(&n) { tr("Link in den Notizen") } else { tr("Keine Seite im Blick") }.into());
        }
        if let Some(u) = out {
            // (Tests have no service and open nothing outside.)
            if !self.offline {
                let _ = n0te_platform::open_path(&u);
            }
            say = Some(trf("Öffne {}", &[&u]));
        }
        if let Some(t) = say {
            self.say(t);
        }
        task
    }

    /// "+" → Browser: the search's page beside the notebook, or a new tab in the pane open
    /// there, the address bar ready for typing.
    pub(crate) fn start_browser(&mut self) -> Task<Message> {
        self.chrome.menu = None;
        let start = self.web_start.clone();
        let open = matches!(&self.screen, Screen::Notebook(s) if s.web.is_some());
        let opened = if open { Task::none() } else { self.open_web(&start) };
        let Screen::Notebook(s) = &mut self.screen else { return opened };
        let Some(p) = &mut s.web else { return opened };
        if open && !p.new_tab(&start) {
            self.say(trf("Höchstens {} Tabs", &[&MAX_TABS]));
            return opened;
        }
        p.editing = Some(String::new());
        p.tick();
        Task::batch([opened, iced::widget::operation::focus(id("address-input"))])
    }

    /// `note` as a text box on the page in the middle of the view; false if there is none.
    fn put_text(&mut self, note: &str) -> bool {
        let Some(o) = self.pane() else { return false };
        let c = o.camera;
        let (cx, cy) = (c.x + c.viewport.width / c.zoom / 2.0, c.y + c.viewport.height / c.zoom / 2.0);
        let Some(page) = o.pages.sheet_at(cx, cy).or_else(|| o.pages.index_of_number(o.pages.current_number(&c)).map(|i| &o.pages.pages[i].placed)).cloned() else { return false };
        if page.spec.background == n0te_core::notebook::Background::Text && !page.is_board() {
            return false;
        }
        let w = 280.0f32.min(page.rect.width().max(80.0));
        let x = (cx - page.rect.x0 - w / 2.0).clamp(0.0, (page.rect.width() - w).max(0.0));
        let y = (cy - page.rect.y0).clamp(0.0, page.rect.height().max(0.0));
        self.edit_sheet(&page.sheet_id, |s| s.add_text_box(x, y, w, 14.0, note).map(|_| ()))
    }
}

/// A picture of the page (or of `part`, page px in the card) as n0te stores pictures.
fn picture(f: &Frame, part: Option<Rectangle>) -> Result<crate::images::Prepared, String> {
    let s = if f.info.scale > 0.0 { f.info.scale } else { 1.0 };
    let (rgba, w, h) = match part {
        Some(r) => f.crop((r.x * s).max(0.0) as u32, (r.y * s).max(0.0) as u32, (r.width * s) as u32, (r.height * s) as u32).ok_or_else(|| tr("Kein Bild von der Seite möglich").to_string())?,
        None => (f.rgba.to_vec(), f.info.width, f.info.height),
    };
    let max = crate::images::MAX_SIDE;
    let jpeg = super::encode_jpeg(&rgba, w, h, max, 92).ok_or_else(|| tr("Kein Bild von der Seite möglich").to_string())?;
    let (w, h) = if w > max { (max, ((h as u64 * max as u64) / w as u64).max(1) as u32) } else { (w, h) };
    Ok(crate::images::Prepared { jpeg, w, h })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_loaded_page_without_pictures_gives_way_to_the_browser_after_a_while() {
        // Still loading, or loaded just now: the page (white until its picture comes).
        assert!(!no_pictures(None, false));
        assert!(!no_pictures(Some(Duration::from_millis(4900)), false));
        // Loaded five seconds ago and still no picture: "Webseiten gehen hier nicht".
        assert!(no_pictures(Some(FRAME_WAIT), false));
        assert!(no_pictures(Some(Duration::from_secs(60)), false));
        // A picture came: the page.
        assert!(!no_pictures(Some(Duration::from_secs(60)), true));
    }
}
