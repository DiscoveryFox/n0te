//! Lerngruppe (board r4/Aktion4, scene 5): who of a group is there and where, a timer and the
//! tasks for today that all of them share. The timer and the tasks come with the engine's state
//! for a group (core `Study`); a group it says nothing about shows neither.

use iced::widget::{Space, button, column, container, row, text};
use iced::{Alignment, Border, Element, Length, Rectangle, Task as Todo_, Theme};
use n0te_core::friends::{Group, Study, StudyTask as Task, StudyTimer as Timer};

use super::look::{self, Mark, btn, small, strong};
use super::{Msg as F, fm, id};
use crate::app::{App, Message};
use crate::friends_api as api;
use crate::i18n::{tr, trf};
use crate::rows;
use crate::theme::{self, alpha, p};
use crate::ui::{self, Glyph, Kind};

/// Seconds left at `now`.
pub fn left(t: &Timer, now: u64) -> u32 {
    if t.running { (t.until.saturating_sub(now)).div_ceil(1000) as u32 } else { t.left }
}

/// Tasks a group can have (the engine's limit).
const TASKS: usize = 50;

/// What a tap in the study room asks of the engine.
#[derive(Debug, Clone, PartialEq)]
pub enum Do {
    /// Seconds; 0: go on where it was paused.
    Start(u32),
    Pause,
    Reset,
    /// `id` "": a new one.
    Set(Task),
    Delete(String),
}

#[derive(Debug, Clone)]
pub enum Msg {
    Do(String, Do),
    /// The minutes to choose from.
    Minutes(String, Rectangle),
    TaskMenu(String, String, Rectangle),
    /// The field for a new task: open, its text, put away.
    New(Option<String>),
    Add(String),
}

/// The one way to the engine.
fn tell(app: &App, chat: &str, d: Do) -> Todo_<Message> {
    let c = chat.to_string();
    super::call(
        app,
        move || match d {
            Do::Start(s) => api::study_timer(&c, "start", s),
            Do::Pause => api::study_timer(&c, "pause", 0),
            Do::Reset => api::study_timer(&c, "reset", 0),
            Do::Set(t) => api::study_task(&c, &t.id, &t.text, &t.person, t.done).map(drop),
            Do::Delete(t) => api::study_task_delete(&c, &t),
        },
        |()| F::Done,
    )
}

pub fn update(app: &mut App, m: Msg) -> Todo_<Message> {
    match m {
        Msg::Do(c, d) => {
            app.friends.menu = None;
            return tell(app, &c, d);
        }
        Msg::Minutes(c, at) => app.friends.menu = Some((super::Menu::Minutes(c), at)),
        Msg::TaskMenu(c, t, at) => app.friends.menu = Some((super::Menu::Task(c, t), at)),
        Msg::New(t) => {
            let opens = app.friends.new_task.is_none() && t.is_some();
            app.friends.new_task = t.map(|t| t.chars().take(120).collect());
            if opens {
                return iced::widget::operation::focus(id("new-task"));
            }
        }
        Msg::Add(c) => {
            let Some(t) = app.friends.new_task.take().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) else { return Todo_::none() };
            return tell(app, &c, Do::Set(Task { text: t, ..Task::default() }));
        }
    }
    Todo_::none()
}

fn sm(m: Msg) -> Message {
    fm(F::Study(m))
}

pub fn clock(s: u32) -> String {
    format!("{}:{:02}", s / 60, s % 60)
}

pub fn view<'a>(app: &'a App, g: &'a Group, width: f32) -> Element<'a, Message> {
    let f = &app.friends;
    let study = g.study.as_ref();
    let mut col = column![].spacing(14);
    if let Some(s) = study {
        col = col.push(timer(&g.chat, &s.timer, width));
    }
    // A tile for everybody who is there.
    let (here, away): (Vec<_>, Vec<_>) = g.members.iter().filter(|m| !m.waiting).partition(|m| m.online || m.me);
    let cols = if width >= 560.0 { 2 } else { 1 };
    let mut tiles = Vec::new();
    for m in &here {
        let friend = f.friend(&m.person);
        let line = if m.me {
            super::give::page_here(app).map(|p| format!("{}, {}", look::cut(&p.title, 24), p.label)).unwrap_or_else(|| tr("In der Bibliothek").into())
        } else {
            match friend {
                Some(x) if !x.open.is_empty() && !x.place.is_empty() => format!("{}, {}", look::cut(&x.open, 24), x.place),
                Some(x) if !x.open.is_empty() => look::cut(&x.open, 34),
                _ => tr("Zeigt nicht, wo").into(),
            }
        };
        let c = look::colour(m.colour);
        let writes = f.writing(&g.chat).is_some_and(|(n, _)| n == m.name);
        let mut r = row![look::face(&m.name, m.colour, 38.0, Mark::Online(true)), column![strong(if m.me { trf("{} (du)", &[&m.name]) } else { m.name.clone() }, 14.5).color(super::chat::readable(c)), small(if writes { format!("{line} · {}", tr("schreibt")) } else { line })].spacing(2).width(Length::Fill)].spacing(11).align_y(Alignment::Center);
        if let Some((msg, on)) = friend.and_then(|x| super::follow(app, x)) {
            r = r.push(crate::widgets::tip(look::round(Glyph::Eye, Some(msg), on), if on { tr("Nicht mehr folgen") } else { tr("Folgen") }));
        }
        tiles.push(
            container(r)
                .padding(13)
                .width(Length::Fill)
                .style(move |_: &Theme| container::Style { background: Some(p().surface.into()), border: Border { color: alpha(c, 0.75), width: 1.5, radius: theme::s().card.min(16.0).into() }, ..Default::default() })
                .into(),
        );
    }
    let mut it: Vec<Element<'a, Message>> = tiles;
    let mut grid = column![].spacing(10);
    while !it.is_empty() {
        let rest = it.split_off(cols.min(it.len()));
        let n = it.len();
        let mut r = row(it).spacing(10);
        for _ in n..cols {
            r = r.push(Space::new().width(Length::Fill));
        }
        grid = grid.push(r);
        it = rest;
    }
    col = col.push(grid);
    if !away.is_empty() {
        col = col.push(small(trf("Nicht da: {}", &[&away.iter().map(|m| m.name.as_str()).collect::<Vec<_>>().join(", ")])));
    }
    if let Some(s) = study {
        col = col.push(tasks(app, &g.chat, s));
    }
    col = col.push(btn(tr("Zum Gespräch"), Kind::Secondary, Some(F::Show(super::View::Chat(g.chat.clone())))));
    col.into()
}

fn timer<'a>(chat: &str, t: &Timer, width: f32) -> Element<'a, Message> {
    let left = left(t, super::now_ms());
    let over = t.total > 0 && left == 0;
    let go = |d: Do| fm(F::Study(Msg::Do(chat.to_string(), d)));
    let (label, m) = if t.running && !over { (tr("Pause"), go(Do::Pause)) } else if !over && left > 0 && left < t.total { (tr("Weiter"), go(Do::Start(0))) } else { (tr("Start"), go(Do::Start(if t.total == 0 { 25 * 60 } else { t.total }))) };
    let c = chat.to_string();
    let shown = if t.total == 0 { 25 * 60 } else { left };
    let time = crate::widgets::anchored(theme::heading(&clock(shown), 34.0), move |at| sm(Msg::Minutes(c.clone(), at)));
    let mut r = row![ui::glyph(Glyph::Timer, p().text, 24.0), container(time).id(id("timer"))].spacing(12).align_y(Alignment::Center);
    r = r.push(container(if over { text(tr("Zeit ist um")).size(look::sz(14.0)).font(rows::body_font()).color(look::warn()) } else { text("") }).width(Length::Fill));
    // (The engine takes the timer away, for everybody.)
    if t.total > 0 && (!t.running || over) && width > 330.0 {
        r = r.push(ui::btn(tr("Timer beenden"), Kind::Quiet).on_press(go(Do::Reset)));
    }
    r = r.push(ui::btn(label, Kind::Primary).on_press(m));
    look::card(r)
}

fn tasks<'a>(app: &'a App, chat: &str, s: &'a Study) -> Element<'a, Message> {
    let mut chips: Vec<Element<'a, Message>> = Vec::new();
    for t in &s.tasks {
        let who = if t.done { String::new() } else if t.person.is_empty() { format!(" · {}", tr("frei")) } else { format!(" · {}", t.name) };
        let mut r = row![].spacing(6).align_y(Alignment::Center);
        if t.done {
            r = r.push(ui::glyph(Glyph::Check, look::green(), 15.0));
        }
        r = r.push(text(format!("{}{who}", look::cut(&t.text, 44))).size(look::sz(13.5)).font(rows::body_font()).color(if t.done { look::muted() } else { p().text }));
        let (c, i) = (chat.to_string(), t.id.clone());
        let chip = container(r).padding([8, 13]).style(|_: &Theme| container::Style { background: Some(p().surface_2.into()), border: Border { radius: theme::s().button.min(17.0).into(), ..Default::default() }, ..Default::default() });
        chips.push(crate::widgets::anchored(chip, move |at| sm(Msg::TaskMenu(c.clone(), i.clone(), at))).into());
    }
    let mut col = column![strong(tr("Aufgaben für heute"), 15.0)].spacing(10);
    match &app.friends.new_task {
        Some(t) => {
            let c = chat.to_string();
            let field = ui::field(tr("Was ist zu tun?"), t).id(id("new-task")).on_input(|t| sm(Msg::New(Some(t)))).on_submit(sm(Msg::Add(c.clone())));
            col = col.push(row(chips).spacing(8).wrap().vertical_spacing(8));
            col = col.push(row![field, ui::btn(tr("Dazu"), Kind::Primary).on_press(sm(Msg::Add(c))), look::round(Glyph::Close, Some(sm(Msg::New(None))), false)].spacing(8).align_y(Alignment::Center));
        }
        None => {
            if s.tasks.len() < TASKS {
                chips.push(button(text(tr("+ Aufgabe")).size(look::sz(13.5)).font(rows::body_font()).color(p().text)).padding([8, 13]).on_press(sm(Msg::New(Some(String::new())))).style(|_, _| button::Style { border: Border { color: alpha(p().text, 0.4), width: 1.0, radius: theme::s().button.min(17.0).into() }, text_color: p().text, ..Default::default() }).into());
            }
            col = col.push(row(chips).spacing(8).wrap().vertical_spacing(8));
        }
    }
    look::card(col)
}

pub fn minutes_menu<'a>(chat: &str) -> Element<'a, Message> {
    let items = [5u32, 15, 25, 45, 60].into_iter().map(|m| ui::item(Glyph::Timer, &trf("{} Minuten", &[&m]), None, sm(Msg::Do(chat.into(), Do::Start(m * 60))))).collect();
    ui::compact(items)
}

pub fn task_menu<'a>(app: &'a App, chat: &str, t: &str) -> Element<'a, Message> {
    let Some(t) = app.friends.group(chat).and_then(|g| g.study.as_ref()).and_then(|s| s.tasks.iter().find(|x| x.id == t)) else { return Space::new().into() };
    let me = app.friends.o.as_ref().map(|o| (o.me.person.clone(), o.me.name.clone())).unwrap_or_default();
    let set = |t: Task| sm(Msg::Do(chat.into(), Do::Set(t)));
    let mut items: Vec<Element<'a, Message>> = Vec::new();
    if t.done && !t.done_by.is_empty() {
        items.push(container(small(trf("Erledigt: {}", &[&t.done_by]))).padding([4, 16]).into());
    }
    if !t.done && t.person != me.0 {
        items.push(ui::item(Glyph::Hand, tr("Ich mache das"), None, set(Task { person: me.0.clone(), name: me.1, ..t.clone() })));
    }
    if !t.done && t.person == me.0 {
        items.push(ui::item(Glyph::Hand, tr("Doch nicht ich"), None, set(Task { person: String::new(), name: String::new(), ..t.clone() })));
    }
    items.push(if t.done { ui::item(Glyph::Undo, tr("Wieder offen"), None, set(Task { done: false, ..t.clone() })) } else { ui::item(Glyph::Check, tr("Erledigt"), None, set(Task { done: true, ..t.clone() })) });
    items.push(ui::item_danger(Glyph::Trash, &theme::word("delete"), sm(Msg::Do(chat.into(), Do::Delete(t.id.clone())))));
    ui::compact(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_timer_counts_down_only_while_it_runs() {
        let t = Timer { running: true, until: 100_000, total: 1500, ..Timer::default() };
        assert_eq!((left(&t, 40_000), left(&t, 100_001)), (60, 0));
        let t = Timer { left: 90, total: 1500, ..Timer::default() };
        assert_eq!(left(&t, 1), 90);
        assert_eq!(clock(1499), "24:59");
    }
}
