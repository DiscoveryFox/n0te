//! Notes stuck on pages (board r4/Aktion4): a layer of their own over the page, from the
//! conversations, never part of the notebook, so in no PDF and no export.

use iced::widget::image::{self, Handle};
use iced::widget::text_editor::{self, Content};
use iced::widget::{Space, button, column, container, opaque, pin, row, text};
use iced::{Alignment, Border, Color, ContentFit, Element, Length, Point, Rectangle, Shadow, Size, Task, Vector};
use n0te_core::friends::{Message as Note, Part};

use super::chat::{self, NOTE, NOTE_INK};
use super::look::{self, Mark};
use super::{Msg as F, View, fm, id};
use crate::app::{App, Message, Open, Screen};
use crate::friends_api as api;
use crate::i18n::{tr, trf};
use crate::rows;
use crate::theme::{self, alpha};
use crate::ui::{self, Glyph};

#[derive(Debug, Clone)]
pub enum Msg {
    /// Tapped: big with its buttons, or small again.
    Open(Option<String>),
    /// The answers to a note; writing one.
    Answers(String, Vec<Note>),
    Edit(text_editor::Action),
    Send(String, String),
    Sent(String),
    NotSent(String, String),
    Reply(String, String),
    Done(String, String),
    Remove(String, String),
}

fn nm(m: Msg) -> Message {
    fm(F::Note(m))
}

pub fn update(app: &mut App, m: Msg) -> Task<Message> {
    match m {
        Msg::Open(i) => {
            if i.is_some() && i != app.friends.note_open {
                app.friends.note_answers.clear();
                app.friends.note_field = Content::new();
            }
            app.friends.note_open = i;
            let chat = opened(app).map(|n| n.chat.clone());
            return chat.map_or(Task::none(), |c| refresh(app, &c));
        }
        Msg::Answers(i, l) => {
            if app.friends.note_open.as_ref() == Some(&i) {
                app.friends.note_pics.extend(chat::ink_of(&l));
                app.friends.note_answers = l;
            }
        }
        Msg::Edit(a) => app.friends.note_field.perform(a),
        Msg::Send(c, m) => {
            let t = app.friends.note_field.text().trim().to_string();
            if t.is_empty() {
                return Task::none();
            }
            if app.sync.is_none() {
                app.say(tr("n0te verbindet sich noch. Versuch es gleich noch einmal."));
                return Task::none();
            }
            app.friends.note_field = Content::new();
            return Task::perform(api::off(move || (api::send(&c, &[Part::Text { text: t.clone() }], &m), c, t)), |r| match r {
                Some((Ok(_), c, _)) => nm(Msg::Sent(c)),
                Some((Err(e), _, t)) => nm(Msg::NotSent(t, e)),
                None => fm(F::Nothing),
            });
        }
        Msg::Sent(c) => {
            app.friends.notes_due = true;
            let thread = if app.friends.threads.contains_key(&c) { super::load(app, &c) } else { Task::none() };
            return Task::batch([refresh(app, &c), thread, super::reload(app)]);
        }
        Msg::NotSent(t, e) => {
            if app.friends.note_field.text().trim().is_empty() {
                app.friends.note_field = Content::with_text(&t);
            }
            app.say(e);
        }
        Msg::Reply(c, m) => {
            app.friends.note_open = None;
            app.friends.beside = true;
            app.friends.go(View::Chat(c.clone()));
            let load = super::load(app, &c);
            return Task::batch([load, chat::update(app, chat::Msg::Reply(c, m))]);
        }
        Msg::Done(c, m) => {
            app.friends.note_open = None;
            hide(app, &m);
            return chat::update(app, chat::Msg::Done(c, m, true));
        }
        Msg::Remove(c, m) => {
            app.friends.note_open = None;
            hide(app, &m);
            app.friends.notes_due = true;
            return super::call(app, move || api::delete(&c, &m), |()| F::Done);
        }
    }
    Task::none()
}

/// The note that is open.
fn opened(app: &App) -> Option<&Note> {
    let i = app.friends.note_open.as_ref()?;
    app.friends.notes.values().flatten().find(|n| &n.id == i)
}

/// The answers to the opened note again, if it is of conversation `chat`.
pub fn refresh(app: &App, chat: &str) -> Task<Message> {
    let Some(n) = opened(app).filter(|n| n.chat == chat) else { return Task::none() };
    let (c, m) = (n.chat.clone(), n.id.clone());
    super::call(app, move || api::answers(&c, &m).map(|l| (m, l)), |(m, l)| F::Note(Msg::Answers(m, l)))
}

/// Off the page at once (the engine says so a moment later).
fn hide(app: &mut App, m: &str) {
    for l in app.friends.notes.values_mut() {
        l.retain(|n| n.id != m);
    }
}

/// The sheets in view of a pane.
fn in_view(o: &Open) -> impl Iterator<Item = (&str, n0te_core::ink::Rect)> {
    let v = o.camera.view_rect();
    o.pages.pages.iter().filter(move |t| t.placed.rect.intersects(&v)).map(|t| (t.placed.sheet_id.as_str(), t.placed.rect))
}

/// Asks for the notes of the pages in view that aren't known yet, or of all after a change.
pub fn tick(app: &mut App) -> Task<Message> {
    let Screen::Notebook(s) = &app.screen else { return Task::none() };
    if !app.friends.any() || app.friends.notes_loading {
        return Task::none();
    }
    let due = app.friends.notes_due;
    let mut want: Vec<(String, String)> = s.panes.iter().flat_map(|o| in_view(o).map(|(sheet, _)| (o.id.clone(), sheet.to_string()))).filter(|k| due || !app.friends.notes.contains_key(k)).collect();
    want.sort();
    want.dedup();
    if due {
        // (The pages out of view are asked again when they come into it.)
        let keep: std::collections::HashSet<_> = want.iter().cloned().collect();
        app.friends.notes.retain(|k, _| keep.contains(k));
        app.friends.notes_due = false;
    }
    want.truncate(24);
    if want.is_empty() {
        return Task::none();
    }
    app.friends.notes_loading = true;
    Task::perform(api::off(move || want.into_iter().map(|(nb, sheet)| { let l = api::notes(&nb, &sheet); ((nb, sheet), l) }).collect::<Vec<_>>()), |r| fm(F::Notes(r.unwrap_or_default())))
}

/// How big a note is on the screen: small, or opened.
const SMALL: Size = Size::new(188.0, 74.0);

/// An opened note: higher with answers and signs, never more than the view.
fn big(n: &Note, answers: usize, view: Size) -> Size {
    let h = 258.0 + if answers > 0 { 26.0 + 44.0 * answers.min(3) as f32 } else { 0.0 } + if n.signs.is_empty() { 0.0 } else { 28.0 };
    Size::new(300.0f32.min(view.width - 16.0), h.min(view.height - 16.0))
}

/// The notes in a pane, each with where it goes (in the pane).
fn placed<'a>(app: &'a App, o: &'a Open) -> Vec<(&'a Note, Rectangle)> {
    let c = o.camera;
    if c.zoom < 0.12 || c.viewport.width <= 0.0 || !app.friends.any() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (sheet, page) in in_view(o) {
        let Some(l) = app.friends.notes.get(&(o.id.clone(), sheet.to_string())) else { continue };
        let mut loose = 0;
        for n in l.iter().filter(|n| !n.done && !n.deleted) {
            let at = n.parts.iter().find_map(|p| if let Part::Place { at, .. } = p { Some(at.as_slice()) } else { None }).unwrap_or(&[]);
            let (x, y) = match at {
                [x, y, ..] => (*x, *y),
                // The whole sheet: at its top right, one below the other.
                _ => {
                    loose += 1;
                    ((page.width() - 200.0).max(0.0), 24.0 + 90.0 * (loose - 1) as f32)
                }
            };
            let open = app.friends.note_open.as_deref() == Some(n.id.as_str());
            let size = if open { big(n, app.friends.note_answers.len().max(n.answers as usize), c.viewport) } else { SMALL };
            let p = Point::new((page.x0 + x - c.x) * c.zoom, (page.y0 + y - c.y) * c.zoom);
            // An opened one stays inside the view.
            let p = if open { Point::new(p.x.min(c.viewport.width - size.width - 8.0).max(8.0), p.y.min(c.viewport.height - size.height - 8.0).max(8.0)) } else { p };
            out.push((n, Rectangle::new(p, size)));
        }
    }
    out
}

/// Where notes lie in the window: the pen taps them, it doesn't write on them.
pub fn holes(app: &App) -> Vec<Rectangle> {
    let Screen::Notebook(s) = &app.screen else { return Vec::new() };
    s.panes.iter().flat_map(|o| placed(app, o).into_iter().map(|(_, r)| Rectangle::new(Point::new(o.camera.origin.x + r.x, o.camera.origin.y + r.y), r.size()))).collect()
}

fn paper(_: &iced::Theme) -> container::Style {
    container::Style {
        background: Some(NOTE.into()),
        text_color: Some(NOTE_INK),
        border: Border { color: alpha(NOTE_INK, 0.12), width: 1.0, radius: iced::border::Radius::new(4.0).bottom_right(14.0) },
        shadow: Shadow { color: alpha(Color::BLACK, 0.22), offset: Vector::new(0.0, 3.0), blur_radius: 9.0 },
        ..Default::default()
    }
}

/// What a note says: its words, or its handwriting.
fn says<'a>(app: &'a App, n: &'a Note, lines: usize, h: f32) -> Element<'a, Message> {
    let ink = n.parts.iter().enumerate().find_map(|(i, p)| matches!(p, Part::Ink { .. }).then(|| app.friends.note_pics.get(&(n.id.clone(), i))).flatten());
    let words = super::text_of(&n.parts);
    match (ink, words.is_empty()) {
        (Some(k), true) => picture(k, h),
        _ => text(look::cut(&words, lines * 24)).size(look::sz(13.5)).font(rows::body_font()).color(NOTE_INK).into(),
    }
}

fn picture<'a>(k: &Handle, h: f32) -> Element<'a, Message> {
    image::Image::new(k.clone()).height(h).content_fit(ContentFit::Contain).into()
}

pub fn page_layers<'a>(app: &'a App, o: &'a Open) -> Vec<Element<'a, Message>> {
    if o.slides.as_ref().is_some_and(|s| s.present) {
        return Vec::new();
    }
    placed(app, o).into_iter().filter(|(_, r)| r.x < o.camera.viewport.width && r.y < o.camera.viewport.height && r.x + r.width > 0.0 && r.y + r.height > 0.0).map(|(n, r)| pin(opaque(card(app, n, r))).x(r.x).y(r.y).into()).collect()
}

fn card<'a>(app: &'a App, n: &'a Note, r: Rectangle) -> Element<'a, Message> {
    let me = app.friends.o.as_ref().map(|o| &o.me);
    let (name, colour) = if n.mine { (tr("Du"), me.map_or(0, |m| m.colour)) } else { (n.name.as_str(), app.friends.friend(&n.person).map(|f| f.colour).or_else(|| app.friends.group(&n.chat)?.members.iter().find(|m| m.person == n.person).map(|m| m.colour)).unwrap_or(0)) };
    let face = look::face(if n.mine { me.map_or("", |m| m.name.as_str()) } else { &n.name }, colour, 22.0, Mark::None);
    let ask = super::text_of(&n.parts).trim_end().ends_with('?');
    let title = if n.mine { trf("Für {}", &[&app.friends.title(&n.chat)]) } else if ask { trf("{} fragt hier", &[&name]) } else { trf("Zettel von {}", &[&name]) };
    let head = row![face, container(text(title).size(look::sz(12.5)).font(theme::title_font()).color(NOTE_INK).wrapping(text::Wrapping::None)).clip(true).width(Length::Fill)].spacing(7).align_y(Alignment::Center);
    if app.friends.note_open.as_deref() != Some(n.id.as_str()) {
        let head = match n.answers {
            0 => head,
            k => head.push(container(row![ui::glyph(Glyph::Undo, NOTE_INK, 11.0), text(k.to_string()).size(look::sz(11.5)).font(theme::title_font()).color(NOTE_INK)].spacing(3).align_y(Alignment::Center)).padding([1, 6]).style(|_| container::Style { background: Some(alpha(NOTE_INK, 0.12).into()), border: Border { radius: 9.0.into(), ..Default::default() }, ..Default::default() }).id(id(&format!("answers-{}", n.id)))),
        };
        let b = button(column![head, container(says(app, n, 2, 34.0)).height(Length::Fill).clip(true)].spacing(4)).padding([7, 9]).width(Length::Fill).height(Length::Fill).on_press(nm(Msg::Open(Some(n.id.clone())))).style(|_, _| button::Style { text_color: NOTE_INK, ..Default::default() });
        return container(b).width(r.width).height(r.height).style(paper).id(id(&format!("note-{}", n.id))).into();
    }
    let place = n.parts.iter().find_map(|p| if let Part::Place { label, .. } = p { Some(label.as_str()) } else { None }).unwrap_or_default();
    let act = |g: Glyph, l: &'static str, m: Msg| -> Element<'a, Message> {
        button(row![ui::glyph(g, NOTE_INK, 15.0), text(l).size(look::sz(13.0)).font(theme::title_font()).color(NOTE_INK).wrapping(text::Wrapping::None)].spacing(6).align_y(Alignment::Center)).padding([7, 9]).on_press(nm(m)).style(|_, st| button::Style { background: Some(alpha(NOTE_INK, if matches!(st, button::Status::Hovered | button::Status::Pressed) { 0.16 } else { 0.08 }).into()), border: Border { radius: 8.0.into(), ..Default::default() }, text_color: NOTE_INK, ..Default::default() }).into()
    };
    let (c, m) = (n.chat.clone(), n.id.clone());
    let end = if n.mine { act(Glyph::Trash, tr("Entfernen"), Msg::Remove(c.clone(), m.clone())) } else { act(Glyph::Check, tr("Erledigt"), Msg::Done(c.clone(), m.clone())) };
    let close = button(ui::glyph(Glyph::Close, NOTE_INK, 14.0)).padding(5).on_press(nm(Msg::Open(None))).style(theme::ghost);
    let mut said = column![says(app, n, 200, 96.0)].spacing(7).width(Length::Fill);
    let l = &app.friends.note_answers;
    if !l.is_empty() {
        let head = if l.len() == 1 { tr("1 Antwort").to_string() } else { trf("{} Antworten", &[&l.len()]) };
        said = said.push(text(head).size(look::sz(11.5)).font(theme::title_font()).color(alpha(NOTE_INK, 0.65)));
        for a in l {
            let who = if a.mine { tr("Du") } else { a.name.as_str() };
            let what: Element<'a, Message> = if chat::asks(&app.friends, a) { text(trf("{} möchte dir etwas schicken", &[&a.name])).size(look::sz(13.5)).font(rows::body_font()).color(NOTE_INK).into() } else if super::text_of(&a.parts).is_empty() && !matches!(a.parts.as_slice(), [Part::Ink { .. }]) { text(a.line(crate::settings_map::en())).size(look::sz(13.5)).font(rows::body_font()).color(NOTE_INK).into() } else { says(app, a, 200, 60.0) };
            said = said.push(container(column![text(format!("{who} · {}", look::when(a.at, super::now_ms()))).size(look::sz(11.0)).font(theme::title_font()).color(alpha(NOTE_INK, 0.65)), what].spacing(1)).padding([5, 9]).width(Length::Fill).style(|_| container::Style { background: Some(alpha(NOTE_INK, 0.07).into()), border: Border { radius: 8.0.into(), ..Default::default() }, ..Default::default() }));
        }
    }
    let body = iced::widget::scrollable(said).height(Length::Fill).style(theme::scroll_dark);
    let can = !app.friends.note_field.text().trim().is_empty();
    let send = button(container(ui::glyph(Glyph::Send, alpha(NOTE_INK, if can { 1.0 } else { 0.4 }), 17.0)).center(32)).padding(0).on_press_maybe(can.then(|| nm(Msg::Send(c.clone(), m.clone())))).style(theme::ghost);
    let field = chat::field(Some(&app.friends.note_field), id("note-field"), tr("Antwort"), NOTE_INK, |a| nm(Msg::Edit(a)), nm(Msg::Send(c.clone(), m.clone())));
    let field = container(row![container(field).width(Length::Fill), container(send).id(id("note-send"))].align_y(Alignment::Center)).padding([0, 5]).style(|_| container::Style { background: Some(alpha(NOTE_INK, 0.07).into()), border: Border { color: alpha(NOTE_INK, 0.2), width: 1.0, radius: 12.0.into() }, ..Default::default() });
    let mut col = column![
        row![head.width(Length::Fill), close].align_y(Alignment::Center),
        text(format!("{} · {}", if place.is_empty() { String::new() } else { trf("Klebt auf {}", &[&place]) }, look::when(n.at, super::now_ms()))).size(look::sz(11.5)).font(rows::body_font()).color(alpha(NOTE_INK, 0.65)),
        body,
    ]
    .spacing(7);
    if let Some(s) = chat::signs(&c, n, NOTE_INK) {
        col = col.push(s);
    }
    if !n.mine {
        col = col.push(chat::sign_row(&c, n, NOTE_INK));
    }
    col = col.push(field).push(row![act(Glyph::People, tr("Im Gespräch"), Msg::Reply(c, m)), Space::new().width(Length::Fill), end].spacing(6));
    container(col).id(id("note-card")).padding(11).width(r.width).height(r.height).style(paper).into()
}
