//! "Seiten teilen" as a map (1.0, board r3/Seiten2): every page of the notebook as it lies —
//! rows of pages with their side pages in columns, groups framed, boards wide — to pick pages
//! by page, row number, column name, group name, a dragged frame or a preset; at the right the
//! PDF as it will be, its order to drag by hand; then the PDF. The same picker gives a web
//! page's file field pages ("An die Seite geben"). Layout, picking and order: core `page_map`,
//! the same as Android's SharePicker.kt.
//!
//! The map pans with the wheel (Shift: across), a middle or right drag and a finger; it zooms
//! with Ctrl + wheel, two fingers and − / +. A click picks a page; a drag draws a frame (a
//! finger: resting first).

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::time::Instant;

use iced::widget::{Space, Stack, button, canvas, column, container, mouse_area, opaque, pin, responsive, row, scrollable, text};
use iced::{Alignment, Border, Color, Element, Length, Point, Rectangle, Renderer, Size, Task, Theme, keyboard, mouse, touch};
use n0te_core::ink::Rect;
use n0te_core::layout as nl;
use n0te_core::notebook::{ExportOrder, OutlineRow};
use n0te_core::page_map::{self, GUTTER_LEFT, GUTTER_TOP, PageMap, Share, Tile};

use crate::app::{App, Message};
use crate::i18n::{tr, trf};
use crate::pages::Pages;
use crate::theme::{self, alpha, p, s};
use crate::ui::{self, Glyph, Kind};

/// A row of the PDF's list (px).
pub const ROW_H: f32 = 47.0;
/// The PDF's list at the right.
pub const PANEL_W: f32 = 300.0;
/// Narrower than this, the list goes under the map.
pub const WIDE: f32 = 760.0;

/// The picker while it is open (in [`App::share_map`]).
pub struct Picker {
    pub notebook: String,
    pub map: PageMap,
    /// Every page laid out with all groups open: the pictures on the map and in the list.
    pages: Pages,
    index: HashMap<String, usize>,
    /// The outline with all groups open (the list view).
    outline: Vec<OutlineRow>,
    /// Picked sheet ids (any order) and the PDF's order.
    pub picked: Vec<String>,
    pub order: Vec<String>,
    /// The list instead of the map.
    pub list: bool,
    /// The view's top left (map units) and zoom; None: fitted at the first look.
    pub camera: Option<(f32, f32, f32)>,
    /// The row to show first (the page in view when it opened).
    focus: Option<usize>,
    /// The map's size on screen as last drawn (for − and +).
    seen: Cell<Size>,
    /// For a web page's file field ("Aus n0te: Seiten als PDF").
    pub upload: bool,
    /// A row of the PDF's list being dragged: where it is now.
    pub dragging: Option<usize>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// Opens the picker for the notebook in view.
    Open,
    Close,
    /// A page clicked.
    Tap(String),
    /// A row number, a column name, a group's name.
    Row(usize),
    Column(usize),
    Group(String),
    /// A frame dragged (map units).
    Frame(Rect),
    Preset(Preset),
    /// The view: top left (map units) and zoom.
    Camera(f32, f32, f32),
    Zoom(bool),
    /// The list instead of the map.
    List(bool),
    SidesAtEnd(bool),
    /// The PDF's list: a row's handle taken, the pointer over a place, let go.
    Grab(usize),
    DragTo(f32),
    Drop,
    /// "7 exportieren" / "An die Seite geben".
    Share,
}

/// The chips at the top.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    All,
    Main,
    Marked,
    None,
}

fn sm(m: Msg) -> Message {
    Message::ShareMap(m)
}

fn set(v: &[String]) -> HashSet<&str> {
    v.iter().map(String::as_str).collect()
}

/// Ids for tests.
pub fn id(name: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-share-map-{name}"))
}

impl Picker {
    fn order_kind(app: &App) -> ExportOrder {
        if app.settings.export_sides_at_end { ExportOrder::SidesAtEnd } else { ExportOrder::Inline }
    }

    /// The ids a preset picks.
    pub fn preset_ids(&self, p: Preset) -> Vec<String> {
        match p {
            Preset::All => self.map.all_ids(),
            Preset::Main => self.map.main_ids(),
            Preset::Marked => self.map.marked_ids(),
            Preset::None => Vec::new(),
        }
    }

    /// The view's top left and zoom for a map `w` × `h` on screen: as moved, else fitted with
    /// the page that was in view at the top; always kept in view.
    pub fn view_camera(&self, w: f32, h: f32) -> (f32, f32, f32) {
        let (x, y, z) = self.camera.unwrap_or_else(|| {
            let z = self.map.fit_zoom(w, h);
            let y = self.focus.and_then(|r| self.map.rows.get(r)).map_or(0.0, |r| r.y0 - 60.0);
            (0.0, y, z)
        });
        let z = z.clamp(page_map::MIN_ZOOM, page_map::MAX_ZOOM);
        let (x, y) = self.map.clamp_camera(x, y, z, w, h);
        (x, y, z)
    }

    fn label(t: &Tile) -> String {
        match t.side {
            0 if t.is_board() => trf("{} · Board", &[&t.number]),
            0 => trf("Seite {}", &[&t.number]),
            s if s < 0 && t.of > 1 => trf("{} · links {}", &[&t.number, &-s]),
            s if s < 0 => trf("{} · links", &[&t.number]),
            s if t.of > 1 => trf("{} · rechts {}", &[&t.number, &s]),
            _ => trf("{} · rechts", &[&t.number]),
        }
    }

    /// The small mark on a page of the map: its number, "L1" / "R2" beside it, "5 · Board".
    fn mark(t: &Tile) -> String {
        match t.side {
            0 if t.is_board() => trf("{} · Board", &[&t.number]),
            0 => t.number.to_string(),
            s if s < 0 => format!("L{}", -s),
            s => format!("R{s}"),
        }
    }

    fn format_of(t: &Tile) -> String {
        if t.is_board() { tr("Board").to_string() } else { crate::sidebar::format_name(t.spec.width, t.spec.height) }
    }
}

impl App {
    pub(crate) fn on_share_map(&mut self, m: Msg) -> Task<Message> {
        if let Msg::Open = m {
            let upload = self.browse.files.upload;
            let Some(o) = self.pane() else { return Task::none() };
            let all = o.nb.outline(true);
            let map = page_map::page_map(&all, &o.nb.marked());
            let pages = self.new_pages(&o.id, nl::layout(&all, &all, self.settings.layout()));
            let index = pages.pages.iter().enumerate().map(|(i, p)| (p.placed.sheet_id.clone(), i)).collect();
            // The page in view and its side pages, picked already (as before).
            let current = o.pages.current_number(&o.camera);
            let focus = map.rows.iter().position(|r| r.number == current);
            let picked = focus.map(|r| map.row_ids(r)).unwrap_or_default();
            let order = map.natural(&set(&picked), Picker::order_kind(self));
            let notebook = o.id.clone();
            self.export = None;
            self.chrome.menu = None;
            self.share_map = Some(Box::new(Picker { notebook, map, pages, index, outline: all, picked, order, list: false, camera: None, focus, seen: Cell::new(Size::ZERO), upload, dragging: None }));
            return Task::none();
        }
        let kind = Picker::order_kind(self);
        let Some(pk) = self.share_map.as_deref_mut() else { return Task::none() };
        let repick = |pk: &mut Picker, picked: Vec<String>| {
            pk.order = pk.map.merged(&pk.order, &set(&picked), kind);
            pk.picked = picked;
        };
        match m {
            Msg::Open => {}
            Msg::Close => {
                let upload = pk.upload;
                self.share_map = None;
                self.friends.pages_for = None;
                // A web page's file field waiting for pages gets nothing.
                if upload && std::mem::take(&mut self.browse.files.upload) {
                    return self.on_files(crate::web::files::Msg::Upload(None));
                }
            }
            Msg::Tap(id) => {
                let picked = page_map::toggle(&pk.picked, &[id]);
                repick(pk, picked);
            }
            Msg::Row(r) => {
                let ids = pk.map.row_ids(r);
                repick(pk, page_map::toggle(&pk.picked, &ids));
            }
            Msg::Column(c) => {
                let ids = pk.map.column_ids(c);
                repick(pk, page_map::toggle(&pk.picked, &ids));
            }
            Msg::Group(g) => {
                let ids = pk.map.group_ids(&g);
                repick(pk, page_map::toggle(&pk.picked, &ids));
            }
            Msg::Frame(r) => {
                let ids = pk.map.in_frame(r);
                repick(pk, page_map::toggle(&pk.picked, &ids));
            }
            Msg::Preset(p) => {
                let ids = pk.preset_ids(p);
                repick(pk, ids);
            }
            Msg::Camera(x, y, z) => pk.camera = Some((x, y, z.clamp(page_map::MIN_ZOOM, page_map::MAX_ZOOM))),
            Msg::Zoom(up) => {
                let size = pk.seen.get();
                let (x, y, z) = pk.view_camera(size.width, size.height);
                let to = page_map::zoom_step(z, up);
                let (x, y) = page_map::zoom_about(x, y, z, to, size.width / 2.0, size.height / 2.0);
                pk.camera = Some((x, y, to));
            }
            Msg::List(on) => pk.list = on,
            Msg::SidesAtEnd(on) => {
                // The order as the notebook has it then (a hand-made order starts over).
                let kind = if on { ExportOrder::SidesAtEnd } else { ExportOrder::Inline };
                pk.order = pk.map.natural(&set(&pk.picked), kind);
                return self.handle(Message::ExportSidesAtEnd(on));
            }
            Msg::Grab(i) => pk.dragging = Some(i),
            Msg::DragTo(y) => {
                if let Some(from) = pk.dragging {
                    let to = ((y / ROW_H).floor().max(0.0) as usize).min(pk.order.len().saturating_sub(1));
                    if to != from {
                        pk.order = page_map::moved(&pk.order, from, to);
                        pk.dragging = Some(to);
                    }
                }
            }
            Msg::Drop => pk.dragging = None,
            Msg::Share => {
                if pk.order.is_empty() {
                    self.say(tr("Keine Seite gewählt"));
                    return Task::none();
                }
                let ids = pk.order.clone();
                // (A web page's file field keeps waiting for this PDF: `upload` stays.)
                self.share_map = None;
                // "Seiten …" in a conversation (friends/give.rs).
                if let Some(chat) = self.friends.pages_for.take() {
                    return crate::friends::give::pages_picked(self, chat, ids);
                }
                return self.export_listed(ids);
            }
        }
        Task::none()
    }
}

// --- the view ----------------------------------------------------------------------------------

/// The picker over the notebook: the top bar, the map (or the list) and the PDF beside or under it.
pub fn view<'a>(app: &'a App, pk: &'a Picker) -> Element<'a, Message> {
    let inner = responsive(move |size| {
        let wide = size.width >= WIDE;
        let (bar, bar_h) = top_bar(pk, wide);
        let body_h = (size.height - bar_h - 1.0).max(0.0);
        let body: Element<'a, Message> = if wide {
            let map = map_pane(pk, Size::new(size.width - PANEL_W - 1.0, body_h));
            row![map, vline(), container(order_panel(app, pk, false)).width(PANEL_W).height(Length::Fill)].into()
        } else {
            // Narrow: the PDF as a sheet under the map.
            let sheet_h = (body_h * 0.45).clamp(200.0, 300.0);
            let map = map_pane(pk, Size::new(size.width, (body_h - sheet_h - 1.0).max(0.0)));
            column![map, hline(), container(order_panel(app, pk, true)).width(Length::Fill).height(sheet_h)].into()
        };
        column![bar, hline(), body].into()
    });
    let panel = container(inner).width(Length::Fill).height(Length::Fill).style(theme::panel).clip(true);
    let mut root = mouse_area(container(opaque(panel)).padding(16).width(Length::Fill).height(Length::Fill));
    // A row of the PDF's list dragged: let go anywhere.
    if pk.dragging.is_some() {
        root = root.on_release(sm(Msg::Drop));
    }
    root.into()
}

/// "seiten teilen", the presets as chips (the chosen one filled), ✕; narrow: the chips in a row
/// under the title. Its height with it.
fn top_bar<'a>(pk: &'a Picker, wide: bool) -> (Element<'a, Message>, f32) {
    let title = if pk.upload { tr("Seiten für die Webseite") } else { tr("Seiten teilen") };
    let picked = set(&pk.picked);
    let mut chips = row![].spacing(8).align_y(Alignment::Center);
    for (preset, label, name) in [(Preset::All, tr("Alles"), "all"), (Preset::Main, tr("Nur Hauptseiten"), "main"), (Preset::Marked, tr("Gemerkte"), "marked"), (Preset::None, tr("Keine"), "none")] {
        let ids = pk.preset_ids(preset);
        // Nothing marked: no "Gemerkte".
        if preset == Preset::Marked && ids.is_empty() {
            continue;
        }
        let on = ids.len() == picked.len() && ids.iter().all(|i| picked.contains(i.as_str()));
        chips = chips.push(container(chip(label, on).on_press(sm(Msg::Preset(preset)))).id(id(name)));
    }
    let chips = scrollable(chips).direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(0).scroller_width(0)));
    let close = container(button(container(ui::glyph(Glyph::Close, p().muted, 18.0)).center(34)).padding(0).on_press(sm(Msg::Close)).style(plain_round)).id(id("close"));
    let heading = container(theme::heading(title, 21.0).wrapping(text::Wrapping::None)).width(Length::Fill).clip(true);
    if wide {
        let top = row![heading, chips, Space::new().width(4), close].spacing(8).align_y(Alignment::Center);
        (container(top).padding([0, 18]).height(62).center_y(62).into(), 62.0)
    } else {
        let top = column![row![heading, close].spacing(8).align_y(Alignment::Center).height(54), chips].spacing(0);
        (container(top).padding(iced::Padding { top: 0.0, bottom: 10.0, left: 18.0, right: 10.0 }).height(98).into(), 98.0)
    }
}

fn hline<'a>() -> Element<'a, Message> {
    container(Space::new().height(1)).width(Length::Fill).style(theme::hairline).into()
}

fn vline<'a>() -> Element<'a, Message> {
    container(Space::new().width(1)).height(Length::Fill).style(theme::hairline).into()
}

/// A chip at the top: the chosen one (the picks are exactly it) filled with the text colour.
fn chip<'a>(label: &str, on: bool) -> button::Button<'a, Message> {
    let t = text(label.to_string()).size(13).color(if on { p().chrome } else { p().text }).wrapping(text::Wrapping::None);
    button(container(t).center_y(34)).padding([0, 13]).height(34).style(move |_, status| {
        let base = if on { p().text } else if s().fill == theme::Fill::Tonal { ui::tonal() } else { p().surface_2 };
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style { background: Some((if hovered && !on { mix(base, alpha(p().text, 0.08)) } else { base }).into()), text_color: p().text, border: Border { radius: s().button.min(17.0).into(), ..Border::default() }, ..Default::default() }
    })
}

/// A corner of at most `r`: the design's button radius decides (square designs stay square).
fn corner(r: f32) -> f32 {
    s().button.min(r)
}

fn mix(base: Color, top: Color) -> Color {
    let a = top.a;
    Color { r: base.r * (1.0 - a) + top.r * a, g: base.g * (1.0 - a) + top.g * a, b: base.b * (1.0 - a) + top.b * a, a: base.a.max(a) }
}

/// A round icon button without a frame (close, − / +).
fn plain_round(_: &Theme, status: button::Status) -> button::Style {
    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
    button::Style { background: hovered.then(|| theme::tint(0.08).into()), text_color: p().text, border: Border { radius: corner(17.0).into(), ..Border::default() }, ..Default::default() }
}

/// The map (or the list) with its floating controls: map/list at the bottom left, the zoom at
/// the bottom right.
fn map_pane<'a>(pk: &'a Picker, size: Size) -> Element<'a, Message> {
    pk.seen.set(size);
    let switch = {
        let cell = |g: Glyph, on: bool, m: Msg, name: &str| -> Element<'a, Message> {
            let b = button(container(ui::glyph(g, if on { p().chrome } else { p().text }, 15.0)).center(26)).padding(0).width(26).height(26).on_press(sm(m)).style(move |t, st| {
                if on { button::Style { background: Some(p().text.into()), border: Border { radius: corner(13.0).into(), ..Border::default() }, ..Default::default() } } else { plain_round(t, st) }
            });
            container(b).id(id(name)).into()
        };
        container(row![cell(Glyph::Grid, !pk.list, Msg::List(false), "as-map"), cell(Glyph::List, pk.list, Msg::List(true), "as-list")].spacing(4)).padding([4, 6]).style(floating)
    };
    if pk.list {
        let controls = container(switch).padding(14).width(Length::Fill).height(Length::Fill).align_bottom(Length::Fill);
        return Stack::new().push(list_view(pk)).push(controls).width(size.width).height(size.height).into();
    }
    let (x, y, z) = pk.view_camera(size.width, size.height);
    let v = View { x, y, z };
    let picked = set(&pk.picked);
    let numbers: HashMap<&str, usize> = pk.order.iter().enumerate().map(|(i, s)| (s.as_str(), i + 1)).collect();
    // The pages' pictures where they are on screen (boards are drawn by the canvas).
    let mut pictures = Stack::new().push(Space::new().width(Length::Fill).height(Length::Fill));
    let screen = Rectangle::new(Point::ORIGIN, size);
    for t in &pk.map.tiles {
        if t.is_board() {
            continue;
        }
        let r = v.rect(&t.rect);
        if !r.intersects(&screen) {
            continue;
        }
        if let Some(&i) = pk.index.get(&t.sheet_id) {
            pictures = pictures.push(pin(crate::pages::thumb(&pk.pages, i, r.width.max(4.0), false)).x(r.x).y(r.y));
        }
    }
    let zoom = {
        let b = |g: &str, m: Msg, name: &str| -> Element<'a, Message> { container(button(container(text(g.to_string()).size(16).color(p().text)).center(26)).padding(0).width(26).height(26).on_press(sm(m)).style(plain_round)).id(id(name)).into() };
        container(row![b("−", Msg::Zoom(false), "zoom-out"), text(format!("{} %", (z * 100.0).round())).font(theme::meta_font()).size(12).color(p().text).wrapping(text::Wrapping::None), b("+", Msg::Zoom(true), "zoom-in")].spacing(4).align_y(Alignment::Center))
            .padding([4, 8])
            .style(floating)
    };
    let controls = container(row![switch, Space::new().width(Length::Fill), zoom].align_y(Alignment::End)).padding(14).width(Length::Fill).height(Length::Fill).align_bottom(Length::Fill);
    let under = canvas(Under { map: &pk.map, v }).width(Length::Fill).height(Length::Fill);
    let over = canvas(Over { map: &pk.map, v, picked, numbers }).width(Length::Fill).height(Length::Fill);
    container(Stack::new().push(under).push(pictures).push(over).push(controls).width(size.width).height(size.height)).id(id("map")).clip(true).into()
}

/// The floating chips on the map (zoom, map/list).
fn floating(_: &Theme) -> container::Style {
    container::Style { background: Some(p().surface.into()), border: Border { color: p().border, width: 1.0, radius: s().button.min(18.0).into() }, ..Default::default() }
}

/// The list instead of the map: groups, pages with their titles, side pages under them; a
/// click picks (a page with its side pages, a side page alone, a group all of it).
fn list_view<'a>(pk: &'a Picker) -> Element<'a, Message> {
    let picked = set(&pk.picked);
    let numbers: HashMap<&str, usize> = pk.order.iter().enumerate().map(|(i, s)| (s.as_str(), i + 1)).collect();
    let mut col = column![].spacing(0);
    let check = |on: Share| -> Element<'a, Message> {
        let (bg, line) = match on {
            Share::All => (p().accent, p().accent),
            Share::Some => (alpha(p().accent, 0.25), p().accent),
            Share::None => (Color::TRANSPARENT, p().muted),
        };
        let mark: Element<'a, Message> = if on == Share::All { ui::glyph(Glyph::Check, p().on_accent, 14.0) } else { Space::new().into() };
        container(mark).center(20).style(move |_| container::Style { background: Some(bg.into()), border: Border { color: line, width: 1.5, radius: corner(6.0).into() }, ..Default::default() }).into()
    };
    let place = |id: &str| -> Element<'a, Message> {
        match numbers.get(id) {
            Some(n) => text(n.to_string()).size(13).font(theme::title_font()).color(p().accent).into(),
            None => Space::new().into(),
        }
    };
    for r in &pk.outline {
        match r {
            OutlineRow::Group { node, depth, title, .. } => {
                let ids = pk.map.group_ids(node);
                let line = row![
                    check(page_map::share(&ids, &picked)),
                    text(if title.is_empty() { tr("Gruppe").to_string() } else { title.clone() }).size(13).font(theme::title_font()).color(p().text).wrapping(text::Wrapping::None).width(Length::Fill),
                    text(ids.len().to_string()).size(12).font(theme::meta_font()).color(p().muted),
                ]
                .spacing(10)
                .align_y(Alignment::Center);
                col = col.push(button(line).padding(iced::Padding { top: 9.0, bottom: 9.0, left: 16.0 + *depth as f32 * 14.0, right: 16.0 }).width(Length::Fill).on_press(sm(Msg::Group(node.clone()))).style(ui::item_style(false)));
            }
            OutlineRow::Sheet { node, depth, sheet_id, .. } => {
                let Some(row_i) = pk.map.rows.iter().position(|x| x.node == *node) else { continue };
                let indent = 16.0 + *depth as f32 * 14.0;
                let main = pk.map.tile(sheet_id).expect("its tile");
                let on = picked.contains(sheet_id.as_str());
                let line = row![
                    check(if on { Share::All } else { Share::None }),
                    text(format!("{:02}", main.number)).size(12).font(theme::meta_font()).color(if on { p().accent } else { p().muted }).width(30),
                    text(sheet_title(main)).size(13).color(p().text).wrapping(text::Wrapping::None).width(Length::Fill),
                    text(Picker::format_of(main)).size(11.5).font(theme::meta_font()).color(p().muted).wrapping(text::Wrapping::None),
                    container(place(sheet_id)).width(26).align_right(26),
                ]
                .spacing(10)
                .align_y(Alignment::Center);
                // The page with its side pages (a click picks them all, or drops them).
                col = col.push(button(line).padding(iced::Padding { top: 7.0, bottom: 7.0, left: indent, right: 16.0 }).width(Length::Fill).on_press(sm(Msg::Row(row_i))).style(ui::item_style(false)));
                for &ti in &pk.map.rows[row_i].tiles {
                    let t = &pk.map.tiles[ti];
                    if t.side == 0 {
                        continue;
                    }
                    let on = picked.contains(t.sheet_id.as_str());
                    let mut what = if t.side < 0 { tr("Seitenblatt links").to_string() } else { tr("Seitenblatt rechts").to_string() };
                    let kind = sheet_kind(t);
                    if !kind.is_empty() {
                        what = format!("{what} · {kind}");
                    }
                    let line = row![
                        check(if on { Share::All } else { Share::None }),
                        text(format!("{:02} {}", t.number, Picker::mark(t))).size(12).font(theme::meta_font()).color(if on { p().accent } else { p().muted }).width(56),
                        text(what).size(12.5).color(alpha(p().text, 0.85)).wrapping(text::Wrapping::None).width(Length::Fill),
                        container(place(&t.sheet_id)).width(26).align_right(26),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center);
                    col = col.push(button(line).padding(iced::Padding { top: 5.0, bottom: 5.0, left: indent + 30.0, right: 16.0 }).width(Length::Fill).on_press(sm(Msg::Tap(t.sheet_id.clone()))).style(ui::item_style(false)));
                }
            }
        }
    }
    // Room at the end for the switch floating over it.
    col = col.push(Space::new().height(60));
    scrollable(container(col).padding([8, 0])).style(theme::scroll_dark).width(Length::Fill).height(Length::Fill).id(id("list")).into()
}

/// What kind of page it is, for the list ("Board", "PDF-Seite 3", "Textseite"; plain pages: "").
fn sheet_kind(t: &Tile) -> String {
    if t.is_board() {
        tr("Board").to_string()
    } else if let Some((_, page)) = &t.spec.pdf {
        trf("PDF-Seite {}", &[&(page + 1)])
    } else if t.spec.background == n0te_core::notebook::Background::Text {
        tr("Textseite").to_string()
    } else {
        String::new()
    }
}

/// A main page's name in the list: its title, else what it is.
fn sheet_title(t: &Tile) -> String {
    if !t.title.trim().is_empty() {
        return t.title.clone();
    }
    let kind = sheet_kind(t);
    if kind.is_empty() { tr("Seite").to_string() } else { kind }
}

/// "So wird das PDF": the order with a picture each, to drag; where the side pages go; the
/// action. `narrow`: a sheet under the map.
fn order_panel<'a>(app: &'a App, pk: &'a Picker, narrow: bool) -> Element<'a, Message> {
    let n = pk.order.len();
    let count = if n == 1 { tr("1 Seite").to_string() } else { trf("{} Seiten", &[&n]) };
    let head = row![text(if app.friends.pages_for.is_some() { tr("Das geht mit") } else { tr("So wird das PDF") }).font(theme::title_font()).size(17).color(p().text).width(Length::Fill), text(count).size(13).color(p().muted)].align_y(Alignment::Center);
    let tiles: Vec<&Tile> = pk.order.iter().filter_map(|id| pk.map.tile(id)).collect();
    // Formats only where they differ.
    let formats: HashSet<String> = tiles.iter().map(|t| Picker::format_of(t)).collect();
    let mut list = column![].spacing(0);
    for (k, t) in tiles.iter().enumerate() {
        let picture: Element<'a, Message> = match pk.index.get(&t.sheet_id) {
            Some(&i) if !t.is_board() => crate::pages::thumb(&pk.pages, i, 30.0, false).into(),
            _ => container(ui::glyph(Glyph::Board, p().muted, 16.0)).center_x(30).center_y(41).style(|_| container::Style { background: Some(p().paper.into()), border: Border { color: p().border, width: 1.0, radius: 4.0.into() }, ..Default::default() }).into(),
        };
        let mut words = column![text(Picker::label(t)).size(13.5).color(p().text).wrapping(text::Wrapping::None)];
        if formats.len() > 1 {
            words = words.push(text(Picker::format_of(t)).size(11).font(theme::meta_font()).color(p().muted).wrapping(text::Wrapping::None));
        }
        let handle = mouse_area(container(ui::glyph(Glyph::Menu, p().muted, 15.0)).center(30)).on_press(sm(Msg::Grab(k))).interaction(mouse::Interaction::Grab);
        let line = row![
            text((k + 1).to_string()).size(13).font(theme::title_font()).color(p().accent).width(22).align_x(iced::alignment::Horizontal::Right),
            container(picture).center_y(ROW_H - 6.0),
            container(words).width(Length::Fill),
            handle,
        ]
        .spacing(11)
        .align_y(Alignment::Center)
        .height(ROW_H);
        let held = pk.dragging == Some(k);
        list = list.push(container(line).style(move |_| container::Style { background: held.then(|| alpha(p().accent, 0.12).into()), border: Border { radius: 8.0.into(), ..Border::default() }, ..Default::default() }));
    }
    let mut area = mouse_area(list);
    if pk.dragging.is_some() {
        area = area.on_move(|at| sm(Msg::DragTo(at.y))).on_release(sm(Msg::Drop));
    }
    // Nothing picked: the place stays (the choices and the button keep theirs at the bottom).
    let empty: Element<'a, Message> = container(text(tr("Keine Seite gewählt")).size(13).color(p().muted)).width(Length::Fill).height(Length::Fill).into();
    let list: Element<'a, Message> = if n == 0 { empty } else { scrollable(area).spacing(6).style(theme::scroll_dark).height(Length::Fill).id(id("order")).into() };
    let sides = sides_seg(app.settings.export_sides_at_end);
    let action = {
        let (g, label) = if pk.upload {
            (Glyph::Send, tr("An die Seite geben").to_string())
        } else if n == 0 {
            (Glyph::Down, tr("Exportieren").to_string())
        } else if app.friends.pages_for.is_some() {
            (Glyph::Send, trf("{} anhängen", &[&n]))
        } else {
            (Glyph::Down, trf("{} exportieren", &[&n]))
        };
        let content = row![ui::glyph(g, p().on_accent, 15.0), theme::btn(&label).wrapping(text::Wrapping::None)].spacing(7).align_y(Alignment::Center);
        container(button(content).padding(theme::pad()).on_press_maybe((n > 0).then_some(sm(Msg::Share))).style(ui::btn_style(Kind::Primary))).id(id("share"))
    };
    // Where it goes (only a PDF of one's own), and that the pages stay white in dark designs.
    let note: Element<'a, Message> = if pk.upload || app.friends.pages_for.is_some() {
        Space::new().into()
    } else {
        text(trf("Nach {} · Seiten bleiben weiß, auch in dunklen Designs", &[&crate::app::shown_path(&app.export_dir)])).size(11.5).color(p().muted).into()
    };
    if narrow {
        let foot = row![container(sides).width(Length::Fill), action].spacing(8).align_y(Alignment::Center);
        return column![head, list, foot].spacing(8).padding([12, 18]).into();
    }
    column![head, list, text(tr("Seitenblätter")).size(12.5).color(p().muted), container(sides).padding([0, 0]), note, row![Space::new().width(Length::Fill), action]].spacing(11).padding(18).into()
}

/// "Bei ihrer Seite | Am Ende" across the panel (the board's segment: the chosen one filled).
fn sides_seg<'a>(at_end: bool) -> Element<'a, Message> {
    let cell = |label: &str, on: bool, end: bool, name: &str| -> Element<'a, Message> {
        let t = text(theme::cased(label)).size(10.5).font(theme::label_font()).color(if on { p().chrome } else { p().text }).wrapping(text::Wrapping::None);
        let b = button(container(t).center_x(Length::Fill).center_y(28)).padding([0, 4]).width(Length::Fill).height(28).on_press(sm(Msg::SidesAtEnd(end))).style(move |th, st| {
            if on { button::Style { background: Some(p().text.into()), border: Border { radius: s().button.min(13.0).into(), ..Border::default() }, ..Default::default() } } else { plain_round(th, st) }
        });
        container(b).width(Length::Fill).id(id(name)).into()
    };
    container(row![cell(tr("Bei ihrer Seite"), !at_end, false, "sides-inline"), cell(tr("Am Ende"), at_end, true, "sides-end")].spacing(2))
        .padding(3)
        .width(Length::Fill)
        .style(|_| container::Style { background: Some(p().chrome.into()), border: Border { color: p().border, width: 1.0, radius: s().button.min(16.0).into() }, ..Default::default() })
        .into()
}

// --- the map's canvases --------------------------------------------------------------------------

/// Where the map is on screen: its top left (map units) and zoom.
#[derive(Debug, Clone, Copy)]
struct View {
    x: f32,
    y: f32,
    z: f32,
}

impl View {
    fn sx(&self, x: f32) -> f32 {
        GUTTER_LEFT + (x - self.x) * self.z
    }
    fn sy(&self, y: f32) -> f32 {
        GUTTER_TOP + (y - self.y) * self.z
    }
    fn rect(&self, r: &Rect) -> Rectangle {
        Rectangle::new(Point::new(self.sx(r.x0), self.sy(r.y0)), Size::new(r.width() * self.z, r.height() * self.z))
    }
    fn to_map(&self, p: Point) -> (f32, f32) {
        (self.x + (p.x - GUTTER_LEFT) / self.z, self.y + (p.y - GUTTER_TOP) / self.z)
    }
}

/// The ground under the pages: the dots, the groups' frames, the lines to side pages, boards.
struct Under<'a> {
    map: &'a PageMap,
    v: View,
}

impl canvas::Program<Message> for Under<'_> {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        use canvas::{Path, Stroke};
        let mut f = canvas::Frame::new(renderer, bounds.size());
        let v = self.v;
        f.fill_rectangle(Point::ORIGIN, bounds.size(), p().chrome);
        // Dots every 20 px, moving with the map.
        let step = 20.0;
        let (ox, oy) = ((-(v.x * v.z)).rem_euclid(step), (-(v.y * v.z)).rem_euclid(step));
        let dot = alpha(p().border, 0.9);
        let mut yy = oy;
        while yy < bounds.height {
            let mut xx = ox;
            while xx < bounds.width {
                f.fill_rectangle(Point::new(xx, yy), Size::new(1.6, 1.6), dot);
                xx += step;
            }
            yy += step;
        }
        let screen = Rectangle::new(Point::ORIGIN, bounds.size());
        for g in &self.map.frames {
            let r = v.rect(&g.rect);
            if !r.intersects(&screen) {
                continue;
            }
            let path = Path::rounded_rectangle(r.position(), r.size(), s().card.min(16.0).into());
            f.fill(&path, alpha(p().text, 0.035));
            f.stroke(&path, Stroke::default().with_color(alpha(p().text, 0.3)).with_width(1.5));
        }
        let dash = Stroke { line_dash: canvas::LineDash { segments: &[3.0, 4.0], offset: 0 }, ..Stroke::default().with_color(p().muted).with_width(2.0) };
        for l in &self.map.links {
            let y = v.sy(l.y);
            f.stroke(&Path::line(Point::new(v.sx(l.x0), y), Point::new(v.sx(l.x1), y)), dash.clone());
        }
        // Boards: paper with dots (they have no picture of their own).
        for t in self.map.tiles.iter().filter(|t| t.is_board()) {
            let r = v.rect(&t.rect);
            if !r.intersects(&screen) {
                continue;
            }
            f.fill(&Path::rounded_rectangle(r.position(), r.size(), 6.0.into()), p().paper);
            f.with_clip(r, |f| {
                let step = (8.0 * v.z / 0.4).clamp(5.0, 14.0);
                let mut yy = step / 2.0;
                while yy < r.height {
                    let mut xx = step / 2.0;
                    while xx < r.width {
                        f.fill_rectangle(Point::new(xx, yy), Size::new(1.4, 1.4), theme::PATTERN_DOT);
                        xx += step;
                    }
                    yy += step;
                }
            });
        }
        vec![f.into_geometry()]
    }
}

/// On top of the pictures: what is picked (frames, the PDF's numbers), the pages' marks, the
/// groups' names, the row numbers and column names at the edges; and everything the pointer and
/// fingers do on the map.
struct Over<'a> {
    map: &'a PageMap,
    v: View,
    picked: HashSet<&'a str>,
    numbers: HashMap<&'a str, usize>,
}

#[derive(Debug, Clone, Copy)]
enum Press {
    /// The mouse or a pen: a click, or a frame once it moved.
    Point { from: Point, to: Point, frame: bool },
    /// The middle or right button: panning.
    Pan { last: Point },
    /// A finger: a tap; a pan once it moves; a frame when it rested first.
    Finger { from: Point, to: Point, at: Instant, frame: bool, pan: bool },
}

#[derive(Debug, Default)]
pub struct Gesture {
    hover: Option<Point>,
    press: Option<Press>,
    fingers: Vec<(touch::Finger, Point)>,
    /// Two fingers: their distance and the zoom when they began, the map point between them.
    pinch: Option<(f32, f32, (f32, f32))>,
    mods: keyboard::Modifiers,
}

/// How long a finger rests before it draws a frame instead of moving the map.
const HOLD_MS: u128 = 400;

impl Over<'_> {
    fn badge_w(text: &str) -> f32 {
        (text.chars().count() as f32 * 7.0 + 10.0).max(22.0)
    }

    /// A group's name on its frame (screen).
    fn label_rect(&self, g: &page_map::Frame) -> Rectangle {
        let r = self.v.rect(&g.rect);
        let w = group_title(g).chars().count() as f32 * 6.9 + 20.0;
        Rectangle::new(Point::new(r.x + 14.0, r.y - 10.0), Size::new(w, 20.0))
    }

    /// What a click at `p` (screen, in the map) means: a column name, a row number, a group's
    /// name, a page.
    fn hit(&self, p: Point) -> Option<Msg> {
        let v = self.v;
        if p.y < GUTTER_TOP && p.x >= GUTTER_LEFT {
            let pad = page_map::COL_GAP * v.z / 2.0;
            return self.map.columns.iter().position(|c| p.x >= v.sx(c.x0) - pad && p.x <= v.sx(c.x1) + pad).map(Msg::Column);
        }
        if p.x < GUTTER_LEFT && p.y >= GUTTER_TOP {
            return self.map.rows.iter().position(|r| {
                let mid = (v.sy(r.y0) + v.sy(r.y1)) / 2.0;
                (p.y >= v.sy(r.y0) && p.y <= v.sy(r.y1)) || (p.y - mid).abs() <= 16.0
            })
            .map(Msg::Row);
        }
        if let Some(g) = self.map.frames.iter().rev().find(|g| self.label_rect(g).contains(p)) {
            return Some(Msg::Group(g.node.clone()));
        }
        let (x, y) = v.to_map(p);
        self.map.tile_at(x, y).map(|t| Msg::Tap(t.sheet_id.clone()))
    }

    fn frame_msg(&self, a: Point, b: Point) -> Msg {
        let (x0, y0) = self.v.to_map(a);
        let (x1, y1) = self.v.to_map(b);
        Msg::Frame(Rect::new(x0, y0, x1, y1))
    }

    fn pan(&self, by: iced::Vector) -> Msg {
        Msg::Camera(self.v.x - by.x / self.v.z, self.v.y - by.y / self.v.z, self.v.z)
    }
}

fn group_title(g: &page_map::Frame) -> String {
    if g.title.trim().is_empty() { tr("Gruppe").to_string() } else { g.title.clone() }
}

fn column_title(c: &page_map::Column) -> String {
    match c.side {
        0 => tr("Seiten").to_string(),
        s if s < 0 && c.of > 1 => format!("{} {}", tr("Links"), -s),
        s if s < 0 => tr("Links").to_string(),
        s if c.of > 1 => format!("{} {}", tr("Rechts"), s),
        _ => tr("Rechts").to_string(),
    }
}

impl canvas::Program<Message> for Over<'_> {
    type State = Gesture;

    fn update(&self, g: &mut Gesture, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        use iced::Event as E;
        let publish = |m: Msg| Some(canvas::Action::publish(sm(m)).and_capture());
        let rel = |p: Point| Point::new(p.x - bounds.x, p.y - bounds.y);
        match event {
            E::Keyboard(keyboard::Event::ModifiersChanged(m)) => {
                g.mods = *m;
                None
            }
            E::Mouse(mouse::Event::CursorMoved { .. }) => {
                let at = cursor.position_from(bounds.position());
                g.hover = cursor.position_in(bounds);
                match (g.press, at) {
                    (Some(Press::Point { from, frame, .. }), Some(at)) => {
                        let frame = frame || from.distance(at) > 4.0;
                        g.press = Some(Press::Point { from, to: at, frame });
                        Some(canvas::Action::request_redraw().and_capture())
                    }
                    (Some(Press::Pan { last }), Some(at)) => {
                        g.press = Some(Press::Pan { last: at });
                        publish(self.pan(at - last))
                    }
                    _ => Some(canvas::Action::request_redraw()),
                }
            }
            E::Mouse(mouse::Event::CursorLeft) => {
                g.hover = None;
                Some(canvas::Action::request_redraw())
            }
            E::Mouse(mouse::Event::ButtonPressed(b)) => {
                let at = cursor.position_in(bounds)?;
                match b {
                    mouse::Button::Left => {
                        // The edges and the groups' names answer at once.
                        if (at.y < GUTTER_TOP || at.x < GUTTER_LEFT || self.map.frames.iter().any(|f| self.label_rect(f).contains(at))) && let Some(m) = self.hit(at) {
                            return publish(m);
                        }
                        g.press = Some(Press::Point { from: at, to: at, frame: false });
                        Some(canvas::Action::capture())
                    }
                    mouse::Button::Middle | mouse::Button::Right => {
                        g.press = Some(Press::Pan { last: at });
                        Some(canvas::Action::capture())
                    }
                    _ => None,
                }
            }
            E::Mouse(mouse::Event::ButtonReleased(_)) => match g.press.take() {
                Some(Press::Point { from, to, frame: true }) => publish(self.frame_msg(from, to)),
                Some(Press::Point { from, .. }) => self.hit(from).map(|m| canvas::Action::publish(sm(m)).and_capture()).or(Some(canvas::Action::request_redraw())),
                Some(_) => Some(canvas::Action::capture()),
                None => None,
            },
            E::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let at = cursor.position_in(bounds)?;
                let (dx, dy) = match delta {
                    mouse::ScrollDelta::Lines { x, y } => (x * 40.0, y * 40.0),
                    mouse::ScrollDelta::Pixels { x, y } => (*x, *y),
                };
                if g.mods.command() {
                    let to = (self.v.z * (1.0 + dy / 400.0)).clamp(page_map::MIN_ZOOM, page_map::MAX_ZOOM);
                    let (x, y) = page_map::zoom_about(self.v.x, self.v.y, self.v.z, to, at.x, at.y);
                    return publish(Msg::Camera(x, y, to));
                }
                let (dx, dy) = if g.mods.shift() { (dy, dx) } else { (dx, dy) };
                publish(self.pan(iced::Vector::new(dx, dy)))
            }
            E::Touch(touch::Event::FingerPressed { id, position }) => {
                let at = rel(*position);
                if !Rectangle::new(Point::ORIGIN, bounds.size()).contains(at) {
                    return None;
                }
                g.fingers.retain(|(f, _)| f != id);
                g.fingers.push((*id, at));
                if g.fingers.len() == 2 {
                    let (a, b) = (g.fingers[0].1, g.fingers[1].1);
                    let mid = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
                    g.pinch = Some((a.distance(b).max(1.0), self.v.z, self.v.to_map(mid)));
                    g.press = None;
                } else if g.fingers.len() == 1 {
                    g.press = Some(Press::Finger { from: at, to: at, at: Instant::now(), frame: false, pan: false });
                }
                Some(canvas::Action::capture())
            }
            E::Touch(touch::Event::FingerMoved { id, position }) => {
                let at = rel(*position);
                let Some(slot) = g.fingers.iter_mut().find(|(f, _)| f == id) else { return None };
                let last = slot.1;
                slot.1 = at;
                if let (Some((d0, z0, anchor)), 2) = (g.pinch, g.fingers.len()) {
                    let (a, b) = (g.fingers[0].1, g.fingers[1].1);
                    let mid = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
                    let z = (z0 * a.distance(b) / d0).clamp(page_map::MIN_ZOOM, page_map::MAX_ZOOM);
                    // The map point that was between the fingers stays between them.
                    return publish(Msg::Camera(anchor.0 - (mid.x - GUTTER_LEFT) / z, anchor.1 - (mid.y - GUTTER_TOP) / z, z));
                }
                if let Some(Press::Finger { from, at: t0, frame, pan, .. }) = g.press {
                    let moved = from.distance(at) > 8.0;
                    let frame = frame || (!pan && moved && t0.elapsed().as_millis() >= HOLD_MS);
                    let pan = pan || (!frame && moved);
                    g.press = Some(Press::Finger { from, to: at, at: t0, frame, pan });
                    if pan {
                        return publish(self.pan(at - last));
                    }
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                None
            }
            E::Touch(touch::Event::FingerLifted { id, .. } | touch::Event::FingerLost { id, .. }) => {
                if !g.fingers.iter().any(|(f, _)| f == id) {
                    return None;
                }
                g.fingers.retain(|(f, _)| f != id);
                if g.fingers.len() < 2 {
                    g.pinch = None;
                }
                match g.press.take() {
                    Some(Press::Finger { from, to, frame: true, .. }) => publish(self.frame_msg(from, to)),
                    Some(Press::Finger { from, pan: false, .. }) if matches!(event, E::Touch(touch::Event::FingerLifted { .. })) => self.hit(from).map(|m| canvas::Action::publish(sm(m)).and_capture()),
                    _ => Some(canvas::Action::capture()),
                }
            }
            _ => None,
        }
    }

    fn draw(&self, g: &Gesture, renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        use canvas::{Path, Stroke};
        let mut f = canvas::Frame::new(renderer, bounds.size());
        let v = self.v;
        let screen = Rectangle::new(Point::ORIGIN, bounds.size());
        let accent = p().accent;
        let hover = g.hover.filter(|_| g.press.is_none()).and_then(|h| {
            let (x, y) = v.to_map(h);
            self.map.tile_at(x, y).map(|t| t.sheet_id.as_str())
        });
        let text_at = |f: &mut canvas::Frame, s: String, at: Point, size: f32, color: Color, font: iced::Font, center: bool| {
            f.fill_text(canvas::Text {
                content: s,
                position: at,
                color,
                size: size.into(),
                font,
                align_x: if center { iced::advanced::text::Alignment::Center } else { iced::advanced::text::Alignment::Left },
                align_y: iced::alignment::Vertical::Center,
                ..canvas::Text::default()
            });
        };
        for t in &self.map.tiles {
            let r = v.rect(&t.rect);
            if !r.intersects(&screen) {
                continue;
            }
            let on = self.picked.contains(t.sheet_id.as_str());
            let shape = Path::rounded_rectangle(r.position(), r.size(), 4.0.into());
            if on {
                let inner = Rectangle::new(Point::new(r.x + 1.5, r.y + 1.5), Size::new((r.width - 3.0).max(1.0), (r.height - 3.0).max(1.0)));
                f.stroke(&Path::rounded_rectangle(inner.position(), inner.size(), 4.0.into()), Stroke::default().with_color(accent).with_width(3.0));
            } else {
                // Not picked: a little faded into the ground (pages have their frame from the
                // picture; boards get one here); under the pointer: a hint of the accent.
                f.fill(&shape, alpha(p().chrome, 0.28));
                if hover == Some(t.sheet_id.as_str()) {
                    f.stroke(&shape, Stroke::default().with_color(alpha(accent, 0.7)).with_width(2.0));
                } else if t.is_board() {
                    f.stroke(&shape, Stroke::default().with_color(p().border).with_width(1.0));
                }
            }
            // Its mark at the bottom right (when there is room for it).
            let mark = Picker::mark(t);
            let mw = mark.chars().count() as f32 * 6.2 + 6.0;
            if r.width > mw + 8.0 && r.height > 22.0 {
                let at = Point::new(r.x + r.width - 3.0 - mw, r.y + r.height - 3.0 - 13.0);
                f.fill(&Path::rounded_rectangle(at, Size::new(mw, 13.0), 3.0.into()), alpha(Color::WHITE, 0.9));
                text_at(&mut f, mark, Point::new(at.x + mw / 2.0, at.y + 6.5), 10.0, theme::INK, theme::MONO, true);
            }
            // Its place in the PDF.
            if let Some(n) = self.numbers.get(t.sheet_id.as_str()) {
                let s = n.to_string();
                let w = Self::badge_w(&s);
                f.fill(&Path::rounded_rectangle(Point::new(r.x - 9.0, r.y - 9.0), Size::new(w, 22.0), corner(11.0).into()), accent);
                text_at(&mut f, s, Point::new(r.x - 9.0 + w / 2.0, r.y + 2.0), 12.0, p().on_accent, theme::title_font(), true);
            }
        }
        // The groups' names on their frames: in the accent when all of the group is picked.
        for gr in &self.map.frames {
            let lr = self.label_rect(gr);
            if !lr.intersects(&screen) {
                continue;
            }
            let ids = self.map.group_ids(&gr.node);
            let share = page_map::share(&ids, &self.picked);
            let (bg, fg) = if share == Share::All { (accent, p().on_accent) } else { (p().surface_2, p().text) };
            let pill = Path::rounded_rectangle(lr.position(), lr.size(), corner(10.0).into());
            f.fill(&pill, bg);
            if share == Share::Some {
                f.stroke(&pill, Stroke::default().with_color(accent).with_width(1.5));
            }
            text_at(&mut f, group_title(gr), Point::new(lr.x + 10.0, lr.y + 10.0), 12.0, fg, theme::title_font(), false);
        }
        // A frame being drawn.
        let drawing = match g.press {
            Some(Press::Point { from, to, frame: true }) | Some(Press::Finger { from, to, frame: true, .. }) => Some((from, to)),
            _ => None,
        };
        if let Some((a, b)) = drawing {
            let r = Rectangle::new(Point::new(a.x.min(b.x), a.y.min(b.y)), Size::new((a.x - b.x).abs(), (a.y - b.y).abs()));
            let path = Path::rounded_rectangle(r.position(), r.size(), corner(10.0).into());
            f.fill(&path, alpha(accent, 0.08));
            f.stroke(&path, Stroke { line_dash: canvas::LineDash { segments: &[6.0, 5.0], offset: 0 }, ..Stroke::default().with_color(accent).with_width(2.0) });
        }
        // The edges: column names at the top, row numbers at the left (they stay while the map moves).
        let ground = alpha(p().chrome, 0.94);
        f.fill_rectangle(Point::ORIGIN, Size::new(bounds.width, GUTTER_TOP), ground);
        f.fill_rectangle(Point::ORIGIN, Size::new(GUTTER_LEFT, bounds.height), ground);
        f.with_clip(Rectangle::new(Point::new(GUTTER_LEFT, 0.0), Size::new((bounds.width - GUTTER_LEFT).max(0.0), GUTTER_TOP)), |f| {
            for (i, c) in self.map.columns.iter().enumerate() {
                let x = (v.sx(c.x0) + v.sx(c.x1)) / 2.0;
                let ids = self.map.column_ids(i);
                let color = if page_map::share(&ids, &self.picked) == Share::All { accent } else if c.side == 0 { p().text } else { p().muted };
                text_at(f, column_title(c), Point::new(x, GUTTER_TOP / 2.0), 12.0, color, theme::title_font(), true);
            }
        });
        f.with_clip(Rectangle::new(Point::new(0.0, GUTTER_TOP), Size::new(GUTTER_LEFT, (bounds.height - GUTTER_TOP).max(0.0))), |f| {
            for (i, r) in self.map.rows.iter().enumerate() {
                let mid = (v.sy(r.y0) + v.sy(r.y1)) / 2.0;
                if mid < GUTTER_TOP - 20.0 || mid > bounds.height + 20.0 {
                    continue;
                }
                let share = page_map::share(&self.map.row_ids(i), &self.picked);
                let s = r.number.to_string();
                let w = Self::badge_w(&s).max(38.0);
                let at = Point::new((GUTTER_LEFT - w) / 2.0, mid - 14.0);
                let pill = Path::rounded_rectangle(at, Size::new(w, 28.0), corner(14.0).into());
                let (bg, fg) = if share == Share::All { (accent, p().on_accent) } else { (p().surface_2, p().text) };
                f.fill(&pill, bg);
                if share == Share::Some {
                    f.stroke(&pill, Stroke::default().with_color(accent).with_width(1.5));
                }
                text_at(f, s, Point::new(at.x + w / 2.0, mid), 13.0, fg, theme::title_font(), true);
            }
        });
        vec![f.into_geometry()]
    }

    fn mouse_interaction(&self, g: &Gesture, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        match g.press {
            Some(Press::Pan { .. }) => return mouse::Interaction::Grabbing,
            Some(Press::Point { frame: true, .. }) => return mouse::Interaction::Crosshair,
            _ => {}
        }
        match cursor.position_in(bounds) {
            Some(at) if self.hit(at).is_some() => mouse::Interaction::Pointer,
            _ => mouse::Interaction::default(),
        }
    }
}
