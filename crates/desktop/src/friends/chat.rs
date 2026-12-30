//! A conversation (board r5/Chat5): its messages with where the own ones are, and the composer —
//! text, handwriting on a small sheet, things attached.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use iced::widget::image::{self, Handle};
use iced::widget::text::Wrapping;
use iced::widget::text_editor::{self, Action, Binding, Content};
use iced::widget::{Space, button, canvas, column, container, row, scrollable, stack, text};
use iced::{Alignment, Border, Color, ContentFit, Element, Length, Padding, Point, Rectangle, Renderer, Size, Task, Theme, mouse};
use n0te_core::friends::{self as words, File, FileState, InkStroke, Message as Note, Part};
use n0te_core::ink::{Brush, InkPoint};

use super::look::{self, Mark, btn, cut, round, small, strong};
use super::{Friends, Menu, Msg as F, Sure, Thread, View, call, fm, give, id};
use crate::app::{App, Message, Screen};
use crate::friends_api as api;
use crate::i18n::{tr, trf};
use crate::rows;
use crate::settings_map::en;
use crate::theme::{self, alpha, p};
use crate::ui::{self, Glyph, Kind};

/// What is being written in one conversation.
#[derive(Default)]
pub struct Draft {
    pub text: Content,
    pub parts: Vec<Part>,
    /// The message answered, the own one being changed.
    pub reply: Option<String>,
    pub edit: Option<String>,
    pub ink: Option<Ink>,
}

impl Draft {
    pub fn is_empty(&self) -> bool {
        self.text.text().trim().is_empty() && self.parts.is_empty() && self.ink.as_ref().is_none_or(|i| i.strokes.is_empty())
    }
}

/// This near its end (px) a conversation counts as read to the end.
pub const NEAR: f32 = 80.0;

/// The colours to write with.
const INKS: [u32; 4] = [0xFF1B1B1F, 0xFF2F6FD6, 0xFFD0393E, 0xFF1F9D5B];

/// The sheet handwriting goes on.
#[derive(Default)]
pub struct Ink {
    pub strokes: Vec<(Brush, Vec<InkPoint>)>,
    colour: usize,
    down: Option<Instant>,
    /// Where it is in the window (the pen goes there past iced).
    pub area: Rc<Cell<Rectangle>>,
    picture: Option<Handle>,
}

impl Ink {
    fn start(&mut self, x: f32, y: f32, pressure: f32) {
        self.down = Some(Instant::now());
        let brush = Brush { width: 2.0, thinning: 0.5, color: INKS[self.colour], kind: 0 };
        self.strokes.push((brush, vec![InkPoint { x, y, pressure, t_ms: 0 }]));
    }
    fn go(&mut self, x: f32, y: f32, pressure: f32) {
        let Some(t) = self.down else { return };
        let Some((_, l)) = self.strokes.last_mut() else { return };
        if l.last().is_none_or(|q| (q.x - x).hypot(q.y - y) > 0.4) && l.len() < 4000 {
            l.push(InkPoint { x, y, pressure, t_ms: t.elapsed().as_millis() as u32 });
        }
    }
    fn end(&mut self) {
        self.down = None;
        self.draw();
    }
    fn draw(&mut self) {
        let a = self.area.get();
        self.picture = picture(&self.strokes, a.width, a.height);
    }
    /// What was written, moved to its top left corner.
    fn part(&self) -> Option<Part> {
        let all = || self.strokes.iter().flat_map(|(_, l)| l);
        let (x0, y0) = all().fold((f32::MAX, f32::MAX), |(x, y), q| (x.min(q.x), y.min(q.y)));
        if x0 == f32::MAX {
            return None;
        }
        let (x0, y0) = (x0 - 4.0, y0 - 4.0);
        let (w, h) = all().fold((0.0f32, 0.0f32), |(w, h), q| (w.max(q.x - x0), h.max(q.y - y0)));
        let strokes = self
            .strokes
            .iter()
            .map(|(b, l)| InkStroke { width: b.width, thinning: b.thinning, colour: b.color, kind: b.kind, samples: l.iter().flat_map(|q| [q.x - x0, q.y - y0, q.pressure, q.t_ms as f32]).flat_map(f32::to_le_bytes).collect() })
            .collect();
        Some(Part::Ink { strokes, w, h })
    }
}

/// Ink of `w` × `h` points as a picture, sharp on large screens too.
fn picture(strokes: &[(Brush, Vec<InkPoint>)], w: f32, h: f32) -> Option<Handle> {
    let k = (2.0f32).min(1600.0 / w.max(h).max(1.0));
    crate::inkpic::ink_picture(strokes.iter().map(|(b, l)| (l.as_slice(), b)), w, h, (w * k).ceil() as u32, (h * k).ceil() as u32)
}

/// The strokes of a message.
fn strokes(l: &[InkStroke]) -> Vec<(Brush, Vec<InkPoint>)> {
    l.iter()
        .map(|s| {
            let f: Vec<f32> = s.samples.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).map(|v| if v.is_finite() { v } else { 0.0 }).collect();
            let points = f.as_chunks::<4>().0.iter().map(|q| InkPoint { x: q[0], y: q[1], pressure: q[2], t_ms: q[3].max(0.0) as u32 }).collect();
            (Brush { width: s.width, thinning: s.thinning, color: s.colour, kind: s.kind }, points)
        })
        .collect()
}

/// Pictures of what came, made once.
pub fn draw_pictures(t: &mut Thread) {
    for m in &t.list {
        for (i, part) in m.parts.iter().enumerate() {
            let k = (m.id.clone(), i);
            if t.pics.contains_key(&k) {
                continue;
            }
            let pic = match part {
                Part::Ink { strokes: s, w, h } => picture(&strokes(s), w + 6.0, h + 6.0),
                Part::Place { picture, .. } if !picture.is_empty() => Some(Handle::from_bytes(picture.clone())),
                Part::File { file } if file.what == "picture" && !file.path.is_empty() => Some(Handle::from_path(&file.path)),
                _ => None,
            };
            if let Some(h) = pic {
                t.pics.insert(k, h);
            }
        }
    }
}

/// The handwriting of notes, drawn.
pub fn ink_of(l: &[Note]) -> Vec<((String, usize), Handle)> {
    let one = |m: &Note, i: usize, part: &Part| if let Part::Ink { strokes: s, w, h } = part { picture(&strokes(s), w + 6.0, h + 6.0).map(|h| ((m.id.clone(), i), h)) } else { None };
    l.iter().flat_map(|m| m.parts.iter().enumerate().filter_map(move |(i, part)| one(m, i, part))).collect()
}

#[derive(Debug, Clone)]
pub enum Msg {
    Edit(String, Action),
    Send(String),
    /// It couldn't be sent: back into the composer.
    NotSent(String, Vec<Part>, String, String),
    Sent(String),
    Reply(String, String),
    /// Changing an own message's text.
    Change(String, String),
    /// Neither answering nor changing.
    Plain(String),
    Delete(String, String),
    Copy(String, String),
    /// A part attached is taken out.
    Drop(String, usize),
    Attach(String, Box<Part>),
    Ink(String, bool),
    InkColour(String, usize),
    InkUndo(String),
    InkClear(String),
    Down(String, Point),
    Move(String, Point),
    Up(String),
    File(String),
    Picked(String, Option<PathBuf>),
    /// This page, as a place.
    Page(String),
    Pages(String),
    Cutting(String),
    Whole(String),
    Pen(String),
    Bar(String),
    Design(String),
    Fetch(String, String, String),
    Open(PathBuf),
    /// Into the library: asks where to.
    Take(PathBuf),
    SaveAs(PathBuf, String),
    SaveTo(PathBuf, String, Option<PathBuf>),
    UsePen(String),
    UseBar(String),
    SeeDesign(String),
    Join(String),
    No(String),
    Reveal(String),
    Jump(String, String, Vec<f32>),
    Done(String, String, bool),
    /// A sign under someone else's message; the own one again takes it back.
    Sign(String, String, &'static str),
    NotSigned(String, String),
    /// To a message further up; how far up one is; to the end.
    Quoted(String, String),
    Scrolled(String, f32),
    ToEnd(String),
}

fn cm(m: Msg) -> Message {
    fm(F::Chat(m))
}

fn draft<'a>(app: &'a mut App, chat: &str) -> &'a mut Draft {
    app.friends.drafts.entry(chat.to_string()).or_default()
}

fn note_of<'a>(app: &'a App, chat: &str, m: &str) -> Option<&'a Note> {
    app.friends.threads.get(chat)?.list.iter().find(|n| n.id == m)
}

pub fn update(app: &mut App, m: Msg) -> Task<Message> {
    match m {
        Msg::Edit(c, a) => {
            let writes = a.is_edit();
            draft(app, &c).text.perform(a);
            if writes && app.friends.typing_told.is_none_or(|t| t.elapsed().as_secs() >= 3) {
                app.friends.typing_told = Some(Instant::now());
                let page = give::page_here(app).map(|p| p.label).unwrap_or_default();
                return call(app, move || api::typing(&c, &page).or(Ok(())), |()| F::Nothing);
            }
        }
        Msg::Send(c) => {
            let end = update(app, Msg::ToEnd(c.clone()));
            return Task::batch([send(app, c), end]);
        }
        Msg::Sign(c, m, sign) => {
            app.friends.menu = None;
            let f = &mut app.friends;
            let mut to = None;
            let all = f.threads.get_mut(&c).into_iter().flat_map(|t| &mut t.list).chain(f.notes.values_mut().flatten()).chain(&mut f.note_answers);
            for n in all.filter(|n| n.id == m && !n.mine) {
                to = Some(put_sign(n, sign));
            }
            let Some(to) = to else { return Task::none() };
            f.notes_due = true;
            let chat = c.clone();
            return Task::perform(api::off(move || api::react(&c, &m, to)), move |r| match r {
                Some(Err(e)) => cm(Msg::NotSigned(chat.clone(), e)),
                _ => cm(Msg::Sent(chat.clone())),
            });
        }
        Msg::NotSigned(c, e) => {
            app.say(e);
            app.friends.notes_due = true;
            return super::load(app, &c);
        }
        Msg::Quoted(c, m) => {
            if note_of(app, &c, &m).is_some() {
                app.friends.flash = Some((m.clone(), Instant::now()));
                return crate::sidebar::reveal_from_end(id("messages"), message_id(&m));
            }
        }
        Msg::Scrolled(c, up) => {
            if let Some(t) = app.friends.threads.get_mut(&c) {
                t.up = up;
                if up < NEAR {
                    t.seen = t.list.last().map(|m| m.id.clone());
                }
            }
        }
        Msg::ToEnd(c) => {
            if let Some(t) = app.friends.threads.get_mut(&c) {
                t.up = 0.0;
                t.seen = t.list.last().map(|m| m.id.clone());
            }
            return iced::widget::operation::scroll_to(id("messages"), scrollable::AbsoluteOffset { x: None, y: Some(0.0) });
        }
        Msg::NotSent(c, mut parts, reply, e) => {
            let d = draft(app, &c);
            if d.is_empty() {
                if let Some(i) = parts.iter().position(|p| matches!(p, Part::Text { .. }))
                    && let Part::Text { text } = parts.remove(i)
                {
                    d.text = Content::with_text(&text);
                }
                d.parts = parts;
                d.reply = (!reply.is_empty()).then_some(reply);
            }
            app.say(e);
        }
        Msg::Sent(c) => return Task::batch([super::load(app, &c), super::reload(app)]),
        Msg::Reply(c, m) => {
            app.friends.menu = None;
            let d = draft(app, &c);
            if d.edit.take().is_some() {
                d.text = Content::new();
            }
            d.reply = Some(m);
            return iced::widget::operation::focus(field_id());
        }
        Msg::Change(c, m) => {
            app.friends.menu = None;
            let Some(t) = note_of(app, &c, &m).map(|n| super::text_of(&n.parts)) else { return Task::none() };
            *draft(app, &c) = Draft { text: Content::with_text(&t), edit: Some(m), ..Draft::default() };
            return iced::widget::operation::focus(field_id());
        }
        Msg::Plain(c) => {
            let d = draft(app, &c);
            if d.edit.take().is_some() {
                d.text = Content::new();
            }
            d.reply = None;
        }
        Msg::Delete(c, m) => {
            app.friends.menu = None;
            let chat = c.clone();
            app.say(tr("Gelöscht. Wer es schon gelesen hat, weiß es noch."));
            return call(app, move || api::delete(&c, &m), move |()| F::Chat(Msg::Sent(chat.clone())));
        }
        Msg::Copy(c, m) => {
            app.friends.menu = None;
            let t = note_of(app, &c, &m).map(|n| super::text_of(&n.parts)).unwrap_or_default();
            app.say(tr("Kopiert"));
            return iced::clipboard::write(t);
        }
        Msg::Drop(c, i) => {
            let d = draft(app, &c);
            if i < d.parts.len() {
                d.parts.remove(i);
            }
        }
        Msg::Attach(c, part) => {
            let d = draft(app, &c);
            if d.parts.len() < 8 {
                d.parts.push(*part);
            }
            app.friends.go(View::Chat(c));
        }
        Msg::Ink(c, on) => draft(app, &c).ink = on.then(Ink::default),
        Msg::InkColour(c, i) => {
            if let Some(k) = &mut draft(app, &c).ink {
                k.colour = i.min(INKS.len() - 1);
            }
        }
        Msg::InkUndo(c) => {
            if let Some(k) = &mut draft(app, &c).ink {
                k.strokes.pop();
                k.draw();
            }
        }
        Msg::InkClear(c) => {
            if let Some(k) = &mut draft(app, &c).ink {
                k.strokes.clear();
                k.draw();
            }
        }
        Msg::Down(c, at) => {
            if let Some(k) = &mut draft(app, &c).ink {
                k.start(at.x, at.y, 0.5);
            }
        }
        Msg::Move(c, at) => {
            if let Some(k) = &mut draft(app, &c).ink {
                k.go(at.x, at.y, 0.5);
            }
        }
        Msg::Up(c) => {
            if let Some(k) = &mut draft(app, &c).ink {
                k.end();
            }
        }
        Msg::File(c) => {
            app.friends.menu = None;
            return Task::perform(crate::dialogs::off_thread(|| crate::dialogs::pick_files(tr("Datei schicken"), &[], false).into_iter().next()), move |f| cm(Msg::Picked(c.clone(), f)));
        }
        Msg::Picked(_, None) => {}
        Msg::Picked(c, Some(path)) => {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            let what = match ext.as_str() {
                "pdf" => "pdf",
                "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" => "picture",
                "n0te" => "notebook",
                _ => "file",
            };
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let file = File { name, size, what: what.into(), path: path.to_string_lossy().into_owned(), ..File::default() };
            return update(app, Msg::Attach(c, Box::new(Part::File { file })));
        }
        Msg::Page(c) => {
            app.friends.menu = None;
            return give::this_page(app, None, move |part| F::Chat(Msg::Attach(c.clone(), Box::new(part))));
        }
        Msg::Pages(c) => {
            app.friends.menu = None;
            let t = app.handle(Message::ShareMap(crate::share_map::Msg::Open));
            app.friends.pages_for = app.share_map.is_some().then_some(c);
            return t;
        }
        Msg::Cutting(c) => return give::cutting(app, Some(c)),
        Msg::Whole(c) => {
            app.friends.menu = None;
            return give::whole(app, c);
        }
        Msg::Pen(c) => {
            app.friends.menu = None;
            let json = serde_json::to_string(&crate::bar_editor::pen_in_use(app)).unwrap_or_default();
            return update(app, Msg::Attach(c, Box::new(Part::Pen { json })));
        }
        Msg::Bar(c) => {
            app.friends.menu = None;
            let b = &app.settings.bars;
            let Some(json) = b.share(&b.active).or_else(|| b.bars.first().and_then(|x| b.share(&x.id))) else { return Task::none() };
            return update(app, Msg::Attach(c, Box::new(Part::Bar { json })));
        }
        Msg::Design(c) => {
            app.friends.menu = None;
            return update(app, Msg::Attach(c, Box::new(Part::Design { json: p().json.clone() })));
        }
        Msg::Fetch(c, m, hash) => {
            let chat = c.clone();
            return call(app, move || api::fetch(&c, &m, &hash), move |()| F::Chat(Msg::Sent(chat.clone())));
        }
        Msg::Open(path) => {
            if let Err(e) = n0te_platform::open_path(&path) {
                app.say(trf("Ging nicht: {}", &[&e]));
            }
        }
        Msg::Take(path) => {
            let back = if matches!(app.screen, Screen::Library) { Task::none() } else { app.handle(Message::Back) };
            return Task::batch([back, app.handle(Message::FileDropped(path))]);
        }
        Msg::SaveAs(path, name) => {
            if cfg!(target_os = "ios") {
                let dir = app.export_dir.clone();
                return update(app, Msg::SaveTo(path, name, Some(dir)));
            }
            let start = app.export_dir.clone();
            return Task::perform(crate::dialogs::off_thread(move || crate::dialogs::pick_folder(tr("Sichern unter …"), Some(&start))), move |d| cm(Msg::SaveTo(path.clone(), name.clone(), d)));
        }
        Msg::SaveTo(_, _, None) => {}
        Msg::SaveTo(from, name, Some(dir)) => {
            let to = free_name(&dir, &name);
            match std::fs::create_dir_all(&dir).and_then(|_| std::fs::copy(&from, &to)) {
                Ok(_) => {
                    app.say(trf("Gesichert: {}", &[&crate::app::shown_path(&to)]));
                    app.last_export = Some(if cfg!(target_os = "ios") { to } else { dir });
                }
                Err(e) => app.say(trf("Speichern fehlgeschlagen: {}", &[&e])),
            }
        }
        Msg::UsePen(json) => use_pen(app, &json),
        Msg::UseBar(json) => {
            let full = app.settings.bars.bars.len() >= n0te_core::bars::MAX_BARS;
            // (The one in use stays: a gift doesn't change the bar in the middle of writing.)
            let active = app.settings.bars.active.clone();
            let new = app.settings.bars.import(&json);
            app.settings.bars.active = active;
            app.keep_bars();
            app.say(match new {
                Some(_) => tr("Die Leiste ist in deiner Sammlung"),
                None if full => tr("Mehr als acht Leisten gehen nicht"),
                None => tr("Das ist keine Leiste von n0te"),
            });
        }
        Msg::SeeDesign(json) => return app.handle(Message::DesignText(Some(json))),
        Msg::Join(link) => {
            app.joining = Some(link);
            app.join_pin = None;
            return app.handle(Message::Join);
        }
        Msg::No(m) => {
            app.friends.declined.insert(m);
        }
        Msg::Reveal(m) => {
            app.friends.revealed.insert(m);
        }
        Msg::Jump(nb, sheet, at) => return super::jump(app, &nb, &sheet, at),
        Msg::Done(c, m, on) => {
            app.friends.notes_due = true;
            let chat = c.clone();
            return call(app, move || api::done(&c, &m, on), move |()| F::Chat(Msg::Sent(chat.clone())));
        }
    }
    Task::none()
}

/// The own sign on `m` is `sign` now, or none if it was that already. What the engine is told.
fn put_sign(m: &mut Note, sign: &'static str) -> &'static str {
    const ME: &str = "Du";
    let had = m.signs.iter().any(|s| s.mine && s.sign == sign);
    for s in m.signs.iter_mut().filter(|s| s.mine) {
        s.mine = false;
        s.names.retain(|n| n != ME);
    }
    m.signs.retain(|s| !s.names.is_empty());
    if had {
        return "";
    }
    match m.signs.iter_mut().find(|s| s.sign == sign) {
        Some(s) => (s.mine, _) = (true, s.names.push(ME.into())),
        None => m.signs.push(words::Signed { sign: sign.into(), names: vec![ME.into()], mine: true }),
    }
    sign
}

fn message_id(m: &str) -> iced::widget::Id {
    id(&format!("msg-{m}"))
}

/// Where a file from a friend goes in `dir`: its name without anything that leads elsewhere, a
/// number after it when there is one already.
fn free_name(dir: &std::path::Path, name: &str) -> PathBuf {
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    let ext: String = ext.chars().filter(|c| c.is_alphanumeric()).take(16).collect();
    if ext.is_empty() {
        return crate::app::free_path(dir, name, "bin");
    }
    crate::app::free_path(dir, stem, &ext)
}

/// A pen from a friend, a button of its own in the bar in use.
fn use_pen(app: &mut App, json: &str) {
    let Some(pen) = serde_json::from_str::<n0te_core::bars::Pen>(json).ok().filter(|p| p.width.is_finite() && (0.1..=60.0).contains(&p.width)) else {
        app.say(tr("Das ist kein Stift von n0te"));
        return;
    };
    let b = &mut app.settings.bars;
    let at = b.bars.iter().position(|x| x.id == b.active).unwrap_or(0);
    let Some(def) = b.bars.get_mut(at) else { return };
    if !def.buttons.iter().any(|x| x.pen.as_ref() == Some(&pen)) {
        let mut new = n0te_core::bars::Button::new(def.new_id("pen"), "pen");
        new.pen = Some(pen);
        // After the last pen there is, so that pens stay together.
        let k = def.buttons.iter().rposition(|x| x.kind == "pen").map_or(def.buttons.len(), |i| i + 1);
        new.lower = k.checked_sub(1).is_some_and(|i| def.buttons[i].lower);
        def.buttons.insert(k, new);
        app.keep_bars();
    }
    app.say(tr("Der Stift ist in deiner Leiste"));
}

/// Sends what is in the composer (or changes the message being changed).
fn send(app: &mut App, c: String) -> Task<Message> {
    if app.sync.is_none() {
        app.say(tr("n0te verbindet sich noch. Versuch es gleich noch einmal."));
        return Task::none();
    }
    let d = draft(app, &c);
    if d.is_empty() {
        return Task::none();
    }
    let d = std::mem::take(d);
    let text = d.text.text().trim_end().to_string();
    app.friends.typing_told = None;
    let chat = c.clone();
    if let Some(m) = d.edit {
        // What else the message holds stays in it.
        let mut parts: Vec<Part> = note_of(app, &c, &m).map(|n| n.parts.iter().filter(|p| !matches!(p, Part::Text { .. })).cloned().collect()).unwrap_or_default();
        if !text.trim().is_empty() {
            parts.push(Part::Text { text });
        }
        return call(app, move || api::edit(&c, &m, &parts), move |()| F::Chat(Msg::Sent(chat.clone())));
    }
    let mut parts = d.parts;
    parts.extend(d.ink.as_ref().and_then(Ink::part));
    if !text.trim().is_empty() {
        parts.push(Part::Text { text });
    }
    let reply = d.reply.unwrap_or_default();
    Task::perform(
        api::off(move || {
            let r = api::send(&c, &parts, &reply);
            if r.is_ok() {
                give::handed_over(&parts);
            }
            (r, parts, reply)
        }),
        move |r| match r {
            Some((Ok(_), ..)) => cm(Msg::Sent(chat.clone())),
            Some((Err(e), parts, reply)) => cm(Msg::NotSent(chat.clone(), parts, reply, e)),
            None => fm(F::Nothing),
        },
    )
}

/// The composer's sheet, where the pen writes past iced (its place in the window).
pub fn ink_area(app: &App) -> Option<Rectangle> {
    let c = super::open_chat(app)?;
    if super::covers_page(app) {
        return None;
    }
    let a = app.friends.drafts.get(c)?.ink.as_ref()?.area.get();
    (a.width > 1.0).then_some(a)
}

/// The pen on the composer's sheet. None: it isn't there.
pub fn pen(app: &mut App, e: &crate::tablet::pen::PenEvent) -> Option<Task<Message>> {
    use crate::tablet::pen::Phase as P;
    let c = super::open_chat(app)?.to_string();
    let k = app.friends.drafts.get_mut(&c)?.ink.as_mut()?;
    let a = k.area.get();
    match e.phase {
        P::Down => {
            let s = e.last().filter(|s| a.contains(Point::new(s.x, s.y)))?;
            k.start(s.x - a.x, s.y - a.y, s.pressure);
        }
        P::Move | P::Up if k.down.is_some() => {
            for s in &e.samples {
                k.go((s.x - a.x).clamp(0.0, a.width), (s.y - a.y).clamp(0.0, a.height), s.pressure);
            }
            if e.phase == P::Up {
                k.end();
            }
        }
        P::Cancel if k.down.is_some() => {
            k.strokes.pop();
            k.end();
        }
        _ => return None,
    }
    Some(Task::none())
}

pub fn field_id() -> iced::widget::Id {
    id("message")
}

// --- the view -----------------------------------------------------------------------------------

/// The conversation `chat`, `width` wide.
pub fn view<'a>(app: &'a App, chat: &'a str, width: f32, back: bool) -> Element<'a, Message> {
    let f = &app.friends;
    let t = f.threads.get(chat);
    let list: &[Note] = t.map_or(&[], |t| &t.list);
    let now = super::now_ms();
    let mut col = column![].spacing(4).width(Length::Fill);
    if let Some(t) = t.filter(|t| t.loaded) {
        if t.all {
            let words = if f.group(chat).is_some() { tr("Nur ihr könnt das lesen. Wer ein entsperrtes Gerät von euch hat, kann es auch.") } else { tr("Nur ihr könnt das lesen. Wer dein entsperrtes Gerät hat, kann es auch.") };
            col = col.push(container(small(words).align_x(iced::alignment::Horizontal::Center).width(Length::Fill)).padding([10, 24]));
        } else {
            col = col.push(container(btn(tr("Frühere zeigen"), Kind::Quiet, Some(F::Earlier(chat.into())))).center_x(Length::Fill));
        }
    }
    let last_mine = list.iter().rposition(|m| m.mine && !m.deleted);
    for (i, m) in list.iter().enumerate() {
        let before = i.checked_sub(1).map(|j| &list[j]);
        let new_day = before.is_none_or(|b| !look::same_day(b.at, m.at));
        if new_day {
            col = col.push(container(small(look::day(m.at, now))).center_x(Length::Fill).padding(Padding { top: 12.0, bottom: 4.0, ..Padding::ZERO }));
        }
        let run = |a: &Note, b: &Note| a.person == b.person && b.at.saturating_sub(a.at) < 600_000;
        let first = new_day || before.is_none_or(|b| !run(b, m));
        if t.is_some_and(|t| t.new_from.as_deref() == Some(m.id.as_str())) {
            let hair = || container(Space::new()).height(1).width(Length::Fill).style(|_| container::Style { background: Some(alpha(p().accent, 0.6).into()), ..Default::default() });
            col = col.push(container(row![hair(), text(crate::i18n::trc("unread", "Neu")).size(look::sz(12.0)).font(theme::title_font()).color(p().accent), hair()].spacing(10).align_y(Alignment::Center)).padding([8, 0]).id(id("new-from")));
        }
        let last = list.get(i + 1).is_none_or(|n| !run(m, n));
        col = col.push(message(app, t, chat, m, width, first, last, Some(i) == last_mine));
    }
    if let Some((who, _)) = f.writing(chat) {
        col = col.push(container(small(trf("{} schreibt gerade …", &[&who]))).padding([6, 4]));
    }
    let body = scrollable(container(col).padding(Padding { top: 8.0, right: 16.0, bottom: 10.0, left: 16.0 })).anchor_bottom().width(Length::Fill).height(Length::Fill).style(theme::scroll_dark).id(id("messages"));
    let c = chat.to_string();
    let body = body.on_scroll(move |v| cm(Msg::Scrolled(c.clone(), v.absolute_offset().y)));
    // Reading further up: the way back, and how much came meanwhile.
    let end: Element<'a, Message> = match t.filter(|t| t.up >= 2.0 * NEAR) {
        Some(t) => {
            let from = t.seen.as_ref().and_then(|s| t.list.iter().position(|m| &m.id == s)).map_or(t.list.len(), |i| i + 1);
            let n = t.list[from..].iter().filter(|m| !m.mine && !m.deleted).count() as u32;
            let b = button(container(ui::glyph(Glyph::ChevronDown, p().text, 20.0)).center(38)).padding(0).width(38).height(38).on_press(cm(Msg::ToEnd(chat.into()))).style(|_, _| button::Style { background: Some(p().surface_2.into()), border: Border { color: p().border, width: 1.0, radius: 19.0.into() }, ..Default::default() });
            let mut r = row![].spacing(6).align_y(Alignment::Center);
            if n > 0 {
                r = r.push(look::unread(n));
            }
            r = r.push(container(crate::widgets::tip(b, tr("Zum Ende"))).id(id("to-end")));
            container(r).padding(12).align_right(Length::Fill).align_bottom(Length::Fill).into()
        }
        None => Space::new().into(),
    };
    let body = stack![body, end].width(Length::Fill).height(Length::Fill);
    column![head(app, chat, back), container(Space::new()).height(1).width(Length::Fill).style(theme::hairline), doubt(f, chat), body, foot(app, chat, width)].width(Length::Fill).height(Length::Fill).into()
}

/// Who it is, what they are doing, "Folgen" and "···".
fn head<'a>(app: &'a App, chat: &'a str, back: bool) -> Element<'a, Message> {
    let f = &app.friends;
    let now = super::now_ms();
    let title = f.title(chat);
    let writing = f.writing(chat).map(|(n, page)| {
        let who = if f.group(chat).is_some() { format!("{n} ") } else { String::new() };
        who + &if page.is_empty() { tr("schreibt gerade …").to_string() } else { trf("schreibt gerade auf {}", &[&page]) }
    });
    let mut r = row![].spacing(8).align_y(Alignment::Center);
    // (Beside the list there is nothing to go back to.)
    if back {
        r = r.push(container(round(Glyph::Back, Some(fm(F::Show(View::List))), false)).id(id("to-list")));
    }
    let mut follow = None;
    let (pic, line, about) = if let Some(x) = f.friend_of(chat) {
        follow = super::follow(app, x);
        (look::face(&x.name, x.colour, 40.0, Mark::Online(x.online)), look::state(x, now), View::Person(x.person.clone()))
    } else if let Some(g) = f.group(chat) {
        let on = g.members.iter().filter(|m| m.online || m.me).count();
        (look::face(&g.name, 0xFF6B7280, 40.0, Mark::Count(super::joined(g))), trf("{} Personen, {} online", &[&super::joined(g), &on]), View::Group(g.chat.clone()))
    } else {
        (look::face(&title, 0, 40.0, Mark::None), if f.former(chat) { tr("Kein Freund mehr").into() } else { String::new() }, View::List)
    };
    let names = column![
        container(strong(title, 15.5).wrapping(Wrapping::None)).clip(true).width(Length::Fill),
        container(small(writing.unwrap_or(line)).wrapping(Wrapping::None)).clip(true).width(Length::Fill)
    ]
    .spacing(2)
    .width(Length::Fill);
    let who = button(row![pic, names].spacing(10).align_y(Alignment::Center)).padding(0).width(Length::Fill).on_press(fm(F::Show(about))).style(theme::ghost);
    r = r.push(container(who).width(Length::Fill).id(id("about")));
    if let Some((m, on)) = follow {
        let eye = button(container(ui::glyph(Glyph::Eye, if on { p().on_accent } else { p().text }, 19.0)).center(38)).padding(0).width(38).height(38).on_press(m).style(move |_, _| button::Style { background: on.then(|| p().accent.into()), border: Border { radius: 19.0.into(), ..Default::default() }, ..Default::default() });
        r = r.push(crate::widgets::tip(eye, if on { tr("Nicht mehr folgen") } else { tr("Folgen") }));
    }
    let c = chat.to_string();
    r = r.push(container(more(move |at| fm(F::Menu(Menu::Chat(c.clone()), at)))).id(id("chat-more")));
    if super::beside_shows(app) {
        r = r.push(container(round(Glyph::Close, Some(fm(F::Beside(false))), false)).id(id("close")));
    }
    container(r).padding([9, 12]).width(Length::Fill).into()
}

/// "···": opens a menu at its place.
pub fn more<'a>(open: impl Fn(Rectangle) -> Message + 'a) -> Element<'a, Message> {
    crate::widgets::anchored(container(ui::glyph(Glyph::More, p().text, 20.0)).center(38), open).into()
}

/// It is unclear whose devices are whose: said on top, with what to do.
fn doubt<'a>(f: &'a Friends, chat: &str) -> Element<'a, Message> {
    let Some(x) = f.friend_of(chat) else { return Space::new().into() };
    let Some(w) = doubt_of(x).and_then(|d| words::doubt(d, &x.name, "", en())) else { return Space::new().into() };
    container(look::notice(&w, vec![btn(tr("Wörter vergleichen"), Kind::Primary, Some(F::Show(View::Again(x.person.clone()))))], true)).padding([10, 14]).into()
}

pub fn doubt_of(f: &words::Friend) -> Option<&'static str> {
    if f.in_doubt {
        Some("in_doubt")
    } else if f.doubts_us {
        Some("doubts_us")
    } else {
        f.odd.then_some("odd")
    }
}

/// Things from someone who has to ask first.
pub fn asks(f: &Friends, m: &Note) -> bool {
    !m.mine && !f.revealed.contains(&m.id) && f.friend(&m.person).is_some_and(|x| !x.rules.send) && m.parts.iter().any(|p| !matches!(p, Part::Text { .. } | Part::Ink { .. } | Part::Place { .. }))
}

/// The signs under a message: what, how many, and by whom. A click on one joins in, or takes the
/// own one back.
pub fn signs<'a>(chat: &str, m: &Note, ink: Color) -> Option<Element<'a, Message>> {
    let known = m.signs.iter().filter_map(|s| Some((s, words::SIGNS.iter().find(|x| x.0 == s.sign)?)));
    let l: Vec<Element<'a, Message>> = known
        .map(|(s, x)| {
            let (fg, bg) = if s.mine { (p().on_accent, p().accent) } else { (ink, alpha(ink, 0.12)) };
            let r = row![ui::glyph(x.3, fg, 14.0), text(s.names.len().to_string()).size(look::sz(12.0)).font(theme::title_font()).color(fg)].spacing(4).align_y(Alignment::Center);
            let b = button(r).padding([3, 8]).on_press_maybe((!m.mine).then(|| cm(Msg::Sign(chat.into(), m.id.clone(), x.0)))).style(move |_, _| button::Style { background: Some(bg.into()), border: Border { radius: 12.0.into(), ..Default::default() }, ..Default::default() });
            let who = s.names.iter().map(|n| if n == "Du" { tr("Du") } else { n.as_str() }).collect::<Vec<_>>().join(", ");
            container(look::tip(b, format!("{}: {who}", if en() { x.2 } else { x.1 }))).id(id(&format!("signed-{}-{}", s.sign, m.id))).into()
        })
        .collect();
    (!l.is_empty()).then(|| row(l).spacing(5).wrap().vertical_spacing(4).into())
}

/// The five signs to choose from.
pub fn sign_row<'a>(chat: &str, m: &Note, ink: Color) -> Element<'a, Message> {
    let mine = m.signs.iter().find(|s| s.mine).map(|s| s.sign.clone());
    let l = words::SIGNS.iter().map(|x| {
        let on = mine.as_deref() == Some(x.0);
        let fg = if on { p().on_accent } else { ink };
        let b = button(container(ui::glyph(x.3, fg, 19.0)).center(36)).padding(0).width(36).height(36).on_press(cm(Msg::Sign(chat.into(), m.id.clone(), x.0))).style(move |_, st| button::Style {
            background: if on { Some(p().accent.into()) } else { matches!(st, button::Status::Hovered | button::Status::Pressed).then(|| alpha(ink, 0.12).into()) },
            border: Border { radius: 18.0.into(), ..Default::default() },
            ..Default::default()
        });
        container(look::tip(b, if en() { x.2 } else { x.1 }.to_string())).id(id(&format!("sign-{}", x.0))).into()
    });
    row(l).spacing(5).into()
}

/// One message with its name, time and state.
#[allow(clippy::too_many_arguments)]
fn message<'a>(app: &'a App, t: Option<&'a Thread>, chat: &'a str, m: &'a Note, width: f32, first: bool, last: bool, last_mine: bool) -> Element<'a, Message> {
    let f = &app.friends;
    let max = (width * 0.82 - 16.0).clamp(180.0, 520.0);
    let mut col = column![].spacing(3).max_width(max).align_x(if m.mine { Alignment::End } else { Alignment::Start });
    if first
        && !m.mine
        && let Some(g) = f.group(chat)
    {
        let c = g.members.iter().find(|x| x.person == m.person).map_or(0, |x| x.colour);
        col = col.push(container(text(m.name.as_str()).size(look::sz(12.5)).font(theme::title_font()).color(readable(look::colour(c)))).padding([0, 6]));
    }
    let asks = asks(f, m);
    let inner: Element<'a, Message> = if m.deleted {
        container(text(tr("Gelöscht")).size(look::sz(14.0)).font(rows::body_font()).color(look::muted())).padding([8, 13]).into()
    } else if asks && f.declined.contains(&m.id) {
        container(small(tr("Nicht angesehen"))).padding([8, 13]).into()
    } else if asks {
        let b = row![btn(tr("Nein"), Kind::Quiet, Some(F::Chat(Msg::No(m.id.clone())))), btn(tr("Ansehen"), Kind::Primary, Some(F::Chat(Msg::Reveal(m.id.clone()))))].spacing(8);
        container(column![text(trf("{} möchte dir etwas schicken", &[&m.name])).size(look::sz(14.5)).font(rows::body_font()), b].spacing(10)).padding([10, 13]).into()
    } else {
        bubble(app, t, chat, m, max)
    };
    let (mine, deleted) = (m.mine, m.deleted);
    let flash = f.flash.as_ref().is_some_and(|x| x.0 == m.id);
    let (fg, bg) = if deleted {
        (look::muted(), Color::TRANSPARENT)
    } else if m.note {
        (NOTE_INK, if m.done { alpha(NOTE, 0.5) } else { NOTE })
    } else if mine {
        (p().chrome, p().text)
    } else {
        (p().text, p().surface_2)
    };
    let shown = container(inner).style(move |_| container::Style {
        background: Some(bg.into()),
        text_color: Some(fg),
        border: Border { color: if flash { p().accent } else if deleted { p().border } else { Color::TRANSPARENT }, width: if flash { 2.0 } else if deleted { 1.0 } else { 0.0 }, radius: corners(mine) },
        ..Default::default()
    });
    let (c, i) = (chat.to_string(), m.id.clone());
    let shown: Element<'a, Message> = if deleted { shown.into() } else { crate::widgets::pointer(shown).on_right(move |at| fm(F::Menu(Menu::Note(c.clone(), i.clone()), Rectangle::new(at, Size::new(1.0, 1.0))))).into() };
    col = col.push(shown);
    if let Some(s) = signs(chat, m, p().text) {
        col = col.push(s);
    }
    if m.note && m.done {
        col = col.push(btn(tr("Wieder zeigen"), Kind::Quiet, Some(F::Chat(Msg::Done(chat.into(), m.id.clone(), false)))));
    }
    // When, and where it is.
    let state = m.sent.as_ref().filter(|s| mine && !deleted && (last_mine || super::waits(s.stage)));
    if last || state.is_some() || m.edited || m.late {
        let mut words = vec![look::clock(m.at)];
        if m.edited && !deleted {
            words.push(tr("bearbeitet").into());
        }
        if m.late {
            words.push(tr("kam später an").into());
        }
        let mut r = row![small(words.join(" · ")).size(look::sz(11.5)).font(rows::body_font())].spacing(5).align_y(Alignment::Center);
        if let Some(s) = state {
            let (c, i) = (chat.to_string(), m.id.clone());
            let tint = if matches!(s.stage, words::Stage::Here | words::Stage::Late) { look::warn() } else { look::muted() };
            let word = crate::widgets::anchored(text(super::stage(s)).size(look::sz(11.5)).font(theme::title_font()).color(tint), move |at| fm(F::Menu(Menu::Sent(c.clone(), i.clone()), at)));
            r = r.push(small("·").size(look::sz(11.5)).font(rows::body_font())).push(word);
        }
        col = col.push(container(r).padding(Padding { top: 1.0, right: 6.0, bottom: 4.0, left: 6.0 }));
    }
    let line = container(col).width(Length::Fill).id(message_id(&m.id));
    if mine { line.align_right(Length::Fill).into() } else { line.into() }
}

/// A sticky note's yellow, and what is written on it, in every design.
pub const NOTE: Color = Color::from_rgb(0.996, 0.898, 0.478);
pub const NOTE_INK: Color = Color::from_rgb(0.17, 0.15, 0.08);

/// A person's colour as text on the page.
pub fn readable(c: Color) -> Color {
    let k = |v: f32| if p().dark { v + (1.0 - v) * 0.35 } else { v * 0.8 };
    Color { r: k(c.r), g: k(c.g), b: k(c.b), a: 1.0 }
}

fn corners(mine: bool) -> iced::border::Radius {
    let r = theme::s().card.clamp(4.0, 17.0);
    if mine { iced::border::Radius::new(r).bottom_right(4.0) } else { iced::border::Radius::new(r).bottom_left(4.0) }
}

/// A small button on a bubble, in the bubble's own colours.
fn on_bubble<'a>(label: &str, tone: Color, m: Message) -> Element<'a, Message> {
    button(theme::btn_small(label).wrapping(Wrapping::None).color(tone))
        .padding([7, 12])
        .on_press(m)
        .style(move |_, st| button::Style {
            background: Some(alpha(tone, if matches!(st, button::Status::Hovered | button::Status::Pressed) { 0.24 } else { 0.13 }).into()),
            text_color: tone,
            border: Border { radius: theme::s().button.min(16.0).into(), ..Default::default() },
            ..Default::default()
        })
        .into()
}

fn tone_of(m: &Note) -> Color {
    if m.note { NOTE_INK } else if m.mine { p().chrome } else { p().text }
}

/// What the message holds.
fn bubble<'a>(app: &'a App, t: Option<&'a Thread>, chat: &'a str, m: &'a Note, max: f32) -> Element<'a, Message> {
    let tone = tone_of(m);
    let mut col = column![];
    if m.note {
        col = col.push(container(text(tr("Zettel")).size(look::sz(11.5)).font(theme::title_font()).color(tone)).padding(Padding { top: 7.0, left: 13.0, right: 13.0, bottom: 0.0 }));
    }
    if !m.reply.is_empty() {
        let to = t.and_then(|t| t.list.iter().find(|x| x.id == m.reply));
        let line = to.map_or_else(|| tr("Frühere Nachricht").to_string(), |x| format!("{}: {}", if x.mine { tr("Du") } else { x.name.as_str() }, x.line(en())));
        let bar = container(Space::new()).width(3).height(18).style(move |_| container::Style { background: Some(alpha(tone, 0.5).into()), ..Default::default() });
        let quote = row![bar, text(cut(&line, 42)).size(look::sz(12.5)).font(rows::body_font()).color(alpha(tone, 0.72)).wrapping(Wrapping::None)].spacing(7).align_y(Alignment::Center);
        let quote = container(quote).padding(Padding { top: 8.0, left: 13.0, right: 13.0, bottom: 0.0 }).clip(true);
        col = col.push(match to {
            Some(to) => container(button(quote).padding(0).style(theme::ghost).on_press(cm(Msg::Quoted(chat.into(), to.id.clone())))).id(id(&format!("quote-{}", m.id))),
            None => quote,
        });
    }
    for (i, part) in m.parts.iter().enumerate() {
        let pic = t.and_then(|t| t.pics.get(&(m.id.clone(), i)));
        col = col.push(piece(app, chat, m, part, pic, max));
    }
    col.into()
}

fn piece<'a>(app: &'a App, chat: &'a str, m: &'a Note, part: &'a Part, pic: Option<&'a Handle>, max: f32) -> Element<'a, Message> {
    let tone = tone_of(m);
    let dim = alpha(tone, 0.72);
    // A line with an icon, two lines of words and buttons under it.
    let thing = |g: Glyph, title: String, line: String, buttons: Vec<Element<'a, Message>>| -> Element<'a, Message> {
        let words = column![text(title).size(look::sz(14.5)).font(theme::title_font()).color(tone).wrapping(Wrapping::WordOrGlyph), text(line).size(look::sz(12.5)).font(rows::body_font()).color(dim)].spacing(2).width(Length::Fill);
        let mut c = column![row![ui::glyph(g, tone, 22.0), words].spacing(11).align_y(Alignment::Center)].spacing(9);
        if !buttons.is_empty() {
            c = c.push(row(buttons).spacing(8).wrap().vertical_spacing(6));
        }
        container(c).padding([10, 13]).width(Length::Fixed(max.min(290.0))).into()
    };
    let small_btn = |label: &str, m: Msg| on_bubble(label, tone, cm(m));
    let shot = |h: &Handle, w: f32| -> Element<'a, Message> { container(image::Image::new(h.clone()).width(Length::Fixed(w)).content_fit(ContentFit::Contain)).padding(6).max_height(230).clip(true).into() };
    match part {
        Part::Text { text: t } => container(text(t.as_str()).size(look::sz(15.0)).font(rows::body_font()).color(tone).wrapping(Wrapping::WordOrGlyph)).padding([8, 13]).into(),
        Part::Ink { w, h, .. } => {
            let k = ((max - 24.0) / (w + 6.0).max(1.0)).min(1.0);
            let (w, h) = ((w + 6.0) * k, (h + 6.0) * k);
            let ink: Element<'a, Message> = match pic {
                Some(hd) => image::Image::new(hd.clone()).width(w).height(h).content_fit(ContentFit::Fill).into(),
                None => Space::new().width(w).height(h).into(),
            };
            container(container(ink).padding(6).style(|_| container::Style { background: Some(Color::WHITE.into()), border: Border { radius: 12.0.into(), ..Default::default() }, ..Default::default() })).padding(6).into()
        }
        Part::Place { notebook, sheet, at, title, label, here, .. } => {
            let mut c = column![];
            if let Some(h) = pic.filter(|_| !m.note) {
                c = c.push(shot(h, (max - 12.0).min(278.0)));
            }
            let name = if label.is_empty() { title.clone() } else { format!("{}, {label}", cut(title, 26)) };
            c = c.push(container(column![text(name).size(look::sz(14.0)).font(theme::title_font()).color(tone), text(if *here { tr("Antippen springt hin") } else { tr("Diese Seite hast du hier nicht") }).size(look::sz(12.0)).font(rows::body_font()).color(dim)].spacing(2)).padding(Padding { top: 6.0, right: 13.0, bottom: 9.0, left: 13.0 }));
            if !*here {
                return c.into();
            }
            button(c).padding(0).style(theme::ghost).on_press(cm(Msg::Jump(notebook.clone(), sheet.clone(), at.clone()))).into()
        }
        Part::File { file } => {
            let (state, done) = app.friends.files.get(&file.hash).filter(|s| file.state != FileState::Here && s.0 == FileState::Coming).map_or((file.state, file.done), |s| (s.0, s.1));
            let w = words::file(state, &m.name, en());
            let mut line = vec![look::bytes(file.size)];
            if file.pages > 0 {
                line.push(if file.pages == 1 { tr("1 Seite").into() } else { trf("{} Seiten", &[&file.pages]) });
            }
            let quiet = m.mine || state == FileState::Here;
            if !quiet {
                line.push(if state == FileState::Coming && file.size > 0 { format!("{} {} %", w.title, done * 100 / file.size) } else { w.title.clone() });
            }
            let g = match file.what.as_str() {
                "pdf" => Glyph::Pdf,
                "sheets" => Glyph::Page,
                "notebook" => Glyph::Book,
                "picture" => Glyph::Picture,
                _ => Glyph::Down,
            };
            let path = PathBuf::from(&file.path);
            let mut b = Vec::new();
            if state == FileState::Here && !file.path.is_empty() {
                if matches!(file.what.as_str(), "pdf" | "sheets" | "notebook") {
                    b.push(small_btn(tr("In die Bibliothek"), Msg::Take(path.clone())));
                }
                if !matches!(file.what.as_str(), "sheets" | "notebook") && opens(&file.name) {
                    b.push(small_btn(tr("Öffnen"), Msg::Open(path.clone())));
                }
                b.push(small_btn(tr("Sichern unter …"), Msg::SaveAs(path, file.name.clone())));
            } else if !m.mine && matches!(state, FileState::Offered | FileState::Failed) {
                b.push(small_btn(if state == FileState::Failed { tr("Noch einmal") } else { tr("Holen") }, Msg::Fetch(chat.into(), m.id.clone(), file.hash.clone())));
            }
            let mut out = column![];
            if let Some(h) = pic {
                out = out.push(shot(h, (max - 12.0).min(278.0)));
            }
            out = out.push(thing(g, cut(&file.name, 60), line.join(" · "), b));
            if !quiet && !w.text.is_empty() {
                out = out.push(container(text(w.text).size(look::sz(12.0)).font(rows::body_font()).color(dim)).padding(Padding { top: 0.0, right: 13.0, bottom: 9.0, left: 13.0 }).max_width(290));
            }
            out.into()
        }
        Part::Pen { json } => {
            let pen = serde_json::from_str::<n0te_core::bars::Pen>(json).ok();
            thing(Glyph::Pen, tr("Ein Stift").into(), pen.map(|x| format!("{}, {}", x.kind_name(en()), x.mm(en()))).unwrap_or_default(), if m.mine { vec![] } else { vec![small_btn(tr("In die Leiste"), Msg::UsePen(json.clone()))] })
        }
        Part::Bar { json } => {
            let name = serde_json::from_str::<serde_json::Value>(json).ok().and_then(|v| v["bar"]["name"].as_str().map(str::to_string)).unwrap_or_default();
            thing(Glyph::Toolbar, tr("Eine Leiste").into(), cut(&name, 40), if m.mine { vec![] } else { vec![small_btn(tr("Übernehmen"), Msg::UseBar(json.clone()))] })
        }
        Part::Design { json } => {
            let name = serde_json::from_str::<serde_json::Value>(json).ok().and_then(|v| v["name"].as_str().map(str::to_string)).unwrap_or_default();
            thing(Glyph::Palette, tr("Ein Design").into(), cut(&name, 40), if m.mine { vec![] } else { vec![small_btn(tr("Ansehen"), Msg::SeeDesign(json.clone()))] })
        }
        Part::Share { link, title, write, notebook, taken } => {
            let how = if *write { tr("Mitschreiben") } else { tr("Nur lesen") };
            let mut b = Vec::new();
            if !m.mine && !app.friends.declined.contains(&m.id) {
                let here = !notebook.is_empty() && (*taken || app.entries.iter().any(|e| e.id == *notebook));
                if !here {
                    b.push(small_btn(tr("Nein"), Msg::No(m.id.clone())));
                }
                b.push(if here { on_bubble(tr("Öffnen"), tone, Message::Open(notebook.clone())) } else { small_btn(tr("Öffnen"), Msg::Join(link.clone())) });
            }
            let line = if m.mine { trf("Geteilt · {}", &[&how]) } else { format!("{} · {how}", trf("{} teilt mit dir", &[&m.name])) };
            thing(Glyph::Book, cut(title, 60), line, b)
        }
        Part::Unknown => container(text(words::line(std::slice::from_ref(part), false, en())).size(look::sz(14.0)).font(rows::body_font()).color(dim)).padding([8, 13]).into(),
    }
}

/// Whether a tap in a chat may open such a file: documents, pictures, sound. Programs, scripts
/// and whatever isn't known can only be kept.
fn opens(name: &str) -> bool {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    matches!(
        ext.as_str(),
        "pdf" | "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "tif" | "tiff" | "heic" | "txt" | "md" | "csv" | "json" | "tex" | "rtf" | "epub" | "docx" | "xlsx" | "pptx" | "odt" | "ods" | "odp" | "mp3" | "wav" | "flac" | "ogg" | "m4a" | "mp4" | "mov" | "mkv" | "webm"
    )
}

/// The composer, or why nothing can be written.
fn foot<'a>(app: &'a App, chat: &'a str, width: f32) -> Element<'a, Message> {
    let f = &app.friends;
    let group = f.group(chat);
    let instead = |words: String, b: Element<'a, Message>| -> Element<'a, Message> { foot_pad(row![small(words).width(Length::Fill), b].spacing(10).align_y(Alignment::Center)) };
    if let Some(x) = f.friend_of(chat).filter(|x| x.blocked) {
        return instead(trf("Du hast {} blockiert.", &[&x.name]), btn(tr("Aufheben"), Kind::Secondary, Some(F::Unblock(x.person.clone()))));
    }
    if group.is_some_and(|g| g.out) {
        return instead(tr("Du bist nicht mehr in dieser Gruppe.").into(), btn(tr("Gespräch löschen"), Kind::Quiet, Some(F::Sure(Some(Sure::DeleteChat(chat.into()))))));
    }
    if let Some(g) = group.filter(|g| !g.invited.is_empty()) {
        return foot_pad(super::page::invitation(g));
    }
    if f.former(chat) {
        return instead(tr("Nur noch zum Nachlesen.").into(), btn(tr("Gespräch löschen"), Kind::Quiet, Some(F::Sure(Some(Sure::DeleteChat(chat.into()))))));
    }
    if group.is_none() && f.friend_of(chat).is_none() {
        return instead(tr("Ihr seid nicht mehr verbunden.").into(), Space::new().into());
    }
    let mut col = column![].spacing(7);
    let d = f.drafts.get(chat);
    // Changing or answering.
    let strip = |label: String| -> Element<'a, Message> {
        container(row![container(text(label).size(look::sz(13.0)).font(rows::body_font()).color(p().text).wrapping(Wrapping::None)).clip(true).width(Length::Fill), round(Glyph::Close, Some(cm(Msg::Plain(chat.into()))), false)].align_y(Alignment::Center))
            .padding(Padding { left: 13.0, ..Padding::ZERO })
            .style(|_| container::Style { background: Some(p().surface_2.into()), border: Border { radius: theme::s().card.min(12.0).into(), ..Default::default() }, ..Default::default() })
            .into()
    };
    if d.is_some_and(|d| d.edit.is_some()) {
        col = col.push(strip(tr("Bearbeiten").into()));
    } else if let Some(m) = d.and_then(|d| d.reply.as_ref()).and_then(|r| f.threads.get(chat)?.list.iter().find(|m| &m.id == r)) {
        col = col.push(strip(format!("{}: {}", trf("Antwort an {}", &[&if m.mine { tr("dich") } else { m.name.as_str() }]), m.line(en()))));
    }
    // What goes along.
    if let Some(d) = d.filter(|d| !d.parts.is_empty()) {
        let chips = d.parts.iter().enumerate().map(|(i, part)| {
            let out = button(ui::glyph(Glyph::Close, look::muted(), 13.0)).padding(5).on_press(cm(Msg::Drop(chat.into(), i))).style(theme::ghost);
            let r = row![text(cut(&words::line(std::slice::from_ref(part), false, en()), 28)).size(look::sz(13.0)).font(rows::body_font()).color(p().text).wrapping(Wrapping::None), out].spacing(4).align_y(Alignment::Center);
            container(r).padding(Padding { top: 3.0, right: 5.0, bottom: 3.0, left: 11.0 }).style(|_| container::Style { background: Some(p().surface_2.into()), border: Border { radius: 14.0.into(), ..Default::default() }, ..Default::default() }).into()
        });
        col = col.push(row(chips).spacing(6).wrap().vertical_spacing(6));
    }
    if let Some(k) = d.and_then(|d| d.ink.as_ref()) {
        col = col.push(sheet(k, chat));
    }
    let ink_open = d.is_some_and(|d| d.ink.is_some());
    let edits = d.is_some_and(|d| d.edit.is_some());
    let written: &'a Content = match d {
        Some(d) => &d.text,
        None => blank(),
    };
    let mut r = row![container(editor(written, chat.to_string())).width(Length::Fill)].align_y(Alignment::End);
    if !edits {
        let pen = button(container(ui::glyph(Glyph::Pen, if ink_open { p().chrome } else { p().text }, 19.0)).center(38)).padding(0).width(38).height(38).on_press(cm(Msg::Ink(chat.into(), !ink_open))).style(move |_, st| button::Style {
            background: if ink_open { Some(p().text.into()) } else { matches!(st, button::Status::Hovered | button::Status::Pressed).then(|| alpha(p().text, 0.08).into()) },
            border: Border { radius: 19.0.into(), ..Default::default() },
            ..Default::default()
        });
        r = r.push(container(crate::widgets::tip(pen, tr("Von Hand"))).id(id("by-hand")));
        if give::can_cut(app) && width > 330.0 {
            r = r.push(container(crate::widgets::tip(round(Glyph::Lasso, Some(cm(Msg::Cutting(chat.into()))), false), tr("Ausschnitt"))).id(id("cutting")));
        }
        let c = chat.to_string();
        r = r.push(container(crate::widgets::anchored(container(ui::glyph(Glyph::Plus, p().text, 20.0)).center(38), move |at| fm(F::Menu(Menu::Attach(c.clone()), at)))).id(id("attach")));
    }
    let can = d.is_some_and(|d| !d.is_empty());
    r = r.push(container(round(if edits { Glyph::Check } else { Glyph::Send }, can.then(|| cm(Msg::Send(chat.into()))), true)).id(id("send")));
    let pill = container(r).padding(Padding { top: 4.0, right: 5.0, bottom: 4.0, left: 6.0 }).style(|_| container::Style { background: Some(p().surface.into()), border: Border { color: p().border, width: 1.0, radius: theme::s().panel.min(23.0).into() }, ..Default::default() });
    foot_pad(col.push(pill))
}

fn foot_pad<'a>(e: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(e).padding(Padding { top: 8.0, right: 12.0, bottom: 12.0, left: 12.0 }).width(Length::Fill).into()
}

/// An empty field, for a conversation nothing was written in yet.
fn blank() -> &'static Content {
    thread_local!(static NONE: &'static Content = Box::leak(Box::default()));
    NONE.with(|n| *n)
}

fn editor(content: &Content, c: String) -> Element<'_, Message> {
    let edit = c.clone();
    field(Some(content), field_id(), tr("Nachricht"), p().text, move |a| cm(Msg::Edit(edit.clone(), a)), cm(Msg::Send(c)))
}

/// A field that grows with its lines, in `ink`; Enter does `send`.
pub fn field<'a>(content: Option<&'a Content>, name: iced::widget::Id, hint: &'static str, ink: Color, edit: impl Fn(Action) -> Message + 'a, send: Message) -> Element<'a, Message> {
    let content: &'a Content = match content {
        Some(c) => c,
        None => blank(),
    };
    iced::widget::text_editor(content)
        .id(name)
        .placeholder(hint)
        .on_action(edit)
        .key_binding(move |k| {
            use iced::keyboard::key::{Key, Named};
            // Enter sends, Shift+Enter starts a new line.
            if matches!(k.status, text_editor::Status::Focused { .. }) && matches!(k.key.as_ref(), Key::Named(Named::Enter)) {
                return Some(if k.modifiers.shift() { Binding::Enter } else { Binding::Custom(send.clone()) });
            }
            Binding::from_key_press(k)
        })
        .size(look::sz(15.0))
        .font(crate::rows::body_font())
        .padding([9, 8])
        .min_height(20.0)
        .max_height(112.0)
        .height(Length::Shrink)
        .style(move |_, _| text_editor::Style { background: Color::TRANSPARENT.into(), border: Border::default(), placeholder: if ink == p().text { look::muted() } else { alpha(ink, 0.6) }, value: ink, selection: alpha(p().accent, 0.35) })
        .into()
}

/// The sheet to write on, with colours, undo and clear under it.
fn sheet<'a>(k: &'a Ink, chat: &'a str) -> Element<'a, Message> {
    let paper = container(Space::new()).width(Length::Fill).height(Length::Fill).style(|_| container::Style { background: Some(Color::WHITE.into()), border: Border { color: p().border, width: 1.0, radius: 14.0.into() }, ..Default::default() });
    let drawn: Element<'a, Message> = match &k.picture {
        Some(h) => image::Image::new(h.clone()).width(k.area.get().width).height(k.area.get().height).content_fit(ContentFit::Fill).into(),
        None => Space::new().into(),
    };
    let layers = stack![paper, drawn, canvas(Pad { ink: k, chat }).width(Length::Fill).height(Length::Fill)];
    let c = chat.to_string();
    let mut tools = row![].spacing(2).align_y(Alignment::Center);
    for (i, ink) in INKS.iter().enumerate() {
        tools = tools.push(ui::swatch(crate::pages::argb(*ink), i == k.colour).on_press(cm(Msg::InkColour(c.clone(), i))));
    }
    let some = !k.strokes.is_empty();
    tools = tools.push(Space::new().width(Length::Fill));
    tools = tools.push(crate::widgets::tip(round(Glyph::Undo, some.then(|| cm(Msg::InkUndo(c.clone()))), false), tr("Rückgängig")));
    tools = tools.push(crate::widgets::tip(round(Glyph::Trash, some.then(|| cm(Msg::InkClear(c.clone()))), false), tr("Leeren")));
    column![container(layers.width(Length::Fill).height(170)).id(id("ink")), tools].spacing(4).into()
}

struct Pad<'a> {
    ink: &'a Ink,
    chat: &'a str,
}

impl canvas::Program<Message> for Pad<'_> {
    /// The mouse or a finger is down on it.
    type State = bool;

    fn update(&self, down: &mut bool, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        use iced::touch::Event as T;
        self.ink.area.set(bounds);
        let say = |m: Msg| Some(canvas::Action::publish(cm(m)).and_capture());
        let c = || self.chat.to_string();
        let rel = |q: Point| Point::new((q.x - bounds.x).clamp(0.0, bounds.width), (q.y - bounds.y).clamp(0.0, bounds.height));
        match event {
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let at = cursor.position_over(bounds)?;
                *down = true;
                say(Msg::Down(c(), rel(at)))
            }
            iced::Event::Touch(T::FingerPressed { position, .. }) if bounds.contains(*position) => {
                *down = true;
                say(Msg::Down(c(), rel(*position)))
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { position }) if *down => say(Msg::Move(c(), rel(*position))),
            iced::Event::Touch(T::FingerMoved { position, .. }) if *down => say(Msg::Move(c(), rel(*position))),
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) | iced::Event::Touch(T::FingerLifted { .. } | T::FingerLost { .. }) if *down => {
                *down = false;
                say(Msg::Up(c()))
            }
            _ => None,
        }
    }

    fn draw(&self, _: &bool, renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        self.ink.area.set(bounds);
        let mut f = canvas::Frame::new(renderer, bounds.size());
        if self.ink.strokes.is_empty() {
            f.fill_text(canvas::Text { content: tr("Hier schreiben").into(), position: Point::new(bounds.width / 2.0, bounds.height / 2.0 - 9.0), color: Color::from_rgb8(0x9A, 0x9A, 0xA2), size: 14.0.into(), align_x: iced::alignment::Horizontal::Center.into(), ..canvas::Text::default() });
        }
        // The stroke under the pen; the finished ones are the picture below.
        if self.ink.down.is_some()
            && let Some((b, l)) = self.ink.strokes.last()
        {
            let path = canvas::Path::new(|q| {
                for (i, pt) in l.iter().enumerate() {
                    if i == 0 { q.move_to(Point::new(pt.x, pt.y)) } else { q.line_to(Point::new(pt.x, pt.y)) }
                }
            });
            f.stroke(&path, canvas::Stroke::default().with_color(crate::pages::argb(b.color)).with_width(b.width).with_line_cap(canvas::LineCap::Round).with_line_join(canvas::LineJoin::Round));
        }
        vec![f.into_geometry()]
    }

    fn mouse_interaction(&self, _: &bool, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if cursor.is_over(bounds) { mouse::Interaction::Crosshair } else { mouse::Interaction::default() }
    }
}

// --- its menus ----------------------------------------------------------------------------------

/// A message's menu.
pub fn note_menu<'a>(app: &'a App, chat: &str, m: &str) -> Element<'a, Message> {
    let Some(n) = note_of(app, chat, m) else { return Space::new().into() };
    let (c, m) = (chat.to_string(), m.to_string());
    let has_text = n.parts.iter().any(|p| matches!(p, Part::Text { .. }));
    // (A conversation that can only be read: nothing goes out any more.)
    let open = !app.friends.former(chat);
    if !open && !has_text {
        return ui::compact(vec![container(small(tr("Nur noch zum Nachlesen."))).padding([4, 16]).into()]);
    }
    let mut items = Vec::new();
    if open && !n.mine && !n.deleted {
        items.push(container(sign_row(&c, n, p().text)).center_x(Length::Fill).padding([4, 8]).into());
        items.push(ui::divider());
    }
    if open {
        items.push(ui::item(Glyph::Undo, tr("Antworten"), None, cm(Msg::Reply(c.clone(), m.clone()))));
    }
    if has_text {
        items.push(ui::item(Glyph::Copy, tr("Kopieren"), None, cm(Msg::Copy(c.clone(), m.clone()))));
    }
    if n.mine && open {
        if has_text && !n.note {
            items.push(ui::item(Glyph::Pen, tr("Bearbeiten"), None, cm(Msg::Change(c.clone(), m.clone()))));
        }
        items.push(ui::divider());
        items.push(ui::item_danger(Glyph::Trash, &theme::word("delete"), cm(Msg::Delete(c, m))));
    }
    ui::compact(items)
}

/// Where an own message is, in a sentence; in a group for each.
pub fn sent_card<'a>(app: &'a App, chat: &str, m: &str) -> Element<'a, Message> {
    let Some((n, s)) = note_of(app, chat, m).and_then(|n| Some((n, n.sent.as_ref()?))) else { return Space::new().into() };
    let w = words::sent(s, &app.friends.called(chat), en());
    let mut col = column![strong(w.title, 15.0), text(w.text).size(look::sz(13.5)).font(rows::body_font()).color(p().text)].spacing(5);
    if s.stage == words::Stage::Late {
        col = col.push(small(tr("Dafür müssen sich eure Geräte direkt verbinden können.")));
    }
    if app.friends.group(chat).is_some() && !n.each.is_empty() {
        col = col.push(Space::new().height(4));
        for e in &n.each {
            col = col.push(row![text(e.name.as_str()).size(look::sz(13.5)).font(rows::body_font()).color(p().text).width(Length::Fill), small(super::stage(&e.sent))].spacing(10));
        }
    }
    container(col).padding(15).width(290).style(ui::menu_style).into()
}

/// The composer's "+".
pub fn attach_menu<'a>(app: &'a App, chat: &str) -> Element<'a, Message> {
    let c = chat.to_string();
    let mut items = Vec::new();
    if give::page_here(app).is_some() {
        items.push(ui::item(Glyph::Page, tr("Diese Seite"), None, cm(Msg::Page(c.clone()))));
        items.push(ui::item(Glyph::Grid, tr("Seiten …"), None, cm(Msg::Pages(c.clone()))));
        items.push(ui::item(Glyph::Note, tr("Zettel"), None, fm(F::Give(give::Msg::NoteHere(Some(c.clone()), None)))));
        items.push(ui::item(Glyph::Book, tr("Ganzes Notizbuch als Kopie"), None, cm(Msg::Whole(c.clone()))));
    }
    if !cfg!(target_os = "ios") {
        items.push(ui::item(Glyph::Down, tr("Datei …"), None, cm(Msg::File(c.clone()))));
    }
    items.push(ui::section(tr("Aus der App")));
    if crate::mode() == crate::Mode::Tablet {
        items.push(ui::item(Glyph::Pen, tr("Stift"), None, cm(Msg::Pen(c.clone()))));
    }
    items.push(ui::item(Glyph::Toolbar, tr("Leiste"), None, cm(Msg::Bar(c.clone()))));
    items.push(ui::item(Glyph::Palette, tr("Design"), None, cm(Msg::Design(c))));
    ui::compact(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handwriting_goes_out_from_its_corner_and_comes_back_the_same() {
        let mut k = Ink::default();
        k.start(50.0, 40.0, 0.5);
        k.go(80.0, 60.0, 0.7);
        k.end();
        let Some(Part::Ink { strokes: s, w, h }) = k.part() else { panic!("ink") };
        assert_eq!((w, h), (34.0, 24.0));
        let back = strokes(&s);
        assert_eq!((back[0].1[0].x, back[0].1[0].y), (4.0, 4.0));
        assert_eq!(back[0].1[1].pressure, 0.7);
        assert!(Ink::default().part().is_none());
    }

    #[test]
    fn only_harmless_files_open_from_a_chat() {
        assert!(opens("Übung.PDF"));
        for bad in ["setup.exe", "x.desktop", "a.pdf.bat", "x.lnk", "script", "a.exe. ", "a.html"] {
            assert!(!opens(bad), "{bad}");
        }
    }

    #[test]
    fn a_name_from_a_friend_stays_in_the_folder() {
        let dir = std::path::Path::new("/tmp/n0te-none");
        for n in ["../../x.pdf", "a/b.txt", "..", "x.desktop/../y"] {
            assert_eq!(free_name(dir, n).parent(), Some(dir), "{n}");
        }
    }
}
