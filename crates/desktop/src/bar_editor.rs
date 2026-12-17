//! "Leiste anpassen", as the Android app's BarEditor.kt: the editor's bar as the user arranges
//! it (core toolbar.rs, kept in the settings): every button of this app with a handle to drag it
//! to another place and a switch, how many colours and widths, "Immer eine Leiste", which
//! buttons go into the lower bar when there are two, a preview, "Zurücksetzen". In the settings
//! (Werkzeugleiste) and as a dialog over the notebook (a right click, or a finger held, on a
//! spot of the bar that has nothing of its own, or on ⚙). Changes apply at once.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, mouse, overlay, renderer};
use iced::widget::{Column, Row, Space, button, column, container, row, scrollable, text};
use iced::{Alignment, Border, Element, Event, Length, Padding, Rectangle, Size, Task, Theme, Vector};
use n0te_core::toolbar::{self, Bar, Group};

use crate::app::{App, Message};
use crate::i18n::tr;
use crate::theme::{self, p};
use crate::ui::{self, Glyph, Kind};
use crate::widgets::{self, Drag};

/// The editor's own state (in [`App`]).
#[derive(Debug, Default)]
pub struct State {
    /// Open as a dialog over the notebook.
    pub open: bool,
    /// An item's handle being dragged: its place among this app's items, the pointer's window y
    /// when the drag began and now.
    pub drag: Option<(usize, f32, f32)>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// The dialog over the notebook open / closed.
    Open(bool),
    Shown(&'static str, bool),
    Lower(&'static str, bool),
    Colors(u8),
    Widths(u8),
    OneRow(bool),
    /// Rows too wide slide sideways (else they flow onto another row).
    Scroll(bool),
    Reset,
    /// The handle of the item at that place (among this app's items) dragged.
    Drag(usize, Drag),
}

fn msg(m: Msg) -> Message {
    Message::Bar(m)
}

/// Whether this app has bar item `id`: n0te Tablet all but the tape (the Android app's own);
/// n0te Laptop writes no ink: the outline's part, undo and redo, a board, +, share.
pub fn has(id: &str) -> bool {
    match crate::mode() {
        crate::Mode::Tablet => id != "tape",
        crate::Mode::Laptop => matches!(toolbar::group(id), Some(Group::Nav | Group::History)) || matches!(id, "board" | "add" | "share"),
    }
}

/// This app's items in the bar's order.
fn items(bar: &Bar) -> Vec<toolbar::Item> {
    bar.items.iter().copied().filter(|it| has(it.id)).collect()
}

/// A row of the editor's list is this high (px): the drag counts in them.
const ROW_H: f32 = 46.0;
/// The line that shows where a dragged item lands (in each row, above it).
const SLOT_H: f32 = 2.0;

/// Where an item dragged from `from` by `dy` px lands among `n`.
pub fn target(from: usize, dy: f32, n: usize) -> usize {
    let to = from as f32 + (dy / (ROW_H + SLOT_H)).round();
    to.clamp(0.0, n.saturating_sub(1) as f32) as usize
}

pub fn update(app: &mut App, m: Msg) -> Task<Message> {
    let bar = &mut app.settings.toolbar;
    match m {
        Msg::Open(on) => {
            app.bar_edit = State { open: on, drag: None };
            app.chrome.menu = None;
            return Task::none();
        }
        Msg::Shown(id, on) => bar.set_shown(id, on),
        Msg::Lower(id, lower) => bar.set_lower(id, lower),
        Msg::Colors(n) => bar.colors = n.clamp(1, toolbar::MAX_COLORS),
        Msg::Widths(n) => bar.widths = n.clamp(1, toolbar::MAX_WIDTHS),
        Msg::OneRow(on) => bar.one_row = on,
        Msg::Scroll(on) => bar.scroll = Some(on),
        Msg::Reset => *bar = Bar::default(),
        Msg::Drag(i, Drag::Start(at)) => {
            app.bar_edit.drag = Some((i, at.y, at.y));
            return Task::none();
        }
        Msg::Drag(_, Drag::Move(at)) => {
            if let Some(d) = &mut app.bar_edit.drag {
                d.2 = at.y;
            }
            return Task::none();
        }
        Msg::Drag(_, Drag::End) => {
            let Some((from, y0, y)) = app.bar_edit.drag.take() else { return Task::none() };
            let list = items(bar);
            let to = target(from, y - y0, list.len());
            // Places among this app's items → among all (the Android app's tape keeps its place).
            if to != from
                && let (Some(a), Some(b)) = (bar.items.iter().position(|it| it.id == list[from].id), bar.items.iter().position(|it| it.id == list[to].id))
            {
                bar.move_item(a, b);
            }
        }
    }
    if app.persist_settings {
        app.settings.save();
    }
    // A tool whose button was taken out isn't kept on (as on the tablet): the pen instead.
    use crate::tablet::Tool;
    let t = app.tablet.tool;
    let gone = |id: &str| !app.settings.toolbar.shown(id);
    let off = match t {
        Tool::Marker => gone("marker"),
        Tool::Lasso | Tool::Rect | Tool::Snip | Tool::Space => gone("select"),
        Tool::Laser => gone("laser"),
        _ => false,
    };
    if crate::mode() == crate::Mode::Tablet && off {
        return Task::done(Message::Tablet(crate::tablet::Msg::Tool(Tool::Pen)));
    }
    Task::none()
}

// --- the editor ---------------------------------------------------------------------------------

/// The editor's body: the preview, "Immer eine Leiste", the items, "Zurücksetzen". `scroll`: the
/// items scroll on their own (the dialog; the settings scroll as a whole).
pub fn editor(app: &App, scroll: bool) -> Element<'_, Message> {
    let bar = &app.settings.toolbar;
    let mut preview = column![row_preview(app, &bar.rows(has, false, false).into_iter().next().unwrap_or_default())].spacing(6);
    if !bar.one_row {
        preview = preview.push(text(tr("Wenn eine Leiste nicht passt:")).size(11).color(p().muted));
        for r in bar.rows(has, true, false) {
            preview = preview.push(row_preview(app, &r));
        }
    }
    let sub = if bar.one_row { tr("Passt sie nicht, lässt sie sich seitlich schieben") } else { tr("Passt sie nicht, werden es zwei: wähle unten, was in die untere kommt") };
    let list: Element<'_, Message> = if scroll {
        container(scrollable(item_list(app)).direction(scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(4).scroller_width(4).margin(2))).style(theme::scroll_dark).height(Length::Shrink))
            .max_height((app.window.height - 330.0).max(200.0))
            .into()
    } else {
        item_list(app)
    };
    let line = || container(Space::new()).width(Length::Fill).height(1).style(|_: &Theme| container::Style { background: Some(p().border.into()), ..Default::default() });
    column![
        container(preview).padding([8, 16]),
        crate::settings_ui::toggle(tr("Immer eine Leiste"), Some(sub), bar.one_row, msg(Msg::OneRow(!bar.one_row))),
        // Too many buttons for the window: a row slides sideways instead of flowing onto more.
        if bar.one_row { Element::from(Space::new()) } else { crate::settings_ui::toggle(tr("Zu breite Reihen seitlich schieben"), Some(tr("Sonst rutschen Knöpfe, die nicht mehr passen, in eine weitere Reihe")), bar.scroll == Some(true), msg(Msg::Scroll(bar.scroll != Some(true)))) },
        container(line()).padding([0, 12]),
        list,
        container(line()).padding([0, 12]),
        row![text(tr("Ziehen am ≡ ordnet um")).size(12).color(p().muted).width(Length::Fill), ui::btn(tr("Zurücksetzen"), Kind::Quiet).on_press(msg(Msg::Reset))].align_y(Alignment::Center).padding(Padding { top: 10.0, right: 16.0, bottom: 0.0, left: 16.0 }),
    ]
    .into()
}

/// The editor as a dialog over the notebook (its bar changes live behind it).
pub fn dialog(app: &App) -> Element<'_, Message> {
    let head = row![crate::settings_ui::caption(tr("Leiste anpassen")).width(Length::Fill), ui::btn(tr("Fertig"), Kind::Primary).on_press(msg(Msg::Open(false)))].align_y(Alignment::Center).padding([0, 18]);
    container(column![head, editor(app, true)].spacing(4)).width(Length::Fixed(620.0)).padding([14, 0]).style(theme::panel).into()
}

/// An item's name in the editor.
fn label(id: &str) -> &'static str {
    match id {
        "back" => tr("Zurück"),
        "outline" => tr("Gliederung"),
        "title" => tr("Titel"),
        "settings" => tr("Einstellungen"),
        "split" => tr("Daneben öffnen"),
        "present" => tr("Präsentieren"),
        "pen" => tr("Stift"),
        "marker" => tr("Marker"),
        "tape" => tr("Abdeckband"),
        "eraser" => tr("Radierer"),
        "select" => tr("Auswahl"),
        "laser" => tr("Laserpointer"),
        "text" => tr("Text"),
        "colors" => tr("Farben"),
        "widths" => tr("Breiten"),
        "favourites" => tr("Favoriten-Stifte"),
        "undo" => tr("Rückgängig"),
        "redo" => tr("Wiederholen"),
        "hand" => tr("Mit dem Finger schreiben"),
        "instrument" => tr("Lineal & Instrumente"),
        "loupe" => tr("Schreiblupe"),
        "board" => tr("Board"),
        "add" => tr("Neu (+)"),
        "share" => tr("Teilen"),
        _ => "",
    }
}

/// An item's icon (None: the colours, the widths and the title draw their own).
fn glyph(id: &str) -> Option<Glyph> {
    Some(match id {
        "back" => Glyph::Back,
        "outline" => Glyph::Menu,
        "settings" => Glyph::Settings,
        "split" => Glyph::Split,
        "present" => Glyph::Play,
        "pen" => Glyph::Pen,
        "marker" => Glyph::Marker,
        "tape" => Glyph::Tape,
        "eraser" => Glyph::Eraser,
        "select" => Glyph::Lasso,
        "laser" => Glyph::Laser,
        "text" => Glyph::Text,
        "favourites" => Glyph::Favorite,
        "undo" => Glyph::Undo,
        "redo" => Glyph::Redo,
        "hand" => Glyph::Hand,
        "instrument" => Glyph::Ruler,
        "loupe" => Glyph::Loupe,
        "board" => Glyph::Board,
        "add" => Glyph::Plus,
        "share" => Glyph::Share,
        _ => return None,
    })
}

fn dot<'a>(d: f32, c: iced::Color) -> Element<'a, Message> {
    container(Space::new()).width(d).height(d).style(move |_: &Theme| container::Style { background: Some(c.into()), border: Border { radius: (d / 2.0).into(), ..Default::default() }, ..Default::default() }).into()
}

/// An item's small picture: its icon, the colour dots, the width dots, the title's letters
/// (`n`: how many dots, `size`: the icon's).
fn mark<'a>(app: &App, id: &str, tint: iced::Color, n: usize, size: f32) -> Element<'a, Message> {
    if let Some(g) = glyph(id) {
        return ui::glyph(g, tint, size);
    }
    match id {
        "colors" => {
            let pal = app.tablet.set().colors();
            Row::with_children(pal.iter().take(n).map(|c| dot(size * 0.42, crate::pages::argb(*c | 0xFF00_0000)))).spacing(2).align_y(Alignment::Center).into()
        }
        "widths" => Row::with_children(app.tablet.set().widths.iter().take(n).map(|w| dot((2.5 + w * 1.2).min(size * 0.5), tint))).spacing(2).align_y(Alignment::Center).into(),
        _ => text("Aa").size(size * 0.6).font(theme::SANS_BOLD).color(tint).into(),
    }
}

/// A row of the bar in small, as it will look.
fn row_preview<'a>(app: &App, row: &[&str]) -> Element<'a, Message> {
    let bar = &app.settings.toolbar;
    let items: Vec<Element<'a, Message>> = row
        .iter()
        .map(|id| match *id {
            toolbar::DIVIDER => container(container(Space::new()).width(1).height(14).style(|_: &Theme| container::Style { background: Some(p().border.into()), ..Default::default() })).padding([0, 3]).into(),
            "title" => container(mark(app, id, p().text, 0, 16.0)).width(56).into(),
            "colors" => container(mark(app, id, p().text, usize::from(bar.colors), 16.0)).padding([0, 2]).into(),
            "widths" => container(mark(app, id, p().text, usize::from(bar.widths), 16.0)).padding([0, 2]).into(),
            _ => container(mark(app, id, p().text, 0, 16.0)).padding([0, 2]).into(),
        })
        .collect();
    scrollable(container(Row::with_children(items).spacing(3).align_y(Alignment::Center)).padding([5, 8]).style(ui::bar_style(18.0))).direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::hidden())).into()
}

/// The items in order, each with its handle (drag to move), its switch and its options.
fn item_list(app: &App) -> Element<'_, Message> {
    let bar = &app.settings.toolbar;
    let list = items(bar);
    let drag = app.bar_edit.drag.map(|(from, y0, y)| (from, target(from, y - y0, list.len())));
    // Where the dragged one lands: the line above that row (below the last one: the end's).
    let line_at = drag.filter(|(from, to)| from != to).map(|(from, to)| if to > from { to + 1 } else { to });
    let mut col = Column::new();
    for (k, it) in list.iter().enumerate() {
        let shown = bar.shown(it.id);
        let dragged = drag.is_some_and(|(from, _)| from == k);
        let tint = if shown && !dragged { p().text } else { p().muted };
        let handle = widgets::pointer(iced::widget::mouse_area(container(ui::glyph(Glyph::Menu, p().muted, 18.0)).center_x(44).center_y(ROW_H)).interaction(mouse::Interaction::Grab)).on_drag(move |d| msg(Msg::Drag(k, d)));
        let note = if !toolbar::can_hide(it.id) {
            Some(tr("Immer da"))
        } else if it.id == toolbar::SETTINGS && !it.shown {
            Some(if shown { tr("Bleibt, solange die Gliederung ausgeblendet ist") } else { tr("Oben in der Gliederung") })
        } else {
            None
        };
        let mut words = column![text(label(it.id)).size(14).color(tint).wrapping(text::Wrapping::None)];
        if let Some(n) = note {
            words = words.push(text(n).size(11).color(p().muted).wrapping(text::Wrapping::None));
        }
        let mut line = row![handle, container(mark(app, it.id, tint, 3, 20.0)).center_x(32), container(words).padding(Padding { left: 8.0, ..Padding::ZERO }).width(Length::Fill)].align_y(Alignment::Center);
        // How many colours or widths.
        if shown && (it.id == "colors" || it.id == "widths") {
            let (n, max, set): (u8, u8, fn(u8) -> Msg) = if it.id == "colors" { (bar.colors, toolbar::MAX_COLORS, Msg::Colors) } else { (bar.widths, toolbar::MAX_WIDTHS, Msg::Widths) };
            let step = |label: &'static str, to: u8, ok: bool| button(container(text(label).size(15).color(if ok { p().text } else { theme::alpha(p().muted, 0.5) })).center(28)).width(28).height(28).padding(0).on_press_maybe(ok.then(|| msg(set(to)))).style(ui::item_style(false));
            line = line.push(row![step("−", n.saturating_sub(1), n > 1), container(text(n.to_string()).size(14).font(theme::meta_font()).color(p().text)).center_x(22), step("+", n + 1, n < max)].align_y(Alignment::Center));
        }
        // Which bar it goes in when there are two.
        if !bar.one_row && shown {
            let id = it.id;
            line = line.push(container(row![ui::small_choice(tr("Oben"), !it.lower).on_press(msg(Msg::Lower(id, false))), ui::small_choice(tr("Unten"), it.lower).on_press(msg(Msg::Lower(id, true)))].spacing(2)).padding([0, 8]));
        }
        let id = it.id;
        line = line.push(button(ui::switch(it.shown)).padding(4).on_press_maybe(toolbar::can_hide(id).then(|| msg(Msg::Shown(id, !it.shown)))).style(ui::item_style(false)));
        let slot = slot(line_at == Some(k));
        let body = container(line.padding(Padding { right: 12.0, ..Padding::ZERO })).height(ROW_H).style(move |_: &Theme| container::Style { background: dragged.then(|| theme::alpha(p().text, 0.06).into()), ..Default::default() });
        col = col.push(column![slot, body]);
    }
    col.push(slot(line_at == Some(list.len()))).into()
}

/// The line above a row: the accent where a dragged item lands.
fn slot<'a>(on: bool) -> Element<'a, Message> {
    container(Space::new()).width(Length::Fill).height(SLOT_H).style(move |_: &Theme| container::Style { background: on.then(|| p().accent.into()), ..Default::default() }).into()
}

// --- a right click or a held finger on the bar ------------------------------------------------

/// `content` (the bar) that sends `on_hold` when it is right-clicked, or a finger rests on it,
/// where nothing in it takes that itself (a spot between the buttons; a button without a menu
/// of its own).
pub fn held<'a>(content: Element<'a, Message>, on_hold: Message) -> Element<'a, Message> {
    Element::new(Held { content, on_hold })
}

struct Held<'a> {
    content: Element<'a, Message>,
    on_hold: Message,
}

#[derive(Default)]
struct HeldState {
    finger: widgets::Finger,
}

impl Widget<Message, Theme, iced::Renderer> for Held<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<HeldState>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(HeldState::default())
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
    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &iced::Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, viewport: &Rectangle) {
        // The bar's own first: a button that takes the press keeps it.
        self.content.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
        let bounds = layout.bounds();
        let st = tree.state.downcast_mut::<HeldState>();
        let free = !shell.is_event_captured();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) if free && cursor.is_over(bounds) => {
                shell.publish(self.on_hold.clone());
                shell.capture_event();
            }
            // A finger only counts where it went down on nothing of the bar's own.
            Event::Touch(iced::touch::Event::FingerPressed { .. }) if !free => {}
            _ => {
                if let widgets::Touch::Hold(_) = st.finger.track(event, bounds, true, shell) {
                    shell.publish(self.on_hold.clone());
                }
            }
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_lands_where_it_is_let_go() {
        let h = ROW_H + SLOT_H;
        assert_eq!(target(3, 10.0, 10), 3);
        assert_eq!(target(3, h * 0.6, 10), 4);
        assert_eq!(target(3, -2.0 * h, 10), 1);
        assert_eq!(target(3, -50.0 * h, 10), 0);
        assert_eq!(target(3, 50.0 * h, 10), 9);
        assert_eq!(target(0, 100.0, 0), 0);
    }
}
