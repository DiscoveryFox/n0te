//! Friends' shapes shared by their screens: the round picture with its dot, times, the frame of
//! a page (heading, back), cards with a sentence and buttons, the row of people to tick.

use iced::widget::{Space, button, column, container, row, stack, text};
use iced::{Alignment, Border, Color, Element, Length, Padding};
use n0te_core::friends::{Friend, Words};

use super::fm;
use crate::app::Message;
use crate::i18n::{tr, trf};
use crate::rows;
use crate::settings_map::en;
use crate::theme::{self, alpha, p, s};
use crate::ui::{self, Glyph, Kind};

/// The colours of the round pictures to choose from.
pub const COLOURS: [u32; 8] = [0xFF3B7DD8, 0xFF2E9E6B, 0xFFE0803A, 0xFFD6496B, 0xFF8A5CD1, 0xFF1F9DA8, 0xFFB08A2E, 0xFF6B7280];

pub fn colour(c: u32) -> Color {
    crate::pages::argb(if c & 0xFFFFFF == 0 { COLOURS[0] } else { c | 0xFF00_0000 })
}

/// Black or white, whatever reads better on `c`.
fn on(c: Color) -> Color {
    if 0.299 * c.r + 0.587 * c.g + 0.114 * c.b > 0.66 { Color::from_rgb8(0x1B, 0x1B, 0x1B) } else { Color::WHITE }
}

/// The colour that says "there right now".
pub fn green() -> Color {
    Color::from_rgb8(0x2F, 0xB3, 0x6A)
}

/// "Something needs you": a doubt, a warning.
pub fn warn() -> Color {
    if p().dark { Color::from_rgb8(0xF2, 0xB1, 0x4B) } else { Color::from_rgb8(0xA8, 0x5F, 0x00) }
}

fn disc<'a>(c: Color, d: f32, inner: impl Into<Element<'a, Message>>, edge: Option<Color>) -> Element<'a, Message> {
    container(container(inner).center(Length::Fill))
        .width(d)
        .height(d)
        .style(move |_| container::Style { background: Some(c.into()), border: Border { color: edge.unwrap_or(Color::TRANSPARENT), width: if edge.is_some() { 2.0 } else { 0.0 }, radius: (d / 2.0).into() }, ..Default::default() })
        .into()
}

/// What sits at the round picture's edge.
#[derive(Clone, Copy, PartialEq)]
pub enum Mark {
    None,
    Online(bool),
    Count(usize),
}

/// The round picture: the first letter on the person's colour.
pub fn face<'a>(name: &str, c: u32, d: f32, mark: Mark) -> Element<'a, Message> {
    let c = colour(c);
    let letter = name.trim().chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "?".into());
    let pic = disc(c, d, text(letter).size(d * 0.42).font(theme::title_font()).color(on(c)).wrapping(text::Wrapping::None), None);
    let at = |e: Element<'a, Message>| container(e).align_right(Length::Fill).align_bottom(Length::Fill);
    let edge = Some(p().chrome);
    match mark {
        Mark::None => pic,
        Mark::Online(yes) => stack![pic, at(disc(if yes { green() } else { p().muted }, (d * 0.3).max(10.0), Space::new(), edge))].width(d).height(d).into(),
        Mark::Count(n) => {
            let w = (d * 0.42).max(18.0);
            stack![pic, at(disc(p().surface_2, w, text(n.to_string()).size(w * 0.58).font(theme::title_font()).color(p().text), edge))].width(d).height(d).into()
        }
    }
}

/// A round button with an icon.
pub fn round<'a>(g: Glyph, on: Option<Message>, primary: bool) -> button::Button<'a, Message> {
    let live = on.is_some();
    let fg = if primary { p().on_accent } else { p().text };
    let fg = if live { fg } else { alpha(fg, 0.45) };
    button(container(ui::glyph(g, fg, 19.0)).center(38)).padding(0).width(38).height(38).on_press_maybe(on).style(move |_, st| {
        let hot = matches!(st, button::Status::Hovered | button::Status::Pressed);
        let bg = if primary { Some(if live { p().accent } else { alpha(p().accent, 0.4) }) } else { hot.then(|| alpha(p().text, 0.08)) };
        button::Style { background: bg.map(Into::into), border: Border { radius: 19.0.into(), ..Default::default() }, ..Default::default() }
    })
}

/// The number of unread messages.
pub fn unread<'a>(n: u32) -> Element<'a, Message> {
    let label = if n > 99 { "99+".to_string() } else { n.to_string() };
    let w = 20.0 + 7.0 * (label.len() as f32 - 1.0);
    container(container(text(label).size(sz(11.0)).font(theme::title_font()).color(p().on_accent).wrapping(text::Wrapping::None)).center(Length::Fill))
        .width(w)
        .height(20)
        .style(|_| container::Style { background: Some(p().accent.into()), border: Border { radius: 10.0.into(), ..Default::default() }, ..Default::default() })
        .into()
}

/// `t` in one line, at most `n` characters.
pub fn cut(t: &str, n: usize) -> String {
    match t.char_indices().nth(n) {
        Some((i, _)) => format!("{}…", t[..i].trim_end()),
        None => t.to_string(),
    }
}

/// `size` as the design's body face wants it (a small or thin face is set larger).
pub fn sz(size: f32) -> f32 {
    theme::sized(theme::look().fonts.body, size)
}

/// Quieter text: over a design's backdrop (wood, glass) a little stronger than its grey, which
/// is made for its plain surfaces.
pub fn muted() -> Color {
    if theme::look().backdrop.is_some() { alpha(p().text, 0.78) } else { p().muted }
}

pub fn small<'a>(t: impl Into<String>) -> text::Text<'a> {
    text(t.into()).size(sz(12.5)).font(rows::body_font()).color(muted())
}

pub fn words<'a>(t: impl Into<String>) -> text::Text<'a> {
    text(t.into()).size(sz(14.0)).font(rows::body_font()).color(p().text)
}

pub fn strong<'a>(t: impl Into<String>, size: f32) -> text::Text<'a> {
    text(t.into()).size(sz(size)).font(theme::title_font()).color(p().text)
}

/// Words to a control, as `widgets::tip` shows them (for words made here).
pub fn tip<'a>(content: impl Into<Element<'a, Message>>, words: String) -> Element<'a, Message> {
    use iced::widget::tooltip;
    tooltip(content, container(text(words).size(12)).padding([3, 8]).max_width(260).style(theme::chip), tooltip::Position::Top).gap(4).into()
}

// --- times -----------------------------------------------------------------------------------

/// (day number, "HH:MM", "24.12.") of a time in unix ms, here.
fn local(ms: u64) -> (i64, String, String) {
    let t = n0te_platform::local_time(ms / 1000);
    let n = |a: usize, b: usize| t.get(a..b).and_then(|x| x.parse::<i64>().ok()).unwrap_or(0);
    let (y, m, d) = (n(0, 4), n(5, 7), n(8, 10));
    // Days since 1970 (Hinnant's days_from_civil).
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let day = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    (day, t.get(11..16).unwrap_or_default().to_string(), if en() { format!("{d}/{m}") } else { format!("{d}.{m}.") })
}

pub fn clock(ms: u64) -> String {
    local(ms).1
}

/// "3.12."
pub fn date(ms: u64) -> String {
    local(ms).2
}

fn weekday(day: i64) -> &'static str {
    [tr("Mo"), tr("Di"), tr("Mi"), tr("Do"), tr("Fr"), tr("Sa"), tr("So")][(day + 3).rem_euclid(7) as usize]
}

/// "14:32", "Gestern", "Mo", "3.12.": for lists.
pub fn when(ms: u64, now: u64) -> String {
    if ms == 0 {
        return String::new();
    }
    let ((d, hm, date), today) = (local(ms), local(now).0);
    match today - d {
        ..=0 => hm,
        1 => tr("Gestern").into(),
        2..=6 => weekday(d).into(),
        _ => date,
    }
}

/// "Heute", "Gestern", "Mo, 3.12.": between the days of a conversation.
pub fn day(ms: u64, now: u64) -> String {
    let ((d, _, date), today) = (local(ms), local(now).0);
    match today - d {
        ..=0 => tr("Heute").into(),
        1 => tr("Gestern").into(),
        _ => format!("{}, {date}", weekday(d)),
    }
}

pub fn same_day(a: u64, b: u64) -> bool {
    local(a).0 == local(b).0
}

/// "Zuletzt gesehen: gestern"
pub fn seen(ms: u64, now: u64) -> String {
    if ms == 0 {
        return tr("Noch nicht gesehen").into();
    }
    let ((d, hm, date), today) = (local(ms), local(now).0);
    let at = match today - d {
        ..=0 => hm,
        1 => tr("gestern").into(),
        2..=6 => weekday(d).into(),
        _ => date,
    };
    trf("Zuletzt gesehen: {}", &[&at])
}

/// "Online · in „Analysis“", "Online", "Zuletzt gesehen: gestern".
pub fn state(f: &Friend, now: u64) -> String {
    if f.online && !f.open.is_empty() {
        trf("Online · in „{}“", &[&cut(&f.open, 24)])
    } else if f.online {
        tr("Online").into()
    } else {
        seen(f.seen, now)
    }
}

/// "840 KB", "1,2 MB"
pub fn bytes(n: u64) -> String {
    match n {
        0..=999 => format!("{n} B"),
        1_000..=999_999 => format!("{} KB", n.div_ceil(1000)),
        _ => format!("{} MB", crate::i18n::number(n as f32 / 1e6, 1)),
    }
}

// --- cards and pages ----------------------------------------------------------------------------

/// A box in the design's shape (rounded, cut, hand-drawn, doubled …), as the settings' cards are;
/// `alert`: a line around it in the warning colour, something here needs a decision.
pub fn boxed<'a>(seed: &str, pad: impl Into<Padding>, content: impl Into<Element<'a, Message>>, alert: bool) -> Element<'a, Message> {
    let c = container(content).padding(pad).width(Length::Fill);
    if alert {
        return c.style(alert_style).into();
    }
    if crate::looks::framed() {
        return crate::looks::frame(crate::looks::Role::Group, seed, c.style(theme::bare));
    }
    c.style(crate::rows::card_style).into()
}

pub fn card<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    boxed("friends", 16, content, false)
}

pub fn alert_style(t: &iced::Theme) -> container::Style {
    let mut st = crate::rows::card_style(t);
    st.background = Some(p().surface.into());
    st.border.color = warn();
    st.border.width = st.border.width.max(1.5);
    st
}

/// A title, a sentence, buttons at the right.
pub fn notice<'a>(w: &Words, buttons: Vec<Element<'a, Message>>, alert: bool) -> Element<'a, Message> {
    let mut c = column![strong(w.title.clone(), 15.0)].spacing(6);
    if !w.text.is_empty() {
        c = c.push(text(w.text.clone()).size(sz(13.5)).font(rows::body_font()).color(p().text));
    }
    if !buttons.is_empty() {
        c = c.push(container(buttons_row(buttons)).padding(Padding { top: 6.0, ..Padding::ZERO }));
    }
    boxed(&w.title, 16, c, alert)
}

/// Buttons at the right, on more lines where they don't fit on one.
pub fn buttons_row<'a>(b: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    container(row(b).spacing(8).align_y(Alignment::Center).wrap().vertical_spacing(8)).align_right(Length::Fill).into()
}

pub fn btn<'a>(label: &str, kind: Kind, m: Option<super::Msg>) -> Element<'a, Message> {
    ui::btn(label, kind).on_press_maybe(m.map(fm)).into()
}

/// The top of a page: back (if there is somewhere to go), the title, buttons at the right.
pub fn top<'a>(title: &str, back: bool, right: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let mut r = row![].spacing(8).align_y(Alignment::Center);
    if back {
        r = r.push(container(round(Glyph::Back, Some(fm(super::Msg::Back)), false)).id(super::id("back")));
    }
    r = r.push(container(crate::looks::title(&cut(title, 40), 24.0)).width(Length::Fill).clip(true));
    r.extend(right).into()
}

/// A row of a list: something round, a name, a line under it, something at the end.
pub fn person_row<'a>(lead: Element<'a, Message>, name: &str, line: Option<(String, Color)>, end: Element<'a, Message>, on: Option<Message>, picked: bool) -> Element<'a, Message> {
    let mut c = column![container(crate::widgets::shorten(name, "", |t| strong(t, 15.0).wrapping(text::Wrapping::None).into())).width(Length::Fill)].spacing(3).width(Length::Fill);
    if let Some((l, colour)) = line.filter(|(l, _)| !l.is_empty()) {
        let one = move |t: String| -> Element<'a, Message> { text(t).size(sz(13.0)).font(rows::body_font()).color(colour).wrapping(text::Wrapping::None).into() };
        c = c.push(container(crate::widgets::shorten(&l, "", one)).width(Length::Fill));
    }
    button(row![lead, c, end].spacing(12).align_y(Alignment::Center)).padding([9, 12]).width(Length::Fill).on_press_maybe(on).style(move |_, st| {
        let hot = matches!(st, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: if picked { Some(alpha(p().text, 0.10).into()) } else { hot.then(|| alpha(p().text, 0.06).into()) },
            text_color: p().text,
            border: Border { radius: s().card.min(14.0).into(), ..Default::default() },
            ..Default::default()
        }
    }).into()
}

/// A circle with a tick (someone to choose).
pub fn tick<'a>(on: bool) -> Element<'a, Message> {
    let inner: Element<'a, Message> = if on { ui::glyph(Glyph::Check, p().on_accent, 14.0) } else { Space::new().into() };
    container(container(inner).center(Length::Fill))
        .width(24)
        .height(24)
        .style(move |_| container::Style { background: on.then(|| p().accent.into()), border: Border { color: if on { p().accent } else { alpha(p().text, 0.4) }, width: 1.5, radius: 12.0.into() }, ..Default::default() })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_say_how_long_ago_it_was() {
        crate::i18n::set(crate::i18n::Lang::De);
        let now = 1_766_404_800_000; // 22.12.2025, around noon
        let day = 86_400_000;
        assert_eq!(when(now, now).len(), 5);
        assert_eq!(when(now - day, now), "Gestern");
        assert_eq!(when(now - 3 * day, now), "Fr");
        assert_eq!(when(now - 20 * day, now), "2.12.");
        assert_eq!(when(0, now), "");
        assert_eq!(seen(0, now), "Noch nicht gesehen");
        assert_eq!(seen(now - day, now), "Zuletzt gesehen: gestern");
        assert_eq!(bytes(840_000), "840 KB");
    }

    #[test]
    fn cutting_never_splits_a_letter() {
        assert_eq!(cut("Größe", 3), "Grö…");
        assert_eq!(cut("Größe", 9), "Größe");
    }
}
