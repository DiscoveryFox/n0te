//! Friends inside a notebook without the panel: the round button beside the page's chips, and
//! the small card of a message that just arrived ("Kurznachricht"), which can be answered where
//! it is. Neither shows while presenting: nothing of friends belongs on the slides.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use iced::widget::text::Wrapping;
use iced::widget::{Space, button, canvas, column, container, mouse_area, opaque, row, text};
use iced::{Alignment, Border, Color, Element, Length, Padding, Rectangle, Renderer, Task, Theme, mouse};
use n0te_core::friends::{self as words, Message as Note, Part};

use super::look::{self, Mark, cut, round, small, strong};
use super::{Friends, Msg as F, View, call, chat, fm, id};
use crate::app::{App, Message, Open, Screen};
use crate::friends_api as api;
use crate::i18n::tr;
use crate::rows;
use crate::settings_map::en;
use crate::split::PaneKey;
use crate::theme::{self, alpha, p};
use crate::ui::{self, Glyph, Kind};

/// How long a message stays that nobody touches.
pub const STAYS: Duration = Duration::from_secs(8);
/// The answers that take one tap.
pub const ANSWERS: [&str; 4] = ["Ja", "Nein", "Gleich", "Danke"];
const WIDTH: f32 = 340.0;

/// The message that shows.
pub struct Quick {
    pub chat: String,
    /// "Lea", "Lea in Lerngruppe".
    pub head: String,
    pub text: String,
    pane: PaneKey,
    /// Since when it is there (or the pointer left it).
    pub since: Instant,
    /// Unfolded, to answer.
    pub open: bool,
    /// Answered: it may go again by itself.
    pub answered: bool,
    pub over: bool,
    /// Where it is in the window (the pen taps there).
    area: Rc<Cell<Rectangle>>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// To the conversation in the panel.
    Panel,
    Unfold,
    /// One of [`ANSWERS`].
    Say(&'static str),
    Said(String),
    Send,
    Close,
    Over(bool),
}

fn qm(m: Msg) -> Message {
    fm(F::Quick(m))
}

/// The conversation the round button leads to: the latest that can be written in.
pub fn latest(f: &Friends) -> Option<(String, String, u32, usize)> {
    let all = f.targets();
    let i = f.o.as_ref()?.chats.iter().find_map(|c| all.iter().position(|t| t.0 == c.chat)).unwrap_or(0);
    all.into_iter().nth(i).map(|(chat, name, colour, _, n)| (chat, name, colour, n))
}

/// Whether the button beside the chips shows.
pub fn chip_shows(app: &App) -> bool {
    app.settings.friends_chip && app.friends.any() && !super::beside_shows(app) && !super::presenting(app)
}

/// Whether a message of `chat` is shown as a card now (else the usual line at the bottom).
fn takes(app: &App, chat: &str) -> bool {
    let Screen::Notebook(s) = &app.screen else { return false };
    if app.show_settings || super::presenting(app) || (super::beside_shows(app) && super::covers(app)) {
        return false;
    }
    // What is being written in an unfolded card isn't taken away by another conversation.
    if app.friends.quick.as_ref().is_some_and(|q| q.open && q.chat != chat) {
        return false;
    }
    s.active_pane().text_page.as_ref().is_none_or(|t| t.docked)
}

/// A message arrived whose conversation isn't open. None: it isn't shown here.
pub fn arrived(app: &mut App, chat: &str, head: &str, body: &str) -> Option<Task<Message>> {
    if !takes(app, chat) {
        return None;
    }
    let Screen::Notebook(s) = &app.screen else { return None };
    let pane = s.active_pane().key;
    match &mut app.friends.quick {
        Some(q) if q.chat == chat => {
            (q.head, q.text, q.since) = (head.into(), body.into(), Instant::now());
            if !q.open {
                q.pane = pane;
                return Some(Task::none());
            }
            q.answered = false;
            Some(read(app, chat.into()))
        }
        q => {
            *q = Some(Quick { chat: chat.into(), head: head.into(), text: body.into(), pane, since: Instant::now(), open: false, answered: false, over: false, area: Rc::default() });
            Some(Task::none())
        }
    }
}

fn read(app: &App, chat: String) -> Task<Message> {
    call(app, move || api::read(&chat), |()| F::Done)
}

/// Every second: it goes when its time is over, or where it has no place any more.
pub fn tick(app: &mut App) {
    let Some(q) = &app.friends.quick else { return };
    let writes = q.open && (!q.answered || app.friends.drafts.get(&q.chat).is_some_and(|d| !d.is_empty()));
    let over = q.since.elapsed() >= STAYS && !q.over && !writes;
    let elsewhere = !matches!(app.screen, Screen::Notebook(_)) || super::presenting(app) || super::open_chat(app) == Some(q.chat.as_str());
    if over || elsewhere {
        app.friends.quick = None;
    }
}

pub fn update(app: &mut App, m: Msg) -> Task<Message> {
    let Some(q) = &mut app.friends.quick else { return Task::none() };
    let c = q.chat.clone();
    match m {
        Msg::Panel => return panel(app, &c),
        Msg::Unfold => {
            // (An own message is being changed there: the field belongs to that.)
            if app.friends.drafts.get(&c).is_some_and(|d| d.edit.is_some()) {
                return panel(app, &c);
            }
            q.open = true;
            return Task::batch([super::load(app, &c), read(app, c), iced::widget::operation::focus(id("quick-field"))]);
        }
        Msg::Say(t) => {
            let to = c.clone();
            return Task::batch([call(app, move || api::send(&c, &[Part::Text { text: tr(t).into() }], ""), move |_| F::Quick(Msg::Said(to.clone())))]);
        }
        Msg::Said(to) => {
            if to == c {
                (q.answered, q.since) = (true, Instant::now());
            }
            return Task::batch([super::load(app, &to), super::reload(app)]);
        }
        Msg::Send => {
            if app.sync.is_some() && app.friends.drafts.get(&c).is_some_and(|d| !d.is_empty()) {
                (q.answered, q.since) = (true, Instant::now());
            }
            return chat::update(app, chat::Msg::Send(c));
        }
        Msg::Close => app.friends.quick = None,
        Msg::Over(on) => (q.over, q.since) = (on, Instant::now()),
    }
    Task::none()
}

/// The panel at this conversation.
pub fn panel(app: &mut App, chat: &str) -> Task<Message> {
    app.friends.quick = None;
    app.friends.view = View::Chat(chat.into());
    app.friends.back = vec![View::List];
    super::update(app, F::Beside(true))
}

/// Whether it can be seen in pane `o`. (Under an open menu or dialog it waits.)
fn shows<'a>(app: &'a App, o: &Open) -> Option<&'a Quick> {
    let q = app.friends.quick.as_ref()?;
    let Screen::Notebook(s) = &app.screen else { return None };
    let key = if s.pane(q.pane).is_some() { q.pane } else { s.active };
    let free = !super::presenting(app) && !super::covers_page(app) && app.chrome.menu.is_none() && s.menu.is_none();
    (key == o.key && free && super::open_chat(app) != Some(q.chat.as_str())).then_some(q)
}

/// Where it lies in the window: the pen taps it, it doesn't write there.
pub fn hole(app: &App) -> Option<Rectangle> {
    let Screen::Notebook(s) = &app.screen else { return None };
    let q = s.panes.iter().find_map(|o| shows(app, o))?;
    Some(q.area.get()).filter(|r| r.width > 0.0)
}

/// Remembers where it is drawn.
struct Probe(Rc<Cell<Rectangle>>);

impl canvas::Program<Message> for Probe {
    type State = ();
    fn draw(&self, (): &(), _: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        self.0.set(bounds);
        Vec::new()
    }
}

/// The card over pane `o`, `lift` above its lower edge (over the chips).
pub fn layer<'a>(app: &'a App, o: &'a Open, lift: f32) -> Element<'a, Message> {
    let Some(q) = shows(app, o) else { return Space::new().into() };
    let w = WIDTH.min(o.camera.viewport.width - 24.0).max(200.0);
    let inner = container(if q.open { unfolded(app, q, w) } else { folded(app, q) }).padding(12).width(w).style(ui::menu_style);
    let card = iced::widget::Stack::new().push(inner).push_under(canvas(Probe(q.area.clone())).width(Length::Fill).height(Length::Fill));
    let card = mouse_area(opaque(card)).on_enter(qm(Msg::Over(true))).on_exit(qm(Msg::Over(false)));
    container(container(card).id(id("quick"))).padding(Padding { top: 8.0, right: 12.0, bottom: lift, left: 12.0 }).align_right(Length::Fill).align_bottom(Length::Fill).into()
}

fn face<'a>(app: &'a App, chat: &str) -> Element<'a, Message> {
    let f = &app.friends;
    let (colour, mark) = f.friend_of(chat).map(|x| (x.colour, Mark::Online(x.online))).unwrap_or((0xFF6B7280, Mark::None));
    look::face(&f.title(chat), colour, 34.0, mark)
}

fn close<'a>() -> Element<'a, Message> {
    container(crate::widgets::tip(button(ui::glyph(Glyph::Close, look::muted(), 15.0)).padding(7).on_press(qm(Msg::Close)).style(theme::ghost), tr("Schließen"))).id(id("quick-close")).into()
}

fn folded<'a>(app: &'a App, q: &'a Quick) -> Element<'a, Message> {
    let line = text(cut(&q.text, 88)).size(look::sz(14.0)).font(rows::body_font()).color(p().text).wrapping(Wrapping::WordOrGlyph);
    let lines = container(line).max_height(look::sz(14.0) * 1.3 * 3.0 + 2.0).clip(true);
    let name = container(strong(q.head.as_str(), 14.5).wrapping(Wrapping::None)).clip(true);
    let words = button(row![face(app, &q.chat), column![name, lines].spacing(3).width(Length::Fill)].spacing(11)).padding(0).width(Length::Fill).on_press(qm(Msg::Panel)).style(theme::ghost);
    let answer = container(ui::btn(tr("Antworten"), Kind::Secondary).on_press(qm(Msg::Unfold))).id(id("quick-answer"));
    column![row![container(words).width(Length::Fill).id(id("quick-open")), close()].spacing(4), container(answer).align_right(Length::Fill)].spacing(8).into()
}

fn unfolded<'a>(app: &'a App, q: &'a Quick, w: f32) -> Element<'a, Message> {
    let c = q.chat.as_str();
    let f = &app.friends;
    let name = container(strong(f.title(c), 14.5).wrapping(Wrapping::None)).clip(true).width(Length::Fill);
    let to = button(row![face(app, c), name].spacing(11).align_y(Alignment::Center)).padding(0).width(Length::Fill).on_press(qm(Msg::Panel)).style(theme::ghost);
    let mut col = column![row![container(to).width(Length::Fill).id(id("quick-open")), close()].spacing(4).align_y(Alignment::Center)].spacing(8);
    let list: &[Note] = f.threads.get(c).map_or(&[], |t| &t.list);
    let group = f.group(c).is_some();
    let mut last = column![].spacing(5).width(Length::Fill);
    for m in &list[list.len().saturating_sub(3)..] {
        last = last.push(line(app, m, group, w));
    }
    col = col.push(last);
    let b = ANSWERS.iter().map(|a| container(ui::btn(tr(a), Kind::Secondary).padding([6, 12]).on_press(qm(Msg::Say(a)))).id(id(&format!("quick-{a}"))).into());
    col = col.push(row(b).spacing(6).wrap().vertical_spacing(6));
    let d = f.drafts.get(c);
    // What the conversation's draft holds besides its words goes along: say so.
    if let Some(d) = d.filter(|d| !d.parts.is_empty()) {
        col = col.push(small(d.parts.iter().map(|x| cut(&words::line(std::slice::from_ref(x), false, en()), 28)).collect::<Vec<_>>().join(", ")));
    }
    let c2 = c.to_string();
    let field = chat::field(d.map(|d| &d.text), id("quick-field"), tr("Nachricht"), p().text, move |a| fm(F::Chat(chat::Msg::Edit(c2.clone(), a))), qm(Msg::Send));
    let can = d.is_some_and(|d| !d.is_empty());
    let r = row![container(field).width(Length::Fill), container(round(Glyph::Send, can.then(|| qm(Msg::Send)), true)).id(id("quick-send"))].align_y(Alignment::End);
    col.push(container(r).padding(Padding { top: 4.0, right: 5.0, bottom: 4.0, left: 6.0 }).style(|_| container::Style { background: Some(p().surface_2.into()), border: Border { color: p().border, width: 1.0, radius: theme::s().panel.min(23.0).into() }, ..Default::default() })).into()
}

/// One of the last messages, short.
fn line<'a>(app: &'a App, m: &'a Note, group: bool, w: f32) -> Element<'a, Message> {
    let (fg, bg) = if m.mine { (p().chrome, p().text) } else { (p().text, p().surface_2) };
    let mut words = if chat::asks(&app.friends, m) { crate::i18n::trf("{} möchte dir etwas schicken", &[&m.name]) } else { cut(&m.line(en()), 140) };
    if group && !m.mine {
        words = format!("{}: {words}", m.name);
    }
    let t = text(words).size(look::sz(13.5)).font(rows::body_font()).color(fg).wrapping(Wrapping::WordOrGlyph);
    let b = container(t).padding([6, 11]).max_width(w * 0.8).style(move |_| container::Style { background: Some(bg.into()), border: Border { color: Color::TRANSPARENT, width: 0.0, radius: theme::s().card.clamp(4.0, 14.0).into() }, ..Default::default() });
    let l = container(b).width(Length::Fill);
    if m.mine { l.align_right(Length::Fill).into() } else { l.into() }
}

/// The round button beside the chips: who it was last, and how much is unread there.
pub fn chip<'a>(app: &'a App) -> Element<'a, Message> {
    let Some((chat, name, colour, _)) = latest(&app.friends) else { return Space::new().into() };
    let n = unread_of(app, &chat);
    let mut r = row![look::face(&name, colour, 22.0, Mark::None)].spacing(5).align_y(Alignment::Center);
    if n > 0 {
        r = r.push(look::unread(n));
    }
    let b = button(r).padding([3, if n > 0 { 5 } else { 3 }]).on_press(fm(F::ChipOpen(chat))).style(|_, st| button::Style {
        background: Some(if matches!(st, button::Status::Hovered | button::Status::Pressed) { rows::mix(p().surface, p().text, 0.12) } else { p().surface }.into()),
        border: Border { color: alpha(p().text, 0.0), width: 0.0, radius: 14.0.into() },
        ..Default::default()
    });
    container(look::tip(b, name)).id(id("chip")).into()
}

/// How wide [`chip`] is (px).
pub fn chip_w(app: &App) -> f32 {
    let n = latest(&app.friends).map_or(0, |l| unread_of(app, &l.0));
    if n == 0 { 28.0 } else { 37.0 + 20.0 + 7.0 * (n.min(100).to_string().len() as f32 - 1.0) }
}

fn unread_of(app: &App, chat: &str) -> u32 {
    app.friends.o.as_ref().and_then(|o| o.chats.iter().find(|c| c.chat == chat)).map_or(0, |c| c.unread)
}
