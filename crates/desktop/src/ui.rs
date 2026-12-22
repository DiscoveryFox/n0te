//! The Android app's controls, rebuilt for iced with the same shapes, sizes and voice: buttons
//! and choices (Styled.kt), the editor's tool bar (round 38 px tools, colour swatches, width
//! dots), menus (Dropdown, Section, Item, MenuDivider, Tile in NotebookActivity.kt), the
//! library's icon button and status chip, switches, dialogs, and the line icons (core
//! `glyphs`, a copy of Icons.kt). Screens build from these, so n0te looks the same on Windows,
//! Linux and Android. Sizes are Android's dp, used as logical pixels.

use std::collections::HashMap;
use std::sync::LazyLock;

use iced::alignment::Horizontal;
use iced::widget::{Space, button, column, container, mouse_area, opaque, row, scrollable, stack, svg, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Shadow, Theme, Vector};

pub use n0te_core::glyphs::Glyph;

use crate::theme::{self, Fill, Label, alpha, p, s};

static HANDLES: LazyLock<HashMap<Glyph, svg::Handle>> = LazyLock::new(|| Glyph::ALL.iter().map(|g| (*g, svg::Handle::from_memory(g.svg().into_bytes()))).collect());

/// The glyphs in the other strokes and styles designs ask for (1.0), made when first needed.
static STYLED: LazyLock<std::sync::Mutex<HashMap<(Glyph, u32, u8), svg::Handle>>> = LazyLock::new(Default::default);

/// A glyph as the current design draws its icons (look.icons: stroke, line / pixel / hand).
fn handle(g: Glyph) -> svg::Handle {
    let icons = theme::look().icons;
    if icons.style == n0te_core::look::IconStyle::Line && (icons.stroke - 2.0).abs() < 0.01 {
        return HANDLES[&g].clone();
    }
    let key = (g, (icons.stroke * 100.0).round() as u32, icons.style as u8);
    let mut m = STYLED.lock().unwrap_or_else(|e| e.into_inner());
    m.entry(key).or_insert_with(|| svg::Handle::from_memory(g.svg_styled(icons.stroke, icons.style).into_bytes())).clone()
}

/// A line icon in `color`, `size` px square (Android's GlyphIcon; 22 is its default).
pub fn glyph<'a, M: 'a>(g: Glyph, color: Color, size: f32) -> Element<'a, M> {
    svg(handle(g)).width(size).height(size).style(move |_, _| svg::Style { color: Some(color) }).into()
}

fn border(c: Color, width: f32, radius: f32) -> Border {
    Border { color: c, width, radius: radius.into() }
}

/// The tint a pointer over a control adds (Android has the ripple; the desktop also shows where
/// the pointer is).
fn hover_tint() -> Color {
    alpha(p().text, if p().dark { 0.08 } else { 0.06 })
}

fn press_tint() -> Color {
    alpha(p().text, 0.16)
}

fn over(base: Option<Color>, status: button::Status) -> Option<Background> {
    let tint = match status {
        button::Status::Hovered => Some(hover_tint()),
        button::Status::Pressed => Some(press_tint()),
        _ => None,
    };
    match (base, tint) {
        (Some(b), Some(t)) => Some(Background::Color(mix(b, t))),
        // (Solid: see [`theme::tint`].)
        (None, Some(t)) => Some(Background::Color(theme::tint(t.a))),
        (Some(b), None) => Some(Background::Color(b)),
        (None, None) => None,
    }
}

/// `top` (with its alpha) over `base`.
fn mix(base: Color, top: Color) -> Color {
    let a = top.a;
    Color { r: base.r * (1.0 - a) + top.r * a, g: base.g * (1.0 - a) + top.g * a, b: base.b * (1.0 - a) + top.b * a, a: base.a.max(a) }
}

/// The secondary surface of tonal designs (Voice.tonal): a tint of the accent on dark, a grey on
/// light.
pub fn tonal() -> Color {
    if p().dark { alpha(p().accent, 0.16) } else { p().surface_2 }
}

/// A hairline for the outlined and ruled designs (Voice.line); transparent in tonal ones.
pub fn line() -> Color {
    match s().fill {
        Fill::Rule => alpha(p().text, 0.32),
        Fill::Outline => p().border,
        Fill::Tonal => Color::TRANSPARENT,
    }
}

fn mono() -> bool {
    s().label == Label::MonoCaps
}

// --- buttons ---------------------------------------------------------------------------------

/// What a button is for (Android's BtnKind).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The one main action (the accent).
    Primary,
    Secondary,
    /// Cancel, close: no frame, muted.
    Quiet,
    /// The chosen one of a few (filled with the text colour).
    Selected,
    /// Deletes something: quiet, in the accent.
    Danger,
}

/// A button's look in the design (Btn in Styled.kt).
pub fn btn_style(kind: Kind) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, fg, line) = match kind {
            Kind::Primary => (Some(p().accent), p().on_accent, p().accent),
            Kind::Selected => (Some(p().text), p().chrome, p().text),
            Kind::Quiet => (None, p().muted, Color::TRANSPARENT),
            Kind::Danger => (None, p().accent, Color::TRANSPARENT),
            Kind::Secondary => match s().fill {
                Fill::Outline => (None, p().text, p().border),
                Fill::Tonal => (Some(tonal()), p().text, Color::TRANSPARENT),
                Fill::Rule => (None, p().text, alpha(p().text, 0.5)),
            },
        };
        let disabled = status == button::Status::Disabled;
        let background = if kind == Kind::Primary {
            bg.map(|c| Background::Color(if matches!(status, button::Status::Hovered | button::Status::Pressed) { mix(c, alpha(Color::BLACK, 0.12)) } else { c }))
        } else {
            over(bg, status)
        };
        // Secondary buttons' lines as thick as the design's (n0te's: 1), at least a hairline.
        let w = if line.a > 0.0 { if kind == Kind::Secondary { theme::line_w().max(1.0) } else { 1.0 } } else { 0.0 };
        let hard = matches!(theme::look().shape.shadow, n0te_core::look::Shadow::Hard { .. }) && kind == Kind::Primary;
        button::Style {
            background,
            text_color: if disabled { alpha(fg, 0.45 * fg.a) } else { fg },
            border: Border { color: line, width: w, radius: theme::corners(s().button, 1) },
            shadow: if hard { theme::float_shadow(Shadow::default()) } else if s().lift && kind == Kind::Primary { Shadow { color: alpha(Color::BLACK, 0.25), offset: Vector::new(0.0, 1.5), blur_radius: 6.0 } } else { Shadow::default() },
            ..Default::default()
        }
    }
}

/// A button in the design's shape and voice; write `label` in sentence case.
pub fn btn<'a, M: Clone + 'a>(label: &str, kind: Kind) -> button::Button<'a, M> {
    button(theme::btn(label).wrapping(text::Wrapping::None)).padding(theme::pad()).style(btn_style(kind))
}

/// One of a few choices (paper, page size): the chosen one is filled.
pub fn choice<'a, M: Clone + 'a>(label: &str, on: bool) -> button::Button<'a, M> {
    btn(label, if on { Kind::Selected } else { Kind::Secondary })
}

/// A compact choice for menus (nib, format): the chosen one is filled (SmallChoice).
pub fn small_choice<'a, M: Clone + 'a>(label: &str, on: bool) -> button::Button<'a, M> {
    let t = text(theme::cased(label)).size(12).font(if on { theme::label_font() } else { theme::meta_font() }).wrapping(text::Wrapping::None);
    button(t).padding([7, 10]).style(move |_, status| {
        let bg = if on { p().text } else if s().fill == Fill::Tonal { tonal() } else { p().surface_2 };
        button::Style { background: over(Some(bg), status), text_color: if on { p().chrome } else { p().text }, border: Border { radius: theme::corners(s().button.min(10.0), 6), ..Border::default() }, ..Default::default() }
    })
}

/// The library's square icon button (settings): 42 px, framed or tinted as the design wants.
pub fn icon_btn<'a, M: Clone + 'a>(g: Glyph) -> button::Button<'a, M> {
    button(container(glyph(g, p().text, 20.0)).center(42)).padding(0).width(42).height(42).style(|_, status| {
        let line = if s().fill == Fill::Rule { alpha(p().text, 0.5) } else { line() };
        button::Style {
            background: over(if s().fill == Fill::Tonal { Some(tonal()) } else { None }, status),
            border: border(line, if line.a > 0.0 { 1.0 } else { 0.0 }, s().button.min(21.0)),
            ..Default::default()
        }
    })
}

// --- the editor's tool bar ---------------------------------------------------------------------

/// A floating bar (the tool bar, chips on the page): its radius capped by the design's (bar()).
pub fn bar_style(radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let l = if s().fill == Fill::Rule { alpha(p().text, 0.4) } else { p().border };
        let show = line().a > 0.0;
        container::Style {
            background: Some(p().surface.into()),
            text_color: Some(p().text),
            border: border(if show { l } else { Color::TRANSPARENT }, if show { 1.0 } else { 0.0 }, s().panel.min(radius)),
            ..Default::default()
        }
    }
}

/// The tool bar's row: tools 2 px apart in a bar padded 8 × 6.
pub fn bar<'a, M: 'a>(items: Vec<Element<'a, M>>) -> Element<'a, M> {
    container(row(items).spacing(2).align_y(Alignment::Center)).padding([6, 8]).style(bar_style(24.0)).into()
}

/// A bar whose tools flow onto more rows where the window is too narrow for one (a window
/// snapped to half the screen): everything stays in reach, nothing is cut off.
pub fn bar_wrap<'a, M: 'a>(items: Vec<Element<'a, M>>) -> Element<'a, M> {
    container(row(items).spacing(2).align_y(Alignment::Center).wrap().vertical_spacing(4)).padding([6, 8]).style(bar_style(24.0)).into()
}

/// A thin upright line between groups of tools.
pub fn bar_divider<'a, M: 'a>() -> Element<'a, M> {
    container(container(Space::new()).width(1).height(22).style(|_| container::Style { background: Some(p().border.into()), ..Default::default() })).padding([0, 6]).into()
}

/// A round 38 px tool: filled with the text colour when selected, the icon muted when it can't
/// be used (IconBtn in the editor).
pub fn tool<'a, M: Clone + 'a>(g: Glyph, selected: bool, enabled: bool) -> button::Button<'a, M> {
    let tint = if selected { p().chrome } else if enabled { p().text } else { alpha(p().muted, 0.5) };
    button(container(glyph(g, tint, 22.0)).center(38)).padding(0).width(38).height(38).style(move |_, status| button::Style {
        background: if selected { Some(Background::Color(p().text)) } else { over(None, status) },
        border: border(Color::TRANSPARENT, 0.0, 19.0),
        ..Default::default()
    })
}

/// A pen colour in the bar: a dot, bigger and ringed when it is the one in use.
pub fn swatch<'a, M: Clone + 'a>(color: Color, on: bool) -> button::Button<'a, M> {
    swatch_k(color, on, 1.0)
}

/// Whether `c` is about as light as the bar it lies on.
pub fn lost(c: Color) -> bool {
    let light = |c: Color| 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
    (light(c) - light(p().surface)).abs() < 0.16
}

/// [`swatch`] `k` times as big (a smaller bar).
pub fn swatch_k<'a, M: Clone + 'a>(color: Color, on: bool, k: f32) -> button::Button<'a, M> {
    let (d, w) = (if on { 24.0 } else { 18.0 } * k, 30.0 * k);
    // An ink that would vanish on the bar (black on a dark one, white on a light one) gets an edge.
    let edge = (!on && lost(color)).then(|| theme::alpha(p().text, 0.35));
    let dot = container(Space::new()).width(d).height(d).style(move |_| container::Style {
        background: Some(color.into()),
        border: border(if on { p().text } else { edge.unwrap_or(Color::TRANSPARENT) }, if edge.is_some() { 1.0 } else { 2.0 }, d / 2.0),
        ..Default::default()
    });
    button(container(dot).center(w)).padding(0).width(w).height(w).style(move |_, status| button::Style { background: over(None, status), border: border(Color::TRANSPARENT, 0.0, w / 2.0), ..Default::default() })
}

/// A pen width in the bar: a dot about as thick as the line; the one in use on a white disc.
pub fn width_dot<'a, M: Clone + 'a>(width: f32, on: bool) -> button::Button<'a, M> {
    width_dot_k(width, on, 1.0)
}

/// [`width_dot`] `k` times as big (a smaller bar).
pub fn width_dot_k<'a, M: Clone + 'a>(width: f32, on: bool, k: f32) -> button::Button<'a, M> {
    let (d, w) = ((2.5 + width * 1.9).min(22.0) * k, 32.0 * k);
    let dot = container(Space::new()).width(d).height(d).style(move |_| container::Style {
        background: Some((if on { p().chrome } else { p().muted }).into()),
        border: border(Color::TRANSPARENT, 0.0, d / 2.0),
        ..Default::default()
    });
    button(container(dot).center(w)).padding(0).width(w).height(w).style(move |_, status| button::Style {
        background: if on { Some(Background::Color(p().text)) } else { over(None, status) },
        border: border(if on { p().text } else { Color::TRANSPARENT }, 1.0, w / 2.0),
        ..Default::default()
    })
}

/// A small chip on the page (zoom, page number, live): the bar's surface, nearly opaque.
pub fn page_chip<'a, M: Clone + 'a>(content: impl Into<Element<'a, M>>) -> button::Button<'a, M> {
    button(content).padding([6, 12]).style(|_, status| button::Style {
        background: over(Some(alpha(p().surface, 0.92)), status),
        text_color: p().muted,
        border: border(Color::TRANSPARENT, 0.0, s().button.min(12.0)),
        ..Default::default()
    })
}

// --- menus -------------------------------------------------------------------------------------

/// A menu's card (Dropdown): the bar's surface, rounded up to 22 px, 6 px above and below.
pub fn menu_style(_: &Theme) -> container::Style {
    let l = if s().fill == Fill::Rule { alpha(p().text, 0.4) } else { p().border };
    let show = line().a > 0.0 && theme::line_w() > 0.0;
    container::Style {
        background: Some(theme::grounded(p().surface).into()),
        text_color: Some(p().text),
        border: Border { color: if show { l } else { Color::TRANSPARENT }, width: if show { theme::line_w() } else { 0.0 }, radius: theme::corners(s().panel.min(22.0), 2) },
        shadow: theme::float_shadow(Shadow { color: alpha(Color::BLACK, if p().dark { 0.45 } else { 0.18 }), offset: Vector::new(0.0, 4.0), blur_radius: 16.0 }),
        ..Default::default()
    }
}

/// A menu card of `width` px around `items`; past [`MENU_MAX_H`] it scrolls (0.53.0: no menu runs
/// off the window any more).
pub fn menu<'a, M: 'a>(width: f32, items: Vec<Element<'a, M>>) -> Element<'a, M> {
    compact_with(width, items)
}

// --- small menus (0.51.1 browser, 0.53.0 every menu of the notebook and the library) ----------

/// A small menu's width (Android's CompactMenu.WIDTH).
pub const COMPACT_W: f32 = 264.0;
/// How high a menu may get (px); it scrolls past this.
pub const MENU_MAX_H: f32 = 520.0;

/// A small menu: [`COMPACT_W`] wide, 40 px rows, scrolling past [`MENU_MAX_H`] (CompactMenu.kt).
pub fn compact<'a, M: 'a>(items: Vec<Element<'a, M>>) -> Element<'a, M> {
    compact_with(COMPACT_W, items)
}

/// A small menu `width` wide.
pub fn compact_with<'a, M: 'a>(width: f32, items: Vec<Element<'a, M>>) -> Element<'a, M> {
    let list = scrollable(iced::widget::Column::with_children(items)).height(Length::Shrink).style(theme::scroll_dark);
    if crate::looks::framed() {
        // A double frame takes a few px more at the top and the bottom.
        let pad = 6.0 + theme::line_w().max(1.0) * 2.0;
        let card = container(list).padding([pad, 0.0]).width(width).max_height(MENU_MAX_H).style(theme::bare);
        return crate::looks::frame(crate::looks::Role::Menu, "menu", card);
    }
    container(list).padding([6, 0]).width(width).max_height(MENU_MAX_H).style(menu_style).into()
}

/// A row that opens a smaller menu in its place: what is chosen there (`note`) and "›" at its end.
pub fn item_more<'a, M: Clone + 'a>(g: Glyph, title: &str, note: Option<&str>, on: M) -> Element<'a, M> {
    let mut r = row![glyph(g, alpha(p().text, 0.85), 19.0), text(title.to_string()).size(14).wrapping(text::Wrapping::None).width(Length::Fill)].spacing(14).align_y(Alignment::Center);
    if let Some(n) = note {
        r = r.push(text(n.to_string()).size(12).font(theme::meta_font()).color(p().muted).wrapping(text::Wrapping::None));
    }
    r = r.push(glyph(Glyph::Forward, p().muted, 14.0));
    button(r).padding([9, 16]).width(Length::Fill).on_press(on).style(item_style(false)).into()
}

/// A row that switches something on or off: the whole row toggles, a real switch at its end.
pub fn switch_item<'a, M: Clone + 'a>(g: Option<Glyph>, title: &str, on: bool, msg: M) -> Element<'a, M> {
    let mut r = row![].spacing(14).align_y(Alignment::Center);
    if let Some(g) = g {
        r = r.push(glyph(g, alpha(p().text, 0.85), 19.0));
    }
    r = r.push(text(title.to_string()).size(14).wrapping(text::Wrapping::None).width(Length::Fill)).push(switch(on));
    button(r).padding([6, 16]).width(Length::Fill).on_press(msg).style(item_style(false)).into()
}

/// One of a few mutually exclusive choices as a segmented control across the menu; `ids`
/// names each segment for tests (or none).
pub fn seg<'a, M: Clone + 'a>(options: &[&str], selected: usize, pick: impl Fn(usize) -> M, ids: Option<&dyn Fn(usize) -> iced::widget::Id>) -> Element<'a, M> {
    let mut r = row![].spacing(2);
    for (i, label) in options.iter().enumerate() {
        let on = i == selected;
        let t = text(theme::cased(label)).size(11).font(theme::label_font()).color(if on { p().chrome } else { p().text }).wrapping(text::Wrapping::None);
        let b = button(container(t).center_x(Length::Fill)).padding([8, 4]).width(Length::Fill).on_press(pick(i)).style(move |_, status| button::Style {
            background: if on { Some(p().text.into()) } else { over(None, status) },
            border: border(Color::TRANSPARENT, 0.0, s().button.min(15.0)),
            ..Default::default()
        });
        let cell: Element<'a, M> = match ids {
            Some(f) => container(b).width(Length::Fill).id(f(i)).into(),
            None => container(b).width(Length::Fill).into(),
        };
        r = r.push(cell);
    }
    container(container(r).padding(3).style(|_| container::Style { background: Some(p().chrome.into()), border: border(p().border, 1.0, s().button.min(18.0)), ..Default::default() }))
        .padding([4, 12])
        .into()
}

/// A cell of a menu's icon row: chosen ones get a tinted square, `danger` ones (delete) the accent.
pub fn icon_cell<'a, M: Clone + 'a>(g: Glyph, label: &str, selected: bool, danger: bool, on: Option<M>) -> Element<'a, M> {
    let enabled = on.is_some();
    let fg = if !enabled { alpha(p().text, 0.4) } else if danger { p().accent } else { p().text };
    let words = text(label.to_string()).size(10).color(if danger && enabled { p().accent } else { p().muted }).align_x(Horizontal::Center).width(Length::Fill);
    let c = column![glyph(g, fg, 20.0), words].spacing(3).align_x(Alignment::Center);
    let mut b = button(container(c).center_x(Length::Fill)).padding([7, 2]).width(Length::Fill).style(move |_, status| button::Style {
        background: if selected { Some(p().surface_2.into()) } else { over(None, status) },
        border: border(Color::TRANSPARENT, 0.0, 10.0),
        ..Default::default()
    });
    if let Some(m) = on {
        b = b.on_press(m);
    }
    b.into()
}

/// The most used things as icons with a short word under each, at a menu's top.
pub fn icon_row<'a, M: 'a>(cells: Vec<Element<'a, M>>) -> Element<'a, M> {
    container(iced::widget::Row::with_children(cells.into_iter().map(|c| container(c).width(Length::Fill).into())).spacing(2)).padding([2, 6]).into()
}

/// The heading of a smaller menu with "‹" back to the one it came from (and a line under it).
pub fn back_item<'a, M: Clone + 'a>(title: &str, on: M) -> Element<'a, M> {
    let r = row![glyph(Glyph::Back, p().text, 18.0), text(title.to_string()).size(14).font(theme::SANS_BOLD).wrapping(text::Wrapping::None).width(Length::Fill)].spacing(12).align_y(Alignment::Center);
    column![button(r).padding([9, 16]).width(Length::Fill).on_press(on).style(item_style(false)), divider()].into()
}

/// A value with − and + (zoom); a click on the value sends `reset` (back to 100 %).
pub fn stepper<'a, M: Clone + 'a>(g: Glyph, title: &str, value: String, minus: M, plus: M, reset: Option<M>) -> Element<'a, M> {
    let round = |label: &str, m: M| -> Element<'a, M> {
        button(container(text(label.to_string()).size(18).color(p().text)).center(34)).padding(0).width(34).height(34).on_press(m).style(|_, status| button::Style {
            background: over(Some(p().surface_2), status),
            border: border(Color::TRANSPARENT, 0.0, 17.0),
            ..Default::default()
        }).into()
    };
    let mut v = button(container(text(value).size(12).font(theme::meta_font()).color(p().text)).center_x(58)).padding([8, 0]).style(item_style(false));
    if let Some(r) = reset {
        v = v.on_press(r);
    }
    row![glyph(g, alpha(p().text, 0.85), 19.0), text(title.to_string()).size(14).width(Length::Fill), round("−", minus), v, round("+", plus)]
        .spacing(8)
        .align_y(Alignment::Center)
        .padding(Padding { top: 2.0, right: 8.0, bottom: 2.0, left: 16.0 })
        .into()
}

/// A group label in a menu.
pub fn section<'a, M: 'a>(label: &str) -> Element<'a, M> {
    container(theme::caption(label)).padding(Padding { top: 8.0, right: 16.0, bottom: 2.0, left: 16.0 }).into()
}

/// A menu row's look: the whole width lights up under the pointer (the ripple), its corners a
/// little round.
pub fn item_style(danger: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style { background: over(None, status), text_color: if danger { p().accent } else { p().text }, border: border(Color::TRANSPARENT, 0.0, s().card.min(10.0)), ..Default::default() }
}

/// A menu entry: the icon and a short name on one line, a state at the end if it has one.
pub fn item<'a, M: Clone + 'a>(g: Glyph, title: &str, trailing: Option<&str>, on: M) -> Element<'a, M> {
    let mut r = row![glyph(g, alpha(p().text, 0.85), 19.0), text(title.to_string()).size(14).wrapping(text::Wrapping::None).width(Length::Fill)].spacing(14).align_y(Alignment::Center);
    if let Some(t) = trailing {
        r = r.push(text(t.to_string()).size(12).font(theme::meta_font()).color(p().muted).wrapping(text::Wrapping::None));
    }
    button(r).padding([9, 16]).width(Length::Fill).on_press(on).style(item_style(false)).into()
}

/// A menu entry that deletes something: in the accent.
pub fn item_danger<'a, M: Clone + 'a>(g: Glyph, title: &str, on: M) -> Element<'a, M> {
    let r = row![glyph(g, p().accent, 19.0), text(title.to_string()).size(14).wrapping(text::Wrapping::None).width(Length::Fill)].spacing(14).align_y(Alignment::Center);
    button(r).padding([9, 16]).width(Length::Fill).on_press(on).style(item_style(true)).into()
}

/// A line between groups in a menu.
pub fn divider<'a, M: 'a>() -> Element<'a, M> {
    container(container(Space::new()).height(1).width(Length::Fill).style(|_| container::Style { background: Some(p().border.into()), ..Default::default() })).padding([6, 16]).into()
}

/// A square-ish tile: icon over a short label (compact menus).
pub fn tile<'a, M: Clone + 'a>(g: Glyph, label: &str, on: Option<M>) -> Element<'a, M> {
    let enabled = on.is_some();
    let fg = if enabled { p().text } else { alpha(p().text, 0.4) };
    let content = column![glyph(g, fg, 22.0), text(label.to_string()).size(12).color(fg).wrapping(text::Wrapping::None)].spacing(5).align_x(Alignment::Center);
    let mut b = button(container(content).center_x(Length::Fill)).padding([10, 4]).width(Length::Fill).style(|_, status| {
        let bg = if s().fill == Fill::Tonal { tonal() } else { p().surface_2 };
        button::Style { background: over(Some(bg), status), border: border(Color::TRANSPARENT, 0.0, s().button.min(12.0)), ..Default::default() }
    });
    if let Some(m) = on {
        b = b.on_press(m);
    }
    b.into()
}

/// Tiles three to a row.
pub fn tile_rows<'a, M: Clone + 'a>(tiles: Vec<(Glyph, String, Option<M>)>) -> Element<'a, M> {
    let mut col = column![];
    let mut it = tiles.into_iter().peekable();
    while it.peek().is_some() {
        let mut r = row![].spacing(8);
        let mut n = 0;
        for (g, l, m) in it.by_ref().take(3) {
            r = r.push(tile(g, &l, m));
            n += 1;
        }
        for _ in n..3 {
            r = r.push(Space::new().width(Length::Fill));
        }
        col = col.push(container(r).padding(Padding { top: 0.0, right: 12.0, bottom: 8.0, left: 12.0 }));
    }
    col.into()
}

// --- switches, chips, dialogs ------------------------------------------------------------------

/// The knob of a mono design's switch that is on: the accent, but the ground's colour where the
/// text is as good as the accent (Terminal's green: the knob couldn't be seen on its track).
pub fn knob_on() -> Color {
    let (a, b) = (p().accent, p().text);
    if (a.r - b.r).abs() + (a.g - b.g).abs() + (a.b - b.b).abs() < 0.3 { p().chrome } else { a }
}

/// A switch that is off: this much text colour over the surface, never the border colour (some
/// designs draw their lines as bright as their text: it looked on).
pub const OFF_TRACK: f32 = 0.18;

/// An on/off switch, 48 × 28: a pill (square in the ruled designs); in the mono designs a light
/// track with the accent knob.
pub fn switch<'a, M: 'a>(on: bool) -> Element<'a, M> {
    let square = s().fill == Fill::Rule;
    let (track, knob) = match (mono(), on) {
        (true, true) => (p().text, knob_on()),
        (true, false) => (p().chrome, p().muted),
        (false, true) => (p().accent, p().on_accent),
        (false, false) => (theme::tint(OFF_TRACK), if p().dark { p().muted } else { Color::WHITE }),
    };
    let edge = if on { track } else if square { alpha(p().text, 0.5) } else { p().border };
    let dot = container(Space::new()).width(20).height(20).style(move |_| container::Style { background: Some(knob.into()), border: border(Color::TRANSPARENT, 0.0, if square { 0.0 } else { 10.0 }), ..Default::default() });
    container(dot)
        .width(48)
        .height(28)
        .padding(3)
        .align_x(if on { Horizontal::Right } else { Horizontal::Left })
        .align_y(Alignment::Center)
        .style(move |_| container::Style { background: Some(track.into()), border: border(edge, 1.0, if square { 0.0 } else { 14.0 }), ..Default::default() })
        .into()
}

/// A settings row: title (and a line under it), the switch at the end; the whole row toggles.
pub fn switch_row<'a, M: Clone + 'a>(title: &str, sub: Option<&str>, value: bool, on: M) -> Element<'a, M> {
    let mut words = column![text(title.to_string()).size(15).font(theme::title_font())].spacing(2);
    if let Some(sub) = sub {
        words = words.push(text(sub.to_string()).size(12).color(p().muted));
    }
    button(row![words.width(Length::Fill), switch(value)].spacing(14).align_y(Alignment::Center)).padding([10, 16]).width(Length::Fill).on_press(on).style(item_style(false)).into()
}

/// The status chip in the library's head ("Laptop verbunden"): a dot and a short word.
pub fn status_chip<'a, M: Clone + 'a>(online: bool, label: &str) -> button::Button<'a, M> {
    let dot = container(Space::new()).width(8).height(8).style(move |_| container::Style { background: Some((if online { p().accent } else { p().muted }).into()), border: border(Color::TRANSPARENT, 0.0, 4.0), ..Default::default() });
    let words = text(theme::cased(label)).size(if mono() { 11.0 } else { 13.0 }).font(theme::meta_font()).color(if online { p().text } else { p().muted }).wrapping(text::Wrapping::None);
    button(row![dot, words].spacing(8).align_y(Alignment::Center)).padding([8, 12]).style(|_, status| {
        let bg = if s().fill == Fill::Tonal { tonal() } else { p().surface };
        let l = line();
        button::Style { background: over(Some(bg), status), border: border(l, if l.a > 0.0 { 1.0 } else { 0.0 }, s().button.min(12.0)), ..Default::default() }
    })
}

/// A dialog's card: the design's panel, `width` px wide, padded 26 px (Android's dialogs).
pub fn dialog<'a, M: 'a>(width: f32, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    if crate::looks::framed() {
        return crate::looks::frame(crate::looks::Role::Panel, "dialog", container(content).padding(26).width(width).style(theme::bare));
    }
    container(content).padding(26).width(width).style(theme::panel).into()
}

/// `panel` over `base` and a dimmed screen; a click on the dimmed part sends `close`. Nothing
/// under the panel or the dimming gets the pointer.
pub fn modal<'a, M: Clone + 'a>(base: impl Into<Element<'a, M>>, panel: impl Into<Element<'a, M>>, close: M) -> Element<'a, M> {
    stack![
        base.into(),
        opaque(mouse_area(container(Space::new()).width(Length::Fill).height(Length::Fill).style(theme::scrim)).on_press(close)),
        container(opaque(panel)).center(Length::Fill).padding(24),
    ]
    .into()
}

// --- library screen: dialogs, fields, the floating bar's buttons ------------------------------

/// The dimmed screen under a dialog as a layer of its own: it takes every press (nothing under
/// it gets the pointer) and a press on it sends `close`. Lay the dialog over it with its panel
/// in `opaque` (see [`centered`]), or a press on the panel's empty parts would close it.
pub fn scrim_layer<'a, M: Clone + 'a>(close: M) -> Element<'a, M> {
    opaque(mouse_area(container(Space::new()).width(Length::Fill).height(Length::Fill).style(theme::scrim)).on_press(close))
}

/// A dialog's panel in the middle of the screen (Android's Dialog), solid to the pointer.
pub fn centered<'a, M: 'a>(panel: impl Into<Element<'a, M>>) -> Element<'a, M> {
    container(opaque(panel)).center(Length::Fill).padding(24).into()
}

/// A one-line text field (Field in Styled.kt): 15 px text, padded 14 × 12, the design's frame.
pub fn field<'a, M: Clone + 'a>(hint: &str, value: &str) -> iced::widget::TextInput<'a, M> {
    iced::widget::text_input(hint, value).padding([12, 14]).size(15).style(theme::field)
}

/// A field with its caption above it (Field with a label).
pub fn labeled<'a, M: 'a>(label: &str, field: impl Into<Element<'a, M>>) -> Element<'a, M> {
    column![theme::caption(label), field.into()].spacing(6).into()
}

/// A compact choice around any content (an icon and a word): SmallChoice's shape and colours.
pub fn small_choice_content<'a, M: Clone + 'a>(content: impl Into<Element<'a, M>>, on: bool) -> button::Button<'a, M> {
    button(content).padding([7, 10]).style(move |_, status| {
        let bg = if on { p().text } else if s().fill == Fill::Tonal { tonal() } else { p().surface_2 };
        button::Style { background: over(Some(bg), status), text_color: if on { p().chrome } else { p().text }, border: Border { radius: theme::corners(s().button.min(10.0), 6), ..Border::default() }, ..Default::default() }
    })
}

/// A button of the floating bar (picking several notebooks): an icon over a small word (BarBtn).
pub fn bar_btn<'a, M: Clone + 'a>(g: Glyph, label: &str, on: Option<M>) -> button::Button<'a, M> {
    let tint = if on.is_some() { p().text } else { alpha(p().muted, 0.5) };
    let content = column![glyph(g, tint, 20.0), text(label.to_string()).size(10).color(p().muted).wrapping(text::Wrapping::None)].align_x(Alignment::Center);
    button(content).padding([2, 8]).on_press_maybe(on).style(|_, status| button::Style { background: over(None, status), border: border(Color::TRANSPARENT, 0.0, 12.0), ..Default::default() })
}

/// A square 36 px toggle with an icon (the library's grid / list switch, ViewBtn).
pub fn view_btn<'a, M: Clone + 'a>(g: Glyph, on: bool) -> button::Button<'a, M> {
    button(container(glyph(g, if on { p().text } else { p().muted }, 18.0)).center(36)).padding(0).width(36).height(36).style(move |_, status| button::Style {
        background: over(on.then_some(p().surface_2), status),
        border: border(Color::TRANSPARENT, 0.0, 9.0),
        ..Default::default()
    })
}

/// One line of a changelog: a small accent dot, then the change (ChangeItem).
pub fn change_item<'a, M: 'a>(line: &str) -> Element<'a, M> {
    let dot = container(Space::new()).width(6).height(6).style(|_| container::Style { background: Some(p().accent.into()), border: border(Color::TRANSPARENT, 0.0, 3.0), ..Default::default() });
    row![container(dot).padding(Padding { top: 8.0, ..Padding::ZERO }), text(line.to_string()).size(14).line_height(iced::Pixels(20.0)).width(Length::Fill)].spacing(12).into()
}


// --- the editor's menus, chips and bars (NotebookActivity.kt) --------------------------------

/// An icon with a small label under it (LabeledBtn: the selection's actions, the hold menu).
pub fn labeled_btn<'a, M: Clone + 'a>(g: Glyph, label: &str, on: M) -> Element<'a, M> {
    let content = column![glyph(g, p().text, 20.0), text(label.to_string()).size(10).color(p().muted).wrapping(text::Wrapping::None)].align_x(Alignment::Center);
    button(content).padding([2, 6]).on_press(on).style(|_, status| button::Style { background: over(None, status), border: border(Color::TRANSPARENT, 0.0, 12.0), ..Default::default() }).into()
}

/// About how wide [`labeled_btn`] is with `label` (px).
pub fn labeled_btn_w(label: &str) -> f32 {
    (label.chars().count() as f32 * 5.6).max(20.0) + 12.0
}

/// A chip on the page that opens a menu (page, zoom, live, guests): 12 px facts on the bar's
/// surface; filled with the text colour while its menu is open. `strong`: the signal colour
/// (someone at the door, following).
pub fn chip<'a, M: Clone + 'a>(content: impl Into<Element<'a, M>>, open: bool, strong: bool) -> button::Button<'a, M> {
    button(content).padding([5, 10]).style(move |_, status| {
        let bg = if strong { p().accent } else if open { p().text } else { p().surface };
        button::Style { background: over(Some(bg), status), text_color: if strong { p().on_accent } else if open { p().chrome } else { p().muted }, border: border(Color::TRANSPARENT, 0.0, 12.0), ..Default::default() }
    })
}

/// A chip's words (12 px, the facts' face, in the design's case).
pub fn chip_text<'a>(label: &str, color: Color) -> text::Text<'a> {
    text(theme::cased(label)).size(12).font(theme::meta_font()).color(color).wrapping(text::Wrapping::None)
}

/// About how wide a [`chip`] with `label` is (px).
pub fn chip_w(label: &str) -> f32 {
    label.chars().count() as f32 * if mono() { 7.3 } else { 6.6 } + 20.0
}

/// One of two or more ways in a menu (the eraser's): name and a line under it, ✓ on the chosen.
pub fn check_row<'a, M: Clone + 'a>(title: &str, sub: &str, on: bool, m: M) -> Element<'a, M> {
    let words = column![text(title.to_string()).size(14).font(theme::SANS_MEDIUM), text(sub.to_string()).size(11).color(p().muted)].spacing(1).width(Length::Fill);
    let mut r = row![words].align_y(Alignment::Center).spacing(10);
    if on {
        r = r.push(glyph(Glyph::Check, p().accent, 18.0));
    }
    button(r).padding([9, 16]).width(Length::Fill).on_press(m).style(item_style(false)).into()
}

/// A menu row with a name only, ✓ in the accent on the chosen one (MenuRow: fill, instruments).
pub fn menu_row<'a, M: Clone + 'a>(title: &str, on: bool, m: M) -> Element<'a, M> {
    let mut r = row![text(title.to_string()).size(14).font(theme::SANS_MEDIUM).width(Length::Fill)].align_y(Alignment::Center);
    if on {
        r = r.push(text("✓").size(15).color(p().accent));
    }
    button(r).padding(Padding { top: 8.0, right: 12.0, bottom: 8.0, left: 18.0 }).width(Length::Fill).on_press(m).style(item_style(false)).into()
}

/// A muted line in a menu (Note).
pub fn note<'a, M: 'a>(words: &str) -> Element<'a, M> {
    container(text(words.to_string()).size(12).color(p().muted)).padding([8, 18]).width(Length::Fill).into()
}

/// A slider in the design (N0Slider): the accent's thin track and knob, 40 px tall to grab.
pub fn slider<'a, M: Clone + 'a>(range: std::ops::RangeInclusive<f32>, value: f32, on: impl Fn(f32) -> M + 'a) -> Element<'a, M> {
    container(iced::widget::slider(range, value, on).step(0.01_f32).style(theme::slider_style)).height(40).center_y(40).width(Length::Fill).into()
}

/// A selectable tile with a name and a line under it (ScopeTile in the export dialog).
pub fn scope_tile<'a, M: Clone + 'a>(title: &str, sub: &str, on: bool, m: M) -> Element<'a, M> {
    let words = column![text(title.to_string()).size(15).font(theme::title_font()).color(p().text), text(sub.to_string()).size(12).line_height(1.25).color(p().muted)].spacing(3);
    button(words).padding([12, 14]).width(Length::Fill).on_press(m).style(theme::option(on)).into()
}

/// A round 38 px button around any content (the eraser's and the selection's own icons, the text
/// tools): filled with the text colour when selected.
pub fn round<'a, M: Clone + 'a>(content: impl Into<Element<'a, M>>, w: f32, selected: bool) -> button::Button<'a, M> {
    button(container(content).center_x(w).center_y(38)).padding(0).width(w).height(38).style(move |_, status| button::Style {
        background: if selected { Some(Background::Color(p().text)) } else { over(None, status) },
        border: border(Color::TRANSPARENT, 0.0, 19.0),
        text_color: if selected { p().chrome } else { p().text },
        ..Default::default()
    })
}

/// A menu entry that is one of a few (the instruments): its icon and name, the chosen one ticked
/// in the accent, as the tablet's menus do.
pub fn check_item<'a, M: Clone + 'a>(g: Glyph, title: &str, on: bool, msg: M) -> Element<'a, M> {
    let mut r = row![glyph(g, alpha(p().text, 0.85), 19.0), text(title.to_string()).size(14).wrapping(text::Wrapping::None).width(Length::Fill)].spacing(14).align_y(Alignment::Center);
    if on {
        r = r.push(glyph(Glyph::Check, p().accent, 18.0));
    }
    button(r).padding([9, 16]).width(Length::Fill).on_press(msg).style(item_style(false)).into()
}
