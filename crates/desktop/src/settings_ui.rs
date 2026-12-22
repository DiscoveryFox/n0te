//! SETTINGS as a screen of its own, like the Android app's (SettingsActivity.kt): a head with
//! the back arrow and the heading, the sections on the left (NavItem: the open one on the
//! surface with a red dot), the open section's groups on the right (Card: a caption, a line
//! under it, the group with switches, sliders and choices). The design section is
//! DesignPicker.kt: every design as a card, three to a row, the decorations, making your own
//! with an AI, and its dialogs. n0te Laptop and n0te Tablet keep their own settings in the
//! section where they fit (the touchpad under "Eingabe", the language in a section of its own).
//!
//! [`view`] takes the screen instead of the library or the notebook while `App::show_settings`
//! is on, so leaving goes back to whatever was on screen; [`update`] runs [`Msg`], [`escape`]
//! closes the topmost dialog, then the settings.

use iced::widget::text::{LineHeight, Wrapping};
use iced::widget::{Column, Row, Space, Stack, button, column, container, row, scrollable, slider, stack, text, text_input};
use iced::{Alignment, Border, Color, Element, Length, Padding, Task, Theme};
use n0te_core::format;
use n0te_core::notebook::Background;

use crate::app::{App, DesignRead, Message};
use crate::i18n::{tr, trc, trf};
use crate::theme::{self, Fill, Heading, Label, Palette, alpha, p, s};
use crate::ui::{self, Glyph, Kind};

/// The sections, in the order of the list on the left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Section {
    #[default]
    Design,
    /// Pairing and sync with the other device ("Tablet" in n0te Laptop, "Laptop" in n0te Tablet).
    Devices,
    /// Sync and backups in the user's cloud (Google Drive, OneDrive, iCloud Drive / a folder).
    Cloud,
    /// The touchpad; n0te Tablet: the pen and fingers too.
    Input,
    Pages,
    Paper,
    Text,
    /// "Leiste anpassen" (bar_editor.rs).
    Toolbar,
    /// The web pane: search engine, start page, links, dark pages, tabs, data (pkg B).
    Browser,
    /// Desktop only (Android follows the system).
    Language,
    /// Windows only (the updater).
    Updates,
    Diagnose,
    News,
    About,
}

impl Section {
    /// The section's name in the list (and its first group's caption).
    pub fn label(self) -> &'static str {
        let tablet = crate::mode() == crate::Mode::Tablet;
        match self {
            Section::Design => tr("Design"),
            Section::Devices if tablet => tr("Laptop"),
            Section::Devices => tr("Tablet"),
            Section::Cloud => tr("Cloud & Backup"),
            Section::Input if tablet => tr("Stift & Eingabe"),
            Section::Input => tr("Eingabe"),
            Section::Pages => tr("Seiten & Ansicht"),
            Section::Paper => tr("Papier"),
            Section::Text => tr("Text & Formeln"),
            Section::Toolbar => tr("Werkzeugleiste"),
            Section::Browser => "Browser",
            Section::Language => tr("Sprache"),
            Section::Updates => tr("Updates"),
            Section::Diagnose => tr("Diagnose"),
            Section::News => tr("Neuigkeiten"),
            Section::About => tr("Über n0te"),
        }
    }
}

/// The sections this program shows.
pub fn sections() -> Vec<Section> {
    use Section::*;
    let mut v = vec![Design, Devices, Cloud, Input, Pages, Paper, Text, Toolbar, Browser, Language];
    if crate::updater::supported() {
        v.push(Updates);
    }
    v.extend([Diagnose, News, About]);
    v
}

/// What the settings screen keeps: the open section (it stays when the settings close and open
/// again, as on Android) and whether "Mit KI gestalten" is open.
#[derive(Debug, Default)]
pub struct Page {
    pub section: Section,
    pub ai: bool,
    /// Browser: the start page being typed ("Eigene Adresse" chosen; None: the one kept shows).
    pub web_home: Option<String>,
    /// Browser: what is asked before it goes ("Verlauf löschen?", "Cookies … löschen?").
    pub web_clear: Option<WebClear>,
    /// Browser: the group shown (0.51.1: Allgemein, Notizen & Lesen, Datenschutz, Videos, Geräte).
    pub browser_group: u8,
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

/// The settings screen's own messages (the settings themselves use the app's messages).
#[derive(Debug, Clone)]
pub enum Msg {
    /// Open a section (the list scrolls back to the top).
    Section(Section),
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
    /// Einstellungen › Browser: which group shows (0.51.1).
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

/// The scrolling column of the open section.
pub fn content_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-settings")
}

fn save(app: &App) {
    if app.persist_settings {
        app.settings.save();
    }
}

fn close(app: &mut App) {
    app.show_settings = false;
    app.settings_page.ai = false;
    app.settings_page.web_home = None;
    app.settings_page.web_clear = None;
    app.size_text = None;
}

pub fn update(app: &mut App, m: Msg) -> Task<Message> {
    match m {
        Msg::Section(sec) => {
            app.settings_page.section = sec;
            app.size_text = None;
            // The pen test belongs to its section (its pad's place goes with the scrolling).
            app.tablet.pen_test = None;
            let top = iced::widget::operation::snap_to(content_id(), iced::widget::operation::RelativeOffset::START);
            return match sec {
                Section::Cloud => Task::batch([top, crate::cloud_ui::refresh()]),
                Section::Diagnose => Task::batch([top, Task::done(Message::Cloud(crate::cloud_ui::Msg::DiagRefresh))]),
                _ => top,
            };
        }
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
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
            if n0te_core::quick::unpin(&mut app.settings.web_quick, &key) {
                app.settings.web_ledger.unpinned(&key, now);
                app.browse.dirty = true;
            }
        }
        // pkg2 Q
        Msg::BrowserGroup(g) => app.settings_page.browser_group = g.min(4),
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
                    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
                    app.settings.web_ledger.cleared_history(now);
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

/// Esc: the design read for import goes, else the delete question, else the AI dialog, else the
/// settings close.
pub fn escape(app: &mut App) -> Task<Message> {
    if app.design_read.is_some() {
        app.design_read = None;
    } else if app.design_deleting.is_some() {
        app.design_deleting = None;
    } else if app.settings_page.ai {
        app.settings_page.ai = false;
    } else if app.settings_page.web_clear.is_some() {
        app.settings_page.web_clear = None;
    } else {
        close(app);
    }
    Task::none()
}

fn msg(m: Msg) -> Message {
    Message::SettingsUi(m)
}

// --- the screen ----------------------------------------------------------------------------------

/// The settings screen, with its dialog (a design read for import, the delete question, "Mit KI
/// gestalten") and what the app last said.
pub fn view(app: &App) -> Element<'_, Message> {
    let open = app.settings_page.section;
    let back = button(container(ui::glyph(Glyph::Back, p().text, 22.0)).center(44)).width(44).height(44).padding(0).on_press(msg(Msg::Close)).style(|t, st| {
        let mut b = ui::item_style(false)(t, st);
        b.border.radius = 22.0.into();
        b
    });
    let head = row![back, container(heading(tr("Einstellungen"), 26.0)).padding(Padding { left: 10.0, ..Padding::ZERO })].align_y(Alignment::Center).padding([14, 20]);
    let nav = Column::with_children(sections().into_iter().map(|sec| nav_item(sec.label(), sec == open, msg(Msg::Section(sec))))).spacing(4).padding(Padding { top: 6.0, right: 8.0, bottom: 16.0, left: 16.0 });
    let nav = scrollable(nav).direction(thin()).width(250).height(Length::Fill).style(scroll_style);
    // A narrow window (snapped to half the screen): the sections flow above, the content gets
    // the whole width.
    let narrow = app.window.width < NARROW_SETTINGS;
    let body = Column::with_children(section(app, open)).spacing(22).padding(Padding { top: 6.0, right: if narrow { 16.0 } else { 32.0 }, bottom: 32.0, left: if narrow { 16.0 } else { 20.0 } }).width(Length::Fill);
    // (Where it is scrolled to: the pen test's pad is where the pen writes, in the window.)
    let content = scrollable(body).id(content_id()).direction(thin()).width(Length::Fill).height(Length::Fill).style(scroll_style).on_scroll(|v| Message::Tablet(crate::tablet::Msg::PenTestScroll(v.absolute_offset().y, v.bounds())));
    let main: Element<'_, Message> = if narrow {
        let chips = row(sections().into_iter().map(|sec| ui::small_choice(sec.label(), sec == open).on_press(msg(Msg::Section(sec))).into())).spacing(6).wrap().vertical_spacing(6);
        column![container(chips).padding(Padding { top: 0.0, right: 16.0, bottom: 10.0, left: 16.0 }), content].height(Length::Fill).into()
    } else {
        row![nav, content].height(Length::Fill).into()
    };
    let mut screen: Element<'_, Message> = container(column![head, main]).width(Length::Fill).height(Length::Fill).style(theme::chrome).into();
    if let Some(said) = &app.status {
        screen = stack![screen, container(toast(said)).width(Length::Fill).height(Length::Fill).align_x(Alignment::Center).align_y(Alignment::End).padding(24)].into();
    }
    // 1.0 (pkg M): the hold menu tried on the settings' paper.
    if let Some(layer) = crate::hold::try_layer(app) {
        screen = stack![screen, layer].into();
    }
    match (&app.design_read, &app.design_deleting) {
        (Some(read), _) => ui::modal(screen, read_dialog(read), Message::DesignDiscard),
        (None, Some(id)) => match theme::imported().into_iter().find(|t| &t.id == id) {
            Some(t) => ui::modal(screen, confirm_delete(t), Message::DesignDelete(None)),
            None => screen,
        },
        (None, None) if app.settings_page.ai => ui::modal(screen, ai_dialog(), msg(Msg::Ai(false))),
        (None, None) if app.settings_page.web_clear.is_some() => ui::modal(screen, web_clear_dialog(app.settings_page.web_clear.unwrap_or(WebClear::History)), msg(Msg::WebClear(None))),
        _ => screen,
    }
}

/// Narrower than this the sections go above the content (see [`view`]).
pub const NARROW_SETTINGS: f32 = 720.0;

/// A thin scroll bar, as on Android.
fn thin() -> scrollable::Direction {
    scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(4).scroller_width(4).margin(2))
}

/// The scroll bar shows only while the pointer is over the column (the Android app has none to
/// see; the desktop shows where to drag).
fn scroll_style(t: &Theme, status: scrollable::Status) -> scrollable::Style {
    let mut st = theme::scroll_dark(t, status);
    if matches!(status, scrollable::Status::Active { .. }) {
        st.vertical_rail.scroller.background = Color::TRANSPARENT.into();
    }
    st
}

/// The line height of labels as Android sets them (the fonts' own: Space Mono's lines are
/// taller than iced's default).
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

/// A heading in the design's display face with the face's own line height (Doto's two-line
/// headings sit as close as on Android).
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

/// A section in the list (NavItem): the open one on the surface (framed in the outlined
/// designs, the text colour in the ruled ones) with the red dot; in caps in the mono designs.
fn nav_item<'a>(label: &str, on: bool, m: Message) -> Element<'a, Message> {
    let fill = s().fill;
    let mono = s().label == Label::MonoCaps;
    let fg = if on {
        if fill == Fill::Rule { p().chrome } else { p().text }
    } else {
        p().muted
    };
    let font = match (mono, s().heading == Heading::Serif, on) {
        (true, _, true) => theme::MONO_BOLD,
        (true, _, false) => theme::MONO,
        (false, true, true) => theme::SERIF_MEDIUM,
        (false, true, false) => theme::SERIF,
        (false, false, true) => theme::SANS_BOLD,
        (false, false, false) => theme::SANS,
    };
    let words = text(theme::cased(label)).size(if mono { 12 } else { 15 }).font(font).color(fg).line_height(label_lh()).wrapping(Wrapping::None);
    let lead: Element<'a, Message> = if on && fill != Fill::Rule { row![dot(6.0, p().accent), Space::new().width(10)].align_y(Alignment::Center).into() } else { Space::new().width(16).into() };
    button(row![lead, words].align_y(Alignment::Center)).padding([12, 14]).width(Length::Fill).on_press(m).style(move |t, st| {
        let mut b = ui::item_style(false)(t, st);
        let r = s().button.min(12.0);
        b.border = Border { radius: r.into(), ..Border::default() };
        if on {
            let bg = match s().fill {
                Fill::Tonal => ui::tonal(),
                Fill::Rule => p().text,
                Fill::Outline => p().surface,
            };
            b.background = Some(bg.into());
            if s().fill == Fill::Outline {
                b.border = Border { color: p().border, width: 1.0, radius: r.into() };
            }
        }
        b
    })
    .into()
}

fn dot<'a>(d: f32, c: Color) -> Element<'a, Message> {
    container(Space::new()).width(d).height(d).style(move |_| container::Style { background: Some(c.into()), border: Border { radius: (d / 2.0).into(), ..Border::default() }, ..Default::default() }).into()
}

// --- the building blocks (SettingsActivity's Card, Toggle, SliderRow) -------------------------------

/// A titled group: the caption, a line under it, the group (as wide as 820 px at most).
pub(crate) fn card<'a>(title: &str, sub: Option<&str>, body: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    let body = container(body).padding([8, 0]).width(Length::Fill).style(theme::group);
    titled(title, sub, body.into())
}

/// A titled group without its box (the designs are boxes themselves).
fn titled<'a>(title: &str, sub: Option<&str>, body: Element<'a, Message>) -> Element<'a, Message> {
    let mut col = column![container(caption(title)).padding(Padding { left: 4.0, bottom: 4.0, ..Padding::ZERO })];
    if let Some(sub) = sub {
        col = col.push(container(text(sub.to_string()).size(12).color(p().muted)).padding(Padding { left: 4.0, bottom: 8.0, ..Padding::ZERO }));
    }
    container(col.push(body)).max_width(820).width(Length::Fill).into()
}

/// A setting that is on or off: its name, a line under it, the switch; the whole row toggles.
pub(crate) fn toggle<'a>(title: &str, sub: Option<&str>, value: bool, m: Message) -> Element<'a, Message> {
    let mut words = column![text(title.to_string()).size(15).color(p().text)];
    if let Some(sub) = sub {
        words = words.push(text(sub.to_string()).size(12).color(p().muted));
    }
    button(row![words.width(Length::Fill), ui::switch(value)].spacing(12).align_y(Alignment::Center)).padding([11, 16]).width(Length::Fill).on_press(m).style(ui::item_style(false)).into()
}

/// How far a jump to a page zooms in: the live sample (a screen with the page as the jump leaves
/// it), and the slider from "Aus" to the page's full width.
fn jump_zoom<'a>(want: f32) -> Element<'a, Message> {
    let shown = if want <= 0.0 { tr("Aus: Zoom bleibt").to_string() } else { trf("{} % der ganzen Seite", &[&format!("{:.0}", want * 100.0)]) };
    column![
        container(iced::widget::canvas(JumpSample(want)).width(Length::Fill).height(132)).padding([6, 16]),
        slider_row(tr("Mindestens so groß"), want, 0.0..=1.0, shown, None, |v| msg(Msg::JumpZoom(v))),
    ]
    .into()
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

/// A number on a slider: its name and value above, a line under it.
fn slider_row<'a>(title: &str, value: f32, range: std::ops::RangeInclusive<f32>, shown: String, sub: Option<&str>, on: impl Fn(f32) -> Message + 'a) -> Element<'a, Message> {
    let mut col = column![
        row![text(title.to_string()).size(15).color(p().text).width(Length::Fill), text(shown).size(13).font(theme::meta_font()).color(p().text)].align_y(Alignment::Center),
        container(slider(range, value, on).step(0.5_f32).style(theme::slider_style)).height(40).align_y(Alignment::Center),
    ];
    if let Some(sub) = sub {
        col = col.push(text(sub.to_string()).size(12).color(p().muted));
    }
    container(col).padding([6, 16]).into()
}

/// One of a few choices in a row that wraps (Choice in a FlowRow).
pub(crate) fn choices<'a>(items: Vec<(&str, bool, Message)>) -> Element<'a, Message> {
    let buttons: Vec<Element<'a, Message>> = items.into_iter().map(|(l, on, m)| ui::choice(l, on).on_press(m).into()).collect();
    container(Row::with_children(buttons).spacing(8).wrap().vertical_spacing(8)).padding([8, 16]).into()
}

/// A plain line in a group.
pub(crate) fn note<'a>(t: impl Into<String>) -> Element<'a, Message> {
    text(t.into()).size(12).color(p().muted).into()
}

/// Page points as millimetres ("6 mm", "6,0 mm").
fn mm(pt: f32, places: usize) -> String {
    format!("{} mm", crate::i18n::number(pt * 0.3528, places))
}

// --- the sections ------------------------------------------------------------------------------

fn section(app: &App, sec: Section) -> Vec<Element<'_, Message>> {
    let st = &app.settings;
    match sec {
        Section::Design => vec![titled(tr("Design"), Some(tr("Farben, Formen und Schrift. Exportierte PDFs bleiben weiß.")), designs(app))],
        Section::Devices => vec![card(sec.label(), Some(tr("Sync direkt zwischen Tablet und Laptop, ohne Server und ohne n0bridge.")), devices(app)), card(tr("Namen"), None, crate::me::settings_card(app))],
        Section::Cloud => crate::cloud_ui::view(app),
        Section::Input => {
            let mut v = Vec::new();
            if crate::mode() == crate::Mode::Tablet {
                use crate::tablet::Msg as T;
                let t = &app.tablet;
                v.push(card(
                    tr("Eingabe"),
                    None,
                    column![
                        toggle(tr("Mit dem Finger schreiben"), Some(tr("Für Geräte ohne Stift: ein Finger schreibt wie der Stift, zwei verschieben und zoomen")), t.finger_draws, Message::Tablet(T::FingerDraws(!t.finger_draws))),
                        toggle(
                            tr("Mitwandern beim Schreiben"),
                            Some(tr("Hineingezoomt: den Stift im markierten Streifen rechts absetzen schiebt die Seite weiter; am Seitenrand eine Zeile tiefer (auf Linien und Kästchen)")),
                            t.write_flow,
                            Message::Tablet(T::WriteFlow(!t.write_flow)),
                        ),
                        // The pen's buttons and its eraser end: what each does while used (as on
                        // the tablet; Windows reports button 2 where the pen has a second one).
                        container(
                            column![
                                text(tr("Stifttasten")).size(15).font(theme::title_font()),
                                text(tr("Was die Tasten am Stift und das Radierer-Ende machen, solange sie benutzt werden")).size(12).color(p().muted),
                                text(tr("Stifttaste 1")).size(13).color(p().text),
                                choices(crate::tablet::BARREL.iter().map(|(k, l)| (tr(l), t.barrel == *k, Message::Tablet(T::Barrel(k)))).collect()),
                                text(tr("Stifttaste 2")).size(13).color(p().text),
                                choices(crate::tablet::BARREL.iter().map(|(k, l)| (tr(l), t.barrel2 == *k, Message::Tablet(T::Barrel2(k)))).collect()),
                                text(tr("Radierer-Ende")).size(13).color(p().text),
                                choices(crate::tablet::BARREL.iter().map(|(k, l)| (tr(l), t.eraser_end == *k, Message::Tablet(T::EraserEnd(k)))).collect()),
                            ]
                            .spacing(6)
                        )
                        .padding([10, 16]),
                        toggle(tr("Stift testen"), Some(tr("Eine Fläche zum Schreiben: zeigt Druck, Neigung, Tasten und Radierer-Ende, wie sie ankommen")), t.pen_test.is_some(), Message::Tablet(T::PenTest(t.pen_test.is_none()))),
                        container(crate::tablet::pentest::view(t)).padding([4, 16]),
                    ],
                ));
            }
            v.push(card(
                "Touchpad",
                Some(tr("Zwei Finger verschieben, auseinander und zusammen zoomt.")),
                toggle(tr("Schwung"), Some(tr("Die Seiten gleiten nach dem Wischen weiter, mit Finger, Maus oder Touchpad; ein Tipp hält sie an")), st.momentum, Message::Momentum(!st.momentum)),
            ));
            v.push(card(tr("Laserpointer"), Some(tr("Deine anderen Geräte und Gäste sehen ihn so (ältere Versionen: rot).")), container(crate::laser_ui::picker(st.laser)).padding([8, 16])));
            // 1.0 (pkg M): the hold menu; package E moves it to Finger & Gesten.
            v.push(card(tr("Finger halten"), Some(tr("Ausprobieren geht direkt auf der Vorschau")), container(crate::hold::hold_settings(app)).padding([8, 16])));
            v
        }
        Section::Pages => vec![
            card(
                tr("Seiten"),
                None,
                column![
                    toggle(tr("Inhaltsverzeichnis von PDFs übernehmen"), Some(tr("Beim Import werden Kapitel zu Gruppen, einseitige Kapitel zu Seitentiteln")), st.pdf_chapters, Message::PdfChapters(!st.pdf_chapters)),
                    toggle(tr("Mehr als zwei Bereiche"), Some(tr("Im Splitscreen bis zu vier: ⧉ → „Bereich teilen“ teilt den aktiven nebeneinander oder untereinander")), st.many_panes, Message::ManyPanes(!st.many_panes)),
                ],
            ),
            card(
                tr("Abstände"),
                None,
                column![
                    slider_row(tr("Zwischen Seiten (unten)"), st.row_gap.clamp(8.0, 120.0), 8.0..=120.0, mm(st.row_gap, 0), None, Message::SetRowGap),
                    slider_row(tr("Zu Seitenblättern (seitlich)"), st.side_gap.clamp(8.0, 120.0), 8.0..=120.0, mm(st.side_gap, 0), None, Message::SetSideGap),
                ],
            ),
            card(
                tr("Zoom beim Öffnen"),
                Some(tr("Wie groß eine Seite erscheint, wenn du ein Notizbuch öffnest")),
                choices([("width", tr("Seitenbreite")), ("page", tr("Ganze Seite")), ("75", "75 %"), ("100", "100 %"), ("150", "150 %")].into_iter().map(|(v, l)| (l, st.page_scale == v, msg(Msg::PageScale(v)))).collect()),
            ),
            card(tr("Sprung aus der Gliederung"), Some(tr("Weit herausgezoomt zoomt ein Klick auf eine Seite in der Gliederung hinein, bis die Seite mindestens so groß ist (100 %: die ganze Seite füllt die Ansicht). Das Beispiel zeigt es.")), jump_zoom(st.jump_zoom)),
            card(
                tr("Bilder einer Seite"),
                None,
                column![
                    toggle(tr("Ausschnitt mit Hintergrund"), Some(tr("Kästchen, Linien oder Punkte der Seite im Ausschnitt (aus: weiß, passt auf jede Seite)")), st.snip_paper, msg(Msg::SnipPaper(!st.snip_paper))),
                    toggle(tr("„Als Bild“ mit Hintergrund"), Some(tr("Kästchen, Linien oder Punkte der Seite im Bild einer Auswahl")), st.picture_paper, msg(Msg::PicturePaper(!st.picture_paper))),
                ],
            ),
        ],
        Section::Paper => paper(app),
        Section::Text => {
            let mut col = column![toggle(tr("Formeln zentrieren"), Some(tr("Eine Zeile nur mit $$…$$ und Formelblöcke stehen in der Mitte")), st.formula_center, Message::FormulaCenter(!st.formula_center))].spacing(2);
            // Built in (nothing to install) or the installed TeX; the iPad has only the first.
            if crate::latex::BUILTIN && !crate::ios::supported() {
                col = col.push(container(caption(tr("Formeln setzen"))).padding([6, 16]));
                col = col.push(choices(vec![(tr("Eingebaut"), !st.formula_tex, msg(Msg::FormulaTex(false))), (tr("Installiertes LaTeX"), st.formula_tex, msg(Msg::FormulaTex(true)))]));
                col = col.push(container(note(tr("Eingebaut: funktioniert ohne Installation. Installiertes LaTeX (TeX Live, MiKTeX) muss auf diesem Computer installiert sein."))).padding([2, 16]));
            }
            vec![card(tr("Text & Formeln"), None, col), crate::formula_ui::card(app)]
        }
        Section::Browser => browser(app),
        Section::Toolbar => vec![card(
            tr("Leiste anpassen"),
            Some(tr("Welche Knöpfe die Leiste oben zeigt und in welcher Reihenfolge, eine oder zwei Leisten. Im Notizbuch: Rechtsklick auf eine freie Stelle der Leiste (oder einen Finger darauf halten)")),
            crate::bar_editor::editor(app, false),
        )],
        Section::Language => vec![card(
            tr("Sprache"),
            Some(tr("Automatisch: unter Windows die Sprache des Systems.")),
            choices(["auto", "de", "en"].into_iter().map(|v| (language_name(v), st.language == v, Message::Language(v.into()))).collect()),
        )],
        Section::Updates => vec![updates(app)],
        Section::Diagnose => {
            let mut v = vec![crate::cloud_ui::diag_view(app)];
            v.extend(diagnose(app));
            v
        }
        Section::News => news(),
        Section::About => vec![about()],
    }
}

/// Einstellungen › Browser (pkg B), as on the tablet.
fn browser(app: &App) -> Vec<Element<'_, Message>> {
    use n0te_core::browser::Engine;
    let st = &app.settings;
    let engines = choices(Engine::ALL.iter().map(|e| (e.name(), st.web_engine == *e, msg(Msg::WebEngine(*e)))).collect());
    let own = app.settings_page.web_home.is_some() || !st.web_home.is_empty();
    let mut home = column![choices(vec![(tr("Die Suchseite"), !own, msg(Msg::WebHomeOwn(false))), (tr("Eigene Adresse"), own, msg(Msg::WebHomeOwn(true)))])];
    if own {
        let typed = app.settings_page.web_home.clone().unwrap_or_else(|| st.web_home.clone());
        let field = text_input("https://…", &typed).id(iced::widget::Id::new("n0te-settings-web-home")).on_input(|t| msg(Msg::WebHomeTyped(t))).on_submit(msg(Msg::WebHomeSave)).size(14).padding([8, 12]).style(theme::field);
        let keep = ui::btn(tr("Speichern"), Kind::Secondary).on_press(msg(Msg::WebHomeSave));
        home = home.push(container(row![field, keep].spacing(8).align_y(Alignment::Center)).padding([4, 16]));
    }
    // Only where it changes anything: the iPad's engine (Linux' and Windows' are desktop browsers).
    let desktop: Element<'_, Message> = if cfg!(target_os = "ios") {
        toggle(tr("Desktop-Version anfordern"), Some(tr("Webseiten kommen wie auf einem Computer, nicht in der Handy-Ansicht")), st.web_desktop, msg(Msg::WebDesktop(!st.web_desktop)))
    } else {
        Space::new().into()
    };
    let dark_note = if cfg!(windows) {
        tr("In dunklen Designs: Seiten, die es können, kommen dunkel, die anderen werden abgedunkelt")
    } else {
        tr("In dunklen Designs: Seiten, die eine dunkle Ansicht haben, zeigen sie")
    };
    let data = column![
        button(row![text(tr("Verlauf löschen")).size(15).color(p().text).width(Length::Fill), text(trf("{} Seiten", &[&st.web_history.len()])).size(12).color(p().muted)].align_y(Alignment::Center))
            .padding([11, 16])
            .width(Length::Fill)
            .on_press(msg(Msg::WebClear(Some(WebClear::History))))
            .style(ui::item_style(false)),
        button(column![text(tr("Cookies & Anmeldungen löschen")).size(15).color(p().text), text(tr("Webseiten melden dich ab und vergessen, was sie gespeichert haben")).size(12).color(p().muted)])
            .padding([11, 16])
            .width(Length::Fill)
            .on_press(msg(Msg::WebClear(Some(WebClear::Cookies))))
            .style(ui::item_style(false)),
    ];
    // 0.51.1: the browser's settings in groups (one at a time), not twenty cards in a row.
    let g = app.settings_page.browser_group;
    let groups = choices(
        [tr("Allgemein"), tr("Notizen & Lesen"), tr("Datenschutz"), tr("Videos"), tr("Geräte")]
            .into_iter()
            .enumerate()
            .map(|(i, l)| (l, g == i as u8, msg(Msg::BrowserGroup(i as u8))))
            .collect(),
    );
    let mut t = pkg2t_cards(app);
    let downloads = t.pop();
    let mut out: Vec<Element<'_, Message>> = vec![container(groups).padding(Padding { bottom: 4.0, ..Padding::ZERO }).into()];
    match g {
        // Notizen & Lesen: what comes into the notes, marking, reading.
        1 => {
            out.push(
                card(
                    tr("In die Notizen"),
                    Some(tr("Was aus dem Browser ins Notizbuch kommt")),
                    column![
                        toggle(tr("Quelle unter Eingefügtem zeigen"), Some(tr("Titel, Adresse und Datum klein unter Bildern und Zitaten aus dem Web (auch im PDF); gemerkt wird die Quelle immer")), st.web_sources, msg(Msg::WebSources(!st.web_sources))),
                        toggle(tr("Links als Karte einfügen"), Some(tr("Mit Titel, Beschreibung und Bild der Seite; dafür lädt n0te die Seite direkt von ihrem Server")), st.web_cards, msg(Msg::WebCards(!st.web_cards))),
                    ],
                ),
            );
            out.push(marks_card(app));
            out.extend(crate::web::reading::settings_cards(app));
        }
        // Datenschutz: the blocker, clearing.
        2 => {
            out.push(blocker_card(app));
            out.push(card(tr("Daten"), Some(tr("Lesezeichen und Zoom bleiben")), data));
        }
        // Videos.
        3 => {
            out.push(
                card(
                    tr("Videos"),
                    Some(tr("Der Mini-Player beim Schreiben: Video-Seiten, Zeitmarken, Standbilder")),
                    column![
                        toggle(tr("Schrift läuft mit dem Video"), Some(tr("Was du schreibst, während ein Video läuft, merkt sich die Stelle im Video: antippen springt hin, „Mit Video abspielen“ zeigt es im Takt")), st.video_ink_time, msg(Msg::VideoInkTime(!st.video_ink_time))),
                        toggle(tr("Beim Schreiben anhalten"), Some(tr("Das Video hält an, solange der Stift schreibt, und läuft kurz danach weiter")), st.video_pause_writing, msg(Msg::VideoPauseWriting(!st.video_pause_writing))),
                        container(text(tr("Danach ein Stück zurück")).size(13).color(p().muted)).padding(Padding { top: 6.0, left: 16.0, ..Padding::ZERO }),
                        choices(vec![(tr("Nicht"), st.video_back == 0, msg(Msg::VideoBack(0))), (tr("2 Sekunden"), st.video_back == 2, msg(Msg::VideoBack(2))), (tr("5 Sekunden"), st.video_back == 5, msg(Msg::VideoBack(5)))]),
                    ],
                ),
            );
            // pkg2 D: videos for offline use (ytdlp/)
            out.extend(crate::ytdlp::settings_cards(app));
        }
        // Geräte: the lists with the own devices, Schnellzugriff.
        4 => out.extend(t),
        _ => {
            out.extend(vec![
                card(tr("Suchmaschine"), Some(tr("Womit die Adressleiste sucht, was keine Adresse ist")), engines),
                card(tr("Startseite"), Some(tr("Was „+ → Browser“ und ein neuer Tab zeigen")), home),
                card(
                    tr("Links aus Notizen und PDFs"),
                    Some(tr("Eine Webseite (oder Seite des Notizbuchs), auf die ein Link zeigt: im Splitscreen daneben oder im Browser des Systems (Seiten: die Ansicht springt hin)")),
                    choices(vec![(tr("Daneben in n0te"), st.links_beside, Message::LinksBeside(true)), (tr("Im Browser des Systems"), !st.links_beside, Message::LinksBeside(false))]),
                ),
                card(
                    tr("Webseiten"),
                    None,
                    column![
                        desktop,
                        toggle(tr("Webseiten dunkel"), Some(dark_note), st.web_dark, msg(Msg::WebDark(!st.web_dark))),
                        toggle(tr("Tabs wiederherstellen"), Some(tr("„+ → Browser“ öffnet die Tabs von zuletzt")), st.web_restore, msg(Msg::WebRestore(!st.web_restore))),
                        toggle(tr("Gäste dürfen tippen"), Some(tr("So beginnt das Teilen einer Seite: Gäste mit Schreibrecht tippen in Felder der Seite")), st.web_guests_type, msg(Msg::WebGuestsType(!st.web_guests_type))),
                    ],
                ),
            ]);
            out.extend(downloads);
        }
    }
    out
}

// pkg2 T: the lists with the own devices, Schnellzugriff, downloads, passwords.
fn pkg2t_cards(app: &App) -> Vec<Element<'_, Message>> {
    let st = &app.settings;
    let sync = column![
        toggle(tr("Lesezeichen abgleichen"), Some(tr("Auch Schnellzugriff und die Tabs der Notizbücher")), st.web_sync_marks, msg(Msg::WebSyncMarks(!st.web_sync_marks))),
        toggle(tr("Verlauf abgleichen"), Some(tr("Seiten aus privaten Tabs nie")), st.web_sync_history, msg(Msg::WebSyncHistory(!st.web_sync_history))),
    ];
    let mut tiles = column![].spacing(2);
    if st.web_quick.is_empty() {
        tiles = tiles.push(container(text(tr("Noch keine: ⋮ → „Zum Schnellzugriff …“ auf einer Seite")).size(13).color(p().muted)).padding([8, 16]));
    }
    for q in &st.web_quick {
        let scope = match &q.scope {
            n0te_core::quick::Scope::Everywhere => tr("Überall").to_string(),
            n0te_core::quick::Scope::Folder(f) => trf("Ordner „{}“", &[&f]),
            n0te_core::quick::Scope::Notebook(_) => trf("Notizbuch „{}“", &[&if q.label.is_empty() { tr("Notizbuch").to_string() } else { q.label.clone() }]),
        };
        let words = column![text(q.title.clone()).size(15).color(p().text), text(format!("{} · {scope}", n0te_core::webshare::shown(&q.url))).size(12).color(p().muted)].spacing(2).width(Length::Fill);
        let x = button(container(ui::glyph(ui::Glyph::Close, p().muted, 12.0)).center(28)).padding(0).width(28).height(28).on_press(msg(Msg::WebUnpin(q.key()))).style(ui::item_style(false));
        tiles = tiles.push(container(row![words, x].spacing(8).align_y(Alignment::Center)).padding([6, 16]));
    }
    let dl = crate::app::shown_path(&crate::web::files::downloads_dir());
    vec![
        card(tr("Mit deinen Geräten"), Some(tr("Direkt zwischen deinen gekoppelten Geräten über n0te-sync, ohne Server und nie mit Gästen")), sync),
        card(tr("Schnellzugriff"), Some(tr("Seiten als Kacheln im neuen Tab: überall, nur in einem Ordner oder nur in einem Notizbuch")), tiles),
        card(tr("Downloads und Passwörter"), None, column![
            container(text(trf("Dateien von Webseiten kommen nach {}; ⋮ → Downloads zeigt sie", &[&dl])).size(13).color(p().muted)).padding([6, 16]),
            container(text(tr("Passwörter: n0te speichert keine. Kopiere sie aus deinem Passwort-Manager und füge sie mit Strg+V in das Feld ein (auf dem Android-Tablet füllt der Passwort-Manager Felder selbst aus).")).size(13).color(p().muted)).padding([6, 16]),
        ].spacing(4)),
    ]
}

/// Einstellungen › Browser › Markieren (pkg2 K): the marker snaps to text, marks are kept.
fn marks_card(app: &App) -> Element<'_, Message> {
    let st = &app.settings;
    let col = column![
        toggle(tr("Marker rastet auf Text ein"), Some(tr("Über Text markiert der Marker sauber die Wörter, die er überstreicht")), st.web_mark_snap, msg(Msg::WebMarkSnap(!st.web_mark_snap))),
        toggle(tr("Markierungen merken"), Some(tr("Die Markierungen einer Seite kommen wieder, wenn du sie im selben Notizbuch wieder öffnest (auf diesem Gerät)")), st.web_mark_keep, msg(Msg::WebMarkKeep(!st.web_mark_keep))),
        button(text(tr("Alle gemerkten Markierungen löschen")).size(15).color(p().text)).padding([11, 16]).width(Length::Fill).on_press(msg(Msg::WebClear(Some(WebClear::Marks)))).style(ui::item_style(false)),
    ];
    card(tr("Markieren"), None, col)
}

/// Einstellungen › Browser › Werbung & Cookie-Banner (pkg2 K): the blocker's switches, the
/// lists it has, the sites it is off on.
fn blocker_card(app: &App) -> Element<'_, Message> {
    let st = &app.settings;
    let lists = crate::web::block::active().map(|a| a.blocker.lists.clone()).unwrap_or_default();
    let have = if lists.is_empty() { tr("Noch keine Liste geladen: bis dahin eine kleine eigene. Geladen wird, sobald eine Webseite offen ist.").to_string() } else { trf("Geladen: {}", &[&lists.join(", ")]) };
    let mut col = column![
        toggle(tr("Werbung und Tracker blockieren"), Some(tr("EasyList, EasyList Germany und EasyPrivacy, von easylist.to")), st.web_block_ads, msg(Msg::WebBlockAds(!st.web_block_ads))),
        toggle(tr("Cookie-Banner ausblenden"), Some(tr("EasyList Cookie, von secure.fanboy.co.nz: Einwilligungsfenster verschwinden, die Seite scrollt wieder")), st.web_block_cookies, msg(Msg::WebBlockCookies(!st.web_block_cookies))),
        container(text(have).size(12).color(p().muted)).padding([2, 16]),
    ];
    if !st.web_block_off.is_empty() {
        col = col.push(
            button(row![text(trf("Aus auf {} Seiten", &[&st.web_block_off.len()])).size(15).color(p().text).width(Length::Fill), text(tr("Alle wieder blockieren")).size(12).color(p().accent)].align_y(Alignment::Center))
                .padding([11, 16])
                .width(Length::Fill)
                .on_press(msg(Msg::WebBlockEverywhere))
                .style(ui::item_style(false)),
        );
    }
    card(tr("Werbung & Cookie-Banner"), Some(tr("Die Filterlisten lädt jedes Gerät selbst von ihren Autoren und erneuert sie wöchentlich, kein n0te-Server. Werbung in Videos (YouTube) bleibt oft.")), col)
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
            foot(ui::btn(tr("Abbrechen"), Kind::Quiet).on_press(msg(Msg::WebClear(None))).into(), vec![container(ui::btn(tr("Löschen"), Kind::Danger).on_press(msg(Msg::WebCleared(what)))).id(iced::widget::Id::new("n0te-settings-web-clear-ok")).into()]),
        ]
        .spacing(12),
    )
}

fn language_name(v: &str) -> &'static str {
    match v {
        "de" => tr("Deutsch"),
        "en" => tr("English"),
        _ => tr("Automatisch"),
    }
}

/// SETTINGS › Laptop / Tablet (SyncCard): the paired devices, pairing (a code to show as a QR
/// code, or one from the other device typed, pasted or read with the camera).
fn devices(app: &App) -> Element<'_, Message> {
    let mut col = column![].spacing(8);
    if app.sync.is_none() {
        col = col.push(text(crate::live::service_hint()).size(13).color(p().accent));
        return container(col).padding([4, 16]).into();
    }
    let laptop = crate::mode() == crate::Mode::Laptop;
    if app.devices.is_empty() {
        col = col.push(text(if laptop { tr("Noch kein Tablet gekoppelt. Hier „Tablet koppeln“, dann auf dem Tablet: n0te → Einstellungen → Laptop → QR scannen.") } else { tr("Noch kein Gerät gekoppelt.") }).size(13).color(p().muted));
    }
    for d in &app.devices {
        col = col.push(
            row![
                text(if d.online { "●" } else { "○" }).size(14).color(if d.online { p().accent } else { p().muted }).width(22),
                text(d.name.clone()).size(14).color(p().text),
                Space::new().width(6),
                text(if d.online { tr("verbunden") } else { tr("nicht erreichbar") }).size(12).color(p().muted),
            ]
            .align_y(Alignment::Center),
        );
    }
    let pair_label = if laptop { tr("Tablet koppeln") } else { tr("Gerät koppeln (Code zeigen)") };
    let mut buttons = row![].spacing(8).align_y(Alignment::Center);
    if app.pair_code.is_none() {
        buttons = buttons.push(ui::btn(pair_label, Kind::Primary).on_press(Message::PairStart));
    }
    if crate::webcam::supported() {
        buttons = buttons.push(ui::btn(tr("Mit der Kamera scannen"), Kind::Secondary).on_press(Message::Scan(crate::webcam::Msg::Open(crate::webcam::Purpose::Pair))));
    }
    col = col.push(buttons);
    if let Some(code) = &app.pair_code {
        // The QR code: the tablet scans it (n0te → Einstellungen → Laptop → QR scannen).
        if let Some(data) = &app.pair_qr {
            col = col.push(
                row![
                    qr(data, 4.0),
                    column![
                        text(tr("Am Tablet scannen")).font(theme::title_font()).size(15).color(p().text),
                        text(tr("n0te → Einstellungen → Laptop → QR scannen. Dafür braucht es kein n0bridge. Der Code gilt 15 Minuten und nur einmal.")).size(12).color(p().muted),
                    ]
                    .spacing(4)
                    .width(Length::Fill),
                ]
                .spacing(16)
                .align_y(Alignment::Center),
            );
        }
        col = col.push(text_input("", code).size(13).font(theme::MONO).padding([12, 14]).style(theme::field));
        let mut actions = row![ui::btn(tr("Kopieren"), Kind::Secondary).on_press(Message::CopyText(code.clone()))].spacing(8);
        // With n0bridge on both devices the code can go straight to the tablet's clipboard.
        if crate::app::n0bridge_installed() {
            actions = actions.push(ui::btn(tr("An Tablet schicken (n0bridge)"), Kind::Quiet).on_press(Message::PairToTablet));
        }
        col = col.push(actions);
    }
    // The other way round: a code (or n0te-pair: link) another device shows, typed or pasted
    // here — n0te Tablet on Windows pairs with a laptop like this.
    col = col.push(
        row![
            text_input(tr("oder Code hier einfügen (n0te-pair:…)"), &app.pair_enter).on_input(Message::PairEnter).on_submit(Message::PairAccept).padding([12, 14]).size(15).font(theme::MONO).style(theme::field),
            ui::btn(tr("Koppeln"), Kind::Secondary).on_press_maybe((!app.pair_enter.trim().is_empty()).then_some(Message::PairAccept)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );
    container(col).padding([4, 16]).into()
}

/// A QR code that scanners read in every design: black cells on white with a white quiet zone.
fn qr(data: &iced::widget::qr_code::Data, cell: f32) -> Element<'_, Message> {
    let code = iced::widget::qr_code(data).cell_size(cell).style(|_| iced::widget::qr_code::Style { cell: Color::BLACK, background: Color::WHITE });
    container(code).padding(4.0 * cell).style(|_| container::Style { background: Some(Color::WHITE.into()), ..Default::default() }).into()
}

/// SETTINGS › Papier: paper and spacing, and the format, for new notebooks.
fn paper(app: &App) -> Vec<Element<'_, Message>> {
    let st = &app.settings;
    let kinds = [(Background::Blank, tr("Leer")), (Background::Lines, tr("Linien")), (Background::Grid, tr("Kästchen")), (Background::Dots, trc("paper", "Punkte")), (Background::Cornell, "Cornell")];
    let mut col = column![choices(kinds.into_iter().map(|(b, l)| (l, st.paper == b, msg(Msg::Paper(b)))).collect())];
    // Only the spacing of the paper chosen above.
    let what = match st.paper {
        Background::Grid => Some(tr("Kästchengröße")),
        Background::Dots => Some(tr("Punktabstand")),
        Background::Lines | Background::Cornell => Some(tr("Linienabstand")),
        _ => None,
    };
    if let Some(what) = what {
        let spacing = st.spacing_for(st.paper);
        col = col.push(slider_row(what, spacing, 8.0..=40.0, mm(spacing, 1), None, |v| msg(Msg::Spacing(v))));
    }
    vec![
        card(tr("Papier"), Some(tr("Für neue Notizbücher; ein Notizbuch behält sein Papier für neue Seiten")), col),
        card(tr("Format"), Some(tr("Für neue Notizbücher; jede Seite lässt sich später drehen oder ändern: auf die Seitenzahl klicken")), container(format_picker(app)).padding([8, 16])),
    ]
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
        col = col.push(row![field(tr("Breite (mm)"), tw, Message::SizeWidth), field(tr("Höhe (mm)"), th, Message::SizeHeight), ui::btn(tr("Übernehmen"), Kind::Secondary).on_press_maybe(apply)].spacing(8).align_y(Alignment::End));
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

fn mix(base: Color, top: Color) -> Color {
    let a = top.a;
    Color { r: base.r * (1.0 - a) + top.r * a, g: base.g * (1.0 - a) + top.g * a, b: base.b * (1.0 - a) + top.b * a, a: base.a.max(a) }
}

/// SETTINGS › Updates (Windows, Linux): on by themselves or not, a look now, the ready version to
/// install, what the last look found.
fn updates(app: &App) -> Element<'_, Message> {
    use crate::updater::{Status, VERSION};
    let state = match &app.update {
        Status::Idle => trf("Version {}", &[&VERSION]),
        Status::Checking => tr("Sucht nach Updates …").to_string(),
        Status::UpToDate => trf("Version {}: aktuell", &[&VERSION]),
        Status::Ready(v) => trf("n0te {} ist bereit: installiert sich beim nächsten Start", &[v]),
        Status::Available(v, _) if cfg!(target_os = "linux") => trf("n0te {} ist da: das neue Paket von der Release-Seite installieren", &[v]),
        Status::Available(v, _) => trf("n0te {} ist da (tragbare Version: bitte neu herunterladen)", &[v]),
        Status::Failed(e) => trf("Update-Suche ging nicht: {}", &[e]),
    };
    let failed = matches!(app.update, Status::Failed(_));
    let auto = button(row![text(tr("Automatisch aktualisieren")).size(15).color(p().text).width(Length::Fill), ui::switch(app.settings.auto_update)].align_y(Alignment::Center))
        .padding(0)
        .width(Length::Fill)
        .on_press(Message::AutoUpdate(!app.settings.auto_update))
        .style(ui::item_style(false));
    let mut actions = row![ui::btn(tr("Jetzt nach Updates suchen"), Kind::Secondary).on_press_maybe((app.update != Status::Checking).then_some(Message::CheckUpdate))].spacing(12).align_y(Alignment::Center);
    if let Status::Ready(v) = &app.update {
        actions = actions.push(ui::btn(&trf("Version {} installieren", &[v]), Kind::Primary).on_press(Message::UpdateNow));
    }

    card(
        tr("Updates"),
        Some(tr("Neue Versionen laden sich von GitHub und installieren sich beim nächsten Start.")),
        container({
            let mut c = column![auto, actions, text(state).size(13).font(theme::meta_font()).color(if failed { p().accent } else { p().muted })].spacing(14);
            // What the update found brings (every version it skips too).
            if matches!(app.update, Status::Ready(_) | Status::Available(..)) && !crate::updater::notes().is_empty() {
                c = c.push(column![theme::caption(tr("Was ist neu")), crate::library::update_notes()].spacing(8));
            }
            c
        })
        .padding([10, 16]),
    )
}

/// SETTINGS › Diagnose: the last crash's report (copy, report), and where n0te keeps its files.
fn diagnose(app: &App) -> Vec<Element<'_, Message>> {
    let mut crash = column![].spacing(10);
    match &app.crash {
        Some(report) => {
            crash = crash.push(text(tr("n0te ist beim letzten Mal abgestürzt")).size(15).color(p().text));
            crash = crash.push(text(trf("Fehler: {}", &[&crate::crash::summary(report)])).size(12).font(theme::meta_font()).color(p().muted));
            crash = crash.push(row![ui::btn(tr("Auf GitHub melden"), Kind::Primary).on_press(Message::CrashReport), ui::btn(tr("Bericht kopieren"), Kind::Secondary).on_press(Message::CrashCopy)].spacing(8));
        }
        None => crash = crash.push(text(tr("Kein neuer Absturz seit dem letzten Start.")).size(13).color(p().muted)),
    }
    crash = crash.push(ui::btn(tr("Ordner öffnen"), Kind::Quiet).on_press(Message::OpenPath(crate::crash::dir())));
    fn place<'a>(label: &str, path: std::path::PathBuf) -> Element<'a, Message> {
        let shown = crate::app::shown_path(&path);
        column![
            caption(label),
            row![text(shown).size(12).font(theme::MONO).color(p().text).width(Length::Fill), ui::btn(tr("Öffnen"), Kind::Quiet).on_press(Message::OpenPath(path))].spacing(8).align_y(Alignment::Center),
        ]
        .spacing(2)
        .into()
    }
    let settings_dir = crate::settings::path().parent().map(std::path::Path::to_path_buf).unwrap_or_default();
    let files = column![
        place(tr("Bibliothek"), app.root.clone()),
        place(tr("Einstellungen"), settings_dir),
        place(tr("Designs"), app.designs_dir.clone()),
        text(format!("{} {} · {} {} · {}", crate::app_name(), crate::updater::VERSION, std::env::consts::OS, std::env::consts::ARCH, trf("Gespeichert in {}", &[&crate::settings::path().display()]))).size(12).font(theme::MONO).color(p().muted),
    ]
    .spacing(10);
    vec![
        card(tr("Absturzberichte"), Some(tr("Stürzt n0te ab, schreibt es einen Bericht ohne Notizen. Er hilft beim Beheben.")), container(crash).padding([10, 16])),
        card(tr("Dateien"), Some(tr("Wo n0te Notizbücher, Einstellungen und Designs ablegt.")), container(files).padding([10, 16])),
    ]
}

/// SETTINGS › Über n0te: the wordmark and version, the fonts.
fn about<'a>() -> Element<'a, Message> {
    let version = if crate::app_name() == "n0te" { trf("Version {}", &[&crate::updater::VERSION]) } else { format!("{} · {}", crate::app_name(), trf("Version {}", &[&crate::updater::VERSION])) };
    let mark = row![text("n0te").font(theme::DOT).size(28).color(p().text), container(dot(6.0, p().accent)).padding(Padding { top: 4.0, ..Padding::ZERO })].spacing(3).align_y(Alignment::Start);
    card(
        tr("Über n0te"),
        None,
        column![
            row![mark, text(version).size(13).font(theme::meta_font()).color(p().muted)].spacing(16).align_y(Alignment::Center).padding([10, 16]),
            container(note(tr("Schriften: Space Grotesk, Space Mono, Doto, Noto Serif (SIL Open Font License)."))).padding([4, 16]),
        ],
    )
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

/// SETTINGS › Design: the classics, the special ones, your own (copy, delete), the decorations,
/// and making your own design with an AI.
fn designs(app: &App) -> Element<'_, Message> {
    let classics = theme::classics().min(theme::builtins().len());
    let mut col = column![group(tr("Klassisch"), theme::builtins()[..classics].iter().map(|t| style_card(*t, false, true, false)).collect()), group(tr("Besonders"), theme::builtins()[classics..].iter().map(|t| style_card(*t, false, true, false)).collect())].spacing(20);
    let imported = theme::imported();
    if !imported.is_empty() {
        col = col.push(group(tr("Eigene"), imported.into_iter().map(|t| style_card(t, false, true, true)).collect()));
    }
    let mut decor = column![toggle(tr("Dekorationen"), Some(tr("Schnee, Lichter, Sterne … mancher Designs hinter der Bibliothek")), app.settings.decor, Message::DecorShow(!app.settings.decor))];
    if app.settings.decor {
        decor = decor.push(toggle(tr("Dekorationen bewegen sich"), Some(tr("Aus: sie stehen still (spart etwas Akku)")), app.settings.decor_motion, Message::DecorMotion(!app.settings.decor_motion)));
    }
    col = col.push(container(decor).padding([8, 0]).max_width(820).width(Length::Fill).style(theme::group));
    let own = column![
        text(tr("Eigenes Design")).font(theme::title_font()).size(17).color(p().text),
        text(tr("Beschreib einer KI (ChatGPT, Claude, Gemini …), wie n0te aussehen soll. Sie schreibt eine kleine Design-Datei, die du hier einfügst oder ins Fenster ziehst. Funktioniert auch auf dem Tablet.")).size(13).line_height(LineHeight::Absolute(18.0.into())).color(p().muted),
        row![ui::btn(tr("Mit KI gestalten"), Kind::Primary).on_press(msg(Msg::Ai(true))), ui::btn(tr("Aus Zwischenablage"), Kind::Secondary).on_press(Message::DesignPaste)].spacing(8),
    ]
    .spacing(10);
    col = col.push(container(own).padding(18).max_width(820).width(Length::Fill).style(theme::group));
    col.into()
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
        step(1, tr("Kopiere die Anleitung für die KI. Sie erklärt das Format und enthält ein Beispiel."), Some(ui::btn(tr("Anleitung kopieren"), Kind::Secondary).on_press(Message::DesignPrompt).into())),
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
            foot(ui::btn(tr("Schließen"), Kind::Quiet).on_press(msg(Msg::Ai(false))).into(), vec![ui::btn(tr("Antwort einfügen"), Kind::Primary).on_press(msg(Msg::AiPaste)).into()]),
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
                    ui::btn(tr("Abbrechen"), Kind::Quiet).on_press(Message::DesignDiscard).into(),
                    vec![ui::btn(tr("Nur speichern"), Kind::Secondary).on_press(Message::DesignSave(false)).into(), ui::btn(tr("Übernehmen"), Kind::Primary).on_press(Message::DesignSave(true)).into()],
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
                foot(ui::btn(tr("Schließen"), Kind::Quiet).on_press(Message::DesignDiscard).into(), vec![ui::btn(tr("Fehler kopieren"), Kind::Primary).on_press(Message::CopyText(report)).into()]),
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
            foot(ui::btn(tr("Abbrechen"), Kind::Quiet).on_press(Message::DesignDelete(None)).into(), vec![ui::btn(tr("Löschen"), Kind::Danger).on_press(Message::DesignDeleteConfirmed(t.id.clone())).into()]),
        ]
        .spacing(12),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_changelogs_read() {
        let de = changes_de(CHANGELOG_DE);
        assert!(de.len() > 10, "the Android app's entries: {}", de.len());
        let first = &de[0];
        assert!(first.version.split('.').count() == 3 && !first.date.is_empty() && !first.title.is_empty() && !first.items.is_empty(), "{first:?}");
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
    fn the_sections_follow_the_program() {
        let all = sections();
        assert_eq!(all.first(), Some(&Section::Design));
        assert_eq!(all.last(), Some(&Section::About));
        assert_eq!(all.contains(&Section::Updates), crate::updater::supported(), "updates only where the updater runs");
        assert_eq!(Section::default(), Section::Design);
    }
}
