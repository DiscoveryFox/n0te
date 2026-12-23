//! The notebook's bar (1.0, pkg L) as core `bars.rs` has it: which of the person's bars shows (by
//! hand or by a rule), where it sits (docked at an edge, floating, folded), its buttons with their
//! touches (tapped, tapped again, tapped twice, held, pulled), the drawers (Fach), the sequences
//! (Ablauf), the timer and the gestures. How it looks is bar_skin.rs, how it is built
//! bar_editor.rs. The colours, widths and favourites are drawn in tablet/toolbar.rs.

use std::cell::Cell;
use std::time::{Duration, Instant};

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, mouse, overlay, renderer};
use iced::widget::{Column, Row, Space, column, container, row, scrollable, stack, text};
use iced::{Alignment, Border, Color, Element, Length, Padding, Point, Rectangle, Size, Task, Theme, Vector};
use n0te_core::bars::{self, BarDef, Button, Event, Fit, Pen, Picked, Place, Rows, Situation, Slot, Step};
use n0te_core::notebook::Background;
use n0te_core::pens::PenType;
use n0te_core::toolbar;

use crate::app::{App, Message, Open, Screen};
use crate::bar_skin::bar_skin;
use crate::editor::{self, Add, Menu};
use crate::i18n::{tr, trf};
use crate::split::{self, Split};
use crate::tablet::toolbar::tool_id;
use crate::tablet::{self, Tool};
use crate::theme::{self, p};
use crate::ui::{self, Glyph};
use crate::widgets::{self, popup};

/// Two taps on a button within this are a double tap (where the button has something for it).
const DOUBLE: Duration = Duration::from_millis(350);
/// How long after the pen lifted a bar that went away for it comes back.
const BACK_AFTER: Duration = Duration::from_millis(900);
/// Pulled this far out of the bar (px) a button's pull happens.
const PULL: f32 = 24.0;
/// A floating bar and one a rule makes small.
const SMALL: f32 = 0.84;
/// How near the pen comes before a floating bar gives way (px).
const NEAR: f32 = 48.0;
/// The two taps of the pen's double tap lie this close (px): two dots over an ä or a colon
/// lie further apart.
const PEN_SLOP: f32 = 4.0;

/// How a button pulled out of the bar goes.
#[derive(Debug, Clone, Copy)]
pub enum Pull {
    /// So far from where it was taken.
    By(Vector),
    End,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// A button (its id in the bar) was touched so, at those window bounds.
    Touch(String, Event, Rectangle),
    Pull(String, Pull, Rectangle),
    /// The folded bar's round button.
    Unfold,
    /// That many fingers tapped on the pages.
    Fingers(u8),
    /// A bar that went away for the pen may come back.
    Tick,
    /// A timer over that many minutes; None: it stops.
    Timer(Option<u32>),
    /// That many more minutes.
    TimerMore(u32),
}

/// A timer running.
#[derive(Debug, Clone, Copy)]
pub struct Timer {
    pub end: Instant,
    pub minutes: u32,
    /// It rang (it stays at 0:00 until it is tapped).
    pub rang: bool,
}

impl Timer {
    pub fn left(&self) -> u64 {
        // (Rounded up: a timer just started says 25:00.)
        self.end.saturating_duration_since(Instant::now()).as_millis().div_ceil(1000) as u64
    }
}

/// The bar's own state (in [`App`]).
#[derive(Default)]
pub struct State {
    /// Where the bar is (window px), as last drawn.
    pub rect: Cell<Rectangle>,
    tapped: Option<(String, Instant)>,
    /// Folded or open against what the bar is set to (None: as set).
    pub fold: Option<bool>,
    /// The pen writes: a bar set to go away while writing is gone.
    pub away: bool,
    /// How far a floating bar gave way to the pen.
    pub dodge: f32,
    back_at: Option<Instant>,
    pub timer: Option<Timer>,
    /// The pen as it was before a button with a pen of its own lent its.
    plain: Option<Pen>,
    /// The Fach (or timer button) whose menu is open.
    pub menu_for: String,
    /// "Dicker oder dünner": the width the pull began with; a menu pulled open: 0.
    pulled: Option<f32>,
    /// The width shown while it is pulled, at that button.
    pub bubble: Option<(Rectangle, f32)>,
    pen_taps: bars::PenTaps,
    /// The pen went down: when (ms), where, how far it went, the undo steps before the first of
    /// two taps.
    pen: Option<(u64, Point, f32)>,
    undo_before: usize,
}

fn bm(m: Msg) -> Message {
    Message::BarUse(m)
}
fn open(m: Menu, at: Rectangle) -> Message {
    Message::Chrome(editor::Msg::Open(m, at))
}
fn hover() -> Message {
    Message::Chrome(editor::Msg::Hover)
}
fn tm(m: tablet::Msg) -> Message {
    Message::Tablet(m)
}

fn en() -> bool {
    crate::settings_map::en()
}

/// Whether this app has buttons of kind `kind` (n0te Tablet all but the tape, the Android app's
/// own; n0te Laptop writes no ink).
pub fn has(kind: &str) -> bool {
    bars::kind(kind).is_some_and(|k| k.exists_on(crate::settings_map::platform()))
}

// --- which bar, where ----------------------------------------------------------------------------

/// The bar that shows now: by hand, or as a rule says.
pub fn picked(app: &App, s: &Split) -> Picked {
    let o = s.active_pane();
    let folder = o.nb.folder();
    let typing = app.editing.as_ref().is_some_and(|e| e.pane == o.key);
    app.settings.bars.pick(&Situation { folder: &folder, presenting: o.slides.is_some(), split: s.divided(), typing })
}

/// The bar in use (the one shown over a notebook, else the one chosen by hand).
pub fn shown(app: &App) -> &BarDef {
    match &app.screen {
        Screen::Notebook(s) => &app.settings.bars.bars[picked(app, s).bar],
        _ => app.settings.bars.active(),
    }
}

/// Where bar `def` sits (left and right swapped for left-handed people).
pub fn place(app: &App, def: &BarDef) -> Place {
    if app.settings.left_handed { def.place.mirrored() } else { def.place }
}

fn folded(app: &App, def: &BarDef) -> bool {
    app.bar.fold.unwrap_or(def.folded)
}

/// Whether the bar lies over the pages (floating; one folded, its round button too) instead of
/// taking room beside them.
fn floats(app: &App, def: &BarDef) -> bool {
    def.place == Place::Float || def.folded || folded(app, def)
}

/// How much room a bar at the bottom edge takes there: chips and toasts lie above it.
pub fn foot(app: &App) -> f32 {
    let Screen::Notebook(s) = &app.screen else { return 0.0 };
    let def = shown(app);
    if app.show_settings || s.panes.iter().any(crate::slides::presents) || floats(app, def) || place(app, def) != Place::Bottom {
        return 0.0;
    }
    let r = app.bar.rect.get();
    if r.width > 0.0 { (app.window.height - app.keep_out().bottom - r.y).max(0.0) } else { 0.0 }
}

/// Where a bar lies over the pages (window px): the pen taps there.
pub fn hole(app: &App) -> Option<Rectangle> {
    let Screen::Notebook(s) = &app.screen else { return None };
    let presents = s.panes.iter().any(crate::slides::presents);
    let over = if presents { rule_for_presenting(app) } else { floats(app, shown(app)) };
    (over && !app.bar.away).then(|| app.bar.rect.get()).filter(|r| r.width > 0.0)
}

/// Whether a rule gives presenting a bar of its own (full screen shows it then too).
fn rule_for_presenting(app: &App) -> bool {
    app.settings.bars.rules.iter().any(|r| r.when == "presenting")
}

/// A bar that went away waits to come back (the app ticks meanwhile).
pub fn waits(app: &App) -> bool {
    app.bar.back_at.is_some()
}

// --- the view --------------------------------------------------------------------------------------

/// How a bar's buttons are drawn.
#[derive(Clone, Copy)]
struct Look<'a> {
    def: &'a BarDef,
    /// Its scale (a floating or small one is smaller).
    k: f32,
    place: Place,
    title_px: f32,
    read_only: bool,
}

impl Look<'_> {
    fn upright(&self) -> bool {
        self.place.upright()
    }
    /// The way out of the bar.
    fn out(&self) -> Vector {
        match self.place {
            Place::Bottom => Vector::new(0.0, -1.0),
            Place::Left => Vector::new(1.0, 0.0),
            Place::Right => Vector::new(-1.0, 0.0),
            _ => Vector::new(0.0, 1.0),
        }
    }
}

/// The room beside a Fach in the bar, more than between other buttons (core `bar_layout` has the
/// same in the editor).
const FACH_AIR: f32 = 4.0;

/// A button's size (px).
fn size_of(b: &Button, k: f32) -> f32 {
    bar_skin().tool * b.size.scale() * k
}

/// How wide a button is along the bar (px).
fn button_w(app: &App, lk: &Look<'_>, b: &Button) -> f32 {
    let d = size_of(b, lk.k);
    let w = match b.kind.as_str() {
        "divider" => 13.0,
        "space" => d * 0.7,
        "title" => lk.title_px + 12.0,
        "eraser" | "select" => d * 44.0 / 38.0,
        "fach" => d + 2.0 * FACH_AIR,
        kind => tablet::toolbar::group_w(&app.tablet, lk.def, kind).map_or(d, |w| w * lk.k),
    };
    let sk = bar_skin();
    let w = match sk.word(&b.kind, &b.name(en()), lk.upright()) {
        Some(word) if b.pen.is_none() => w.max(crate::bar_skin::BarSkin::word_width(&word)),
        _ => w,
    };
    let w = if sk.pencils() && matches!(b.kind.as_str(), "title" | "colors" | "widths" | "favourites") { w + 2.0 * crate::bar_skin::TRAY } else { w };
    if (b.label || sk.names()) && !matches!(b.kind.as_str(), "divider" | "space" | "title" | "colors" | "widths" | "favourites") { w.max(b.name(en()).chars().count() as f32 * 5.4 + 6.0) } else { w }
}

fn row_w(app: &App, lk: &Look<'_>, row: &[Slot<'_>]) -> f32 {
    let one = |s: &Slot<'_>| match s {
        Slot::Button(b) => button_w(app, lk, b),
        Slot::TextTools if lk.read_only => editor::READ_ONLY_W,
        Slot::TextTools => editor::TEXT_TOOLS_W,
    };
    row.iter().map(one).sum::<f32>() + bar_skin().gap * row.len().saturating_sub(1) as f32
}

/// The body (the panes) with the bar at its edge, over it, or folded.
pub fn around<'a>(app: &'a App, s: &'a Split, body: Element<'a, Message>) -> Element<'a, Message> {
    let pick = picked(app, s);
    let def = &app.settings.bars.bars[pick.bar];
    let place = place(app, def);
    let over = floats(app, def);
    let none = || Element::from(Space::new());
    let body = fingers(body);
    let (mut top, mut bottom, mut left, mut right, mut float) = (none(), none(), none(), none(), none());
    if over {
        float = lying(app, s, pick, place);
    } else {
        // It keeps its room while it is away: the page doesn't jump under the pen.
        let bar = Element::from(Spot { content: strip(app, s, pick, place, 1.0), at: None, dodge: 0.0, hidden: (def.hide_writing && app.bar.away) || app.bar_edit.open, on_hold: edit(), out: &app.bar.rect });
        match place {
            Place::Bottom => bottom = container(bar).padding(Padding { top: 0.0, right: 8.0, bottom: 8.0, left: 8.0 }).center_x(Length::Fill).style(theme::chrome).into(),
            Place::Left => left = container(bar).padding(Padding { top: 8.0, right: 0.0, bottom: 8.0, left: 8.0 }).center_y(Length::Fill).style(theme::chrome).into(),
            Place::Right => right = container(bar).padding(Padding { top: 8.0, right: 8.0, bottom: 8.0, left: 0.0 }).center_y(Length::Fill).style(theme::chrome).into(),
            _ => top = container(bar).padding(Padding { top: 8.0, right: 8.0, bottom: 0.0, left: 8.0 }).center_x(Length::Fill).style(theme::chrome).into(),
        }
    }
    // Always the same tree: what is in the panes keeps its state when the bar moves.
    let bubble = app.bar.bubble.map_or_else(none, |(at, w)| {
        let words = text(bars::mm(w, en())).size(15).font(theme::meta_font()).color(p().text);
        let line = container(Space::new()).width(46).height((w * 1.6).clamp(1.0, 24.0)).style(|_: &Theme| container::Style { background: Some(p().text.into()), border: Border { radius: 12.0.into(), ..Default::default() }, ..Default::default() });
        popup(at, container(row![line, words].spacing(12).align_y(Alignment::Center)).padding([10, 18]).style(ui::menu_style)).into()
    });
    stack![column![top, row![left, body, right].height(Length::Fill), bottom], float, bubble].into()
}

/// Presenting full screen: the bar a rule gives it lies over the slide, as long as its controls.
pub fn over_slide<'a>(app: &'a App, s: &'a Split, o: &Open, slide: Element<'a, Message>) -> Element<'a, Message> {
    let hidden = o.slides.as_ref().is_some_and(|sl| sl.faded) && app.settings.slides_hide;
    let bar = if rule_for_presenting(app) && !hidden {
        let pick = picked(app, s);
        lying(app, s, pick, place(app, &app.settings.bars.bars[pick.bar]))
    } else {
        Space::new().into()
    };
    stack![slide, bar].into()
}

/// The bar (or, folded, its round button) lying over the pages.
fn lying<'a>(app: &'a App, s: &'a Split, pick: Picked, place: Place) -> Element<'a, Message> {
    let def = &app.settings.bars.bars[pick.bar];
    // (The editor draws it itself, big.)
    let hidden = (def.hide_writing && app.bar.away) || app.bar_edit.open;
    let content: Element<'a, Message> = if folded(app, def) {
        let sk = bar_skin();
        let b = iced::widget::button(container(ui::glyph(Glyph::Toolbar, sk.bare(), 22.0)).center(48)).padding(0).width(48).height(48).on_press(bm(Msg::Unfold)).style(ui::item_style(false));
        container(sk.framed(container(b), false, true)).id(editor::id("fold")).into()
    } else {
        strip(app, s, pick, place, if place == Place::Float { SMALL } else { 1.0 })
    };
    Spot { content, at: Some((place, def.at)), dodge: if place == Place::Float { app.bar.dodge } else { 0.0 }, hidden, on_hold: edit(), out: &app.bar.rect }.into()
}

fn edit() -> Message {
    Message::Bar(crate::bar_editor::Msg::Open(true))
}

/// The bar itself: its frame and rows (as n0te always did it: one where it fits, else two;
/// rows too long flow onto more or slide).
fn strip<'a>(app: &'a App, s: &'a Split, pick: Picked, place: Place, k: f32) -> Element<'a, Message> {
    let o = s.active_pane();
    let def = &app.settings.bars.bars[pick.bar];
    let read_only = app.read_only_nb(&o.id);
    // A guest who may only read: the outline's part and share, the note where the tools are.
    let texting = read_only || (pick.text_tools && app.editing.as_ref().is_some_and(|e| e.pane == o.key));
    let boards = o.pages.pages.iter().any(|p| p.placed.is_board());
    let upright = place.upright();
    let shows = |b: &Button| {
        let kind = b.kind.as_str();
        if read_only && !(toolbar::group(kind) == Some(toolbar::Group::Nav) || matches!(kind, "share" | "divider" | "space" | "timer" | "design")) {
            return false;
        }
        has(kind) && (kind != "board" || boards) && !(upright && kind == "title")
    };
    let k = if pick.small { k.min(SMALL) } else { k };
    let mut lk = Look { def, k, place, title_px: 0.0, read_only };
    let sk = bar_skin();
    // The window's width: where the rightmost pane ends (the pages reach the window's edge).
    let mut width = s.panes.iter().map(|p| p.camera.origin.x + p.camera.viewport.width).fold(0.0, f32::max);
    // A web page right of the notebook: the bar still spans the window (not two rows for half).
    if s.web.is_some() || place == Place::Right || place == Place::Float {
        width = width.max(app.window.width);
    }
    let along = if upright { app.window.height } else { width };
    let one = def.rows(shows, false, texting).into_iter().next().unwrap_or_default();
    let split = def.rows(shows, true, texting);
    let room = along - editor::AROUND - row_w(app, &lk, &one);
    let two = split.len() > 1
        && match def.rows {
            Rows::Two => true,
            Rows::One => false,
            Rows::Auto => along > 0.0 && room < 60.0,
        };
    let rows = if two { split } else { vec![one] };
    // The title takes what its row leaves (it never moves the tools).
    lk.title_px = match rows.iter().find(|r| r.iter().any(|s| matches!(s, Slot::Button(b) if b.kind == "title"))) {
        Some(r) if width > 0.0 => (width - editor::AROUND - row_w(app, &lk, r) - 8.0).clamp(24.0, 140.0),
        _ => 140.0,
    };
    let mirrored = app.settings.left_handed && !upright;
    let slides = match def.rows {
        Rows::One => def.fit != Fit::Wrap,
        _ => def.fit == Fit::Scroll,
    };
    let floating = floats(app, def);
    let frame = |r: &Vec<Slot<'a>>| -> Element<'a, Message> {
        let mut items: Vec<Element<'a, Message>> = r
            .iter()
            .flat_map(|slot| match slot {
                Slot::Button(b) => item(app, s, o, b, &lk),
                Slot::TextTools if read_only => vec![sk.tray(editor::read_only_note(app, o))],
                Slot::TextTools if sk.pencils() => vec![sk.tray(Row::with_children(editor::text_tools()).spacing(sk.gap).align_y(Alignment::Center).into())],
                Slot::TextTools => editor::text_tools(),
            })
            .collect();
        if mirrored {
            items.reverse();
        }
        let scroll = || scrollable::Scrollbar::new().width(3).scroller_width(3).margin(1);
        if upright {
            let col = sk.framed(container(Column::with_children(items).spacing(sk.gap).align_x(Alignment::Center)).padding([sk.pad.0, sk.pad.1]), true, floating);
            return scrollable(col).direction(scrollable::Direction::Vertical(scroll())).style(theme::scroll_dark).into();
        }
        let line = Row::with_children(items).spacing(sk.gap).align_y(Alignment::Center);
        if slides {
            // (A thin scroll bar along its foot for the mouse; fingers and touchpads slide it.
            // Mirrored it begins at the right: "Zurück" is in sight first.)
            scrollable(sk.framed(container(line).padding([sk.pad.1, sk.pad.0]), false, floating)).direction(scrollable::Direction::Horizontal(scroll())).anchor_x(if mirrored { scrollable::Anchor::End } else { scrollable::Anchor::Start }).style(theme::scroll_dark).into()
        } else {
            sk.framed(container(line.wrap().vertical_spacing(4)).padding([sk.pad.1, sk.pad.0]), false, floating)
        }
    };
    let bars: Element<'a, Message> = match (&rows[..], upright) {
        ([r], _) => frame(r),
        (rs, false) => Column::with_children(rs.iter().map(frame)).spacing(6).align_x(Alignment::Center).into(),
        (rs, true) => Row::with_children(rs.iter().map(frame)).spacing(6).align_y(Alignment::Center).into(),
    };
    // 0.52.0: video downloads' ring beside the bar while no web page shows (the browser's bar
    // has it then).
    match crate::ytdlp::ring(app).filter(|_| s.web.is_none()) {
        Some(ring) => {
            let ring = container(ring).style(ui::bar_style(24.0)).padding(5);
            if upright { column![bars, ring].spacing(8).align_x(Alignment::Center).into() } else { row![bars, ring].spacing(8).align_y(Alignment::Center).into() }
        }
        None => bars,
    }
}

/// One button of the bar (the colours, widths and favourites: several).
fn item<'a>(app: &'a App, s: &'a Split, o: &'a Open, b: &'a Button, lk: &Look<'a>) -> Vec<Element<'a, Message>> {
    let sk = bar_skin();
    let d = size_of(b, lk.k);
    match b.kind.as_str() {
        "divider" => return vec![sk.divider(lk.upright())],
        "space" => return vec![if lk.upright() { Space::new().height(d * 0.7) } else { Space::new().width(d * 0.7) }.into()],
        "title" => return vec![sk.tray(editor::title_text(o, lk.title_px))],
        "colors" | "widths" | "favourites" => {
            let items = tablet::toolbar::group_item(app, lk.def, &b.kind, lk.k, lk.upright());
            if !sk.pencils() || items.is_empty() {
                return items;
            }
            let along: Element<'a, Message> = if lk.upright() { Column::with_children(items).spacing(sk.gap).align_x(Alignment::Center).into() } else { Row::with_children(items).spacing(sk.gap).align_y(Alignment::Center).into() };
            return vec![sk.tray(along)];
        }
        _ => {}
    }
    let f = face(app, s, o, b, lk, d);
    // (A Fach is filled: it keeps clear of its neighbours, open or not.)
    vec![if b.kind == "fach" { container(f).padding(if lk.upright() { [FACH_AIR, 0.0] } else { [0.0, FACH_AIR] }).into() } else { f }]
}

/// How a button looks now: its icon, whether it is picked, whether it can be used; None: its
/// place stays empty (the magnifier in a board, no board in view).
fn state(app: &App, s: &Split, o: &Open, b: &Button) -> Option<(Glyph, bool, bool)> {
    let t = &app.tablet;
    let menu = app.chrome.menu.map(|(m, _)| m);
    let laid = t.ruler.is_some() || t.compass.is_some();
    let g = b.kind().map_or(Glyph::Toolbar, |k| k.glyph);
    Some(match b.kind.as_str() {
        "outline" => (g, o.sidebar, true),
        "split" => (g, s.menu.is_some(), true),
        "undo" => (g, false, t.can_undo()),
        "redo" => (g, false, t.can_redo()),
        "hand" => (g, t.finger_draws, true),
        "instrument" => (tablet::toolbar::instrument_glyph(t.instrument), laid, true),
        // In a board its place stays (the bar doesn't shift while scrolling).
        "loupe" if editor::board_here(o) == Some(true) => return None,
        "loupe" => (g, t.loupe.is_some(), true),
        // (Only in a notebook with boards; it keeps its place while no board is in view.)
        "board" => (g, editor::board_here(o)?, true),
        // 0.53.0: slide mode and presenting (before only in the zoom menu, gone with the zoom chip).
        "present" => (g, menu == Some(Menu::Present) || o.slides.is_some(), true),
        "add" => (g, menu == Some(Menu::Add), true),
        "share" => (g, menu == Some(Menu::Share), true),
        "pen" | "marker" | "eraser" | "select" | "laser" | "text" => (g, on(app, b), true),
        "fach" => (g, menu == Some(Menu::Fach) && app.bar.menu_for == b.id, true),
        "mark" => (g, editor::marked_here(o), !app.read_only_nb(&o.id)),
        k => match bars::INSTRUMENTS.iter().position(|i| *i == k) {
            Some(i) => (g, laid && usize::from(t.instrument) == i, true),
            None => (g, false, true),
        },
    })
}

/// Whether tool button `b` is the tool in use (a pen of its own: with its pen).
fn on(app: &App, b: &Button) -> bool {
    let t = &app.tablet;
    match b.kind.as_str() {
        "pen" => match &b.pen {
            Some(pen) => writes_as(t, pen),
            None => t.tool == Tool::Pen && !shown(app).buttons.iter().any(|x| x.id != b.id && x.pen.as_ref().is_some_and(|p| writes_as(t, p))),
        },
        "marker" => t.tool == Tool::Marker && !shown(app).buttons.iter().any(|x| x.pen.as_ref().is_some_and(|p| writes_as(t, p))),
        "eraser" => t.tool == Tool::Eraser,
        "select" => matches!(t.tool, Tool::Lasso | Tool::Rect | Tool::Snip | Tool::Space),
        "laser" => t.tool == Tool::Laser,
        "text" => t.tool == Tool::Text,
        _ => false,
    }
}

fn pen_type(pen: &Pen) -> PenType {
    PenType::from_key(&pen.kind).unwrap_or(PenType::Ballpoint)
}

/// Whether the pen in use writes as `pen` does.
fn writes_as(t: &tablet::Tablet, pen: &Pen) -> bool {
    t.tool == if pen.marker() { Tool::Marker } else { Tool::Pen } && set_as(t, pen)
}

/// Whether the pen (or the marker) is set as `pen` is, in use or not.
fn set_as(t: &tablet::Tablet, pen: &Pen) -> bool {
    let m = pen.marker();
    let set = &t.inks[usize::from(m)];
    (m || (t.pen == pen_type(pen) && t.dash == pen.dash)) && set.ink() & 0x00FF_FFFF == pen.color & 0x00FF_FFFF && (set.width_now() - pen.width).abs() < 0.05
}

/// A button's icon in `size` px as the bar, its drawers and the editor draw it.
pub fn icon<'a>(app: &App, b: &Button, tint: Color, size: f32) -> Element<'a, Message> {
    if let Some(pen) = &b.pen {
        return tablet::toolbar::pen_mark(pen, size * 26.0 / 22.0);
    }
    match b.kind.as_str() {
        "fach" => {
            // What is in it, four small.
            let cell = size * 0.6;
            let mut grid = Column::new().spacing(size * 0.14);
            let four: Vec<&Button> = b.inner.iter().filter(|i| has(&i.kind)).take(4).collect();
            if four.is_empty() {
                return ui::glyph(Glyph::Grid, tint, size);
            }
            for pair in four.chunks(2) {
                grid = grid.push(Row::with_children(pair.iter().map(|i| icon(app, i, tint, cell))).spacing(size * 0.14));
            }
            grid.into()
        }
        "eraser" => tablet::toolbar::eraser_icon(app.tablet.eraser_mode == tablet::EraserMode::Area, tint, size),
        "select" => {
            let last = app.chrome.select_last.unwrap_or(Tool::Lasso);
            tablet::toolbar::select_icon(if on(app, b) { app.tablet.tool } else { last }, tint, size)
        }
        "instrument" => ui::glyph(tablet::toolbar::instrument_glyph(app.tablet.instrument), tint, size),
        "timer" => match &app.bar.timer {
            Some(t) => text(bars::timer_text(t.left())).size(size * 0.55).font(theme::SANS_BOLD).color(if tint == p().chrome || bar_skin().form != n0te_core::look::BarForm::Pill { tint } else { p().accent }).wrapping(text::Wrapping::None).into(),
            None => ui::glyph(Glyph::Timer, tint, size),
        },
        _ => ui::glyph(b.kind().map_or(Glyph::Toolbar, |k| k.glyph), tint, size),
    }
}

/// The ink of the pencil that stands for `b` in a pencil case (None: not a pen).
pub(crate) fn pencil_ink(app: &App, b: &Button) -> Option<Color> {
    let ink = match (&b.pen, b.kind.as_str()) {
        (Some(pen), _) => pen.color,
        (None, "pen") => app.tablet.inks[0].ink(),
        (None, "marker") => app.tablet.inks[1].ink(),
        _ => return None,
    };
    Some(crate::pages::argb(ink | 0xFF00_0000))
}

/// The name tests find a button by: the bar's buttons as ever, new ones by their id in the bar.
pub fn button_id(b: &Button) -> iced::widget::Id {
    match b.id.as_str() {
        "split" => split::button_id(),
        "instrument" => editor::id("ruler"),
        "ruler" => editor::id("ruler-own"),
        id if b.is_pens() => tool_id(id),
        id => editor::id(id),
    }
}

/// A button's round face with its touches.
fn face<'a>(app: &'a App, s: &'a Split, o: &'a Open, b: &'a Button, lk: &Look<'a>, d: f32) -> Element<'a, Message> {
    let w = if matches!(b.kind.as_str(), "eraser" | "select") { d * 44.0 / 38.0 } else { d };
    let Some((_, picked, enabled)) = state(app, s, o, b) else { return Space::new().width(w).height(d).into() };
    let sk = bar_skin();
    let fach = b.kind == "fach";
    // A pen of its own keeps its colour in sight: ringed, not filled.
    let ring = b.pen.is_some();
    // (A pen of its own keeps off the paint: its colour has to show.)
    let unpainted = ring && sk.form == n0te_core::look::BarForm::Blots;
    let tint = sk.tint(picked && !ring, enabled);
    let px = d * 22.0 / 38.0;
    // A newspaper says it in words, a pencil case stands its pens up, blots of paint lie behind.
    let word = sk.word(&b.kind, &b.name(en()), lk.upright()).filter(|_| b.pen.is_none());
    let w = word.as_deref().map_or(w, |t| w.max(crate::bar_skin::BarSkin::word_width(t)));
    let ink = sk.pencils().then(|| pencil_ink(app, b)).flatten();
    let index = lk.def.buttons.iter().position(|x| x.id == b.id).unwrap_or(0);
    let mark: Element<'a, Message> = match word {
        Some(t) => text(t).size(14.0 * lk.k).font(theme::label_font()).color(tint).wrapping(text::Wrapping::None).into(),
        None => icon(app, b, tint, px),
    };
    let art: Element<'a, Message> = if unpainted { container(mark).center_x(w).center_y(d).into() } else { sk.art(mark, &b.id, index, ink, picked, w, d, lk.out()) };
    let disc = iced::widget::button(art).padding(0).width(w).height(d).on_press_maybe(enabled.then(hover)).style(move |_, status| {
        use iced::widget::button::Status;
        let hovered = matches!(status, Status::Hovered | Status::Pressed);
        let c = if ring && picked { sk.face(false, true, d) } else { sk.face(picked, hovered, d) };
        iced::widget::button::Style {
            background: if ring && picked { Some(sk.shade(0.18).into()) } else if fach && !picked && !sk.pencils() { Some(p().surface_2.into()) } else if fach && !picked { Some(sk.shade(0.14).into()) } else { c.background },
            border: Border { color: if ring && picked { sk.bare() } else { Color::TRANSPARENT }, width: if ring && picked { 1.0 } else { 0.0 }, radius: if fach { (d * 0.33).into() } else { c.border.radius } },
            text_color: c.text_color.unwrap_or(p().text),
            ..Default::default()
        }
    });
    let content: Element<'a, Message> = if b.label || sk.names() {
        column![disc, text(b.name(en())).size(10).color(sk.muted()).wrapping(text::Wrapping::None)].spacing(1).align_x(Alignment::Center).into()
    } else {
        disc.into()
    };
    let id = b.id.clone();
    let id2 = b.id.clone();
    let pull = b.action(Event::Pull) != "none";
    let touch = Touched { content: container(content).id(button_id(b)).into(), on: Box::new(move |e, at| bm(Msg::Touch(id.clone(), e, at))), pull: pull.then(|| (lk.out(), Box::new(move |pl, at| bm(Msg::Pull(id2.clone(), pl, at))) as Box<dyn Fn(Pull, Rectangle) -> Message + 'a>)) };
    // (An open Fach's buttons hang where its name would.)
    let tip: Element<'a, Message> = if fach && picked { Space::new().into() } else { container(text(tip_of(o, b)).size(12)).padding([3, 8]).style(theme::chip).into() };
    iced::widget::tooltip(touch, tip, iced::widget::tooltip::Position::Bottom).gap(4).into()
}

/// What a button does, said while the pointer rests on it.
fn tip_of(o: &Open, b: &Button) -> String {
    if !b.name.is_empty() || b.pen.is_some() {
        return b.name(en());
    }
    match b.kind.as_str() {
        "back" => tr("Zur Bibliothek (Esc)"),
        "outline" => tr("Gliederung (Strg B)"),
        "settings" => tr("Einstellungen (Strg ,) · Rechtsklick: Leiste anpassen"),
        "split" => tr("Daneben öffnen"),
        "undo" => tr("Rückgängig (Strg Z)"),
        "redo" => tr("Wiederholen (Strg Y)"),
        "hand" => tr("Mit dem Finger schreiben"),
        "instrument" => tr("Lineal · Rechtsklick: Instrument wählen"),
        "loupe" => tr("Lupe zum Schreiben"),
        "present" => tr("Präsentieren"),
        "board" if editor::board_here(o) == Some(true) => tr("Zurück zu den Seiten"),
        "board" => tr("Board für sich öffnen"),
        "add" => tr("Neue Seite, einfügen"),
        "share" => tr("Exportieren & teilen"),
        "pen" => tr("Stift · nochmal klicken: Stiftart"),
        "laser" => tr("Laser · nochmal klicken: Farbe, Größe, Spur"),
        "text" => tr("Text: tippen schreibt"),
        _ => return b.name(en()),
    }
    .to_string()
}

// --- the menus --------------------------------------------------------------------------------------

/// The open Fach: its buttons in a row (they flow onto more), or the timer's menu.
pub fn menu<'a>(app: &'a App, s: &'a Split, o: &'a Open, m: Menu) -> Option<Element<'a, Message>> {
    let def = shown(app);
    match m {
        Menu::Fach => {
            let fach = find(def, &app.bar.menu_for)?;
            let lk = Look { def, k: 1.1, place: Place::Top, title_px: 0.0, read_only: false };
            let mut cells = Row::new().spacing(4);
            let mut any = false;
            for b in fach.inner.iter().filter(|b| has(&b.kind)) {
                any = true;
                let d = size_of(b, lk.k);
                let words = text(crate::library::fit(&b.name(en()), 12)).size(10).color(p().muted).wrapping(text::Wrapping::None);
                cells = cells.push(container(column![face(app, s, o, b, &lk, d), words].spacing(3).align_x(Alignment::Center)).center_x(66));
            }
            let body: Element<'a, Message> = if any { cells.wrap().vertical_spacing(8).into() } else { ui::note(tr("Noch leer: Leiste halten, Fach antippen, Knöpfe hineinziehen")) };
            Some(container(container(body).max_width(290)).padding([10, 8]).style(ui::menu_style).into())
        }
        Menu::Timer => {
            let mut items: Vec<Element<'a, Message>> = Vec::new();
            if let Some(t) = &app.bar.timer {
                items.push(ui::section(&trf("Noch {}", &[&bars::timer_text(t.left())])));
                items.push(ui::item(Glyph::Plus, tr("5 Minuten mehr"), None, bm(Msg::TimerMore(5))));
                items.push(ui::item_danger(Glyph::Close, tr("Timer beenden"), bm(Msg::Timer(None))));
                items.push(ui::divider());
            }
            for m in bars::MINUTES {
                items.push(ui::item(Glyph::Timer, &trf("{} Minuten", &[&m]), None, bm(Msg::Timer(Some(m)))));
            }
            Some(ui::compact(items))
        }
        _ => None,
    }
}

/// Button `id` of the bar, in a Fach too.
pub fn find<'a>(def: &'a BarDef, id: &str) -> Option<&'a Button> {
    def.buttons.iter().flat_map(|b| std::iter::once(b).chain(&b.inner)).find(|b| b.id == id)
}

/// The kinds a bar holds, those in its Fächer too.
fn holds(def: &BarDef, kind: &str) -> bool {
    def.buttons.iter().flat_map(|b| std::iter::once(b).chain(&b.inner)).any(|b| b.kind == kind || (kind == "marker" && b.pen.as_ref().is_some_and(Pen::marker)))
}

// --- what the touches do ----------------------------------------------------------------------------

impl App {
    pub(crate) fn on_bar(&mut self, m: Msg) -> Task<Message> {
        match m {
            Msg::Touch(id, e, at) => return self.bar_touch(&id, e, at),
            Msg::Pull(id, pl, at) => return self.bar_pull(&id, pl, at),
            Msg::Unfold => {
                let set = shown(self).folded;
                self.bar.fold = if set { Some(false) } else { None };
            }
            Msg::Fingers(n) => {
                let what = if n == 2 { self.settings.gesture_two.clone() } else { self.settings.gesture_three.clone() };
                return self.gesture_action(&what);
            }
            Msg::Tick => {
                if self.bar.back_at.is_some_and(|t| Instant::now() >= t) {
                    self.bar.back_at = None;
                    self.bar.away = false;
                    self.bar.dodge = 0.0;
                }
            }
            Msg::Timer(None) => {
                self.bar.timer = None;
                self.chrome.menu = None;
            }
            Msg::Timer(Some(m)) => {
                self.chrome.menu = None;
                self.start_timer(m);
            }
            Msg::TimerMore(m) => {
                if let Some(t) = &mut self.bar.timer {
                    t.end = t.end.max(Instant::now()) + Duration::from_secs(u64::from(m) * 60);
                    t.rang = false;
                }
            }
        }
        Task::none()
    }

    fn start_timer(&mut self, minutes: u32) {
        self.bar.timer = Some(Timer { end: Instant::now() + Duration::from_secs(u64::from(minutes) * 60), minutes, rang: false });
        self.say(trf("Timer läuft: {} Minuten", &[&minutes]));
    }

    /// Every second: the timer at its end says so once.
    pub(crate) fn timer_tick(&mut self) {
        let Some(t) = &mut self.bar.timer else { return };
        if t.rang || t.left() > 0 {
            return;
        }
        t.rang = true;
        let words = trf("Timer: {} Minuten sind um", &[&t.minutes]);
        if self.persist_settings {
            crate::notify::show(crate::notify::Note { key: 0x7143, summary: crate::app_name().into(), body: words.clone(), progress: None, last: true });
        }
        self.say(words);
    }

    fn bar_touch(&mut self, id: &str, e: Event, at: Rectangle) -> Task<Message> {
        let Some(b) = find(shown(self), id).cloned() else { return Task::none() };
        let mut e = e;
        if e == Event::Tap {
            let twice = self.bar.tapped.take().is_some_and(|(i, t)| i == id && t.elapsed() < DOUBLE);
            if twice && b.action(Event::Double) != "none" {
                e = Event::Double;
                self.chrome.menu = None;
            } else {
                self.bar.tapped = Some((id.to_string(), Instant::now()));
                // What the laser keeps goes first ("bis Taste").
                if b.kind == "laser" && on(self, &b) && self.laser_held() {
                    return self.handle(tm(tablet::Msg::LaserClear));
                }
                if on(self, &b) || (bars::toggles(&b.kind) && self.lies(&b)) {
                    e = Event::Again;
                }
            }
        }
        let action = b.action(e).to_string();
        self.bar_action(&b, &action, at)
    }

    /// Whether what a button puts on the page (the instrument, the magnifier, the finger) is on.
    fn lies(&self, b: &Button) -> bool {
        let t = &self.tablet;
        let laid = t.ruler.is_some() || t.compass.is_some();
        match b.kind.as_str() {
            "hand" => t.finger_draws,
            "loupe" => t.loupe.is_some(),
            "instrument" => laid,
            k => laid && bars::INSTRUMENTS.iter().position(|i| *i == k) == Some(usize::from(t.instrument)),
        }
    }

    fn bar_action(&mut self, b: &Button, action: &str, at: Rectangle) -> Task<Message> {
        match action {
            "use" => self.bar_use(b, at),
            "menu" => {
                let m = match b.kind.as_str() {
                    "pen" => Menu::Pen,
                    "eraser" => Menu::Eraser,
                    "select" => Menu::Select,
                    "laser" => Menu::Laser,
                    "timer" => Menu::Timer,
                    "instrument" => Menu::Instrument,
                    k if bars::INSTRUMENTS.contains(&k) => Menu::Instrument,
                    _ => return Task::none(),
                };
                // The pen's menu is about the pen of this button.
                if b.pen.is_some() && !on(self, b) {
                    self.take_pen(b.pen.as_ref());
                }
                self.handle(open(m, at))
            }
            "last" => self.last_tool(),
            "colors" => {
                let i = self.tablet.set().color;
                self.handle(open(Menu::Color(i), at))
            }
            "undo" => self.handle(tm(tablet::Msg::Undo)),
            "redo" => self.handle(tm(tablet::Msg::Redo)),
            "eraser" => self.handle(tm(tablet::Msg::Tool(Tool::Eraser))),
            "edit" => self.handle(edit()),
            _ => Task::none(),
        }
    }

    fn last_tool(&mut self) -> Task<Message> {
        let to = self.tablet.last_tool;
        if to == self.tablet.tool {
            return Task::none();
        }
        self.handle(tm(tablet::Msg::Tool(to)))
    }

    /// A pen of its own becomes the pen in use.
    fn take_pen(&mut self, pen: Option<&Pen>) {
        let Some(pen) = pen else { return };
        // The plain pen's button brings back the one before.
        if !pen.marker() && !shown(self).buttons.iter().any(|b| b.pen.as_ref().is_some_and(|x| !x.marker() && set_as(&self.tablet, x))) {
            let t = &self.tablet;
            self.bar.plain = Some(Pen { kind: t.pen.key().into(), color: t.inks[0].ink() & 0x00FF_FFFF, width: t.inks[0].width_now(), dash: t.dash });
        }
        let t = &mut self.tablet;
        let m = pen.marker();
        let before = t.tool;
        t.tool = if m { Tool::Marker } else { Tool::Pen };
        t.marker_last = m;
        if before != t.tool {
            t.last_tool = before;
        }
        if !m {
            t.pen = pen_type(pen);
            t.dash = pen.dash;
        }
        let set = &mut t.inks[usize::from(m)];
        set.use_ink(pen.color & 0x00FF_FFFF);
        set.use_width(pen.width);
        t.selection = None;
        if before == Tool::Laser {
            self.release_laser();
        }
        if self.persist_settings {
            self.tablet.save();
        }
    }

    /// What a button does when it is tapped (Auswählen, Ausführen, Öffnen …).
    fn bar_use(&mut self, b: &Button, at: Rectangle) -> Task<Message> {
        // From a Fach: it closes behind the button.
        if self.chrome.menu.is_some_and(|(m, _)| m == Menu::Fach) && b.kind != "fach" {
            self.chrome.menu = None;
        }
        let t = &self.tablet;
        let m = match b.kind.as_str() {
            "back" => Message::Back,
            "outline" => Message::ToggleSidebar,
            "settings" => Message::ShowSettings(true),
            "split" => Message::Split(split::Msg::Anchor(at)),
            "present" => open(Menu::Present, at),
            "add" => open(Menu::Add, at),
            "share" => open(Menu::Share, at),
            "pen" if b.pen.is_some() => {
                self.take_pen(b.pen.as_ref());
                return Task::none();
            }
            "pen" => {
                let task = self.handle(tm(tablet::Msg::Tool(Tool::Pen)));
                // Another button's pen is in: the plain one again.
                if !on(self, b) && let Some(pen) = self.bar.plain.take() {
                    self.take_pen(Some(&pen));
                }
                return task;
            }
            "marker" => tm(tablet::Msg::Tool(Tool::Marker)),
            "eraser" => tm(tablet::Msg::Tool(Tool::Eraser)),
            "select" => tm(tablet::Msg::Tool(self.chrome.select_last.unwrap_or(Tool::Lasso))),
            "laser" => tm(tablet::Msg::Tool(Tool::Laser)),
            "text" => tm(tablet::Msg::Tool(Tool::Text)),
            "undo" if t.can_undo() => tm(tablet::Msg::Undo),
            "redo" if t.can_redo() => tm(tablet::Msg::Redo),
            "hand" => tm(tablet::Msg::FingerDraws(!t.finger_draws)),
            "instrument" => tm(tablet::Msg::Ruler(!self.lies(b))),
            "loupe" => tm(tablet::Msg::Loupe(t.loupe.is_none())),
            "board" => match self.pane().and_then(editor::board_here) {
                Some(on) => tm(tablet::Msg::Board(!on)),
                None => return Task::none(),
            },
            "page" => Message::Chrome(editor::Msg::Add(Add::Below)),
            "picture" => Message::Picture(crate::images::Msg::Open(None)),
            "pdf" => Message::ShowPdfImport(true),
            "formula" => return self.bar_formula(),
            "graph" => Message::InsertPlot,
            "browser" => Message::Web(crate::web::pane::Msg::Start),
            "mark" => match self.pane().and_then(|o| editor::page_here(o).map(|n| (n, editor::marked_here(o)))) {
                Some((node, on)) => {
                    self.say(if on { tr("Nicht mehr gemerkt") } else { tr("Seite gemerkt: oben in der Gliederung") });
                    Message::Outline(crate::sidebar::Msg::Mark(node, !on))
                }
                None => return Task::none(),
            },
            "timer" => match self.bar.timer {
                Some(t) if t.rang => bm(Msg::Timer(None)),
                Some(_) => {
                    self.bar.menu_for = b.id.clone();
                    open(Menu::Timer, at)
                }
                None => bm(Msg::Timer(Some(b.minutes()))),
            },
            "friends" => return crate::friends::toggle(self),
            "design" => {
                let settings = self.handle(Message::ShowSettings(true));
                return Task::batch([settings, self.handle(Message::SettingsUi(crate::settings_ui::Msg::Section(crate::settings_ui::Section::Design)))]);
            }
            "fach" => {
                // (Another Fach's row in this one's place.)
                if self.bar.menu_for != b.id {
                    self.chrome.menu = None;
                }
                self.bar.menu_for = b.id.clone();
                open(Menu::Fach, at)
            }
            "flow" => return self.run_steps(&b.steps, at),
            k => match bars::INSTRUMENTS.iter().position(|i| *i == k) {
                Some(_) if self.lies(b) => tm(tablet::Msg::Ruler(false)),
                Some(i) => tm(tablet::Msg::Instrument(i as u8)),
                None => return Task::none(),
            },
        };
        self.handle(m)
    }

    /// "Formel": the handwriting selected becomes one (as its bar does); else a new text box in
    /// the middle of the view, ready for LaTeX between two $.
    fn bar_formula(&mut self) -> Task<Message> {
        if self.tablet.selection.is_some() {
            return self.handle(Message::Formula(crate::formula_ui::Msg::Read));
        }
        let Some((sheet, x, y)) = self.pane().and_then(|o| {
            let v = o.camera.view_rect();
            let (cx, cy) = ((v.x0 + v.x1) / 2.0, (v.y0 + v.y1) / 2.0);
            let i = o.pages.index_of_number(o.pages.current_number(&o.camera))?;
            let pl = &o.pages.pages[i].placed;
            Some((pl.sheet_id.clone(), (cx - pl.rect.x0 - 90.0).clamp(24.0, (pl.rect.width() - 200.0).max(24.0)), (cy - pl.rect.y0).clamp(24.0, (pl.rect.height() - 40.0).max(24.0))))
        }) else {
            return Task::none();
        };
        let made = self.handle(Message::NewText(sheet, x, y));
        Task::batch([made, self.handle(Message::Chrome(editor::Msg::Wrap("$")))])
    }

    /// An Ablauf: its steps one after the other.
    fn run_steps(&mut self, steps: &[Step], at: Rectangle) -> Task<Message> {
        let mut tasks = Vec::new();
        for st in steps {
            match st.kind.as_str() {
                "page" => {
                    let before = self.chrome.paper;
                    if let Some(b) = paper(&st.arg) {
                        self.chrome.paper = Some(b);
                    }
                    tasks.push(self.handle(Message::Chrome(editor::Msg::Add(Add::Below))));
                    self.chrome.paper = before;
                }
                "date" => self.date_heading(),
                "pen" => self.take_pen(st.pen.as_ref()),
                "timer" => self.start_timer(st.arg.parse().unwrap_or(25)),
                "bar" => {
                    if self.settings.bars.bar(&st.arg).is_some() {
                        self.settings.bars.active = st.arg.clone();
                        self.keep_bars();
                    }
                }
                // (No sequence in a sequence: it could go round for ever.)
                "tool" if !matches!(st.arg.as_str(), "flow" | "fach") && has(&st.arg) => {
                    let b = Button::new(st.arg.clone(), &st.arg);
                    tasks.push(self.bar_use(&b, at));
                }
                _ => {}
            }
        }
        Task::batch(tasks)
    }

    /// Today's date as a heading at the top of the page in view.
    fn date_heading(&mut self) {
        let Some(nb) = self.notebook_id().filter(|nb| !self.read_only_nb(nb)) else { return };
        let Some((id, width)) = self.pane().and_then(|o| o.pages.index_of_number(o.pages.current_number(&o.camera)).map(|i| &o.pages.pages[i].placed).map(|p| (p.sheet_id.clone(), p.rect.width()))) else { return };
        let Ok(sheet) = self.lib.load_sheet(&nb, &id) else { return };
        let today = n0te_core::reader::shown_date(&tablet::today(), en());
        // (Beside the red line of a Cornell page as on any other: a heading's place.)
        if sheet.add_text_box(40.0, 26.0, (width - 80.0).clamp(80.0, 480.0), 14.0, &format!("# {today}")).is_ok() {
            self.store_sheet(&nb, &id, &sheet);
        }
    }

    fn bar_pull(&mut self, id: &str, pl: Pull, at: Rectangle) -> Task<Message> {
        let Pull::By(d) = pl else {
            self.bar.pulled = None;
            if self.bar.bubble.take().is_some() && self.persist_settings {
                self.tablet.save();
            }
            return Task::none();
        };
        let Some(b) = find(shown(self), id).cloned() else { return Task::none() };
        let action = b.action(Event::Pull).to_string();
        if action != "width" {
            if self.bar.pulled.is_none() {
                self.bar.pulled = Some(0.0);
                return self.bar_action(&b, &action, at);
            }
            return Task::none();
        }
        // The button's pen; sideways it gets thicker (right, up beside the page) or thinner.
        let from = match self.bar.pulled {
            Some(w) => w,
            None => {
                if !on(self, &b) {
                    let _ = self.bar_use(&b, at);
                }
                let w = self.tablet.set().width_now();
                self.bar.pulled = Some(w);
                w
            }
        };
        let along = if place(self, shown(self)).upright() { -d.y } else { d.x };
        let w = (from * (along / 140.0).exp()).clamp(0.4, 24.0);
        self.tablet.set_mut().use_width(w);
        self.bar.bubble = Some((at, w));
        Task::none()
    }

    /// A gesture's action (core bars::GESTURE_ACTIONS).
    pub(crate) fn gesture_action(&mut self, what: &str) -> Task<Message> {
        if self.show_settings || !matches!(self.screen, Screen::Notebook(_)) || self.bar_edit.open {
            return Task::none();
        }
        match what {
            "undo" => self.handle(tm(tablet::Msg::Undo)),
            "redo" => self.handle(tm(tablet::Msg::Redo)),
            "last" => self.last_tool(),
            "eraser" => {
                if self.tablet.tool == Tool::Eraser { self.last_tool() } else { self.handle(tm(tablet::Msg::Tool(Tool::Eraser))) }
            }
            "bar" => {
                let now = folded(self, shown(self));
                self.bar.fold = (shown(self).folded == now).then_some(!now);
                Task::none()
            }
            _ => Task::none(),
        }
    }

    /// Saves the bars after a change here.
    pub(crate) fn keep_bars(&mut self) {
        self.bar.fold = None;
        if self.persist_settings {
            self.settings.save();
        }
    }

    /// The pen went down, moved or lifted at a window point (every pen event over the pages comes
    /// here first): the bar gives way to it.
    pub(crate) fn bar_pen(&mut self, down: bool, at: Point) {
        if !down {
            self.bar.back_at = (self.bar.away || self.bar.dodge != 0.0).then(|| Instant::now() + BACK_AFTER);
            return;
        }
        let def = shown(self);
        let (hides, float) = (def.hide_writing, floats(self, def));
        self.bar.back_at = None;
        self.bar.away = hides;
        // Opened to use one thing: it folds again.
        if float && self.bar.fold == Some(false) {
            self.bar.fold = None;
        }
        let r = self.bar.rect.get();
        if float && !hides && r.width > 0.0 {
            // From where it sits without having given way.
            let y = r.y - self.bar.dodge;
            let d = bars::dodge(r.x, y, r.width, r.height, at.x, at.y, NEAR, self.window.height);
            if d != 0.0 || !Rectangle::new(Point::new(r.x, r.y), r.size()).expand(NEAR).contains(at) {
                self.bar.dodge = d;
            }
        }
    }

    /// Two short taps of the pen on one spot (gesture "pen"): `true` when this lift was the
    /// second; the dots it left are taken back.
    pub(crate) fn pen_tapped_twice(&mut self, down: bool, t: u64, at: Point) -> bool {
        if self.settings.gesture_pen == "none" || crate::ios::supported() {
            return false;
        }
        if down {
            self.bar.pen = Some((t, at, 0.0));
            return false;
        }
        let Some((t0, from, _)) = self.bar.pen.take() else { return false };
        if !matches!(self.tablet.tool, Tool::Pen | Tool::Marker | Tool::Eraser | Tool::Lasso | Tool::Rect) {
            return false;
        }
        self.bar.pen_taps.touch(t0, t, from.x, from.y, from.distance(at), PEN_SLOP)
    }

    /// The undo steps before the first tap (the double tap goes back to them).
    pub(crate) fn note_first_tap(&mut self, steps: usize, t: u64) {
        if !self.bar.pen_taps.waits(t) {
            self.bar.undo_before = steps;
        }
    }

    pub(crate) fn undo_before_taps(&self) -> usize {
        self.bar.undo_before
    }
}

/// Whether the bar in use shows the timer (else its time is a chip at the page's corner).
pub fn shows_timer(app: &App) -> bool {
    let def = shown(app);
    def.buttons.iter().any(|b| b.kind == "timer") && !folded(app, def)
}

/// Whether the bar in use has ⚙ (else the outline's head carries it).
pub fn has_settings(app: &App) -> bool {
    holds(shown(app), "settings")
}

/// The tool in use when its button is no longer in any bar shown: the pen instead (as on the
/// tablet).
pub fn settle_tool(app: &App) -> Task<Message> {
    let def = shown(app);
    let gone = |kind: &str| !holds(def, kind);
    let off = match app.tablet.tool {
        Tool::Marker => gone("marker"),
        Tool::Lasso | Tool::Rect | Tool::Snip | Tool::Space => gone("select"),
        Tool::Laser => gone("laser"),
        _ => false,
    };
    if crate::mode() == crate::Mode::Tablet && off { Task::done(tm(tablet::Msg::Tool(Tool::Pen))) } else { Task::none() }
}

fn paper(key: &str) -> Option<Background> {
    Some(match key {
        "blank" => Background::Blank,
        "lines" => Background::Lines,
        "grid" => Background::Grid,
        "dots" => Background::Dots,
        "cornell" => Background::Cornell,
        _ => return None,
    })
}

// --- widgets ------------------------------------------------------------------------------------------

/// A button's touches: a click or tap, a right click or a finger held, and (with `pull`) held
/// and drawn out of the bar.
struct Touched<'a> {
    content: Element<'a, Message>,
    on: Box<dyn Fn(Event, Rectangle) -> Message + 'a>,
    #[allow(clippy::type_complexity)]
    pull: Option<(Vector, Box<dyn Fn(Pull, Rectangle) -> Message + 'a>)>,
}

#[derive(Default)]
struct TouchState {
    pressed: Option<Point>,
    pulling: bool,
    at: Point,
    finger: widgets::Finger,
}

impl Touched<'_> {
    /// The pointer held is at `at`: whether it pulls (and told so).
    fn pulls(&self, st: &mut TouchState, at: Point, bounds: Rectangle, shell: &mut Shell<'_, Message>) -> bool {
        let (Some(from), Some((out, f))) = (st.pressed, &self.pull) else { return false };
        let d = at - from;
        let away = d.x * out.x + d.y * out.y;
        let across = (d.x * out.y).abs() + (d.y * out.x).abs();
        if !st.pulling && away > PULL && away > across {
            st.pulling = true;
        }
        if st.pulling {
            shell.publish(f(Pull::By(d), bounds));
            shell.capture_event();
        }
        st.pulling
    }
}

impl Widget<Message, Theme, iced::Renderer> for Touched<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<TouchState>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(TouchState::default())
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }
    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }
    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
    }
    fn update(&mut self, tree: &mut Tree, event: &iced::Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &iced::Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, viewport: &Rectangle) {
        use iced::Event as E;
        use mouse::{Button as B, Event as M};
        let bounds = layout.bounds();
        // Where the button is in the window (inside a bar that slid the layout is shifted).
        let over = cursor.is_over(bounds);
        if !shell.is_event_captured() {
            let st = tree.state.downcast_mut::<TouchState>();
            match st.finger.track(event, bounds, true, shell) {
                widgets::Touch::Down(p) => st.pressed = Some(p),
                widgets::Touch::Move(p) => {
                    if self.pulls(st, p, bounds, shell) {
                        return;
                    }
                }
                widgets::Touch::Hold(_) if !st.pulling => {
                    st.pressed = None;
                    shell.publish((self.on)(Event::Hold, bounds));
                }
                widgets::Touch::Up { at, held, .. } => {
                    st.pressed = None;
                    if std::mem::take(&mut st.pulling) {
                        if let Some((_, f)) = &self.pull {
                            shell.publish(f(Pull::End, bounds));
                        }
                    } else if !held && bounds.contains(at) {
                        shell.publish((self.on)(Event::Tap, bounds));
                    }
                }
                widgets::Touch::Lost => {
                    st.pressed = None;
                    if std::mem::take(&mut st.pulling)
                        && let Some((_, f)) = &self.pull
                    {
                        shell.publish(f(Pull::End, bounds));
                    }
                }
                _ => {}
            }
            match event {
                E::Mouse(M::ButtonPressed(B::Left)) if over => st.pressed = Some(cursor.position().unwrap_or(st.at)),
                E::Mouse(M::CursorMoved { position }) => {
                    st.at = *position;
                    if !st.finger.down() && self.pulls(st, cursor.position().unwrap_or(*position), bounds, shell) {
                        return;
                    }
                }
                E::Mouse(M::ButtonReleased(B::Left)) => {
                    let pressed = st.pressed.take().is_some();
                    if std::mem::take(&mut st.pulling) {
                        if let Some((_, f)) = &self.pull {
                            shell.publish(f(Pull::End, bounds));
                        }
                    } else if pressed && over {
                        shell.publish((self.on)(Event::Tap, bounds));
                    }
                }
                E::Mouse(M::ButtonPressed(B::Right)) if over => {
                    shell.publish((self.on)(Event::Hold, bounds));
                    shell.capture_event();
                    return;
                }
                _ => {}
            }
        }
        self.content.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
    }
    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &iced::Renderer) -> mouse::Interaction {
        let inner = self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer);
        if inner == mouse::Interaction::None && cursor.is_over(layout.bounds()) { mouse::Interaction::Pointer } else { inner }
    }
    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }
}

impl<'a> From<Touched<'a>> for Element<'a, Message> {
    fn from(w: Touched<'a>) -> Self {
        Element::new(w)
    }
}

/// The bar's place: beside the pages (`at` None) or lying over them at an edge or where it was
/// let go; it says where it is, vanishes while the pen writes, and opens the editor when a spot
/// of it without its own is right-clicked or held.
struct Spot<'a> {
    content: Element<'a, Message>,
    at: Option<(Place, [f32; 2])>,
    dodge: f32,
    hidden: bool,
    on_hold: Message,
    out: &'a Cell<Rectangle>,
}

impl Widget<Message, Theme, iced::Renderer> for Spot<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<widgets::Finger>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(widgets::Finger::default())
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }
    fn size(&self) -> Size<Length> {
        if self.at.is_some() { Size::new(Length::Fill, Length::Fill) } else { self.content.as_widget().size() }
    }
    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        const M: f32 = 8.0;
        let Some((place, share)) = self.at else {
            let child = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
            return layout::Node::with_children(child.size(), vec![child]);
        };
        let room = limits.max();
        let inner = layout::Limits::new(Size::ZERO, Size::new((room.width - 2.0 * M).max(0.0), (room.height - 2.0 * M).max(0.0)));
        let child = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, &inner);
        let s = child.size();
        let mid = |r: f32, l: f32| ((r - l) / 2.0).max(M);
        let at = match place {
            Place::Top => Point::new(mid(room.width, s.width), M),
            Place::Bottom => Point::new(mid(room.width, s.width), (room.height - s.height - M).max(M)),
            Place::Left => Point::new(M, mid(room.height, s.height)),
            Place::Right => Point::new((room.width - s.width - M).max(M), mid(room.height, s.height)),
            Place::Float => {
                let (x, y) = bars::float_origin(room.width, room.height, share, s.width, s.height, M);
                Point::new(x, y + self.dodge)
            }
        };
        layout::Node::with_children(room, vec![child.move_to(at)])
    }
    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        if let Some(l) = layout.children().next() {
            self.content.as_widget_mut().operate(&mut tree.children[0], l, renderer, operation);
        }
    }
    fn update(&mut self, tree: &mut Tree, event: &iced::Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &iced::Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, viewport: &Rectangle) {
        use iced::Event as E;
        use iced::touch::Event as T;
        let Some(l) = layout.children().next() else { return };
        let bounds = l.bounds();
        self.out.set(bounds);
        if self.hidden {
            return;
        }
        // The bar's own first: a button that takes the press keeps it.
        self.content.as_widget_mut().update(&mut tree.children[0], event, l, cursor, renderer, clipboard, shell, viewport);
        let free = !shell.is_event_captured();
        let finger = tree.state.downcast_mut::<widgets::Finger>();
        match event {
            E::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) if free && cursor.is_over(bounds) => {
                shell.publish(self.on_hold.clone());
                shell.capture_event();
            }
            // A finger only counts where it went down on nothing of the bar's own.
            E::Touch(T::FingerPressed { .. }) if !free => {}
            _ => {
                if let widgets::Touch::Hold(_) = finger.track(event, bounds, true, shell) {
                    shell.publish(self.on_hold.clone());
                }
            }
        }
        // Lying over the pages it is solid: nothing under it gets the press.
        if self.at.is_some() {
            let on = match event {
                E::Mouse(mouse::Event::ButtonPressed(_) | mouse::Event::WheelScrolled { .. }) => cursor.is_over(bounds),
                E::Touch(T::FingerPressed { position, .. }) => bounds.contains(*position),
                _ => false,
            };
            if on {
                shell.capture_event();
            }
        }
    }
    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &iced::Renderer) -> mouse::Interaction {
        let Some(l) = layout.children().next().filter(|_| !self.hidden) else { return mouse::Interaction::None };
        let inner = self.content.as_widget().mouse_interaction(&tree.children[0], l, cursor, viewport, renderer);
        if self.at.is_some() && inner == mouse::Interaction::None && cursor.is_over(l.bounds()) { mouse::Interaction::Idle } else { inner }
    }
    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        if let Some(l) = layout.children().next().filter(|_| !self.hidden) {
            self.out.set(l.bounds());
            self.content.as_widget().draw(&tree.children[0], renderer, theme, style, l, cursor, viewport);
        }
    }
    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &iced::Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, Message, Theme, iced::Renderer>> {
        let l = layout.children().next().filter(|_| !self.hidden)?;
        self.content.as_widget_mut().overlay(&mut tree.children[0], l, renderer, viewport, translation)
    }
}

impl<'a> From<Spot<'a>> for Element<'a, Message> {
    fn from(w: Spot<'a>) -> Self {
        Element::new(w)
    }
}

/// The pages, listening for two or three fingers tapped at once (the content gets every event as
/// ever; a pinch or a swipe is no tap).
fn fingers<'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    Element::new(Fingers { content })
}

struct Fingers<'a> {
    content: Element<'a, Message>,
}

struct FingersState {
    taps: bars::FingerTaps,
    since: Instant,
}

impl Widget<Message, Theme, iced::Renderer> for Fingers<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<FingersState>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(FingersState { taps: Default::default(), since: Instant::now() })
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }
    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }
    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
    }
    fn update(&mut self, tree: &mut Tree, event: &iced::Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &iced::Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, viewport: &Rectangle) {
        use iced::touch::Event as T;
        if let iced::Event::Touch(t) = event {
            let st = tree.state.downcast_mut::<FingersState>();
            let now = st.since.elapsed().as_millis() as u64;
            match t {
                T::FingerPressed { id, position } if layout.bounds().contains(*position) => st.taps.down(id.0, position.x, position.y, now),
                T::FingerPressed { .. } => st.taps.cancel(),
                T::FingerMoved { id, position } => st.taps.moved(id.0, position.x, position.y, 14.0),
                T::FingerLifted { id, .. } => {
                    if let Some(n) = st.taps.up(id.0, now) {
                        shell.publish(bm(Msg::Fingers(n)));
                    }
                }
                T::FingerLost { .. } => st.taps.cancel(),
            }
        }
        self.content.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
    }
    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &iced::Renderer) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }
    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }
    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &iced::Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, Message, Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}
