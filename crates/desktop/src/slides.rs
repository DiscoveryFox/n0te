//! Slide mode ("Folienmodus"), per pane: only the current slide shows. "Bearbeiten" keeps the
//! tools and the bars, the view fits one slide above the bar under it (Weiter/Zurück), the keys
//! (Bild↑/↓, the arrows, space) and a swipe past the slide go slide by slide, panning stays on it.
//! "Präsentieren": full screen without bars; the slide as large as it gets in the chosen fit
//! (core `present`: Einpassen, An Breite, An Höhe, Füllen, Strecken), the small cluster (‹ n/N ›,
//! pen, laser, eraser, fit, ✕) as a row below it or a column beside it, never over it ("Knöpfe
//! ausblenden": it fades and the slide takes the whole screen). A finger tap at the left or right
//! edge turns (n0te Laptop: a click there); the pen writes everywhere, guests follow as ever.
//! Slides are the main pages; with "Seitenblätter als Folien" also the side pages in reading
//! order (left ones, the page, right ones). A board is one slide (its content fitted).

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{Operation, Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, mouse, overlay};
use iced::widget::{Space, Stack, column, container, row, stack, text};
use iced::{Alignment, Element, Event, Length, Padding, Point, Rectangle, Size, Task, Theme, Transformation, Vector, touch};
use n0te_core::ink::Rect;
use n0te_core::present::{self, Cluster, Fit, Place};

use crate::app::{App, Message, Open, Screen};
use crate::i18n::tr;
use crate::pages::{Camera, MAX_ZOOM, MIN_ZOOM};
use crate::theme::{self, p};
use crate::ui::{self, Glyph};
use crate::widgets::{self, anchored};

/// Slide mode of one pane (in [`Open::slides`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Slides {
    /// Full screen without bars ("Präsentieren"), else "Bearbeiten".
    pub present: bool,
    /// The slide shown (its sheet): stays the same slide when pages are added or folded.
    pub sheet: String,
    /// How the slide fills the screen while presenting (from the settings).
    pub fit: Fit,
    /// A menu of the presenting controls, at its button (window bounds).
    pub menu: Option<(Card, Rectangle)>,
    /// "Knöpfe ausblenden": the controls faded (a move of the pointer or a finger brings them back).
    pub faded: bool,
    /// When the controls were last used (they fade [`FADE`] after).
    pub woke: Instant,
    /// Strecken: the factors the pane is drawn stretched by (across, down), as laid out; the
    /// pen comes in window coordinates and is mapped back with them.
    pub stretch: Cell<(f32, f32)>,
    /// Where the controls are on the screen (window coordinates), as laid out (None: not shown).
    pub controls: Cell<Option<Rectangle>>,
    /// How far the view was pulled past the slide (px, across and down) and when last: a
    /// swipe or a scroll past it turns to the next or previous slide.
    pull: (f32, f32),
    pull_at: Option<Instant>,
    /// Presenting: a change of slide running (since when, forward) — the new slide comes in as
    /// the settings' "Übergang" says.
    pub change: Option<(Instant, bool)>,
    /// Presenting started from the normal view (not from slide mode): where the view was and
    /// its zoom lock. Leaving presenting goes back there instead of into slide mode (1.0).
    pub before: Option<(crate::pages::Camera, bool)>,
}

impl Slides {
    fn new(present: bool, sheet: String, fit: Fit) -> Slides {
        Slides { present, sheet, fit, menu: None, faded: false, woke: Instant::now(), stretch: Cell::new((1.0, 1.0)), controls: Cell::new(None), pull: (0.0, 0.0), pull_at: None, change: None, before: None }
    }

    /// The controls were used: they show (again) and fade [`FADE`] later.
    pub fn wake(&mut self) {
        self.woke = Instant::now();
        self.faded = false;
    }
}

/// A menu of the presenting controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Card {
    /// The pen's colours and widths (n0te Tablet).
    Pen,
    /// How the slide fills the screen, "Knöpfe ausblenden".
    Fit,
    /// The laser's look (colour, size, trail).
    Laser,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// Slide mode on in the active pane (true: presenting), at the page in view.
    Start(bool),
    /// From presenting back to "Bearbeiten" (true) or slide mode off (false).
    Stop(bool),
    Next,
    Prev,
    First,
    Last,
    /// "Seitenblätter als Folien" on / off (kept in the settings).
    Sides(bool),
    /// Presenting: the laser (n0te Laptop: the mouse points while it is on).
    Laser,
    /// How a slide fills the screen while presenting (kept in the settings).
    Fit(Fit),
    /// "Knöpfe ausblenden" on / off (kept in the settings).
    Hide(bool),
    /// How a slide gives way to the next, how long (ms), top to bottom (kept in the settings).
    Transition(present::Transition),
    Duration(u32),
    Vertical(bool),
    /// A menu of the presenting controls at its button (None: closed).
    Menu(Option<(Card, Rectangle)>),
    /// The pointer moved or a finger touched while presenting: faded controls come back.
    Wake,
    /// Something picked in a menu of the presenting controls (a colour, a width): done, and
    /// the menu closes.
    Pick(Box<Message>),
}

pub fn sm(m: Msg) -> Message {
    Message::Slides(m)
}

/// How far a swipe or scroll pulls past the slide before it turns (part of the view).
const PULL: f32 = 0.22;
/// A pull older than this is forgotten (a new gesture starts from nothing).
const PULL_GAP: Duration = Duration::from_millis(450);
/// Room around a slide while editing (px).
const MARGIN: f32 = 24.0;
/// Editing: the bar under the slide (16 px from the bottom, ~50 high) and room above it: the
/// slide fits above that.
pub const BAR_ROOM: f32 = 76.0;
/// Room between the presenting controls and the screen's edge (and the slide).
const GAP: f32 = 10.0;
/// "Knöpfe ausblenden": the controls fade this long after they were last used.
pub const FADE: Duration = Duration::from_secs(3);
/// The part of the slide's width at either side where a finger tap turns (n0te Laptop's mouse:
/// [`MOUSE_ZONE`]).
pub const TOUCH_ZONE: f32 = 0.10;
pub const MOUSE_ZONE: f32 = 0.15;

/// The slides of pane `o`, in order: its main pages as laid out (folded groups' pages aren't
/// there), with `sides` the left side pages (outermost first), the page, the right ones.
pub fn list(o: &Open, sides: bool) -> Vec<String> {
    let pages = &o.pages.pages;
    let mut out = Vec::new();
    for main in pages.iter().filter(|p| p.placed.side == 0) {
        if sides {
            let mut left: Vec<_> = pages.iter().filter(|p| p.placed.main_node == main.placed.main_node && p.placed.side < 0).collect();
            left.sort_by_key(|p| p.placed.side);
            out.extend(left.into_iter().map(|p| p.placed.sheet_id.clone()));
        }
        out.push(main.placed.sheet_id.clone());
        if sides {
            let mut right: Vec<_> = pages.iter().filter(|p| p.placed.main_node == main.placed.main_node && p.placed.side > 0).collect();
            right.sort_by_key(|p| p.placed.side);
            out.extend(right.into_iter().map(|p| p.placed.sheet_id.clone()));
        }
    }
    out
}

/// The slide nearest the middle of the view (the page under it, else the main page in view).
fn slide_in_view(o: &Open, slides: &[String]) -> Option<String> {
    let c = o.camera;
    let (cx, cy) = (c.x + c.viewport.width / c.zoom / 2.0, c.y + c.viewport.height / c.zoom / 2.0);
    if let Some(p) = o.pages.sheet_at(cx, cy).filter(|p| slides.contains(&p.sheet_id)) {
        return Some(p.sheet_id.clone());
    }
    let n = o.pages.current_number(&c);
    o.pages.pages.iter().find(|p| p.placed.side == 0 && p.placed.number == n).map(|p| p.placed.sheet_id.clone()).or_else(|| slides.first().cloned())
}

/// Where in the view (px from its top-left) the slide fits, and how: presenting, the whole
/// view (the controls lie outside it; stretched, the view has the slide's shape and it fits
/// whole); editing, inside a margin and above the bar under it.
fn frame(sl: &Slides, viewport: Size) -> (Rect, Fit) {
    if sl.present {
        let fit = if sl.fit == Fit::Stretch { Fit::Whole } else { sl.fit };
        (Rect { x0: 0.0, y0: 0.0, x1: viewport.width, y1: viewport.height }, fit)
    } else {
        let bottom = (viewport.height - MARGIN.max(BAR_ROOM)).max(MARGIN + 1.0);
        (Rect { x0: MARGIN, y0: MARGIN, x1: (viewport.width - MARGIN).max(MARGIN + 1.0), y1: bottom }, Fit::Whole)
    }
}

/// The zoom at which slide `r` fills its frame in view `c`.
fn fit_zoom(sl: &Slides, c: Camera, r: Rect) -> f32 {
    let (area, fit) = frame(sl, c.viewport);
    fit.scale((area.width(), area.height()), (r.width().max(1.0), r.height().max(1.0))).0.clamp(MIN_ZOOM, MAX_ZOOM)
}

/// The camera fitting slide `sheet` into the view (a board: its content, on its own).
fn fit(o: &mut Open, sheet: &str) -> Camera {
    let c = o.camera;
    let Some(i) = o.pages.page_of_sheet(sheet) else { return c };
    if o.pages.pages[i].placed.is_board() {
        if let Some(cam) = o.pages.enter_board(sheet, c) {
            return cam;
        }
    }
    o.pages.board = None;
    let r = o.pages.pages[i].placed.rect;
    let Some(sl) = o.slides.as_ref() else { return c };
    let (area, _) = frame(sl, c.viewport);
    let zoom = fit_zoom(sl, c, r);
    let at = present::placed(area, (r.width() * zoom, r.height() * zoom));
    Camera { x: r.x0 - at.x0 / zoom, y: r.y0 - at.y0 / zoom, zoom, ..c }
}

/// Keeps the view `c` on the slide (zoomed in it may pan within it, never past its edges or
/// smaller than fitting it) and says whether it was pulled far enough past the slide to turn:
/// -1 back, 1 on, 0 stay.
pub fn keep(o: &mut Open, c: Camera) -> (Camera, i32) {
    let Some(sl) = o.slides.as_ref() else { return (c, 0) };
    // A board on its own is endless: it isn't held.
    if o.pages.board.is_some() || c.viewport.width <= 0.0 {
        return (c, 0);
    }
    let Some(i) = o.pages.page_of_sheet(&sl.sheet) else { return (c, 0) };
    let r = o.pages.pages[i].placed.rect;
    let min = fit_zoom(sl, c, r);
    let (area, _) = frame(sl, c.viewport);
    let mut k = c;
    // The view changed size (full screen, a pane resized, the controls moved): the slide fits it again.
    let resized = c.viewport != o.camera.viewport;
    if resized {
        k.zoom = min;
    }
    if k.zoom < min {
        // Zoomed out past the slide: it fits again, around its middle.
        k.zoom = min;
    }
    // Along each side: a slide shorter than the frame sits in its middle; a longer one covers it
    // (panning stays inside the slide). `start`: the frame's start in the view (px).
    // Newly fitted to a frame it is taller than (An Breite): from the slide's top (one wider
    // than it, from its middle; core `present::placed`).
    let hold = |x: f32, lo: f32, hi: f32, start: f32, len: f32, down: bool| {
        let view = len / k.zoom;
        let at = x + start / k.zoom;
        let at = if hi - lo <= view + 0.01 || (resized && !down) {
            (lo + hi) / 2.0 - view / 2.0
        } else if resized {
            lo
        } else {
            at.clamp(lo, hi - view)
        };
        at - start / k.zoom
    };
    k.x = hold(k.x, r.x0, r.x1, area.x0, area.width(), false);
    k.y = hold(k.y, r.y0, r.y1, area.y0, area.height(), true);
    let Some(sl) = o.slides.as_mut() else { return (k, 0) };
    // Pulled past it (only at the fitting zoom: zoomed in, panning is looking around).
    let now = Instant::now();
    if sl.pull_at.is_none_or(|t| now.duration_since(t) > PULL_GAP) {
        sl.pull = (0.0, 0.0);
    }
    let fitted = (c.zoom - min).abs() < min * 0.02;
    let (dx, dy) = ((c.x - k.x) * k.zoom, (c.y - k.y) * k.zoom);
    if fitted && !resized && c.zoom == o.camera.zoom && (dx.abs() > 0.5 || dy.abs() > 0.5) {
        sl.pull.0 += dx;
        sl.pull.1 += dy;
        sl.pull_at = Some(now);
    }
    let turn = if sl.pull.0.abs() > c.viewport.width * PULL {
        sl.pull.0.signum() as i32
    } else if sl.pull.1.abs() > c.viewport.height * PULL {
        sl.pull.1.signum() as i32
    } else {
        0
    };
    if turn != 0 {
        sl.pull = (0.0, 0.0);
        sl.pull_at = None;
    }
    (k, turn)
}

/// Where pane `o`'s pages are on the screen (window coordinates): its view, stretched while it
/// presents stretched (the pen writes there).
pub fn screen_rect(o: &Open) -> Rectangle {
    let k = o.slides.as_ref().filter(|s| s.present).map_or((1.0, 1.0), |s| s.stretch.get());
    Rectangle::new(o.camera.origin, Size::new(o.camera.viewport.width * k.0, o.camera.viewport.height * k.1))
}

/// Whether pane `o` presents.
pub fn presents(o: &Open) -> bool {
    o.slides.as_ref().is_some_and(|s| s.present)
}

/// Whether a menu of pane `o`'s presenting controls is open (the pen taps it like a finger).
pub fn menu_open(o: &Open) -> bool {
    o.slides.as_ref().is_some_and(|s| s.present && s.menu.is_some())
}

/// The presenting controls where they float over the slide (hidden ones brought back without
/// a band to go to): the pen taps them like a finger.
pub fn floating(o: &Open) -> Option<Rectangle> {
    o.slides.as_ref().filter(|s| s.present && !s.faded).and_then(|s| s.controls.get()).filter(|r| screen_rect(o).intersects(r))
}

// --- the controls ------------------------------------------------------------------------------

/// The bar under the slide while editing: ‹ Zurück · n / N · Weiter ›, Präsentieren, ✕.
pub fn bar<'a>(app: &'a App, o: &'a Open) -> Element<'a, Message> {
    let key = o.key;
    let route = move |m: Msg| crate::split::route(key, sm(m));
    let slides = list(o, app.settings.slides_sides);
    let at = o.slides.as_ref().and_then(|s| slides.iter().position(|x| *x == s.sheet)).unwrap_or(0);
    let r = row![
        ui::bar_btn(Glyph::ArrowLeft, tr("Zurück"), (at > 0).then(|| route(Msg::Prev))),
        container(text(format!("{} / {}", at + 1, slides.len().max(1))).font(theme::meta_font()).size(13).color(p().text)).padding([0, 10]),
        ui::bar_btn(Glyph::ArrowRight, tr("Weiter"), (at + 1 < slides.len()).then(|| route(Msg::Next))),
        ui::bar_divider(),
        ui::bar_btn(Glyph::Maximize, tr("Präsentieren"), Some(route(Msg::Start(true)))),
        ui::bar_btn(Glyph::Close, tr("Beenden"), Some(route(Msg::Stop(false)))),
    ]
    .spacing(4)
    .align_y(Alignment::Center);
    container(container(r).padding([6, 10]).style(ui::bar_style(22.0)).id(bar_id())).align_bottom(Length::Fill).center_x(Length::Fill).padding(Padding { bottom: 16.0, ..Padding::ZERO }).into()
}

/// The editing bar (tests find it by it).
pub fn bar_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-slides-bar")
}

/// The presenting controls as a row (false) or a column (true) (tests find them by it).
pub fn controls_id(upright: bool) -> iced::widget::Id {
    iced::widget::Id::new(if upright { "n0te-present-column" } else { "n0te-present-row" })
}

/// A button of the presenting controls by name ("pen", "laser", "eraser", "fit", "stop"),
/// as a row or a column (tests find them by it).
pub fn button_id(name: &str, upright: bool) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-present-{name}-{}", if upright { "c" } else { "r" }))
}

/// The fit modes as the menus name them.
pub fn fit_label(f: Fit) -> &'static str {
    match f {
        Fit::Whole => tr("Einpassen"),
        Fit::Width => tr("An Breite"),
        Fit::Height => tr("An Höhe"),
        Fit::Fill => tr("Füllen"),
        Fit::Stretch => tr("Strecken"),
    }
}

fn fit_glyph(f: Fit) -> Glyph {
    match f {
        Fit::Whole => Glyph::Page,
        Fit::Width => Glyph::Right,
        Fit::Height => Glyph::Down,
        Fit::Fill => Glyph::Crop,
        Fit::Stretch => Glyph::Maximize,
    }
}

/// The size of pane `o`'s slide (page points; a board: none to fit, the screen's shape).
fn slide_size(o: &Open, sl: &Slides) -> Option<(f32, f32)> {
    if o.pages.board.is_some() {
        return None;
    }
    let r = o.pages.pages.get(o.pages.page_of_sheet(&sl.sheet)?)?.placed.rect;
    Some((r.width().max(1.0), r.height().max(1.0)))
}

/// The presenting pane: the slide as large as the fit allows over the whole window, the
/// controls below or beside it (or fading over it), the edges turning at a finger tap.
pub fn presenting<'a>(app: &'a App, o: &'a Open) -> Element<'a, Message> {
    let Some(sl) = o.slides.as_ref() else { return app.pane_view(o, true) };
    let key = o.key;
    let route = move |m: Msg| crate::split::route(key, sm(m));
    let slides = list(o, app.settings.slides_sides);
    let at = slides.iter().position(|x| *x == sl.sheet).unwrap_or(0);
    let tablet = crate::mode() == crate::Mode::Tablet;
    let size = slide_size(o, sl);
    let fit = if size.is_some() { sl.fit } else { Fit::Whole };
    let mut pane = app.pane_view(o, true);
    match size {
        Some((w, h)) if fit == Fit::Stretch => pane = Stretched { content: pane, aspect: w / h, out: &sl.stretch }.into(),
        _ => sl.stretch.set((1.0, 1.0)),
    }
    // A change of slide running: the new one comes in (moving, fading, growing).
    if let Some(look) = change_look(app, sl) {
        pane = Moving { content: pane, look }.into();
    }
    let hide = app.settings.slides_hide;
    let taps = EdgeTaps { on_turn: Box::new(move |d| route(if d > 0 { Msg::Next } else { Msg::Prev })), wake: hide.then(|| route(Msg::Wake)), faded: sl.faded, mouse: !tablet };
    let stage = Stage {
        children: vec![stack![pane, taps].into(), cluster(app, o, sl, at, slides.len(), false), cluster(app, o, sl, at, slides.len(), true)],
        slide: size.unwrap_or((16.0, 9.0)),
        fit,
        row_only: size.is_none(),
        hide,
        shown: !sl.faded,
        out: &sl.controls,
    };
    let mut layers: Vec<Element<'a, Message>> = vec![stage.into()];
    if let Some((card, anchor)) = sl.menu {
        let content = match card {
            Card::Pen => pen_card(app, o),
            Card::Fit => fit_card(app, o),
            Card::Laser => crate::laser_ui::menu(app),
        };
        layers.push(widgets::dismiss(route(Msg::Menu(None))).into());
        layers.push(widgets::popup(anchor, content).into());
    }
    Stack::with_children(layers).into()
}

/// How the new slide looks now, while a change runs (None: it shows as it is).
fn change_look(app: &App, sl: &Slides) -> Option<present::Look> {
    let (since, forward) = sl.change?;
    let tr = present::Transition::from_key(&app.settings.slides_transition);
    let t = since.elapsed().as_secs_f32() * 1000.0 / app.settings.slides_ms.max(1) as f32;
    (tr != present::Transition::None && t < 1.0).then(|| present::looks(tr, t, forward, app.settings.slides_vertical).1)
}

/// Whether a change of slide is running in a pane (the frame clock runs meanwhile).
pub fn changing(app: &App) -> bool {
    matches!(&app.screen, Screen::Notebook(s) if s.panes.iter().any(|o| o.slides.as_ref().is_some_and(|sl| change_look(app, sl).is_some())))
}

/// The presenting controls as a row or a column (`upright`): ‹ n/N ›, the pen (picked again or
/// held: its colours and widths), the laser, the eraser (n0te Laptop: the mouse's laser), the
/// fit, ✕.
fn cluster<'a>(app: &'a App, o: &'a Open, sl: &'a Slides, at: usize, n: usize, upright: bool) -> Element<'a, Message> {
    use crate::tablet::{Msg as T, Tool};
    let key = o.key;
    let route = move |m: Msg| crate::split::route(key, sm(m));
    let hover = || Message::Chrome(crate::editor::Msg::Hover);
    let round = |g: Glyph, on: bool, m: Option<Message>| ui::tool(g, on, m.is_some()).on_press_maybe(m);
    let named = |e: Element<'a, Message>, name: &str| -> Element<'a, Message> { container(e).id(button_id(name, upright)).into() };
    let divider = || -> Element<'a, Message> {
        if upright {
            container(container(iced::widget::Space::new()).width(22).height(1).style(|_| container::Style { background: Some(p().border.into()), ..Default::default() })).padding([6, 0]).into()
        } else {
            ui::bar_divider()
        }
    };
    let counter: Element<'a, Message> = if upright {
        container(text(format!("{}/{}", at + 1, n.max(1))).font(theme::meta_font()).size(11).color(p().text)).center_x(38).padding([4, 0]).into()
    } else {
        container(text(format!("{} / {}", at + 1, n.max(1))).font(theme::meta_font()).size(13).color(p().text)).padding([0, 8]).into()
    };
    let mut items: Vec<Element<'a, Message>> = vec![round(Glyph::ArrowLeft, false, (at > 0).then(|| route(Msg::Prev))).into(), counter, round(Glyph::ArrowRight, false, (at + 1 < n).then(|| route(Msg::Next))).into(), divider()];
    if crate::mode() == crate::Mode::Tablet {
        let tool = app.tablet.tool;
        let pen_on = tool == Tool::Pen;
        let pen_menu = move |b: Rectangle| route(Msg::Menu(Some((Card::Pen, b))));
        // The pen: picks it; picked already (or held): its colours and widths.
        let pen = anchored(round(Glyph::Pen, pen_on, Some(hover())), move |b| if pen_on { pen_menu(b) } else { Message::Tablet(T::Tool(Tool::Pen)) }).on_hold(pen_menu);
        items.push(named(widgets::tip(pen, tr("Stift · nochmal tippen: Farbe und Breite")), "pen"));
        // The laser: picks it; picked already (or held): its look.
        let laser_on = tool == Tool::Laser;
        let laser_menu = move |b: Rectangle| route(Msg::Menu(Some((Card::Laser, b))));
        let laser = anchored(round(Glyph::Laser, laser_on, Some(hover())), move |b| if laser_on { laser_menu(b) } else { Message::Tablet(T::Tool(Tool::Laser)) }).on_hold(laser_menu);
        items.push(named(widgets::tip(laser, tr("Laserpointer · nochmal tippen: Farbe, Größe, Spur")), "laser"));
        items.push(named(round(Glyph::Eraser, tool == Tool::Eraser, Some(Message::Tablet(T::Tool(Tool::Eraser)))).into(), "eraser"));
    } else {
        let on = o.pages.own_laser.borrow().mouse;
        // A hold (right click): its look.
        let laser = anchored(round(Glyph::Laser, on, Some(hover())), move |_| route(Msg::Laser)).on_hold(move |b: Rectangle| route(Msg::Menu(Some((Card::Laser, b)))));
        items.push(named(widgets::tip(laser, tr("Laserpointer (oder L halten) · Rechtsklick: Farbe, Größe, Spur")), "laser"));
    }
    items.push(divider());
    let fit = anchored(round(fit_glyph(sl.fit), false, Some(hover())), move |b| route(Msg::Menu(Some((Card::Fit, b)))));
    items.push(named(widgets::tip(fit, tr("Folie anpassen")), "fit"));
    items.push(named(widgets::tip(round(Glyph::Restore, false, Some(route(Msg::Stop(true)))), tr("Präsentation beenden (Esc)")), "stop"));
    let body: Element<'a, Message> = if upright { column(items).spacing(2).align_x(Alignment::Center).into() } else { row(items).spacing(2).align_y(Alignment::Center).into() };
    container(body).padding(if upright { [8, 6] } else { [6, 8] }).style(ui::bar_style(24.0)).id(controls_id(upright)).into()
}

/// The pen's colours (the palette in use) and widths, as in the bar (n0te Tablet).
fn pen_card<'a>(app: &'a App, o: &'a Open) -> Element<'a, Message> {
    use crate::tablet::{Msg as T, Tool};
    let key = o.key;
    let t = &app.tablet;
    // Picked: the pen draws with it and the card closes.
    let pick = move |m: T| crate::split::route(key, sm(Msg::Pick(Box::new(Message::Tablet(m)))));
    let set = t.set();
    let ink = matches!(t.tool, Tool::Pen | Tool::Marker);
    let mut colors = row![].spacing(2).align_y(Alignment::Center);
    for (i, c) in set.colors().iter().enumerate() {
        colors = colors.push(container(ui::swatch(crate::pages::argb(*c | 0xFF00_0000), ink && i == set.color && set.free.is_none()).on_press(pick(T::Color(i)))).id(iced::widget::Id::from(format!("n0te-present-color-{i}"))));
    }
    let mut widths = row![].spacing(2).align_y(Alignment::Center);
    for (i, w) in set.widths.iter().enumerate() {
        widths = widths.push(container(ui::width_dot(*w, i == set.width && set.free_width.is_none()).on_press(pick(T::Width(i)))).id(iced::widget::Id::from(format!("n0te-present-width-{i}"))));
    }
    container(column![colors, widths].spacing(8).align_x(Alignment::Center)).padding([10, 12]).style(ui::bar_style(22.0)).into()
}

/// How the slide fills the screen (the one chosen ticked), and "Knöpfe ausblenden" (a switch).
/// (How one slide gives way to the next is in the Präsentieren menu.)
fn fit_card<'a>(app: &'a App, o: &'a Open) -> Element<'a, Message> {
    let key = o.key;
    let route = move |m: Msg| crate::split::route(key, sm(m));
    let now = o.slides.as_ref().map_or(Fit::Whole, |s| s.fit);
    let mut items: Vec<Element<'a, Message>> = vec![ui::section(tr("Folie anpassen"))];
    for f in Fit::ALL {
        items.push(ui::check_item(fit_glyph(f), fit_label(f), f == now, route(Msg::Fit(f))));
    }
    items.push(ui::divider());
    let hide = app.settings.slides_hide;
    items.push(ui::switch_item(Some(Glyph::Hand), tr("Knöpfe ausblenden"), hide, route(Msg::Hide(!hide))));
    ui::compact(items)
}

/// A transition's name.
pub fn transition_label(t: present::Transition) -> &'static str {
    match t {
        present::Transition::None => tr("Keiner"),
        present::Transition::Fade => tr("Überblenden"),
        present::Transition::Slide => tr("Schieben"),
        present::Transition::Zoom => tr("Zoomen"),
    }
}

/// A row that is one of a few, without an icon (the transitions): its name, ticked when chosen.
fn choice_row<'a>(title: &str, on: bool, m: Message, id: iced::widget::Id) -> Element<'a, Message> {
    let mut r = row![Space::new().width(19), text(title.to_string()).size(14).wrapping(text::Wrapping::None).width(Length::Fill)].spacing(14).align_y(Alignment::Center);
    if on {
        r = r.push(ui::glyph(Glyph::Check, p().accent, 18.0));
    }
    container(iced::widget::button(r).padding([9, 16]).width(Length::Fill).on_press(m).style(ui::item_style(false))).id(id).into()
}

/// Präsentieren (0.53.0, its own button in the bar): presenting, slide mode on or off; then how a
/// slide fills the screen and how one gives way to the next (each a smaller menu in its place:
/// [`crate::editor::Chrome::sub`] "fit" / "transition"), side pages as slides, the controls fading.
pub fn present_menu<'a>(app: &'a App, o: &'a Open) -> Element<'a, Message> {
    use crate::editor::Msg as C;
    let st = &app.settings;
    let sub = |name: Option<&'static str>| Message::Chrome(C::Sub(name));
    let fit = Fit::from_key(&st.slides_fit);
    let tr_now = present::Transition::from_key(&st.slides_transition);
    let items: Vec<Element<'a, Message>> = match app.chrome.sub {
        Some("fit") => {
            let mut v = vec![ui::back_item(tr("Folie anpassen"), sub(None))];
            v.extend(Fit::ALL.into_iter().map(|f| ui::check_item(fit_glyph(f), fit_label(f), f == fit, sm(Msg::Fit(f)))));
            v
        }
        Some("transition") => {
            let mut v = vec![ui::back_item(tr("Übergang"), sub(None))];
            v.extend(present::Transition::ALL.into_iter().map(|t| choice_row(transition_label(t), t == tr_now, sm(Msg::Transition(t)), iced::widget::Id::from(format!("n0te-slides-transition-{}", t.key())))));
            if tr_now != present::Transition::None {
                let speeds = [(200, tr("Schnell")), (400, tr("Mittel")), (800, tr("Langsam"))];
                let at = speeds.iter().position(|(ms, _)| *ms == st.slides_ms).unwrap_or(usize::MAX);
                v.push(ui::section(tr("Tempo")));
                v.push(ui::seg(&speeds.map(|(_, l)| l), at, move |i| sm(Msg::Duration(speeds[i].0)), None));
            }
            v.push(ui::section(tr("Richtung")));
            v.push(ui::seg(&[tr("Waagrecht"), tr("Senkrecht")], usize::from(st.slides_vertical), |i| sm(Msg::Vertical(i == 1)), None));
            v
        }
        _ => {
            let mut v = vec![container(ui::item(Glyph::Play, tr("Präsentieren"), None, sm(Msg::Start(true)))).id(menu_id("present")).into()];
            v.push(if o.slides.is_some() {
                container(ui::item(Glyph::Close, tr("Folienmodus beenden"), None, sm(Msg::Stop(false)))).id(menu_id("stop")).into()
            } else {
                container(ui::item(Glyph::Page, tr("Folienmodus"), None, sm(Msg::Start(false)))).id(menu_id("slides")).into()
            });
            v.push(ui::divider());
            v.push(container(ui::item_more(Glyph::Maximize, tr("Folie anpassen"), Some(fit_label(fit)), sub(Some("fit")))).id(menu_id("fit")).into());
            v.push(container(ui::item_more(Glyph::Swap, tr("Übergang"), Some(transition_label(tr_now)), sub(Some("transition")))).id(menu_id("transition")).into());
            v.push(container(ui::switch_item(Some(Glyph::Right), tr("Mit Seitenblättern"), st.slides_sides, sm(Msg::Sides(!st.slides_sides)))).id(menu_id("sides")).into());
            v.push(container(ui::switch_item(Some(Glyph::Hand), tr("Knöpfe ausblenden"), st.slides_hide, sm(Msg::Hide(!st.slides_hide)))).id(menu_id("hide")).into());
            v
        }
    };
    ui::compact(items)
}

/// A row of the Präsentieren menu by name ("present", "slides", "stop", "fit", "transition",
/// "sides", "hide"; tests find them by it).
pub fn menu_id(name: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-present-menu-{name}"))
}

// --- what it does ------------------------------------------------------------------------------

impl App {
    pub(crate) fn on_slides(&mut self, m: Msg) -> Task<Message> {
        // A switch or a choice in the Präsentieren menu keeps it open (its submenus too).
        if !matches!(m, Msg::Sides(_) | Msg::Fit(_) | Msg::Hide(_) | Msg::Transition(_) | Msg::Duration(_) | Msg::Vertical(_)) {
            self.chrome.menu = None;
        }
        let sides = self.settings.slides_sides;
        // Anything done with the controls keeps them in view a while longer.
        if let Some(sl) = self.pane_mut().and_then(|o| o.slides.as_mut()) {
            sl.wake();
            if !matches!(m, Msg::Menu(_) | Msg::Wake) {
                sl.menu = None;
            }
        }
        match m {
            Msg::Wake => Task::none(),
            Msg::Pick(m) => self.handle(*m),
            Msg::Menu(menu) => {
                if let Some(sl) = self.pane_mut().and_then(|o| o.slides.as_mut()) {
                    sl.menu = menu;
                }
                Task::none()
            }
            Msg::Fit(fit) => {
                self.settings.slides_fit = fit.key().into();
                if self.persist_settings {
                    self.settings.save();
                }
                // Every pane in slide mode takes it (the view fits again as it changes shape).
                if let Screen::Notebook(s) = &mut self.screen {
                    for o in s.panes.iter_mut() {
                        if let Some(sl) = o.slides.as_mut() {
                            sl.fit = fit;
                            let sheet = sl.sheet.clone();
                            if sl.present {
                                o.camera = self::fit(o, &sheet);
                            }
                        }
                    }
                }
                Task::none()
            }
            Msg::Hide(on) => {
                self.settings.slides_hide = on;
                if self.persist_settings {
                    self.settings.save();
                }
                Task::none()
            }
            Msg::Transition(_) | Msg::Duration(_) | Msg::Vertical(_) => {
                match m {
                    Msg::Transition(t) => self.settings.slides_transition = t.key().into(),
                    Msg::Duration(ms) => self.settings.slides_ms = ms.clamp(100, 2000),
                    Msg::Vertical(v) => self.settings.slides_vertical = v,
                    _ => {}
                }
                if self.persist_settings {
                    self.settings.save();
                }
                Task::none()
            }
            Msg::Sides(on) => {
                self.settings.slides_sides = on;
                if self.persist_settings {
                    self.settings.save();
                }
                // The slide shown stays when it still is one; else the main page it belongs to.
                if let Some(o) = self.pane_mut()
                    && let Some(sl) = &o.slides
                {
                    let slides = list(o, on);
                    if !slides.contains(&sl.sheet) {
                        let main = o.pages.pages.iter().find(|p| p.placed.sheet_id == sl.sheet).map(|p| p.placed.main_node.clone());
                        if let Some(s) = main.and_then(|n| o.pages.pages.iter().find(|p| p.placed.node == n)).map(|p| p.placed.sheet_id.clone()) {
                            self.show_slide(&s);
                        }
                    }
                }
                Task::none()
            }
            Msg::Start(present) => {
                let fit = Fit::from_key(&self.settings.slides_fit);
                let Some(o) = self.pane_mut() else { return Task::none() };
                let slides = list(o, sides);
                let was = o.slides.clone();
                let Some(sheet) = was.as_ref().map(|s| s.sheet.clone()).or_else(|| slide_in_view(o, &slides)) else { return Task::none() };
                let mut next = Slides::new(present, sheet.clone(), fit);
                next.before = match &was {
                    None if present => Some((o.camera, o.zoom_lock)),
                    None => None,
                    Some(w) => w.before,
                };
                o.slides = Some(next);
                self.page_panel = false;
                self.show_slide(&sheet);
                if present && !was.is_some_and(|w| w.present) {
                    self.say(tr("Präsentation: Pfeiltasten oder Tippen links/rechts blättern, Esc beendet"));
                    return window_mode(iced::window::Mode::Fullscreen);
                }
                Task::none()
            }
            Msg::Stop(keep) => {
                let Some(o) = self.pane_mut() else { return Task::none() };
                let Some(sl) = o.slides.take() else { return Task::none() };
                {
                    let mut own = o.pages.own_laser.borrow_mut();
                    if own.mouse {
                        own.mouse = false;
                        own.lift(crate::pages::laser_now());
                    }
                }
                if keep && sl.before.is_none() {
                    o.slides = Some(Slides::new(false, sl.sheet.clone(), sl.fit));
                    self.show_slide(&sl.sheet);
                } else {
                    if o.pages.board.is_some()
                        && let Some(c) = o.pages.exit_board(o.camera)
                    {
                        o.camera = c;
                    }
                    // Presenting came from the normal view: back to the same place and zoom lock.
                    if let Some((camera, lock)) = sl.before {
                        o.camera = camera;
                        o.zoom_lock = lock;
                    }
                }
                if sl.present { window_mode(iced::window::Mode::Windowed) } else { Task::none() }
            }
            Msg::Next | Msg::Prev | Msg::First | Msg::Last => {
                let Some(o) = self.pane() else { return Task::none() };
                let Some(sl) = &o.slides else { return Task::none() };
                let slides = list(o, sides);
                let at = slides.iter().position(|s| *s == sl.sheet).unwrap_or(0);
                let to = match m {
                    Msg::Next => (at + 1).min(slides.len().saturating_sub(1)),
                    Msg::Prev => at.saturating_sub(1),
                    Msg::First => 0,
                    _ => slides.len().saturating_sub(1),
                };
                if let Some(s) = slides.get(to).cloned()
                    && to != at
                {
                    self.show_slide(&s);
                    // Presenting: the new slide comes in as the settings say.
                    let animate = present::Transition::from_key(&self.settings.slides_transition) != present::Transition::None;
                    if let Some(sl) = self.pane_mut().and_then(|o| o.slides.as_mut()).filter(|sl| sl.present && animate) {
                        sl.change = Some((Instant::now(), to > at));
                    }
                }
                Task::none()
            }
            Msg::Laser => {
                if let Some(o) = self.pane() {
                    let mut own = o.pages.own_laser.borrow_mut();
                    own.mouse = !own.mouse;
                    if !own.mouse {
                        own.lift(crate::pages::laser_now());
                    }
                }
                Task::none()
            }
        }
    }

    /// Shows slide `sheet` in the active pane, fitted (where others look follows).
    fn show_slide(&mut self, sheet: &str) {
        let Some(o) = self.pane_mut() else { return };
        let Some(sl) = o.slides.as_mut() else { return };
        sl.sheet = sheet.to_string();
        sl.pull = (0.0, 0.0);
        let c = fit(o, sheet);
        let id = o.id.clone();
        o.camera = c;
        self.send_presence(&id);
    }

    /// Keys while the active pane shows slides: Bild↑/↓, the arrows and space turn, Pos1/Ende
    /// go to the first/last, Esc leaves presenting, then slide mode. None: not for slides.
    pub(crate) fn slide_key(&mut self, key: &iced::keyboard::Key) -> Option<Task<Message>> {
        use iced::keyboard::{Key, key::Named};
        let sl = self.pane()?.slides.as_ref()?;
        let present = sl.present;
        let m = match key.as_ref() {
            Key::Named(Named::PageDown | Named::ArrowRight | Named::ArrowDown | Named::Space) => Msg::Next,
            Key::Named(Named::PageUp | Named::ArrowLeft | Named::ArrowUp) => Msg::Prev,
            Key::Named(Named::Home) => Msg::First,
            Key::Named(Named::End) => Msg::Last,
            Key::Named(Named::Escape) if sl.menu.is_some() => Msg::Menu(None),
            Key::Named(Named::Escape) => Msg::Stop(present),
            _ => return None,
        };
        Some(self.handle(sm(m)))
    }

    /// The slide shown changed size or the layout moved (folded, a page added): the slide is
    /// fitted again; a slide that is gone gives way to the nearest.
    pub(crate) fn slides_relayout(&mut self) {
        let sides = self.settings.slides_sides;
        let Screen::Notebook(s) = &mut self.screen else { return };
        for o in s.panes.iter_mut() {
            let Some(sl) = &o.slides else { continue };
            let slides = list(o, sides);
            if slides.contains(&sl.sheet) {
                continue;
            }
            match slide_in_view(o, &slides) {
                Some(next) => {
                    if let Some(sl) = o.slides.as_mut() {
                        sl.sheet = next.clone();
                    }
                    o.camera = fit(o, &next);
                }
                None => o.slides = None,
            }
        }
    }

    /// Every second: "Knöpfe ausblenden" fades the presenting controls [`FADE`] after they were
    /// last used (not while one of their menus is open).
    pub(crate) fn slides_tick(&mut self) {
        let hide = self.settings.slides_hide;
        let Screen::Notebook(s) = &mut self.screen else { return };
        for sl in s.panes.iter_mut().filter_map(|o| o.slides.as_mut()) {
            if hide && sl.present && !sl.faded && sl.menu.is_none() && sl.woke.elapsed() >= FADE {
                sl.faded = true;
            }
        }
    }

    /// A pen event from the platform (window coordinates) while a pane presents stretched:
    /// into the pane's own coordinates, as the pointer is (the page view's own events, the
    /// mouse standing in for the pen, are mapped by [`Stretched`] already).
    pub(crate) fn unstretch_pen(&self, e: &mut crate::tablet::pen::PenEvent) {
        if !e.real {
            return;
        }
        let Screen::Notebook(s) = &self.screen else { return };
        let Some((at, k)) = s.panes.iter().find_map(|o| o.slides.as_ref().filter(|sl| sl.present).map(|sl| (o.camera.origin, sl.stretch.get()))) else { return };
        if k == (1.0, 1.0) {
            return;
        }
        for p in &mut e.samples {
            p.x = at.x + (p.x - at.x) / k.0;
            p.y = at.y + (p.y - at.y) / k.1;
        }
    }
}

/// The window full screen or back.
fn window_mode(mode: iced::window::Mode) -> Task<Message> {
    iced::window::latest().and_then(move |id| iced::window::set_mode(id, mode))
}

// --- the presenting screen's widgets ------------------------------------------------------------

/// The presenting screen's layout (core `present::stage`, with the controls' sizes as laid
/// out): the pane where the slide is as large as the fit allows, the controls as a row below
/// it or a column beside it; hidden ones float where a band has room, else over the slide.
struct Stage<'a> {
    /// The pane (with the edge taps), the controls as a row, as a column.
    children: Vec<Element<'a, Message>>,
    slide: (f32, f32),
    fit: Fit,
    /// A board: no slide to fit, the controls as a row below.
    row_only: bool,
    hide: bool,
    shown: bool,
    out: &'a Cell<Option<Rectangle>>,
}

#[derive(Debug, Default, Clone, Copy)]
struct StageState {
    right: bool,
}

impl Stage<'_> {
    /// The controls laid out (1: the row, 2: the column), if they show.
    fn controls(&self, tree: &Tree) -> Option<usize> {
        self.shown.then(|| if tree.state.downcast_ref::<StageState>().right { 2 } else { 1 })
    }
}

impl<'a> Widget<Message, Theme, iced::Renderer> for Stage<'a> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<StageState>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(StageState::default())
    }
    fn children(&self) -> Vec<Tree> {
        self.children.iter().map(Tree::new).collect()
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.children);
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }
    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let size = limits.max();
        let loose = layout::Limits::new(Size::ZERO, size);
        let row = self.children[1].as_widget_mut().layout(&mut tree.children[1], renderer, &loose);
        let column = self.children[2].as_widget_mut().layout(&mut tree.children[2], renderer, &loose);
        let (r, c) = (row.size(), column.size());
        let cluster = Cluster { row: (r.width, r.height), column: (!self.row_only).then_some((c.width, c.height)), gap: GAP };
        let st = present::stage(Rect { x0: 0.0, y0: 0.0, x1: size.width, y1: size.height }, self.slide, self.fit, cluster, self.hide);
        let area = Size::new(st.area.width().max(1.0), st.area.height().max(1.0));
        let pane = self.children[0].as_widget_mut().layout(&mut tree.children[0], renderer, &layout::Limits::new(area, area)).move_to(Point::new(st.area.x0, st.area.y0));
        let right = st.place == Place::Right;
        tree.state.downcast_mut::<StageState>().right = right;
        // The one not used lies out of sight (it gets nothing and isn't drawn).
        let away = Point::new(-100_000.0, -100_000.0);
        let at = Point::new(st.controls.x0, st.controls.y0);
        let (row, column) = if right { (row.move_to(away), column.move_to(at)) } else { (row.move_to(at), column.move_to(away)) };
        layout::Node::with_children(size, vec![pane, row, column])
    }
    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        for ((child, state), l) in self.children.iter_mut().zip(&mut tree.children).zip(layout.children()) {
            child.as_widget_mut().operate(state, l, renderer, operation);
        }
    }
    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &iced::Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, viewport: &Rectangle) {
        let ls: Vec<Layout<'_>> = layout.children().collect();
        let mut cursor = cursor;
        let shown = self.controls(tree);
        self.out.set(shown.map(|i| ls[i].bounds()));
        if let Some(i) = shown {
            self.children[i].as_widget_mut().update(&mut tree.children[i], event, ls[i], cursor, renderer, clipboard, shell, viewport);
            if shell.is_event_captured() {
                return;
            }
            // Over the controls (floating over the slide) the pane doesn't get the pointer.
            if cursor.is_over(ls[i].bounds()) {
                cursor = cursor.levitate();
            }
        }
        self.children[0].as_widget_mut().update(&mut tree.children[0], event, ls[0], cursor, renderer, clipboard, shell, viewport);
    }
    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &iced::Renderer) -> mouse::Interaction {
        let ls: Vec<Layout<'_>> = layout.children().collect();
        if let Some(i) = self.controls(tree)
            && cursor.is_over(ls[i].bounds())
        {
            return self.children[i].as_widget().mouse_interaction(&tree.children[i], ls[i], cursor, viewport, renderer);
        }
        self.children[0].as_widget().mouse_interaction(&tree.children[0], ls[0], cursor, viewport, renderer)
    }
    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        let ls: Vec<Layout<'_>> = layout.children().collect();
        self.children[0].as_widget().draw(&tree.children[0], renderer, theme, style, ls[0], cursor, viewport);
        if let Some(i) = self.controls(tree) {
            use iced::advanced::Renderer as _;
            renderer.with_layer(ls[i].bounds().expand(2.0), |r| self.children[i].as_widget().draw(&tree.children[i], r, theme, style, ls[i], cursor, viewport));
        }
    }
    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &iced::Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, Message, Theme, iced::Renderer>> {
        overlay::from_children(&mut self.children, tree, layout, renderer, viewport, translation)
    }
}

impl<'a> From<Stage<'a>> for Element<'a, Message> {
    fn from(w: Stage<'a>) -> Self {
        Element::new(w)
    }
}

/// Tests: stretch with the software renderer too. It scales only evenly (the ink would be
/// drawn unstretched), so the app fits the slide whole there; the tests check where the
/// pointer lands, which doesn't depend on drawing.
pub static SOFTWARE_STRETCH: AtomicBool = AtomicBool::new(false);

/// Strecken: the pane laid out at the slide's shape (the largest that fits its area) and drawn
/// stretched over the whole area, across and down by different factors. The pointer and the
/// fingers are mapped back, so everything in it (the pen's ink, stored in page points and
/// undistorted when seen normally, the laser, hit tests, text boxes) works in its own
/// coordinates; letters scale by the factor across only. The factors go to `out` for the pen,
/// which comes in window coordinates ([`App::unstretch_pen`]).
/// The new slide during a change: drawn moved (shares of the pane), scaled about its middle,
/// and faded in from the presenting background (a veil over it).
struct Moving<'a> {
    content: Element<'a, Message>,
    look: present::Look,
}

impl Moving<'_> {
    fn transform(&self, b: Rectangle) -> Transformation {
        let l = self.look;
        let c = Point::new(b.x + b.width / 2.0, b.y + b.height / 2.0);
        Transformation::translate(c.x + l.dx * b.width, c.y + l.dy * b.height) * Transformation::scale(l.scale) * Transformation::translate(-c.x, -c.y)
    }
}

impl<'a> Widget<Message, Theme, iced::Renderer> for Moving<'a> {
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
    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &iced::Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, viewport: &Rectangle) {
        self.content.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
    }
    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &iced::Renderer) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }
    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        use iced::advanced::Renderer as _;
        let b = layout.bounds();
        renderer.with_layer(b, |r| {
            r.with_transformation(self.transform(b), |r| self.content.as_widget().draw(&tree.children[0], r, theme, style, layout, cursor, viewport));
        });
        let veil = 1.0 - self.look.alpha.clamp(0.0, 1.0);
        if veil > 0.0 {
            renderer.with_layer(b, |r| r.fill_quad(renderer::Quad { bounds: b, ..Default::default() }, theme::alpha(p().chrome, veil)));
        }
    }
    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &iced::Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, Message, Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

impl<'a> From<Moving<'a>> for Element<'a, Message> {
    fn from(w: Moving<'a>) -> Self {
        Element::new(w)
    }
}

struct Stretched<'a> {
    content: Element<'a, Message>,
    /// The slide's width / height.
    aspect: f32,
    out: &'a Cell<(f32, f32)>,
}

#[derive(Debug, Clone, Copy)]
struct StretchState {
    k: (f32, f32),
}

/// A transformation scaling by `k` (across, down) about `origin`, and the factors it really
/// has. (iced makes only even scales; two orthographic projections give an uneven one, its
/// factors exact to 1/65536.)
fn stretching(origin: Point, k: (f32, f32)) -> (Transformation, (f32, f32)) {
    const Q: u32 = 1 << 16;
    let q = |f: f32| ((f * Q as f32).round().clamp(1.0, u32::MAX as f32 / 2.0)) as u32;
    let s = Transformation::orthographic(q(k.0), q(k.1)).inverse() * Transformation::orthographic(Q, Q);
    let d = Vector::new(1.0, 1.0) * s;
    (Transformation::translate(origin.x, origin.y) * s * Transformation::translate(-origin.x, -origin.y), (d.x, d.y))
}

/// The factors stretching a pane of `size` at the slide's shape `aspect` over it (one is 1).
pub fn stretch_factors(size: Size, aspect: f32) -> (f32, f32) {
    if size.width <= 0.0 || size.height <= 0.0 || aspect <= 0.0 {
        return (1.0, 1.0);
    }
    if size.width / size.height > aspect { (size.width / (size.height * aspect), 1.0) } else { (1.0, size.height * aspect / size.width) }
}

impl Stretched<'_> {
    fn unmap(origin: Point, k: (f32, f32), p: Point) -> Point {
        Point::new(origin.x + (p.x - origin.x) / k.0, origin.y + (p.y - origin.y) / k.1)
    }
    fn cursor(origin: Point, k: (f32, f32), c: mouse::Cursor) -> mouse::Cursor {
        match c {
            mouse::Cursor::Available(p) => mouse::Cursor::Available(Self::unmap(origin, k, p)),
            mouse::Cursor::Levitating(p) => mouse::Cursor::Levitating(Self::unmap(origin, k, p)),
            mouse::Cursor::Unavailable => mouse::Cursor::Unavailable,
        }
    }
    fn rect(origin: Point, k: (f32, f32), r: &Rectangle) -> Rectangle {
        let a = Self::unmap(origin, k, r.position());
        Rectangle::new(a, Size::new(r.width / k.0, r.height / k.1))
    }
    fn event(origin: Point, k: (f32, f32), e: &Event) -> Event {
        let u = |p: Point| Self::unmap(origin, k, p);
        match e {
            Event::Mouse(mouse::Event::CursorMoved { position }) => Event::Mouse(mouse::Event::CursorMoved { position: u(*position) }),
            Event::Touch(touch::Event::FingerPressed { id, position }) => Event::Touch(touch::Event::FingerPressed { id: *id, position: u(*position) }),
            Event::Touch(touch::Event::FingerMoved { id, position }) => Event::Touch(touch::Event::FingerMoved { id: *id, position: u(*position) }),
            Event::Touch(touch::Event::FingerLifted { id, position }) => Event::Touch(touch::Event::FingerLifted { id: *id, position: u(*position) }),
            Event::Touch(touch::Event::FingerLost { id, position }) => Event::Touch(touch::Event::FingerLost { id: *id, position: u(*position) }),
            e => e.clone(),
        }
    }
}

impl<'a> Widget<Message, Theme, iced::Renderer> for Stretched<'a> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<StretchState>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(StretchState { k: (1.0, 1.0) })
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }
    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let size = limits.max();
        let software = matches!(renderer, iced::Renderer::Secondary(_)) && !SOFTWARE_STRETCH.load(Ordering::Relaxed);
        let k = if software { (1.0, 1.0) } else { stretching(Point::ORIGIN, stretch_factors(size, self.aspect)).1 };
        let inner = Size::new(size.width / k.0, size.height / k.1);
        let child = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, &layout::Limits::new(inner, inner));
        tree.state.downcast_mut::<StretchState>().k = k;
        self.out.set(k);
        layout::Node::with_children(size, vec![child])
    }
    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        if let Some(l) = layout.children().next() {
            self.content.as_widget_mut().operate(&mut tree.children[0], l, renderer, operation);
        }
    }
    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &iced::Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, viewport: &Rectangle) {
        let Some(l) = layout.children().next() else { return };
        let k = tree.state.downcast_ref::<StretchState>().k;
        let o = layout.bounds().position();
        let (e, c, v) = (Self::event(o, k, event), Self::cursor(o, k, cursor), Self::rect(o, k, viewport));
        self.content.as_widget_mut().update(&mut tree.children[0], &e, l, c, renderer, clipboard, shell, &v);
    }
    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &iced::Renderer) -> mouse::Interaction {
        let Some(l) = layout.children().next() else { return mouse::Interaction::None };
        let k = tree.state.downcast_ref::<StretchState>().k;
        let o = layout.bounds().position();
        self.content.as_widget().mouse_interaction(&tree.children[0], l, Self::cursor(o, k, cursor), &Self::rect(o, k, viewport), renderer)
    }
    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        use iced::advanced::Renderer as _;
        let Some(l) = layout.children().next() else { return };
        let k = tree.state.downcast_ref::<StretchState>().k;
        let o = layout.bounds().position();
        let (t, _) = stretching(o, k);
        let (c, v) = (Self::cursor(o, k, cursor), Self::rect(o, k, viewport));
        renderer.with_layer(layout.bounds(), |r| r.with_transformation(t, |r| self.content.as_widget().draw(&tree.children[0], r, theme, style, l, c, &v)));
    }
    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &iced::Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, Message, Theme, iced::Renderer>> {
        let l = layout.children().next()?;
        self.content.as_widget_mut().overlay(&mut tree.children[0], l, renderer, viewport, translation)
    }
}

impl<'a> From<Stretched<'a>> for Element<'a, Message> {
    fn from(w: Stretched<'a>) -> Self {
        Element::new(w)
    }
}

/// Over the presented slide: a finger tap in the outer tenth at either side turns (a swipe
/// that starts there too); n0te Laptop's mouse clicks there as well. The pen (and n0te
/// Tablet's mouse, its stand-in) writes everywhere. With "Knöpfe ausblenden" a move of the
/// pointer or a finger brings the faded controls back.
struct EdgeTaps<'a> {
    on_turn: Box<dyn Fn(i32) -> Message + 'a>,
    wake: Option<Message>,
    faded: bool,
    mouse: bool,
}

#[derive(Debug, Default, Clone, Copy)]
struct TapState {
    /// The finger that went down in an edge: where, and which edge (-1 left, 1 right).
    finger: Option<(touch::Finger, Point, i32)>,
    /// When the controls were last woken from here (not every move needs to say so).
    woke: Option<Instant>,
}

/// A finger that moved less than this (px) tapped; one that went this far across swiped.
const TAP_SLOP: f32 = 24.0;
const SWIPE: f32 = 60.0;

impl<'a> Widget<Message, Theme, iced::Renderer> for EdgeTaps<'a> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<TapState>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(TapState::default())
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }
    fn layout(&mut self, _tree: &mut Tree, _renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }
    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, _renderer: &iced::Renderer, _clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, _viewport: &Rectangle) {
        let b = layout.bounds();
        let state = tree.state.downcast_mut::<TapState>();
        let edge = |p: Point, part: f32| {
            if !b.contains(p) {
                0
            } else if p.x < b.x + b.width * part {
                -1
            } else if p.x > b.x + b.width * (1.0 - part) {
                1
            } else {
                0
            }
        };
        let wake = |state: &mut TapState, shell: &mut Shell<'_, Message>| {
            if let Some(w) = &self.wake
                && (self.faded || state.woke.is_none_or(|t| t.elapsed() > Duration::from_secs(1)))
            {
                state.woke = Some(Instant::now());
                shell.publish(w.clone());
            }
        };
        match event {
            Event::Touch(touch::Event::FingerPressed { id, position }) if b.contains(*position) => {
                wake(state, shell);
                let side = edge(*position, TOUCH_ZONE);
                if side != 0 && state.finger.is_none() {
                    state.finger = Some((*id, *position, side));
                    shell.capture_event();
                }
            }
            Event::Touch(touch::Event::FingerMoved { id, .. }) if state.finger.is_some_and(|f| f.0 == *id) => shell.capture_event(),
            Event::Touch(touch::Event::FingerLifted { id, position }) if state.finger.is_some_and(|f| f.0 == *id) => {
                let Some((_, start, side)) = state.finger.take() else { return };
                let (dx, dy) = (position.x - start.x, position.y - start.y);
                let turn = if dx.abs() < TAP_SLOP && dy.abs() < TAP_SLOP {
                    side
                } else if dx.abs() > SWIPE && dx.abs() > dy.abs() {
                    if dx < 0.0 { 1 } else { -1 }
                } else {
                    0
                };
                if turn != 0 {
                    shell.publish((self.on_turn)(turn));
                }
                shell.capture_event();
            }
            Event::Touch(touch::Event::FingerLost { id, .. }) if state.finger.is_some_and(|f| f.0 == *id) => {
                state.finger = None;
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => wake(state, shell),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if self.mouse => {
                if let Some(p) = cursor.position() {
                    let side = edge(p, MOUSE_ZONE);
                    if side != 0 {
                        shell.publish((self.on_turn)(side));
                        shell.capture_event();
                    }
                }
            }
            _ => {}
        }
    }
    fn draw(&self, _tree: &Tree, _renderer: &mut iced::Renderer, _theme: &Theme, _style: &renderer::Style, _layout: Layout<'_>, _cursor: mouse::Cursor, _viewport: &Rectangle) {}
}

impl<'a> From<EdgeTaps<'a>> for Element<'a, Message> {
    fn from(w: EdgeTaps<'a>) -> Self {
        Element::new(w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pull_must_go_far_enough() {
        assert!(PULL > 0.1 && PULL < 0.5);
    }

    #[test]
    fn stretching_scales_unevenly_about_its_origin() {
        let (t, k) = stretching(Point::new(100.0, 50.0), (1.25, 1.0));
        assert!((k.0 - 1.25).abs() < 1e-4 && (k.1 - 1.0).abs() < 1e-4, "{k:?}");
        let p = Point::new(100.0, 50.0) * t;
        assert!((p.x - 100.0).abs() < 1e-2 && (p.y - 50.0).abs() < 1e-2, "the origin stays: {p:?}");
        let q = Point::new(500.0, 450.0) * t;
        assert!((q.x - 600.0).abs() < 1e-2 && (q.y - 450.0).abs() < 1e-2, "{q:?}");
        // And back.
        let back = Stretched::unmap(Point::new(100.0, 50.0), k, q);
        assert!((back.x - 500.0).abs() < 1e-2 && (back.y - 450.0).abs() < 1e-2);
    }

    #[test]
    fn the_stretch_makes_the_slides_shape_fill_the_pane() {
        // A 4:3 slide on 16:10: stretched across by 1.2.
        let k = stretch_factors(Size::new(1600.0, 1000.0), 4.0 / 3.0);
        assert!((k.0 - 1.2).abs() < 1e-4 && k.1 == 1.0);
        let k = stretch_factors(Size::new(1000.0, 1600.0), 4.0 / 3.0);
        assert!(k.0 == 1.0 && (k.1 - 1600.0 / 750.0).abs() < 1e-4);
        assert_eq!(stretch_factors(Size::ZERO, 1.0), (1.0, 1.0));
    }
}
