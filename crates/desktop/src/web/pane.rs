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
    /// When it opened: the field grows over the whole bar, the controls slide away ([`BAR_GROW`]).
    pub edit_at: Option<Instant>,
    /// The page last kept among the recent addresses (each kept once it has loaded).
    kept: String,
    // pkg B
    /// "⋮" is open, at this control (window).
    pub more: Option<Rectangle>,
    /// ⋮ shows its smaller menu "Diese Seite" (0.51.1).
    pub more_page: bool,
    /// Whether the page shown has a video (asked when ⋮ or the camera menu opens; None: not yet).
    pub page_video: Option<bool>,
    /// Its videos, top to bottom (0.52.0: several are offered to pick from).
    pub page_videos: Vec<n0te_core::video::player::PageVideo>,
    /// The bookmarks or the history over the page.
    pub list: Option<List>,
    /// "Auf der Seite suchen" is open: what is searched for.
    pub find: Option<String>,
    /// The page the search last ran on (it runs again on a new one).
    found_on: String,
    /// How its pages come (from Einstellungen › Browser).
    pub prefs: Prefs,
    /// The page shown is a bookmark (★ filled).
    pub starred: bool,
    /// The page's title as last kept in the history.
    kept_title: String,
    /// Into the notebook: the whole page as pages, PDFs (into.rs).
    pub into: super::into::State,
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
    // pkg2 T: notebook tabs, private tabs, the overview, Schnellzugriff, files (tabbing.rs, files.rs)
    /// The tab shown is one of the notebook's own (its workspace), not a general one.
    pub nb: bool,
    /// The tab shown is private (no history, nothing kept after it closes).
    pub private: bool,
    /// The notebook beside (its tabs, the Schnellzugriff that shows).
    pub notebook: super::tabbing::NbInfo,
    /// The pane's own state of pkg2 T: the overview, the Schnellzugriff dialog, a page's file question.
    pub t: super::tabbing::PaneT,
    // pkg2 Q
    /// From the page into the notebook: the right click's menu, the selection's chip, a drag
    /// (fromweb.rs).
    pub q: super::fromweb::State,
    // pkg2 K
    /// Marks kept for the page shown: which of its loads got them back.
    keep: Keep,
    /// pkg2 R: reader view, reading aloud, looking up (reading.rs).
    pub reading: super::reading::State,
}

/// Which document of the page shown got its kept marks back last (the engine's count of loads;
/// a reload counts too).
#[derive(Debug, Default)]
struct Keep {
    loads: u64,
}

/// How the pane's pages come (Einstellungen › Browser; pkg B).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Prefs {
    /// Dark pages (the setting on and the design dark).
    pub dark: bool,
    /// The desktop version (the iPad).
    pub desktop: bool,
    /// What the address bar searches with.
    pub engine: n0te_core::browser::Engine,
}

/// A list over the page (⋮): the bookmarks, or the history with what is searched for in it.
#[derive(Debug, Clone, PartialEq)]
pub enum List {
    Bookmarks,
    History(String),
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

/// How long the address field takes to grow over the bar.
pub const BAR_GROW: std::time::Duration = std::time::Duration::from_millis(180);

/// How long the badge says who typed after their last key.
pub const TYPING: std::time::Duration = std::time::Duration::from_millis(2500);

/// A tab not shown: its page (running on behind) and the address it was opened at; whether it
/// is one of the notebook's own and whether it is private (pkg2 T).
pub struct Tab {
    pub view: Result<WebView, String>,
    pub asked: String,
    pub nb: bool,
    pub private: bool,
}

/// At most this many tabs in a pane.
pub const MAX_TABS: usize = n0te_core::browser::TABS_MAX;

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
        // (The article's address while its reader page shows: pkg2 R.)
        self.view.shown_url()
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
        self.hush();
    }
}

impl Pane {
    /// Opens `url` in a new page (cookies and logins kept in `data_dir`, None: kept nowhere).
    pub fn open(url: &str, data_dir: Option<std::path::PathBuf>) -> Pane {
        let opts = Options { data_dir: data_dir.clone(), width: 800, height: 700, scale: 0.0, private: false, media: false };
        Pane { view: WebView::open(url, &opts), asked: url.trim().to_string(), tabs: Vec::new(), at: 0, data_dir, slot: 1, tools: None, snip: false, handed: None, sharing: None, asking: false, invites: Vec::new(), asks: std::collections::VecDeque::new(), loaded_at: None, typist: None, badge: None, pressed_by: None, editing: None, edit_at: None, kept: String::new(), more: None, list: None, find: None, found_on: String::new(), prefs: Prefs::default(), starred: false, kept_title: String::new(), into: Default::default(), marking: None, mark_look: (MarkKind::Marker, webmark::COLOURS[0]), markers: webmark::Markers::default(), marks_url: url.trim().to_string(), card: std::cell::Cell::new(Rectangle::default()), nb: false, private: false, notebook: Default::default(), t: Default::default(), q: Default::default(), keep: Keep::default(), reading: Default::default(), more_page: false, page_video: None, page_videos: Vec::new() }
    }

    /// The pane with `prefs` (its page and every new tab follow them).
    pub fn with_prefs(mut self, prefs: Prefs) -> Pane {
        self.apply(prefs);
        self
    }

    /// Every page of the pane comes as `prefs` say from now on.
    pub fn apply(&mut self, prefs: Prefs) {
        let desktop_changed = prefs.desktop != self.prefs.desktop;
        self.prefs = prefs;
        for v in std::iter::once(&self.view).chain(self.tabs.iter().map(|t| &t.view)).filter_map(|v| v.as_ref().ok()) {
            v.set_dark(prefs.dark);
            if desktop_changed || prefs.desktop {
                v.set_desktop(prefs.desktop);
            }
        }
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
        let old = Tab {
            view: std::mem::replace(&mut self.view, with.view),
            asked: std::mem::replace(&mut self.asked, with.asked),
            nb: std::mem::replace(&mut self.nb, with.nb),
            private: std::mem::replace(&mut self.private, with.private),
        };
        // A new page: its own pictures, its own questions.
        self.loaded_at = None;
        self.asks.clear();
        self.into.pdf = None;
        self.tools = None;
        self.snip = false;
        self.more = None;
        self.found_on.clear();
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
    /// The number of a marker or pen stroke that ended now (to snap and keep, pkg2 K).
    pub fn draw(&mut self, phase: Phase, x: f32, y: f32) -> Option<u32> {
        let (Some(m), Ok(view)) = (self.marking.as_mut(), self.view.as_ref()) else { return None };
        let (w, h) = view.size();
        let (x, y) = (x.clamp(0.0, w as f32), y.clamp(0.0, h as f32));
        let marks = m.point(phase, x, y);
        for mk in &marks {
            view.mark(0, mk);
        }
        ended(&marks)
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

    /// A guest's mark (from the sync service, checked there) into the page, as theirs. Their
    /// number and the stroke's when a marker or pen stroke ended now (pkg2 K).
    fn guest_mark(&mut self, guest: &str, mark: WebMark) -> Option<(u32, u32)> {
        let Ok(view) = self.view.as_ref() else { return None };
        let (w, h) = view.size();
        let m = webmark::for_guest(mark, w, h)?;
        let who = self.markers.of(guest);
        view.mark(who, &m);
        ended(std::slice::from_ref(&m)).map(|stroke| (who, stroke))
    }

    /// The page shown was looked at (pkg2 K): once it has loaded (anew, or another address),
    /// the marks kept for it come back.
    fn restore_kept(&mut self, nb: &str) {
        let Ok(view) = self.view.as_ref() else { return };
        let s = view.state();
        if s.loading || !webshare::is_web(&s.url) || s.loads == self.keep.loads {
            return;
        }
        self.keep.loads = s.loads;
        super::restore_marks(view, nb, &s.url);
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

    /// A new tab with `url` right of the one shown (in its group, private if it is), shown
    /// (false: too many already).
    pub fn new_tab(&mut self, url: &str) -> bool {
        self.open_tab(url, self.nb, self.private)
    }

    /// A new tab with `url` in the notebook's tabs (`nb`) or the general ones, private or not:
    /// right of the one shown when it is in that group, else at the group's end; shown (false:
    /// too many already).
    pub fn open_tab(&mut self, url: &str, nb: bool, private: bool) -> bool {
        if self.tab_count() >= MAX_TABS {
            return false;
        }
        let place = super::tabbing::place_for(self, nb);
        let opts = Options { data_dir: if private { None } else { self.data_dir.clone() }, width: 800, height: 700, scale: 0.0, private, media: false };
        let fresh = Tab { view: WebView::open(url, &opts), asked: url.trim().to_string(), nb, private };
        if let Ok(v) = &fresh.view {
            v.set_dark(self.prefs.dark);
            if self.prefs.desktop {
                v.set_desktop(true);
            }
        }
        // The size the shown one has (the new one takes its place).
        if let (Ok(old), Ok(new)) = (&self.view, &fresh.view) {
            let (w, h) = old.size();
            new.resize(w, h, 0.0);
        }
        let old = self.take_shown(fresh);
        self.tabs.insert(self.at, old);
        self.at = place;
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

    /// The address of the tab at strip place `i`.
    pub fn tab_url(&self, i: usize) -> String {
        let of = |t: &Tab| t.view.as_ref().map(|v| v.url()).unwrap_or_else(|_| t.asked.clone());
        match i.cmp(&self.at) {
            std::cmp::Ordering::Equal => self.url(),
            std::cmp::Ordering::Less => self.tabs.get(i).map(of).unwrap_or_default(),
            std::cmp::Ordering::Greater => self.tabs.get(i - 1).map(of).unwrap_or_default(),
        }
    }

    /// The page's address now (what was asked for while there is no page).
    pub fn url(&self) -> String {
        // (The article's address while its reader page shows: pkg2 R.)
        self.view.as_ref().map(|v| v.shown_url()).unwrap_or_else(|_| self.asked.clone())
    }

    /// How far the address field has grown over the bar: 0 among the controls, 1 the whole bar
    /// (easing out over [`BAR_GROW`] after it opened; closing, the controls are back at once).
    pub fn bar_open(&self) -> f32 {
        if self.editing.is_none() {
            return 0.0;
        }
        let t = self.edit_at.map_or(1.0, |at| (at.elapsed().as_secs_f32() / BAR_GROW.as_secs_f32()).min(1.0));
        1.0 - (1.0 - t).powi(3)
    }

    /// The address field is still growing (the app draws every frame meanwhile).
    pub fn bar_growing(&self) -> bool {
        self.editing.is_some() && self.edit_at.is_some_and(|at| at.elapsed() < BAR_GROW)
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
    // pkg B: ⋮, ★, bookmarks, history, find, zoom, shortcuts
    /// "⋮" opened at its control (window) or closed.
    More(Option<Rectangle>),
    /// ★: the page shown becomes a bookmark, or no longer is one.
    Star,
    /// The bookmarks or the history over the page (None: closed).
    List(Option<List>),
    /// What is typed into the history's search.
    ListTyped(String),
    /// A bookmark taken out, a page taken out of the history.
    Unstar(String),
    Forget(String),
    /// "Auf der Seite suchen" opened or closed.
    Find(bool),
    FindTyped(String),
    /// The next match (true) or the one before.
    FindNext(bool),
    /// Zoom in (Some(true)), out (Some(false)), back to 100 % (None).
    Zoom(Option<bool>),
    /// The desktop version of the page shown, on or off (the iPad).
    Desktop,
    /// Einstellungen › Browser.
    Settings,
    /// A browser's shortcut while the page has the keyboard.
    Shortcut(Shortcut),
    /// Into the notebook: the whole page as pages, PDFs (into.rs).
    Into(super::into::Msg),
    /// "Markieren" on or off: the pen (the mouse) marks the page instead of using it.
    Mark(bool),
    /// How it marks: marker, pen or laser; the colour.
    MarkKind(MarkKind),
    MarkColour(u32),
    /// "Alle löschen": every mark off the page.
    ClearMarks,
    /// The mouse (or the pen) marking at a point of the page (page px).
    Draw(Phase, f32, f32),
    // pkg2 T: tabs in groups, private tabs, the overview, Schnellzugriff, sync (tabbing.rs);
    // downloads, "Aus n0te" uploads (files.rs); n0te Tablet's swipe from an edge.
    Tabs(super::tabbing::Msg),
    Files(super::files::Msg),
    /// A finger swiping in from an edge of the page (None: it let go there or went back).
    Swipe(Option<super::tabbing::Swipe>),
    // pkg2 Q
    /// From the page into the notebook: quotes, pictures, link cards, dragging out (fromweb.rs).
    Q(super::fromweb::Msg),
    // pkg2 K
    /// ⋮ › "Blocker auf dieser Seite": on (true) or off for the page's site (kept per host).
    BlockHere(bool),
    /// ⋮: its smaller menu "Diese Seite ›" (true) or back (0.51.1).
    MorePage(bool),
    /// The page's videos (core's script answered).
    PageVideos(Vec<n0te_core::video::player::PageVideo>),
    /// The stroke being drawn is given up (a second finger came).
    DrawCancel,
    /// pkg2 R: reader view, reading aloud, looking up (reading.rs).
    Read(super::reading::Msg),
}

/// The browser's shortcuts while the page has the keyboard (Ctrl+L, Ctrl+T …).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    Address,
    NewTab,
    CloseTab,
    NextTab,
    PrevTab,
    Reload,
    Back,
    Forward,
    Find,
    Star,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    // pkg2 T: Ctrl+Shift+T, Ctrl+Shift+A, Ctrl+Shift+N
    ReopenTab,
    Overview,
    PrivateTab,
    /// pkg2 R: Ctrl+Alt+R, the reader view.
    Reader,
}

impl Msg {
    /// One of Einstellungen › Browser's things (pkg B: [`App::on_browser`]).
    fn browser(&self) -> bool {
        matches!(
            self,
            Msg::More(_) | Msg::Star | Msg::List(_) | Msg::ListTyped(_) | Msg::Unstar(_) | Msg::Forget(_) | Msg::Find(_) | Msg::FindTyped(_) | Msg::FindNext(_) | Msg::Zoom(_) | Msg::Desktop | Msg::Settings | Msg::Shortcut(_) | Msg::BlockHere(_) | Msg::MorePage(_) | Msg::PageVideos(_)
        )
    }
}

/// The browser shortcut a key is (Ctrl / ⌘ + L, T, W, R, F, D, +, −, 0, Tab; F5; Alt + ← →).
pub fn shortcut(key: &IKey, m: keyboard::Modifiers) -> Option<Shortcut> {
    let cmd = m.control() || m.logo();
    Some(match key.as_ref() {
        IKey::Named(Named::Tab) if m.control() => {
            if m.shift() {
                Shortcut::PrevTab
            } else {
                Shortcut::NextTab
            }
        }
        IKey::Named(Named::F5) => Shortcut::Reload,
        IKey::Named(Named::ArrowLeft) if m.alt() && !cmd => Shortcut::Back,
        IKey::Named(Named::ArrowRight) if m.alt() && !cmd => Shortcut::Forward,
        IKey::Character(c) if cmd && !m.alt() && m.shift() && matches!(c.to_lowercase().as_str(), "t" | "a" | "n") => match c.to_lowercase().as_str() {
            "t" => Shortcut::ReopenTab,
            "a" => Shortcut::Overview,
            _ => Shortcut::PrivateTab,
        },
        IKey::Character(c) if m.control() && m.alt() && c.eq_ignore_ascii_case("r") => Shortcut::Reader,
        IKey::Character(c) if cmd && !m.alt() => match c.to_lowercase().as_str() {
            "l" => Shortcut::Address,
            "t" => Shortcut::NewTab,
            "w" => Shortcut::CloseTab,
            "r" => Shortcut::Reload,
            "f" => Shortcut::Find,
            "d" => Shortcut::Star,
            "+" | "=" => Shortcut::ZoomIn,
            "-" => Shortcut::ZoomOut,
            "0" => Shortcut::ZoomReset,
            _ => return None,
        },
        _ => return None,
    })
}

fn wm(m: Msg) -> Message {
    Message::Web(m)
}

/// A control of the bar ("back", "forward", "reload", "address", "notes", "browser" and "swap" in ⋮,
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
    // Downloads running: their progress redraws (pkg2 T).
    let tail = tail || app.browse.files.busy();
    // pkg2 R: reading aloud looks whether its sentence is done.
    let news = match super::reading::subscription(p) {
        Some(say) => iced::Subscription::batch([news, say]),
        None => news,
    };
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
    let find = find_bar(p, state.as_ref());
    // Sharing with the notebook's guests: the button when someone could see it (only in our own
    // notebooks), a small badge while it is shared.
    let nb = beside(app).unwrap_or_default();
    let owner = !app.joined.iter().any(|j| j.notebook == nb);
    let share = (p.sharing.is_some() || (owner && state.is_some() && crate::shared_page::anyone(&app.guests, &p.invites, &nb))).then_some(p.sharing.is_some());
    // Shared: a small badge in the address (who types, what guests can do).
    let typing = p.typist.as_ref().filter(|(_, t)| t.elapsed() < TYPING).map(|(who, _)| who.as_str());
    let badge = p.sharing.as_ref().map(|_| crate::shared_page::shared_badge(crate::shared_page::writers(&app.guests, &p.invites, &nb), typing));
    // 0.52.0: the downloads' ring (while there are any) before ⋮.
    let bar = bar(p, state.as_ref(), share, badge, crate::ytdlp::ring(app));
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
            // (pkg2 K) Where the pen can't be told from a finger (Linux), a touch marks.
            let touch_marks = p.marking.is_some() && touch_marks(crate::tablet::pen::attached(), crate::mode() == crate::Mode::Tablet, app.tablet.finger_draws);
            let page = Element::from(Page { view: v, frame: s.frame, cursor: s.cursor, editable: s.editable && v.owners_focus(), marking: p.marking.is_some(), tail: p.tail(), card: &p.card, swipe: p.t.swipe , chip: p.q.chip.is_some() , touch_marks });
            let page = container(page).id(page_id());
            if p.snip { stack![page, Element::from(Snip { from: None }), snip_hint()].into() } else { page.into() }
        }
        (Err(why), _) => missing(p, why.clone()),
        (Ok(_), None) => Space::new().into(),
    };
    // The tab overview instead of the page (pkg2 T).
    let card = if p.t.overview { super::tabbing::overview(app, p) } else { card };
    // Photographing the whole page, downloading a PDF: how far (into.rs).
    let card = match super::into::chip(p) {
        Some(chip) => stack![card, chip].into(),
        None => card,
    };
    // pkg2 Q: the chip at the end of selected text.
    let card = match super::fromweb::over_page(p) {
        Some(chip) => stack![card, chip].into(),
        None => card,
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
    // The bookmarks or the history (⋮), over the page.
    let card = match list_panel(app, p) {
        Some(list) => stack![card, list].into(),
        None => card,
    };
    // ⋮ › Downloads (pkg2 T).
    let card = match super::files::list(app, p) {
        Some(list) => stack![card, list].into(),
        None => card,
    };
    // pkg2 R: reading aloud's strip, the selection's chip, the lookup's card.
    let card = match super::reading::overlay(p) {
        Some(o) => stack![card, o].into(),
        None => card,
    };
    column![
        container(bar).padding(Padding { top: 8.0, right: 10.0, bottom: 0.0, left: 10.0 }),
        super::tabbing::strip(p),
        find,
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
    // Bookmarks first, then the pages seen (titles too); Schnellzugriff before all (pkg2 T).
    let pinned = super::tabbing::tiles_fitting(app, p, typed);
    let mut fits = n0te_core::browser::suggestions(&app.settings.web_bookmarks, &app.settings.web_history, typed, SUGGESTED);
    fits.retain(|f| !pinned.iter().any(|q| webshare::shown_full(&q.url) == webshare::shown_full(&f.url)));
    fits.truncate(SUGGESTED.saturating_sub(pinned.len()));
    let tiles = if typed.trim().is_empty() { super::tabbing::tiles(app, p) } else { None };
    if fits.is_empty() && pinned.is_empty() && tiles.is_none() {
        return None;
    }
    let mut col = column![].spacing(2);
    if let Some(t) = tiles {
        col = col.push(container(t).padding([6, 8]));
        if !fits.is_empty() {
            col = col.push(ui::divider());
        }
    }
    for (i, q) in pinned.into_iter().enumerate() {
        let line = row![ui::glyph(Glyph::Pin, theme::p().accent, 14.0), text(q.title.clone()).size(13).color(theme::p().text).wrapping(text::Wrapping::None), text(webshare::shown_full(&q.url)).size(12).color(theme::p().muted).wrapping(text::Wrapping::None)].spacing(10).align_y(Alignment::Center);
        let b = button(container(line).clip(true)).padding([7, 12]).width(Length::Fill).on_press(wm(Msg::GoTo(q.url.clone()))).style(ui::item_style(false));
        col = col.push(container(b).id(id(&format!("suggest-quick-{i}"))));
    }
    for (i, f) in fits.into_iter().enumerate() {
        let shown = webshare::shown_full(&f.url);
        let words: Element<'a, Message> = if f.title.is_empty() {
            text(shown).size(13).color(theme::p().text).wrapping(text::Wrapping::None).into()
        } else {
            row![text(f.title).size(13).color(theme::p().text).wrapping(text::Wrapping::None), text(shown).size(12).color(theme::p().muted).wrapping(text::Wrapping::None)].spacing(10).align_y(Alignment::Center).into()
        };
        let line = row![ui::glyph(if f.bookmark { Glyph::Star } else { Glyph::Globe }, if f.bookmark { theme::p().accent } else { theme::p().muted }, 14.0), words].spacing(10).align_y(Alignment::Center);
        let b = button(container(line).clip(true)).padding([7, 12]).width(Length::Fill).on_press(wm(Msg::GoTo(f.url))).style(ui::item_style(false));
        col = col.push(container(b).id(id(&format!("suggest-{i}"))));
    }
    let panel = container(col).padding(6).max_width(560).style(ui::menu_style);
    Some(container(opaque(panel)).padding(Padding { top: 4.0, right: 12.0, bottom: 0.0, left: 12.0 }).width(Length::Fill).into())
}

// --- pkg B: ⋮, the find bar, the bookmarks and the history ---------------------------------------

/// "⋮": three dots one above the other (no glyph of its own).
fn more_dots<'a>() -> Element<'a, Message> {
    let dot = || container(Space::new()).width(4).height(4).style(|_| container::Style { background: Some(theme::p().text.into()), border: Border { radius: 2.0.into(), ..Default::default() }, ..Default::default() });
    column![dot(), dot(), dot()].spacing(3).into()
}

/// "Auf der Seite suchen" under the bar: the field, "n von m", ↑ ↓, ✕.
fn find_bar<'a>(p: &'a Pane, s: Option<&super::State>) -> Element<'a, Message> {
    let Some(q) = &p.find else { return Space::new().into() };
    let count = match s.and_then(|s| s.find) {
        _ if q.is_empty() => String::new(),
        Some((_, 0)) => tr("Nichts gefunden").to_string(),
        Some((n, m)) => trf("{} von {}", &[&n, &m]),
        None => "…".to_string(),
    };
    let small = |g: Glyph, label: &'static str, m: Msg, what: &str| -> Element<'a, Message> {
        widgets::tip(container(button(container(ui::glyph(g, theme::p().text, 16.0)).center(32)).padding(0).width(32).height(32).on_press(wm(m)).style(ui::item_style(false))).id(id(what)), label)
    };
    let field = iced::widget::text_input(tr("Auf der Seite suchen"), q).id(id("find-input")).on_input(|t| wm(Msg::FindTyped(t))).on_submit(wm(Msg::FindNext(true))).size(14).padding([7, 12]).style(theme::field);
    let row = row![
        ui::glyph(Glyph::Search, theme::p().muted, 16.0),
        field,
        text(count).size(13).color(theme::p().muted).wrapping(text::Wrapping::None),
        small(Glyph::UpArrow, tr("Vorheriger Treffer"), Msg::FindNext(false), "find-prev"),
        small(Glyph::DownArrow, tr("Nächster Treffer"), Msg::FindNext(true), "find-next"),
        small(Glyph::Close, tr("Suche schließen"), Msg::Find(false), "find-close"),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    container(container(row).padding([4, 12]).width(Length::Fill).style(ui::bar_style(20.0))).padding(Padding { top: 5.0, right: 16.0, bottom: 0.0, left: 16.0 }).id(id("find")).into()
}

/// How many rows a list shows at most.
const LISTED: usize = 200;

/// The bookmarks or the history over the page (⋮): a click opens, ✕ takes out; the history can
/// be searched (title or address).
fn list_panel<'a>(app: &'a App, p: &'a Pane) -> Option<Element<'a, Message>> {
    use n0te_core::browser;
    let list = p.list.as_ref()?;
    let (title, rows): (&str, Vec<(String, String, String, bool)>) = match list {
        List::Bookmarks => (tr("Lesezeichen"), app.settings.web_bookmarks.iter().take(LISTED).map(|b| (b.url.clone(), b.title.clone(), String::new(), true)).collect()),
        List::History(q) => (
            tr("Verlauf"),
            browser::history_find(&app.settings.web_history, q, LISTED)
                .into_iter()
                .map(|v| {
                    let when = if v.at == 0 { String::new() } else { crate::library::age(std::time::UNIX_EPOCH + std::time::Duration::from_millis(v.at)) };
                    (v.url, v.title, when, false)
                })
                .collect(),
        ),
    };
    let close = widgets::tip(container(button(container(ui::glyph(Glyph::Close, theme::p().muted, 14.0)).center(30)).padding(0).width(30).height(30).on_press(wm(Msg::List(None))).style(ui::item_style(false))).id(id("list-close")), tr("Schließen"));
    let mut col = column![row![text(title.to_string()).size(16).color(theme::p().text).width(Length::Fill), close].align_y(Alignment::Center)].spacing(4);
    if let List::History(q) = list {
        col = col.push(iced::widget::text_input(tr("Im Verlauf suchen"), q).id(id("list-search")).on_input(|t| wm(Msg::ListTyped(t))).size(14).padding([7, 12]).style(theme::field));
    }
    let mut items = column![].spacing(2);
    if rows.is_empty() {
        let empty = match list {
            List::Bookmarks => tr("Noch keine Lesezeichen: ★ in der Adressleiste merkt sich eine Seite"),
            List::History(q) if q.is_empty() => tr("Noch keine Seiten besucht"),
            List::History(_) => tr("Nichts gefunden"),
        };
        items = items.push(container(text(empty).size(13).color(theme::p().muted)).padding([10, 12]));
    }
    for (i, (url, name, when, mark)) in rows.into_iter().enumerate() {
        let shown = webshare::shown_full(&url);
        let head = if name.is_empty() { shown.clone() } else { name };
        let mut sub = row![text(shown).size(12).color(theme::p().muted).wrapping(text::Wrapping::None)].spacing(10);
        if !when.is_empty() {
            sub = sub.push(text(when).size(12).color(theme::p().muted).wrapping(text::Wrapping::None));
        }
        let words = column![text(head).size(14).color(theme::p().text).wrapping(text::Wrapping::None), sub].spacing(1);
        let line = row![ui::glyph(if mark { Glyph::Star } else { Glyph::Globe }, if mark { theme::p().accent } else { theme::p().muted }, 15.0), container(words).clip(true).width(Length::Fill)].spacing(10).align_y(Alignment::Center);
        let open = button(line).padding([6, 10]).width(Length::Fill).on_press(wm(Msg::GoTo(url.clone()))).style(ui::item_style(false));
        let remove = if mark { Msg::Unstar(url) } else { Msg::Forget(url) };
        let x = widgets::tip(button(container(ui::glyph(Glyph::Close, theme::p().muted, 12.0)).center(28)).padding(0).width(28).height(28).on_press(wm(remove)).style(ui::item_style(false)), if mark { tr("Lesezeichen entfernen") } else { tr("Aus dem Verlauf nehmen") });
        items = items.push(container(row![open, x].spacing(4).align_y(Alignment::Center)).id(id(&format!("list-{i}"))));
    }
    col = col.push(iced::widget::scrollable(items).height(Length::Shrink).direction(iced::widget::scrollable::Direction::Vertical(iced::widget::scrollable::Scrollbar::new().width(3).scroller_width(3))));
    let panel = container(col).padding(10).max_width(560).max_height(520).style(ui::menu_style);
    Some(container(opaque(panel)).padding(Padding { top: 4.0, right: 12.0, bottom: 12.0, left: 12.0 }).width(Length::Fill).align_x(Alignment::End).into())
}

/// While marking: how (marker, pen, laser), the colour, "Alle löschen", end — a strip floating
/// over the page's bottom (Android's), [`PILL`] wide, [`PILL_ROOM`] from the bottom.
fn marking<'a>(p: &'a Pane) -> Option<Element<'a, Message>> {
    let m = p.marking.as_ref()?;
    let strip = strip_of(m.drawing.kind, m.drawing.colour, tr("Markierungen dieser Seite löschen"), |k| wm(Msg::MarkKind(k)), |c| wm(Msg::MarkColour(c)), wm(Msg::ClearMarks), wm(Msg::Mark(false)), &id, Length::Fixed(PILL.width));
    Some(container(opaque(strip)).align_bottom(Length::Fill).center_x(Length::Fill).padding(Padding { bottom: PILL_ROOM - PILL.height, ..Padding::ZERO }).into())
}

/// A marker or pen stroke that ends among `marks` (its number): the page snaps and keeps it.
fn ended(marks: &[WebMark]) -> Option<u32> {
    marks.iter().find_map(|m| match m {
        WebMark::Draw { stroke, kind, done: true, .. } if *kind != MarkKind::Laser => Some(*stroke),
        _ => None,
    })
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
fn bar<'a>(p: &'a Pane, s: Option<&super::State>, share: Option<bool>, badge: Option<Element<'a, Message>>, ring: Option<Element<'a, Message>>) -> Element<'a, Message> {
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
            let hint = trf("Mit {} suchen oder Adresse eingeben", &[&p.prefs.engine.name()]);
            let field = iced::widget::text_input(&hint, typed)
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
            // A private tab: its hat and glasses instead of the lock (pkg2 T).
            let shown = row![
                ui::glyph(if p.private { Glyph::Private } else if secure { Glyph::Lock } else { Glyph::Globe }, if p.private { theme::p().text } else { theme::p().muted }, 15.0),
                text(webshare::shown(&url)).size(14).color(theme::p().text).wrapping(text::Wrapping::None),
            ]
            .spacing(7)
            .align_y(Alignment::Center);
            let extra = super::reading::address_buttons(p).map_or(0.0, |(_, w)| w);
            let shown = button(container(shown).padding(Padding { top: 0.0, right: 40.0 + extra, bottom: 0.0, left: 12.0 }).center_y(38).clip(true))
                .padding(0)
                .width(Length::Fill)
                .on_press(wm(Msg::Edit(true)))
                .style(|_, status| button::Style {
                    background: Some(theme::alpha(theme::p().chrome, if matches!(status, button::Status::Hovered | button::Status::Pressed) { 0.85 } else { 0.7 }).into()),
                    text_color: theme::p().text,
                    border: Border { radius: 19.0.into(), ..Default::default() },
                    ..Default::default()
                });
            // ★ at the address's end: in the accent while the page is a bookmark.
            let star = widgets::tip(
                container(
                    button(container(ui::glyph(Glyph::Star, if p.starred { theme::p().accent } else { theme::p().muted }, 16.0)).center(30))
                        .padding(0)
                        .width(30)
                        .height(30)
                        .on_press_maybe(ok.then_some(wm(Msg::Star)))
                        .style(ui::item_style(false)),
                )
                .id(id("star")),
                if p.starred { tr("Lesezeichen entfernen") } else { tr("Lesezeichen") },
            );
            // pkg2 R: the book (and "Aa") before ★ when the page has an article.
            let star: Element<'a, Message> = match super::reading::address_buttons(p) {
                Some((b, _)) => row![b, star].spacing(2).align_y(Alignment::Center).into(),
                None => star,
            };
            let shown = stack![shown, container(star).padding(Padding { top: 0.0, right: 4.0, bottom: 0.0, left: 0.0 }).width(Length::Fill).height(38).align_x(Alignment::End).align_y(Alignment::Center)];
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
    // Typing an address: the field grows over the whole bar, the controls slide away to both
    // sides (squeezed and cut off as it grows; back at once when it closes).
    let trail_w = 6.0 * 40.0 + if share.is_some() { 40.0 } else { 0.0 } + if p.sharing.is_some() { 110.0 } else { 0.0 } + if ring.is_some() { 40.0 } else { 0.0 };
    let lead: Element<'a, Message> = row![back, forward, reload].spacing(2).align_y(Alignment::Center).into();
    let trail: Element<'a, Message> = row![
        badge,
        // How many tabs: the overview (pkg2 T).
        super::tabbing::count_button(p),
        tool(Glyph::Plus, tr("Neuer Tab"), "new-tab", ok.then_some(Msg::NewTab), false),
        mark,
        notes,
        // With guests to share it with: "Mit Gästen teilen" (Android's place, after the notes).
        share.map_or_else(|| Space::new().into(), |on| Element::from(container(crate::shared_page::share_button(on, wm(Msg::Share))).id(id("share")))),
        // Video downloads: how far, a click lists them (0.52.0).
        ring.unwrap_or_else(|| Space::new().into()),
        // ⋮: bookmarks, history, find, zoom, the browser's settings (pkg B); since 0.51 also "Im
        // Browser öffnen" and "Seiten tauschen" (as on Android: the address needs the room).
        widgets::tip(container(widgets::anchored(button(container(more_dots()).center(38)).padding(0).width(38).height(38).on_press(wm(Msg::Pressed)).style(move |t, st| {
            let mut b = ui::item_style(false)(t, st);
            b.border.radius = 19.0.into();
            if p.more.is_some() {
                b.background = Some(theme::alpha(theme::p().text, 0.14).into());
            }
            b
        }), |r| wm(Msg::More(Some(r))))).id(id("more")), tr("Mehr")),
        tool(Glyph::Close, tr("Schließen"), "close", Some(Msg::Close), false),
    ]
    .spacing(2)
    .align_y(Alignment::Center)
    .into();
    let f = p.bar_open();
    let squeeze = |e: Element<'a, Message>, w: f32| -> Element<'a, Message> { container(e).width(Length::Fixed((w * (1.0 - f)).max(0.0))).clip(true).into() };
    let row = if f <= 0.0 {
        row![lead, address, trail]
    } else if f >= 1.0 {
        row![address]
    } else {
        row![squeeze(lead, 3.0 * 40.0), address, squeeze(trail, trail_w)]
    };
    // A private tab: the bar tinted, so it is never taken for an ordinary one (pkg2 T).
    let private = p.private;
    container(row.spacing(2).align_y(Alignment::Center)).padding([5, 6]).width(Length::Fill).style(move |t| {
        let mut st = ui::bar_style(24.0)(t);
        if private {
            // Violet over the design's own (light and dark designs keep their glyphs readable).
            st.background = Some(Color::from_rgba8(0x7a, 0x52, 0xd0, 0.30).into());
            st.border = Border { color: Color::from_rgba8(0x7a, 0x52, 0xd0, 0.8), width: 1.0, radius: 24.0.into() };
        }
        st
    }).into()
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
    // pkg2 T: the Schnellzugriff dialog; a page's file field asking; pkg2 Q: the right click's menu, what is dragged out of the page.
    if let Some(l) = super::tabbing::quick_dialog(p).or_else(|| super::files::ask_layer(p)).or_else(|| super::fromweb::layer(p)) {
        return l;
    }
    // "Ganze Seite als Seiten", a PDF's question (into.rs).
    if let Some(l) = super::into::layer(p) {
        return l;
    }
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
    // pkg2 R: "Aa", the voices.
    if let Some(l) = super::reading::layer(p) {
        return l;
    }
    // ⋮: bookmarks, history, find, zoom, the desktop version, the browser's settings (pkg B).
    if let Some(at) = p.more {
        return stack![widgets::dismiss(wm(Msg::More(None))), widgets::popup(at, opaque(more_menu(p)))].into();
    }
    let Some(at) = p.tools else { return Space::new().into() };
    // 0.51.1: short items without descriptions; the video ones only with a video on the page.
    let item = |g: Glyph, title: &str, m: Msg, what: &str| -> Element<'a, Message> { container(ui::item(g, title, None, wm(m))).id(id(what)).into() };
    let mut items = vec![
        ui::section(tr("In die Notizen")),
        item(Glyph::Camera, tr("Bildschirmfoto"), Msg::Picture, "picture"),
        item(Glyph::Crop, tr("Ausschnitt"), Msg::Snip(true), "snip"),
        item(Glyph::Link, tr("Link"), Msg::LinkToNotes, "link"),
        item(Glyph::Page, tr("Ganze Seite als Seiten"), Msg::Into(super::into::Msg::Open), "whole"),
        crate::webpages::pane_item(),
    ];
    if p.page_video == Some(true) {
        items.push(ui::divider());
        items.push(crate::video::pane_item(false));
        items.push(crate::video::pane_item(true));
    }
    items.push(ui::divider());
    items.push(item(Glyph::Copy, tr("Link kopieren"), Msg::CopyLink, "copy"));
    let menu = compact(items);
    stack![widgets::dismiss(wm(Msg::Tools(None))), widgets::popup(at, opaque(menu))].into()
}

/// The videos of the page shown (core's script: its own `<video>`s that show, players of other
/// sites in it): the video items of ⋮ and the camera menu show only with one (0.51.1); several
/// are offered to pick from (0.52.0).
fn ask_video(p: &mut Pane) -> Task<Message> {
    p.page_video = None;
    p.page_videos.clear();
    let Ok(v) = p.view.as_ref() else { return Task::none() };
    let url = v.url();
    if n0te_core::video::youtube_id(&url).is_some() {
        p.page_videos = n0te_core::video::player::parse_page_videos("", &url);
        p.page_video = Some(true);
        return Task::none();
    }
    let job = v.script_job(n0te_core::video::player::PAGE_VIDEOS_JS.to_string(), std::time::Duration::from_secs(3));
    Task::perform(crate::dialogs::off_thread(move || job().map(|a| n0te_core::video::player::parse_page_videos(&a, &url)).unwrap_or_default()), |v| wm(Msg::PageVideos(v)))
}

/// How high a small menu may get (px; it scrolls past this).
const MENU_MAX_H: f32 = 520.0;

/// A small menu (0.51.1): [`COMPACT_W`] wide, 40 px rows, scrolling past [`MENU_MAX_H`] — as
/// Android's CompactMenu.
pub(crate) fn compact<'a>(items: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    compact_with(COMPACT_W, items)
}

/// A small menu `width` wide (the mini player's ⋯ is narrower).
pub(crate) fn compact_with<'a>(width: f32, items: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let list = iced::widget::scrollable(iced::widget::Column::with_children(items)).height(Length::Shrink);
    container(list).padding([6, 0]).width(width).max_height(MENU_MAX_H).style(ui::menu_style).into()
}

/// A small menu's width (Android's CompactMenu.WIDTH).
pub(crate) const COMPACT_W: f32 = 264.0;

/// The "⋮" menu (0.51.1, as Android): the most used things as icons on top (Lesezeichen,
/// Verlauf, Suchen, Link), a few short rows, and what concerns only this page under "Diese Seite ›".
fn more_menu<'a>(p: &'a Pane) -> Element<'a, Message> {
    let row_of = |g: Glyph, title: &str, trailing: Option<&str>, m: Message, what: &str| -> Element<'a, Message> { container(ui::item(g, title, trailing, m)).id(id(what)).into() };
    let view = p.view.as_ref().ok();
    if p.more_page {
        let mut items: Vec<Element<'a, Message>> = vec![
            container(button(row![text("‹").size(18), text(tr("Diese Seite")).size(14)].spacing(14).align_y(Alignment::Center)).padding([9, 16]).width(Length::Fill).on_press(wm(Msg::MorePage(false))).style(ui::item_style(false))).id(id("more-back")).into(),
            ui::divider(),
        ];
        items.extend(super::tabbing::page_items(p));
        if let (Some(v), Some(a)) = (view, super::block::active().filter(|a| a.prefs.ads || a.prefs.cookies)) {
            let url = v.url();
            if webshare::is_web(&url) {
                let on = !n0te_core::blocker::off_here(&a.prefs.off, &url);
                let note = match (on, v.state().blocked) {
                    (false, _) => tr("aus").to_string(),
                    (true, Some(n)) => n.to_string(),
                    (true, None) => tr("an").to_string(),
                };
                let r = row![ui::glyph(if on { Glyph::Lock } else { Glyph::Unlock }, theme::alpha(theme::p().text, 0.85), 19.0), text(tr("Blocker")).size(14).width(Length::Fill), text(note).size(12).font(theme::meta_font()).color(theme::p().muted), ui::switch(on)].spacing(12).align_y(Alignment::Center);
                items.push(container(button(r).padding([7, 16]).width(Length::Fill).on_press(wm(Msg::BlockHere(!on))).style(ui::item_style(false))).id(id("more-block")).into());
            }
        }
        // Only where the engine isn't a desktop browser already (the iPad).
        if cfg!(target_os = "ios")
            && let Some(v) = view
        {
            let r = row![ui::glyph(Glyph::Laptop, theme::alpha(theme::p().text, 0.85), 19.0), text(tr("Desktop-Version")).size(14).width(Length::Fill), ui::switch(v.desktop())].spacing(12).align_y(Alignment::Center);
            items.push(container(button(r).padding([7, 16]).width(Length::Fill).on_press(wm(Msg::Desktop)).style(ui::item_style(false))).id(id("more-desktop")).into());
        }
        items.push(row_of(Glyph::Globe, tr("Im Browser öffnen"), None, wm(Msg::Browser), "browser"));
        items.push(row_of(Glyph::Swap, tr("Seiten tauschen"), None, wm(Msg::Swap), "swap"));
        return compact(items);
    }
    let icon = |g: Glyph, label: &str, m: Message, what: &str| -> Element<'a, Message> {
        let c = column![ui::glyph(g, theme::p().text, 20.0), text(label.to_string()).size(10).color(theme::p().muted).wrapping(text::Wrapping::None)].spacing(3).align_x(Alignment::Center);
        container(button(container(c).center_x(Length::Fill)).padding([7, 2]).width(Length::Fill).on_press(m).style(ui::item_style(false))).width(Length::Fill).id(id(what)).into()
    };
    let icons = row![
        icon(Glyph::Star, tr("Lesezeichen"), wm(Msg::List(Some(List::Bookmarks))), "more-bookmarks"),
        icon(Glyph::List, tr("Verlauf"), wm(Msg::List(Some(List::History(String::new())))), "more-history"),
        icon(Glyph::Search, tr("Suchen"), wm(Msg::Find(true)), "more-find"),
        icon(Glyph::Copy, tr("Link"), wm(Msg::CopyLink), "more-copy"),
    ]
    .spacing(2)
    .padding([2, 6]);
    let zoom = view.map_or(100, |v| v.zoom().1);
    let step = |label: &str, m: Msg, what: &str| -> Element<'a, Message> {
        container(button(container(text(label.to_string()).size(18)).center(32)).padding(0).width(36).height(32).on_press(wm(m)).style(ui::item_style(false))).id(id(what)).into()
    };
    let zoom_row = row![
        ui::glyph(Glyph::Loupe, theme::alpha(theme::p().text, 0.85), 19.0),
        text(tr("Zoom")).size(14).width(Length::Fill),
        step("−", Msg::Zoom(Some(false)), "zoom-out"),
        container(button(text(format!("{zoom} %")).size(13).font(theme::meta_font())).padding([6, 6]).on_press(wm(Msg::Zoom(None))).style(ui::item_style(false))).id(id("zoom-reset")),
        step("+", Msg::Zoom(Some(true)), "zoom-in"),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let mut items: Vec<Element<'a, Message>> = vec![icons.into(), ui::divider(), container(zoom_row).padding(Padding { top: 2.0, right: 8.0, bottom: 2.0, left: 16.0 }).into()];
    items.extend(super::tabbing::more_items(p));
    // Reading aloud (translating isn't on this device: not shown).
    items.extend(super::reading::more_items(p));
    // Only with a video on the page.
    if p.page_video == Some(true) && crate::ytdlp::State::possible() {
        items.push(crate::ytdlp::more_item(p.url(), p.title()));
    }
    items.push(ui::divider());
    items.push(row_of(Glyph::Page, tr("Diese Seite"), Some("›"), wm(Msg::MorePage(true)), "more-page"));
    items.push(row_of(Glyph::Settings, tr("Einstellungen"), None, wm(Msg::Settings), "more-settings"));
    compact(items)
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
    /// A finger swiping in from an edge (pkg2 T): the arrow that grows with it.
    swipe: Option<super::tabbing::Swipe>,
    /// pkg2 Q: the selection's chip shows (a press or the wheel takes it away).
    chip: bool,
    /// While marking, one touch marks (two scroll): the pen comes as a finger (pkg2 K).
    touch_marks: bool,
}

#[derive(Default)]
struct PageState {
    /// The keyboard goes to the page.
    focused: bool,
    /// A mouse button held since it went down on the page.
    pressed: Option<Button>,
    /// A finger on the page: which, where it went down, where it was last, whether it scrolls.
    finger: Option<(iced::touch::Finger, Point, Point, bool)>,
    /// The modifier keys held (Ctrl + click opens a link in a new tab, Ctrl + wheel zooms).
    mods: keyboard::Modifiers,
    /// Ctrl + wheel turned this far since the last zoom step (px).
    zoom_wheel: f32,
    /// The finger went down at the left edge (Some(true): back) or the right (forward), pkg2 T.
    edge: Option<bool>,
    // pkg2 Q
    /// Where the left button went down on the page (page px).
    press: Option<(f32, f32)>,
    /// The mouse left the page with the button down: what was pressed is dragged out.
    out: bool,
    /// Text was selected when it went down (dragging it out quotes it).
    press_sel: bool,
    /// When the finger on the page went down (held long: the menu, pkg2 Q).
    finger_at: Option<std::time::Instant>,
    /// Touches while a touch marks (pkg2 K).
    touch: TouchMarking,
}

// --- pkg2 K: the pen that comes as a finger (Linux) ------------------------------------------------

/// Whether a touch marks while marking: where n0te can't tell the pen from a finger (n0te Tablet
/// without a pen backend: Linux, whose winit hands the pen over as a touch), or where the
/// fingers write anyway ("Mit dem Finger schreiben"). Elsewhere the pen comes as the pen
/// (Windows, the iPad: `web_pen`) and a finger scrolls.
pub fn touch_marks(pen_backend: bool, tablet: bool, finger_draws: bool) -> bool {
    finger_draws || (tablet && !pen_backend)
}

/// While a touch marks: the first one on the page draws; a second one gives the stroke up and
/// the two scroll the page (by the middle between them) until both lift.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct TouchMarking {
    drawing: Option<u64>,
    /// The fingers down (id, where), while two scroll.
    fingers: Vec<(u64, Point)>,
}

/// What a touch means while touches mark.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TouchIs {
    /// A point of the stroke (window position).
    Draw(Phase, Point),
    /// The stroke is given up (a second finger came, the system took the touch).
    Cancel,
    /// Two fingers moved the page by (dx, dy) px, at this place (window).
    Scroll(Point, f32, f32),
    Nothing,
}

impl TouchMarking {
    /// What `e` means (`inside`: whether it went down on the page).
    pub fn event(&mut self, e: iced::touch::Event, inside: bool) -> TouchIs {
        use iced::touch::Event as T;
        let mid = |f: &[(u64, Point)]| Point::new((f[0].1.x + f[1].1.x) / 2.0, (f[0].1.y + f[1].1.y) / 2.0);
        match e {
            T::FingerPressed { id, position } => {
                if self.drawing.is_none() && self.fingers.is_empty() {
                    if !inside {
                        return TouchIs::Nothing;
                    }
                    self.drawing = Some(id.0);
                    self.fingers.push((id.0, position));
                    return TouchIs::Draw(Phase::Down, position);
                }
                if self.fingers.len() < 2 {
                    self.fingers.push((id.0, position));
                }
                // A second finger: the stroke goes, the two scroll.
                if self.drawing.take().is_some() { TouchIs::Cancel } else { TouchIs::Nothing }
            }
            T::FingerMoved { id, position } => {
                if self.drawing == Some(id.0) {
                    return TouchIs::Draw(Phase::Move, position);
                }
                if self.fingers.len() == 2 && self.fingers.iter().any(|f| f.0 == id.0) {
                    let before = mid(&self.fingers);
                    for f in self.fingers.iter_mut().filter(|f| f.0 == id.0) {
                        f.1 = position;
                    }
                    let after = mid(&self.fingers);
                    return TouchIs::Scroll(after, before.x - after.x, before.y - after.y);
                }
                TouchIs::Nothing
            }
            T::FingerLifted { id, position } => {
                self.fingers.retain(|f| f.0 != id.0);
                if self.drawing == Some(id.0) {
                    self.drawing = None;
                    return TouchIs::Draw(Phase::Up, position);
                }
                TouchIs::Nothing
            }
            T::FingerLost { id, .. } => {
                self.fingers.retain(|f| f.0 != id.0);
                if self.drawing == Some(id.0) {
                    self.drawing = None;
                    return TouchIs::Cancel;
                }
                TouchIs::Nothing
            }
        }
    }
}

/// How near the card's side a finger starts a swipe back / forward, and how far it must come.
const EDGE: f32 = 24.0;
pub const SWIPE_GO: f32 = 90.0;

/// A finger held this long without moving opens n0te's menu for what is there (pkg2 Q).
const HOLD: std::time::Duration = std::time::Duration::from_millis(550);

pub(crate) fn mods(m: keyboard::Modifiers) -> Mods {
    Mods { shift: m.shift(), ctrl: m.control(), alt: m.alt(), meta: m.logo() }
}

/// The key a pressed iced key stands for (None: text, or nothing for the page).
pub(crate) fn key_of(key: &IKey, m: keyboard::Modifiers) -> Option<Key> {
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
        // (pkg2 K) A touch that marks: the stroke, or two fingers scrolling.
        if self.touch_marks
            && let Event::Touch(t) = event
        {
            let inside = matches!(t, iced::touch::Event::FingerPressed { position, .. } if b.contains(*position));
            match st.touch.event(*t, inside) {
                TouchIs::Draw(phase, at) => {
                    let (x, y) = Self::at(b, at);
                    shell.publish(wm(Msg::Draw(phase, x, y)));
                }
                TouchIs::Cancel => shell.publish(wm(Msg::DrawCancel)),
                TouchIs::Scroll(at, dx, dy) => {
                    let (x, y) = Self::at(b, at);
                    send(WebInput::Wheel { x, y, dx, dy, mods: Mods::NONE });
                }
                TouchIs::Nothing => return,
            }
            shell.capture_event();
            return;
        }
        let held = mods(st.mods);
        match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => st.mods = *m,
            // The browser's shortcuts while the page has the keyboard (pkg B); the address bar
            // and the find bar take the keyboard themselves.
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) if st.focused && !shell.is_event_captured() && shortcut(key, *modifiers).is_some() => {
                let Some(k) = shortcut(key, *modifiers) else { return };
                if matches!(k, Shortcut::Address | Shortcut::NewTab | Shortcut::Find | Shortcut::PrivateTab | Shortcut::Overview) {
                    self.set_focus(st, false);
                }
                shell.publish(wm(Msg::Shortcut(k)));
                shell.capture_event();
                return;
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if st.mods.control() && cursor.is_over(b) => {
                // Ctrl + wheel: zoom, a step per notch (a touchpad's pixels add up first).
                st.zoom_wheel += match delta {
                    mouse::ScrollDelta::Lines { y, .. } => y * LINE,
                    mouse::ScrollDelta::Pixels { y, .. } => *y,
                };
                if st.zoom_wheel.abs() >= LINE {
                    shell.publish(wm(Msg::Zoom(Some(st.zoom_wheel > 0.0))));
                    st.zoom_wheel = 0.0;
                }
                shell.capture_event();
                return;
            }
            Event::Mouse(mouse::Event::ButtonPressed(btn)) => {
                let Some(pos) = cursor.position_over(b) else {
                    self.set_focus(st, false);
                    return;
                };
                let Some(button) = button_of(*btn) else { return };
                self.set_focus(st, true);
                let (x, y) = Self::at(b, pos);
                st.pressed = Some(button);
                // pkg2 R: the selection's chip goes (and is asked for again on release).
                shell.publish(wm(Msg::Read(super::reading::Msg::Pressed)));
                send(WebInput::Pointer { phase: Phase::Down, x, y, button, mods: held });
                // pkg2 Q: a press may start a drag out of the page; the chip goes; a right click
                // opens n0te's own menu for what is there.
                if button == Button::Left {
                    st.press = Some((x, y));
                    st.press_sel = self.chip;
                    st.out = false;
                    if self.chip {
                        shell.publish(wm(Msg::Q(super::fromweb::Msg::Touched)));
                    }
                } else if button == Button::Right && !self.marking {
                    shell.publish(wm(Msg::Q(super::fromweb::Msg::Context(x, y))));
                }
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(btn)) => {
                let Some(button) = button_of(*btn) else { return };
                if st.pressed == Some(button) {
                    st.pressed = None;
                    let pos = cursor.position().unwrap_or(b.position());
                    let (x, y) = Self::at(b, pos);
                    send(WebInput::Pointer { phase: Phase::Up, x, y, button, mods: held });
                    // pkg2 Q: dropped (out of the page), or is text selected now?
                    if button == Button::Left && !self.marking {
                        if st.out {
                            shell.publish(wm(Msg::Q(super::fromweb::Msg::DragDrop(pos))));
                        } else if b.contains(pos) {
                            shell.publish(wm(Msg::Q(super::fromweb::Msg::Released)));
                        }
                        st.out = false;
                        st.press = None;
                    }
                    if button == Button::Left {
                        shell.publish(wm(Msg::Read(super::reading::Msg::Released)));
                    }
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                // pkg2 Q: out of the page with the left button down: what was pressed is dragged.
                if st.pressed == Some(Button::Left)
                    && !self.marking
                    && !b.contains(*position)
                    && let Some((px, py)) = st.press
                {
                    if st.out {
                        shell.publish(wm(Msg::Q(super::fromweb::Msg::DragMove(*position))));
                    } else {
                        st.out = true;
                        shell.publish(wm(Msg::Q(super::fromweb::Msg::DragOut(px, py, st.press_sel, *position))));
                    }
                }
                if st.pressed.is_some() || b.contains(*position) {
                    let (x, y) = Self::at(b, *position);
                    send(WebInput::Pointer { phase: Phase::Move, x, y, button: st.pressed.unwrap_or(Button::None), mods: Mods::NONE });
                }
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let Some(pos) = cursor.position_over(b) else { return };
                if self.chip {
                    shell.publish(wm(Msg::Q(super::fromweb::Msg::Touched)));
                }
                let (x, y) = Self::at(b, pos);
                let (dx, dy) = match delta {
                    mouse::ScrollDelta::Lines { x, y } => (-x * LINE, -y * LINE),
                    mouse::ScrollDelta::Pixels { x, y } => (-x, -y),
                };
                send(WebInput::Wheel { x, y, dx, dy, mods: held });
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
                    st.finger_at = Some(std::time::Instant::now());
                    self.set_focus(st, true);
                    // From an edge (n0te Tablet): back or forward, not while marking (pkg2 T).
                    st.edge = if self.marking { None } else if position.x - b.x <= EDGE { Some(true) } else if b.x + b.width - position.x <= EDGE { Some(false) } else { None };
                }
                shell.capture_event();
            }
            Event::Touch(iced::touch::Event::FingerMoved { id, position }) => {
                let Some((f, start, last, moving)) = st.finger.as_mut().filter(|f| f.0 == *id) else { return };
                let _ = f;
                if !*moving && start.distance(*position) > SLOP {
                    *moving = true;
                    // Up or down first: it scrolls after all.
                    let (dx, dy) = (position.x - start.x, position.y - start.y);
                    if st.edge.is_some_and(|back| dy.abs() > dx.abs() || (back && dx < 0.0) || (!back && dx > 0.0)) {
                        st.edge = None;
                    }
                }
                if let Some(back) = st.edge {
                    let dx = (position.x - start.x).abs();
                    shell.publish(wm(Msg::Swipe(Some(super::tabbing::Swipe { back, dx, y: position.y - b.y }))));
                    shell.capture_event();
                    return;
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
                if st.edge.take().is_some() && moving {
                    shell.publish(wm(Msg::Swipe(None)));
                    shell.capture_event();
                    return;
                }
                // (Marking: a finger scrolls only, it never clicks.)
                // pkg2 Q: held without moving: n0te's menu for what is there (as a right click).
                let held = st.finger_at.take().is_some_and(|t| t.elapsed() >= HOLD);
                if !moving && !self.marking && held {
                    let (x, y) = Self::at(b, start);
                    shell.publish(wm(Msg::Q(super::fromweb::Msg::Context(x, y))));
                } else if !moving && !self.marking {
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
                    if st.edge.take().is_some() {
                        // (Lost: no step back or forward.)
                        shell.publish(wm(Msg::Swipe(Some(super::tabbing::Swipe { back: true, dx: 0.0, y: 0.0 }))));
                        shell.publish(wm(Msg::Swipe(None)));
                    }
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
        // A swipe from an edge: an arrow in a circle that comes in with the finger (pkg2 T).
        if let Some(sw) = self.swipe.filter(|sw| sw.dx > 4.0) {
            draw_swipe(renderer, b, sw);
        }
        // The stroke being drawn, at once (the page's picture follows).
        if let Some((pts, kind, colour)) = &self.tail {
            draw_tail(renderer, b, pts, *kind, *colour);
        }
    }
}

/// The swipe's arrow: a circle at the edge, coming in with the finger (at most [`SWIPE_GO`]),
/// in the accent once letting go would go back / forward.
fn draw_swipe(renderer: &mut iced::Renderer, b: Rectangle, sw: super::tabbing::Swipe) {
    use iced::advanced::graphics::geometry::Renderer as _;
    use iced::widget::canvas;
    let k = (sw.dx / SWIPE_GO).min(1.0);
    let r = 18.0 + 4.0 * k;
    let x = if sw.back { r * 0.4 + k * 36.0 } else { b.width - r * 0.4 - k * 36.0 };
    let y = sw.y.clamp(r + 8.0, (b.height - r - 8.0).max(r + 8.0));
    let ready = sw.dx >= SWIPE_GO;
    let mut frame = canvas::Frame::new(renderer, b.size());
    let c = Point::new(x, y);
    frame.fill(&canvas::Path::circle(c, r), if ready { theme::p().accent } else { Color { a: 0.92, ..theme::p().surface } });
    let ink = if ready { theme::p().on_accent } else { theme::p().text };
    let d = if sw.back { -1.0 } else { 1.0 };
    let arrow = canvas::Path::new(|p| {
        p.move_to(Point::new(x - 7.0 * d, y));
        p.line_to(Point::new(x + 7.0 * d, y));
        p.move_to(Point::new(x - 1.0 * d, y - 6.0));
        p.line_to(Point::new(x - 7.0 * d, y));
        p.line_to(Point::new(x - 1.0 * d, y + 6.0));
    });
    frame.stroke(&arrow, canvas::Stroke::default().with_color(Color { a: 0.4 + 0.6 * k, ..ink }).with_width(2.4).with_line_cap(canvas::LineCap::Round).with_line_join(canvas::LineJoin::Round));
    let geometry = frame.into_geometry();
    renderer.with_layer(b, |r| r.with_translation(iced::Vector::new(b.x, b.y), |r| r.draw_geometry(geometry)));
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
        let prefs = self.web_prefs();
        let here = self.nb_info();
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
                Err(_) => {
                    *w = Pane::open(url, data).with_prefs(prefs);
                    w.notebook = here;
                }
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
        let info = self.nb_info();
        let Screen::Notebook(s) = &mut self.screen else { return Task::none() };
        let mut p = Pane::open(url, data).with_prefs(prefs);
        p.invites = invites;
        p.notebook = info;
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
        let (snap, keep) = (self.settings.web_mark_snap, self.settings.web_mark_keep);
        let Screen::Notebook(s) = &mut self.screen else { return };
        let Some(p) = s.web.as_mut().filter(|p| p.sharing.as_ref().is_some_and(|sh| sh.sharer.notebook == nb)) else { return };
        // A guest's stroke that ended: it snaps and is kept as the owner's settings say (pkg2 K).
        if let Some((who, stroke)) = p.guest_mark(guest, mark)
            && let Ok(v) = p.view.as_ref()
            && let Some(job) = v.finish_mark(who, stroke, snap, keep)
        {
            super::keep_mark(job, nb.to_string(), v.url());
        }
    }

    /// The pen while the web page is being marked (n0te Tablet: Windows, the iPad): a stroke that
    /// goes down on the page card is a mark (its moves and lift too). None: not the page's.
    pub(crate) fn web_pen(&mut self, e: &crate::tablet::pen::PenEvent) -> Option<Task<Message>> {
        use crate::tablet::pen::Phase as P;
        let (snap, keep) = (self.settings.web_mark_snap, self.settings.web_mark_keep);
        let Screen::Notebook(s) = &mut self.screen else { return None };
        let nb = s.panes.first().map(|o| o.id.clone()).unwrap_or_default();
        let p = s.web.as_mut()?;
        let m = p.marking.as_ref()?;
        let card = p.card.get();
        let at = |x: f32, y: f32| (x - card.x, y - card.y);
        // A stroke that ended snaps to text and is kept (pkg2 K).
        let finish = |p: &Pane, ended: Option<u32>| {
            if let (Some(stroke), Ok(v)) = (ended, p.view.as_ref())
                && let Some(job) = v.finish_mark(0, stroke, snap, keep)
            {
                super::keep_mark(job, nb.clone(), v.url());
            }
        };
        match e.phase {
            P::Down => {
                let s0 = e.last()?;
                if !card.contains(Point::new(s0.x, s0.y)) {
                    return None;
                }
                let (x, y) = at(s0.x, s0.y);
                let ended = p.draw(Phase::Down, x, y);
                finish(p, ended);
            }
            P::Move | P::Up if m.drawing.drawing() => {
                for s0 in &e.samples {
                    let (x, y) = at(s0.x, s0.y);
                    p.draw(Phase::Move, x, y);
                }
                if e.phase == P::Up {
                    let (x, y) = e.last().map_or((0.0, 0.0), |s0| at(s0.x, s0.y));
                    let ended = p.draw(Phase::Up, x, y);
                    finish(p, ended);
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
        // Einstellungen › Browser's things (pkg B) apart; then the pane follows the page shown
        // (its history, zoom, search, ★, the tabs to bring back).
        // Tabs closing are remembered first ("Zuletzt geschlossen", pkg2 T).
        match &m {
            Msg::CloseTab(i) => self.tab_closing(*i),
            Msg::Close => self.pane_closing(),
            _ => {}
        }
        let task = match m {
            // pkg2 T
            Msg::Tabs(m) => self.on_tabs(m),
            Msg::Files(m) => self.on_files(m),
            Msg::Read(r) => self.on_reading(r),
            m if m.browser() => self.on_browser(m),
            m => self.web_message(m),
        };
        self.browser_follow();
        // The browser's lists changed: to n0te-sync (the own devices), pkg2 T.
        let task = if self.browse.dirty { Task::batch([task, self.browser_push()]) } else { task };
        // pkg2 R: a loaded page is asked whether it has an article.
        Task::batch([task, self.reading_follow()])
    }

    fn web_message(&mut self, m: Msg) -> Task<Message> {
        if let Msg::Changed = m {
            super::seen();
        }
        if let Msg::Start = m {
            return self.start_browser();
        }
        if let Msg::Into(m) = m {
            return self.on_into(m);
        }
        // pkg2 Q
        if let Msg::Q(m) = m {
            return self.on_from_web(m);
        }
        let start = self.browser_start();
        let (engine, home) = (self.settings.web_engine, self.settings.web_home.clone());
        let guests_type = self.settings.web_guests_type;
        // pkg2 K: marks snap to text, are kept.
        let (snap, keep) = (self.settings.web_mark_snap, self.settings.web_mark_keep);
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
        let mut card: Option<String> = None;
        let mut confirmed = false;
        let mut task = Task::none();
        let mut downloads: Vec<String> = Vec::new();
        match m {
            Msg::Start | Msg::Into(_) | Msg::Q(_) => {}
            Msg::Tabs(_) | Msg::Files(_) | Msg::Read(_) => {}
            Msg::Swipe(sw) => {
                // Let go far enough from the edge: back / forward.
                if let (None, Some(was)) = (sw, p.t.swipe)
                    && was.dx.abs() >= SWIPE_GO
                {
                    if was.back { view.into_iter().for_each(|v| v.back()) } else { view.into_iter().for_each(|v| v.forward()) }
                }
                p.t.swipe = sw;
            }
            // (Einstellungen › Browser's own: App::on_browser.)
            Msg::More(_) | Msg::Star | Msg::List(_) | Msg::ListTyped(_) | Msg::Unstar(_) | Msg::Forget(_) | Msg::Find(_) | Msg::FindTyped(_) | Msg::FindNext(_) | Msg::Zoom(_) | Msg::Desktop | Msg::Settings | Msg::Shortcut(_) | Msg::BlockHere(_) | Msg::MorePage(_) | Msg::PageVideos(_) => {}
            Msg::Edit(true) => {
                // The address to change (nothing at the search's own page), all of it selected.
                let url = p.url();
                p.editing = Some(if url == start || n0te_core::browser::is_start(&url, engine, &home) { String::new() } else { url });
                p.edit_at = Some(Instant::now());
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
                if let Some(u) = typed.as_deref().and_then(|t| webshare::address_in(engine, t)) {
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
                // Clicks that asked for a new window: new tabs (after the rest is done).
                let fresh = view.map(|v| v.take_new_tabs()).unwrap_or_default();
                // A file field asks for a file (pkg2 T): n0te asks the person (not while shared:
                // a guest may have pressed it).
                if let Some((accept, multiple)) = view.and_then(|v| v.take_file_ask()) {
                    if p.sharing.is_none() {
                        p.t.file = Some(super::files::Ask { accept, multiple });
                    } else if let Some(v) = view {
                        v.files(None);
                    }
                }
                // Links and downloads the page asks to hand to the system: at once only after
                // the owner's own click or key and while the page isn't shared (one every 2 s at
                // most); else the owner is asked.
                for o in view.map(|v| v.take_outside()).unwrap_or_default() {
                    // A PDF: into the notebook? (asked, into.rs)
                    if o.pdf {
                        p.into.pdf_asked(o.url);
                        continue;
                    }
                    let theirs = p.sharing.is_none() && view.is_some_and(|v| v.owner_gesture(&o));
                    let now = Instant::now();
                    if !theirs {
                        if p.asks.len() < MAX_ASKS && !p.asks.iter().any(|a| a.url == o.url) {
                            p.asks.push_back(o);
                        }
                    } else if o.download {
                        // A download: into the Downloads folder by n0te itself (pkg2 T).
                        downloads.push(o.url);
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
                // The marks kept for the page, once it has loaded (pkg2 K).
                if keep {
                    p.restore_kept(&nb);
                }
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
            // "Markierungen dieser Seite löschen": on the page and what is kept of it (pkg2 K).
            Msg::ClearMarks => {
                if let Some(v) = view {
                    v.clear_marks();
                    super::forget_marks(Some((&nb, &v.url())));
                }
            }
            Msg::DrawCancel => p.draw_cancel(),
            Msg::Draw(phase, x, y) => {
                // A stroke that ended: it snaps to text and is kept (pkg2 K).
                if let Some(stroke) = p.draw(phase, x, y)
                    && let Ok(v) = p.view.as_ref()
                    && let Some(job) = v.finish_mark(0, stroke, snap, keep)
                {
                    super::keep_mark(job, nb.clone(), v.url());
                }
            }
            // The owner's word on what the page asked to open.
            Msg::Outside(yes) => {
                if let Some(o) = p.asks.pop_front()
                    && yes
                    && (webshare::is_web(&o.url) || webshare::goes_outside(&o.url))
                {
                    if o.download && webshare::is_web(&o.url) { downloads.push(o.url) } else { out = Some(o.url) }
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
                        p.sharing = Some(Sharing { sharer: Sharer::new(&nb, sink), seen: 0, typing: guests_type });
                        p.tick();
                        say = Some(tr("Geteilt: deine Gäste sehen die Seite").into());
                    }
                }
            }
            Msg::Back => view.into_iter().for_each(|v| v.back()),
            Msg::Forward => view.into_iter().for_each(|v| v.forward()),
            Msg::Reload => view.into_iter().for_each(|v| v.reload()),
            Msg::Stop => view.into_iter().for_each(|v| v.stop()),
            Msg::Tools(at) => {
                p.tools = if p.tools.is_some() || view.is_none() { None } else { at };
                p.more = None;
                if p.tools.is_some() {
                    task = ask_video(p);
                }
            }
            Msg::Badge(at) => p.badge = if p.badge.is_some() || p.sharing.is_none() { None } else { at },
            Msg::NewTab => {
                if p.new_tab(&start) {
                    p.editing = Some(String::new());
                    p.edit_at = Some(Instant::now());
                    task = iced::widget::operation::focus(id("address-input"));
                } else {
                    say = Some(trf("Höchstens {} Tabs", &[&MAX_TABS]));
                }
                p.tick();
            }
            Msg::ShowTab(i) => {
                p.editing = None;
                p.t.overview = false;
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
                p.more = None;
                out = Some(p.url()).filter(|u| webshare::is_web(u));
            }
            Msg::CopyLink => {
                p.tools = None;
                say = Some(tr("Link kopiert").into());
                task = iced::clipboard::write(p.url());
            }
            Msg::Swap => {
                p.more = None;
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
                // Where it came from goes with it (pkg2 Q).
                let src = view.and_then(|v| super::fromweb::source_now(&v.title(), &v.url()));
                match frame {
                    _ if read_only => say = Some(tr("Nur lesen: hier kommt nichts dazu").into()),
                    None => say = Some(tr("Kein Bild von der Seite möglich").into()),
                    Some(f) => task = Task::perform(crate::dialogs::off_thread(move || picture(&f, part, src)), |r| Message::Picture(crate::images::Msg::Ready(vec![r]))),
                }
            }
            Msg::LinkToNotes => {
                p.tools = None;
                if read_only {
                    say = Some(tr("Nur lesen: hier kommt nichts dazu").into());
                } else {
                    // pkg2 Q: a card (or the plain link) with its source.
                    card = Some(p.url());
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
        if let Some(u) = card {
            task = Task::batch([task, self.make_card(u, None)]);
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
        for u in downloads {
            task = Task::batch([task, self.download(&u)]);
        }
        task
    }

    /// "+" → Browser: the search's page beside the notebook, or a new tab in the pane open
    /// there, the address bar ready for typing.
    pub(crate) fn start_browser(&mut self) -> Task<Message> {
        self.chrome.menu = None;
        let start = self.browser_start();
        let open = matches!(&self.screen, Screen::Notebook(s) if s.web.is_some());
        // The notebook's own tabs and ("Tabs wiederherstellen") the general ones of last time
        // instead (the one shown then shows; pkg2 T).
        if !open && let Some(opened) = self.restore_tabs() {
            if let Screen::Notebook(s) = &mut self.screen
                && let Some(p) = &mut s.web
            {
                p.tick();
            }
            return opened;
        }
        let opened = if open { Task::none() } else { self.open_web(&start) };
        let Screen::Notebook(s) = &mut self.screen else { return opened };
        let Some(p) = &mut s.web else { return opened };
        if open && !p.new_tab(&start) {
            self.say(trf("Höchstens {} Tabs", &[&MAX_TABS]));
            return opened;
        }
        p.editing = Some(String::new());
        p.edit_at = Some(Instant::now());
        p.tick();
        Task::batch([opened, iced::widget::operation::focus(id("address-input"))])
    }

    // --- pkg B: Einstellungen › Browser, ⋮, ★, the find bar, zoom, shortcuts ------------------

    /// Where the browser from "+" and a new tab start: the start page set, else the search
    /// engine's (tests: their own page, `App::web_start`).
    pub(crate) fn browser_start(&self) -> String {
        if self.web_start != webshare::START { self.web_start.clone() } else { self.settings.web_start() }
    }

    /// How the pane's pages come now (Einstellungen › Browser, the design).
    pub(crate) fn web_prefs(&self) -> Prefs {
        Prefs { dark: self.settings.web_dark && theme::p().dark, desktop: self.settings.web_desktop, engine: self.settings.web_engine }
    }

    /// The blocker's switches (Einstellungen › Browser, the sites it is off on) to every page
    /// of the app; the lists are kept in n0te's cache (nowhere in tests: nothing downloaded).
    pub(crate) fn web_block_sync(&self) {
        let st = &self.settings;
        let prefs = n0te_core::blocker::Prefs { ads: st.web_block_ads, cookies: st.web_block_cookies, off: st.web_block_off.clone() };
        super::block::set_prefs(prefs, self.persist_settings.then(n0te_platform::paths::cache_dir));
    }

    /// The settings changed: the open pages follow.
    pub(crate) fn web_apply_prefs(&mut self) {
        let prefs = self.web_prefs();
        if let Screen::Notebook(s) = &mut self.screen
            && let Some(p) = &mut s.web
        {
            p.apply(prefs);
        }
    }

    /// Esc: the web pane's ⋮ menu, the list over the page, the address bar or the find bar
    /// closes (one at a time); false when none is open.
    pub(crate) fn web_escape(&mut self) -> bool {
        let Screen::Notebook(s) = &mut self.screen else { return false };
        let Some(p) = &mut s.web else { return false };
        if p.more.take().is_some() || p.list.take().is_some() || p.editing.take().is_some() {
            return true;
        }
        if p.find.take().is_some() {
            p.found_on.clear();
            if let Ok(v) = &p.view {
                v.find("", 0);
            }
            return true;
        }
        false
    }

    fn save_settings(&self) {
        if self.persist_settings {
            self.settings.save();
        }
    }

    /// After every message: the page shown goes into the history once it loaded (its title
    /// when it comes), its host's zoom applies, the search runs again on a new page, ★ shows
    /// whether it is a bookmark, the tabs are kept to bring back; the design's darkness follows.
    fn browser_follow(&mut self) {
        use n0te_core::browser;
        let prefs = self.web_prefs();
        let Screen::Notebook(s) = &mut self.screen else { return };
        let Some(p) = &mut s.web else { return };
        if p.prefs != prefs {
            p.apply(prefs);
        }
        let mut changed = false;
        if let Ok(v) = p.view.as_ref() {
            let st = v.state();
            let url = st.url.clone();
            // (A private tab's pages never go into the history, pkg2 T.)
            if !st.loading && webshare::is_web(&url) && p.private {
                p.kept = url.clone();
                p.kept_title = st.title.clone();
            }
            if !st.loading && webshare::is_web(&url) && !p.private {
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
                if url != p.kept {
                    p.kept = url.clone();
                    p.kept_title = st.title.clone();
                    browser::visited(&mut self.settings.web_history, &url, &st.title, now);
                    changed = true;
                } else if st.title != p.kept_title {
                    p.kept_title = st.title.clone();
                    changed |= browser::retitle(&mut self.settings.web_history, &url, &st.title);
                }
                // The search again on a new page.
                if let Some(q) = p.find.as_ref().filter(|q| !q.is_empty())
                    && p.found_on != url
                {
                    p.found_on = url.clone();
                    v.find(q, 0);
                }
            }
            // Each host its own zoom.
            let host = browser::host_of(&url);
            if !host.is_empty() && v.zoom().0 != host {
                v.set_zoom(&host, browser::zoom_of(&self.settings.web_zoom, &url));
            }
            p.starred = browser::is_bookmark(&self.settings.web_bookmarks, &v.shown_url());
        }
        // The tabs to bring back: the notebook's own, the general ones (pkg2 T: groups, never
        // private ones; kept only when they changed).
        let tabs = self.follow_tabs();
        if changed || tabs {
            // The history or the notebook's tabs changed: to the own devices too.
            self.browse.dirty = true;
            self.save_settings();
        }
    }

    /// ⋮, ★, the bookmarks and the history, the find bar, zoom, the desktop version, shortcuts.
    fn on_browser(&mut self, m: Msg) -> Task<Message> {
        use n0te_core::browser;
        // Shortcuts: what the bar's controls do.
        if let Msg::Shortcut(k) = m {
            let tabs = match &self.screen {
                Screen::Notebook(s) => s.web.as_ref().map(|p| (p.at, p.tab_count())),
                Screen::Library => None,
            };
            let Some((at, n)) = tabs else { return Task::none() };
            let m = match k {
                Shortcut::Address => Msg::Edit(true),
                Shortcut::NewTab => Msg::NewTab,
                Shortcut::CloseTab => Msg::CloseTab(at),
                Shortcut::NextTab => Msg::ShowTab((at + 1) % n),
                Shortcut::PrevTab => Msg::ShowTab((at + n - 1) % n),
                Shortcut::Reload => Msg::Reload,
                Shortcut::Back => Msg::Back,
                Shortcut::Forward => Msg::Forward,
                Shortcut::Find => Msg::Find(true),
                Shortcut::Star => Msg::Star,
                Shortcut::ZoomIn => Msg::Zoom(Some(true)),
                Shortcut::ZoomOut => Msg::Zoom(Some(false)),
                Shortcut::ZoomReset => Msg::Zoom(None),
                Shortcut::ReopenTab => Msg::Tabs(super::tabbing::Msg::Reopen(None)),
                Shortcut::Overview => Msg::Tabs(super::tabbing::Msg::Overview(true)),
                Shortcut::PrivateTab => Msg::Tabs(super::tabbing::Msg::NewPrivate),
                Shortcut::Reader => Msg::Read(super::reading::Msg::Toggle),
            };
            return self.on_web(m);
        }
        if let Msg::Settings = m {
            if let Screen::Notebook(s) = &mut self.screen
                && let Some(p) = &mut s.web
            {
                p.more = None;
            }
            self.show_settings = true;
            self.settings_page.section = crate::settings_ui::Section::Browser;
            return iced::widget::operation::snap_to(crate::settings_ui::content_id(), iced::widget::operation::RelativeOffset::START);
        }
        let Screen::Notebook(s) = &mut self.screen else { return Task::none() };
        let Some(p) = &mut s.web else { return Task::none() };
        let view = p.view.as_ref().ok();
        let mut say: Option<String> = None;
        let mut task = Task::none();
        let mut save = false;
        let mut block = false;
        match m {
            Msg::More(at) => {
                p.more = if p.more.is_some() { None } else { at };
                p.more_page = false;
                p.tools = None;
                if p.more.is_some() {
                    return ask_video(p);
                }
            }
            Msg::MorePage(on) => p.more_page = on,
            Msg::PageVideos(v) => {
                p.page_video = Some(!v.is_empty());
                p.page_videos = v;
            }
            Msg::Star => {
                p.more = None;
                let (url, title) = (p.url(), p.title());
                if webshare::is_web(&url) {
                    let on = browser::toggle_bookmark(&mut self.settings.web_bookmarks, &url, &title);
                    p.starred = on;
                    say = Some(if on { tr("Lesezeichen gespeichert") } else { tr("Lesezeichen entfernt") }.into());
                    save = true;
                }
            }
            Msg::List(l) => {
                p.more = None;
                p.editing = None;
                p.list = l;
                if matches!(p.list, Some(List::History(_))) {
                    task = iced::widget::operation::focus(id("list-search"));
                }
            }
            Msg::ListTyped(t) => {
                if let Some(List::History(q)) = p.list.as_mut() {
                    *q = t;
                }
            }
            Msg::Unstar(u) => {
                browser::remove_bookmark(&mut self.settings.web_bookmarks, &u);
                save = true;
            }
            Msg::Forget(u) => {
                browser::forget(&mut self.settings.web_history, &u);
                save = true;
            }
            Msg::Find(on) => {
                p.more = None;
                if on {
                    let q = p.find.get_or_insert_with(String::new).clone();
                    if let Some(v) = view.filter(|_| !q.is_empty()) {
                        v.find(&q, 0);
                    }
                    task = Task::batch([iced::widget::operation::focus(id("find-input")), iced::widget::operation::select_all(id("find-input"))]);
                } else {
                    p.find = None;
                    p.found_on.clear();
                    if let Some(v) = view {
                        v.find("", 0);
                    }
                }
            }
            Msg::FindTyped(t) => {
                if let Some(v) = view {
                    v.find(&t, 0);
                    p.found_on = v.url();
                }
                p.find = Some(t);
            }
            Msg::FindNext(forward) => {
                if let (Some(v), Some(q)) = (view, p.find.as_ref().filter(|q| !q.is_empty())) {
                    v.find(q, if forward { 1 } else { -1 });
                }
            }
            Msg::Zoom(dir) => {
                if let Some(v) = view {
                    let url = v.url();
                    let now = v.zoom().1;
                    let z = dir.map_or(100, |up| browser::zoom_step(now, up));
                    v.set_zoom(&browser::host_of(&url), z);
                    browser::set_zoom(&mut self.settings.web_zoom, &url, z);
                    save = true;
                    if p.more.is_none() {
                        say = Some(trf("Zoom {} %", &[&z]));
                    }
                }
            }
            Msg::Desktop => {
                if let Some(v) = view {
                    v.set_desktop(!v.desktop());
                }
            }
            // pkg2 K: the site's blocker on or off, the page loaded again with it.
            Msg::BlockHere(on) => {
                if let Some(v) = view {
                    n0te_core::blocker::set_off(&mut self.settings.web_block_off, &v.url(), !on);
                    save = true;
                    block = true;
                    v.reload();
                    say = Some(if on { tr("Blocker auf dieser Seite an") } else { tr("Blocker auf dieser Seite aus") }.into());
                }
            }
            _ => {}
        }
        if block {
            self.web_block_sync();
        }
        if save {
            self.save_settings();
        }
        if let Some(t) = say {
            self.say(t);
        }
        task
    }

    /// `note` as a text box on the page in the middle of the view; false if there is none.
    pub(crate) fn put_text(&mut self, note: &str) -> bool {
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
fn picture(f: &Frame, part: Option<Rectangle>, source: Option<n0te_core::websource::Source>) -> Result<crate::images::Prepared, String> {
    let s = if f.info.scale > 0.0 { f.info.scale } else { 1.0 };
    let (rgba, w, h) = match part {
        Some(r) => f.crop((r.x * s).max(0.0) as u32, (r.y * s).max(0.0) as u32, (r.width * s) as u32, (r.height * s) as u32).ok_or_else(|| tr("Kein Bild von der Seite möglich").to_string())?,
        None => (f.rgba.to_vec(), f.info.width, f.info.height),
    };
    let max = crate::images::MAX_SIDE;
    let jpeg = super::encode_jpeg(&rgba, w, h, max, 92).ok_or_else(|| tr("Kein Bild von der Seite möglich").to_string())?;
    let (w, h) = if w > max { (max, ((h as u64 * max as u64) / w as u64).max(1) as u32) } else { (w, h) };
    Ok(crate::images::Prepared { jpeg, w, h, source })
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

    // pkg2 K
    #[test]
    fn where_the_pen_comes_as_a_finger_a_touch_marks() {
        // Linux in n0te Tablet: no pen backend, the pen is a touch: it marks.
        assert!(touch_marks(false, true, false));
        // Windows / the iPad: the pen backend hands the pen over itself; a finger scrolls.
        assert!(!touch_marks(true, true, false));
        // n0te Laptop: the mouse marks, a finger scrolls; "Mit dem Finger schreiben": it marks.
        assert!(!touch_marks(false, false, false));
        assert!(touch_marks(true, true, true) && touch_marks(false, false, true));
    }

    #[test]
    fn one_touch_draws_a_second_gives_it_up_and_two_scroll() {
        use iced::touch::{Event as T, Finger};
        let p = |x: f32, y: f32| Point::new(x, y);
        let mut t = TouchMarking::default();
        assert_eq!(t.event(T::FingerPressed { id: Finger(1), position: p(5.0, 5.0) }, false), TouchIs::Nothing, "beside the page");
        assert_eq!(t.event(T::FingerLifted { id: Finger(1), position: p(5.0, 5.0) }, false), TouchIs::Nothing);
        // A stroke: down, moves, up.
        assert_eq!(t.event(T::FingerPressed { id: Finger(2), position: p(10.0, 10.0) }, true), TouchIs::Draw(Phase::Down, p(10.0, 10.0)));
        assert_eq!(t.event(T::FingerMoved { id: Finger(2), position: p(20.0, 10.0) }, true), TouchIs::Draw(Phase::Move, p(20.0, 10.0)));
        assert_eq!(t.event(T::FingerLifted { id: Finger(2), position: p(30.0, 10.0) }, true), TouchIs::Draw(Phase::Up, p(30.0, 10.0)));
        // A second finger: the stroke goes, the two scroll by their middle.
        t.event(T::FingerPressed { id: Finger(3), position: p(100.0, 100.0) }, true);
        assert_eq!(t.event(T::FingerPressed { id: Finger(4), position: p(200.0, 100.0) }, true), TouchIs::Cancel);
        assert_eq!(t.event(T::FingerMoved { id: Finger(3), position: p(100.0, 60.0) }, true), TouchIs::Scroll(p(150.0, 80.0), 0.0, 20.0));
        assert_eq!(t.event(T::FingerMoved { id: Finger(4), position: p(200.0, 60.0) }, true), TouchIs::Scroll(p(150.0, 60.0), 0.0, 20.0));
        // One lifts: the other doesn't start drawing; both up: the next touch draws again.
        assert_eq!(t.event(T::FingerLifted { id: Finger(3), position: p(100.0, 60.0) }, true), TouchIs::Nothing);
        assert_eq!(t.event(T::FingerMoved { id: Finger(4), position: p(210.0, 60.0) }, true), TouchIs::Nothing);
        assert_eq!(t.event(T::FingerLifted { id: Finger(4), position: p(210.0, 60.0) }, true), TouchIs::Nothing);
        assert_eq!(t.event(T::FingerPressed { id: Finger(5), position: p(1.0, 1.0) }, true), TouchIs::Draw(Phase::Down, p(1.0, 1.0)));
        // The system takes the touch: given up.
        assert_eq!(t.event(T::FingerLost { id: Finger(5), position: p(1.0, 1.0) }, true), TouchIs::Cancel);
        assert_eq!(t, TouchMarking::default());
    }
}
