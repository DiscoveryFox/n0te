//! The building blocks of Einstellungen (1.0, r5/Einst5c and r4/Buendig4), as the Android app's
//! SettingRows.kt: a card (its name above, the rows in a box, hairlines between them) and rows
//! of seven kinds — Schalter, Umschalter, Auswahlfeld, Zähler, Weiter, Knopf, Regler. The name
//! stands on the left; every control ends at the same line on the right, and the fields, the
//! segments, the counters and the sliders are all [`COLUMN`] wide, so both of their edges are
//! straight. Whether a choice shows as a field (⌄) or as its value with › is the design's
//! (`look.choices`). Colours, corners and faces come from the design. Other screens may use
//! these too.

use iced::alignment::Horizontal;
use iced::widget::text::Wrapping;
use iced::widget::{Space, button, column, container, row, slider, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Theme};

use crate::theme::{self, Fill, alpha, looks, p, s};
use crate::ui::{self, Glyph};

/// The control column (fields, segments, counters, sliders).
pub const COLUMN: f32 = 196.0;
/// A row's height (one line).
pub const ROW_H: f32 = 58.0;
/// A field's height.
pub const FIELD_H: f32 = 38.0;
/// The space left and right of a row's content.
pub const PAD: f32 = 18.0;

fn mix(base: Color, top: Color, t: f32) -> Color {
    Color { r: base.r + (top.r - base.r) * t, g: base.g + (top.g - base.g) * t, b: base.b + (top.b - base.b) * t, a: base.a + (top.a - base.a) * t }
}

/// The face of row names (the design's body face, regular).
pub fn body_font() -> iced::Font {
    theme::face(theme::look().fonts.body, false)
}

/// Text in the body face at `size` (scaled as the design wants).
pub fn words<'a>(t: impl Into<String>, size: f32) -> text::Text<'a> {
    text(t.into()).font(body_font()).size(theme::sized(theme::look().fonts.body, size))
}

/// Names of things, strong, in the design's face (a card's title, the right side's heading).
pub fn strong<'a>(t: impl Into<String>, size: f32) -> text::Text<'a> {
    text(t.into()).font(theme::title_font()).size(theme::sized(theme::look().fonts.body, size))
}

/// A hairline between rows.
fn hairline<'a, M: 'a>() -> Element<'a, M> {
    container(Space::new()).width(Length::Fill).height(1).style(|_| container::Style { background: Some(line().into()), ..Default::default() }).into()
}

/// The line colour of cards and fields.
pub fn line() -> Color {
    match s().fill {
        Fill::Rule => alpha(p().text, 0.22),
        _ => p().border,
    }
}

fn card_radius() -> f32 {
    s().card.min(20.0)
}

/// A card's box.
pub fn card_style(_: &Theme) -> container::Style {
    let w = theme::look().shape.border.clamp(1.0, 4.0);
    let r = theme::corners(card_radius(), 7);
    match s().fill {
        Fill::Tonal => container::Style { background: Some(theme::glassy(p().surface).into()), border: Border { radius: r, ..Border::default() }, ..Default::default() },
        Fill::Outline => container::Style { background: Some(theme::glassy(p().surface).into()), border: Border { color: p().border, width: w, radius: r }, ..Default::default() },
        Fill::Rule => container::Style { border: Border { color: alpha(p().text, 0.22), width: w, radius: r }, ..Default::default() },
    }
}

/// A card's name above it (13.5, strong, a little dimmer than the text).
pub fn card_title<'a, M: 'a>(t: &str) -> Element<'a, M> {
    let f = theme::look().fonts;
    let shout = f.label == looks::Font::Mono && f.label_case == looks::Case::Upper;
    let words = if shout { text(t.to_uppercase()).font(theme::MONO_BOLD).size(11.0 * f.scale) } else { text(theme::cased(t)).font(theme::face(f.label, true)).size(13.5 * f.scale) };
    container(words.color(alpha(p().text, 0.78))).padding(Padding { left: 4.0, ..Padding::ZERO }).into()
}

/// A card: its name (none: "") and its rows, hairlines between them.
pub fn card<'a, M: 'a>(title: &str, rows: Vec<Element<'a, M>>) -> Element<'a, M> {
    let mut list = column![];
    for (i, r) in rows.into_iter().enumerate() {
        if i > 0 {
            list = list.push(hairline());
        }
        list = list.push(r);
    }
    // Shapes iced can't draw: looks::frame draws the box (the card's name is its seed).
    let body: Element<'a, M> = if crate::looks::framed() {
        let pad = theme::look().shape.border.max(1.0) * if theme::look().shape.line == looks::Line::Double { 3.0 } else { 1.0 };
        crate::looks::frame(crate::looks::Role::Group, title, container(list).width(Length::Fill).padding(pad).style(theme::bare))
    } else {
        container(list).width(Length::Fill).clip(true).style(card_style).into()
    };
    if title.is_empty() { body } else { column![card_title(title), body].spacing(9).into() }
}

/// A piece of its own in a card's box (a list, a picker), with the rows' padding.
pub fn boxed<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    container(content).padding([12.0, PAD]).width(Length::Fill).into()
}

/// How far a row's tint stays inside its card.
const ROW_IN: f32 = 3.0;

/// A row's look: the picked one tinted, a tint under the pointer.
fn row_style(picked: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let base = if s().fill == Fill::Rule { p().chrome } else { p().surface };
        let bg = if picked {
            Some(mix(base, p().text, 0.045))
        } else {
            match status {
                button::Status::Hovered => Some(mix(base, p().text, 0.03)),
                button::Status::Pressed => Some(mix(base, p().text, 0.06)),
                _ => None,
            }
        };
        button::Style { background: bg.map(Background::Color), text_color: p().text, border: Border { radius: (card_radius() - ROW_IN).max(0.0).into(), ..Border::default() }, ..Default::default() }
    }
}

/// A row: something before the name (a number, an icon), the name (a second line under it: a
/// search hit's path; `mark`: chars of the name in the accent), the control at the line on the
/// right. Pressing the row (not its control) does `select`.
pub fn item<'a, M: Clone + 'a>(lead: Option<Element<'a, M>>, name: &str, sub: Option<&str>, mark: Option<(usize, usize)>, control: Element<'a, M>, picked: bool, select: Option<M>) -> Element<'a, M> {
    let title: Element<'a, M> = match mark {
        Some((a, b)) if a < b => {
            let chars: Vec<char> = name.chars().collect();
            let part = |x: usize, y: usize| chars[x.min(chars.len())..y.min(chars.len())].iter().collect::<String>();
            let spans: Vec<iced::widget::text::Span<'a, (), iced::Font>> =
                vec![iced::widget::span(part(0, a)).color(p().text), iced::widget::span(part(a, b)).color(p().accent), iced::widget::span(part(b, chars.len())).color(p().text)];
            iced::widget::rich_text(spans)
                .font(body_font())
            .size(theme::sized(theme::look().fonts.body, 15.5))
            .into()
        }
        _ => words(name, 15.5).color(p().text).into(),
    };
    let mut names = column![title].spacing(1);
    if let Some(sub) = sub.filter(|s| !s.is_empty()) {
        names = names.push(words(sub, 13.0).color(p().muted));
    }
    let mut r = row![].spacing(13).align_y(Alignment::Center);
    if let Some(l) = lead {
        r = r.push(l);
    }
    r = r.push(container(names).width(Length::Fill)).push(control);
    let body = container(r).padding([0.0, PAD - ROW_IN]).height(Length::Shrink).center_y(ROW_H - 2.0 * ROW_IN).width(Length::Fill);
    container(button(body).padding(0).width(Length::Fill).on_press_maybe(select).style(row_style(picked))).padding(ROW_IN).into()
}

/// A number in a small round badge before a row's name (the pen's buttons: 1, 2, 3); the
/// accent when it is the one in use.
pub fn badge<'a, M: 'a>(n: &str, on: bool) -> Element<'a, M> {
    container(text(n.to_string()).size(12).font(theme::title_font()).color(if on { p().on_accent } else { p().text }))
        .center(22)
        .style(move |_| container::Style { background: Some((if on { p().accent } else { mix(p().surface, p().text, 0.16) }).into()), border: Border { radius: 11.0.into(), ..Border::default() }, ..Default::default() })
        .into()
}

/// An icon before a row's name.
pub fn lead_icon<'a, M: 'a>(g: Glyph) -> Element<'a, M> {
    ui::glyph(g, p().muted, 20.0)
}

// --- the controls ----------------------------------------------------------------------------

fn pill(h: f32) -> f32 {
    (h / 2.0).min(s().button.max(4.0))
}

fn mono() -> bool {
    let f = theme::look().fonts;
    f.label == looks::Font::Mono && f.label_case == looks::Case::Upper
}

/// Schalter: on or off, 52 × 30, on the line (in the mono designs a light track with the accent
/// knob, else the accent track).
pub fn switch<'a, M: Clone + 'a>(on: bool, m: Option<M>) -> Element<'a, M> {
    let square = s().fill == Fill::Rule || theme::look().shape.corner == looks::Corner::Square;
    let (track, knob) = match (mono(), on) {
        (true, true) => (p().text, crate::ui::knob_on()),
        (true, false) => (p().chrome, p().muted),
        (false, true) => (p().accent, p().on_accent),
        (false, false) => (theme::tint(crate::ui::OFF_TRACK), if p().dark { p().muted } else { Color::WHITE }),
    };
    let edge = if on { track } else if mono() { mix(p().chrome, p().text, 0.28) } else { p().border };
    let r: f32 = if square { 2.0 } else { 15.0 };
    let dot = container(Space::new()).width(20).height(20).style(move |_| container::Style { background: Some(knob.into()), border: Border { radius: (r - 5.0).max(1.0).into(), ..Border::default() }, ..Default::default() });
    let body = container(dot)
        .width(52)
        .height(30)
        .padding(4)
        .align_x(if on { Horizontal::Right } else { Horizontal::Left })
        .align_y(Alignment::Center)
        .style(move |_| container::Style { background: Some(track.into()), border: Border { color: edge, width: 1.0, radius: r.into() }, ..Default::default() });
    button(body).padding(0).on_press_maybe(m).style(|_, _| button::Style::default()).into()
}

/// Umschalter: two or three short choices, all visible, [`COLUMN`] wide.
pub fn segments<'a, M: Clone + 'a>(items: Vec<(String, bool, Option<M>)>) -> Element<'a, M> {
    segments_w(items, COLUMN)
}

/// [`segments`] of another width (the right side's "Gilt für", its choices big: `Length::Fill`).
pub fn segments_w<'a, M: Clone + 'a>(items: Vec<(String, bool, Option<M>)>, width: impl Into<Length>) -> Element<'a, M> {
    let r = pill(FIELD_H);
    let parts: Vec<Element<'a, M>> = items
        .into_iter()
        .map(|(label, on, m)| {
            let enabled = m.is_some();
            let t = text(label).size(theme::sized(theme::look().fonts.body, 13.0)).font(if on { theme::title_font() } else { body_font() }).wrapping(Wrapping::None).align_x(Horizontal::Center).width(Length::Fill);
            button(container(t).center_y(Length::Fill).width(Length::Fill))
                .padding([0, 4])
                .width(Length::Fill)
                .height(Length::Fill)
                .on_press_maybe(m)
                .style(move |_, status| {
                    let fg = if on { p().chrome } else if enabled { p().text } else { alpha(p().text, 0.4) };
                    let bg = if on {
                        Some(if enabled { p().text } else { alpha(p().text, 0.45) })
                    } else if matches!(status, button::Status::Hovered) {
                        Some(crate::theme::tint(0.07))
                    } else {
                        None
                    };
                    button::Style { background: bg.map(Background::Color), text_color: fg, border: Border { radius: (r - 3.0).max(0.0).into(), ..Border::default() }, ..Default::default() }
                })
                .into()
        })
        .collect();
    container(iced::widget::Row::with_children(parts).spacing(2))
        .padding(3)
        .width(width)
        .height(FIELD_H)
        .style(move |_| container::Style { background: Some(p().chrome.into()), border: Border { color: line(), width: 1.0, radius: r.into() }, ..Default::default() })
        .into()
}

/// Whether the design shows choices as fields (⌄) or as text with ›.
pub fn fields() -> bool {
    theme::look().choices == looks::Choices::Fields
}

/// Auswahlfeld: the value in a field with ⌄ ([`COLUMN`] wide), or as text with › (the design
/// says which). `open`: what pressing it does (the list at the field).
pub fn field<'a, M: Clone + 'a>(value: &str, open: Option<M>) -> Element<'a, M> {
    if !fields() {
        return next(value, open);
    }
    let r = pill(FIELD_H);
    let inside = row![words(value, 14.0).color(p().text).wrapping(Wrapping::None).width(Length::Fill), ui::glyph(Glyph::ChevronDown, p().muted, 16.0)].align_y(Alignment::Center);
    button(container(inside).padding(Padding { top: 0.0, right: 13.0, bottom: 0.0, left: 17.0 }).center_y(Length::Fill).width(Length::Fill))
        .padding(0)
        .width(COLUMN)
        .height(FIELD_H)
        .on_press_maybe(open)
        .style(move |_, status| {
            let base = if s().fill == Fill::Tonal { ui::tonal() } else { p().surface_2 };
            let bg = if matches!(status, button::Status::Hovered | button::Status::Pressed) { mix(base, p().text, 0.06) } else { base };
            button::Style { background: Some(bg.into()), text_color: p().text, border: Border { color: if s().fill == Fill::Tonal { Color::TRANSPARENT } else { line() }, width: 1.0, radius: r.into() }, ..Default::default() }
        })
        .into()
}

/// Weiter (and a choice as text): the value, muted, and › on the line.
pub fn next<'a, M: Clone + 'a>(value: &str, open: Option<M>) -> Element<'a, M> {
    let mut r = row![].spacing(9).align_y(Alignment::Center);
    if !value.is_empty() {
        r = r.push(words(value, 14.0).color(p().muted).wrapping(Wrapping::None));
    }
    r = r.push(ui::glyph(Glyph::Forward, p().muted, 16.0));
    button(r).padding([8, 0]).on_press_maybe(open).style(|_, _| button::Style::default()).into()
}

/// [`next`] with a colour dot before the value (the laser's colour).
pub fn next_dot<'a, M: Clone + 'a>(dot: Color, value: &str, open: Option<M>) -> Element<'a, M> {
    let d = container(Space::new()).width(12).height(12).style(move |_| container::Style { background: Some(dot.into()), border: Border { radius: 6.0.into(), ..Border::default() }, ..Default::default() });
    let r = row![d, words(value, 14.0).color(p().muted).wrapping(Wrapping::None), ui::glyph(Glyph::Forward, p().muted, 16.0)].spacing(9).align_y(Alignment::Center);
    button(r).padding([8, 0]).on_press_maybe(open).style(|_, _| button::Style::default()).into()
}

/// Zähler: − the value +, [`COLUMN`] wide.
pub fn counter<'a, M: Clone + 'a>(value: &str, minus: Option<M>, plus: Option<M>) -> Element<'a, M> {
    let r = pill(FIELD_H);
    let step = |g: Glyph, m: Option<M>| {
        let enabled = m.is_some();
        button(container(ui::glyph(g, if enabled { p().text } else { alpha(p().text, 0.3) }, 15.0)).center(28))
            .padding(0)
            .width(28)
            .height(28)
            .on_press_maybe(m)
            .style(move |_, status| {
                let base = mix(p().surface_2, p().text, 0.09);
                let bg = if matches!(status, button::Status::Hovered | button::Status::Pressed) { mix(base, p().text, 0.08) } else { base };
                button::Style { background: Some(bg.into()), border: Border { radius: (r - 5.0).max(2.0).into(), ..Border::default() }, ..Default::default() }
            })
    };
    let middle = text(value.to_string()).size(theme::sized(theme::look().fonts.body, 14.0)).font(theme::title_font()).color(p().text).wrapping(Wrapping::None).align_x(Horizontal::Center).width(Length::Fill);
    container(row![step(Glyph::Minus, minus), middle, step(Glyph::Plus, plus)].align_y(Alignment::Center))
        .padding([0, 5])
        .width(COLUMN)
        .height(FIELD_H)
        .center_y(FIELD_H)
        .style(move |_| container::Style { background: Some(p().surface_2.into()), border: Border { color: line(), width: 1.0, radius: r.into() }, ..Default::default() })
        .into()
}

/// Knopf: something happens at once; on the line.
pub fn action<'a, M: Clone + 'a>(label: &str, m: Option<M>) -> Element<'a, M> {
    ui::btn(label, ui::Kind::Secondary).on_press_maybe(m).into()
}

/// [`action`] that deletes or can't be undone (the accent's words).
pub fn action_danger<'a, M: Clone + 'a>(label: &str, m: Option<M>) -> Element<'a, M> {
    ui::btn(label, ui::Kind::Danger).on_press_maybe(m).into()
}

/// Regler: a feeling, not a number; a slider [`COLUMN`] wide.
pub fn slider_control<'a, M: Clone + 'a>(value: f32, range: std::ops::RangeInclusive<f32>, step: f32, on: impl Fn(f32) -> M + 'a) -> Element<'a, M> {
    container(slider(range, value, on).step(step).style(theme::slider_style)).width(COLUMN).height(FIELD_H).center_y(FIELD_H).into()
}

/// A Regler's row and its preview under it (the jump's sample, the pencil's stroke), in one
/// piece of the card.
pub fn with_preview<'a, M: 'a>(row: Element<'a, M>, preview: Element<'a, M>) -> Element<'a, M> {
    column![row, container(preview).padding(Padding { top: 0.0, right: PAD, bottom: 14.0, left: PAD }).width(Length::Fill)].into()
}

/// A choice shown big on the right side (a tile with an icon and its name; the chosen one framed
/// in the accent).
pub fn tile<'a, M: Clone + 'a>(g: Option<Glyph>, label: &str, on: bool, m: Option<M>) -> Element<'a, M> {
    let mut col = column![].spacing(7).align_x(Alignment::Center);
    if let Some(g) = g {
        col = col.push(ui::glyph(g, p().text, 21.0));
    }
    col = col.push(text(label.to_string()).size(11.5).font(body_font()).color(if on { p().text } else { alpha(p().text, 0.8) }).wrapping(Wrapping::None));
    button(container(col).center(Length::Fill))
        .padding(4)
        .width(Length::Fill)
        .height(72)
        .on_press_maybe(m)
        .style(move |_, status| {
            let base = if on { mix(p().surface_2, p().text, 0.05) } else { p().surface_2 };
            let bg = if matches!(status, button::Status::Hovered) && !on { mix(base, p().text, 0.05) } else { base };
            button::Style { background: Some(bg.into()), text_color: p().text, border: Border { color: if on { p().accent } else { Color::TRANSPARENT }, width: 2.0, radius: s().card.min(17.0).into() }, ..Default::default() }
        })
        .into()
}

/// A choice in a field's list: 40 high (the menus' rows), ✓ in the accent on the one set.
pub fn menu_item<'a, M: Clone + 'a>(label: &str, on: bool, m: M) -> Element<'a, M> {
    let mut r = row![words(label, 14.0).color(p().text).width(Length::Fill)].align_y(Alignment::Center);
    if on {
        r = r.push(text("✓").size(15).color(p().accent));
    }
    button(container(r).height(Length::Fill).center_y(Length::Fill)).padding([0.0, PAD]).height(40).width(Length::Fill).on_press(m).style(ui::item_style(false)).into()
}

/// What a choice is drawn with on its tile (the pen's actions; others go without).
pub fn choice_glyph(key: &str, value: &str) -> Option<Glyph> {
    match (key, value) {
        (_, "erase") => Some(Glyph::Eraser),
        (_, "mark") => Some(Glyph::Marker),
        (_, "select") => Some(Glyph::Lasso),
        (_, "laser") => Some(Glyph::Laser),
        ("pen_button" | "pen_button2" | "pen_eraser_end", "none") => Some(Glyph::Close),
        ("paper", "blank") => Some(Glyph::Page),
        ("paper", "lines") => Some(Glyph::List),
        ("paper", "grid") => Some(Glyph::Grid),
        ("paper", "dots") => Some(Glyph::More),
        ("paper", "cornell") => Some(Glyph::Split),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_column_is_the_boards() {
        assert_eq!(super::COLUMN, 196.0);
        assert_eq!(super::ROW_H, 58.0);
        assert_eq!(super::choice_glyph("pen_button", "none"), Some(crate::ui::Glyph::Close));
        assert_eq!(super::choice_glyph("paper", "none"), None);
    }
}
