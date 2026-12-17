//! The laser pointer's look, as on Android: colour, size and trail, with a preview. In the
//! laser menu (n0te Tablet: the laser clicked again or right-clicked; [`menu`] also suits the
//! presenting cluster) and as a card in the settings (both modes: n0te Laptop points with the
//! mouse). The choices are the same on every device (core `laser`); the others see the pointer
//! so (older versions: red).

use iced::widget::{Space, button, canvas, column, container, row, text};
use iced::{Alignment, Border, Color, Element, Length, Point, Rectangle, Renderer, Theme, mouse};
use n0te_core::laser::{self, Pointer, Trail};

use crate::app::{App, Message, Screen};
use crate::i18n::tr;
use crate::pages::argb;
use crate::theme::{self, p};
use crate::ui;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Msg {
    Colour(u32),
    /// Times the standard size.
    Size(f32),
    Trail(Trail),
}

fn msg(m: Msg) -> Message {
    Message::Laser(m)
}

/// A control of the laser's look ("colour-0" … "colour-5", "size-0" … "size-2", "trail-dot",
/// "trail-short", …): tests find them by it.
pub fn id(name: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-laser-{name}"))
}

/// A choice made: kept, and this app's pointer looks so at once (also while it points).
pub fn update(app: &mut App, m: Msg) {
    let l = app.settings.laser;
    app.settings.laser = match m {
        Msg::Colour(c) => Pointer::new(c, l.size, l.trail),
        Msg::Size(s) => Pointer::new(l.colour, s, l.trail),
        Msg::Trail(t) => Pointer { trail: t, ..l },
    };
    if let Screen::Notebook(s) = &app.screen {
        for o in &s.panes {
            o.pages.own_laser.borrow_mut().look = app.settings.laser;
        }
    }
    if app.persist_settings {
        app.settings.save();
    }
}

pub fn trail_label(t: Trail) -> &'static str {
    match t {
        Trail::Dot => tr("Nur Punkt"),
        Trail::Short => tr("Kurz"),
        Trail::Long => tr("Lang"),
        Trail::Keep => tr("Ganzer Weg"),
        Trail::Hover => tr("Solange der Stift da ist"),
        Trail::Hold => tr("Bis Taste"),
    }
}

/// What a trail that stays does, said under the choices.
pub fn trail_note(t: Trail) -> Option<&'static str> {
    match t {
        Trail::Hover => Some(tr("Alles Gezeigte bleibt, solange der Stift am Bildschirm ist, und verblasst, wenn er geht.")),
        Trail::Hold => Some(tr("Alles Gezeigte bleibt, bis du eine Taste, die Stifttaste oder den Laser-Knopf drückst.")),
        _ => None,
    }
}

/// The sizes' names, as [`laser::SIZES`].
pub fn size_label(i: usize) -> &'static str {
    match i {
        0 => tr("Klein"),
        1 => tr("Mittel"),
        _ => tr("Groß"),
    }
}

/// The laser menu (264 px, 0.53.0, as on Android): the preview, then colour, size (segmented)
/// and trail under the menus' section names; no notes.
pub fn menu(app: &App) -> Element<'_, Message> {
    let look = app.settings.laser;
    let mut colours = row![].spacing(4).align_y(Alignment::Center);
    for (i, c) in laser::COLOURS.into_iter().enumerate() {
        colours = colours.push(container(swatch(c, look.colour == c)).id(id(&format!("colour-{i}"))));
    }
    let sizes: Vec<&str> = (0..laser::SIZES.len()).map(size_label).collect();
    let picked = laser::SIZES.iter().position(|s| (look.size - s).abs() < 0.01).unwrap_or(usize::MAX);
    let size_id = |i: usize| id(&format!("size-{i}"));
    let mut trails = row![].spacing(6);
    for t in Trail::ALL {
        trails = trails.push(container(ui::small_choice(trail_label(t), look.trail == t).on_press(msg(Msg::Trail(t)))).id(id(&format!("trail-{}", t.name()))));
    }
    let trails = trails.wrap().vertical_spacing(6);
    ui::compact(vec![
        container(canvas(Preview(look)).width(Length::Fill).height(56)).padding([4, 16]).into(),
        ui::section(tr("Farbe")),
        container(colours).padding([0, 12]).into(),
        ui::section(tr("Größe")),
        ui::seg(&sizes, picked, |i| msg(Msg::Size(laser::SIZES[i.min(laser::SIZES.len() - 1)])), Some(&size_id)),
        ui::section(tr("Spur")),
        container(trails).padding(iced::Padding { top: 2.0, right: 16.0, bottom: 8.0, left: 16.0 }).into(),
    ])
}

/// The preview and the three choices (menu and settings).
pub fn picker<'a>(look: Pointer) -> Element<'a, Message> {
    let mut colours = row![].spacing(4).align_y(Alignment::Center);
    for (i, c) in laser::COLOURS.into_iter().enumerate() {
        colours = colours.push(container(swatch(c, look.colour == c)).id(id(&format!("colour-{i}"))));
    }
    let mut sizes = row![].spacing(6);
    for (i, s) in laser::SIZES.into_iter().enumerate() {
        sizes = sizes.push(container(ui::small_choice(size_label(i), (look.size - s).abs() < 0.01).on_press(msg(Msg::Size(s)))).id(id(&format!("size-{i}"))));
    }
    let trails = iced::widget::row(Trail::ALL.map(|t| -> Element<'a, Message> { container(ui::small_choice(trail_label(t), look.trail == t).on_press(msg(Msg::Trail(t)))).id(id(&format!("trail-{}", t.name()))).into() })).spacing(6).wrap().vertical_spacing(6);
    let label = |t: &str| text(t.to_string()).size(12).color(p().muted);
    let mut c = column![canvas(Preview(look)).width(Length::Fill).height(56), label(tr("Farbe")), colours, label(tr("Größe")), sizes, label(tr("Spur")), trails].spacing(6).width(Length::Fill);
    if let Some(n) = trail_note(look.trail) {
        c = c.push(label(n));
    }
    c.into()
}

/// A colour to pick: a dot with a thin ring (white shows on a light menu too), bigger and
/// ringed in the text colour when chosen.
fn swatch<'a>(c: u32, on: bool) -> Element<'a, Message> {
    let d = if on { 24.0 } else { 20.0 };
    let dot = container(Space::new()).width(d).height(d).style(move |_: &Theme| container::Style {
        background: Some(argb(c).into()),
        border: Border { color: if on { p().text } else { p().border }, width: if on { 2.0 } else { 1.0 }, radius: (d / 2.0).into() },
        ..Default::default()
    });
    button(container(dot).center(32)).padding(0).width(32).height(32).on_press(msg(Msg::Colour(c))).style(|_, _| button::Style { border: Border { radius: 16.0.into(), ..Default::default() }, ..Default::default() }).into()
}

/// The look on a dark strip (as on a slide): a wave with the pen down at its end.
struct Preview(Pointer);

impl canvas::Program<Message> for Preview {
    type State = ();

    fn draw(&self, _state: &(), renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill(&canvas::Path::rounded_rectangle(Point::ORIGIN, bounds.size(), theme::s().button.min(10.0).into()), Color::from_rgb8(0x1C, 0x1C, 0x1E));
        let look = laser::preview(&self.0, bounds.width, bounds.height);
        let base = argb(self.0.colour);
        let quad = |frame: &mut canvas::Frame, q: &[f32; 9], k: f32| {
            let path = canvas::Path::new(|b| {
                b.move_to(Point::new(q[0], q[1]));
                b.line_to(Point::new(q[2], q[3]));
                b.line_to(Point::new(q[4], q[5]));
                b.line_to(Point::new(q[6], q[7]));
                b.close();
            });
            frame.fill(&path, Color { a: q[8] * k, ..base });
        };
        for q in look.quads(1.0, 3.0) {
            quad(&mut frame, &q, 0.22);
        }
        for q in look.quads(1.0, 1.0) {
            quad(&mut frame, &q, 1.0);
        }
        if let Some((x, y, a)) = look.dot {
            let r = self.0.style().dot;
            for (k, alpha) in [(3.0, 0.16), (1.8, 0.32), (1.0, 1.0)] {
                frame.fill(&canvas::Path::circle(Point::new(x, y), r * k), Color { a: alpha * a, ..base });
            }
            frame.fill(&canvas::Path::circle(Point::new(x, y), r * 0.4), Color { a: 0.9 * a, ..Color::WHITE });
        }
        vec![frame.into_geometry()]
    }
}
