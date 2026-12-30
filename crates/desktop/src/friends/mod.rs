//! Freunde (1.0, pkg F2; boards r3/Freunde, r4/Mehr4, r4/Aktion4, r5/Chat5, r6/Post5): the
//! screens. The engine, its calls and the words for every state are others' (`friends_api`,
//! `n0te_core::friends`); here is what is shown and what a tap does.
//!
//! - [`page`]: the library's page (first page, requests, conversations), adding a friend with the
//!   four words, a friend, what they may do, groups, the study room;
//! - [`chat`]: a conversation with its composer (text, handwriting, things), in the library and
//!   beside the notebook;
//! - [`give`]: sharing a notebook by ticking friends, sending a page or a cutting;
//! - [`study`]: a group learning together (timer, tasks, who is where);
//! - [`quick`]: in a notebook without the panel: the round button, a message that just came;
//! - [`notes`]: notes stuck on pages, a layer of their own (never in the notebook or a PDF);
//! - [`settings`]: the card in Einstellungen › Geräte & Freunde.
//!
//! Without a profile nothing is asked but the overview, and nothing shows but the library's row
//! and the row in the settings.

pub mod chat;
pub mod give;
pub mod look;
pub mod notes;
pub mod page;
pub mod quick;
pub mod settings;
pub mod study;

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use iced::widget::image::Handle;
use iced::widget::qr_code;
use iced::widget::{Space, container, row};
use iced::{Element, Length, Rectangle, Task};
use n0te_core::friends::{self as words, Code, Friend, Group, Message as Note, News, Overview, Part, Stage};

use crate::app::{App, Message, Screen};
use crate::friends_api as api;
use crate::i18n::{tr, trf};
use crate::settings_map::en;
use crate::shelf::Pick;
use crate::theme;

pub(crate) fn fm(m: Msg) -> Message {
    Message::Friends(m)
}

pub fn id(name: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-friends-{name}"))
}

pub fn now_ms() -> u64 {
    crate::together::now_ms()
}

/// What shows beside (or, where there is no room, instead of) the list.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum View {
    #[default]
    List,
    Chat(String),
    Person(String),
    /// What this friend may do.
    Rules(String),
    /// The own code, reading another's.
    Add,
    /// Comparing the words once more with this friend: codes again.
    Again(String),
    /// The four words with this person.
    Words(String),
    NewGroup,
    Group(String),
    /// Inviting one more to a group.
    Invite(String),
    Study(String),
}

/// A conversation as loaded.
#[derive(Default)]
pub struct Thread {
    pub list: Vec<Note>,
    /// Everything before is here too.
    pub all: bool,
    pub loaded: bool,
    loading: bool,
    again: bool,
    /// Pictures and handwriting, drawn once: by message and part.
    pub pics: HashMap<(String, usize), Handle>,
    /// It was just opened with that many unread: where "Neu" goes is settled as it is loaded.
    unread: Option<u32>,
    /// The first message that was unread as it was opened.
    pub new_from: Option<String>,
    /// How far up one is reading (px from the end), and the last message seen at the end.
    pub up: f32,
    seen: Option<String>,
}

/// What a small menu is about.
#[derive(Debug, Clone, PartialEq)]
pub enum Menu {
    /// The list's "+".
    New,
    /// A conversation's "···".
    Chat(String),
    /// A message.
    Note(String, String),
    /// Where an own message is.
    Sent(String, String),
    /// The composer's "+".
    Attach(String),
    /// A shared notebook on a friend's page.
    Share(String, String),
    /// The study room: how long, a task.
    Minutes(String),
    Task(String, String),
}

/// Asked before it is done.
#[derive(Debug, Clone, PartialEq)]
pub enum Sure {
    Block(String),
    Remove(String),
    Leave(String),
    DeleteChat(String),
    RemoveMember(String, String),
    Device(String),
    Anew,
}

/// The settings' page inside the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sub {
    Me,
    Relays,
    Safe,
}

#[derive(Default)]
pub struct Friends {
    pub o: Option<Overview>,
    loading: bool,
    again: bool,
    asked: Option<Instant>,
    pub view: View,
    back: Vec<View>,
    /// The conversation shows beside the notebook.
    pub beside: bool,
    pub threads: HashMap<String, Thread>,
    pub drafts: HashMap<String, chat::Draft>,
    pub menu: Option<(Menu, Rectangle)>,
    pub sure: Option<Sure>,
    /// The window is in the background (then the open conversation notifies too).
    away: bool,

    // The first page.
    pub name: Option<String>,
    pub colour: Option<u32>,
    pub busy: bool,

    // Adding a friend.
    pub code: Option<String>,
    pub qr: Option<qr_code::Data>,
    pub enter: String,
    pub read: Option<Code>,
    /// A code that was opened or scanned: read as soon as there is a profile.
    pub waiting_code: Option<String>,
    /// "So lassen" for another own device's friends, until n0te starts again.
    pub twin_later: bool,

    // Groups.
    pub group_name: String,
    pub ticked: HashSet<String>,
    pub renaming: Option<String>,

    /// Invitations and things put away here ("Nein"), things looked at after being asked.
    pub declined: HashSet<String>,
    pub revealed: HashSet<String>,
    typing_told: Option<Instant>,
    /// Who writes where, till when it is shown, on which page.
    pub typing: HashMap<String, (String, String, Instant)>,
    /// Files on their way: how far.
    pub files: HashMap<String, (words::FileState, u64, u64)>,

    pub give: Option<give::Give>,
    pub share: Option<give::ShareNb>,
    /// The next cut-out goes to friends (the conversation it was asked in), not to the clipboard.
    pub cutting: Option<Option<String>>,
    /// "Seiten …" is open for this conversation.
    pub pages_for: Option<String>,

    pub notes: HashMap<(String, String), Vec<Note>>,
    notes_due: bool,
    notes_loading: bool,
    pub note_pics: HashMap<(String, usize), Handle>,
    pub note_open: Option<String>,
    /// The answers to the opened note, and the one being written to it.
    pub note_answers: Vec<Note>,
    pub note_field: iced::widget::text_editor::Content,
    /// The message that just came, over the notebook.
    pub quick: Option<quick::Quick>,
    /// A message jumped to: it stands out for a moment.
    pub flash: Option<(String, Instant)>,
    /// A place to jump to once its notebook is laid out.
    jump: Option<(String, String, Vec<f32>, Instant)>,

    // The settings.
    pub sub: Option<Sub>,
    pub why: Option<&'static str>,
    pub relays_text: Option<String>,

    /// The study room's field for a new task.
    pub new_task: Option<String>,
    /// The own devices disagree: which are ticked as the person's (None: not asked yet).
    pub own_doubt: Option<HashSet<String>>,
    /// The devices that question shows: as they were when it came, until it is answered.
    pub own_shown: Vec<Asked>,
    /// A lost device is taken off: what the question about the devices that came by way of it
    /// shows (as they were when it came), and which of them are ticked.
    pub brought: (Vec<Asked>, HashSet<String>),
    /// One of these two questions came back with another list: its confirming button rests for
    /// [`HOLD`] (since when), or the second tap of a double one would say yes to it unread.
    pub held: Option<Instant>,
}
const HOLD: std::time::Duration = std::time::Duration::from_secs(1);
/// An own device in a question: id, name, since when, and whether it is this one ("Welche davon
/// gehören dir?") or off the list already (a lost device). What is drawn is what the engine is
/// told of, never a newer state.
pub type Asked = (String, String, u64, bool);

impl Friends {
    pub fn ready(&self) -> bool {
        self.o.as_ref().is_some_and(|o| o.ready)
    }
    /// At least one friend or group to send something to.
    pub fn any(&self) -> bool {
        self.o.as_ref().is_some_and(|o| o.ready && (!o.friends.is_empty() || o.groups.iter().any(|g| g.invited.is_empty() && !g.out)))
    }
    pub fn friend(&self, person: &str) -> Option<&Friend> {
        self.o.as_ref()?.friends.iter().find(|f| f.person == person)
    }
    pub fn friend_of(&self, chat: &str) -> Option<&Friend> {
        self.o.as_ref()?.friends.iter().find(|f| f.chat == chat)
    }
    pub fn group(&self, chat: &str) -> Option<&Group> {
        self.o.as_ref()?.groups.iter().find(|g| g.chat == chat)
    }
    /// The conversation's name: the friend's or the group's.
    pub fn title(&self, chat: &str) -> String {
        self.friend_of(chat).map(|f| f.name.clone()).or_else(|| self.group(chat).map(|g| g.name.clone())).or_else(|| self.o.as_ref()?.chats.iter().find(|c| c.chat == chat).map(|c| c.title.clone())).unwrap_or_default()
    }
    /// How the words for a state call the other side.
    pub fn called(&self, chat: &str) -> String {
        if self.group(chat).is_some() { tr("alle").into() } else { self.title(chat) }
    }
    /// A conversation kept after its friend was removed: it can only be read, or deleted.
    pub fn former(&self, chat: &str) -> bool {
        self.friend_of(chat).is_none() && self.o.as_ref().is_some_and(|o| o.chats.iter().any(|c| c.chat == chat && !c.former.is_empty()))
    }
    /// The own devices to ask "Welche davon gehören dir?" about: (id, name, added, this one). All
    /// of them, as whoever isn't ticked goes for good. Empty: they agree.
    pub fn in_question(&self) -> Vec<Asked> {
        let Some(o) = self.o.as_ref().filter(|o| !o.unclear.is_empty() || !o.paused.is_empty()) else { return Vec::new() };
        let mut out: Vec<Asked> = Vec::new();
        let known = o.unclear.iter().chain(&o.me.devices).map(|d| (d.id.clone(), d.name.clone(), d.added, d.this));
        for d in known.chain(o.paused.iter().map(|d| (d.id.clone(), d.name.clone(), 0, false))) {
            if !out.iter().any(|x| x.0 == d.0) {
                out.push(d);
            }
        }
        out
    }
    /// Sync rests with the own device called `name` until the user has answered.
    pub fn rests(&self, name: &str) -> bool {
        self.o.as_ref().is_some_and(|o| o.paused.iter().any(|d| d.name == name))
    }
    /// The own devices that came by way of `device`; the last word says whether one is off the
    /// list already: it may be the very one that was lost. (One without a name isn't shown, so
    /// the engine isn't told that it was seen, and asks.)
    pub fn brings(&self, device: &str) -> Vec<Asked> {
        let Some(o) = &self.o else { return Vec::new() };
        let Some(d) = o.me.devices.iter().find(|d| d.id == device) else { return Vec::new() };
        let on = o.me.devices.iter().filter(|x| d.brings.contains(&x.id)).map(|x| (x.id.clone(), x.name.clone(), x.added, false));
        let off = d.brings_off.iter().filter(|x| !o.me.devices.iter().any(|y| y.id == x.id)).map(|x| (x.id.clone(), x.name.clone(), x.added, true));
        on.chain(off).collect()
    }
    pub fn unread(&self) -> u32 {
        self.o.as_ref().map_or(0, |o| o.unread + (o.requests.iter().filter(|r| !r.asked && !r.confirmed).count() + o.groups.iter().filter(|g| !g.invited.is_empty()).count()) as u32)
    }
    /// Who is writing in `chat` now, and on which page.
    pub fn writing(&self, chat: &str) -> Option<(&str, &str)> {
        self.typing.get(chat).filter(|(_, _, t)| t.elapsed().as_secs() < 6).map(|(n, p, _)| (n.as_str(), p.as_str()))
    }
    /// Friends and groups things can be sent to: (chat, name, colour, friend).
    pub fn targets(&self) -> Vec<(String, String, u32, Option<&Friend>, usize)> {
        let Some(o) = self.o.as_ref().filter(|o| o.ready) else { return Vec::new() };
        let friends = o.friends.iter().filter(|f| !f.blocked && !f.in_doubt).map(|f| (f.chat.clone(), f.name.clone(), f.colour, Some(f), 0));
        let groups = o.groups.iter().filter(|g| g.invited.is_empty() && !g.out).map(|g| (g.chat.clone(), g.name.clone(), 0xFF6B7280, None, joined(g)));
        friends.chain(groups).collect()
    }
    fn go(&mut self, v: View) {
        if v != self.view {
            let was = std::mem::replace(&mut self.view, v);
            self.back.push(was);
            if self.back.len() > 20 {
                self.back.remove(0);
            }
        }
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    Nothing,
    /// The button that rested since then can be tapped again.
    Free(Instant),
    Loaded(Box<Overview>),
    LoadFailed,
    Thread(String, Vec<Note>),
    Earlier(String),
    Before(String, Vec<Note>),
    Notes(Vec<((String, String), Vec<Note>)>),
    Failed(String),
    /// Something was done: the overview again.
    Done,
    Say(String),
    Away,
    /// The friends' page of the library.
    Page,
    Show(View),
    Back,
    /// The conversation beside the notebook: open, shut.
    Beside(bool),
    Menu(Menu, Rectangle),
    CloseMenu,
    Sure(Option<Sure>),
    /// Yes to the question (true: with the conversation).
    Yes(bool),

    Name(String),
    Colour(u32),
    Start,
    Restored,
    TakeTwin(String),
    TwinLater,
    NotMe,
    SeenRemoved,

    Code(String),
    CopyCode,
    Enter(String),
    Paste,
    Pasted(Option<String>),
    ReadCode,
    Read(Code),
    NoCode,
    Ask,
    Asked(String),
    Confirm(String),
    Decline(String),

    Rule(String, &'static str, bool),
    Unblock(String),
    Nudge(String),
    Unshare(String),

    GroupName(String),
    Tick(String),
    MakeGroup,
    Made(String),
    AcceptGroup(String),
    LeaveInvite(String),
    AddMember(String, String),
    Rename(Option<String>),
    RenameSave(String),
    Quiet(String, bool),

    Chat(chat::Msg),
    Give(give::Msg),
    Note(notes::Msg),
    Quick(quick::Msg),
    /// The round button beside the chips: to this conversation.
    ChipOpen(String),
    Settings(settings::Msg),
    Study(study::Msg),
    /// The own devices disagree: the question, a tick in it, its answer.
    OwnAsk,
    /// An own device another one took off: whether that is right.
    Paused(String, bool),
    /// The notice about a device that was taken off was read.
    RemovedRead(String),
    OwnLater,
    OwnTick(String),
    /// A device that came by way of a lost one: still in the person's hands.
    Keep(String),
    OwnSettle,
}

/// How many are in a group: who was only invited isn't yet.
pub fn joined(g: &Group) -> usize {
    g.members.iter().filter(|m| !m.waiting).count()
}

/// Runs a call away from the window; an error is said.
pub(crate) fn call<T: Send + 'static>(app: &App, f: impl FnOnce() -> Result<T, String> + Send + 'static, then: impl Fn(T) -> Msg + Send + 'static) -> Task<Message> {
    if app.sync.is_none() {
        return Task::none();
    }
    Task::perform(api::off(f), move |r| {
        fm(match r {
            Some(Ok(v)) => then(v),
            Some(Err(e)) => Msg::Failed(e),
            None => Msg::Nothing,
        })
    })
}

/// The overview again (one at a time; asked for meanwhile: once more after it).
pub(crate) fn reload(app: &mut App) -> Task<Message> {
    if app.sync.is_none() || !n0te_core::friends::enabled() {
        return Task::none();
    }
    let f = &mut app.friends;
    if f.loading {
        f.again = true;
        return Task::none();
    }
    (f.loading, f.asked) = (true, Some(Instant::now()));
    Task::perform(api::off(api::overview), |r| fm(match r { Some(Ok(o)) => Msg::Loaded(Box::new(o)), _ => Msg::LoadFailed }))
}

/// The conversation again, as much of it as was there.
pub(crate) fn load(app: &mut App, chat: &str) -> Task<Message> {
    if app.sync.is_none() {
        return Task::none();
    }
    let t = app.friends.threads.entry(chat.to_string()).or_default();
    if t.loading {
        t.again = true;
        return Task::none();
    }
    t.loading = true;
    let n = (t.list.len() as u32).clamp(50, 200);
    let c = chat.to_string();
    Task::perform(api::off(move || (api::messages(&c, "", n), c)), |r| match r {
        Some((Ok(l), c)) => fm(Msg::Thread(c, l)),
        Some((Err(_), c)) => fm(Msg::Thread(c, Vec::new())),
        None => fm(Msg::Nothing),
    })
}

/// The paired device `node` as friends know it (its id there), if others came by way of it.
pub fn brought_others(app: &App, node: &str) -> Option<String> {
    let d = app.friends.o.as_ref()?.me.devices.iter().find(|d| d.node == node && !d.this)?;
    (!d.brings.is_empty()).then(|| d.id.clone())
}

/// The conversation on the screen right now.
pub fn open_chat(app: &App) -> Option<&str> {
    let View::Chat(c) = &app.friends.view else { return None };
    let page = matches!(app.screen, Screen::Library) && app.shelf.pick == Pick::Friends && app.shelf.query.trim().is_empty();
    ((page || beside_shows(app)) && !app.show_settings).then_some(c.as_str())
}

/// Whether slides are on the screen: nothing of friends shows then.
pub fn presenting(app: &App) -> bool {
    matches!(&app.screen, Screen::Notebook(s) if s.panes.iter().any(crate::slides::presents))
}

/// Whether the pane beside the notebook is there.
pub fn beside_shows(app: &App) -> bool {
    matches!(app.screen, Screen::Notebook(_)) && app.friends.beside && app.friends.ready() && !presenting(app)
}

/// The pane's width (px).
pub const PANE: f32 = 384.0;

/// The pane covers the notebook: there is no room for both.
pub fn covers(app: &App) -> bool {
    app.window.width < PANE + 420.0
}

/// The notebook with the conversation right of it.
pub fn beside<'a>(app: &'a App, notebook: Element<'a, Message>) -> Element<'a, Message> {
    // (Always the same row: opening it keeps the notebook's widgets and what they know.)
    if !beside_shows(app) {
        return row![container(notebook).width(Length::Fill).height(Length::Fill)].height(Length::Fill).into();
    }
    let pane = container(page::pane(app)).height(Length::Fill).style(theme::chrome).id(id("beside"));
    if covers(app) {
        return row![container(notebook).width(Length::Fixed(0.0)).height(Length::Fill), pane.width(Length::Fill)].height(Length::Fill).into();
    }
    row![container(notebook).width(Length::Fill).height(Length::Fill), container(Space::new()).width(1).height(Length::Fill).style(theme::hairline), pane.width(PANE)].height(Length::Fill).into()
}

/// Shows `v`, on the library's page or beside the notebook.
fn show(app: &mut App, v: View) -> Task<Message> {
    app.friends.menu = None;
    app.friends.go(v.clone());
    arrive(app, &v)
}

/// What a page needs when it shows.
fn arrive(app: &mut App, v: &View) -> Task<Message> {
    match v {
        View::Chat(c) => {
            let c = c.clone();
            let unread = app.friends.o.as_ref().and_then(|o| o.chats.iter().find(|r| r.chat == c)).map_or(0, |r| r.unread);
            let t = app.friends.threads.entry(c.clone()).or_default();
            (t.unread, t.up) = (Some(unread), 0.0);
            if open_chat(app) == Some(c.as_str()) && app.friends.quick.as_ref().is_some_and(|q| q.chat == c) {
                app.friends.quick = None;
            }
            Task::batch([load(app, &c), mark_read(app, &c)])
        }
        View::Add | View::Again(_) => {
            app.friends.read = None;
            app.friends.enter.clear();
            if app.friends.code.is_some() { Task::none() } else { call(app, api::code, Msg::Code) }
        }
        View::NewGroup | View::Invite(_) => {
            app.friends.ticked.clear();
            app.friends.group_name.clear();
            Task::none()
        }
        View::Group(_) => {
            app.friends.renaming = None;
            Task::none()
        }
        _ => Task::none(),
    }
}

fn mark_read(app: &mut App, chat: &str) -> Task<Message> {
    let has = app.friends.o.as_ref().is_some_and(|o| o.chats.iter().any(|c| c.chat == chat && c.unread > 0));
    if !has || app.friends.away || open_chat(app) != Some(chat) {
        return Task::none();
    }
    let c = chat.to_string();
    call(app, move || api::read(&c), |()| Msg::Done)
}

/// The friends' page of the library (from anywhere).
pub fn open_page(app: &mut App) -> Task<Message> {
    if !n0te_core::friends::enabled() {
        return Task::none();
    }
    app.show_settings = false;
    let back = if matches!(app.screen, Screen::Library) { Task::none() } else { app.handle(Message::Back) };
    Task::batch([back, app.handle(Message::Shelf(crate::shelf::Msg::Pick(Pick::Friends)))])
}

/// `text` naming the settings' area as it is called here (without friends: "Geräte").
pub fn area_named(text: String) -> String {
    if n0te_core::friends::enabled() { text } else { text.replace("Geräte & Freunde", "Geräte").replace("Devices & friends", "Devices") }
}

/// A friend's code in a text (the link itself, also in a sentence).
pub fn code_in(text: &str) -> Option<String> {
    const LINK: &str = "n0te://friend/";
    let at = text.to_ascii_lowercase().find(LINK)? + LINK.len();
    let code: String = text[at..].chars().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).collect();
    (!code.is_empty()).then(|| format!("{LINK}{code}"))
}

/// A code that was opened or scanned: whose it is shows on the friends' page; asking them still
/// takes a tap.
pub fn take_code(app: &mut App, code: String) -> Task<Message> {
    if !n0te_core::friends::enabled() {
        app.say(tr("Freunde sind in dieser Version noch nicht dabei"));
        return Task::none();
    }
    app.friends.waiting_code = code_in(&code);
    Task::batch([open_page(app), read_waiting(app)])
}

fn read_waiting(app: &mut App) -> Task<Message> {
    if !app.friends.ready() {
        return Task::none();
    }
    let Some(c) = app.friends.waiting_code.take() else { return Task::none() };
    let to = show(app, View::Add);
    app.friends.enter = c;
    Task::batch([to, update(app, Msg::ReadCode)])
}

/// The bar's button and the step "Freunde": the chat beside, or away again.
pub fn toggle(app: &mut App) -> Task<Message> {
    if !n0te_core::friends::enabled() {
        return Task::none();
    }
    if !app.friends.any() {
        return open_page(app);
    }
    let on = !app.friends.beside;
    update(app, Msg::Beside(on))
}

/// The window is in front again.
pub fn front(app: &mut App) -> Task<Message> {
    app.friends.away = false;
    match open_chat(app).map(str::to_string) {
        Some(c) => mark_read(app, &c),
        None => Task::none(),
    }
}

/// Every second.
pub fn tick(app: &mut App) -> Task<Message> {
    quick::tick(app);
    if app.friends.flash.as_ref().is_some_and(|f| f.1.elapsed().as_millis() > 1500) {
        app.friends.flash = None;
    }
    if app.sync.is_none() {
        // (Another service may come: what is known stays on screen meanwhile.)
        app.friends.loading = false;
        return Task::none();
    }
    let f = &app.friends;
    // A service that is just starting, or one from before friends: asked now and then.
    let wait = match &f.o {
        None => 5,
        // Times and "seen" move on; everything else is told.
        Some(o) if o.ready => 60,
        Some(_) => 300,
    };
    let due = f.asked.is_none_or(|t| t.elapsed().as_secs() >= wait);
    let mut all = vec![jump_on(app), notes::tick(app)];
    if due {
        all.push(reload(app));
    }
    Task::batch(all)
}

pub fn update(app: &mut App, m: Msg) -> Task<Message> {
    match m {
        Msg::Nothing => {}
        Msg::Free(at) => {
            if app.friends.held == Some(at) {
                app.friends.held = None;
            }
        }
        Msg::Loaded(o) => {
            let f = &mut app.friends;
            f.loading = false;
            let first = f.o.as_ref().is_none_or(|x| !x.ready) && o.ready;
            // Where something is shown that is gone: the list.
            let gone = |v: &View| match v {
                View::Person(p) | View::Rules(p) | View::Again(p) => !o.friends.iter().any(|f| &f.person == p),
                View::Words(p) => !o.requests.iter().any(|r| &r.person == p) && !o.friends.iter().any(|f| &f.person == p),
                View::Group(c) | View::Study(c) | View::Invite(c) => !o.groups.iter().any(|g| &g.chat == c),
                View::Chat(c) => !o.friends.iter().any(|f| &f.chat == c) && !o.groups.iter().any(|g| &g.chat == c) && !o.chats.iter().any(|r| &r.chat == c),
                _ => false,
            };
            // The words were the last thing before they became a friend: to the conversation.
            if let View::Words(p) = &f.view
                && !o.requests.iter().any(|r| &r.person == p)
                && let Some(n) = o.friends.iter().find(|f| &f.person == p && !f.in_doubt)
            {
                f.view = View::Chat(n.chat.clone());
            }
            if gone(&f.view) {
                f.view = View::List;
            }
            f.back.retain(|v| !gone(v));
            f.o = Some(*o);
            let asked = f.in_question();
            if asked.is_empty() {
                f.own_doubt = None;
            }
            let mut then = vec![read_waiting(app)];
            let f = &mut app.friends;
            if first {
                f.notes_due = true;
            }
            if std::mem::take(&mut f.again) {
                then.push(reload(app));
            }
            if let View::Chat(c) = app.friends.view.clone() {
                if app.friends.threads.get(&c).is_none_or(|t| !t.loaded) {
                    then.push(load(app, &c));
                }
                then.push(mark_read(app, &c));
            }
            return Task::batch(then);
        }
        Msg::LoadFailed => {
            app.friends.loading = false;
            app.friends.again = false;
        }
        Msg::Thread(c, list) => {
            let t = app.friends.threads.entry(c.clone()).or_default();
            (t.loading, t.loaded) = (false, true);
            t.all |= list.len() < 50;
            // The older ones loaded before stay.
            let older = list.first().and_then(|n| t.list.iter().position(|o| o.id == n.id)).unwrap_or(0);
            t.list.truncate(older);
            t.list.extend(list);
            chat::draw_pictures(t);
            let theirs = |m: &&Note| !m.mine && !m.deleted;
            if let Some(n) = t.unread.take() {
                let first = n.checked_sub(1).and_then(|k| t.list.iter().rev().filter(theirs).nth(k as usize).or_else(|| t.list.iter().find(theirs)));
                t.new_from = first.map(|m| m.id.clone());
            }
            if t.up < chat::NEAR || t.seen.is_none() {
                t.seen = t.list.last().map(|m| m.id.clone());
            }
            let again = std::mem::take(&mut t.again);
            return if again { load(app, &c) } else { Task::none() };
        }
        Msg::Earlier(c) => {
            let Some(cursor) = app.friends.threads.get(&c).and_then(|t| t.list.first()).map(|m| m.cursor.clone()) else { return Task::none() };
            let chat = c.clone();
            return call(app, move || api::messages(&chat, &cursor, 50), move |l| Msg::Before(c.clone(), l));
        }
        Msg::Before(c, list) => {
            if let Some(t) = app.friends.threads.get_mut(&c) {
                t.all = list.len() < 50;
                let have: HashSet<String> = t.list.iter().map(|m| m.id.clone()).collect();
                let new: Vec<Note> = list.into_iter().filter(|m| !have.contains(&m.id)).collect();
                t.list.splice(0..0, new);
                chat::draw_pictures(t);
            }
        }
        Msg::Notes(l) => {
            app.friends.notes_loading = false;
            for (k, v) in l {
                app.friends.note_pics.extend(chat::ink_of(&v));
                app.friends.notes.insert(k, v);
            }
        }
        Msg::Failed(e) => {
            app.friends.busy = false;
            app.say(e);
        }
        Msg::Done => return reload(app),
        Msg::Say(t) => {
            app.say(t);
            return reload(app);
        }
        Msg::Away => app.friends.away = true,
        Msg::Page => return open_page(app),
        Msg::Show(v) => return show(app, v),
        Msg::Back => {
            app.friends.menu = None;
            let v = app.friends.back.pop().unwrap_or_default();
            app.friends.view = v.clone();
            return arrive(app, &v);
        }
        Msg::Beside(on) => {
            app.friends.beside = on;
            app.chrome.menu = None;
            app.friends.menu = None;
            if on {
                // The last conversation, else the list.
                let v = app.friends.view.clone();
                if !matches!(v, View::Chat(_) | View::Study(_)) {
                    app.friends.view = View::List;
                    app.friends.back.clear();
                }
                let v = app.friends.view.clone();
                return Task::batch([reload(app), arrive(app, &v)]);
            }
        }
        Msg::Menu(m, at) => app.friends.menu = Some((m, at)),
        Msg::CloseMenu => app.friends.menu = None,
        Msg::Sure(s) => {
            app.friends.menu = None;
            if let Some(Sure::Device(d)) = &s {
                app.friends.brought = (app.friends.brings(d), HashSet::new());
            }
            app.friends.sure = s;
        }
        Msg::Yes(_) if app.friends.held.is_some() && matches!(app.friends.sure, Some(Sure::Device(_))) => {}
        Msg::Yes(with) => return yes(app, with),

        Msg::Name(n) => app.friends.name = Some(n.chars().take(60).collect()),
        Msg::Colour(c) => app.friends.colour = Some(c),
        Msg::Start => {
            let (name, colour) = page::profile(app);
            if name.trim().is_empty() || app.friends.busy {
                return Task::none();
            }
            app.friends.busy = true;
            return call(app, move || api::start(name.trim(), colour), |()| Msg::Restored);
        }
        // The profile is there.
        Msg::Restored => {
            let f = &mut app.friends;
            (f.busy, f.name, f.colour) = (false, None, None);
            return reload(app);
        }
        Msg::TakeTwin(d) => return call(app, move || api::use_other(&d), |()| Msg::Done),
        Msg::TwinLater => app.friends.twin_later = true,
        // (One of the own devices took this one off: which of them are really the person's?)
        Msg::NotMe | Msg::OwnAsk => {
            app.friends.own_shown = app.friends.in_question();
            app.friends.own_doubt = Some(HashSet::new());
        }
        // Another own device took this one off. No: which are theirs? (Without a profile here
        // there is no list to ask about: sync just goes on.)
        Msg::Paused(d, right) => {
            if !right && app.friends.ready() {
                return update(app, Msg::OwnAsk);
            }
            return call(app, move || api::paused_answer(&d, right), |()| Msg::Done);
        }
        Msg::RemovedRead(d) => return call(app, move || api::removed_read(&d), |()| Msg::Done),
        Msg::SeenRemoved => return call(app, api::forget, |()| Msg::Done),

        Msg::Code(c) => {
            // (A friend's code is long: less error correction makes its squares larger.)
            let level = if c.len() > 300 { qr_code::ErrorCorrection::Low } else { qr_code::ErrorCorrection::Medium };
            app.friends.qr = qr_code::Data::with_error_correction(c.as_bytes(), level).ok();
            app.friends.code = Some(c);
        }
        Msg::CopyCode => {
            if let Some(c) = app.friends.code.clone() {
                app.say(tr("Link kopiert. Für eine Person, 7 Tage gültig."));
                // (Many messengers don't let one tap an n0te link: a sentence says what to do.)
                return iced::clipboard::write(format!("{}\n\n{c}", tr("Werde mein Freund in n0te: Link antippen, oder alles kopieren und in n0te unter Freunde, Freund hinzufügen auf Einfügen tippen.")));
            }
        }
        Msg::Enter(t) => app.friends.enter = t,
        Msg::Paste => return iced::clipboard::read().map(|t| fm(Msg::Pasted(t))),
        Msg::Pasted(t) => {
            let t = t.unwrap_or_default();
            if t.trim().is_empty() {
                app.say(tr("Die Zwischenablage ist leer"));
                return Task::none();
            }
            app.friends.enter = t.trim().chars().take(4000).collect();
            return update(app, Msg::ReadCode);
        }
        Msg::ReadCode => {
            let c = app.friends.enter.trim().to_string();
            if c.is_empty() {
                return Task::none();
            }
            return call(app, move || api::read_code(&c), Msg::Read);
        }
        Msg::Read(c) => app.friends.read = Some(c),
        Msg::NoCode => {
            app.friends.read = None;
            app.friends.enter.clear();
        }
        Msg::Ask => {
            let c = app.friends.enter.trim().to_string();
            return call(app, move || api::add(&c), Msg::Asked);
        }
        Msg::Asked(p) => {
            let f = &mut app.friends;
            (f.read, f.enter) = (None, String::new());
            // (Not back to the code: that is done.)
            f.view = View::Words(p);
            return reload(app);
        }
        Msg::Confirm(p) => return call(app, move || api::confirm(&p), |()| Msg::Done),
        Msg::Decline(p) => {
            if app.friends.view == View::Words(p.clone()) {
                app.friends.view = app.friends.back.pop().unwrap_or_default();
            }
            return call(app, move || api::decline(&p), |()| Msg::Done);
        }

        Msg::Rule(p, r, on) => return call(app, move || api::rule(&p, r, on), |()| Msg::Done),
        Msg::Unblock(p) => return call(app, move || api::block(&p, false), |()| Msg::Done),
        Msg::Nudge(p) => {
            let name = app.friends.friend(&p).map(|f| f.name.clone()).unwrap_or_default();
            return call(app, move || api::nudge(&p), move |there| Msg::Say(if there { trf("{} angestupst", &[&name]) } else { trf("{} ist gerade nicht verbunden.", &[&name]) }));
        }
        Msg::Unshare(i) => {
            app.friends.menu = None;
            return call(app, move || api::unshare(&i), |()| Msg::Say(tr("Nicht mehr geteilt").into()));
        }

        Msg::GroupName(n) => app.friends.group_name = n.chars().take(60).collect(),
        Msg::Tick(p) => {
            let room = page::room_left(app);
            let t = &mut app.friends.ticked;
            if !t.remove(&p) && t.len() < room {
                t.insert(p);
            }
        }
        Msg::MakeGroup => {
            let f = &app.friends;
            let (name, people): (String, Vec<String>) = (f.group_name.trim().into(), f.ticked.iter().cloned().collect());
            if name.is_empty() || people.is_empty() {
                return Task::none();
            }
            return call(app, move || api::group(&name, &people), Msg::Made);
        }
        Msg::Made(chat) => {
            app.friends.view = View::Chat(chat.clone());
            app.friends.back = vec![View::List];
            return Task::batch([reload(app), load(app, &chat)]);
        }
        Msg::AcceptGroup(c) => {
            let to = c.clone();
            return call(app, move || api::group_accept(&c), move |()| Msg::Made(to.clone()));
        }
        Msg::LeaveInvite(c) => return call(app, move || api::group_leave(&c), |()| Msg::Done),
        Msg::AddMember(c, p) => {
            app.friends.view = View::Group(c.clone());
            app.friends.back.retain(|v| !matches!(v, View::Group(_)));
            return call(app, move || api::group_add(&c, &p), |()| Msg::Say(tr("Eingeladen").into()));
        }
        Msg::Rename(t) => app.friends.renaming = t,
        Msg::RenameSave(c) => {
            let Some(n) = app.friends.renaming.take().map(|n| n.trim().to_string()).filter(|n| !n.is_empty()) else { return Task::none() };
            return call(app, move || api::group_rename(&c, &n), |()| Msg::Done);
        }
        Msg::Quiet(c, on) => return call(app, move || api::chat_quiet(&c, on), |()| Msg::Done),

        Msg::Chat(m) => return chat::update(app, m),
        Msg::Give(m) => return give::update(app, m),
        Msg::Note(m) => return notes::update(app, m),
        Msg::Quick(m) => return quick::update(app, m),
        Msg::ChipOpen(c) => return quick::panel(app, &c),
        Msg::Settings(m) => return settings::update(app, m),
        Msg::Study(m) => return study::update(app, m),
        Msg::OwnLater => app.friends.own_doubt = None,
        Msg::OwnTick(d) => {
            if let Some(mine) = &mut app.friends.own_doubt
                && !mine.remove(&d)
            {
                mine.insert(d);
            }
        }
        Msg::OwnSettle if app.friends.held.is_some() => {}
        Msg::OwnSettle => {
            let Some(mine) = &app.friends.own_doubt else { return Task::none() };
            // (This device always is the person's; the engine knows that too.)
            let shown = &app.friends.own_shown;
            let (mine, others): (Vec<&Asked>, Vec<&Asked>) = shown.iter().partition(|d| d.3 || mine.contains(&d.0));
            let ids = |l: Vec<&Asked>| l.into_iter().map(|d| d.0.clone()).collect::<Vec<_>>();
            let (mine, others) = (ids(mine), ids(others));
            let now = app.friends.in_question();
            // One that wasn't there when the question came would go unseen.
            if now.iter().any(|d| !app.friends.own_shown.iter().any(|x| x.0 == d.0)) {
                // (Who is gone from it and comes back isn't ticked beforehand either.)
                if let Some(mine) = &mut app.friends.own_doubt {
                    mine.retain(|m| now.iter().any(|d| &d.0 == m));
                }
                app.friends.own_shown = now;
                app.say(tr("Ein Gerät ist dazugekommen. Schau noch einmal nach."));
                return hold(app);
            }
            return call(app, move || api::settle_devices(&mine, &others), |()| Msg::Say(tr("Erledigt. Deine Freunde erfahren es, sobald sie erreichbar sind.").into()));
        }
        Msg::Keep(d) => {
            let kept = &mut app.friends.brought.1;
            if !kept.remove(&d) {
                kept.insert(d);
            }
        }
    }
    Task::none()
}

/// A question came back with another list: time to look before it can be confirmed.
fn hold(app: &mut App) -> Task<Message> {
    let at = Instant::now();
    app.friends.held = Some(at);
    Task::perform(crate::search::after(HOLD), move |()| fm(Msg::Free(at)))
}

/// Yes to what was asked.
fn yes(app: &mut App, with: bool) -> Task<Message> {
    let Some(s) = app.friends.sure.take() else { return Task::none() };
    match s {
        Sure::Block(p) => call(app, move || api::block(&p, true), |()| Msg::Done),
        Sure::Remove(p) => call(app, move || api::remove(&p, with), |()| Msg::Say(tr("Entfernt").into())),
        Sure::Leave(c) => call(app, move || api::group_leave(&c), |()| Msg::Done),
        Sure::DeleteChat(c) => {
            let former = app.friends.former(&c);
            call(app, move || if former { api::chat_delete(&c) } else { api::group_delete(&c) }, |()| Msg::Done)
        }
        Sure::RemoveMember(c, p) => call(app, move || api::group_remove(&c, &p), |()| Msg::Done),
        Sure::Device(d) => {
            // Another one turned up while the question was open, or one was taken off elsewhere:
            // asked again, or it would go (or come back) without a word.
            let brings = app.friends.brings(&d);
            let (shown, kept) = &mut app.friends.brought;
            let new: Vec<String> = brings.iter().filter(|b| !shown.iter().any(|x| (&x.0, x.3) == (&b.0, b.3))).map(|b| b.0.clone()).collect();
            if !new.is_empty() {
                kept.retain(|k| !new.contains(k));
                *shown = brings;
                app.friends.sure = Some(Sure::Device(d));
                return hold(app);
            }
            let (keep, gone): (Vec<String>, Vec<String>) = shown.iter().map(|b| b.0.clone()).partition(|b| kept.contains(b));
            call(app, move || api::remove_device(&d, &keep, &gone), |()| Msg::Say(tr("Entfernt. Deine Freunde erfahren es, sobald sie erreichbar sind.").into()))
        }
        Sure::Anew => {
            let f = &mut app.friends;
            (f.sub, f.view, f.beside) = (None, View::List, false);
            f.back.clear();
            f.threads.clear();
            f.drafts.clear();
            f.notes.clear();
            f.code = None;
            f.qr = None;
            call(app, api::forget, |()| Msg::Done)
        }
    }
}

/// Esc: a menu, a question, a dialog, a sheet to write on closes. True: it did something.
pub(crate) fn escape(app: &mut App) -> bool {
    let chat = open_chat(app).map(str::to_string);
    let f = &mut app.friends;
    if f.menu.take().is_some() || f.sure.take().is_some() || f.give.take().is_some() || f.share.take().is_some() || f.note_open.take().is_some() {
        return true;
    }
    if f.quick.take_if(|q| q.open).is_some() {
        return true;
    }
    if let Some(d) = chat.and_then(|c| f.drafts.get_mut(&c)) {
        if d.ink.take().is_some() {
            return true;
        }
        if d.edit.is_some() {
            *d = chat::Draft::default();
            return true;
        }
        if d.reply.take().is_some() {
            return true;
        }
    }
    false
}

/// Whether something of friends lies over the page (it takes the keys and the pen).
pub fn covers_page(app: &App) -> bool {
    let f = &app.friends;
    f.menu.is_some() || f.sure.is_some() || f.give.is_some() || f.share.is_some()
}

/// Menus, questions and dialogs over everything.
pub fn layer(app: &App) -> Option<Element<'_, Message>> {
    let f = &app.friends;
    if let Some(s) = &f.sure {
        return Some(dialog(page::sure(app, s), Msg::Sure(None)));
    }
    if let Some(g) = &f.give {
        return Some(dialog(give::view(app, g), Msg::Give(give::Msg::Close)));
    }
    if let Some(s) = &f.share {
        return Some(dialog(give::share_view(app, s), Msg::Give(give::Msg::ShareClose)));
    }
    let (m, at) = f.menu.as_ref()?;
    Some(iced::widget::stack![crate::widgets::dismiss(fm(Msg::CloseMenu)), crate::widgets::popup(*at, iced::widget::opaque(page::menu(app, m)))].into())
}

fn dialog<'a>(content: Element<'a, Message>, close: Msg) -> Element<'a, Message> {
    iced::widget::stack![crate::ui::scrim_layer(fm(close)), crate::ui::centered(iced::widget::opaque(content))].into()
}

// --- news ----------------------------------------------------------------------------------------

/// One number per thing to notify about: the same thing replaces what it said before.
fn key(what: &str) -> u64 {
    what.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

/// Tells about it: a notification of the system, or, while n0te is in front, a line in it.
fn tell(app: &mut App, about: &str, title: String, body: String) {
    // (On the slides, or over them, it would be everybody's. It waits on the friends' page.)
    if presenting(app) {
        return;
    }
    if app.friends.away {
        crate::notify::show(crate::notify::Note { key: key(about), summary: title, body, progress: None, last: true });
    } else {
        app.say(if body.is_empty() { title } else { format!("{title}: {body}") });
    }
}

pub fn on_live(app: &mut App, n: News) -> Task<Message> {
    if !n0te_core::friends::enabled() {
        return Task::none();
    }
    match n {
        News::Changed => return reload(app),
        News::Chat { chat } => {
            app.friends.notes_due = true;
            let shown = app.friends.threads.contains_key(&chat);
            return Task::batch([reload(app), notes::refresh(app, &chat), if shown { load(app, &chat) } else { Task::none() }]);
        }
        News::Message { chat, person, name, title, text, quiet, ask, notebook, .. } => {
            app.friends.typing.remove(&chat);
            let open = open_chat(app) == Some(chat.as_str()) && !app.friends.away;
            let group = app.friends.group(&chat).is_some();
            let mut then = Task::none();
            if !open && !quiet && !app.friends.friend(&person).is_some_and(|f| f.blocked) {
                let head = if group { trf("{} in {}", &[&name, &title]) } else { name.clone() };
                let body = if ask { trf("{} möchte dir etwas schicken", &[&name]) } else { text };
                let card = if app.friends.away { None } else { quick::arrived(app, &chat, &head, &body) };
                match card {
                    Some(t) => then = t,
                    None => tell(app, &chat, head, body),
                }
            }
            if !notebook.is_empty() {
                app.friends.notes_due = true;
            }
            let shown = app.friends.threads.contains_key(&chat);
            return Task::batch([then, reload(app), notes::refresh(app, &chat), if shown { load(app, &chat) } else { Task::none() }]);
        }
        News::Request { person, name, again, .. } => {
            let line = if again { trf("{} möchte die vier Wörter noch einmal vergleichen.", &[&name]) } else { trf("{} möchte dich hinzufügen", &[&name]) };
            tell(app, &person, tr("Freundschaftsanfrage").into(), line);
        }
        News::Words { person, name } => tell(app, &person, tr("Wörter vergleichen").into(), trf("Du und {} seht jetzt dieselben vier Wörter.", &[&name])),
        News::Friend { person, name } => {
            // The code was for them.
            (app.friends.code, app.friends.qr) = (None, None);
            tell(app, &person, trf("{} ist jetzt dein Freund", &[&name]), String::new());
        }
        News::Typing { chat, name, label, .. } => {
            app.friends.typing.insert(chat, (name, label, Instant::now()));
            return Task::none();
        }
        News::Nudge { person, name } => {
            if !app.friends.friend(&person).is_some_and(|f| f.rules.quiet) {
                tell(app, &format!("nudge {person}"), trf("{} stupst dich an", &[&name]), String::new());
            }
            return Task::none();
        }
        News::Invited { chat, title, name, .. } => tell(app, &chat, tr("Einladung").into(), trf("{} lädt dich in „{}“ ein", &[&name, &title])),
        News::InDoubt { person, name, group } => {
            let founder = app.friends.o.as_ref().and_then(|o| o.groups.iter().find(|g| g.name == group || g.chat == group)).and_then(|g| g.members.iter().find(|m| m.person == g.founder)).map(|m| m.name.clone()).unwrap_or_default();
            if let Some(w) = words::doubt(if group.is_empty() { "in_doubt" } else { "group" }, &name, &founder, en()) {
                tell(app, &person, w.title, w.text);
            }
        }
        News::DoubtsUs { person, name } => {
            if let Some(w) = words::doubt("doubts_us", &name, "", en()) {
                tell(app, &person, w.title, w.text);
            }
        }
        News::RemovedHere => {
            if let Some(w) = words::doubt("removed_here", "", "", en()) {
                tell(app, "removed", w.title, w.text);
            }
        }
        News::DevicesUnclear => {
            if let Some(w) = words::doubt("own", "", "", en()) {
                tell(app, "own", w.title, w.text);
            }
        }
        News::Paused { name, by } => {
            let w = words::paused(&name, &by, en());
            tell(app, "own", w.title, w.text);
        }
        News::WentWith { name, others } => {
            let w = words::went_with(&name, &others, en());
            tell(app, "own", w.title, w.text);
        }
        News::File { hash, state, done, total, .. } => {
            app.friends.files.insert(hash, (state, done, total));
            // Here now (or not coming any more): its message says where it lies.
            if matches!(state, words::FileState::Coming)  {
                return Task::none();
            }
            return match open_chat(app).map(str::to_string) {
                Some(c) => load(app, &c),
                None => Task::none(),
            };
        }
        News::Damaged => tell(app, "damaged", tr("Freunde: etwas war beschädigt").into(), tr("n0te hat es beiseite gelegt, der Rest geht weiter.").into()),
    }
    reload(app)
}

// --- going to a place ---------------------------------------------------------------------------

/// To a place in a notebook: open it, then its page.
pub fn jump(app: &mut App, notebook: &str, sheet: &str, at: Vec<f32>) -> Task<Message> {
    app.friends.jump = Some((notebook.into(), sheet.into(), at, Instant::now()));
    let open = if app.pane_showing(notebook).is_none() { app.handle(Message::Open(notebook.into())) } else { Task::none() };
    if covers(app) {
        app.friends.beside = false;
    } else if matches!(app.friends.view, View::Chat(_)) {
        app.friends.beside = true;
    }
    Task::batch([open, jump_on(app)])
}

/// The jump once its page is laid out (it waits a moment after opening).
fn jump_on(app: &mut App) -> Task<Message> {
    let Some((nb, sheet, at, since)) = app.friends.jump.clone() else { return Task::none() };
    let Some(key) = app.pane_showing(&nb) else {
        if since.elapsed().as_secs() > 6 {
            app.friends.jump = None;
        }
        return Task::none();
    };
    let done = app.in_pane(key, |app| {
        let (w, h) = app.pane().and_then(|o| o.pages.pages.iter().find(|p| p.placed.sheet_id == sheet)).map(|p| (p.placed.rect.width(), p.placed.rect.height()))?;
        let r = match at.as_slice() {
            [x, y, ..] => [(x - 60.0).max(0.0), (y - 80.0).max(0.0), (x - 60.0).max(0.0) + w.min(620.0), (y - 80.0).max(0.0) + 420.0],
            _ => [0.0, 0.0, w.min(1200.0), h.min(900.0)],
        };
        app.look_at(&sheet, r).then_some(())
    });
    if matches!(done, Some(Some(()))) {
        app.friends.jump = None;
    } else if since.elapsed().as_secs() > 6 {
        app.friends.jump = None;
        app.say(tr("Die Stelle gibt es nicht mehr"));
    }
    Task::none()
}

/// Following a friend's view: the message that starts or ends it, and whether it is on. Only in a
/// notebook both are in.
pub fn follow(app: &App, f: &Friend) -> Option<(Message, bool)> {
    let nb = app.notebook_id()?;
    if let Some(j) = app.joined.iter().find(|j| j.notebook == nb && j.online && f.nodes.contains(&j.owner)) {
        let on = app.follow_host.as_deref() == Some(j.owner.as_str());
        return Some((Message::FollowHost(!on), on));
    }
    let g = app.guests.iter().find(|g| g.notebook == nb && (f.nodes.contains(&g.device) || f.shares.iter().any(|s| s.invite == g.invite)))?;
    let on = app.follow_host.as_deref() == Some(g.device.as_str());
    Some((Message::FollowGuest(g.device.clone(), !on), on))
}

/// The notebook of `f` that is open there and is here too.
pub fn joinable(app: &App, f: &Friend) -> Option<String> {
    if !f.online || f.open.is_empty() {
        return None;
    }
    f.shares.iter().find(|s| s.open || s.title == f.open).map(|s| s.notebook.clone()).filter(|n| app.entries.iter().any(|e| e.id == *n)).or_else(|| app.shared_with_me.iter().find(|s| !s.revoked && f.nodes.contains(&s.owner) && s.title == f.open).map(|s| s.notebook.clone()))
}

/// The words for where a message is, short: "Unterwegs".
pub fn stage(s: &words::Sent) -> String {
    words::sent(s, "", en()).title
}

/// Whether a state is worth a word at every message (the others only at the last).
pub fn waits(s: Stage) -> bool {
    !matches!(s, Stage::Arrived | Stage::Read)
}

/// The text of a message's parts.
pub fn text_of(parts: &[Part]) -> String {
    parts.iter().filter_map(|p| if let Part::Text { text } = p { Some(text.as_str()) } else { None }).collect::<Vec<_>>().join("\n")
}
