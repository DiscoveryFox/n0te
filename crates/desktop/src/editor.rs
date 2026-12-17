//! The notebook editor's chrome as the Android app has it (NotebookActivity.kt): one floating
//! bar on top — back, the outline, the title, settings, ⧉ | n0te Tablet's pens (or the text
//! tools while a text box is typed in) | undo, redo, the hand, the instrument, the magnifier, a
//! board, +, share — split in two bars where one doesn't fit; the chips at the bottom right of
//! a pane (guests, live, following, zoom, page); and the menus and dialogs they open: + (new
//! pages, things to put in, the paper for new pages), export & share, zoom, live, guests, the
//! page's paper and format, the history, PDFs to insert.

use iced::widget::{Space, canvas, column, container, row, scrollable, stack, text};
use iced::{Alignment, Color, Element, Length, Padding, Point, Rectangle, Renderer, Size, Task, Theme, mouse};
use n0te_core::format;
use n0te_core::notebook::{Background, Side, SheetSpec};
use n0te_core::toolbar;

use crate::app::{App, ExportWhat, Message, Open, Screen};
use crate::i18n::{tr, trc, trf};
use crate::pages::{self, Camera};
use crate::split::{self, Split};
use crate::theme::{self, p};
use crate::ui::{self, Glyph, Kind};
use crate::widgets::{self, anchored, dismiss, popup};
use crate::{sidebar, tablet};

/// A menu that opens at its control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    /// "+": new pages, things to put in, paper for new pages.
    Add,
    /// Teilen & Exportieren (a small menu since 0.53.0).
    Share,
    Zoom,
    Live,
    Guests,
    /// n0te Tablet: a right click (a finger held) on the page: what can go there.
    Hold,
    // n0te Tablet's pens.
    Pen,
    Eraser,
    Select,
    Instrument,
    /// The instrument's angle (n0te Tablet: a finger tapped the instrument).
    Angle,
    /// The selection's line (n0te Tablet).
    Line,
    /// The selection's arrowheads (n0te Tablet).
    Arrows,
    Width(usize),
    Color(usize),
    /// The laser pointer's look (laser_ui.rs).
    Laser,
}

/// What "+" adds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Add {
    Below,
    Left,
    Right,
    Text,
    Board,
    Group,
}

/// The chrome's own state (in [`App`]).
#[derive(Debug, Default)]
pub struct Chrome {
    /// The menu open and the control it hangs from (window px).
    pub menu: Option<(Menu, Rectangle)>,
    /// Where the page chip was clicked last (the page menu opens there).
    pub page_at: Option<Rectangle>,
    /// The sheet the page menu is about when it came from a page's hold menu (else the sheet
    /// in view).
    pub page_for: Option<String>,
    /// The paper "+" gives new pages (None: the page in view's).
    pub paper: Option<Background>,
    /// The selection tool's last way picked (lasso, rectangle, space …; None: the lasso).
    pub select_last: Option<crate::tablet::Tool>,
    /// A colour being dragged out of the bar to fill an area: which, and where the pointer is.
    pub color_drag: Option<(u32, Point)>,
    /// The share menu's step shown (0.53.0; None: its first).
    pub share_sub: Option<ShareSub>,
    /// The guest whose own menu shows in the guests menu (its device).
    pub guest_sub: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// Opens a menu at its control (the same one again closes it).
    Open(Menu, Rectangle),
    Close,
    /// A button whose click the control around it reports: it only lights up.
    Hover,
    /// The page chip: the page's paper and format at it.
    /// The page menu at its control, about that sheet (the hold menu's) or the sheet in view.
    PageMenu(Rectangle, Option<String>),
    Add(Add),
    Paper(Background),
    /// The page in view: whole (true) or as wide as the view.
    Fit(bool),
    ZoomLock(bool),
    /// A zoom from the zoom menu (it closes).
    ZoomTo(f32),
    /// Formatting in the text box typed in (`**`, `*`, `` ` ``, `$`).
    Wrap(&'static str),
    /// "Auswahl …" in the export: the pages to pick.
    PickPages,
    /// Export as PDF (the dialog closes).
    Export(ExportWhat),
    /// A right click on the page at a window point (n0te Tablet: the hold menu).
    Hold(Point),
    /// A colour (0xRRGGBB) dragged out of the bar is at a window point (n0te Tablet).
    ColorDrag(u32, Point),
    /// …and let go there: the closed area under it fills.
    ColorDrop(u32, Point),
    /// A menu's action: the menu closes, then the message runs.
    Run(Box<Message>),
    /// The share menu: a step further in (None: back).
    ShareSub(Option<ShareSub>),
    /// The guests menu: one guest's own menu (None: back).
    GuestSub(Option<String>),
    /// That guest's following: 0 neither, 1 I follow the guest, 2 the guest follows me.
    GuestMode(String, usize),
}

fn cm(m: Msg) -> Message {
    Message::Chrome(m)
}

fn open(m: Menu, at: Rectangle) -> Message {
    cm(Msg::Open(m, at))
}

fn hover() -> Message {
    cm(Msg::Hover)
}

/// A control of the bar by name ("back", "outline", "settings", "undo", "redo", "hand",
/// "ruler", "loupe", "board", "add", "share") and the page chips ("chip-page", "chip-zoom",
/// "chip-live", "chip-guests").
pub fn id(name: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-bar-{name}"))
}

// --- the bar ----------------------------------------------------------------------------------

const TOOL: f32 = 38.0;
const GAP: f32 = 2.0;
const DIVIDER: f32 = 13.0;
/// The bar's padding (8 each side) and the room around it (8 each side).
const AROUND: f32 = 16.0 + 16.0;
/// The text tools: ¶ … ✓ (eight round buttons and a divider).
const TEXT_TOOLS_W: f32 = 8.0 * TOOL + 8.0 * GAP + DIVIDER;
/// "Nur lesen · geteilt von …" (a guest who may only read).
const READ_ONLY_W: f32 = 260.0;

/// How wide item `id` of the bar is (px), the title's text at `title_px`.
fn item_w(app: &App, id: &str, title_px: f32, read_only: bool) -> f32 {
    match id {
        toolbar::DIVIDER => DIVIDER,
        toolbar::TEXT_TOOLS if read_only => READ_ONLY_W,
        toolbar::TEXT_TOOLS => TEXT_TOOLS_W,
        "title" => title_px + 12.0,
        _ => tablet::toolbar::item_w(&app.tablet, &app.settings.toolbar, id).unwrap_or(TOOL),
    }
}

/// How wide a row of the bar is (px, without its padding), the title's text at `title_px`.
fn row_w(app: &App, row: &[&str], title_px: f32, read_only: bool) -> f32 {
    row.iter().map(|id| item_w(app, id, title_px, read_only)).sum::<f32>() + GAP * row.len().saturating_sub(1) as f32
}

/// The notebook's title in the bar, cut to about `px`.
fn title_text<'a>(o: &Open, px: f32) -> Element<'a, Message> {
    let title = o.nb.title();
    let title = if title.trim().is_empty() { tr("Ohne Titel").to_string() } else { title };
    let chars = ((px / 7.6) as usize).max(3);
    container(text(crate::library::fit(&title, chars)).size(13).font(theme::SANS_BOLD).color(p().text).wrapping(text::Wrapping::None)).padding([0, 6]).into()
}

/// back, outline, title, settings, ⧉ (None: not one of these).
fn nav_item<'a>(s: &'a Split, o: &'a Open, id: &str, title_px: f32) -> Option<Element<'a, Message>> {
    Some(match id {
        "back" => widgets::tip(container(ui::tool(Glyph::Back, false, true).on_press(Message::Back)).id(self::id("back")), tr("Zur Bibliothek (Esc)")),
        "outline" => widgets::tip(container(ui::tool(Glyph::Menu, o.sidebar, true).on_press(Message::ToggleSidebar)).id(self::id("outline")), tr("Gliederung (Strg B)")),
        "title" => title_text(o, title_px),
        "settings" => widgets::tip(container(ui::tool(Glyph::Settings, false, true).on_press(Message::ShowSettings(true))).id(self::id("settings")), tr("Einstellungen (Strg ,) · Rechtsklick: Leiste anpassen")),
        "split" => widgets::tip(container(anchored(ui::tool(Glyph::Split, s.menu.is_some(), true).on_press(hover()), |b| Message::Split(split::Msg::Anchor(b)))).id(split::button_id()), tr("Daneben öffnen")),
        _ => return None,
    })
}

/// The board in the middle of the view: open on its own (Some(true)) or not; None: no board there.
fn board_here(o: &Open) -> Option<bool> {
    o.pages.board.as_ref().map(|_| true).or_else(|| o.pages.index_of_number(o.pages.current_number(&o.camera)).filter(|&i| o.pages.pages[i].placed.is_board()).map(|_| false))
}

/// undo, redo, the hand, the instrument, the magnifier (n0te Tablet), a board, +, share (None:
/// not one of these).
fn history_item<'a>(app: &'a App, o: &'a Open, id: &str) -> Option<Element<'a, Message>> {
    let t = &app.tablet;
    let menu = app.chrome.menu.map(|(m, _)| m);
    // Ink and page edits (delete, add, move, paper, size …) in one timeline; n0te Laptop
    // writes no ink, there it is the page edits.
    let tm = |m: tablet::Msg| Message::Tablet(m);
    let board = board_here(o);
    Some(match id {
        "undo" => widgets::tip(container(ui::tool(Glyph::Undo, false, t.can_undo()).on_press_maybe(t.can_undo().then(|| tm(tablet::Msg::Undo)))).id(self::id("undo")), tr("Rückgängig (Strg Z)")),
        "redo" => widgets::tip(container(ui::tool(Glyph::Redo, false, t.can_redo()).on_press_maybe(t.can_redo().then(|| tm(tablet::Msg::Redo)))).id(self::id("redo")), tr("Wiederholen (Strg Y)")),
        "hand" => widgets::tip(container(ui::tool(Glyph::Hand, t.finger_draws, true).on_press(Message::Tablet(tablet::Msg::FingerDraws(!t.finger_draws)))).id(self::id("hand")), tr("Mit dem Finger schreiben")),
        "instrument" => {
            let laid = t.ruler.is_some() || t.compass.is_some();
            widgets::tip(
                container(anchored(ui::tool(tablet::toolbar::instrument_glyph(t.instrument), laid, true).on_press(hover()), move |_| Message::Tablet(tablet::Msg::Ruler(!laid))).on_hold(|b| open(Menu::Instrument, b))).id(self::id("ruler")),
                tr("Lineal · Rechtsklick: Instrument wählen"),
            )
        }
        // In a board its place stays (the bar doesn't shift while scrolling).
        "loupe" if board == Some(true) => Space::new().width(TOOL).height(TOOL).into(),
        "loupe" => widgets::tip(container(ui::tool(Glyph::Loupe, t.loupe.is_some(), true).on_press(Message::Tablet(tablet::Msg::Loupe(t.loupe.is_none())))).id(self::id("loupe")), tr("Lupe zum Schreiben")),
        // (Only in a notebook with boards; it keeps its place while no board is in view.)
        "board" => match board {
            Some(true) => widgets::tip(container(ui::tool(Glyph::Board, true, true).on_press(Message::Tablet(tablet::Msg::Board(false)))).id(self::id("board")), tr("Zurück zu den Seiten")),
            Some(false) => widgets::tip(container(ui::tool(Glyph::Board, false, true).on_press(Message::Tablet(tablet::Msg::Board(true)))).id(self::id("board")), tr("Board für sich öffnen")),
            None => Space::new().width(TOOL).height(TOOL).into(),
        },
        "add" => widgets::tip(container(anchored(ui::tool(Glyph::Plus, menu == Some(Menu::Add), true).on_press(hover()), |b| open(Menu::Add, b))).id(self::id("add")), tr("Neue Seite, einfügen")),
        "share" => widgets::tip(container(anchored(ui::tool(Glyph::Share, menu == Some(Menu::Share), true).on_press(hover()), |b| open(Menu::Share, b))).id(self::id("share")), tr("Exportieren & teilen")),
        _ => return None,
    })
}

/// Formatting while a text box is typed in (TextTools): bold, italic, code, formula | smaller,
/// larger, delete, done.
fn text_tools<'a>() -> Vec<Element<'a, Message>> {
    let tb = |label: &'static str, font: iced::Font, m: Message, tip: &'static str| -> Element<'a, Message> {
        widgets::tip(ui::round(text(label).size(if label.chars().count() > 2 { 12 } else { 15 }).font(font), TOOL, false).on_press(m), tip)
    };
    vec![
        tb("B", theme::SANS_BOLD, cm(Msg::Wrap("**")), tr("Fett (Strg B)")),
        tb("I", theme::SERIF_MEDIUM, cm(Msg::Wrap("*")), tr("Kursiv (Strg I)")),
        tb("</>", theme::MONO, cm(Msg::Wrap("`")), tr("Code")),
        tb("∑", theme::SANS_MEDIUM, cm(Msg::Wrap("$")), tr("Formel")),
        ui::bar_divider(),
        tb("A−", theme::SANS_MEDIUM, Message::TextSize(-2.0), tr("Kleiner")),
        tb("A+", theme::SANS_MEDIUM, Message::TextSize(2.0), tr("Größer")),
        widgets::tip(ui::tool(Glyph::Trash, false, true).on_press(Message::DeleteText), tr("Textfeld löschen")),
        widgets::tip(ui::tool(Glyph::Check, true, true).on_press(Message::DoneText), tr("Fertig (Esc)")),
    ]
}

/// "Nur lesen · geteilt von …" instead of the tools (a guest who may only read).
fn read_only_note<'a>(app: &'a App, o: &'a Open) -> Element<'a, Message> {
    let owner = app.joined.iter().find(|j| j.notebook == o.id).map(|j| j.owner_name.clone()).unwrap_or_else(|| tr("jemandem").into());
    container(row![ui::glyph(Glyph::Lock, p().muted, 18.0), text(trf("Nur lesen · geteilt von {}", &[&owner])).size(14).color(p().text)].spacing(8).align_y(Alignment::Center)).padding([0, 12]).into()
}

/// One item of the bar by its id (core toolbar.rs): a divider, the text tools (a guest who may
/// only read: the note), a button, the colours …
fn bar_item<'a>(app: &'a App, s: &'a Split, o: &'a Open, id: &str, title_px: f32, read_only: bool) -> Vec<Element<'a, Message>> {
    match id {
        toolbar::DIVIDER => vec![ui::bar_divider()],
        toolbar::TEXT_TOOLS if read_only => vec![read_only_note(app, o)],
        toolbar::TEXT_TOOLS => text_tools(),
        _ => match nav_item(s, o, id, title_px).or_else(|| history_item(app, o, id)) {
            Some(e) => vec![e],
            None => tablet::toolbar::tool_item(app, id),
        },
    }
}

/// The bar over the panes (for the active one), as arranged ("Leiste anpassen", core
/// toolbar.rs): one bar where it fits, else two (by default nav and history, then the pens),
/// centred on the desk; "Immer eine Leiste": one that slides sideways where it doesn't fit. A
/// right click (a finger held) on a spot of it without its own opens the editor.
pub fn bar<'a>(app: &'a App, s: &'a Split) -> Element<'a, Message> {
    let o = s.active_pane();
    let read_only = app.read_only_nb(&o.id);
    // A guest who may only read: the outline's part and share, the note where the tools are.
    let texting = read_only || app.editing.as_ref().is_some_and(|e| e.pane == o.key);
    // The window's width: where the rightmost pane ends (the pages reach the window's edge).
    let width = s.panes.iter().map(|p| p.camera.origin.x + p.camera.viewport.width).fold(0.0, f32::max);
    // A web page right of the notebook: the bar still spans the window (not two rows for half).
    let width = if s.web.is_some() { width.max(app.window.width) } else { width };
    let layout = &app.settings.toolbar;
    let boards = o.pages.pages.iter().any(|p| p.placed.is_board());
    let has = |id: &str| if read_only { toolbar::group(id) == Some(toolbar::Group::Nav) || id == "share" } else { crate::bar_editor::has(id) && (id != "board" || boards) };
    let one = layout.rows(&has, false, texting).into_iter().next().unwrap_or_default();
    let room = width - AROUND - row_w(app, &one, 0.0, read_only);
    let split = layout.rows(&has, true, texting);
    let two = !layout.one_row && width > 0.0 && split.len() > 1 && room < 60.0;
    let rows = if two { split } else { vec![one] };
    // The title takes what its row leaves (it never moves the tools).
    let title_px = match rows.iter().find(|r| r.contains(&"title")) {
        Some(r) if width > 0.0 => (width - AROUND - row_w(app, r, 0.0, read_only) - 8.0).clamp(24.0, 140.0),
        _ => 140.0,
    };
    let render = |row: &[&'static str]| -> Vec<Element<'a, Message>> { row.iter().flat_map(|id| bar_item(app, s, o, id, title_px, read_only)).collect() };
    // (Rows too long for a narrow window flow onto more, unless it is one bar always or they
    // are to slide: "Zu breite Reihen schieben".)
    let slide = |r: &[&'static str]| -> Element<'a, Message> {
        // (A thin scroll bar along its foot for the mouse; fingers and touchpads slide it.)
        scrollable(ui::bar(render(r))).direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(3).scroller_width(3).margin(1))).style(theme::scroll_dark).into()
    };
    let row_of = |r: &[&'static str]| if layout.scroll == Some(true) { slide(r) } else { ui::bar_wrap(render(r)) };
    let bars: Element<'a, Message> = if layout.one_row {
        slide(&rows[0])
    } else if rows.len() > 1 {
        iced::widget::Column::with_children(rows.iter().map(|r| row_of(r))).spacing(6).align_x(Alignment::Center).into()
    } else {
        row_of(&rows[0])
    };
    let bars = crate::bar_editor::held(bars, Message::Bar(crate::bar_editor::Msg::Open(true)));
    // 0.52.0: video downloads' ring beside the bar while no web page shows (the browser's bar
    // has it then).
    let bars: Element<'a, Message> = match crate::ytdlp::ring(app).filter(|_| s.web.is_none()) {
        Some(ring) => row![bars, container(ring).style(ui::bar_style(24.0)).padding(5)].spacing(8).align_y(Alignment::Center).into(),
        None => bars,
    };
    container(bars).padding(Padding { top: 8.0, right: 8.0, bottom: 0.0, left: 8.0 }).center_x(Length::Fill).style(theme::chrome).into()
}

// --- the chips at the bottom right ------------------------------------------------------------

/// One chip at the bottom right of a pane.
enum Chip {
    /// Guests here, someone at the door (strong), or whose notebook this is.
    Guests { label: String, strong: bool, dim: bool },
    /// The tablet: live with it, or whether it is there.
    Live { label: String, on: bool },
    /// Following someone's view: a click stops it (led by the owner: it can't).
    Following { label: String, stop: Option<Message> },
    Zoom(String),
    Page(String),
}

impl Chip {
    fn label(&self) -> &str {
        match self {
            Chip::Guests { label, .. } | Chip::Live { label, .. } | Chip::Following { label, .. } | Chip::Zoom(label) | Chip::Page(label) => label,
        }
    }
    fn width(&self) -> f32 {
        ui::chip_w(self.label()) + if matches!(self, Chip::Zoom(_)) { 18.0 } else { 0.0 }
    }
}

fn chip_list(app: &App, s: &Split, o: &Open) -> Vec<Chip> {
    let mut out = Vec::new();
    let nb = o.id.as_str();
    if let Some(j) = app.joined.iter().find(|j| j.notebook == nb) {
        out.push(Chip::Guests { label: trf("{} Gast bei {}", &[&if j.online { "●" } else { "○" }, &j.owner_name]), strong: false, dim: !j.online });
    } else {
        let knocking: Vec<&crate::live::Guest> = app.waiting.iter().filter(|g| g.notebook == nb).collect();
        let here: Vec<&crate::live::Guest> = app.guests.iter().filter(|g| g.notebook == nb).collect();
        if !knocking.is_empty() {
            let label = if knocking.len() == 1 { trf("● {} wartet", &[&knocking[0].name]) } else { trf("● {} warten", &[&knocking.len()]) };
            out.push(Chip::Guests { label, strong: true, dim: false });
        } else if here.len() == 1 {
            out.push(Chip::Guests { label: format!("● {}", here[0].name), strong: false, dim: false });
        } else if !here.is_empty() {
            out.push(Chip::Guests { label: trf("● {} Gäste", &[&here.len()]), strong: false, dim: false });
        }
    }
    // Live goes with ★.
    if s.main == o.key {
        match &app.live_session {
            Some(l) => out.push(Chip::Live { label: if l.they_follow { trf("● Live · {} · folgt dir", &[&l.name]) } else { trf("● Live · {}", &[&l.name]) }, on: true }),
            None => {
                let online = app.devices.iter().any(|d| d.online);
                out.push(Chip::Live { label: format!("{} {}", if online { "●" } else { "○" }, tr("Tablet")), on: online });
            }
        }
        if let Some(l) = app.live_session.as_ref().filter(|l| l.follow_them) {
            out.push(Chip::Following { label: trf("● Folgt {}", &[&l.name]), stop: Some(Message::FollowThem(false)) });
        } else if let Some(host) = app.follow_host.as_ref().filter(|_| !app.led.contains_key(nb)) {
            // The owner (as a guest) or a guest (as the owner).
            let name = app.joined.iter().find(|j| &j.owner == host).map(|j| j.owner_name.clone()).or_else(|| app.guests.iter().find(|g| &g.device == host).map(|g| g.name.clone())).unwrap_or_default();
            out.push(Chip::Following { label: trf("● Folgt {}", &[&name]), stop: Some(Message::FollowHost(false)) });
        }
    }
    // Led by the owner: no way to stop it here.
    if app.led.contains_key(nb) {
        let name = app.joined.iter().find(|j| j.notebook == nb).map(|j| j.owner_name.clone()).unwrap_or_default();
        out.push(Chip::Following { label: trf("● {} führt", &[&name]), stop: None });
    }
    out.push(Chip::Zoom(format!("{:.0} %", o.camera.zoom * 100.0)));
    if o.pages.total_pages > 0 {
        out.push(Chip::Page(format!("{} / {}", o.pages.current_number(&o.camera), o.pages.total_pages)));
    }
    out
}

/// A chip's words with the dot in front coloured (● red, ○ muted) and the rest in `color`.
fn dotted<'a>(label: &str, color: Color) -> Element<'a, Message> {
    let cased = theme::cased(label);
    match cased.split_once(' ').filter(|(d, _)| *d == "●" || *d == "○") {
        Some((d, rest)) => row![ui::chip_text(d, if d == "●" { p().accent } else { p().muted }), ui::chip_text(&format!(" {rest}"), color)].into(),
        None => ui::chip_text(&cased, color).into(),
    }
}

/// The chips at the bottom right of pane `o` (guests, live, following, zoom, page), each with
/// its menu. In a split they are in the divider's menu instead (they covered the pages).
pub fn chips<'a>(app: &'a App, s: &'a Split, o: &'a Open) -> Element<'a, Message> {
    if s.divided() {
        return Space::new().into();
    }
    container(chip_row(app, s, o)).padding(Padding { top: 18.0, right: 18.0, bottom: chips_bottom(app, o), left: 18.0 }).align_right(Length::Fill).align_bottom(Length::Fill).into()
}

/// The chips of pane `o` in a row (at its bottom right, or in the split's divider menu).
pub fn chip_row<'a>(app: &'a App, s: &'a Split, o: &'a Open) -> iced::widget::Row<'a, Message> {
    let menu = app.chrome.menu.map(|(m, _)| m);
    let mut r = row![].spacing(8).align_y(Alignment::Center);
    for c in chip_list(app, s, o) {
        let e: Element<'a, Message> = match c {
            Chip::Guests { label, strong, dim } => {
                let on = menu == Some(Menu::Guests);
                let color = if strong { p().on_accent } else if on { p().chrome } else if dim { p().muted } else { p().text };
                let words: Element<'a, Message> = if strong { ui::chip_text(&label, color).font(theme::label_font()).into() } else { dotted(&label, color) };
                container(anchored(ui::chip(words, on, strong).on_press(hover()), |b| open(Menu::Guests, b))).id(id("chip-guests")).into()
            }
            Chip::Live { label, on } => {
                let open_now = menu == Some(Menu::Live);
                let color = if open_now { p().chrome } else if on { p().text } else { p().muted };
                widgets::tip(container(anchored(ui::chip(dotted(&label, color), open_now, false).on_press(hover()), |b| open(Menu::Live, b))).id(id("chip-live")), tr("Live mit dem Tablet"))
            }
            Chip::Following { label, stop: Some(stop) } => widgets::tip(ui::chip(ui::chip_text(&label, p().on_accent).font(theme::label_font()), false, true).on_press(stop), tr("Nicht mehr folgen")),
            Chip::Following { label, stop: None } => widgets::tip(ui::chip(ui::chip_text(&label, p().on_accent).font(theme::label_font()), false, true), tr("Deine Ansicht geht mit, bis der Besitzer es beendet")),
            Chip::Zoom(label) => {
                let locked = o.zoom_lock;
                let open_now = menu == Some(Menu::Zoom);
                let fg = if locked || open_now { p().chrome } else { p().muted };
                let words = row![ui::glyph(if locked { Glyph::Lock } else { Glyph::Unlock }, fg, 14.0), ui::chip_text(&label, fg)].spacing(4).align_y(Alignment::Center);
                widgets::tip(
                    container(anchored(ui::chip(words, locked || open_now, false).on_press(hover()), move |_| cm(Msg::ZoomLock(!locked))).on_hold(|b| open(Menu::Zoom, b))).id(id("chip-zoom")),
                    tr("Klick: Zoom sperren · Rechtsklick: Zoom-Menü"),
                )
            }
            Chip::Page(label) => {
                let on = app.page_panel && s.active == o.key;
                widgets::tip(container(anchored(ui::chip(ui::chip_text(&label, if on { p().chrome } else { p().muted }), on, false).on_press(hover()), |b| cm(Msg::PageMenu(b, None)))).id(id("chip-page")), tr("Papier und Format der Seite"))
            }
        };
        r = r.push(e);
    }
    r
}

/// The room under the chips (px): 18, or above the magnifier's strip and its buttons while it
/// lies at the bottom of the pane (as on the tablet).
fn chips_bottom(app: &App, o: &Open) -> f32 {
    let bottom = o.camera.origin.y + o.camera.viewport.height;
    match app.loupe_view() {
        Some((key, strip, _)) if key == o.key && strip.y + strip.height > bottom - 90.0 => (bottom - strip.y + 44.0 + 8.0).max(18.0),
        _ => 18.0,
    }
}

/// Where the outline is on the outline's side of a pane (window px), when it shows.
pub const SIDE_LEFT: f32 = 10.0;
pub const SIDE_TOP: f32 = 8.0;
pub const SIDE_BOTTOM: f32 = 16.0;

/// What floats over pane `o`'s pages and takes the pen like a finger (window px): the outline,
/// the chips.
pub fn floating(app: &App, s: &Split, o: &Open) -> Vec<Rectangle> {
    let c = o.camera;
    if c.viewport.width <= 0.0 {
        return Vec::new();
    }
    let view = Rectangle::new(c.origin, c.viewport);
    let mut out = Vec::new();
    if o.sidebar {
        out.push(Rectangle::new(Point::new(view.x + SIDE_LEFT, view.y + SIDE_TOP), Size::new(sidebar::WIDTH.min((view.width - SIDE_LEFT).max(0.0)), (view.height - SIDE_TOP - SIDE_BOTTOM).max(0.0))));
    }
    // (In a split the chips are in the divider's menu.)
    if !s.divided() {
        let list = chip_list(app, s, o);
        let w: f32 = list.iter().map(Chip::width).sum::<f32>() + 8.0 * list.len().saturating_sub(1) as f32;
        out.push(Rectangle::new(Point::new(view.x + view.width - 18.0 - w, view.y + view.height - chips_bottom(app, o) - 28.0), Size::new(w, 28.0)));
    }
    out
}

// --- menus and dialogs ------------------------------------------------------------------------

/// The page chip's place, or where it would be (the page menu opened by a key or the palette).
fn page_anchor(app: &App, o: &Open) -> Rectangle {
    let c = o.camera;
    let view = Rectangle::new(c.origin, c.viewport);
    // Clicked in another window size (or another pane): where the chip is now. (In a split
    // the chip is in the divider's menu, which may lie over the other pane.)
    let divided = matches!(&app.screen, Screen::Notebook(s) if s.divided());
    app.chrome.page_at.filter(|r| divided || view.contains(r.center())).unwrap_or_else(|| Rectangle::new(Point::new(view.x + view.width - 80.0, view.y + view.height - 46.0), Size::new(62.0, 28.0)))
}

/// The menus and dialogs over the notebook (`base`): the open menu at its control, the page
/// menu, the export & share dialog, history, guests, PDF import. Nothing under them gets the
/// pointer; a click beside a menu closes it. Always the same layers (empty when nothing is
/// open), so the notebook under them keeps its state (the outline's scroll, a text's cursor).
pub fn layers<'a>(app: &'a App, s: &'a Split, base: Element<'a, Message>) -> Element<'a, Message> {
    let o = s.active_pane();
    // A dialog: the screen dimmed (a click on it closes), the card in the middle.
    let modal = |panel: Element<'a, Message>, close: Message| -> (Element<'a, Message>, Element<'a, Message>) {
        (
            iced::widget::opaque(iced::widget::mouse_area(container(Space::new()).width(Length::Fill).height(Length::Fill).style(theme::scrim)).on_press(close)),
            container(iced::widget::opaque(panel)).center(Length::Fill).padding(24).into(),
        )
    };
    let menu = |card: Element<'a, Message>, at: Rectangle, close: Message| -> (Element<'a, Message>, Element<'a, Message>) { (dismiss(close).into(), popup(at, card).into()) };
    let card = app.chrome.menu.and_then(|(m, at)| {
        let card = match m {
            Menu::Share => Some(share_menu(app, o)),
            Menu::Add => Some(add_menu(app, o)),
            Menu::Zoom => Some(zoom_menu(app, o)),
            Menu::Live => Some(live_menu(app)),
            Menu::Guests => Some(guests_menu(app, o)),
            Menu::Hold => Some(hold_menu(app, o, at.center())),
            Menu::Laser => Some(crate::laser_ui::menu(app)),
            _ => tablet::toolbar::menu(app, m),
        };
        card.map(|c| (c, at))
    });
    let (under, over) = if let Some(list) = &app.history {
        modal(history_dialog(list), Message::ShowHistory(false))
    } else if let Some(list) = &app.quellen {
        // pkg2 Q
        modal(crate::web::fromweb::quellen_dialog(list), Message::Quellen(crate::web::fromweb::Quellen::Close))
    } else if let Some(invites) = &app.share {
        modal(app.share_panel(invites), Message::ShowShare(false))
    } else if app.show_pdf_import {
        modal(pdf_dialog(app), Message::ShowPdfImport(false))
    } else if app.bar_edit.open {
        modal(crate::bar_editor::dialog(app), Message::Bar(crate::bar_editor::Msg::Open(false)))
    } else if app.picture.open {
        modal(crate::images::dialog(app), Message::Picture(crate::images::Msg::Close))
    } else if let Some(d) = &app.webpages.dialog {
        modal(crate::webpages::dialog(d), Message::WebPage(crate::webpages::Msg::Cancel))
    } else if let Some((card, at)) = crate::webpages::menu(app) {
        menu(card, at, Message::WebPage(crate::webpages::Msg::Menu(None)))
    } else if let Some((card, at)) = card {
        menu(card, at, cm(Msg::Close))
    } else if app.page_panel {
        menu(page_menu(app, o), page_anchor(app, o), Message::ShowPage(false))
    } else {
        (Space::new().into(), Space::new().into())
    };
    // A colour being dragged to fill: a drop of it under the pointer.
    let drop: Element<'a, Message> = match app.chrome.color_drag {
        Some((c, at)) => {
            let fill = pages::argb(c | 0xFF00_0000);
            let dark = 0.2126 * fill.r + 0.7152 * fill.g + 0.0722 * fill.b < 0.5;
            let mark = container(ui::glyph(Glyph::Bucket, if dark { Color::WHITE } else { Color::BLACK }, 20.0)).center(40).style(move |_: &Theme| container::Style {
                background: Some(fill.into()),
                border: iced::Border { color: p().text, width: 3.0, radius: 20.0.into() },
                shadow: iced::Shadow { color: theme::alpha(Color::BLACK, 0.35), offset: iced::Vector::new(0.0, 3.0), blur_radius: 10.0 },
                ..Default::default()
            });
            iced::widget::pin(mark).x(at.x - 20.0).y(at.y - 20.0).into()
        }
        None => Space::new().into(),
    };
    stack![base, under, over, drop].into()
}

/// "+": a page below, left or right of the one in view, a text page, a board, a group; things to
/// put on the page (a PDF, a graph, the notes beside the page, what was copied); the paper new
/// pages get.
fn add_menu<'a>(app: &'a App, o: &'a Open) -> Element<'a, Message> {
    let tablet = crate::mode() == crate::Mode::Tablet;
    let a = |w: Add| Some(cm(Msg::Add(w)));
    let mut col = column![
        ui::section(tr("Neue Seite")),
        ui::tile_rows(vec![
            (Glyph::Down, tr("Darunter").to_string(), a(Add::Below)),
            (Glyph::Left, tr("Links").to_string(), a(Add::Left)),
            (Glyph::Right, tr("Rechts").to_string(), a(Add::Right)),
            (Glyph::Text, tr("Textseite").to_string(), a(Add::Text)),
            (Glyph::Board, "Board".to_string(), a(Add::Board)),
            (Glyph::Group, tr("Gruppe").to_string(), a(Add::Group)),
        ]),
        ui::section(trc("insert", "Einfügen")),
    ];
    let notes_on = o.text_page.as_ref().is_some_and(|t| t.docked);
    let mut things = vec![(Glyph::Pdf, "PDF".to_string(), Some(Message::ShowPdfImport(true))), (Glyph::Picture, tr("Bild").to_string(), Some(Message::Picture(crate::images::Msg::Open(None)))), (Glyph::Plot, tr("Graph").to_string(), Some(Message::InsertPlot)), (Glyph::Text, if notes_on { tr("Notizen zu") } else { tr("Notizen") }.to_string(), Some(Message::ToggleNotes))];
    if tablet && !app.tablet.clip_is_empty() {
        things.push((Glyph::Paste, tr("Einfügen").to_string(), Some(Message::Tablet(tablet::Msg::Paste))));
    }
    // A web page beside the notebook, at the search's page, the address bar ready for typing.
    things.push((Glyph::Globe, "Browser".to_string(), Some(Message::Web(crate::web::pane::Msg::Start))));
    // A live web page as a page of the notebook (webpages.rs).
    things.push(crate::webpages::add_item());
    // pkg2 V: a video page (video/).
    things.push((Glyph::Video, tr("Video").to_string(), Some(Message::Video(crate::video::Msg::Ask(true)))));
    col = col.push(ui::tile_rows(things));
    col = col.push(ui::section(tr("Papier für neue Seiten")));
    let now = new_paper(app, o);
    let mut papers = row![].spacing(8);
    for (b, label) in papers_list() {
        papers = papers.push(paper_choice(b, label, now == b, cm(Msg::Paper(b))));
    }
    col = col.push(container(papers).padding([4, 14]));
    ui::menu(360.0, vec![col.into()])
}

fn papers_list() -> [(Background, &'static str); 5] {
    [(Background::Blank, tr("Leer")), (Background::Lines, tr("Linien")), (Background::Grid, tr("Kästchen")), (Background::Dots, trc("paper", "Punkte")), (Background::Cornell, "Cornell")]
}

/// The paper "+" gives a new page: the one picked there, else the page in view's (a plain page),
/// else the notebook's first plain page's, else the paper new notebooks get.
fn new_paper(app: &App, o: &Open) -> Background {
    if let Some(b) = app.chrome.paper {
        return b;
    }
    let plain = |p: &n0te_core::layout::Placed| p.spec.pdf.is_none() && !p.is_board() && !p.spec.is_web() && p.spec.background != Background::Text;
    let current = o.pages.index_of_number(o.pages.current_number(&o.camera)).map(|i| &o.pages.pages[i].placed).filter(|p| plain(p));
    current.or_else(|| o.pages.pages.iter().map(|p| &p.placed).find(|p| p.side == 0 && plain(p))).map(|p| p.spec.background).unwrap_or(app.new_paper)
}

/// A paper to pick: a little sheet with its lines, its name under it.
fn paper_choice<'a>(b: Background, label: &str, on: bool, m: Message) -> Element<'a, Message> {
    let sheet = canvas(Paper { b, on }).width(44).height(58);
    let words = text(label.to_string()).size(10).color(if on { p().text } else { p().muted });
    iced::widget::button(column![sheet, words].spacing(4).align_x(Alignment::Center)).padding(4).on_press(m).style(ui::item_style(false)).into()
}

struct Paper {
    b: Background,
    on: bool,
}

impl canvas::Program<Message> for Paper {
    type State = ();

    fn draw(&self, _state: &(), renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        let sheet = canvas::Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 6.0.into());
        f.fill(&sheet, p().paper);
        let line = Color::from_rgb8(0xCB, 0xD2, 0xDD);
        let st = 6.0;
        let thin = canvas::Stroke::default().with_color(line).with_width(1.0);
        match self.b {
            Background::Lines => {
                let mut y = st * 1.5;
                while y < h {
                    f.stroke(&canvas::Path::line(Point::new(0.0, y), Point::new(w, y)), thin);
                    y += st;
                }
            }
            Background::Grid => {
                let mut x = st;
                while x < w {
                    f.stroke(&canvas::Path::line(Point::new(x, 0.0), Point::new(x, h)), thin);
                    x += st;
                }
                let mut y = st;
                while y < h {
                    f.stroke(&canvas::Path::line(Point::new(0.0, y), Point::new(w, y)), thin);
                    y += st;
                }
            }
            Background::Dots => {
                let mut x = st;
                while x < w {
                    let mut y = st;
                    while y < h {
                        f.fill(&canvas::Path::circle(Point::new(x, y), 0.8), line);
                        y += st;
                    }
                    x += st;
                }
            }
            Background::Cornell => {
                let red = Color::from_rgba8(0xD7, 0x19, 0x21, 0.6);
                let s = canvas::Stroke::default().with_color(red).with_width(1.5);
                f.stroke(&canvas::Path::line(Point::new(w * 0.28, h * 0.1), Point::new(w * 0.28, h * 0.78)), s);
                f.stroke(&canvas::Path::line(Point::new(0.0, h * 0.78), Point::new(w, h * 0.78)), s);
            }
            _ => {}
        }
        if self.on {
            f.stroke(&canvas::Path::rounded_rectangle(Point::new(1.0, 1.0), Size::new(w - 2.0, h - 2.0), 5.0.into()), canvas::Stroke::default().with_color(p().accent).with_width(2.0));
        }
        vec![f.into_geometry()]
    }
}

/// A right click on the page (Android's finger held on it): a light bar of what can go there —
/// paste, a text box, a graph, space, the magnifier, the page's menu.
fn hold_menu<'a>(app: &'a App, o: &'a Open, at: Point) -> Element<'a, Message> {
    let run = |m: Message| cm(Msg::Run(Box::new(m)));
    let read_only = app.read_only_nb(&o.id);
    let view = Rectangle::new(o.camera.origin, o.camera.viewport);
    let p = o.camera.to_page(view, at);
    let page = o.pages.sheet_at(p.x, p.y);
    let mut r = row![].spacing(2).align_y(Alignment::Center);
    if !app.tablet.clip_is_empty() && !read_only {
        r = r.push(ui::labeled_btn(Glyph::Paste, tr("Einfügen"), run(Message::Tablet(tablet::Msg::Paste))));
    }
    if let Some(page) = page.filter(|_| !read_only) {
        let text_page = page.spec.background == Background::Text;
        if !page.is_board() {
            r = r.push(ui::labeled_btn(Glyph::Text, tr("Text"), run(Message::NewText(page.sheet_id.clone(), p.x - page.rect.x0, p.y - page.rect.y0))));
        }
        if !text_page {
            r = r.push(ui::labeled_btn(Glyph::Plot, tr("Graph"), run(Message::InsertPlot)));
            r = r.push(ui::labeled_btn(Glyph::Picture, tr("Bild"), run(Message::Picture(crate::images::Msg::Open(Some(at))))));
        }
        if !text_page && !page.is_board() {
            r = r.push(ui::labeled_btn(Glyph::Space, tr("Platz"), run(Message::Tablet(tablet::Msg::Tool(tablet::Tool::Space)))));
        }
        if app.tablet.loupe.is_none() && o.pages.board.is_none() {
            r = r.push(ui::labeled_btn(Glyph::Loupe, tr("Lupe"), run(Message::Tablet(tablet::Msg::Loupe(true)))));
        }
        r = r.push(ui::bar_divider());
        r = r.push(ui::labeled_btn(Glyph::Menu, tr("Seite"), cm(Msg::PageMenu(Rectangle::new(Point::new(at.x - 4.0, at.y - 4.0), Size::new(8.0, 8.0)), Some(page.node.clone())))));
    }
    container(r).padding([8, 8]).style(ui::menu_style).into()
}

/// "AN" / "AUS" at the end of a switch item.
fn on_off(on: bool) -> &'static str {
    if on { tr("AN") } else { tr("AUS") }
}

/// The zoom: lock it, fit the page, a few zooms.
fn zoom_menu<'a>(app: &'a App, o: &'a Open) -> Element<'a, Message> {
    let zoom = (o.camera.zoom * 100.0).round() as i32;
    let locked = o.zoom_lock;
    let mut presets = row![].spacing(6);
    for z in [50, 75, 100, 150, 200, 300] {
        presets = presets.push(ui::small_choice(&z.to_string(), zoom == z).on_press(cm(Msg::ZoomTo(z as f32 / 100.0))));
    }
    ui::menu(
        340.0,
        vec![
            ui::section(tr("Zoom")),
            ui::item(if locked { Glyph::Unlock } else { Glyph::Lock }, if locked { tr("Entsperren") } else { tr("Zoom sperren") }, None, cm(Msg::ZoomLock(!locked))),
            ui::divider(),
            ui::item(Glyph::Page, tr("Ganze Seite"), None, cm(Msg::Fit(true))),
            ui::item(Glyph::Right, tr("Seitenbreite"), None, cm(Msg::Fit(false))),
            ui::divider(),
            container(presets).padding([6, 14]).into(),
        ]
        .into_iter()
        .chain(crate::slides::menu_items(app, o))
        .collect(),
    )
}

/// Live with the tablet: start it, follow either way, its frame, end it.
fn live_menu(app: &App) -> Element<'_, Message> {
    let online = app.devices.iter().find(|d| d.online);
    let mut items = Vec::new();
    match (&app.live_session, online) {
        (Some(l), _) => {
            items.push(ui::section(&trf("Live mit {}", &[&l.name])));
            items.push(ui::item(Glyph::Hand, tr("Ansicht folgt dem Tablet"), Some(on_off(l.follow_them)), Message::FollowThem(!l.follow_them)));
            items.push(ui::item(Glyph::Page, tr("Rahmen zeigen"), Some(on_off(app.settings.remote_frame)), Message::RemoteFrame(!app.settings.remote_frame)));
            items.push(ui::item(Glyph::Send, tr("Tablet folgt mir"), Some(on_off(l.they_follow)), Message::TheyFollow(!l.they_follow)));
            items.push(ui::divider());
            items.push(ui::item_danger(Glyph::Close, tr("Live beenden"), Message::StopLive));
        }
        (None, Some(d)) => {
            items.push(ui::section(&trf("{} · verbunden", &[&d.name])));
            items.push(ui::item(Glyph::Laptop, tr("Live starten"), None, Message::StartLive));
            items.push(ui::item(Glyph::Page, tr("Rahmen zeigen"), Some(on_off(app.settings.remote_frame)), Message::RemoteFrame(!app.settings.remote_frame)));
            items.push(ui::note(tr("Das Tablet öffnet dieses Notizbuch; Striche, Laser und Ausschnitt gehen live hin und her.")));
        }
        (None, None) => {
            items.push(ui::section(tr("Tablet · nicht verbunden")));
            items.push(ui::note(tr("Kein Gerät online: Tablet koppeln (Einstellungen) und n0te dort öffnen")));
            items.push(ui::item(Glyph::Laptop, tr("Live starten"), None, Message::StartLive));
        }
    }
    ui::menu(320.0, items)
}

/// A person in the guests menu: the initial in a coloured circle, the name, a quiet note, what
/// follows at its end; the whole row clickable when `on` is set.
fn person_row<'a>(name: &str, note: Option<&str>, on: Option<Message>, end: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let tint = crate::shelf::tag_colour(name);
    let letter = name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "?".into());
    let avatar = container(text(letter).size(12).font(theme::SANS_BOLD).color(Color::WHITE)).center(28).style(move |_: &Theme| container::Style {
        background: Some(tint.into()),
        border: iced::Border { radius: 14.0.into(), ..Default::default() },
        ..Default::default()
    });
    // With buttons at its end the note goes under the name; a long name is cut short: all
    // stays inside the small menu.
    let under = end.len() > 1;
    let words: Element<'a, Message> = match note {
        Some(n) if under => column![text(crate::library::fit(name, 16)).size(14).wrapping(text::Wrapping::None), text(n.to_string()).size(11).color(p().muted).wrapping(text::Wrapping::None)].into(),
        Some(n) => row![text(crate::library::fit(name, 14)).size(14).wrapping(text::Wrapping::None), text(n.to_string()).size(12).color(p().muted).wrapping(text::Wrapping::None)].spacing(8).align_y(Alignment::Center).into(),
        None => text(crate::library::fit(name, 18)).size(14).wrapping(text::Wrapping::None).into(),
    };
    let mut r = row![avatar, words].spacing(8).align_y(Alignment::Center);
    r = r.push(Space::new().width(Length::Fill));
    for e in end {
        r = r.push(e);
    }
    iced::widget::button(r).padding(Padding { top: 6.0, right: 10.0, bottom: 6.0, left: 12.0 }).width(Length::Fill).on_press_maybe(on).style(ui::item_style(false)).into()
}

/// A round icon button in a person's row (✓ in the accent: let in; ✕: not).
fn round_btn<'a>(g: Glyph, accent: bool, on: Message) -> Element<'a, Message> {
    let fg = if accent { p().on_accent } else { p().text };
    iced::widget::button(container(ui::glyph(g, fg, 16.0)).center(30)).padding(0).width(30).height(30).on_press(on).style(move |_, _| iced::widget::button::Style {
        background: Some(if accent { p().accent } else { p().surface_2 }.into()),
        border: iced::Border { radius: 15.0.into(), ..Default::default() },
        text_color: fg,
        ..Default::default()
    })
    .into()
}

/// The guests chip's menu (0.53.0, small, Android's): who waits (✓ lets in, ✕ not), who is in
/// (a click: that guest's own menu in place — go there, bring here, following); everyone
/// follows me, all to me, invites. As a guest: jump to the owner, follow, the owner's frame.
fn guests_menu<'a>(app: &'a App, o: &'a Open) -> Element<'a, Message> {
    let nb = o.id.as_str();
    let mut items: Vec<Element<'a, Message>> = Vec::new();
    if let Some(j) = app.joined.iter().find(|j| j.notebook == nb) {
        let name = j.owner_name.clone();
        items.push(ui::item(Glyph::ArrowRight, &trf("Zu {} springen", &[&name]), None, Message::JumpTo(j.owner.clone())));
        let follows = app.follow_host.is_some();
        // Led by the owner: on, and only the owner ends it.
        if app.led.contains_key(nb) {
            items.push(ui::switch_item(Some(Glyph::Hand), &trf("{} führt", &[&name]), true, cm(Msg::Hover)));
        } else {
            items.push(ui::switch_item(Some(Glyph::Hand), &trf("{} folgen", &[&name]), follows, Message::FollowHost(!follows)));
        }
        items.push(ui::switch_item(Some(Glyph::Page), &trf("Rahmen von {} zeigen", &[&name]), app.settings.guest_frames, Message::GuestFrames(!app.settings.guest_frames)));
        return ui::compact(items);
    }
    let here: Vec<&crate::live::Guest> = app.guests.iter().filter(|g| g.notebook == nb).collect();
    let (all, one) = app.leading.get(nb).cloned().unwrap_or_default();
    // One guest's own menu, in place.
    if let Some(g) = here.iter().find(|g| app.chrome.guest_sub.as_deref() == Some(g.device.as_str())) {
        items.push(ui::back_item(&g.name, cm(Msg::GuestSub(None))));
        items.push(ui::item(Glyph::ArrowRight, &trf("Zu {} springen", &[&g.name]), None, cm(Msg::Run(Box::new(Message::JumpTo(g.device.clone()))))));
        items.push(container(ui::item(Glyph::Hand, tr("Zu mir holen"), None, cm(Msg::Run(Box::new(Message::Summon(Some(g.device.clone()))))))).id(id("guest-summon")).into());
        items.push(ui::section(tr("Folgen")));
        let following = app.follow_host.as_deref() == Some(g.device.as_str());
        let led = all || one.contains(&g.device);
        let now = if led { 2 } else if following { 1 } else { 0 };
        let dev = g.device.clone();
        items.push(ui::seg(&[tr("Aus"), tr("Ich folge"), tr("Folgt mir")], now, move |i| cm(Msg::GuestMode(dev.clone(), i)), Some(&|i: usize| id(&format!("guest-mode-{i}")))));
        return ui::compact(items);
    }
    for g in app.waiting.iter().filter(|g| g.notebook == nb) {
        let end = vec![round_btn(Glyph::Close, false, Message::Admit(g.device.clone(), false)), round_btn(Glyph::Check, true, Message::Admit(g.device.clone(), true))];
        items.push(person_row(&g.name, Some(tr("möchte herein")), None, end));
    }
    if !here.is_empty() {
        items.push(ui::section(&trf("Im Notizbuch · {}", &[&here.len()])));
    }
    for g in &here {
        let note = if g.write { tr("schreibt") } else { tr("liest") };
        let row = person_row(&g.name, Some(note), Some(cm(Msg::GuestSub(Some(g.device.clone())))), vec![ui::glyph(Glyph::Forward, p().muted, 14.0)]);
        items.push(container(row).id(id(&format!("guest-{}", g.device))).into());
    }
    if !items.is_empty() {
        items.push(ui::divider());
    }
    if !here.is_empty() {
        items.push(container(ui::switch_item(None, tr("Alle folgen mir"), all, Message::Lead(None, !all))).id(id("guests-all-follow")).into());
    }
    if here.len() > 1 {
        items.push(ui::item(Glyph::Hand, tr("Alle zu mir holen"), None, cm(Msg::Run(Box::new(Message::Summon(None))))));
    }
    items.push(container(ui::item(Glyph::Plus, tr("Einladen und verwalten …"), None, cm(Msg::Run(Box::new(Message::ShowShare(true)))))).id(id("guests-manage")).into());
    ui::compact(items)
}

/// Which step of the share menu shows (0.53.0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShareSub {
    /// The notebook as a `.n0te` file.
    File,
    /// Where side pages go, videos in the PDF.
    Pdf,
}

/// A choice in a small menu: its name, a quiet note, a check at its end when it is the one
/// picked (the icon's place left empty so the names line up); `None`: can't be picked now.
fn picked<'a>(title: &str, on: bool, note: Option<&str>, msg: Option<Message>) -> Element<'a, Message> {
    let fg = if msg.is_some() { p().text } else { theme::alpha(p().text, 0.4) };
    let mut r = row![Space::new().width(19), text(title.to_string()).size(14).color(fg).wrapping(text::Wrapping::None).width(Length::Fill)].spacing(14).align_y(Alignment::Center);
    if let Some(n) = note {
        r = r.push(text(n.to_string()).size(12).font(theme::meta_font()).color(p().muted).wrapping(text::Wrapping::None));
    }
    if on {
        r = r.push(ui::glyph(Glyph::Check, p().accent, 16.0));
    }
    iced::widget::button(r).padding([9, 16]).width(Length::Fill).on_press_maybe(msg).style(ui::item_style(false)).into()
}

/// Teilen & Exportieren (0.53.0: Android's small menu at the share button instead of a dialog):
/// the PDF of everything, of the page in view or of pages picked (the picker shows them) as
/// icons; guests, presenting; the notebook's file and the PDF's options a step further in; the
/// sources and the history.
fn share_menu<'a>(app: &'a App, o: &'a Open) -> Element<'a, Message> {
    let run = |m: Message| cm(Msg::Run(Box::new(m)));
    let at_end = app.settings.export_sides_at_end;
    let videos = o.nb.videos();
    let e = app.video.export;
    let mode = if e.playable { 2 } else if e.attach { 1 } else { 0 };
    let named = |el: Element<'a, Message>, name: &str| -> Element<'a, Message> { container(el).id(id(name)).into() };
    let mut items: Vec<Element<'a, Message>> = Vec::new();
    match app.chrome.share_sub {
        Some(ShareSub::File) => {
            items.push(ui::back_item(tr(".n0te-Datei"), cm(Msg::ShareSub(None))));
            items.push(named(ui::item(Glyph::Down, tr("Exportieren"), None, run(Message::ExportBundle(o.id.clone()))), "share-export"));
            if crate::app::n0bridge_installed() {
                items.push(ui::item(Glyph::Send, tr("An das Tablet schicken"), None, run(Message::SendToTablet)));
            }
        }
        Some(ShareSub::Pdf) => {
            items.push(ui::back_item(tr("PDF-Optionen"), cm(Msg::ShareSub(None))));
            items.push(ui::section(tr("Seitenblätter")));
            items.push(named(picked(tr("Direkt nach ihrer Seite"), !at_end, None, Some(Message::ExportSidesAtEnd(false))), "share-sides-inline"));
            items.push(named(picked(tr("Am Ende"), at_end, None, Some(Message::ExportSidesAtEnd(true))), "share-sides-end"));
            if !videos.is_empty() {
                let bytes: u64 = videos.iter().filter_map(|v| v.file.as_ref()).map(|f| f.bytes).sum();
                let set = |links: bool, attach: bool, playable: bool| Message::Video(crate::video::Msg::Export(crate::video::ExportVideos { links, attach, playable }));
                items.push(ui::section(tr("Videos")));
                // How much bigger the PDF gets with the files.
                let mb = (bytes > 0).then(|| format!("{} MB", bytes.div_ceil(1 << 20)));
                items.push(picked(tr("Standbild + Link"), mode == 0, None, Some(set(true, false, false))));
                items.push(picked(tr("+ Video als Anhang"), mode == 1, mb.as_deref(), (bytes > 0).then(|| set(true, true, false))));
                items.push(picked(tr("+ In Acrobat abspielbar"), mode == 2, None, (bytes > 0).then(|| set(true, true, true))));
            }
        }
        None => {
            items.push(ui::icon_row(vec![
                named(ui::icon_cell(Glyph::Pdf, tr("Ganzes PDF"), false, false, Some(cm(Msg::Export(ExportWhat::All)))), "share-all"),
                named(ui::icon_cell(Glyph::Page, tr("Diese Seite"), false, false, Some(cm(Msg::Export(ExportWhat::Current)))), "share-page"),
                named(ui::icon_cell(Glyph::Grid, tr("Auswählen"), false, false, Some(cm(Msg::PickPages))), "share-pick"),
            ]));
            items.push(ui::divider());
            // Not in someone else's notebook: only its owner invites.
            if !app.joined.iter().any(|j| j.notebook == o.id) {
                let here = app.guests.iter().filter(|g| g.notebook == o.id).count();
                let note = (here > 0).then(|| trf("{} da", &[&here]));
                items.push(named(ui::item(Glyph::Share, tr("Gäste einladen"), note.as_deref(), run(Message::ShowShare(true))), "share-guests"));
            }
            items.push(named(ui::item(Glyph::Play, tr("Präsentieren"), None, run(Message::Slides(crate::slides::Msg::Start(true)))), "share-present"));
            items.push(ui::divider());
            items.push(named(ui::item_more(Glyph::Book, tr(".n0te-Datei"), None, cm(Msg::ShareSub(Some(ShareSub::File)))), "share-file"));
            let mut note = Vec::new();
            if at_end {
                note.push(tr("Am Ende"));
            }
            if !videos.is_empty() && mode > 0 {
                note.push(if mode == 1 { tr("Anhang") } else { "Acrobat" });
            }
            let note = note.join(" · ");
            items.push(named(ui::item_more(Glyph::Pdf, tr("PDF-Optionen"), (!note.is_empty()).then_some(note.as_str()), cm(Msg::ShareSub(Some(ShareSub::Pdf)))), "share-pdf"));
            // pkg2 Q
            items.push(container(ui::item(Glyph::Link, tr("Quellen"), None, run(Message::Quellen(crate::web::fromweb::Quellen::Open)))).id(iced::widget::Id::new("n0te-quellen")).into());
            items.push(named(ui::item(Glyph::Clock, tr("Verlauf"), None, run(Message::ShowHistory(true))), "share-history"));
        }
    }
    ui::compact(items)
}

/// The history: checkpoints of this notebook; restoring makes a copy.
fn history_dialog(list: &[(u64, String)]) -> Element<'_, Message> {
    let head = row![theme::heading(tr("Verlauf"), 22.0), Space::new().width(Length::Fill), ui::btn(tr("Schließen"), Kind::Quiet).on_press(Message::ShowHistory(false))].align_y(Alignment::Center);
    let mut col = column![
        head,
        text(tr("Der Sync-Dienst sichert alle 5 Minuten. Ältere Stände werden ausgedünnt: alles der letzten Stunde, stündlich für einen Tag, täglich für 30 Tage, danach wöchentlich.")).size(12).color(p().muted),
    ]
    .spacing(12);
    if list.is_empty() {
        col = col.push(text(tr("Noch keine Stände gesichert.")).size(13).color(p().muted));
    }
    let mut rows = column![].spacing(2);
    for (at, label) in list.iter().rev() {
        rows = rows.push(row![text(label.clone()).font(theme::meta_font()).size(12.5).width(Length::Fill), ui::btn(tr("Als Kopie wiederherstellen"), Kind::Quiet).on_press(Message::Restore(*at))].align_y(Alignment::Center));
    }
    col = col.push(scrollable(rows).spacing(8).style(theme::scroll_dark).height(Length::Fixed(320.0)));
    container(col).padding(24).width(640).style(theme::panel).into()
}

/// PDFs to insert after the page in view (Downloads, Documents); a file dropped on the window
/// works too.
fn pdf_dialog(app: &App) -> Element<'_, Message> {
    // Where the pages go, "Datei wählen …", the PDFs with their first pages (pdf_pick.rs).
    crate::pdf_pick::dialog(app)
}

/// The page chip's menu: the page in view's paper and format (also for every page), renaming,
/// deleting.
fn page_menu<'a>(app: &'a App, o: &'a Open) -> Element<'a, Message> {
    let current = o.pages.current_number(&o.camera);
    let mut items: Vec<Element<'a, Message>> = Vec::new();
    // The sheet held (hold menu) or in focus: a side sheet is meant on its own, never its row.
    let Some(target) = app.page_target() else {
        return ui::menu(400.0, vec![ui::section(&trf("Seite {}", &[&current]))]);
    };
    let (node, spec, side) = (target.node.clone(), target.spec.clone(), target.side);
    let heading = match side {
        _ if spec.is_board() => "Board".to_string(),
        s if s < 0 => trf("Seite {} · links", &[&target.label()]),
        s if s > 0 => trf("Seite {} · rechts", &[&target.label()]),
        _ => trf("Seite {}", &[&target.number]),
    };
    let sides = if side == 0 { o.pages.pages.iter().filter(|p| p.placed.main_node == node && p.placed.side != 0).count() } else { 0 };
    items.push(ui::section(&heading));
    // A board becomes ordinary pages (board_pages.rs): the menu's last item.
    let to_pages = spec.is_board().then(|| o.pages.pages.iter().find(|p| p.placed.node == node).map(|p| Message::BoardPages(crate::board_pages::Msg::Open(node.clone(), p.placed.sheet_id.clone())))).flatten();
    if app.read_only() {
        items.push(ui::note(tr("Nur lesen: Papier und Format ändert, wer dich eingeladen hat.")));
        return ui::menu(400.0, items);
    }
    if spec.pdf.is_some() {
        items.push(ui::note(&trf("PDF-Seite: Hintergrund und Format ({}) kommen aus der PDF.", &[&sidebar::format_name(spec.width, spec.height)])));
    } else if spec.is_board() {
        items.push(ui::note(tr("Ein Board ist unendlich groß, mit Punktraster.")));
    } else {
        let text_page = spec.background == Background::Text;
        if !text_page {
            items.push(ui::section(tr("Papier")));
            let mut papers = row![].spacing(8);
            for (b, label) in papers_list() {
                papers = papers.push(paper_choice(b, label, spec.background == b, Message::PagePaper(b)));
            }
            items.push(container(papers).padding([4, 14]).into());
        }
        items.push(ui::section("Format"));
        items.push(container(format_picker(app, spec.width, spec.height)).padding(Padding { top: 2.0, right: 16.0, bottom: 6.0, left: 16.0 }).into());
        items.push(ui::item(Glyph::Page, tr("Für alle Seiten übernehmen"), None, Message::PageToAll));
    }
    if side == 0 {
        items.push(ui::divider());
        let rename = Message::Outline(sidebar::Msg::Rename(node.clone()));
        items.push(ui::item(Glyph::Menu, tr("Umbenennen …"), None, rename));
    }
    // This page beside what an own device shows (a split there); not in a notebook of someone else.
    if !app.joined.iter().any(|j| j.notebook == o.id) {
        for d in app.devices.iter().filter(|d| d.online) {
            items.push(ui::item(Glyph::Split, &trf("Auf {} daneben öffnen", &[&d.name]), None, Message::OpenBesideOn(d.id.clone(), target.sheet_id.clone())));
        }
    }
    // Turned for real: what is on it turns too, a PDF's page as well (Hoch/Quer only changes the format).
    if !spec.is_board() {
        items.push(ui::divider());
        items.push(ui::item(Glyph::Reload, tr("Seite drehen ↻"), Some("Strg+R"), Message::TurnPages(vec![node.clone()], 1)));
        items.push(ui::item(Glyph::Undo, tr("Zurückdrehen ↺"), None, Message::TurnPages(vec![node.clone()], -1)));
    }
    items.push(ui::divider());
    if side == 0 && o.pages.mains().len() <= 1 {
        items.push(ui::note(tr("Die letzte Seite eines Notizbuchs bleibt.")));
    } else {
        let sure = o.outline.asked.as_deref() == Some(node.as_str());
        let label = match (sure, sides) {
            (true, 0) => tr("Wirklich löschen?").to_string(),
            (true, 1) => tr("Wirklich löschen? Mit 1 Seitenblatt").to_string(),
            (true, n) => trf("Wirklich löschen? Mit {} Seitenblättern", &[&n]),
            (false, _) if spec.is_board() => tr("Board löschen").to_string(),
            (false, _) if side != 0 => tr("Seitenblatt löschen").to_string(),
            (false, _) => tr("Seite löschen").to_string(),
        };
        items.push(ui::item_danger(Glyph::Trash, &label, Message::Outline(sidebar::Msg::Delete(node))));
    }
    if let Some(m) = to_pages {
        items.push(ui::divider());
        items.push(ui::item(Glyph::Grid, tr("In Seiten umwandeln …"), None, m));
    }
    ui::menu(400.0, items)
}

/// Upright or landscape, a format, or a size of its own in mm (compact, for the page menu).
fn format_picker<'a>(app: &'a App, w: f32, h: f32) -> Element<'a, Message> {
    let landscape = w > h;
    let square = (w - h).abs() < 1.0;
    let found = format::find(w, h).map(|(f, _)| f.id);
    let upright = format::oriented(w, h, false);
    let turned = format::oriented(w, h, true);
    let turn = |label: &str, on: bool, m: Option<Message>| ui::small_choice(label, on).on_press_maybe(m);
    let turns = row![
        turn(tr("Hoch"), !landscape, (!square && landscape).then_some(Message::PageSize(upright.0, upright.1))),
        turn(tr("Quer"), landscape, (!square && !landscape).then_some(Message::PageSize(turned.0, turned.1))),
        text(format!("{:.0} × {:.0} mm", format::pt_to_mm(w), format::pt_to_mm(h))).font(theme::meta_font()).size(12).color(p().muted),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let mut names = row![].spacing(6);
    for f in format::FORMATS {
        let (a, b) = format::oriented(f.width, f.height, f.id == "slide" || landscape);
        names = names.push(ui::small_choice(tr(f.name), app.size_text.is_none() && found == Some(f.id)).on_press(Message::PageSize(a, b)));
    }
    let custom = app.size_text.is_some() || found.is_none();
    names = names.push(ui::small_choice(tr("Eigene …"), custom).on_press(Message::CustomSize(app.size_text.is_none())));
    let mut col = column![turns, names.wrap().vertical_spacing(6)].spacing(8);
    if let Some((tw, th)) = &app.size_text {
        let mm = |t: &str| t.trim().replace(',', ".").parse::<f32>().ok().filter(|v| (25.4..=n0te_core::format::MAX_MM).contains(v));
        let apply = match (mm(tw), mm(th)) {
            (Some(a), Some(b)) => Some(Message::PageSize(format::mm_to_pt(a), format::mm_to_pt(b))),
            _ => None,
        };
        col = col.push(
            row![
                iced::widget::text_input(tr("Breite"), tw).on_input(Message::SizeWidth).padding(8).size(14).width(Length::Fixed(80.0)).style(theme::field),
                text("×").size(14).color(p().muted),
                iced::widget::text_input(tr("Höhe"), th).on_input(Message::SizeHeight).padding(8).size(14).width(Length::Fixed(80.0)).style(theme::field),
                text("mm").size(13).color(p().muted),
                ui::small_choice(tr("Übernehmen"), false).on_press_maybe(apply),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    col.into()
}

// --- what the chrome does ---------------------------------------------------------------------

impl App {
    pub(crate) fn on_chrome(&mut self, m: Msg) -> Task<Message> {
        match m {
            Msg::Open(menu, at) => {
                let same = self.chrome.menu.is_some_and(|(m, _)| m == menu);
                self.chrome.menu = (!same).then_some((menu, at));
                // (A menu opens at its first step.)
                self.chrome.share_sub = None;
                self.chrome.guest_sub = None;
                if !same {
                    self.page_panel = false;
                    if let Screen::Notebook(s) = &mut self.screen {
                        s.menu = None;
                    }
                    // The instrument's angle field starts at its angle.
                    if let (Menu::Angle | Menu::Instrument, Some((_, r))) = (menu, self.tablet.ruler) {
                        self.tablet.angle_text = r.shown_degrees().to_string();
                    }
                }
            }
            Msg::Close => self.chrome.menu = None,
            Msg::Hover => {}
            Msg::PageMenu(at, node) => {
                let on = !self.page_panel || node.is_some();
                self.chrome.menu = None;
                self.chrome.page_at = Some(at);
                self.chrome.page_for = node;
                return self.handle(Message::ShowPage(on));
            }
            Msg::Add(what) => {
                self.chrome.menu = None;
                return self.add_from_menu(what);
            }
            Msg::Paper(b) => self.chrome.paper = Some(b),
            Msg::Fit(whole) => {
                self.chrome.menu = None;
                if let Some(o) = self.pane_mut() {
                    o.camera = fit(o, whole);
                }
            }
            // Each pane its own (two notebooks side by side: one may stay put).
            Msg::ZoomLock(on) => {
                if let Some(o) = self.pane_mut() {
                    o.zoom_lock = on;
                }
                self.chrome.menu = None;
                self.say(if on { tr("Zoom gesperrt: Strg + Mausrad und zwei Finger verschieben nur noch") } else { tr("Zoom frei") });
            }
            Msg::ZoomTo(z) => {
                self.chrome.menu = None;
                return self.handle(Message::Zoom(z));
            }
            Msg::Wrap(mark) => {
                if let Some(e) = &mut self.editing {
                    crate::blocks::wrap_in(&mut e.content, mark);
                    e.dirty = true;
                    e.last_change = std::time::Instant::now();
                    return iced::widget::operation::focus(crate::app::editor_id());
                }
            }
            Msg::PickPages => {
                self.chrome.menu = None;
                let task = self.handle(Message::ShowExport(true));
                self.export_mode = ExportWhat::Picked;
                return task;
            }
            Msg::ColorDrag(c, at) => {
                self.chrome.menu = None;
                self.chrome.color_drag = Some((c, at));
            }
            Msg::ColorDrop(c, at) => {
                self.chrome.color_drag = None;
                self.drop_fill(c, at.x, at.y);
            }
            Msg::Hold(at) => {
                self.page_panel = false;
                // On a picture, graph or typed text (n0te Tablet): selected, with its bar (pkg S).
                if self.hold_select(at) {
                    self.chrome.menu = None;
                    return Task::none();
                }
                self.chrome.menu = Some((Menu::Hold, Rectangle::new(Point::new(at.x - 4.0, at.y - 4.0), Size::new(8.0, 8.0))));
            }
            Msg::Run(m) => {
                self.chrome.menu = None;
                return self.handle(*m);
            }
            Msg::Export(what) => {
                self.chrome.menu = None;
                return self.handle(Message::Export(what));
            }
            Msg::ShareSub(sub) => self.chrome.share_sub = sub,
            Msg::GuestSub(dev) => self.chrome.guest_sub = dev,
            Msg::GuestMode(dev, pick) => return self.guest_mode(dev, pick),
        }
        Task::none()
    }

    /// One guest's following from the guests menu (one of three): neither, I follow the guest,
    /// the guest follows me. While everyone follows me, each one does.
    fn guest_mode(&mut self, dev: String, pick: usize) -> Task<Message> {
        let nb = self.notebook_id().unwrap_or_default();
        let (all, one) = self.leading.get(&nb).cloned().unwrap_or_default();
        let led = all || one.contains(&dev);
        if pick != 2 && led && all {
            self.say(tr("Alle folgen dir · erst „Alle folgen mir“ aus"));
            return Task::none();
        }
        let following = self.follow_host.as_deref() == Some(dev.as_str());
        let mut tasks = Vec::new();
        if pick == 1 && !following {
            tasks.push(self.handle(Message::FollowGuest(dev.clone(), true)));
        }
        if pick != 1 && following {
            tasks.push(self.handle(Message::FollowGuest(dev.clone(), false)));
        }
        if (pick == 2) != led {
            tasks.push(self.handle(Message::Lead(Some(dev), pick == 2)));
        }
        Task::batch(tasks)
    }

    /// "+": a page below or beside the one in view (the paper picked there), a text page, a
    /// board, a group.
    fn add_from_menu(&mut self, what: Add) -> Task<Message> {
        match what {
            Add::Text => return self.handle(Message::NewTextPage),
            Add::Group => return self.handle(Message::Outline(sidebar::Msg::AddGroup)),
            _ => {}
        }
        let Some(o) = self.pane() else { return Task::none() };
        let at = o.pages.index_of_number(o.pages.current_number(&o.camera)).map(|i| o.pages.pages[i].placed.clone());
        let paper = new_paper(self, o);
        let spec = match (&at, what) {
            (_, Add::Board) => SheetSpec::board(),
            (Some(p), _) if p.spec.pdf.is_none() && !p.is_board() && p.spec.background != Background::Text => {
                let spacing = if p.spec.background == paper && p.spec.spacing >= 4.0 { p.spec.spacing } else { default_spacing(paper) };
                SheetSpec { width: p.spec.width, height: p.spec.height, background: paper, spacing, pdf: None, gaps: Vec::new(), turns: 0, web: None }
            }
            _ => SheetSpec { width: self.settings.new_w, height: self.settings.new_h, background: paper, spacing: default_spacing(paper), pdf: None, gaps: Vec::new(), turns: 0, web: None },
        };
        let (parent, index) = crate::pdf::position_after(&o.nb, at.as_ref().map(|p| p.node.as_str()));
        let main = at.as_ref().map(|p| p.main_node.clone());
        let mut made = None;
        self.edit_notebook(|nb| {
            made = Some(match (what, &main) {
                (Add::Left, Some(m)) => nb.add_side_sheet(m, Side::Left, usize::MAX, &spec)?.1,
                (Add::Right, Some(m)) => nb.add_side_sheet(m, Side::Right, usize::MAX, &spec)?.1,
                _ => nb.add_sheet(parent.as_deref(), index, &spec)?.1,
            });
            Ok(())
        });
        if let (Some(sheet), Some(o)) = (made, self.pane_mut())
            && let Some(i) = o.pages.page_of_sheet(&sheet)
        {
            o.camera = o.pages.camera_for(i, &o.camera);
        }
        Task::none()
    }
}

/// The spacing a paper gets (pt), as for a page whose paper changes (app.rs).
fn default_spacing(b: Background) -> f32 {
    match b {
        Background::Grid => 17.0,
        Background::Dots => 20.0,
        _ => 22.0,
    }
}

/// The page in view whole (`whole`) or filling the view's width.
fn fit(o: &Open, whole: bool) -> Camera {
    let c = o.camera;
    let Some(i) = o.pages.index_of_number(o.pages.current_number(&c)) else { return c };
    let r = o.pages.pages[i].placed.rect;
    let zoom = if whole { (c.viewport.width / (r.width() + 48.0)).min(c.viewport.height / (r.height() + 56.0)) } else { c.viewport.width / (r.width() + 48.0) }.clamp(pages::MIN_ZOOM, pages::MAX_ZOOM);
    let z = Camera { zoom, ..c };
    let vw = c.viewport.width / zoom;
    let y = if whole { r.y0 + r.height() / 2.0 - c.viewport.height / zoom / 2.0 } else { r.y0 - 28.0 / zoom };
    o.pages.clamp(Camera { x: r.x0 + r.width() / 2.0 - vw / 2.0, y, ..z })
}
