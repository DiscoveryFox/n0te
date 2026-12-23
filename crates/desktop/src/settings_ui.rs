//! Einstellungen (1.0, r5/Einst5a–d, r6/Geraete6, r7/Stift7): one screen, three columns as on
//! the tablet (SettingsActivity.kt). Left "wohin": back, the search, the start page and the
//! eleven areas under their headings. Middle "was": the area's title in the design's heading
//! face, "Zurücksetzen", its cards and rows. Right "warum": the row picked says what it does and
//! offers its choices big; in Stift the pen display and a page to write on (n0te Tablet). A
//! narrow window shows one column at a time and opens the "warum" under the row.
//!
//! Every setting comes from core `settings_index` (names, cards, help, choices, search with
//! synonyms) and lives where settings_map.rs says. Every change is kept in core
//! `settings_log` ("Zuletzt geändert", each undone on its own; "Oft gebraucht"). The pieces of
//! their own (the design picker, the bar editor, the cloud, the browser's reading and video
//! cards …) keep their screens and sit in their area.
//!
//! [`view`] takes the screen instead of the library or the notebook while `App::show_settings`
//! is on; [`update`] runs [`Msg`], [`escape`] closes the topmost dialog, then a topic, then the
//! settings.

use iced::widget::text::{LineHeight, Wrapping};
use iced::widget::{Row, Space, Stack, button, column, container, opaque, row, scrollable, stack, text, text_input};
use iced::{Alignment, Border, Color, Element, Length, Padding, Rectangle, Task, Theme};
use n0te_core::format;
use n0te_core::notebook::Background;
use n0te_core::settings_index::{self as idx, Area, Entry, Kind};
use n0te_core::settings_log::{self as slog, Log};

use crate::app::{App, DesignRead, Message};
use crate::i18n::{tr, trf};
use crate::rows;
use crate::settings_map as map;
use crate::theme::{self, Fill, Heading, Label, Palette, alpha, p, s};
use crate::ui::{self, Glyph, Kind as BtnKind};

/// The areas (core `settings_index::Area`): "section" is their old name here.
pub use n0te_core::settings_index::Area as Section;

/// An area's name in the app's language.
pub fn label(a: Area) -> &'static str {
    a.name(map::en())
}

/// The start page and the areas this program has, in the order of the list on the left.
pub fn sections() -> Vec<Area> {
    let p = map::platform();
    Area::ALL.into_iter().filter(|a| *a == Area::Start || idx::ENTRIES.iter().any(|e| e.area == *a && e.exists_on(p))).collect()
}

/// What the settings screen keeps (the open area stays when the settings close and open again).
#[derive(Debug)]
pub struct Page {
    pub section: Area,
    /// A topic of its own open in the area (a Weiter row's key: "pencil", "news" …).
    pub topic: Option<&'static str>,
    /// The row picked: the right side says what it does.
    pub picked: Option<&'static str>,
    /// The search, as typed ("": the areas).
    pub query: String,
    /// A field's list open at the field (its key, its bounds in the window).
    pub list: Option<(&'static str, Rectangle)>,
    /// A text being typed on the right (a name, the start page).
    pub typed: Option<(&'static str, String)>,
    /// "Zurücksetzen?" asked.
    pub reset: bool,
    /// Geräte: "Gerät dazu" open, a device tapped (its id), "Entfernen?" asked.
    pub pairing: bool,
    pub device: Option<String>,
    pub removing: Option<String>,
    /// The pen pane shows all readings instead of the page.
    pub readings: bool,
    pub ai: bool,
    /// Browser: the start page being typed ("Eigene Adresse" chosen; None: the one kept shows).
    pub web_home: Option<String>,
    /// Browser: what is asked before it goes ("Verlauf löschen?", "Cookies … löschen?").
    pub web_clear: Option<WebClear>,
    /// 0.51.1's browser groups (kept for old links; the areas have cards now).
    pub browser_group: u8,
}

impl Default for Page {
    fn default() -> Self {
        Page { section: Area::Start, topic: None, picked: None, query: String::new(), list: None, typed: None, reset: false, pairing: false, device: None, removing: None, readings: false, ai: false, web_home: None, web_clear: None, browser_group: 0 }
    }
}

/// What Einstellungen › Browser clears (after asking).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WebClear {
    History,
    Cookies,
    // pkg2 K
    /// "Alle gemerkten Markierungen löschen".
    Marks,
}

/// The settings screen's own messages (many settings use the app's messages, see settings_map.rs).
#[derive(Debug, Clone)]
pub enum Msg {
    /// Open an area (the list scrolls back to the top, a topic and the search close).
    Section(Section),
    /// Open a topic of the area (a Weiter row), or go back from it.
    Topic(Option<&'static str>),
    /// Pick a row (again: put it back).
    Pick(Option<&'static str>),
    /// Go to a setting: its area, its topic, the row picked (a search hit, a question).
    Goto(&'static str),
    /// Set a setting to a value (as settings_map.rs keeps it); kept in "Zuletzt geändert".
    Set(&'static str, String),
    /// A field's list opens at the field / closes.
    List(Option<(&'static str, Rectangle)>),
    /// The search, typed.
    Query(String),
    /// A text typed on the right, kept with Enter or "Speichern".
    Type(String),
    TypeSave,
    /// "Zuletzt geändert": undo change `i`.
    Undo(usize),
    /// "Zurücksetzen": ask (true), leave it (false); then reset.
    Reset(bool),
    ResetNow,
    /// Geräte: "Gerät dazu", a device tapped, "Entfernen?" asked and confirmed.
    Pairing(bool),
    Device(Option<String>),
    Remove(Option<String>),
    Removed(String),
    RemoveDone(Result<String, String>),
    /// The pen pane: all readings / the page.
    Readings(bool),
    /// "Mit KI gestalten" open / closed.
    Ai(bool),
    /// "Antwort einfügen" in that dialog: it closes and the clipboard is read.
    AiPaste,
    /// Paper and spacing (pt) for new notebooks.
    Paper(Background),
    Spacing(f32),
    /// The fields for a format of its own (new notebooks) open / closed.
    Custom(bool),
    /// The back arrow.
    Close,
    /// Formulas: the installed TeX (`true`) or built in.
    FormulaTex(bool),
    /// How far a jump to a page zooms in (share of the width; 0: not at all).
    JumpZoom(f32),
    /// The zoom a notebook opens at ("width", "page" or a zoom in %).
    PageScale(&'static str),
    /// The page's paper under a cut-out / under "Als Bild".
    SnipPaper(bool),
    PicturePaper(bool),
    // pkg B: Einstellungen › Browser
    WebEngine(n0te_core::browser::Engine),
    /// The start page: the search's page (false) or one's own address (true).
    WebHomeOwn(bool),
    WebHomeTyped(String),
    /// Enter in the start page's field: kept when it is an address.
    WebHomeSave,
    WebDesktop(bool),
    WebDark(bool),
    WebRestore(bool),
    WebGuestsType(bool),
    /// Asks before clearing (None: the question closes), then clears.
    WebClear(Option<WebClear>),
    WebCleared(WebClear),
    // pkg2 T: the lists with the own devices, Schnellzugriff
    WebSyncMarks(bool),
    WebSyncHistory(bool),
    /// A Schnellzugriff tile out (its key).
    WebUnpin(String),
    // pkg2 Q
    WebSources(bool),
    /// 0.51.1's browser groups (kept: the Browser area opens).
    BrowserGroup(u8),
    WebCards(bool),
    // pkg2 K: the blocker, marking
    WebBlockAds(bool),
    WebBlockCookies(bool),
    /// "Alle wieder blockieren": no site keeps the blocker off.
    WebBlockEverywhere,
    WebMarkSnap(bool),
    WebMarkKeep(bool),
    // pkg2 V: videos
    VideoPauseWriting(bool),
    VideoBack(u8),
    VideoInkTime(bool),
}

/// The scrolling column of the open area.
pub fn content_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-settings")
}

/// The search field.
pub fn search_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-settings-search")
}

fn save(app: &App) {
    if app.persist_settings {
        app.settings.save();
    }
}

fn close(app: &mut App) {
    app.show_settings = false;
    let pg = &mut app.settings_page;
    pg.ai = false;
    pg.web_home = None;
    pg.web_clear = None;
    pg.list = None;
    pg.typed = None;
    pg.reset = false;
    pg.removing = None;
    pg.query.clear();
    app.size_text = None;
    app.tablet.pen_test = None;
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// The time zone (minutes east of UTC), from the local time the platform gives.
pub(crate) fn utc_offset_min() -> i32 {
    let now = now_ms() / 1000;
    let local = n0te_platform::local_time(now);
    // "YYYY-MM-DD HH:MM" (a fallback says " UTC").
    let parse = || -> Option<i64> {
        let (d, t) = local.split_once(' ')?;
        let mut dp = d.split('-').map(|x| x.parse::<i64>().ok());
        let (y, m, dd) = (dp.next()??, dp.next()??, dp.next()??);
        let (h, mi) = t.split_once(':')?;
        let (h, mi): (i64, i64) = (h.parse().ok()?, mi.get(..2)?.parse().ok()?);
        // Days from civil (H. Hinnant).
        let yy = if m <= 2 { y - 1 } else { y };
        let era = yy.div_euclid(400);
        let yoe = yy - era * 400;
        let mp = (m + 9) % 12;
        let doy = (153 * mp + 2) / 5 + dd - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        let days = era * 146_097 + doe - 719_468;
        Some(days * 1440 + h * 60 + mi)
    };
    if local.ends_with("UTC") {
        return 0;
    }
    parse().map_or(0, |l| (l - (now as i64) / 60) as i32)
}

/// The log of changes as kept.
fn log(app: &App) -> Log {
    Log::parse(&app.settings.settings_log)
}

fn keep_log(app: &mut App, l: &Log) {
    app.settings.settings_log = l.text();
    save(app);
}

/// Sets `key` and keeps the change in the log.
fn set(app: &mut App, key: &'static str, raw: &str, record: bool) -> Task<Message> {
    let old = map::get(app, key);
    let task = map::apply(app, key, raw);
    let new = map::get(app, key);
    if record
        && let (Some(e), Some(old), Some(new)) = (idx::entry(key), old, new)
        && old != new
    {
        let mut l = log(app);
        l.record(key, &old, &new, &map::shown(e, &old), &map::shown(e, &new), now_ms());
        keep_log(app, &l);
        // pkg G: "Gilt auf 4 Geräten · Rückgängig" when it is the same everywhere.
        crate::together::changed(app, key, &old);
    }
    task
}

/// Where the area's pen pane is (n0te Tablet's Stift; its pad takes the pen).
fn pen_pane_shows(app: &App) -> bool {
    app.settings_page.section == Area::Pen && app.settings_page.topic.is_none() && app.settings_page.query.is_empty() && crate::mode() == crate::Mode::Tablet
}

/// The settings were opened: the pen's pane takes the pen (in Stift), the start page and the
/// cloud ask the cloud how it is.
pub fn opened(app: &mut App) -> Task<Message> {
    app.tablet.pen_test = pen_pane_shows(app).then(crate::tablet::pentest::PenTest::default);
    if matches!(app.settings_page.section, Area::Start | Area::Cloud) { crate::cloud_ui::refresh() } else { Task::none() }
}

pub fn update(app: &mut App, m: Msg) -> Task<Message> {
    let top = || iced::widget::operation::snap_to(content_id(), iced::widget::operation::RelativeOffset::START);
    match m {
        Msg::Section(sec) => {
            let pg = &mut app.settings_page;
            pg.section = sec;
            pg.topic = None;
            pg.picked = None;
            pg.list = None;
            pg.typed = None;
            pg.query.clear();
            pg.pairing = false;
            pg.device = None;
            pg.readings = false;
            app.size_text = None;
            app.tablet.pen_test = pen_pane_shows(app).then(crate::tablet::pentest::PenTest::default);
            return match sec {
                Area::Cloud | Area::Start => Task::batch([top(), crate::cloud_ui::refresh()]),
                Area::About => Task::batch([top(), Task::done(Message::Cloud(crate::cloud_ui::Msg::DiagRefresh))]),
                _ => top(),
            };
        }
        Msg::Topic(t) => {
            let pg = &mut app.settings_page;
            pg.topic = t;
            pg.picked = None;
            pg.list = None;
            pg.typed = None;
            app.size_text = None;
            app.tablet.pen_test = pen_pane_shows(app).then(crate::tablet::pentest::PenTest::default);
            return top();
        }
        Msg::Pick(k) => {
            // A field pressed: its list just opened (and picked its row); the row's own press
            // comes after and changes nothing.
            if k.is_some() && app.settings_page.list.map(|l| l.0) == k {
                return Task::none();
            }
            let picked = if app.settings_page.picked == k { None } else { k };
            // A text row: its text to type on the right.
            let typed = picked.filter(|k| idx::entry(k).is_some_and(|e| e.kind == Kind::Text)).map(|k| (k, map::get(app, k).unwrap_or_default()));
            let pg = &mut app.settings_page;
            pg.picked = picked;
            pg.typed = typed;
            pg.list = None;
            pg.device = None;
            pg.pairing = false;
        }
        Msg::Goto(k) => return go_to(app, k),
        Msg::Set(key, raw) => {
            app.settings_page.list = None;
            return set(app, key, &raw, true);
        }
        Msg::List(l) => {
            if let Some((k, _)) = l {
                app.settings_page.picked = Some(k);
            }
            app.settings_page.list = l;
        }
        Msg::Query(q) => {
            let pg = &mut app.settings_page;
            pg.query = q;
            pg.picked = None;
            pg.list = None;
            app.tablet.pen_test = pen_pane_shows(app).then(crate::tablet::pentest::PenTest::default);
        }
        Msg::Type(t) => {
            if let Some((_, typed)) = &mut app.settings_page.typed {
                *typed = t;
            }
        }
        Msg::TypeSave => {
            if let Some((key, typed)) = app.settings_page.typed.clone() {
                return set(app, key, &typed, true);
            }
        }
        Msg::Undo(i) => {
            let mut l = log(app);
            if let Some(c) = l.undo(i) {
                keep_log(app, &l);
                if let Some(e) = idx::entry(&c.key) {
                    return set(app, e.key, &c.old, false);
                }
            }
        }
        Msg::Reset(ask) => app.settings_page.reset = ask,
        Msg::ResetNow => {
            app.settings_page.reset = false;
            let mut tasks = Vec::new();
            for e in map::resettable(app, app.settings_page.section) {
                if let Some(d) = map::default_of(e.key) {
                    tasks.push(set(app, e.key, &d, true));
                }
            }
            app.say(tr("Auf die Vorgaben zurückgesetzt. Jede Änderung lässt sich auf der Startseite einzeln rückgängig machen.").to_string());
            return Task::batch(tasks);
        }
        Msg::Pairing(on) => {
            let pg = &mut app.settings_page;
            pg.pairing = on;
            pg.picked = None;
            pg.device = None;
            if on && app.pair_code.is_none() && app.sync.is_some() {
                return Task::done(Message::PairStart);
            }
        }
        Msg::Device(d) => {
            let pg = &mut app.settings_page;
            pg.device = d;
            pg.picked = None;
            pg.pairing = false;
            pg.typed = if pg.device.as_deref() == Some("") { Some(("display_name", app.me.device_now.clone())) } else { None };
        }
        Msg::Remove(d) => {
            // One that put others on the friends' list: they would go with it, so the friends'
            // question asks which of them are still there (it unpairs too).
            if let Some(x) = d.as_ref().and_then(|d| crate::friends::brought_others(app, d)) {
                return app.handle(Message::Friends(crate::friends::Msg::Sure(Some(crate::friends::Sure::Device(x)))));
            }
            app.settings_page.removing = d;
        }
        Msg::Removed(id) => {
            app.settings_page.removing = None;
            app.settings_page.device = None;
            let name = app.devices.iter().find(|d| d.id == id).map(|d| d.name.clone()).unwrap_or_default();
            return Task::perform(crate::dialogs::off_thread(move || crate::live::request(&["remove-device", &id]).map(|_| name)), |r| msg(Msg::RemoveDone(r)));
        }
        Msg::RemoveDone(r) => {
            match r {
                Ok(name) => app.say(trf("{} entfernt", &[&name])),
                Err(e) => app.say(trf("Entfernen ging nicht: {}", &[&e])),
            }
            app.know_devices(crate::live::devices());
        }
        Msg::Readings(on) => app.settings_page.readings = on,
        Msg::Ai(on) => app.settings_page.ai = on,
        Msg::AiPaste => {
            app.settings_page.ai = false;
            return iced::clipboard::read().map(Message::DesignText);
        }
        // Each kind of paper keeps its own spacing (as on the tablet: grid_size, dot_spacing, line_spacing).
        Msg::Paper(b) => {
            let spacing = app.settings.spacing_for(b);
            app.settings.keep_paper(b, spacing);
            app.new_paper = b;
            app.new_spacing = spacing;
            save(app);
        }
        Msg::Spacing(v) => {
            let b = app.settings.paper;
            app.settings.keep_paper(b, v.clamp(8.0, 40.0));
            if app.new_paper == b {
                app.new_spacing = app.settings.spacing_for(b);
            }
            save(app);
        }
        Msg::Custom(open) => {
            app.size_text = open.then(|| (format!("{:.0}", format::pt_to_mm(app.settings.new_w)), format!("{:.0}", format::pt_to_mm(app.settings.new_h))));
        }
        Msg::Close => close(app),
        Msg::FormulaTex(on) => {
            app.settings.formula_tex = on;
            crate::latex::use_installed_tex(on);
            save(app);
        }
        Msg::JumpZoom(v) => {
            // The far left is "Aus".
            app.settings.jump_zoom = if v < 0.2 { 0.0 } else { v.clamp(0.0, 1.0) };
            save(app);
        }
        Msg::SnipPaper(on) => {
            app.settings.snip_paper = on;
            save(app);
        }
        Msg::PageScale(v) => {
            app.settings.page_scale = v.into();
            save(app);
        }
        Msg::PicturePaper(on) => {
            app.settings.picture_paper = on;
            save(app);
        }
        m => return web_update(app, m),
    }
    Task::none()
}

/// Einstellungen › Browser's messages (pkg B).
fn web_update(app: &mut App, m: Msg) -> Task<Message> {
    let mut apply = false;
    match m {
        Msg::WebEngine(e) => app.settings.web_engine = e,
        Msg::WebHomeOwn(own) => {
            app.settings_page.web_home = own.then(|| app.settings.web_home.clone());
            if !own {
                app.settings.web_home.clear();
            }
        }
        Msg::WebHomeTyped(t) => app.settings_page.web_home = Some(t),
        Msg::WebHomeSave => {
            let typed = app.settings_page.web_home.clone().unwrap_or_default();
            match n0te_core::browser::home_page(&typed) {
                Some(u) => {
                    app.settings_page.web_home = Some(u.clone());
                    app.settings.web_home = u;
                    app.say(tr("Startseite gespeichert").to_string());
                }
                None => app.say(tr("Keine Webadresse").to_string()),
            }
        }
        Msg::WebDesktop(on) => {
            app.settings.web_desktop = on;
            apply = true;
        }
        Msg::WebDark(on) => {
            app.settings.web_dark = on;
            apply = true;
        }
        Msg::WebRestore(on) => app.settings.web_restore = on,
        Msg::WebGuestsType(on) => app.settings.web_guests_type = on,
        // pkg2 T
        Msg::WebSyncMarks(on) => {
            app.settings.web_sync_marks = on;
            app.browse.dirty = true;
        }
        Msg::WebSyncHistory(on) => {
            app.settings.web_sync_history = on;
            app.browse.dirty = true;
        }
        Msg::WebUnpin(key) => {
            if n0te_core::quick::unpin(&mut app.settings.web_quick, &key) {
                app.settings.web_ledger.unpinned(&key, now_ms());
                app.browse.dirty = true;
            }
        }
        // pkg2 Q
        Msg::BrowserGroup(g) => {
            app.settings_page.browser_group = g.min(4);
            if app.settings_page.section != Area::Browser {
                return update(app, Msg::Section(Area::Browser));
            }
            return Task::none();
        }
        Msg::WebSources(on) => {
            app.settings.web_sources = on;
            crate::settings::WEB_SOURCES.store(on, std::sync::atomic::Ordering::Relaxed);
        }
        Msg::WebCards(on) => app.settings.web_cards = on,
        // pkg2 K
        Msg::WebBlockAds(on) => {
            app.settings.web_block_ads = on;
            app.web_block_sync();
        }
        Msg::WebBlockCookies(on) => {
            app.settings.web_block_cookies = on;
            app.web_block_sync();
        }
        Msg::WebBlockEverywhere => {
            app.settings.web_block_off.clear();
            app.web_block_sync();
        }
        Msg::WebMarkSnap(on) => app.settings.web_mark_snap = on,
        Msg::WebMarkKeep(on) => app.settings.web_mark_keep = on,
        // pkg2 V
        Msg::VideoPauseWriting(on) => app.settings.video_pause_writing = on,
        Msg::VideoBack(s) => app.settings.video_back = s.min(10),
        Msg::VideoInkTime(on) => app.settings.video_ink_time = on,
        Msg::WebClear(what) => {
            app.settings_page.web_clear = what;
            return Task::none();
        }
        Msg::WebCleared(what) => {
            app.settings_page.web_clear = None;
            match what {
                WebClear::History => {
                    app.settings.web_history.clear();
                    // On the own devices too (pkg2 T).
                    app.settings.web_ledger.cleared_history(now_ms());
                    app.browse.dirty = true;
                    app.say(tr("Verlauf gelöscht").to_string());
                }
                WebClear::Cookies => {
                    crate::web::clear_data(app.persist_settings.then(crate::web::data_dir));
                    app.say(tr("Cookies und Anmeldungen gelöscht").to_string());
                }
                WebClear::Marks => {
                    crate::web::forget_marks(None);
                    app.say(tr("Gemerkte Markierungen gelöscht").to_string());
                }
            }
        }
        _ => return Task::none(),
    }
    save(app);
    if apply {
        app.web_apply_prefs();
    }
    // The lists changed: to the own devices (pkg2 T).
    if app.browse.dirty { app.browser_push() } else { Task::none() }
}

/// Esc: the design read for import goes, else a question, else a dialog, else a list, else the
/// search, else a topic, else the settings close.
pub fn escape(app: &mut App) -> Task<Message> {
    let pg = &mut app.settings_page;
    if app.design_read.is_some() {
        app.design_read = None;
    } else if app.design_deleting.is_some() {
        app.design_deleting = None;
    } else if pg.ai {
        pg.ai = false;
    } else if pg.web_clear.is_some() {
        pg.web_clear = None;
    } else if pg.reset {
        pg.reset = false;
    } else if pg.removing.is_some() {
        pg.removing = None;
    } else if pg.list.is_some() {
        pg.list = None;
    } else if !pg.query.is_empty() {
        pg.query.clear();
    } else if pg.topic.is_some() {
        return update(app, Msg::Topic(None));
    } else {
        close(app);
    }
    Task::none()
}

fn msg(m: Msg) -> Message {
    Message::SettingsUi(m)
}

// --- the screen ----------------------------------------------------------------------------------

/// Narrower than this one column shows at a time (a window snapped to half the screen).
pub const NARROW_SETTINGS: f32 = 720.0;
/// Narrower than this the "warum" opens under its row (no third column).
pub const WIDE_SETTINGS: f32 = 1060.0;
/// The columns (r5/Einst5a).
const NAV_W: f32 = 256.0;
const WHY_W: f32 = 376.0;

fn narrow(app: &App) -> bool {
    app.window.width < NARROW_SETTINGS
}

/// Whether the right column shows (a wide window, an area that has one).
pub(crate) fn three_columns(app: &App) -> bool {
    let pg = &app.settings_page;
    app.window.width >= WIDE_SETTINGS && pg.query.is_empty() && pg.section != Area::Start
}

/// Where the "warum" of a picked row goes: under the row (narrow windows, and in Stift where
/// the right column is the pen's).
fn why_inline(app: &App) -> bool {
    !three_columns(app) || pen_pane_shows(app)
}

/// The settings screen, with its dialogs and what the app last said.
pub fn view(app: &App) -> Element<'_, Message> {
    let pg = &app.settings_page;
    let mut middle = scrollable(container(middle(app)).padding(Padding { top: 20.0, right: 22.0, bottom: 32.0, left: if narrow(app) { 18.0 } else { 8.0 } }).width(Length::Fill))
        .id(content_id())
        .direction(theme::thin())
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::scroll_thin);
    // The pen's page scrolls with the column when it is in it (narrow windows).
    if pen_pane_shows(app) && why_inline(app) {
        middle = middle.on_scroll(|v| Message::Tablet(crate::tablet::Msg::PenTestScroll(v.absolute_offset().y, v.bounds())));
    }
    let main: Element<'_, Message> = if narrow(app) {
        middle.into()
    } else {
        let mut r = row![container(nav(app)).width(NAV_W).height(Length::Fill), middle].height(Length::Fill);
        if three_columns(app) {
            r = r.push(container(why_column(app)).width(WHY_W).height(Length::Fill).padding(Padding { top: 20.0, right: 20.0, bottom: 20.0, left: 0.0 }));
        }
        r.into()
    };
    let mut screen: Element<'_, Message> = crate::looks::grounded(container(main).width(Length::Fill).height(Length::Fill).style(theme::ground));
    if let Some(said) = &app.status {
        screen = stack![screen, container(toast(said)).width(Length::Fill).height(Length::Fill).align_x(Alignment::Center).align_y(Alignment::End).padding(24)].into();
    }
    // 1.0 (pkg M): the hold menu tried on the settings' paper (Finger & Gesten › Kacheln und Vorschau).
    if let Some(layer) = crate::hold::try_layer(app) {
        screen = stack![screen, layer].into();
    }
    // A field's list, at the field.
    if let Some((key, at)) = pg.list
        && let Some(e) = idx::entry(key)
    {
        screen = stack![screen, crate::widgets::dismiss(msg(Msg::List(None))), crate::widgets::popup(at, opaque(choice_list(app, e)))].into();
    }
    match (&app.design_read, &app.design_deleting) {
        (Some(read), _) => ui::modal(screen, read_dialog(read), Message::DesignDiscard),
        (None, Some(id)) => match theme::imported().into_iter().find(|t| &t.id == id) {
            Some(t) => ui::modal(screen, confirm_delete(t), Message::DesignDelete(None)),
            None => screen,
        },
        (None, None) if pg.ai => ui::modal(screen, ai_dialog(), msg(Msg::Ai(false))),
        (None, None) if pg.web_clear.is_some() => ui::modal(screen, web_clear_dialog(pg.web_clear.unwrap_or(WebClear::History)), msg(Msg::WebClear(None))),
        (None, None) if pg.reset => ui::modal(screen, reset_dialog(pg.section), msg(Msg::Reset(false))),
        (None, None) if pg.removing.is_some() => {
            let id = pg.removing.clone().unwrap_or_default();
            let name = app.devices.iter().find(|d| d.id == id).map(|d| d.name.clone()).unwrap_or_default();
            ui::modal(screen, remove_dialog(id, name), msg(Msg::Remove(None)))
        }
        _ => screen,
    }
}

/// The line height of labels as Android sets them.
fn label_lh() -> LineHeight {
    LineHeight::Relative(match s().label {
        Label::MonoCaps => 1.48,
        Label::Serif => 1.36,
        Label::Sans => 1.28,
    })
}

/// A caption in the design's voice with Android's line height.
pub(crate) fn caption<'a>(t: &str) -> text::Text<'a> {
    theme::caption(t).line_height(label_lh())
}

/// A heading in the design's display face with the face's own line height.
fn heading<'a>(t: &str, size: f32) -> text::Text<'a> {
    theme::heading(t, size).line_height(LineHeight::Relative(match s().heading {
        Heading::Dot => 1.17,
        Heading::Mono => 1.48,
        Heading::Sans => 1.28,
        Heading::Serif => 1.36,
    }))
}

/// What the app said last (Android's toast): a small card at the bottom, × puts it away.
fn toast(said: &str) -> Element<'_, Message> {
    let close = button(text("×").size(14).color(p().muted)).padding([0, 6]).on_press(Message::DismissStatus).style(ui::item_style(false));
    container(row![text(said).size(13).color(p().text), close].spacing(10).align_y(Alignment::Center)).padding([10, 16]).max_width(640).style(ui::menu_style).into()
}

fn dot<'a>(d: f32, c: Color) -> Element<'a, Message> {
    container(Space::new()).width(d).height(d).style(move |_| container::Style { background: Some(c.into()), border: Border { radius: (d / 2.0).into(), ..Border::default() }, ..Default::default() }).into()
}

fn mix(base: Color, top: Color) -> Color {
    let a = top.a;
    Color { r: base.r * (1.0 - a) + top.r * a, g: base.g * (1.0 - a) + top.g * a, b: base.b * (1.0 - a) + top.b * a, a: base.a.max(a) }
}

/// An area's icon (core `Area::icon`).
pub fn area_glyph(a: Area) -> Glyph {
    match a {
        Area::Start => Glyph::Home,
        Area::Devices => Glyph::Laptop,
        Area::Cloud => Glyph::Cloud,
        Area::Design => Glyph::Palette,
        Area::Bar => Glyph::Toolbar,
        Area::Pen => Glyph::Pen,
        Area::Finger => Glyph::Hand,
        Area::Recognize => Glyph::Wand,
        Area::Pages => Glyph::Page,
        Area::View => Glyph::Eye,
        Area::Browser => Glyph::Globe,
        Area::About => Glyph::Info,
    }
}

// --- left: where -------------------------------------------------------------------------------

/// The search field (42 high, round, a magnifier at its start).
fn search_field(app: &App) -> Element<'_, Message> {
    let field = text_input(tr("Suchen"), &app.settings_page.query)
        .id(search_id())
        .on_input(|q| msg(Msg::Query(q)))
        .size(14.5)
        .padding([0, 0])
        .font(rows::body_font())
        .style(|_, _| text_input::Style { background: Color::TRANSPARENT.into(), border: Border::default(), icon: p().muted, placeholder: p().muted, value: p().text, selection: alpha(p().accent, 0.3) });
    let mut inside = row![ui::glyph(Glyph::Search, p().muted, 17.0), field].spacing(10).align_y(Alignment::Center);
    if !app.settings_page.query.is_empty() {
        inside = inside.push(button(ui::glyph(Glyph::Close, p().muted, 14.0)).padding(4).on_press(msg(Msg::Query(String::new()))).style(ui::item_style(false)));
    }
    container(inside)
        .padding([0, 15])
        .height(42)
        .center_y(42)
        .width(Length::Fill)
        .style(|_| container::Style { background: Some((if s().fill == Fill::Rule { p().chrome } else { p().surface }).into()), border: Border { color: rows::line(), width: 1.0, radius: (21.0_f32).min(s().button.max(4.0)).into() }, ..Default::default() })
        .into()
}

/// The list on the left: back, "Einstellungen", the search, the start page, the areas under
/// their headings.
fn nav(app: &App) -> Element<'_, Message> {
    let pg = &app.settings_page;
    let en = map::en();
    let back = button(row![ui::glyph(Glyph::Back, p().text, 21.0), rows::strong(&theme::word("settings"), 17.0).color(p().text)].spacing(12).align_y(Alignment::Center))
        .padding([6, 4])
        .on_press(msg(Msg::Close))
        .style(ui::item_style(false));
    let mut col = column![back, container(search_field(app)).padding(Padding { top: 18.0, bottom: 10.0, ..Padding::ZERO })];
    let mut group = None;
    for a in sections() {
        if a.group() != group {
            group = a.group();
            let name = group.map(|g| g.name(en)).unwrap_or("");
            col = col.push(container(rows::words(name, 12.5).color(p().muted)).padding(Padding { top: 13.0, right: 14.0, bottom: 5.0, left: 14.0 }));
        } else if a == Area::About {
            col = col.push(Space::new().height(12));
        }
        let on = a == pg.section && pg.query.is_empty();
        col = col.push(nav_item(a, on));
    }
    scrollable(container(col).padding(Padding { top: 24.0, right: 14.0, bottom: 20.0, left: 20.0 })).direction(theme::thin()).height(Length::Fill).style(theme::scroll_thin).into()
}

/// An area in the list: its icon (the accent when open) and name, the open one on a surface.
fn nav_item<'a>(a: Area, on: bool) -> Element<'a, Message> {
    let size = theme::sized(theme::look().fonts.body, 15.0);
    let name = text(label(a)).size(size).font(if on { theme::title_font() } else { rows::body_font() }).color(if on { p().text } else { alpha(p().text, 0.8) }).wrapping(Wrapping::None);
    let inside = row![ui::glyph(area_glyph(a), if on { p().accent } else { alpha(p().text, 0.8) }, 20.0), name].spacing(13).align_y(Alignment::Center);
    button(container(inside).height(Length::Fill).center_y(Length::Fill))
        .padding([0, 14])
        .height(45)
        .width(Length::Fill)
        .on_press(msg(Msg::Section(a)))
        .style(move |t, st| {
            let mut b = ui::item_style(false)(t, st);
            b.border = Border { radius: s().card.min(15.0).into(), ..Border::default() };
            if on {
                b.background = Some((if s().fill == Fill::Tonal { ui::tonal() } else { p().surface_2 }).into());
            }
            b
        })
        .into()
}

// --- middle: what ------------------------------------------------------------------------------

/// The open area's title row: its name in the heading face, "Zurücksetzen" or another action.
fn title_row<'a>(title: &str, back: Option<Message>, right: Option<Element<'a, Message>>) -> Element<'a, Message> {
    let mut r = row![].spacing(10).align_y(Alignment::Center);
    if let Some(b) = back {
        r = r.push(button(ui::glyph(Glyph::Back, p().text, 22.0)).padding(4).on_press(b).style(ui::item_style(false)));
    }
    r = r.push(container(heading(title, 36.0)).width(Length::Fill));
    if let Some(x) = right {
        r = r.push(x);
    }
    container(r).height(52).center_y(52).into()
}

/// "Zurücksetzen": quiet, with its arrow.
fn reset_button<'a>() -> Element<'a, Message> {
    button(row![ui::glyph(Glyph::Reload, p().muted, 17.0), text(tr("Zurücksetzen")).size(14).font(rows::body_font()).color(p().muted)].spacing(8).align_y(Alignment::Center))
        .padding([6, 4])
        .on_press(msg(Msg::Reset(true)))
        .style(ui::item_style(false))
        .into()
}

/// The middle column: the start page, the search's hits, an area or a topic of it.
fn middle(app: &App) -> Element<'_, Message> {
    let pg = &app.settings_page;
    let mut col = column![].spacing(18).width(Length::Fill);
    if narrow(app) {
        // One column: back to the start (the areas' list) from an area.
        if pg.section == Area::Start && pg.query.is_empty() {
            col = col.push(row![button(ui::glyph(Glyph::Back, p().text, 21.0)).padding(4).on_press(msg(Msg::Close)).style(ui::item_style(false)), rows::strong(&theme::word("settings"), 17.0)].spacing(10).align_y(Alignment::Center));
        }
        col = col.push(search_field(app));
    }
    if !pg.query.is_empty() {
        return col.extend(search_page(app)).into();
    }
    if pg.section == Area::Start {
        // One column: the areas first (where to go), then how things are.
        if narrow(app) {
            let rows: Vec<Element<'_, Message>> = sections().into_iter().filter(|a| *a != Area::Start).map(|a| rows::item(Some(ui::glyph(area_glyph(a), p().muted, 20.0)), label(a), None, None, rows::next("", Some(msg(Msg::Section(a)))), false, Some(msg(Msg::Section(a))))).collect();
            col = col.push(rows::card(tr("Bereiche"), rows));
        }
        col = col.extend(start_page(app));
        return col.into();
    }
    let area = pg.section;
    let en = map::en();
    let back = match (pg.topic, narrow(app)) {
        (Some(_), _) => Some(msg(Msg::Topic(None))),
        (None, true) => Some(msg(Msg::Section(Area::Start))),
        (None, false) => None,
    };
    let title = pg.topic.and_then(idx::entry).map_or(label(area), |e| e.name(en));
    let right: Option<Element<'_, Message>> = if area == Area::Devices && pg.topic.is_none() {
        Some(button(row![ui::glyph(Glyph::Plus, p().on_accent, 16.0), theme::btn(tr("Gerät dazu")).wrapping(Wrapping::None)].spacing(8).align_y(Alignment::Center)).padding(theme::pad()).on_press(msg(Msg::Pairing(true))).style(ui::btn_style(BtnKind::Primary)).into())
    } else if pg.topic.is_none() && !map::resettable(app, area).is_empty() {
        Some(reset_button())
    } else {
        None
    };
    col = col.push(title_row(title, back, right));
    if area == Area::About && pg.topic.is_none() {
        col = col.push(about_head(app));
    }
    for (card, entries) in idx::cards(area, pg.topic.unwrap_or(""), map::platform(), |e| map::has(app, e)) {
        col = col.extend(card_of(app, if en { card.1 } else { card.0 }, &entries));
    }
    col.into()
}

/// A card of the area: its rows (and pieces of their own, which may be cards themselves).
fn card_of<'a>(app: &'a App, title: &str, entries: &[&'static Entry]) -> Vec<Element<'a, Message>> {
    let mut out: Vec<Element<'a, Message>> = Vec::new();
    let mut rows_now: Vec<Element<'a, Message>> = Vec::new();
    let mut title = title.to_string();
    let flush = |rows_now: &mut Vec<Element<'a, Message>>, title: &mut String, out: &mut Vec<Element<'a, Message>>| {
        if !rows_now.is_empty() {
            out.push(rows::card(title, std::mem::take(rows_now)));
            title.clear();
        }
    };
    for e in entries {
        match block(app, e) {
            Some(Piece::Cards(cards)) => {
                flush(&mut rows_now, &mut title, &mut out);
                let mut cards = cards.into_iter();
                // (Its name as close to it as over a card of rows.)
                if !title.is_empty()
                    && let Some(first) = cards.next()
                {
                    out.push(column![rows::card_title(&title), first].spacing(9).into());
                    title.clear();
                }
                out.extend(cards);
            }
            Some(Piece::Row(r)) => rows_now.push(r),
            Some(Piece::Nothing) => {}
            None => {
                let r = row_of(app, e, None, None);
                // The jump's sample under its slider.
                rows_now.push(if e.key == "jump_zoom" { rows::with_preview(r, jump_sample(app.settings.jump_zoom)) } else { r });
                if app.settings_page.picked == Some(e.key) && why_inline(app) {
                    rows_now.push(container(why_of(app, e, true)).padding(Padding { top: 4.0, right: rows::PAD, bottom: 18.0, left: rows::PAD }).width(Length::Fill).into());
                }
            }
        }
    }
    flush(&mut rows_now, &mut title, &mut out);
    out
}

/// What a piece of its own is: cards of its own, a row-like piece in the card, nothing here.
enum Piece<'a> {
    Cards(Vec<Element<'a, Message>>),
    Row(Element<'a, Message>),
    Nothing,
}

/// The value of a setting here ("" when it has none).
fn value(app: &App, key: &str) -> String {
    map::get(app, key).unwrap_or_default()
}

/// Which input of the pen is held right now (the row lights up with it): "pen_button",
/// "pen_button2", "pen_eraser_end".
fn live_input(app: &App) -> Option<&'static str> {
    use crate::tablet::pen::Phase;
    let t = app.tablet.pen_test.as_ref()?;
    let e = t.last.as_ref()?;
    if matches!(e.phase, Phase::Up | Phase::Leave | Phase::Cancel) || !e.real {
        return None;
    }
    match crate::tablet::pentest::input(e) {
        crate::tablet::pentest::Input::Button1 => Some("pen_button"),
        crate::tablet::pentest::Input::Button2 => Some("pen_button2"),
        crate::tablet::pentest::Input::EraserEnd => Some("pen_eraser_end"),
        crate::tablet::pentest::Input::Tip => None,
    }
}

/// A setting's row: its name (a second line: `sub`, the search's path), its control on the line.
fn row_of<'a>(app: &'a App, e: &'static Entry, sub: Option<String>, mark: Option<(usize, usize)>) -> Element<'a, Message> {
    row_lead(app, e, sub, mark, None)
}

/// [`row_of`] with an icon before the name ("Oft gebraucht": the area's).
fn row_lead<'a>(app: &'a App, e: &'static Entry, sub: Option<String>, mark: Option<(usize, usize)>, icon: Option<Glyph>) -> Element<'a, Message> {
    let en = map::en();
    let key = e.key;
    let raw = value(app, key);
    let live = live_input(app) == Some(key);
    let picked = app.settings_page.picked == Some(key) || live;
    let pick = Some(msg(Msg::Pick(Some(key))));
    let lead: Option<Element<'a, Message>> = match key {
        "pen_button" => Some(rows::badge("1", picked)),
        "pen_button2" => Some(rows::badge("2", picked)),
        "pen_eraser_end" => Some(rows::badge("3", picked)),
        "pen_id" => Some(rows::lead_icon(Glyph::Pen)),
        _ => icon.map(rows::lead_icon),
    };
    let (control, select): (Element<'a, Message>, Option<Message>) = match e.kind {
        Kind::Switch => {
            let on = raw == "1";
            (rows::switch(on, Some(msg(Msg::Set(key, if on { "0" } else { "1" }.into())))), pick)
        }
        Kind::Segments => (rows::segments(e.choices.iter().map(|c| ((if en { c.2 } else { c.1 }).to_string(), raw == c.0, Some(msg(Msg::Set(key, c.0.to_string()))))).collect()), pick),
        Kind::Select => {
            let shown = map::shown(e, &raw);
            // Only the anchor reacts (it opens the list and picks the row).
            let field = rows::field(&shown, None);
            (crate::widgets::anchored(field, move |r| msg(Msg::List(Some((key, r))))).into(), pick)
        }
        Kind::Counter => {
            let v: f32 = raw.parse().unwrap_or(e.range.0);
            let (lo, hi, st) = e.range;
            let down = (v > lo + 1e-3).then(|| msg(Msg::Set(key, format!("{}", (v - st).max(lo)))));
            let up = (v < hi - 1e-3).then(|| msg(Msg::Set(key, format!("{}", (v + st).min(hi)))));
            (rows::counter(&map::shown(e, &raw), down, up), pick)
        }
        Kind::Slider => {
            let (lo, hi, st) = map::slider_range(e);
            let v = map::slider_value(e, &raw).clamp(lo, hi);
            (rows::slider_control(v, lo..=hi, st, move |x| msg(Msg::Set(key, format!("{x}")))), pick)
        }
        Kind::Next => {
            let open = Some(msg(Msg::Topic(Some(key))));
            let c = if key == "laser" { rows::next_dot(theme_rgb(app.settings.laser.colour & 0xFF_FFFF), &map::next_value(app, key), open.clone()) } else { rows::next(&map::next_value(app, key), open.clone()) };
            (c, open)
        }
        Kind::Button => match map::action(app, key) {
            Some((label, m, danger)) => (if danger { rows::action_danger(&label, m) } else { rows::action(&label, m) }, pick),
            None => (Space::new().into(), pick),
        },
        Kind::Text => (rows::next(&map::shown(e, &raw), pick.clone()), pick),
        Kind::Block => (Space::new().into(), None),
    };
    // The night's design: any design, the person's own too.
    let control = if key == "night_design" { design_list(&app.settings.night_design, all_designs(), None, |d| msg(Msg::Set("night_design", d))) } else { control };
    // A Knopf may say something about itself under its name, a Regler its value.
    let sub = sub.or_else(|| match e.kind {
        Kind::Button => map::action_note(app, key),
        Kind::Switch if key == "web_block_ads" => Some(blocker_lists_line(app)),
        Kind::Slider => Some(if key == "jump_zoom" && raw.parse::<f32>().unwrap_or(0.0) <= 0.0 { tr("Aus: Zoom bleibt").to_string() } else { map::shown(e, &raw) }),
        _ => None,
    });
    let name = if key == "spacing" { spacing_name(app.settings.paper).to_string() } else { e.name(en).to_string() };
    rows::item(lead, &name, sub.as_deref(), mark, control, picked, select)
}

/// The state of the blocker's lists: "Geladen: EasyList, …", or that none is there yet.
fn blocker_lists_line(app: &App) -> String {
    // (Those in use; before a web page was opened, those kept from last time.)
    let mut lists = crate::web::block::active().map(|a| a.blocker.lists.clone()).unwrap_or_default();
    if lists.is_empty() && app.persist_settings {
        lists = n0te_core::blocker::cache_in(&n0te_platform::paths::cache_dir()).names();
    }
    if lists.is_empty() { tr("Noch keine Liste geladen: bis dahin eine kleine eigene. Geladen wird, sobald eine Webseite offen ist.").into() } else { trf("Geladen: {}", &[&lists.join(", ")]) }
}

/// "Kästchengröße", "Linienabstand" or "Punktabstand", as the paper is.
fn spacing_name(b: Background) -> &'static str {
    match b {
        Background::Grid => tr("Kästchengröße"),
        Background::Dots => tr("Punktabstand"),
        _ => tr("Linienabstand"),
    }
}

/// A field's list: its choices, the one set ticked (264 wide, 40 high rows, as the menus).
fn choice_list<'a>(app: &'a App, e: &'static Entry) -> Element<'a, Message> {
    let raw = value(app, e.key);
    let en = map::en();
    let items: Vec<Element<'a, Message>> = e.choices.iter().map(|c| rows::menu_item(if en { c.2 } else { c.1 }, raw == c.0, msg(Msg::Set(e.key, c.0.to_string())))).collect();
    ui::menu(264.0, items)
}

/// The pieces of their own (core Kind::Block), as they show here; None: not a piece.
fn block<'a>(app: &'a App, e: &'static Entry) -> Option<Piece<'a>> {
    if e.kind != Kind::Block {
        return None;
    }
    Some(match e.key {
        "devices" => {
            // First what is asked about the own devices: until it is answered, sync may rest.
            let mut v = crate::friends::settings::own(app);
            v.push(devices_grid(app));
            // No right side (a narrow window): the pairing and a device tapped open here.
            if !three_columns(app) {
                let pg = &app.settings_page;
                if pg.pairing {
                    v.push(container(pairing(app)).padding([16, 18]).width(Length::Fill).style(rows::card_style).into());
                } else if pg.device.is_some() {
                    v.push(container(device_panel(app)).padding([16, 18]).width(Length::Fill).style(rows::card_style).into());
                }
            }
            Piece::Cards(v)
        }
        "together" => Piece::Cards(together_card(app)),
        "friends" => Piece::Cards(crate::friends::settings::cards(app)),
        "cloud" => Piece::Cards(crate::cloud_ui::view(app)),
        "theme" => Piece::Cards(vec![designs(app)]),
        "design_own" => Piece::Cards(vec![own_design()]),
        "folder_design_block" => Piece::Row(folder_designs(app)),
        "toolbar" => Piece::Cards(crate::bar_editor::settings_cards(app)),
        "bar_rules" => Piece::Cards(crate::bar_editor::rules_cards(app, false)),
        "laser_look" => Piece::Row(rows::boxed(crate::laser_ui::picker(app.settings.laser))),
        // The pen's pane in the column when there is no right side for it.
        "pen_test" if !three_columns(app) && crate::mode() == crate::Mode::Tablet => Piece::Cards(vec![crate::tablet::pentest::pane(app, (app.window.width - 60.0).clamp(300.0, 520.0), 760.0, app.settings_page.readings)]),
        // Package M's piece: Karte, Leiste oder Ring, the tiles, the pen, tried on the preview.
        "hold_settings" => Piece::Row(rows::boxed(crate::hold::hold_settings(app))),
        "formula_ui" => Piece::Cards(vec![crate::formula_ui::card(app)]),
        "format_picker" => Piece::Row(rows::boxed(format_picker(app))),
        "web_reading_block" => Piece::Cards(crate::web::reading::settings_cards(app)),
        "video_downloads" => Piece::Cards(crate::ytdlp::settings_cards(app)),
        "web_quick_list" => Piece::Row(rows::boxed(quick_list(app))),
        "web_downloads" => Piece::Row(rows::boxed(downloads_note())),
        "news_list" => Piece::Cards(news()),
        "licenses_list" => Piece::Row(rows::boxed(licenses())),
        "test_mode_block" => Piece::Cards(vec![crate::cloud_ui::diag_view(app)]),
        "crashes_block" => Piece::Row(rows::boxed(crashes(app))),
        "files_block" => Piece::Row(rows::boxed(files(app))),
        // The pieces the search finds in the cloud's screen, the pair button in the title row.
        _ => Piece::Nothing,
    })
}

// --- right: why ----------------------------------------------------------------------------------

/// The right column: the pen's pane in Stift (n0te Tablet), the pairing or a device in Geräte,
/// the row picked, else what the area is about.
fn why_column(app: &App) -> Element<'_, Message> {
    let pg = &app.settings_page;
    if pen_pane_shows(app) {
        let h = (app.window.height - 40.0).max(420.0);
        return crate::tablet::pentest::pane(app, WHY_W, h, pg.readings);
    }
    let body: Element<'_, Message> = if pg.section == Area::Devices && pg.pairing {
        pairing(app)
    } else if pg.section == Area::Devices && pg.device.is_some() {
        device_panel(app)
    } else if let Some(e) = pg.picked.and_then(idx::entry) {
        why_of(app, e, false)
    } else if let Some(w) = (pg.section == Area::Devices).then(|| crate::friends::settings::why(app)).flatten() {
        w
    } else {
        area_about(pg.section)
    };
    container(scrollable(container(body).padding(Padding { top: 18.0, right: 24.0, bottom: 22.0, left: 24.0 })).direction(theme::thin()).style(theme::scroll_thin).height(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(why_style)
        .into()
}

fn why_style(t: &Theme) -> container::Style {
    let mut st = rows::card_style(t);
    st.border.radius = s().card.min(24.0).into();
    st
}

/// What an area is about, while no row is picked.
fn area_about<'a>(a: Area) -> Element<'a, Message> {
    column![
        ui::glyph(area_glyph(a), p().accent, 34.0),
        rows::strong(label(a), 19.0).color(p().text),
        rows::words(a.about(map::en()), 14.5).line_height(LineHeight::Absolute(21.0.into())).color(alpha(p().text, 0.8)),
        rows::words(tr("Tippe auf eine Zeile: hier steht, was sie tut, und du kannst sie gleich ändern."), 13.0).color(p().muted),
    ]
    .spacing(12)
    .into()
}

/// The areas whose settings may one day be the same on all devices ("Gilt für").
fn syncs(a: Area) -> bool {
    matches!(a, Area::Design | Area::Bar | Area::Pen | Area::Finger | Area::Pages | Area::View | Area::Browser)
}

/// "Gilt für: Dieses Tablet | Alle Geräte" (pkg G): this setting on every device of the person,
/// or this device's own; it starts as its topic on the device page says.
fn applies_to<'a>(app: &App, key: &'static str) -> Element<'a, Message> {
    let this = if crate::mode() == crate::Mode::Laptop { tr("Dieser Laptop") } else { tr("Dieses Tablet") };
    let all = crate::together::key_same(app, key);
    let topic = n0te_core::together::topic_of(key).map(|t| t.name(map::en())).unwrap_or_default();
    let note = if app.devices.is_empty() {
        tr("Mit einem zweiten Gerät gilt es dort gleich mit.").to_string()
    } else if all {
        trf("Ändert sich auf allen {} Geräten mit.", &[&(app.devices.len() + 1)])
    } else {
        crate::friends::area_named(trf("Nur hier. Wie „{}“ überall gilt: Geräte & Freunde.", &[&topic]))
    };
    column![
        row![
            rows::words(tr("Gilt für"), 14.0).color(alpha(p().text, 0.8)).width(Length::Fill),
            rows::segments_w(vec![(this.to_string(), !all, Some(crate::together::key_msg(key, false))), (tr("Alle Geräte").to_string(), all, Some(crate::together::key_msg(key, true)))], 222.0)
        ]
        .align_y(Alignment::Center),
        rows::words(note, 12.0).color(p().muted),
    ]
    .spacing(6)
    .into()
}

/// A row picked: its name, what it does, its choices big (`inline`: under its row).
fn why_of<'a>(app: &'a App, e: &'static Entry, inline: bool) -> Element<'a, Message> {
    let en = map::en();
    let key = e.key;
    let raw = value(app, key);
    let mut col = column![].spacing(12);
    if !inline {
        let mut head = row![].spacing(11).align_y(Alignment::Center);
        match key {
            "pen_button" => head = head.push(rows::badge("1", true)),
            "pen_button2" => head = head.push(rows::badge("2", true)),
            "pen_eraser_end" => head = head.push(rows::badge("3", true)),
            _ => {}
        }
        head = head.push(rows::strong(if key == "spacing" { spacing_name(app.settings.paper).to_string() } else { e.name(en).to_string() }, 19.0).color(p().text));
        col = col.push(head);
    }
    col = col.push(rows::words(e.help(en), 14.5).line_height(LineHeight::Absolute(21.0.into())).color(alpha(p().text, 0.8)));
    if key == "handwriting_search" {
        col = col.push(rows::words(tr("Gefunden wird es in der Gliederung (Suchen) und auf dem Laptop."), 13.0).color(p().muted));
    }
    // Its choices, big.
    let choices: Option<Element<'a, Message>> = match e.kind {
        Kind::Select => {
            // The pen's actions: "Laser" on a tile, as the board.
            let name = |c: &(&str, &'static str, &'static str)| if c.0 == "laser" && rows::choice_glyph(key, "none").is_some() { "Laser" } else if en { c.2 } else { c.1 };
            let longest = e.choices.iter().map(|c| name(c).chars().count()).max().unwrap_or(0);
            let tiles: Vec<Element<'a, Message>> = e.choices.iter().map(|c| rows::tile(rows::choice_glyph(key, c.0), name(c), raw == c.0, Some(msg(Msg::Set(key, c.0.to_string()))))).collect();
            let per = if longest <= 9 { e.choices.len().clamp(1, 5) } else if longest <= 13 { 3 } else { 2 };
            let mut grid = column![].spacing(7);
            let mut it = tiles.into_iter().peekable();
            while it.peek().is_some() {
                let mut r = row![].spacing(7);
                for _ in 0..per {
                    r = r.push(it.next().unwrap_or_else(|| Space::new().width(Length::Fill).into()));
                }
                grid = grid.push(r);
            }
            Some(grid.into())
        }
        Kind::Segments => Some(rows::segments_w(e.choices.iter().map(|c| ((if en { c.2 } else { c.1 }).to_string(), raw == c.0, Some(msg(Msg::Set(key, c.0.to_string()))))).collect(), Length::Fill)),
        Kind::Switch => Some(rows::segments_w(vec![(tr("An").to_string(), raw == "1", Some(msg(Msg::Set(key, "1".into())))), (tr("Aus").to_string(), raw != "1", Some(msg(Msg::Set(key, "0".into()))))], Length::Fill)),
        Kind::Text => {
            let typed = app.settings_page.typed.as_ref().filter(|(k, _)| *k == key).map_or(raw.clone(), |(_, t)| t.clone());
            let hint = match key {
                "person_name" => tr("z. B. Alex"),
                "display_name" => tr("z. B. Tablet"),
                "web_home" => "https://…",
                "pen_id" => tr("Mein Stift"),
                _ => "",
            };
            let field = text_input(hint, &typed).on_input(|t| msg(Msg::Type(t))).on_submit(msg(Msg::TypeSave)).padding([10, 12]).size(14).style(theme::field);
            Some(column![field, ui::btn(tr("Speichern"), BtnKind::Secondary).on_press_maybe((typed != raw).then_some(msg(Msg::TypeSave)))].spacing(8).into())
        }
        _ => None,
    };
    if let Some(c) = choices {
        if !inline && matches!(key, "pen_button" | "pen_button2" | "pen_eraser_end") {
            col = col.push(container(rows::strong(tr("Was soll sie tun?"), 13.5).color(alpha(p().text, 0.78))).padding(Padding { top: 6.0, ..Padding::ZERO }));
        }
        col = col.push(c);
    }
    if key == "person_name" {
        col = col.push(rows::words(crate::me::privacy(), 12.0).color(p().muted));
    }
    if !inline && syncs(e.area) && n0te_core::together::topic_of(e.key).is_some() && map::default_of(e.key).is_some() {
        col = col.push(Space::new().height(18)).push(applies_to(app, e.key));
    }
    col.into()
}

// --- the start page -----------------------------------------------------------------------------

/// A lamp of the start page: an icon, the state's dot, what it is and how it is.
fn lamp<'a>(g: Glyph, what: String, how: String, state: Lamp, open: Option<Message>) -> Element<'a, Message> {
    let c = match state {
        Lamp::Good => Color::from_rgb8(0x62, 0xD3, 0x94),
        Lamp::Off => alpha(p().text, 0.3),
        Lamp::Look => p().accent,
    };
    let body = column![
        row![ui::glyph(g, p().text, 22.0), Space::new().width(Length::Fill), dot(9.0, c)].align_y(Alignment::Center),
        Space::new().height(Length::Fill),
        column![rows::words(what, 13.0).color(p().muted).wrapping(Wrapping::None), rows::strong(how, 15.5).color(p().text).wrapping(Wrapping::None)].spacing(1),
    ];
    button(container(body).padding([16, 17]).height(118).width(Length::Fill))
        .padding(0)
        .width(Length::Fill)
        .on_press_maybe(open)
        .style(|t, st| {
            let mut b = ui::item_style(false)(t, st);
            let c = rows::card_style(t);
            b.background = c.background.map(|bg| match (bg, st) {
                (iced::Background::Color(col), button::Status::Hovered) => iced::Background::Color(mix(col, alpha(p().text, 0.04))),
                (bg, _) => bg,
            });
            b.border = c.border;
            b
        })
        .into()
}

#[derive(Clone, Copy)]
enum Lamp {
    Good,
    Off,
    Look,
}

/// The start page (r5/Einst5b): is everything all right; the designs; what is used often; what
/// was changed lately, each with its undo.
fn start_page(app: &App) -> Vec<Element<'_, Message>> {
    let en = map::en();
    // The four lamps.
    let other = if crate::mode() == crate::Mode::Laptop { tr("Tablet") } else { tr("Laptop") };
    let (dev, dev_state) = match (app.sync.is_some(), app.devices.iter().any(|d| d.online), app.devices.is_empty()) {
        (false, _, _) => (tr("Sync läuft nicht"), Lamp::Look),
        (true, true, _) => (tr("Verbunden"), Lamp::Good),
        (true, false, true) => (if app.devices_known { tr("Noch keins gekoppelt") } else { "…" }, Lamp::Off),
        (true, false, false) => (tr("Nicht erreichbar"), Lamp::Off),
    };
    let last_backup = app.cloud.status.as_ref().and_then(|s| s["accounts"].as_array().map(|a| a.iter().filter_map(|a| a["last_backup"].as_u64()).max().unwrap_or(0)));
    let (backup, backup_state) = match last_backup {
        None => (tr("Keine Cloud").to_string(), Lamp::Off),
        Some(0) => (tr("Noch keins").to_string(), Lamp::Look),
        Some(t) => (slog::when(t * 1000, now_ms(), utc_offset_min(), en).replacen("am ", "", 1).replacen("on ", "", 1), Lamp::Good),
    };
    let (update, update_state) = match &app.update {
        crate::updater::Status::Ready(v) | crate::updater::Status::Available(v, _) => (trf("{} ist da", &[v]), Lamp::Look),
        crate::updater::Status::Checking => (tr("Sucht …").to_string(), Lamp::Off),
        crate::updater::Status::Failed(_) => (tr("Nicht geprüft").to_string(), Lamp::Off),
        _ => (tr("Aktuell").to_string(), Lamp::Good),
    };
    let l1 = lamp(Glyph::Laptop, other.to_string(), dev.to_string(), dev_state, Some(msg(Msg::Section(Area::Devices))));
    let l2 = lamp(Glyph::Cloud, tr("Letztes Backup").to_string(), first_upper(&backup), backup_state, Some(msg(Msg::Section(Area::Cloud))));
    let (there, good) = crate::friends::settings::light(app);
    let l3 = lamp(Glyph::People, tr("Freunde online").to_string(), there, good.map_or(Lamp::Off, |g| if g { Lamp::Good } else { Lamp::Look }), app.friends.ready().then_some(Message::Friends(crate::friends::Msg::Page)));
    let l4 = lamp(Glyph::DownArrow, format!("n0te {}", crate::updater::VERSION), update, update_state, Some(msg(Msg::Section(Area::About))));
    // Four in a row; two by two in a narrow window.
    let lamps: Element<'_, Message> = if !n0te_core::friends::enabled() {
        if narrow(app) { column![row![l1, l2].spacing(12), l4].spacing(12).into() } else { row![l1, l2, l4].spacing(14).into() }
    } else if narrow(app) { column![row![l1, l2].spacing(12), row![l3, l4].spacing(12)].spacing(12).into() } else { row![l1, l2, l3, l4].spacing(14).into() };
    let mut head = row![container(heading(if matches!(dev_state, Lamp::Look) || matches!(backup_state, Lamp::Look) { tr("fast alles gut") } else { tr("alles gut") }, 36.0)).width(Length::Fill)].align_y(Alignment::Center);
    if !app.settings.person_name.is_empty() {
        head = head.push(rows::words(&app.settings.person_name, 14.0).color(p().muted));
    }
    let mut out = vec![container(head).height(52).center_y(52).into(), lamps, design_strip(app)];
    // Oft gebraucht, Zuletzt geändert.
    let l = log(app);
    let often: Vec<Element<'_, Message>> = l
        .often(|k| idx::entry(k).is_some_and(|e| map::has(app, e) && !matches!(e.kind, Kind::Block | Kind::Next | Kind::Button) && map::get(app, k).is_some()), idx::OFTEN, 4)
        .iter()
        .filter_map(|k| idx::entry(k))
        .map(|e| row_lead(app, e, None, None, Some(area_glyph(e.area))))
        .collect();
    let now = now_ms();
    let off = utc_offset_min();
    let mut changed: Vec<Element<'_, Message>> = Vec::new();
    for (i, c) in l.changes.iter().take(6).enumerate() {
        let Some(e) = idx::entry(&c.key) else { continue };
        let sub = format!("{} › {}, {}", c.was, c.now, slog::when(c.at, now, off, en));
        let undo = button(ui::glyph(Glyph::Undo, p().accent, 18.0)).padding(6).on_press(msg(Msg::Undo(i))).style(ui::item_style(false));
        let name = if c.key == "spacing" { spacing_name(app.settings.paper).to_string() } else { e.name(en).to_string() };
        changed.push(rows::item(None, &name, Some(&sub), None, undo.into(), false, None));
    }
    if changed.is_empty() {
        changed.push(rows::item(None, tr("Noch nichts geändert"), None, None, Space::new().into(), false, None));
    }
    let often_col = column![rows::card(tr("Oft gebraucht"), often)].width(Length::Fill);
    let changed_col = column![
        rows::card(tr("Zuletzt geändert"), changed),
        container(rows::words(tr("Etwas verstellt? Der Pfeil macht genau diese eine Änderung rückgängig."), 13.0).color(p().muted)).padding(Padding { left: 4.0, ..Padding::ZERO }),
    ]
    .spacing(9)
    .width(Length::Fill);
    if app.window.width < WIDE_SETTINGS {
        out.push(often_col.into());
        out.push(changed_col.into());
    } else {
        out.push(row![often_col, changed_col].spacing(18).into());
    }
    out
}

fn first_upper(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// The start page's designs: the one in use and three more, "Alle N ›".
fn design_strip(app: &App) -> Element<'_, Message> {
    let _ = app;
    let all = theme::all();
    let mut four: Vec<&'static Palette> = vec![p()];
    four.extend(all.iter().copied().filter(|t| t.id != p().id).take(3));
    let tiles: Vec<Element<'_, Message>> = four
        .into_iter()
        .map(|t| {
            let on = t.id == p().id;
            let id: &'static str = t.id.as_str();
            let pic = container(miniature(t, 96.0)).style(move |_| container::Style { border: Border { color: if on { p().accent } else { Color::TRANSPARENT }, width: 2.0, radius: s().card.min(16.0).into() }, ..Default::default() }).padding(if on { 0 } else { 0 });
            let name = if on { rows::strong(t.title(), 13.5) } else { rows::words(t.title(), 13.5) };
            button(column![pic, name.color(if on { p().text } else { alpha(p().text, 0.8) }).wrapping(Wrapping::None)].spacing(8))
                .padding(0)
                .width(Length::Fill)
                .on_press_maybe((!on).then_some(Message::SetTheme(id)))
                .style(|_, _| button::Style::default())
                .into()
        })
        .collect();
    let all_link = button(row![text(trf("Alle {}", &[&all.len()])).size(13.5).color(p().muted), ui::glyph(Glyph::Forward, p().muted, 15.0)].spacing(6).align_y(Alignment::Center)).padding([2, 4]).on_press(msg(Msg::Section(Area::Design))).style(ui::item_style(false));
    let head = row![rows::strong(tr("Design"), 15.0).color(p().text).width(Length::Fill), all_link].align_y(Alignment::Center);
    container(column![head, Row::with_children(tiles).spacing(14)].spacing(14)).padding([16, 18]).width(Length::Fill).style(rows::card_style).into()
}

// --- the search -----------------------------------------------------------------------------------

/// The search's page (r5/Einst5b): "5 treffer", each hit a live row with where it is, the
/// questions, the words it knows.
fn search_page(app: &App) -> Vec<Element<'_, Message>> {
    let en = map::en();
    let q = app.settings_page.query.clone();
    let found = idx::search(&q, map::platform(), en, |e| map::shown_here(app, e));
    let n = found.settings.len() + found.help.len();
    let mut out: Vec<Element<'_, Message>> = vec![container(heading(&trf("{} Treffer", &[&n]), 36.0)).height(52).center_y(52).into()];
    if !found.settings.is_empty() {
        let hits: Vec<Element<'_, Message>> = found
            .settings
            .iter()
            .map(|h| {
                let e = h.entry;
                let path = e.path(en);
                match e.kind {
                    // A piece of its own, or a topic: go there.
                    Kind::Block | Kind::Next => {
                        let go = goto(e.key);
                        rows::item(None, e.name(en), Some(&path), h.mark, rows::next("", Some(go.clone())), false, Some(go))
                    }
                    _ => row_of(app, e, Some(path), h.mark),
                }
            })
            .collect();
        out.push(rows::card(tr("Einstellungen"), hits));
    }
    if !found.help.is_empty() {
        let help: Vec<Element<'_, Message>> = found.help.iter().map(|h| rows::item(None, h.question(en), Some(h.answer(en)), None, rows::next("", Some(goto(h.goes))), false, Some(goto(h.goes)))).collect();
        out.push(rows::card(tr("Hilfe"), help));
    }
    if n == 0 {
        out.push(rows::words(tr("Nichts gefunden. Versuch ein anderes Wort."), 14.0).color(p().muted).into());
    }
    out.push(rows::words(tr("Die Suche kennt auch andere Wörter: „löschen“, „Gummi“ oder „wegmachen“ finden dasselbe. Ändern kannst du gleich hier."), 13.5).color(p().muted).into());
    out
}

/// Where tapping a hit or a question goes: the entry's area (and topic), the row picked.
fn goto(key: &'static str) -> Message {
    msg(Msg::Goto(key))
}

/// Goes to `key`: its area, its topic (a Weiter row opens its own), the row picked.
pub fn go_to(app: &mut App, key: &'static str) -> Task<Message> {
    let Some(e) = idx::entry(key) else { return Task::none() };
    let task = update(app, Msg::Section(e.area));
    let topic = if e.kind == Kind::Next { Some(e.key) } else if !e.parent.is_empty() { idx::entry(e.parent).map(|p| p.key) } else { None };
    let t2 = if topic.is_some() { update(app, Msg::Topic(topic)) } else { Task::none() };
    if !matches!(e.kind, Kind::Block | Kind::Next) {
        app.settings_page.picked = Some(e.key);
        app.settings_page.typed = (e.kind == Kind::Text).then(|| (e.key, map::get(app, e.key).unwrap_or_default()));
    }
    if e.key == "pair" {
        app.settings_page.pairing = true;
    }
    Task::batch([task, t2])
}

// --- Geräte & Freunde -------------------------------------------------------------------------------

/// The devices as tiles: this one first (its battery), then the paired ones: where they are
/// ("Analysis, Seite 4", "Bibliothek") or since when they are off, and what waits for them.
fn devices_grid(app: &App) -> Element<'_, Message> {
    let this = if crate::mode() == crate::Mode::Laptop { tr("Laptop") } else { tr("Tablet") };
    let name = if app.me.device_now.is_empty() { this.to_string() } else { app.me.device_now.clone() };
    let here_kind = crate::together::kind_here(app.together.battery.is_some());
    let mut tiles: Vec<Element<'_, Message>> = vec![device_tile(name, here_kind, tr("Dieses Gerät").to_string(), crate::together::this_line(app), Some(true), true, app.settings_page.device.as_deref() == Some(""), msg(Msg::Device(Some(String::new()))))];
    for d in &app.devices {
        let (kind, l1, l2) = crate::together::tile_lines(app, d);
        let on = app.settings_page.device.as_deref() == Some(d.id.as_str());
        tiles.push(device_tile(d.name.clone(), kind, l1, l2, Some(d.online), false, on, msg(Msg::Device(Some(d.id.clone())))));
    }
    if app.sync.is_none() {
        return rows::card("", vec![rows::boxed(text(crate::live::service_hint()).size(13).color(p().accent))]);
    }
    let per = if app.window.width < NARROW_SETTINGS { 2 } else { 4 };
    let mut grid = column![].spacing(12);
    let mut it = tiles.into_iter().peekable();
    while it.peek().is_some() {
        let mut r = row![].spacing(12);
        for _ in 0..per {
            r = r.push(it.next().unwrap_or_else(|| Space::new().width(Length::Fill).into()));
        }
        grid = grid.push(r);
    }
    let mut col = column![grid].spacing(10);
    if app.devices.is_empty() && app.devices_known {
        col = col.push(rows::words(if crate::mode() == crate::Mode::Laptop { tr("Noch kein Tablet gekoppelt: „Gerät dazu“, dann auf dem Tablet den QR-Code scannen.") } else { tr("Noch kein Gerät gekoppelt: „Gerät dazu“ zeigt einen Code für dein anderes Gerät.") }, 13.0).color(p().muted));
    }
    col.into()
}

/// A device: a little screen drawn in dots, its name, its two lines (the dot: online).
#[allow(clippy::too_many_arguments)]
fn device_tile<'a>(name: String, kind: &'static str, line1: String, line2: String, online: Option<bool>, here: bool, on: bool, m: Message) -> Element<'a, Message> {
    let c = match online {
        Some(true) => Color::from_rgb8(0x62, 0xD3, 0x94),
        _ => alpha(p().text, 0.3),
    };
    let screen = iced::widget::canvas(DeviceArt { kind, here, on: online == Some(true) }).width(Length::Fill).height(ART_STEP * 13.0);
    let body = column![
        screen,
        row![rows::strong(name, 16.0).color(p().text).wrapping(Wrapping::None).width(Length::Fill), dot(9.0, c)].align_y(Alignment::Center),
        column![place_words(&line1), rows::words(line2, 13.0).color(p().muted).wrapping(Wrapping::None)].spacing(2),
    ]
    .spacing(7);
    button(container(body).padding(Padding { top: 13.0, right: 17.0, bottom: 17.0, left: 17.0 }))
        .padding(0)
        .width(Length::Fill)
        .on_press(m)
        .style(move |t, st| {
            let c = rows::card_style(t);
            let base = match c.background {
                Some(iced::Background::Color(col)) => col,
                _ => p().surface,
            };
            button::Style {
                background: Some((if matches!(st, button::Status::Hovered) { mix(base, alpha(p().text, 0.04)) } else { base }).into()),
                text_color: p().text,
                border: Border { color: if on { p().text } else { c.border.color }, width: if on { 1.5 } else { c.border.width }, radius: s().card.min(20.0).into() },
                ..Default::default()
            }
        })
        .into()
}

/// "Analysis, Seite 4" in its title and its page (", Seite 4"; "" when the line names none).
fn place_parts(line: &str) -> (&str, &str) {
    let page = [", Seite ", ", page "].iter().filter_map(|w| line.rfind(w).map(|i| (i, line[i + w.len()..].to_string()))).find(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    page.map_or((line, ""), |(i, _)| line.split_at(i))
}

/// A device's first line: a long title is shortened, its page stays ("Mathematische Met…, Seite 12").
fn place_words<'a>(line: &str) -> Element<'a, Message> {
    let one = |t: String| -> Element<'a, Message> { rows::words(t, 13.0).color(alpha(p().text, 0.75)).wrapping(Wrapping::None).into() };
    let (title, page) = place_parts(line);
    crate::widgets::shorten(title, page, one).into()
}

/// Between a device picture's dots (Geraete6), closer in a narrow tile.
const ART_STEP: f32 = 8.0;

/// A device drawn in dots, as the n0te logo and the titles (core `together::device_art`): its
/// outline lit (dim while it is away), this device with the accent in its middle.
struct DeviceArt {
    kind: &'static str,
    here: bool,
    on: bool,
}

impl<M> iced::widget::canvas::Program<M> for DeviceArt {
    type State = ();
    fn draw(&self, _: &(), r: &iced::Renderer, _: &Theme, b: iced::Rectangle, _: iced::mouse::Cursor) -> Vec<iced::widget::canvas::Geometry> {
        use iced::widget::canvas::{Frame, Path};
        let mut f = Frame::new(r, b.size());
        let step = ART_STEP.min(b.width / 21.0);
        let (x0, y0) = ((b.width - 20.0 * step) / 2.0, (b.height - 12.0 * step) / 2.0);
        let art = n0te_core::together::device_art(self.kind);
        let dots = |cell: &dyn Fn(u8) -> bool, r: f32| {
            Path::new(|p| {
                for (y, line) in art.iter().enumerate() {
                    for (x, _) in line.bytes().enumerate().filter(|(_, c)| cell(*c)) {
                        p.circle(iced::Point::new(x0 + step * x as f32, y0 + step * y as f32), r * step);
                    }
                }
            })
        };
        let here = self.here;
        f.fill(&dots(&|c| c == b'.' || c == b'o' && !here, 0.3), alpha(p().text, 0.07));
        f.fill(&dots(&|c| c == b'#', 0.33), alpha(p().text, if self.on { 0.95 } else { 0.3 }));
        if here {
            f.fill(&dots(&|c| c == b'o', 0.33), p().accent);
        }
        vec![f.into_geometry()]
    }
}

/// "Was überall gleich ist" (pkg G, Geraete6): per topic "Überall gleich | Je Gerät", then
/// "Zusammenarbeit" (Weitermachen, Kopiertes überall), and what a change of something shared shows.
fn together_card(app: &App) -> Vec<Element<'_, Message>> {
    use n0te_core::together::{self as tg, Topic};
    let en = map::en();
    let glyph = |t: Topic| match t {
        Topic::Design => Glyph::Palette,
        Topic::Bars => Glyph::Toolbar,
        Topic::Pen => Glyph::Pen,
        Topic::Pages => Glyph::Page,
        Topic::Browser => Glyph::Globe,
        Topic::Together => Glyph::Swap,
    };
    let topics: Vec<Element<'_, Message>> = Topic::SHOWN
        .into_iter()
        .map(|t| {
            let same = crate::together::topic_same(app, t);
            let id = t.id();
            let note = t.note(en);
            let seg = rows::segments_w(vec![(tr("Überall gleich").to_string(), same, Some(crate::together::topic_msg(id, true))), (tr("Je Gerät").to_string(), !same, Some(crate::together::topic_msg(id, false)))], 230.0);
            rows::item(Some(rows::lead_icon(glyph(t))), t.name(en), (!note.is_empty()).then_some(note), None, seg, false, None)
        })
        .collect();
    let st = &app.together.state;
    let switches = vec![
        rows::item(Some(rows::lead_icon(Glyph::Swap)), tr("Anbieten, hier weiterzumachen"), None, None, rows::switch(st.continue_offer, Some(crate::together::switch_msg(tg::CONTINUE, !st.continue_offer))), false, None),
        rows::item(Some(rows::lead_icon(Glyph::Copy)), tr("Kopiertes auf allen Geräten einfügen"), None, None, rows::switch(st.clip_everywhere, Some(crate::together::switch_msg(tg::CLIP_EVERYWHERE, !st.clip_everywhere))), false, None),
    ];
    let note = row![ui::glyph(Glyph::Info, p().muted, 15.0), rows::words(trf("Änderst du etwas, das überall gleich ist, siehst du kurz „Gilt auf {} Geräten“ mit Rückgängig.", &[&(app.devices.len() + 1).max(2)]), 13.0).color(p().muted)].spacing(10).align_y(Alignment::Center);
    // (The first card's name above it comes from the index's card.)
    vec![rows::card("", topics), rows::card(tr("Zusammenarbeit"), switches), container(note).padding(Padding { left: 6.0, top: 2.0, ..Padding::ZERO }).into()]
}

/// A device tapped: its name and state; this one can be renamed here; another one renamed,
/// knocked at, given what is open here ("Dort öffnen"), its place opened here, removed.
fn device_panel(app: &App) -> Element<'_, Message> {
    let id = app.settings_page.device.clone().unwrap_or_default();
    if id.is_empty() {
        let e = idx::entry("display_name").expect("display_name");
        return column![rows::strong(tr("Dieses Gerät"), 19.0), rows::words(crate::together::this_line(app), 14.0).color(p().muted), why_of(app, e, true)].spacing(12).into();
    }
    let Some(d) = app.devices.iter().find(|d| d.id == id) else { return area_about(Area::Devices) };
    let (_, l1, l2) = crate::together::tile_lines(app, d);
    let mut col = column![rows::strong(d.name.clone(), 19.0).color(p().text), rows::words(format!("{l1} · {l2}"), 14.5).color(alpha(p().text, 0.8))].spacing(10);
    match &app.together.renaming {
        Some((rid, typed)) if *rid == id => {
            col = col.push(text_input(tr("Name"), typed).on_input(crate::together::rename_text_msg).on_submit(crate::together::rename_save_msg()).padding([10, 12]).size(15).style(theme::field));
            col = col.push(row![ui::btn(tr("Speichern"), BtnKind::Primary).on_press_maybe((!typed.trim().is_empty()).then(crate::together::rename_save_msg)), ui::btn(tr("Abbrechen"), BtnKind::Quiet).on_press(crate::together::rename_msg(None))].spacing(8));
            col = col.push(rows::words(tr("Es heißt dann auf allen deinen Geräten so, auch dort selbst. Ist es gerade aus, bekommt es den Namen beim nächsten Verbinden."), 12.0).color(p().muted));
        }
        _ => {
            col = col.push(Space::new().height(4));
            col = col.push(row![ui::btn(&theme::word("rename"), BtnKind::Secondary).on_press(crate::together::rename_msg(Some(id.clone()))), ui::btn(tr("Anklopfen"), BtnKind::Secondary).on_press_maybe(d.online.then(|| crate::together::knock_msg(&id)))].spacing(8));
            // What is open here, there; and the other way round.
            let here = app.together.mine.as_ref().map(|p| p.title.clone());
            let there = app.together.nows.get(&id).and_then(|n| n.place.clone()).filter(|_| d.online);
            if let Some(t) = here {
                col = col.push(wide_btn(&trf("Dort öffnen: {}", &[&crate::library::fit(&t, 22)]), BtnKind::Secondary).on_press_maybe(d.online.then(|| crate::together::open_there_msg(&id))));
            }
            if let Some(p) = there {
                col = col.push(wide_btn(&trf("Hier weitermachen: {}", &[&crate::library::fit(&n0te_core::together::place_line(Some(&p), map::en()), 26)]), BtnKind::Secondary).on_press(Message::Together(crate::together::Msg::OpenHere(p))));
            }
            if !d.online {
                col = col.push(rows::words(tr("Anklopfen und Öffnen gehen, sobald es wieder da ist."), 12.0).color(p().muted));
            }
            col = col.push(Space::new().height(8));
            col = col.push(ui::btn(tr("Entfernen"), BtnKind::Danger).on_press(msg(Msg::Remove(Some(id.clone())))));
            col = col.push(rows::words(tr("Danach gleicht es sich nicht mehr mit diesem ab, bis ihr neu koppelt. Seine Notizbücher bleiben dort."), 12.0).color(p().muted));
        }
    }
    col.into()
}

/// "Gerät dazu": a code to show as a QR code, or one from the other device pasted here.
fn pairing(app: &App) -> Element<'_, Message> {
    let mut col = column![rows::strong(tr("Gerät dazu"), 19.0).color(p().text)].spacing(10);
    if app.sync.is_none() {
        col = col.push(text(crate::live::service_hint()).size(13).color(p().accent));
        return col.into();
    }
    let laptop = crate::mode() == crate::Mode::Laptop;
    match (&app.pair_code, &app.pair_qr) {
        (Some(code), qr_data) => {
            if let Some(data) = qr_data {
                col = col.push(container(qr(data, 4.0)).center_x(Length::Fill));
            }
            col = col.push(rows::words(if laptop { crate::friends::area_named(tr("Am Tablet: n0te → Einstellungen → Geräte & Freunde → Gerät dazu → QR scannen. Der Code gilt 15 Minuten und nur einmal.").to_string()) } else { tr("Auf dem anderen Gerät scannen oder den Code dort einfügen. Er gilt 15 Minuten und nur einmal.").to_string() }, 13.0).color(p().muted));
            col = col.push(text_input("", code).size(13).font(theme::MONO).padding([10, 12]).style(theme::field));
            let mut actions = row![ui::btn(tr("Kopieren"), BtnKind::Secondary).on_press(Message::CopyText(code.clone()))].spacing(8);
            // With n0bridge on both devices the code can go straight to the tablet's clipboard.
            if crate::app::n0bridge_installed() {
                actions = actions.push(ui::btn(tr("An Tablet schicken"), BtnKind::Quiet).on_press(Message::PairToTablet));
            }
            col = col.push(actions);
        }
        (None, _) => col = col.push(ui::btn(tr("Code zeigen"), BtnKind::Primary).on_press(Message::PairStart)),
    }
    if crate::webcam::supported() {
        col = col.push(ui::btn(tr("Mit der Kamera scannen"), BtnKind::Secondary).on_press(Message::Scan(crate::webcam::Msg::Open(crate::webcam::Purpose::Pair))));
    }
    // The other way round: a code (or n0te-pair: link) another device shows, typed or pasted.
    col = col.push(Space::new().height(6)).push(caption(tr("Code vom anderen Gerät")));
    col = col.push(
        row![
            text_input(tr("n0te-pair:…"), &app.pair_enter).on_input(Message::PairEnter).on_submit(Message::PairAccept).padding([10, 12]).size(14).font(theme::MONO).style(theme::field),
            ui::btn(tr("Koppeln"), BtnKind::Secondary).on_press_maybe((!app.pair_enter.trim().is_empty()).then_some(Message::PairAccept)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );
    col = col.push(Space::new().height(6)).push(ui::btn(tr("Neu versuchen"), BtnKind::Quiet).on_press(Message::PairStart));
    col.into()
}

/// A QR code that scanners read in every design: black cells on white with a white quiet zone.
pub(crate) fn qr(data: &iced::widget::qr_code::Data, cell: f32) -> Element<'_, Message> {
    let code = iced::widget::qr_code(data).cell_size(cell).style(|_| iced::widget::qr_code::Style { cell: Color::BLACK, background: Color::WHITE });
    container(code).padding(4.0 * cell).style(|_| container::Style { background: Some(Color::WHITE.into()), ..Default::default() }).into()
}

// --- Über n0te ----------------------------------------------------------------------------------------

/// The wordmark and the version, and what the updater found.
fn about_head(app: &App) -> Element<'_, Message> {
    use crate::updater::{Status, VERSION};
    let version = if crate::app_name() == "n0te" { trf("Version {}", &[&VERSION]) } else { format!("{} · {}", crate::app_name(), trf("Version {}", &[&VERSION])) };
    let state = match &app.update {
        Status::Idle => String::new(),
        Status::Checking => tr("Sucht nach Updates …").to_string(),
        Status::UpToDate => tr("Aktuell").to_string(),
        Status::Ready(v) => trf("n0te {} ist bereit: installiert sich beim nächsten Start", &[v]),
        Status::Available(v, _) if cfg!(target_os = "linux") => trf("n0te {} ist da: das neue Paket von der Release-Seite installieren", &[v]),
        Status::Available(v, _) => trf("n0te {} ist da (tragbare Version: bitte neu herunterladen)", &[v]),
        Status::Failed(e) => trf("Update-Suche ging nicht: {}", &[e]),
    };
    let mark = row![text("n0te").font(theme::DOT).size(28).color(p().text), container(dot(6.0, p().accent)).padding(Padding { top: 4.0, ..Padding::ZERO })].spacing(3).align_y(Alignment::Start);
    let mut col = column![row![mark, column![text(version).size(13).font(theme::meta_font()).color(p().muted), text(state).size(12.5).color(if matches!(app.update, Status::Failed(_)) { p().accent } else { p().muted })].spacing(2)].spacing(16).align_y(Alignment::Center)].spacing(12);
    if let Status::Ready(v) = &app.update {
        col = col.push(ui::btn(&trf("Version {} installieren", &[v]), BtnKind::Primary).on_press(Message::UpdateNow));
    }
    if matches!(app.update, Status::Ready(_) | Status::Available(..)) && !crate::updater::notes().is_empty() {
        col = col.push(column![theme::caption(tr("Was ist neu")), crate::library::update_notes()].spacing(8));
    }
    container(col).padding([16, 18]).width(Length::Fill).style(rows::card_style).into()
}

/// The fonts and parts n0te uses, and their licences.
fn licenses<'a>() -> Element<'a, Message> {
    let fonts = ["Space Grotesk", "Space Mono", "Doto", "Noto Serif", "Patrick Hand", "Playfair Display", "UnifrakturCook", "Silkscreen", "Cormorant Garamond", "VT323"];
    column![
        rows::words(tr("Schriften (SIL Open Font License):"), 14.0).color(p().text),
        rows::words(fonts.join(", "), 13.0).color(p().muted),
        rows::words(tr("Alle weiteren Bausteine und ihre Lizenzen stehen in THIRD_PARTY_NOTICES.md bei n0te."), 13.0).color(p().muted),
    ]
    .spacing(6)
    .into()
}

/// The last crash's report (copy, report) and the folder with the reports.
fn crashes(app: &App) -> Element<'_, Message> {
    let mut crash = column![].spacing(10);
    match &app.crash {
        Some(report) => {
            crash = crash.push(text(tr("n0te ist beim letzten Mal abgestürzt")).size(15).color(p().text));
            crash = crash.push(text(trf("Fehler: {}", &[&crate::crash::summary(report)])).size(12).font(theme::meta_font()).color(p().muted));
            crash = crash.push(row![ui::btn(tr("Auf GitHub melden"), BtnKind::Primary).on_press(Message::CrashReport), ui::btn(tr("Bericht kopieren"), BtnKind::Secondary).on_press(Message::CrashCopy)].spacing(8));
        }
        None => crash = crash.push(text(tr("Kein neuer Absturz seit dem letzten Start.")).size(13).color(p().muted)),
    }
    crash.push(ui::btn(tr("Ordner öffnen"), BtnKind::Quiet).on_press(Message::OpenPath(crate::crash::dir()))).into()
}

/// Where n0te keeps notebooks, settings and designs.
fn files(app: &App) -> Element<'_, Message> {
    fn place<'a>(label: &str, path: std::path::PathBuf) -> Element<'a, Message> {
        let shown = crate::app::shown_path(&path);
        column![
            caption(label),
            row![text(shown).size(12).font(theme::MONO).color(p().text).width(Length::Fill), ui::btn(tr("Öffnen"), BtnKind::Quiet).on_press(Message::OpenPath(path))].spacing(8).align_y(Alignment::Center),
        ]
        .spacing(2)
        .into()
    }
    let settings_dir = crate::settings::path().parent().map(std::path::Path::to_path_buf).unwrap_or_default();
    column![
        place(tr("Bibliothek"), app.root.clone()),
        place(tr("Einstellungen"), settings_dir),
        place(tr("Designs"), app.designs_dir.clone()),
        text(format!("{} {} · {} {} · {}", crate::app_name(), crate::updater::VERSION, std::env::consts::OS, std::env::consts::ARCH, trf("Gespeichert in {}", &[&crate::settings::path().display()]))).size(12).font(theme::MONO).color(p().muted),
    ]
    .spacing(10)
    .into()
}

// --- Browser pieces ------------------------------------------------------------------------------------

/// Schnellzugriff's tiles with where they show, each to take out.
fn quick_list(app: &App) -> Element<'_, Message> {
    let st = &app.settings;
    let mut tiles = column![].spacing(2);
    if st.web_quick.is_empty() {
        tiles = tiles.push(text(tr("Noch keine: ⋮ → „Zum Schnellzugriff …“ auf einer Seite")).size(13).color(p().muted));
    }
    for q in &st.web_quick {
        let scope = match &q.scope {
            n0te_core::quick::Scope::Everywhere => tr("Überall").to_string(),
            n0te_core::quick::Scope::Folder(f) => trf("Ordner „{}“", &[&f]),
            n0te_core::quick::Scope::Notebook(_) => trf("Notizbuch „{}“", &[&if q.label.is_empty() { tr("Notizbuch").to_string() } else { q.label.clone() }]),
        };
        let words = column![text(q.title.clone()).size(15).color(p().text), text(format!("{} · {scope}", n0te_core::webshare::shown(&q.url))).size(12).color(p().muted)].spacing(2).width(Length::Fill);
        let x = button(container(ui::glyph(ui::Glyph::Close, p().muted, 12.0)).center(28)).padding(0).width(28).height(28).on_press(msg(Msg::WebUnpin(q.key()))).style(ui::item_style(false));
        tiles = tiles.push(container(row![words, x].spacing(8).align_y(Alignment::Center)).padding([6, 0]));
    }
    tiles.into()
}

/// Where downloads go, and passwords.
fn downloads_note<'a>() -> Element<'a, Message> {
    let dl = crate::app::shown_path(&crate::web::files::downloads_dir());
    column![
        text(trf("Dateien von Webseiten kommen nach {}; ⋮ → Downloads zeigt sie", &[&dl])).size(13).color(p().muted),
        text(tr("Passwörter: n0te speichert keine. Kopiere sie aus deinem Passwort-Manager und füge sie mit Strg+V in das Feld ein (auf dem Android-Tablet füllt der Passwort-Manager Felder selbst aus).")).size(13).color(p().muted),
    ]
    .spacing(6)
    .into()
}

// --- dialogs ------------------------------------------------------------------------------------------

/// "Stift zurücksetzen?"
fn reset_dialog<'a>(a: Area) -> Element<'a, Message> {
    ui::dialog(
        440.0,
        column![
            heading(&trf("{} zurücksetzen?", &[&label(a)]), 22.0),
            text(tr("Alle Einstellungen dieses Bereichs bekommen ihre Vorgaben zurück. Jede Änderung lässt sich danach auf der Startseite einzeln rückgängig machen.")).size(14).line_height(LineHeight::Absolute(20.0.into())).color(p().muted),
            foot(ui::btn(tr("Abbrechen"), BtnKind::Quiet).on_press(msg(Msg::Reset(false))).into(), vec![ui::btn(tr("Zurücksetzen"), BtnKind::Danger).on_press(msg(Msg::ResetNow)).into()]),
        ]
        .spacing(12),
    )
}

/// "Tablet entfernen?"
fn remove_dialog<'a>(id: String, name: String) -> Element<'a, Message> {
    ui::dialog(
        440.0,
        column![
            heading(&trf("„{}“ entfernen?", &[&name]), 22.0),
            text(tr("Es gleicht sich nicht mehr mit diesem Gerät ab, bis ihr neu koppelt. Seine Notizbücher bleiben, wo sie sind.")).size(14).line_height(LineHeight::Absolute(20.0.into())).color(p().muted),
            foot(ui::btn(tr("Abbrechen"), BtnKind::Quiet).on_press(msg(Msg::Remove(None))).into(), vec![ui::btn(tr("Entfernen"), BtnKind::Danger).on_press(msg(Msg::Removed(id))).into()]),
        ]
        .spacing(12),
    )
}

// --- the old building blocks, for the pieces with screens of their own (cloud, reading, videos,
// formulas, bar) -------------------------------------------------------------------------------------

/// A titled group: its name, a line under it, the group in a card's box.
pub(crate) fn card<'a>(title: &str, sub: Option<&str>, body: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    let body = container(body).padding([8, 0]).width(Length::Fill).style(rows::card_style);
    let mut col = column![rows::card_title(title)].spacing(6);
    if let Some(sub) = sub {
        col = col.push(container(rows::words(sub, 12.5).color(p().muted)).padding(Padding { left: 4.0, bottom: 2.0, ..Padding::ZERO }));
    }
    col.push(body).width(Length::Fill).into()
}

/// A setting that is on or off: its name (a line under it), the switch on the line.
pub(crate) fn toggle<'a>(title: &str, sub: Option<&str>, value: bool, m: Message) -> Element<'a, Message> {
    let mut words = column![rows::words(title, 15.5).color(p().text)].spacing(2);
    if let Some(sub) = sub {
        words = words.push(rows::words(sub, 12.5).color(p().muted));
    }
    button(row![words.width(Length::Fill), rows::switch(value, Some(m.clone()))].spacing(12).align_y(Alignment::Center)).padding([11.0, rows::PAD]).width(Length::Fill).on_press(m).style(ui::item_style(false)).into()
}

/// One of a few choices in a row that wraps (Choice in a FlowRow).
pub(crate) fn choices<'a>(items: Vec<(&str, bool, Message)>) -> Element<'a, Message> {
    let buttons: Vec<Element<'a, Message>> = items.into_iter().map(|(l, on, m)| ui::choice(l, on).on_press(m).into()).collect();
    container(Row::with_children(buttons).spacing(8).wrap().vertical_spacing(8)).padding([8.0, rows::PAD]).into()
}

/// A plain line in a group.
pub(crate) fn note<'a>(t: impl Into<String>) -> Element<'a, Message> {
    text(t.into()).size(12).color(p().muted).into()
}

/// How far a jump to a page zooms in: the live sample under the slider's row.
pub fn jump_sample<'a>(want: f32) -> Element<'a, Message> {
    iced::widget::canvas(JumpSample(want)).width(Length::Fill).height(132).into()
}

/// The jump's live sample: a view with pages far zoomed out (dashed, as before the jump) and the
/// page jumped to at the top as big as the setting makes it (as on the tablet's settings).
struct JumpSample(f32);

impl<M> iced::widget::canvas::Program<M> for JumpSample {
    type State = ();
    fn draw(&self, _: &(), r: &iced::Renderer, _: &Theme, b: iced::Rectangle, _: iced::mouse::Cursor) -> Vec<iced::widget::canvas::Geometry> {
        use iced::widget::canvas::{Frame, LineDash, Path, Stroke};
        use iced::{Point, Size};
        let mut f = Frame::new(r, b.size());
        let (sw, sh) = (b.width, b.height);
        f.fill(&Path::rounded_rectangle(Point::ORIGIN, b.size(), 8.0.into()), p().surface_2);
        // Page points → sample pixels when the whole page fits (an A4 page, a little room).
        let (aw, ah) = (595.0, 842.0);
        let pad = 10.0;
        let fit = ((sw - 2.0 * pad) / aw).min((sh - 2.0 * pad) / ah);
        let far = 0.25 * fit;
        let k = n0te_core::layout::jump_zoom(self.0, sw - 2.0 * pad, sh - 2.0 * pad, aw, ah, far);
        // Far out before: small pages one below the other.
        let (fw, fh) = (aw * far, ah * far);
        let mut y = pad;
        let dash = Stroke { line_dash: LineDash { segments: &[6.0, 5.0], offset: 0 }, ..Stroke::default().with_color(p().muted).with_width(1.0) };
        while y < sh {
            f.stroke(&Path::rectangle(Point::new((sw - fw) / 2.0, y), Size::new(fw, fh)), dash);
            y += fh + 6.0;
        }
        // After: the page jumped to, at the top, with its lines and a heading.
        let (pw, ph) = (aw * k, ah * k);
        let x0 = (sw - pw) / 2.0;
        f.fill_rectangle(Point::new(x0, pad), Size::new(pw, ph.min(sh - pad)), Color::WHITE);
        f.fill_rectangle(Point::new(x0 + pw * 0.08, pad + ph * 0.06), Size::new(pw * 0.4, (ph * 0.025).max(2.0)), p().accent);
        let mut ly = pad + ph * 0.14;
        while ly < sh.min(pad + ph * 0.95) {
            f.stroke(&Path::line(Point::new(x0 + pw * 0.08, ly), Point::new(x0 + pw * 0.92, ly)), Stroke::default().with_color(theme::PATTERN).with_width(1.0));
            ly += (ph * 0.06).max(4.0);
        }
        f.stroke(&Path::rectangle(Point::new(x0, pad), Size::new(pw, ph.min(sh - pad))), Stroke::default().with_color(p().accent).with_width(1.5));
        vec![f.into_geometry()]
    }
}

/// "Verlauf löschen?" / "Cookies & Anmeldungen löschen?" before it goes.
fn web_clear_dialog<'a>(what: WebClear) -> Element<'a, Message> {
    let (title, body) = match what {
        WebClear::History => (tr("Verlauf löschen?"), tr("Die Liste der besuchten Seiten auf diesem Gerät geht. Lesezeichen bleiben.")),
        WebClear::Cookies => (tr("Cookies & Anmeldungen löschen?"), tr("Webseiten melden dich ab und vergessen, was sie auf diesem Gerät gespeichert haben.")),
        WebClear::Marks => (tr("Gemerkte Markierungen löschen?"), tr("Die Markierungen aller Webseiten in allen Notizbüchern auf diesem Gerät gehen. Was gerade auf einer Seite markiert ist, bleibt bis zum Neuladen.")),
    };
    ui::dialog(
        440.0,
        column![
            heading(title, 22.0),
            text(body).size(14).line_height(LineHeight::Absolute(20.0.into())).color(p().muted),
            foot(ui::btn(tr("Abbrechen"), BtnKind::Quiet).on_press(msg(Msg::WebClear(None))).into(), vec![container(ui::btn(tr("Löschen"), BtnKind::Danger).on_press(msg(Msg::WebCleared(what)))).id(iced::widget::Id::new("n0te-settings-web-clear-ok")).into()]),
        ]
        .spacing(12),
    )
}

/// A page size for new notebooks (FormatPicker): upright or landscape with a little page drawn
/// the same way round, a format (A4, A5, …) or a size of its own in mm, applied with a button.
fn format_picker(app: &App) -> Element<'_, Message> {
    let (w, h) = (app.settings.new_w, app.settings.new_h);
    let landscape = w > h;
    let square = (w - h).abs() < 1.0;
    let found = format::find(w, h).map(|(f, _)| f.id);
    let custom = app.size_text.is_some() || found.is_none();
    let upright = format::oriented(w, h, false);
    let turned = format::oriented(w, h, true);
    let turns = row![
        orientation(false, !landscape, (!square && landscape).then_some(Message::NewSize(upright.0, upright.1))),
        orientation(true, landscape, (!square && !landscape).then_some(Message::NewSize(turned.0, turned.1))),
        Space::new().width(6),
        text(format!("{:.0} × {:.0} mm", format::pt_to_mm(w), format::pt_to_mm(h))).size(12).font(theme::meta_font()).color(p().muted),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let mut names: Vec<Element<'_, Message>> = Vec::new();
    for f in format::FORMATS {
        // A slide lies in landscape by nature; the others keep the page's way round.
        let (a, b) = format::oriented(f.width, f.height, f.id == "slide" || landscape);
        names.push(ui::small_choice(tr(f.name), !custom && found == Some(f.id)).on_press(Message::NewSize(a, b)).into());
    }
    names.push(ui::small_choice(tr("Eigene …"), custom).on_press(msg(Msg::Custom(app.size_text.is_none()))).into());
    let mut col = column![turns, Row::with_children(names).spacing(6).wrap().vertical_spacing(6)].spacing(10);
    if let Some((tw, th)) = &app.size_text {
        let parse = |t: &str| t.trim().replace(',', ".").parse::<f32>().ok().filter(|v| (25.4..=format::MAX_MM).contains(v));
        let apply = match (parse(tw), parse(th)) {
            (Some(a), Some(b)) => Some(Message::NewSize(format::mm_to_pt(a), format::mm_to_pt(b))),
            _ => None,
        };
        let ok = apply.is_some();
        fn field<'a>(label: &str, value: &str, on: fn(String) -> Message) -> Element<'a, Message> {
            column![caption(label), text_input("mm", value).on_input(on).padding([12, 14]).size(15).style(theme::field)].spacing(6).width(110).into()
        }
        col = col.push(row![field(tr("Breite (mm)"), tw, Message::SizeWidth), field(tr("Höhe (mm)"), th, Message::SizeHeight), ui::btn(tr("Übernehmen"), BtnKind::Secondary).on_press_maybe(apply)].spacing(8).align_y(Alignment::End));
        if !ok {
            col = col.push(note(tr("Jede Seite zwischen 25 mm und 5 m")));
        }
    }
    col.into()
}

/// "Hoch" / "Quer" with a little page drawn the same way round.
fn orientation<'a>(landscape: bool, on: bool, m: Option<Message>) -> Element<'a, Message> {
    let fg = if on { p().chrome } else { p().text };
    let (pw, ph) = if landscape { (16.0, 12.0) } else { (12.0, 16.0) };
    let page = container(Space::new()).width(pw).height(ph).style(move |_| container::Style { border: Border { color: fg, width: 1.5, radius: 2.0.into() }, ..Default::default() });
    let label = text(theme::cased(if landscape { tr("Quer") } else { tr("Hoch") })).size(12).font(if on { theme::label_font() } else { theme::meta_font() }).color(fg).wrapping(Wrapping::None);
    button(row![page, label].spacing(7).align_y(Alignment::Center))
        .padding([7, 10])
        .on_press_maybe(m)
        .style(move |t, st| {
            let mut b = ui::item_style(false)(t, st);
            let bg = if on { p().text } else if s().fill == Fill::Tonal { ui::tonal() } else { p().surface_2 };
            b.background = Some(match st {
                button::Status::Hovered | button::Status::Pressed if !on => mix(bg, alpha(p().text, 0.08)),
                _ => bg,
            }
            .into());
            b.border = Border { radius: s().button.min(10.0).into(), ..Border::default() };
            b
        })
        .into()
}

// --- Neuigkeiten ---------------------------------------------------------------------------------

/// One version's changes: its number, date, a title (the German entries have one) and the items.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub version: String,
    pub date: String,
    pub title: String,
    pub items: Vec<String>,
}

/// The Android app's German changelog (Changelog.kt, the same the tablet shows).
const CHANGELOG_DE: &str = include_str!("../../../android/src/main/java/dev/n0bridge/n0te/Changelog.kt");
/// The suite's changelog (the GitHub releases' notes), in English.
const CHANGELOG_EN: &str = include_str!("../../../CHANGELOG.md");

/// The changes in the app's language, newest first.
pub fn changes() -> &'static [Change] {
    static DE: std::sync::LazyLock<Vec<Change>> = std::sync::LazyLock::new(|| changes_de(CHANGELOG_DE));
    static EN: std::sync::LazyLock<Vec<Change>> = std::sync::LazyLock::new(|| changes_en(CHANGELOG_EN));
    if crate::i18n::lang() == crate::i18n::Lang::En { &EN } else { &DE }
}

/// The entries of Changelog.kt: `Entry("0.37.1", "30. Nov. 2026", "Title", listOf("item", …))`.
pub fn changes_de(src: &str) -> Vec<Change> {
    /// The Kotlin string starting just after its opening quote, and the rest after its end.
    fn string(s: &str) -> Option<(String, &str)> {
        let mut out = String::new();
        let mut chars = s.char_indices();
        while let Some((i, c)) = chars.next() {
            match c {
                '"' => return Some((out, &s[i + 1..])),
                '\\' => match chars.next()?.1 {
                    'n' => out.push('\n'),
                    c => out.push(c),
                },
                c => out.push(c),
            }
        }
        None
    }
    let mut out = Vec::new();
    let mut rest = src;
    while let Some(at) = rest.find("Entry(\"") {
        rest = &rest[at + 7..];
        let mut fields = Vec::new();
        let mut r = rest;
        for _ in 0..3 {
            let Some((f, after)) = string(r) else { return out };
            fields.push(f);
            r = after.trim_start().trim_start_matches(',').trim_start();
            r = r.strip_prefix('"').unwrap_or(r);
        }
        // The items: strings up to the list's closing parenthesis.
        let Some(list) = r.strip_prefix("listOf(") else { continue };
        let mut items = Vec::new();
        let mut l = list.trim_start();
        while let Some(after) = l.strip_prefix('"') {
            let Some((item, after)) = string(after) else { break };
            items.push(item);
            l = after.trim_start().trim_start_matches(',').trim_start();
        }
        rest = l;
        let mut f = fields.into_iter();
        out.push(Change { version: f.next().unwrap_or_default(), date: f.next().unwrap_or_default(), title: f.next().unwrap_or_default(), items });
    }
    out
}

/// The versions of CHANGELOG.md: `## [0.37.1] - 2026-11-30`, then `- ` items (continued on
/// indented lines); links and code marks become plain text.
pub fn changes_en(src: &str) -> Vec<Change> {
    fn plain(s: &str) -> String {
        let mut out = String::new();
        let mut rest = s;
        while let Some(open) = rest.find('[') {
            out.push_str(&rest[..open]);
            let after = &rest[open + 1..];
            match after.find("](").and_then(|close| after[close..].find(')').map(|end| (close, close + end))) {
                Some((close, end)) => {
                    out.push_str(&after[..close]);
                    rest = &after[end + 1..];
                }
                None => {
                    out.push('[');
                    rest = after;
                }
            }
        }
        out.push_str(rest);
        out.replace('`', "")
    }
    let mut out: Vec<Change> = Vec::new();
    for line in src.lines() {
        if let Some(head) = line.strip_prefix("## [") {
            let (version, date) = head.split_once(']').map(|(v, d)| (v.to_string(), d.trim().trim_start_matches('-').trim().to_string())).unwrap_or_default();
            out.push(Change { version, date, title: String::new(), items: Vec::new() });
            continue;
        }
        let Some(c) = out.last_mut() else { continue };
        if let Some(item) = line.strip_prefix("- ") {
            c.items.push(plain(item.trim()));
        } else if line.starts_with("  ") && !line.trim().is_empty() {
            if let Some(last) = c.items.last_mut() {
                last.push(' ');
                last.push_str(&plain(line.trim()));
            }
        }
    }
    out
}

/// One change: a small accent dot, then the text (ChangeItem).
fn change_item<'a>(t: &str) -> Element<'a, Message> {
    row![container(dot(6.0, p().accent)).padding(Padding { top: 7.0, ..Padding::ZERO }), text(t.to_string()).size(14).line_height(LineHeight::Absolute(20.0.into())).color(p().text).width(Length::Fill)].spacing(12).align_y(Alignment::Start).into()
}

fn news<'a>() -> Vec<Element<'a, Message>> {
    changes()
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let head = if i == 0 { trf("Version {} · {} · neueste", &[&c.version, &c.date]) } else { trf("Version {} · {}", &[&c.version, &c.date]) };
            let mut col = column![].spacing(8);
            if !c.title.is_empty() {
                col = col.push(heading(&c.title, 19.0));
            }
            for item in &c.items {
                col = col.push(change_item(item));
            }
            card(&head, None, container(col).padding([8, 16]))
        })
        .collect()
}

// --- Design (DesignPicker.kt) ---------------------------------------------------------------------

/// Einstellungen › Design: the classics, the special ones, your own (copy, delete). The
/// decorations are rows of their own, making your own design a piece of its own ([`own_design`]).
fn designs(app: &App) -> Element<'_, Message> {
    let _ = app;
    let all = theme::builtins();
    let classics = theme::classics().min(all.len());
    let worlds = (classics + n0te_core::design::WORLDS).min(all.len());
    let cards = |list: &[&'static Palette]| list.iter().map(|t| style_card(t, false, true, false)).collect::<Vec<_>>();
    let mut col = column![group(tr("Klassisch"), cards(&all[..classics])), group(tr("Welten"), cards(&all[classics..worlds])), group(tr("Besonders"), cards(&all[worlds..]))].spacing(20);
    let imported = theme::imported();
    if !imported.is_empty() {
        col = col.push(group(tr("Eigene"), imported.into_iter().map(|t| style_card(t, false, true, true)).collect()));
    }
    // A design with a picture behind it: the person's own, kept on this device.
    if theme::look().backdrop.as_ref().is_some_and(|b| b.kind == n0te_core::look::BackdropKind::Picture) {
        let has = crate::looks::picture_path(&theme::p().id).is_file();
        let mut r = row![ui::btn(tr("Eigenes Bild wählen"), BtnKind::Secondary).on_press(Message::BackdropPick)].spacing(8);
        if has {
            r = r.push(ui::btn(tr("Bild entfernen"), BtnKind::Quiet).on_press(Message::BackdropRemove));
        }
        col = col.push(r);
    }
    col.into()
}

/// Every design's id and name, for the folders' and the night's choice.
fn all_designs() -> Vec<DesignName> {
    theme::all().into_iter().map(|t| DesignName { id: t.id.clone(), name: t.title().to_string() }).collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DesignName {
    id: String,
    name: String,
}

impl std::fmt::Display for DesignName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

fn design_list<'a>(now: &str, mut list: Vec<DesignName>, none: Option<&str>, pick: impl Fn(String) -> Message + 'a) -> Element<'a, Message> {
    if let Some(none) = none {
        list.insert(0, DesignName { id: String::new(), name: none.to_string() });
    }
    let selected = list.iter().find(|d| d.id == now).cloned();
    iced::widget::pick_list(list, selected, move |d: DesignName| pick(d.id))
        .padding([8, 12])
        .text_size(13)
        .width(190)
        .into()
}

/// "Ordner und ihre Designs": every folder, its design (or the one above's).
fn folder_designs(app: &App) -> Element<'_, Message> {
    let rules = n0te_core::design_pick::parse_folders(&app.settings.folder_rules);
    let folders = crate::shelf::folder_rows(app.entries.iter().map(|e| e.folder.as_str()), app.shelf.empty.iter().map(String::as_str));
    if folders.is_empty() {
        return rows::boxed(text(tr("Noch keine Ordner. Lege in der Bibliothek einen an.")).size(13).color(p().muted));
    }
    let mut col = column![].spacing(8);
    for f in folders {
        let now = rules.iter().find(|(r, _)| *r == f.path).map_or("", |(_, d)| d.as_str()).to_string();
        let path = f.path.clone();
        let list = design_list(&now, all_designs(), Some(tr("Wie überall")), move |d| Message::FolderDesign(path.clone(), d));
        col = col.push(row![Space::new().width(f.depth as f32 * 18.0), ui::glyph(Glyph::Folder, p().muted, 18.0), text(f.name).size(14).color(p().text).width(Length::Fill), list].spacing(10).align_y(Alignment::Center));
    }
    rows::boxed(col)
}

/// "Eigenes Design": an AI writes it, from the clipboard or a file dragged in.
fn own_design<'a>() -> Element<'a, Message> {
    let own = column![
        text(tr("Eigenes Design")).font(theme::title_font()).size(17).color(p().text),
        text(tr("Beschreib einer KI (ChatGPT, Claude, Gemini …), wie n0te aussehen soll. Sie schreibt eine kleine Design-Datei, die du hier einfügst oder ins Fenster ziehst. Funktioniert auch auf dem Tablet.")).size(13).line_height(LineHeight::Absolute(18.0.into())).color(p().muted),
        row![ui::btn(tr("Mit KI gestalten"), BtnKind::Primary).on_press(msg(Msg::Ai(true))), ui::btn(tr("Aus Zwischenablage"), BtnKind::Secondary).on_press(Message::DesignPaste)].spacing(8),
    ]
    .spacing(10);
    container(own).padding(18).width(Length::Fill).style(rows::card_style).into()
}

/// A caption, then its designs three to a row.
fn group<'a>(title: &str, cards: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    column![container(caption(title)).padding(Padding { left: 4.0, ..Padding::ZERO }), Row::with_children(cards).spacing(12).wrap().vertical_spacing(12)].spacing(8).into()
}

/// How tall a design card is (all the same, whatever they say): miniature, name, two lines
/// about it, who made it, the actions.
pub const CARD_H: f32 = 10.0 + 86.0 + 28.0 + 30.0 + 15.0 + 30.0 + 10.0;

/// A design as a card (StyleCard): its miniature, name (the red dot when it is the one in use),
/// two lines about it, who made it, and "Teilen" (every design; an imported one can be copied
/// out and deleted too). Every card is as big as the others: the rows are there when empty.
/// `wide`: the big one in the import preview (as tall as it needs).
pub fn style_card(t: &'static Palette, wide: bool, pick: bool, own: bool) -> Element<'static, Message> {
    let on = theme::p().id == t.id;
    let mut name = row![text(t.title().to_string()).font(theme::title_font()).size(15).color(p().text).wrapping(Wrapping::None).width(Length::Fill)].align_y(Alignment::Center);
    if on {
        name = name.push(dot(8.0, p().accent));
    }
    let mut col = column![miniature(t, if wide { 150.0 } else { 86.0 }), container(name).height(28).padding(Padding { top: 8.0, ..Padding::ZERO })];
    let about = text(t.about().to_string()).size(12).line_height(LineHeight::Absolute(15.0.into())).color(p().muted);
    let by = text(if t.author.is_empty() { String::new() } else { trf("von {}", &[&t.author]) }).size(11).color(p().muted).wrapping(Wrapping::None);
    if wide {
        col = col.push(about).push(by);
    } else {
        // Two lines about it at most (the rest is cut), one for who made it: always there.
        col = col.push(container(about).height(30).clip(true)).push(container(by).height(15).clip(true));
    }
    if !wide {
        let mut actions = row![card_action(tr("Teilen"), p().text, Message::DesignShare(t.id.clone()))].spacing(14).align_y(Alignment::Center);
        if own {
            actions = actions.push(card_action(tr("Kopieren"), p().text, Message::DesignCopy(t.id.clone()))).push(card_action(tr("Löschen"), p().accent, Message::DesignDelete(Some(t.id.clone()))));
        }
        col = col.push(container(actions).height(30).align_y(Alignment::Center));
    }
    let id: &'static str = t.id.as_str();
    button(col)
        .padding(10)
        .width(if wide { Length::Fill } else { Length::Fixed(210.0) })
        .height(if wide { Length::Shrink } else { Length::Fixed(CARD_H) })
        .on_press_maybe((pick && !on).then_some(Message::SetTheme(id)))
        .style(move |th: &Theme, st| {
            // A card that can't be picked (the one in use, the preview) stays as it is.
            let st = if st == button::Status::Disabled { button::Status::Active } else { st };
            theme::option(on)(th, st)
        })
        .into()
}

/// A small action on a card ("Kopieren", "Löschen"): just the word in the design's label voice.
fn card_action<'a>(label: &str, color: Color, m: Message) -> Element<'a, Message> {
    button(text(theme::cased(label)).size(12).font(theme::label_font()).color(color).wrapping(Wrapping::None))
        .padding([4, 2])
        .on_press(m)
        .style(|t, st| {
            let mut b = ui::item_style(false)(t, st);
            b.border.radius = 6.0.into();
            b
        })
        .into()
}

/// A design in small, in its own colours whatever design n0te is in (DesignMiniature): its
/// chrome and decorations (held still), a bar of its surface with its accent, the heading face,
/// a primary and a secondary button in its shapes, a sheet of its paper. A design that says how
/// its square looks (`preview`) shows that: its ground, its pattern, its mark in place of "Aa".
pub fn miniature(t: &'static Palette, height: f32) -> Element<'static, Message> {
    let preview = t.preview.as_ref();
    let ground = preview.and_then(|v| v.background).map(theme_rgb).unwrap_or(t.chrome);
    let ink = preview.and_then(|v| v.accent).map(theme_rgb).unwrap_or(t.accent);
    let mark = preview.map(|v| v.mark.clone()).filter(|m| !m.is_empty());
    let pattern = preview.and_then(|v| v.pattern);
    let st = t.style;
    let (face, size, word) = match st.heading {
        Heading::Dot => (theme::DOT, 28.0, "aa"),
        Heading::Mono => (theme::MONO_BOLD, 24.0, "Aa"),
        Heading::Sans => (theme::SANS_BOLD, 24.0, "Aa"),
        Heading::Serif => (theme::SERIF_MEDIUM, 24.0, "Aa"),
    };
    let r = st.button.min(7.0);
    let primary = container(Space::new()).width(34).height(12).style(move |_| container::Style { background: Some(t.accent.into()), border: Border { radius: r.into(), ..Border::default() }, ..Default::default() });
    let secondary = container(Space::new()).width(28).height(12).style(move |_| {
        let (bg, line) = match st.fill {
            Fill::Outline => (Color::TRANSPARENT, t.border),
            Fill::Tonal => (if t.dark { alpha(t.accent, 0.22) } else { t.surface_2 }, Color::TRANSPARENT),
            Fill::Rule => (Color::TRANSPARENT, alpha(t.text, 0.6)),
        };
        container::Style { background: Some(bg.into()), border: Border { radius: r.into(), width: if line.a > 0.0 { 1.0 } else { 0.0 }, color: line }, ..Default::default() }
    });
    let sheet = container(Space::new()).width(34).height(46).style(move |_| container::Style { background: Some(t.paper.into()), border: Border { radius: st.card.min(3.0).into(), ..Border::default() }, ..Default::default() });
    let headline: Element<'static, Message> = match mark {
        Some(m) => text(m).size(26).color(ink).wrapping(Wrapping::None).into(),
        None => text(word).font(face).size(size).color(t.text).into(),
    };
    let face_row = row![column![headline, row![primary, secondary].spacing(5)].spacing(8).width(Length::Fill), sheet].align_y(Alignment::Center);
    // A bar of its surface along the top: three muted dots and an accent dot (its chrome).
    let r2 = st.button.min(4.0);
    let bar = container(row![dot(4.0, t.muted), dot(4.0, t.muted), dot(4.0, t.muted), Space::new().width(Length::Fill), dot(5.0, t.accent)].spacing(3).align_y(Alignment::Center))
        .padding([0, 7])
        .height(11)
        .width(Length::Fill)
        .align_y(Alignment::Center)
        .style(move |_| container::Style { background: Some(alpha(t.surface, 0.92).into()), border: Border { radius: r2.into(), ..Border::default() }, ..Default::default() });
    let body = column![container(bar).padding(Padding { top: 6.0, left: 8.0, right: 8.0, bottom: 0.0 }), container(face_row).padding(Padding { top: 2.0, left: 12.0, right: 12.0, bottom: 8.0 }).height(Length::Fill).align_y(Alignment::Center)];
    let mut layers = Stack::new().push(body).push_under(crate::decor::still(t));
    if let Some(pt) = pattern {
        layers = layers.push_under(iced::widget::canvas(PatternSquare { pattern: pt, color: alpha(ink, 0.22) }).width(Length::Fill).height(Length::Fill));
    }
    container(layers)
        .width(Length::Fill)
        .height(height)
        .clip(true)
        .style(move |_| container::Style { background: Some(ground.into()), border: Border { radius: st.card.min(10.0).into(), width: 1.0, color: t.border }, ..Default::default() })
        .into()
}

fn theme_rgb(v: u32) -> Color {
    Color::from_rgb8((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// A design's pattern behind its card square ([`n0te_core::design::Pattern`]).
struct PatternSquare {
    pattern: n0te_core::design::Pattern,
    color: Color,
}

impl<M> iced::widget::canvas::Program<M> for PatternSquare {
    type State = ();
    fn draw(&self, _: &(), renderer: &iced::Renderer, _: &Theme, bounds: iced::Rectangle, _: iced::mouse::Cursor) -> Vec<iced::widget::canvas::Geometry> {
        use iced::widget::canvas::{Frame, Path, Stroke};
        use n0te_core::design::Pattern as P;
        let mut f = Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        let step = 12.0;
        let line = Stroke::default().with_color(self.color).with_width(1.0);
        match self.pattern {
            P::Dots => {
                let mut y = step / 2.0;
                while y < h {
                    let mut x = step / 2.0;
                    while x < w {
                        f.fill(&Path::circle(iced::Point::new(x, y), 1.4), self.color);
                        x += step;
                    }
                    y += step;
                }
            }
            P::Grid | P::Lines => {
                let mut y = step;
                while y < h {
                    f.stroke(&Path::line(iced::Point::new(0.0, y), iced::Point::new(w, y)), line);
                    y += step;
                }
                if self.pattern == P::Grid {
                    let mut x = step;
                    while x < w {
                        f.stroke(&Path::line(iced::Point::new(x, 0.0), iced::Point::new(x, h)), line);
                        x += step;
                    }
                }
            }
            P::Stripes => {
                let mut x = -h;
                while x < w {
                    f.stroke(&Path::line(iced::Point::new(x, h), iced::Point::new(x + h, 0.0)), Stroke { width: 3.0, ..line });
                    x += step;
                }
            }
            P::Waves => {
                let mut y = step;
                while y < h + step {
                    let wave = Path::new(|b| {
                        b.move_to(iced::Point::new(0.0, y));
                        let mut x = 0.0;
                        while x <= w {
                            b.line_to(iced::Point::new(x, y + 3.0 * (x / 8.0).sin()));
                            x += 2.0;
                        }
                    });
                    f.stroke(&wave, line);
                    y += step;
                }
            }
            P::Checks => {
                let mut j = 0;
                let mut y = 0.0;
                while y < h {
                    let mut x = if j % 2 == 0 { 0.0 } else { step };
                    while x < w {
                        f.fill(&Path::rectangle(iced::Point::new(x, y), iced::Size::new(step, step)), self.color);
                        x += 2.0 * step;
                    }
                    y += step;
                    j += 1;
                }
            }
        }
        vec![f.into_geometry()]
    }
}

/// One step of "Mit KI gestalten": its number in an accent circle, the text, maybe buttons.
fn step<'a>(n: u8, what: &str, extra: Option<Element<'a, Message>>) -> Element<'a, Message> {
    let badge = container(text(n.to_string()).size(13).font(theme::SANS_BOLD).color(p().on_accent)).center(26).style(|_| container::Style { background: Some(p().accent.into()), border: Border { radius: 13.0.into(), ..Border::default() }, ..Default::default() });
    let mut words = column![text(what.to_string()).size(14).line_height(LineHeight::Absolute(20.0.into())).color(p().text)].spacing(8).width(Length::Fill);
    if let Some(e) = extra {
        words = words.push(e);
    }
    row![badge, words].spacing(12).align_y(Alignment::Start).into()
}

/// The buttons at a dialog's foot: quiet ones left, the rest right.
fn foot<'a>(left: Element<'a, Message>, right: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let mut r = row![left, Space::new().width(Length::Fill)].spacing(8).align_y(Alignment::Center);
    for b in right {
        r = r.push(b);
    }
    container(r).padding(Padding { top: 4.0, ..Padding::ZERO }).into()
}

/// "Mit KI gestalten": copy the instructions, ask an AI, paste its answer.
fn ai_dialog<'a>() -> Element<'a, Message> {
    let steps = column![
        step(1, tr("Kopiere die Anleitung für die KI. Sie erklärt das Format und enthält ein Beispiel."), Some(ui::btn(tr("Anleitung kopieren"), BtnKind::Secondary).on_press(Message::DesignPrompt).into())),
        step(2, tr("Füge sie in einen KI-Chat ein und schreib in die Zeile „Mein Wunsch“, wie n0te aussehen soll: „gemütlich wie eine Bibliothek bei Nacht“, „meine Schulfarben Blau und Gold“ …"), None),
        step(3, tr("Kopiere die Antwort der KI und füge sie hier ein (oder zieh ihre Datei ins Fenster). Passt etwas noch nicht, zeigt n0te, was die KI ändern soll."), None),
    ]
    .spacing(14);
    ui::dialog(
        560.0,
        column![
            caption(tr("Eigenes Design")),
            heading(tr("Mit KI gestalten"), 24.0),
            scrollable(steps).height(Length::Shrink),
            foot(ui::btn(tr("Schließen"), BtnKind::Quiet).on_press(msg(Msg::Ai(false))).into(), vec![ui::btn(tr("Antwort einfügen"), BtnKind::Primary).on_press(msg(Msg::AiPaste)).into()]),
        ]
        .spacing(14),
    )
}

/// A design read for import: its preview with "apply" / "save", or what is wrong with it (to
/// hand back to the AI).
fn read_dialog(read: &DesignRead) -> Element<'_, Message> {
    let content = match read {
        DesignRead::Ok { warnings, preview, .. } => {
            let mut list = column![style_card(*preview, true, false, false)].spacing(10);
            if !warnings.is_empty() {
                list = list.push(container(caption(tr("Angepasst"))).padding(Padding { top: 4.0, ..Padding::ZERO }));
                for w in warnings {
                    list = list.push(change_item(w));
                }
            }
            column![
                caption(tr("Neues Design")),
                scrollable(list).height(Length::Shrink),
                foot(
                    ui::btn(tr("Abbrechen"), BtnKind::Quiet).on_press(Message::DesignDiscard).into(),
                    vec![ui::btn(tr("Nur speichern"), BtnKind::Secondary).on_press(Message::DesignSave(false)).into(), ui::btn(tr("Übernehmen"), BtnKind::Primary).on_press(Message::DesignSave(true)).into()],
                ),
            ]
            .spacing(12)
        }
        DesignRead::Bad { errors } => {
            let mut list = column![text(tr("Gib der KI diese Liste, sie bessert das Design aus. Dann die neue Antwort wieder einfügen.")).size(14).color(p().muted)].spacing(8);
            for e in errors {
                list = list.push(change_item(e));
            }
            let report = format!("{}\n{}", tr("n0te kann das Design so nicht importieren. Bitte korrigiere es und antworte wieder nur mit dem JSON:"), errors.iter().map(|e| format!("- {e}")).collect::<Vec<_>>().join("\n"));
            column![
                caption(tr("Import")),
                heading(tr("Das Design passt noch nicht"), 24.0),
                scrollable(list).height(Length::Shrink),
                foot(ui::btn(tr("Schließen"), BtnKind::Quiet).on_press(Message::DesignDiscard).into(), vec![ui::btn(tr("Fehler kopieren"), BtnKind::Primary).on_press(Message::CopyText(report)).into()]),
            ]
            .spacing(12)
        }
    };
    ui::dialog(560.0, content)
}

/// Deleting an imported design: asks first.
fn confirm_delete<'a>(t: &'static Palette) -> Element<'a, Message> {
    ui::dialog(
        440.0,
        column![
            heading(&trf("„{}“ löschen?", &[&t.title()]), 22.0),
            text(tr("Das Design verschwindet von diesem Gerät. Die Datei, aus der es kam, bleibt.")).size(14).line_height(LineHeight::Absolute(20.0.into())).color(p().muted),
            foot(ui::btn(tr("Abbrechen"), BtnKind::Quiet).on_press(Message::DesignDelete(None)).into(), vec![ui::btn(tr("Löschen"), BtnKind::Danger).on_press(Message::DesignDeleteConfirmed(t.id.clone())).into()]),
        ]
        .spacing(12),
    )
}

/// A side panel's button with a long label: it wraps (a design's wide face would cut it off).
fn wide_btn<'a, M: Clone + 'a>(label: &str, kind: BtnKind) -> iced::widget::button::Button<'a, M> {
    iced::widget::button(theme::btn(label).wrapping(iced::widget::text::Wrapping::Word)).padding(theme::pad()).style(ui::btn_style(kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_changelogs_read() {
        let de = changes_de(CHANGELOG_DE);
        assert!(de.len() > 10, "the Android app's entries: {}", de.len());
        let first = &de[0];
        assert!(first.version.split('.').count() >= 3 && !first.date.is_empty() && !first.title.is_empty() && !first.items.is_empty(), "{first:?}");
        assert!(de.iter().all(|c| !c.items.is_empty()), "every version lists its changes");
        let en = changes_en(CHANGELOG_EN);
        assert!(en.len() > 5, "CHANGELOG.md's versions: {}", en.len());
        assert!(!en[0].items.is_empty() && en[0].items.iter().all(|i| !i.contains("](")), "{:?}", en[0]);
    }

    #[test]
    fn a_kotlin_entry_and_a_markdown_version() {
        let kt = r#"val all = listOf(
            Entry("1.2.3", "1. Jan. 2027", "Ein \"Titel\"", listOf(
                "Erstens, mit Komma",
                "Zweitens",
            )),
            Entry("1.2.2", "31. Dez. 2026", "Alt", listOf("Nur eins")),
        )"#;
        let de = changes_de(kt);
        assert_eq!(de.len(), 2);
        assert_eq!((de[0].version.as_str(), de[0].date.as_str(), de[0].title.as_str()), ("1.2.3", "1. Jan. 2027", "Ein \"Titel\""));
        assert_eq!(de[0].items, vec!["Erstens, mit Komma".to_string(), "Zweitens".into()]);
        assert_eq!(de[1].items, vec!["Nur eins".to_string()]);
        let md = "# Changelog\n\nIntro [README](README.md).\n\n## [1.2.3] - 2027-01-01\n\n### Added\n\n- One [link](x.md) and `code`\n  goes on here.\n- Two\n\n## [1.2.2] - 2026-12-31\n\n- Old\n";
        let en = changes_en(md);
        assert_eq!(en.len(), 2);
        assert_eq!((en[0].version.as_str(), en[0].date.as_str()), ("1.2.3", "2027-01-01"));
        assert_eq!(en[0].items, vec!["One link and code goes on here.".to_string(), "Two".into()]);
        assert_eq!(en[1].items, vec!["Old".to_string()]);
    }

    #[test]
    fn the_areas_follow_the_program() {
        let all = sections();
        assert_eq!(all.first(), Some(&Area::Start));
        assert_eq!(all.last(), Some(&Area::About));
        assert!(all.contains(&Area::Browser) && all.contains(&Area::Pen), "the laptop has the laser pointer under Stift");
        assert_eq!(Page::default().section, Area::Start);
    }

    #[test]
    fn the_time_zone_is_whole_minutes_within_a_day() {
        let off = utc_offset_min();
        assert!((-14 * 60..=14 * 60).contains(&off), "{off}");
    }
}
