//! The bar editor (1.0, pkg L): the real bar where it sits, big, over the dimmed page, and under
//! it the drawer "knöpfe". A tile is dragged into a gap, a button along the bar or out of it, the
//! bar by its grips to another edge or into the middle. A button tapped opens its settings at it
//! (what each touch does, its pen, size, name, a Fach's buttons, an Ablauf's steps). On top: undo,
//! ⋯ (place, rows, rules and gestures, share), the bars as tabs, "Fertig". The rules and gestures
//! and the list of bars are the settings' too ([`rules_cards`], [`settings_cards`]). What a bar is
//! and every change to it is core `bars.rs`; every change applies and is kept at once.

use std::time::Instant;

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, mouse, overlay, renderer};
use iced::keyboard::{Key, Modifiers, key::Named};
use iced::widget::{Column, Row, Space, button, canvas, column, container, mouse_area, pin, row, scrollable, text, text_input};
use iced::{Alignment, Border, Color, Element, Length, Padding, Point, Rectangle, Renderer, Shadow, Size, Task, Theme, Vector};
use n0te_core::bar_layout::{self as bl, Area, Dragged, Geo, Land, View};
use n0te_core::bars::{self, BarDef, Bars, Button, Event, Fit, Pen, Place, Rows, Rule, Slot, Step, Tab, Tile};
use n0te_core::toolbar;

use crate::app::{App, Message, Screen};
use crate::bar::{self, has};
use crate::bar_skin::bar_skin;
use crate::i18n::{tr, trf};
use crate::theme::{self, alpha, p};
use crate::ui::{self, Glyph, Kind};
use crate::widgets::popup;
use crate::{rows, settings_map as map};

/// What is dragged.
#[derive(Debug, Clone, PartialEq)]
pub enum What {
    /// A drawer's tile.
    Tile(Tile),
    /// A button of the bar.
    Button(String),
    /// The bar itself, by a grip.
    Bar,
}

/// What a finger or the mouse does with a thing that can be dragged.
#[derive(Debug, Clone, Copy)]
pub enum Grab {
    Tap(Rectangle),
    Start(Point),
    Move(Point),
    End(Point),
}

/// The popover's page.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Sub {
    #[default]
    Main,
    /// What a touch does.
    Event(Event),
    /// "+ Schritt": which.
    NewStep,
    /// A step's own settings.
    Step(usize),
}

/// A small menu open in the editor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pop {
    More,
    NewBar,
}

#[derive(Debug, Default)]
pub struct State {
    pub open: bool,
    /// The drawer's tab and search.
    pub tab: Option<Tab>,
    pub query: String,
    /// The button whose settings are open.
    pub picked: Option<String>,
    pub sub: Sub,
    pub pop: Option<(Pop, Rectangle)>,
    /// "Regeln und Gesten" in the drawer's place.
    pub rules: bool,
    /// The rule or gesture whose choices show (its place; the gesture's key).
    pub rule: Option<usize>,
    pub gesture: Option<&'static str>,
    /// What is dragged and where the pointer is.
    pub drag: Option<(What, Point)>,
    undo: Vec<Bars>,
    /// The last change's kind and when: a slider or a name typed is one step to undo.
    last: Option<(&'static str, Instant)>,
}

impl State {
    /// The bars came from another device ("Leisten" the same everywhere): an open editor goes on
    /// with those; what hung from the ones before closes, and undo starts anew.
    pub fn reloaded(&mut self) {
        *self = State { open: self.open, tab: self.tab, query: std::mem::take(&mut self.query), rules: self.rules, ..State::default() };
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    Open(bool),
    /// Opened for that bar (the settings' list).
    Edit(String),
    /// A new bar, from the settings' list.
    New,
    /// A bar's tab.
    Bar(String),
    Add(&'static str),
    Undo,
    Pop(Option<(Pop, Rectangle)>),
    Tab(Option<Tab>),
    Query(String),
    Grab(What, Grab),
    Pick(Option<String>),
    Sub(Sub),
    // The picked button.
    Action(Event, &'static str),
    Size(bars::Size),
    Label(bool),
    Lower(bool),
    Name(String),
    OwnPen(bool),
    Pen(Pen),
    Minutes(u32),
    Colors(u8),
    Widths(u8),
    Duplicate,
    TakeOut,
    InnerOut(String),
    StepAdd(Step),
    StepSet(usize, Step),
    StepMove(usize, usize),
    StepOut(usize),
    // The bar.
    Place(Place),
    Rows(Rows),
    Fit(Fit),
    Folded(bool),
    HideWriting(bool),
    Rename(String),
    Reset,
    RemoveBar,
    Share,
    Load,
    Loaded(Option<std::path::PathBuf>),
    // Rules and gestures.
    Rules(bool),
    RuleOpen(Option<usize>),
    RuleAdd(Rule),
    RuleSet(usize, Rule),
    RuleOut(usize),
    GestureOpen(Option<&'static str>),
    /// The pen's buttons are in Einstellungen › Stift.
    PenSettings,
    /// A setting beside the bars: the gestures, left-handed, the scope.
    Set(&'static str, String),
}

fn msg(m: Msg) -> Message {
    Message::Bar(m)
}
fn en() -> bool {
    map::en()
}

/// The bar being edited: the one chosen by its tab.
fn def(app: &App) -> &BarDef {
    app.settings.bars.active()
}

/// A thing of the editor by name, for tests: a bar button ("button-pen"), a tile ("tile-timer"),
/// "drawer", "undo", "more", "done", "new", "grip".
pub fn id(name: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-baredit-{name}"))
}

// --- what happens -----------------------------------------------------------------------------------

impl App {
    /// Changes the bars with `f`: one step to undo (`what`: changes of one kind right after each
    /// other are one), kept at once.
    fn edit_bars(&mut self, what: &'static str, f: impl FnOnce(&mut Bars)) {
        let before = self.settings.bars.clone();
        f(&mut self.settings.bars);
        if self.settings.bars == before {
            return;
        }
        let st = &mut self.bar_edit;
        let same = matches!(what, "name" | "pen" | "rename") && st.last.is_some_and(|(w, t)| w == what && t.elapsed().as_secs_f32() < 1.5);
        if !same {
            st.undo.push(before);
            if st.undo.len() > 60 {
                st.undo.remove(0);
            }
        }
        st.last = Some((what, Instant::now()));
        self.keep_bars();
    }

    fn edit_bar(&mut self, what: &'static str, f: impl FnOnce(&mut BarDef)) {
        let id = def(self).id.clone();
        self.edit_bars(what, |b| {
            if let Some(d) = b.bar_mut(&id) {
                f(d);
            }
        });
    }

    fn edit_button(&mut self, what: &'static str, f: impl FnOnce(&mut Button)) {
        if let Some(id) = self.bar_edit.picked.clone() {
            self.edit_bar(what, |d| d.edit(&id, f));
        }
    }
}

pub fn update(app: &mut App, m: Msg) -> Task<Message> {
    match m {
        Msg::Open(on) => {
            // The bar a rule shows is the one held: that one is edited.
            let shown = bar::shown(app).id.clone();
            app.bar_edit = State { open: on, ..State::default() };
            app.chrome.menu = None;
            app.bar.fold = None;
            if on && !app.show_settings {
                app.settings.bars.active = shown;
            }
            app.keep_bars();
            return if on { Task::none() } else { bar::settle_tool(app) };
        }
        Msg::Edit(id) => {
            app.bar_edit = State { open: true, ..State::default() };
            app.settings.bars.active = id;
            app.keep_bars();
        }
        Msg::New => {
            let _ = update(app, Msg::Open(true));
            return update(app, Msg::Add("empty"));
        }
        Msg::PenSettings => {
            let _ = update(app, Msg::Open(false));
            let open = app.handle(Message::ShowSettings(true));
            return Task::batch([open, app.handle(Message::SettingsUi(crate::settings_ui::Msg::Section(crate::settings_ui::Section::Pen)))]);
        }
        Msg::Bar(id) => {
            app.bar_edit.picked = None;
            app.bar_edit.sub = Sub::Main;
            app.settings.bars.active = id;
            app.keep_bars();
        }
        Msg::Add(start) => {
            app.bar_edit.pop = None;
            app.bar_edit.picked = None;
            let (after, e) = (def(app).id.clone(), en());
            app.edit_bars("bar", |b| {
                b.add_bar(start, Some(&after), e);
            });
        }
        Msg::Undo => {
            if let Some(b) = app.bar_edit.undo.pop() {
                app.settings.bars = b;
                app.bar_edit.last = None;
                if app.bar_edit.picked.as_ref().is_some_and(|p| def(app).button(p).is_none()) {
                    app.bar_edit.picked = None;
                }
                app.bar_edit.sub = Sub::Main;
                app.keep_bars();
            }
        }
        Msg::Pop(what) => app.bar_edit.pop = if app.bar_edit.pop.map(|x| x.0) == what.map(|x| x.0) { None } else { what },
        Msg::Tab(t) => app.bar_edit.tab = t,
        Msg::Query(q) => app.bar_edit.query = q,
        Msg::Grab(what, g) => return grab(app, what, g),
        Msg::Pick(id) => {
            let st = &mut app.bar_edit;
            st.picked = if st.picked == id { None } else { id };
            st.sub = Sub::Main;
            st.pop = None;
        }
        Msg::Sub(s) => app.bar_edit.sub = s,
        Msg::Action(e, a) => {
            if let Some(id) = app.bar_edit.picked.clone() {
                app.edit_bar("action", |d| d.set_action(&id, e, a));
            }
            app.bar_edit.sub = Sub::Main;
        }
        Msg::Size(s) => app.edit_button("size", |b| b.size = s),
        Msg::Label(on) => app.edit_button("label", |b| b.label = on),
        Msg::Lower(on) => app.edit_button("lower", |b| b.lower = on),
        Msg::Name(n) => app.edit_button("name", |b| b.name = n.chars().take(40).collect()),
        Msg::OwnPen(on) => {
            let pen = pen_in_use(app);
            app.edit_button("own", |b| b.pen = on.then_some(pen));
        }
        Msg::Pen(pen) => app.edit_button("pen", |b| b.pen = Some(pen)),
        Msg::Minutes(m) => app.edit_button("minutes", |b| b.arg = m.to_string()),
        Msg::Colors(n) => app.edit_bar("colors", |d| d.colors = n.clamp(1, toolbar::MAX_COLORS)),
        Msg::Widths(n) => app.edit_bar("widths", |d| d.widths = n.clamp(1, toolbar::MAX_WIDTHS)),
        Msg::Duplicate => {
            if let Some(id) = app.bar_edit.picked.clone() {
                let mut new = None;
                app.edit_bar("duplicate", |d| new = d.duplicate(&id));
                app.bar_edit.picked = new.or(Some(id));
            }
        }
        Msg::TakeOut => {
            if let Some(id) = app.bar_edit.picked.take() {
                app.edit_bar("out", |d| {
                    d.remove(&id);
                });
            }
        }
        Msg::InnerOut(inner) => {
            if let Some(id) = app.bar_edit.picked.clone() {
                app.edit_bar("inner", |d| d.remove_inner(&id, &inner));
            }
        }
        Msg::StepAdd(step) => {
            if let Some(id) = app.bar_edit.picked.clone() {
                // One with something to choose opens at once.
                let choose = matches!(step.kind.as_str(), "page" | "pen" | "timer" | "tool" | "bar");
                app.edit_bar("step", |d| {
                    d.add_step(&id, step);
                });
                let n = def(app).button(&id).map_or(0, |b| b.steps.len());
                app.bar_edit.sub = if choose && n > 0 { Sub::Step(n - 1) } else { Sub::Main };
            }
        }
        Msg::StepSet(k, step) => app.edit_button("pen", |b| {
            if let Some(s) = b.steps.get_mut(k) {
                *s = step;
            }
        }),
        Msg::StepMove(k, to) => {
            if let Some(id) = app.bar_edit.picked.clone() {
                app.edit_bar("step", |d| d.move_step(&id, k, to));
            }
        }
        Msg::StepOut(k) => {
            app.bar_edit.sub = Sub::Main;
            if let Some(id) = app.bar_edit.picked.clone() {
                app.edit_bar("step", |d| d.remove_step(&id, k));
            }
        }
        Msg::Place(pl) => {
            app.bar_edit.pop = None;
            let pl = if app.settings.left_handed { pl.mirrored() } else { pl };
            app.edit_bar("place", |d| d.place = pl);
        }
        Msg::Rows(r) => app.edit_bar("rows", |d| d.rows = r),
        Msg::Fit(f) => app.edit_bar("fit", |d| d.fit = f),
        Msg::Folded(on) => app.edit_bar("folded", |d| d.folded = on),
        Msg::HideWriting(on) => app.edit_bar("hide", |d| d.hide_writing = on),
        Msg::Rename(n) => app.edit_bar("rename", |d| d.name = n.chars().take(24).collect()),
        Msg::Reset => {
            app.bar_edit.pop = None;
            app.bar_edit.picked = None;
            app.edit_bar("reset", BarDef::reset);
        }
        Msg::RemoveBar => {
            app.bar_edit.pop = None;
            app.bar_edit.picked = None;
            let id = def(app).id.clone();
            app.edit_bars("remove", |b| {
                b.remove_bar(&id);
            });
        }
        Msg::Share => {
            app.bar_edit.pop = None;
            let d = def(app);
            let Some(file) = app.settings.bars.share(&d.id) else { return Task::none() };
            let path = crate::app::free_path(&app.export_dir, &format!("n0te Leiste {}", d.name), "json");
            app.say(match std::fs::create_dir_all(&app.export_dir).and_then(|_| std::fs::write(&path, file)) {
                Ok(()) => trf("Leiste gespeichert: {}", &[&crate::app::shown_path(&path)]),
                Err(e) => trf("Ging nicht: {}", &[&e]),
            });
        }
        Msg::Load => {
            app.bar_edit.pop = None;
            return Task::perform(crate::dialogs::off_thread(|| crate::dialogs::pick_files(tr("Leiste laden"), &[("JSON", &["json"][..])], false).into_iter().next()), |f| msg(Msg::Loaded(f)));
        }
        Msg::Loaded(None) => {}
        Msg::Loaded(Some(path)) => {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let mut new = None;
            app.edit_bars("load", |b| new = b.import(&text));
            app.say(match new {
                Some(_) => trf("Leiste „{}“ geladen", &[&def(app).name]),
                None if app.settings.bars.bars.len() >= bars::MAX_BARS => tr("Mehr als acht Leisten gehen nicht").into(),
                None => tr("Das ist keine Leiste von n0te").into(),
            });
        }
        Msg::Rules(on) => {
            let st = &mut app.bar_edit;
            (st.rules, st.pop, st.picked, st.rule, st.gesture) = (on, None, None, None, None);
        }
        Msg::RuleOpen(k) => app.bar_edit.rule = if app.bar_edit.rule == k { None } else { k },
        Msg::RuleAdd(r) => {
            app.edit_bars("rule", |b| b.rules.push(r));
            app.bar_edit.rule = Some(app.settings.bars.rules.len() - 1);
        }
        Msg::RuleSet(k, r) => app.edit_bars("rule", |b| {
            if let Some(x) = b.rules.get_mut(k) {
                *x = r;
            }
        }),
        Msg::RuleOut(k) => {
            app.bar_edit.rule = None;
            app.edit_bars("rule", |b| {
                if k < b.rules.len() {
                    b.rules.remove(k);
                }
            });
        }
        Msg::GestureOpen(k) => app.bar_edit.gesture = if app.bar_edit.gesture == k { None } else { k },
        // "Leisten" under Geräte & Freunde, by another name.
        Msg::Set(bars::SCOPE_KEY, v) => return app.handle(crate::together::topic_msg("bars", v == "all")),
        Msg::Set(key, v) => {
            let st = &mut app.settings;
            match key {
                "gesture_two" => st.gesture_two = bars::gesture(key, Some(&v)).into(),
                "gesture_three" => st.gesture_three = bars::gesture(key, Some(&v)).into(),
                "gesture_pen" => st.gesture_pen = bars::gesture(key, Some(&v)).into(),
                bars::LEFT_KEY => st.left_handed = v == "1",
                _ => {}
            }
            app.bar_edit.gesture = None;
            app.keep_bars();
        }
    }
    Task::none()
}

/// The keyboard while the editor is open: Esc goes back a step, Ctrl+Z undoes.
pub fn key(app: &mut App, key: &Key, m: Modifiers) -> Task<Message> {
    let st = &mut app.bar_edit;
    match key.as_ref() {
        Key::Named(Named::Escape) => {
            if st.drag.take().is_some() || st.pop.take().is_some() {
            } else if st.sub != Sub::Main {
                st.sub = Sub::Main;
            } else if st.picked.take().is_some() {
            } else if st.rules {
                st.rules = false;
            } else {
                return update(app, Msg::Open(false));
            }
        }
        Key::Character("z") if m.command() => return update(app, Msg::Undo),
        _ => {}
    }
    Task::none()
}

/// The pen in use as a pen of its own.
pub(crate) fn pen_in_use(app: &App) -> Pen {
    let t = &app.tablet;
    let set = &t.inks[0];
    Pen { kind: t.pen.key().into(), color: set.ink() & 0x00FF_FFFF, width: set.width_now(), dash: t.dash }
}

/// A grabbed thing taps, starts, moves, is let go.
fn grab(app: &mut App, what: What, g: Grab) -> Task<Message> {
    // (The pointer is in the window, everything here in its [`room`].)
    let o = room(app).position();
    let inside = |at: Point| Point::new(at.x - o.x, at.y - o.y);
    let g = match g {
        Grab::Tap(r) => Grab::Tap(r),
        Grab::Start(at) => Grab::Start(inside(at)),
        Grab::Move(at) => Grab::Move(inside(at)),
        Grab::End(at) => Grab::End(inside(at)),
    };
    match g {
        Grab::Tap(_) => match what {
            What::Button(id) => return update(app, Msg::Pick(Some(id))),
            // Tapped, a tile goes to the bar's end (into the Fach whose settings are open).
            What::Tile(t) => {
                let b = t.button(map::platform(), en());
                let (open, before) = (app.bar_edit.picked.clone(), def(app).buttons.len());
                let mut id = String::new();
                app.edit_bar("in", |d| id = bl::tap_tile(d, b, open.as_deref()));
                // One there already, one with settings of its own: they open.
                if !id.is_empty() && (def(app).buttons.len() == before || t.own || matches!(t.kind, "fach" | "flow")) {
                    app.bar_edit.picked = Some(id);
                    app.bar_edit.sub = Sub::Main;
                }
            }
            What::Bar => {}
        },
        Grab::Start(at) | Grab::Move(at) => {
            let st = &mut app.bar_edit;
            // (Taken by Esc: the rest of the drag does nothing.)
            if matches!(g, Grab::Move(_)) && st.drag.is_none() {
                return Task::none();
            }
            if matches!(g, Grab::Start(_)) {
                st.pop = None;
                let keep = st.picked.clone().filter(|p| matches!(what, What::Tile(_)) && app.settings.bars.active().button(p).is_some_and(|b| b.kind == "fach"));
                app.bar_edit.picked = keep;
            }
            app.bar_edit.drag = Some((what, at));
        }
        Grab::End(at) => {
            if app.bar_edit.drag.take().is_none() {
                return Task::none();
            }
            drop_it(app, what, at);
        }
    }
    Task::none()
}

/// The window without what the iPad's rounded corners and its keyboard take: the editor lays out
/// in there (the drawer goes up while its search is typed in).
fn room(app: &App) -> Rectangle {
    let out = app.keep_out();
    Rectangle::new(Point::new(out.left, out.top), Size::new((app.window.width - out.left - out.right).max(1.0), (app.window.height - out.top - out.bottom).max(1.0)))
}

/// The editor's window.
fn window(app: &App) -> View {
    View { w: room(app).width, h: room(app).height, left_handed: app.settings.left_handed, english: en(), platform: map::platform() }
}

fn rect(a: Area) -> Rectangle {
    Rectangle::new(Point::new(a.x, a.y), Size::new(a.w, a.h))
}

fn dragged(what: &What) -> Option<Dragged> {
    match what {
        What::Tile(t) => Some(Dragged::New(t.button(map::platform(), en()))),
        What::Button(id) => Some(Dragged::Button(id.clone())),
        What::Bar => None,
    }
}

/// Where a dragged button or tile lands when let go at a point (core `bar_layout`).
pub fn land(app: &App, what: &What, at: Point) -> Land {
    dragged(what).map_or(Land::Out, |d| bl::land(def(app), &window(app), &d, app.bar_edit.picked.as_deref(), at.x, at.y))
}

fn drop_it(app: &mut App, what: What, at: Point) {
    let Some(d) = dragged(&what) else {
        let (pl, share) = bars::dock_at(room(app).width, room(app).height, at.x, at.y, bl::EDGE);
        let pl = if app.settings.left_handed { pl.mirrored() } else { pl };
        app.edit_bar("place", |d| {
            d.place = pl;
            if pl == Place::Float {
                d.at = share;
            }
        });
        return;
    };
    let (to, v) = (land(app, &what, at), window(app));
    let mut new = String::new();
    app.edit_bar("drop", |b| new = bl::drop(b, &v, d, &to));
    // A pen of its own, a Fach, an Ablauf: its settings open.
    if let What::Tile(t) = &what
        && !new.is_empty()
    {
        app.bar_edit.sub = Sub::Main;
        app.bar_edit.picked = (t.own || matches!(t.kind, "fach" | "flow")).then_some(new);
    }
}

/// The layout for the window as it is; `skip`: a button being dragged; `gap`: the one open for it.
pub fn geo(app: &App, skip: Option<&str>, gap: Option<(usize, usize)>) -> Geo {
    bl::layout(def(app), &window(app), skip, gap)
}

fn pop_rect(app: &App, g: &Geo) -> Option<Rectangle> {
    g.popover(def(app), &window(app), app.bar_edit.picked.as_ref()?).map(rect)
}

// --- the view -----------------------------------------------------------------------------------------

/// The page behind, dimmed; from the settings, a page to stand for it. A tap on it lets go of the
/// button picked.
pub fn scrim(app: &App) -> Element<'_, Message> {
    // (Darker than drawn: the GPU mixes in linear light.)
    let dark = container(Space::new()).width(Length::Fill).height(Length::Fill).style(|_: &Theme| container::Style { background: Some(alpha(Color::BLACK, 0.78).into()), ..Default::default() });
    let dark: Element<'_, Message> = iced::widget::opaque(mouse_area(dark).on_press(msg(Msg::Pick(None))));
    let page = app.show_settings || !matches!(app.screen, Screen::Notebook(_));
    let (w, h) = (room(app).width, room(app).height);
    if page {
        let sheet = (w * 0.48).min(620.0);
        let back = container(Space::new()).width(Length::Fill).height(Length::Fill).style(theme::chrome);
        iced::widget::stack![back, pin(canvas(Sheet).width(sheet).height(h)).x((w - sheet) / 2.0), dark].into()
    } else {
        dark
    }
}

/// The editor over it.
pub fn view(app: &App) -> Element<'_, Message> {
    let st = &app.bar_edit;
    let drag = st.drag.as_ref();
    let bar_moves = matches!(drag, Some((What::Bar, _)));
    let skip = match drag {
        Some((What::Button(id), _)) => Some(id.as_str()),
        _ => None,
    };
    let to = drag.filter(|_| !bar_moves).map(|(what, at)| land(app, what, *at));
    let gap = match &to {
        Some(Land::Gap { row, k }) => Some((*row, *k)),
        _ => None,
    };
    let g = geo(app, skip, gap);
    // The drawer's search is typed in on the iPad's keyboard, and the bar and a row of tiles don't
    // both fit over it: the drawer takes the room.
    let typing = app.keep_out().bottom > 120.0 && drag.is_none() && st.picked.is_none() && st.pop.is_none() && !st.rules;
    let search = typing.then(|| g.searching(&window(app))).flatten();
    let mut layers: Vec<Element<'_, Message>> = Vec::new();
    // The drawer (the button's settings lie over it; the rules take its place).
    layers.push(if st.rules && !bar_moves {
        rules_panel(app)
    } else if bar_moves {
        docks(app, &g)
    } else {
        drawer(app, search.unwrap_or(g.drawer))
    });
    // (While the bar moves there is only it, and where it can go.)
    layers.push(if bar_moves { Space::new().into() } else { head(app) });
    layers.push(if search.is_some() { Space::new().into() } else { the_bar(app, &g, to.as_ref()) });
    // The hint beside what is dragged.
    layers.push(hint(app, &g, to.as_ref()).unwrap_or_else(|| Space::new().into()));
    layers.push(match pop_rect(app, &geo(app, None, None)).filter(|_| !bar_moves && skip.is_none()) {
        Some(r) => popover(app, r),
        None => Space::new().into(),
    });
    layers.push(match st.pop {
        Some((what, at)) => {
            let o = room(app).position();
            let at = Rectangle { x: at.x - o.x, y: at.y - o.y, ..at };
            let card = match what {
                Pop::More => more_menu(app),
                Pop::NewBar => ui::compact(bars::STARTS.iter().map(|s| ui::item(if s.0 == "copy" { Glyph::Copy } else { Glyph::Toolbar }, if en() { s.2 } else { s.1 }, None, msg(Msg::Add(s.0)))).collect()),
            };
            iced::widget::stack![crate::widgets::dismiss(msg(Msg::Pop(None))), popup(at, card)].into()
        }
        None => Space::new().into(),
    });
    iced::widget::Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
}

fn round<'a>(g: Glyph, on: Option<Message>) -> button::Button<'a, Message> {
    let tint = if on.is_some() { p().text } else { alpha(p().muted, 0.5) };
    button(container(ui::glyph(g, tint, 20.0)).center(46)).padding(0).width(46).height(46).on_press_maybe(on).style(|_, status| {
        let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style { background: Some(if hover { p().surface_2 } else { p().surface }.into()), border: Border { color: p().border, width: 1.0, radius: theme::s().button.max(12.0).min(23.0).into() }, text_color: p().text, ..Default::default() }
    })
}

/// Undo and ⋯, the bars as tabs, "Fertig".
fn head(app: &App) -> Element<'_, Message> {
    let st = &app.bar_edit;
    let undo = container(round(Glyph::Undo, (!st.undo.is_empty()).then(|| msg(Msg::Undo)))).id(id("undo"));
    let more = container(crate::widgets::anchored(round(Glyph::More, Some(Message::Chrome(crate::editor::Msg::Hover))), |at| msg(Msg::Pop(Some((Pop::More, at)))))).id(id("more"));
    let mut tabs = Row::new().spacing(2).align_y(Alignment::Center);
    for b in &app.settings.bars.bars {
        let on = b.id == app.settings.bars.active().id;
        let words = text(crate::library::fit(&b.name, 16)).size(14.5).font(if on { theme::SANS_BOLD } else { theme::SANS_MEDIUM }).color(if on { p().chrome } else { p().text }).wrapping(text::Wrapping::None);
        tabs = tabs.push(container(button(container(words).center_y(36)).padding([0, 16]).height(36).on_press(msg(Msg::Bar(b.id.clone()))).style(move |_, status| button::Style {
            background: if on { Some(p().text.into()) } else if matches!(status, button::Status::Hovered) { Some(theme::tint(0.08).into()) } else { None },
            border: Border { radius: theme::s().button.min(18.0).into(), ..Default::default() },
            ..Default::default()
        })).id(id(&format!("bar-{}", b.id))));
    }
    if app.settings.bars.bars.len() < bars::MAX_BARS {
        let plus = button(container(ui::glyph(Glyph::Plus, p().text, 18.0)).center(36)).padding(0).on_press(Message::Chrome(crate::editor::Msg::Hover)).style(ui::item_style(false));
        tabs = tabs.push(container(crate::widgets::anchored(plus, |at| msg(Msg::Pop(Some((Pop::NewBar, at)))))).id(id("new")));
    }
    let tabs = container(scrollable(tabs).direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::hidden()))).padding(5).max_width((room(app).width - 330.0).max(140.0)).style(|_: &Theme| container::Style { background: Some(p().surface.into()), border: Border { color: p().border, width: 1.0, radius: theme::s().button.max(12.0).min(23.0).into() }, ..Default::default() });
    let done = container(button(container(text(theme::cased(tr("Fertig"))).size(14.5).font(theme::label_font())).center_y(46)).height(46).padding([0, 24]).on_press(msg(Msg::Open(false))).style(theme::accent_button)).id(id("done"));
    let line = row![container(row![undo, more].spacing(10)).width(Length::Fill), tabs, container(done).align_right(Length::Fill)].align_y(Alignment::Center);
    container(line).padding(Padding { top: 22.0, right: 24.0, bottom: 0.0, left: 24.0 }).width(Length::Fill).into()
}

/// The bar, big, each button to grab; the gap a dragged one would take.
fn the_bar<'a>(app: &'a App, g: &Geo, to: Option<&Land>) -> Element<'a, Message> {
    let d = def(app);
    let st = &app.bar_edit;
    let sk = bar_skin();
    let up = g.place.upright();
    let mut layers: Vec<Element<'a, Message>> = Vec::new();
    let shift = match &st.drag {
        // Moved by a grip: a small one follows the pointer.
        Some((What::Bar, _)) => None,
        _ => Some(()),
    };
    // (Always the same layers: what is under way keeps its grab, also the bar taken by a grip.)
    let mut frames: Vec<Element<'a, Message>> = Vec::new();
    let mut gap: Element<'a, Message> = Space::new().into();
    if shift.is_some() {
        for f in g.frames.iter().map(|f| rect(*f)) {
            let r = f.width.min(f.height) / 2.0;
            let room = container(Space::new()).width(f.width).height(f.height);
            let frame: Element<'a, Message> = if sk.form == n0te_core::look::BarForm::Pill {
                room.style(move |t: &Theme| {
                    let s = sk.frame(up, true)(t);
                    container::Style { border: Border { radius: theme::s().panel.min(r).into(), color: p().border, width: 1.0 }, ..s }
                })
                .into()
            } else {
                sk.framed(room, up, true)
            };
            frames.push(pin(iced::widget::opaque(frame)).x(f.x).y(f.y).into());
        }
        if let Some(r) = g.gap.map(rect) {
            let side = r.width.min(r.height) * if up { 0.72 } else { 0.86 };
            gap = pin(canvas(Dashes { color: p().accent, radius: side / 2.0, fill: None }).width(side).height(side)).x(r.center_x() - side / 2.0).y(r.center_y() - side / 2.0).into();
        }
    }
    // (A stack is as big as its first layer: each fills the window, also with nothing in it.)
    let full = |v: Vec<Element<'a, Message>>| -> Element<'a, Message> { iced::widget::Stack::with_children(v).width(Length::Fill).height(Length::Fill).into() };
    layers.push(full(frames));
    layers.push(gap);
    // Every button at its place in the list, dragged or not: the one under way keeps its grab.
    let mut buttons: Vec<Element<'a, Message>> = Vec::new();
    for b in d.buttons.iter().filter(|b| has(&b.kind)) {
        let at = g.rows.iter().flatten().find(|x| x.0 == b.id).map(|x| rect(x.1));
        let dragged = matches!(&st.drag, Some((What::Button(id), _)) if *id == b.id);
        let what = What::Button(b.id.clone());
        let (content, r): (Element<'a, Message>, Rectangle) = match (at, &st.drag) {
            _ if shift.is_none() => (Space::new().into(), Rectangle::default()),
            (_, Some((_, pt))) if dragged => (lifted(app, b), Rectangle::new(Point::new(pt.x - 33.0, pt.y - 45.0), Size::new(66.0, 66.0))),
            (Some(r), _) => {
                let lit = matches!(to, Some(Land::Fach(f)) if *f == b.id);
                (placed(app, b, g.k, st.picked.as_deref() == Some(b.id.as_str()), lit, r, up), r)
            }
            _ => (Space::new().into(), Rectangle::default()),
        };
        let grabbed = Grabbed { content: container(content).id(id(&format!("button-{}", b.id))).into(), on: Box::new(move |x| msg(Msg::Grab(what.clone(), x))), scrolls: false };
        buttons.push(pin(grabbed).x(r.x).y(r.y).into());
    }
    layers.push(full(buttons));
    // The grips, and a dragged bar.
    let grips: Vec<Element<'a, Message>> = g
        .grips
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let r = rect(*r);
            let dots = canvas(Dots { color: if shift.is_some() { sk.grip() } else { Color::TRANSPARENT } }).width(14).height(20);
            let mut c = container(dots).center_x(r.width.max(24.0)).center_y(r.height.max(24.0));
            if i == 0 {
                c = c.id(id("grip"));
            }
            pin(Grabbed { content: c.into(), on: Box::new(|x| msg(Msg::Grab(What::Bar, x))), scrolls: false }).x(r.x).y(r.y).into()
        })
        .collect();
    layers.push(full(grips));
    if let Some((What::Bar, at)) = &st.drag {
        let mut mini = Row::new().spacing(12).align_y(Alignment::Center);
        for b in d.buttons.iter().filter(|b| has(&b.kind) && !matches!(b.kind.as_str(), "divider" | "space" | "title" | "colors" | "widths" | "favourites")).take(7) {
            mini = mini.push(bar::icon(app, b, sk.bare(), 22.0));
        }
        let mini = container(sk.framed(container(mini).padding([18, 24]), false, true)).id(id("moving"));
        // (Held by its grip, whole in the window.)
        layers.push(pin(mini).x((at.x - 24.0).clamp(8.0, (room(app).width - 290.0).max(8.0))).y((at.y - 30.0).clamp(8.0, (room(app).height - 68.0).max(8.0))).into());
    }
    if let Some((What::Tile(t), at)) = &st.drag {
        let b = t.button(map::platform(), en());
        layers.push(pin(lifted_owned(app, b)).x(at.x - 33.0).y(at.y - 45.0).into());
    }
    full(layers)
}

/// A button lifted out of the bar: a light disc under the finger.
fn lifted<'a>(app: &'a App, b: &'a Button) -> Element<'a, Message> {
    lifted_owned(app, b.clone())
}
fn lifted_owned<'a>(app: &App, b: Button) -> Element<'a, Message> {
    let content = big_icon(app, &b, p().chrome, 26.0);
    container(content)
        .center(66)
        .style(|_: &Theme| container::Style { background: Some(p().text.into()), border: Border { radius: 33.0.into(), ..Default::default() }, shadow: Shadow { color: alpha(Color::BLACK, 0.5), offset: Vector::new(0.0, 10.0), blur_radius: 28.0 }, ..Default::default() })
        .into()
}

/// A button's picture in the editor (the groups get a sign of their own).
fn big_icon<'a>(app: &App, b: &Button, tint: Color, size: f32) -> Element<'a, Message> {
    match b.kind.as_str() {
        "title" => text("Aa").size(size * 0.7).font(theme::SANS_BOLD).color(tint).into(),
        _ => bar::icon(app, b, tint, size),
    }
}

fn dot<'a>(d: f32, c: Color, ring: bool) -> Element<'a, Message> {
    container(Space::new()).width(d).height(d).style(move |_: &Theme| container::Style { background: Some(c.into()), border: Border { color: if ring { p().text } else { Color::TRANSPARENT }, width: 2.0, radius: (d / 2.0).into() }, ..Default::default() }).into()
}

/// A button at its place in the big bar.
fn placed<'a>(app: &'a App, b: &'a Button, k: f32, picked: bool, lit: bool, r: Rectangle, up: bool) -> Element<'a, Message> {
    let sk = bar_skin();
    let pill = sk.form == n0te_core::look::BarForm::Pill;
    let d = def(app);
    let t = &app.tablet;
    let side = 52.0 * b.size.scale() * k;
    let line = |items: Vec<Element<'a, Message>>, gap: f32| -> Element<'a, Message> { if up { Column::with_children(items).spacing(gap).align_x(Alignment::Center).into() } else { Row::with_children(items).spacing(gap).align_y(Alignment::Center).into() } };
    let content: Element<'a, Message> = match b.kind.as_str() {
        "divider" => container(Space::new()).width(if up { 30.0 * k } else { 1.0 }).height(if up { 1.0 } else { 30.0 * k }).style(move |_: &Theme| container::Style { background: Some(if picked { p().accent } else if pill { p().border } else { alpha(sk.muted(), 0.5) }.into()), ..Default::default() }).into(),
        "space" => ui::glyph(Glyph::Gap, if picked { p().accent } else { alpha(sk.muted(), 0.6) }, 18.0 * k),
        "title" => {
            let title = match &app.screen {
                Screen::Notebook(s) => s.active_pane().nb.title(),
                _ => tr("Titel").to_string(),
            };
            sk.tray(text(crate::library::fit(&title, 12)).size(14.0 * k.max(0.8)).font(theme::SANS_BOLD).color(if picked { p().accent } else { p().text }).wrapping(text::Wrapping::None).into())
        }
        "colors" => sk.tray(line(t.set().colors().iter().take(usize::from(d.colors)).enumerate().map(|(i, c)| container(dot(if i == t.set().color { 28.0 } else { 24.0 } * k, crate::pages::argb(*c | 0xFF00_0000), i == t.set().color)).center(36.0 * k).into()).collect(), 2.0 * k)),
        "widths" => sk.tray(line(t.set().widths.iter().take(usize::from(d.widths)).map(|w| container(dot((4.0 + w * 2.2).min(24.0) * k, p().muted, false)).center(30.0 * k).into()).collect(), 2.0 * k)),
        _ => {
            let fach = b.kind == "fach";
            let solid = picked && b.pen.is_none();
            let tint = if pill { if solid { p().chrome } else { p().text } } else { sk.tint(solid, true) };
            let icon = big_icon(app, b, tint, if fach { 28.0 } else { 24.0 } * b.size.scale() * k);
            let ink = sk.pencils().then(|| bar::pencil_ink(app, b)).flatten();
            let index = d.buttons.iter().position(|x| x.id == b.id).unwrap_or(0);
            let unpainted = b.pen.is_some() && sk.form == n0te_core::look::BarForm::Blots;
            let art: Element<'a, Message> = if unpainted { icon } else { sk.art(icon, &b.id, index, ink, picked, side, side, iced::Vector::new(0.0, 1.0)) };
            let disc = container(art).center(side).style(move |_: &Theme| {
                let face = sk.face(solid, false, side);
                container::Style {
                    background: if solid && pill { Some(p().text.into()) } else if solid { face.background } else if picked { Some(sk.shade(0.2).into()) } else if fach && sk.pencils() { Some(sk.shade(0.14).into()) } else if fach { Some(p().surface_2.into()) } else { None },
                    border: Border { color: if lit { p().accent } else { Color::TRANSPARENT }, width: if lit { 2.0 } else { 0.0 }, radius: if fach { (side * 0.33).into() } else if pill { (side / 2.0).into() } else { face.border.radius } },
                    ..Default::default()
                }
            });
            if b.label {
                column![disc, text(crate::library::fit(&b.name(en()), 16)).size((11.0 * k).max(8.0)).color(sk.muted()).wrapping(text::Wrapping::None)].spacing(1).align_x(Alignment::Center).into()
            } else {
                disc.into()
            }
        }
    };
    container(content).center_x(r.width).center_y(r.height).into()
}

/// What letting go does, said beside the pointer.
fn hint<'a>(app: &'a App, g: &Geo, to: Option<&Land>) -> Option<Element<'a, Message>> {
    let (what, at) = app.bar_edit.drag.as_ref()?;
    let d = def(app);
    let name = match what {
        What::Bar => return None,
        What::Button(id) => d.button(id)?.name(en()),
        What::Tile(t) => t.name(en()).to_string(),
    };
    let words = match (what, to?) {
        (_, Land::Gap { .. }) => trf("Loslassen setzt „{}“ in die Lücke. Nach unten ziehen nimmt einen Knopf heraus.", &[&name]),
        (_, Land::Fach(f)) => trf("Loslassen legt „{}“ in „{}“.", &[&name, &d.button(f).map(|b| b.name(en())).unwrap_or_default()]),
        (What::Button(id), Land::Out) if d.button(id).is_some_and(|b| b.kind == bars::BACK) => tr("„Zurück“ bleibt in der Leiste.").to_string(),
        (What::Button(id), Land::Out) if d.stays(id) => tr("„Einstellungen“ bleibt, solange die Gliederung nicht in der Leiste ist.").to_string(),
        (What::Button(_), Land::Out) => trf("Loslassen nimmt „{}“ heraus.", &[&name]),
        _ => trf("Zieh „{}“ in die Leiste.", &[&name]),
    };
    let w = (words.chars().count() as f32 * 6.6 + 40.0).min(room(app).width - 48.0);
    let (x, y) = bl::hint_at(g.place, &g.frames, room(app).width, room(app).height, at.x, at.y, w);
    let pill = container(text(words).size(13).color(p().text)).padding([12, 18]).max_width(w + 8.0).style(|_: &Theme| container::Style { background: Some(p().surface.into()), border: Border { color: p().border, width: 1.0, radius: theme::s().panel.min(21.0).into() }, ..Default::default() });
    Some(pin(pill).x(x).y(y).into())
}

/// The bar taken by a grip: where it can dock, and that the middle lets it float.
fn docks<'a>(app: &'a App, _g: &Geo) -> Element<'a, Message> {
    let (w, h) = (room(app).width, room(app).height);
    let at = app.bar_edit.drag.as_ref().map(|d| d.1).unwrap_or_default();
    let to = bars::dock_at(w, h, at.x, at.y, bl::EDGE).0;
    let (lw, lh) = (w * 0.62, h * 0.62);
    let mut layers: Vec<Element<'a, Message>> = Vec::new();
    for pl in [Place::Top, Place::Bottom, Place::Left, Place::Right] {
        let r = match pl {
            Place::Top => Rectangle::new(Point::new((w - lw) / 2.0, 20.0), Size::new(lw, 62.0)),
            Place::Bottom => Rectangle::new(Point::new((w - lw) / 2.0, h - 82.0), Size::new(lw, 62.0)),
            Place::Left => Rectangle::new(Point::new(20.0, (h - lh) / 2.0), Size::new(66.0, lh)),
            _ => Rectangle::new(Point::new(w - 86.0, (h - lh) / 2.0), Size::new(66.0, lh)),
        };
        let on = pl == to;
        let zone = canvas(Dashes { color: if on { p().accent } else { p().muted }, radius: 31.0, fill: Some(if on { alpha(p().accent, 0.22) } else { alpha(p().surface, 0.4) }) }).width(r.width).height(r.height);
        let words = canvas(Turned { words: pl.name(en()), bold: on, turned: pl.upright() }).width(r.width).height(r.height);
        layers.push(pin(iced::widget::stack![zone, words]).x(r.x).y(r.y).into());
    }
    let says = container(text(tr("Am Griff ziehen. In der Mitte loslassen lässt die Leiste frei schweben, sie wird dann kleiner und weicht dem Stift aus.")).size(14).color(p().text)).padding([18, 22]).width(360).style(move |_: &Theme| container::Style { background: Some(alpha(p().surface, 0.96).into()), border: Border { color: if to == Place::Float { p().accent } else { p().border }, width: 1.0, radius: theme::s().panel.min(22.0).into() }, ..Default::default() });
    layers.push(pin(says).x((w - 360.0) / 2.0).y(h * 0.62).into());
    iced::widget::Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
}

/// The drawer: "knöpfe", the tabs, the search, the tiles, Fach and Ablauf.
fn drawer<'a>(app: &'a App, area: Area) -> Element<'a, Message> {
    let st = &app.bar_edit;
    let r = rect(area);
    let (pad, gap) = if r.height < 220.0 { (12.0, 8.0) } else { (20.0, 14.0) };
    let wide = r.width > 900.0;
    let tab = |label: &str, on: bool, t: Option<Tab>| -> Element<'a, Message> {
        button(container(text(label.to_string()).size(13.5).font(if on { theme::SANS_BOLD } else { theme::SANS }).color(if on { p().text } else { p().muted }).wrapping(text::Wrapping::None)).center_y(38)).height(38).padding([0, 14]).on_press(msg(Msg::Tab(t))).style(move |_, status| button::Style { background: if on || matches!(status, button::Status::Hovered) { Some(p().surface_2.into()) } else { None }, border: Border { radius: theme::s().button.min(19.0).into(), ..Default::default() }, ..Default::default() }).into()
    };
    let mut tabs = row![tab(tr("Alle"), st.tab.is_none(), None)].spacing(2);
    for t in Tab::ALL {
        // (n0te Laptop has no pens: no tab without a tile.)
        if !bars::tiles(Some(t), "", map::platform()).is_empty() {
            tabs = tabs.push(tab(t.name(en()), st.tab == Some(t), Some(t)));
        }
    }
    // (As narrow as a phone, or beside a bar at the side: the tabs get a line of their own.)
    let narrow = r.width < 520.0 && r.height >= 240.0;
    let search = text_input(tr("Suchen"), &st.query).on_input(|q| msg(Msg::Query(q))).padding(Padding { top: 11.0, bottom: 11.0, left: 42.0, right: if st.query.is_empty() { 14.0 } else { 40.0 } }).size(14).width(if narrow { Length::Fill } else { (if wide { 250.0 } else { 170.0 }).into() }).style(|t: &Theme, s| { let f = theme::field(t, s); text_input::Style { border: Border { radius: theme::s().button.min(21.0).into(), ..f.border }, ..f } });
    let mut search = iced::widget::stack![search, container(ui::glyph(Glyph::Search, p().muted, 16.0)).padding(Padding { left: 16.0, ..Padding::ZERO }).center_y(Length::Fill)];
    if !st.query.is_empty() {
        let clear = button(ui::glyph(Glyph::Close, p().muted, 14.0)).padding(9).on_press(msg(Msg::Query(String::new()))).style(theme::ghost);
        search = search.push(container(container(clear).id(id("clear"))).padding(Padding { right: 5.0, ..Padding::ZERO }).align_right(Length::Fill).center_y(Length::Fill));
    }
    let tabs = scrollable(tabs).direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::hidden())).width(Length::Fill);
    let top: Element<'a, Message> = if narrow {
        column![search, tabs].spacing(10).into()
    } else {
        let mut top = row![].spacing(14).align_y(Alignment::Center);
        if r.width > 800.0 {
            top = top.push(theme::heading(tr("knöpfe"), 28.0));
        }
        top.push(tabs).push(search).into()
    };
    let tiles = bars::tiles(st.tab, &st.query, map::platform());
    // Fach and Ablauf stand beside the tiles; in a narrow drawer among them.
    let q = st.query.trim().to_lowercase();
    let specials: Vec<Tile> = ["fach", "flow"].iter().filter_map(|k| bars::kind(k)).filter(|k| q.is_empty() || k.name(en()).to_lowercase().contains(&q)).map(|k| Tile { kind: k.id, pen: None, name: k.name, glyph: k.glyph, own: false }).collect();
    let side = if wide { 230.0 } else { 0.0 };
    let cols = (((r.width - 48.0 - side) / 118.0) as usize).clamp(2, 12);
    let all: Vec<Tile> = if wide { tiles } else { specials.iter().cloned().chain(tiles).collect() };
    let lines = all.len().div_ceil(cols);
    let scrolls = lines as f32 * 100.0 > r.height - if narrow { 134.0 } else { 86.0 };
    let mut grid = Column::new().spacing(10);
    for chunk in all.chunks(cols) {
        let mut line = Row::new().spacing(10);
        for t in chunk {
            line = line.push(tile(app, t.clone(), scrolls));
        }
        for _ in chunk.len()..cols {
            line = line.push(Space::new().width(Length::Fill));
        }
        grid = grid.push(line);
    }
    if all.is_empty() {
        grid = grid.push(ui::note(tr("Kein Knopf heißt so")));
    }
    let list = scrollable(container(grid).padding(Padding { right: if scrolls { 12.0 } else { 0.0 }, ..Padding::ZERO })).direction(theme::thin()).style(theme::scroll_thin).width(Length::Fill).height(Length::Fill);
    let mut body = row![list].spacing(16);
    if wide {
        let mut right = Column::new().spacing(10).width(side);
        for t in specials {
            right = right.push(special(app, t));
        }
        body = body.push(right);
    }
    let card = container(column![top, body].spacing(gap)).padding([pad, 24.0]).width(r.width).height(r.height).style(|t: &Theme| { let s = ui::menu_style(t); container::Style { border: Border { radius: theme::s().panel.min(32.0).into(), ..s.border }, ..s } });
    pin(container(iced::widget::opaque(card)).id(id("drawer"))).x(r.x).y(r.y).into()
}

/// Whether a tile's button is in the bar already (kinds that stand there once).
fn inside(app: &App, t: &Tile) -> bool {
    t.pen.is_none() && bars::kind(t.kind).is_some_and(|k| !k.many || k.id == "pen") && def(app).buttons.iter().any(|b| (b.kind == t.kind && b.pen.is_none()) || b.inner.iter().any(|i| i.kind == t.kind))
}

/// A tile: its icon and name; dashed and dim while its button is in the bar.
fn tile<'a>(app: &'a App, t: Tile, scrolls: bool) -> Element<'a, Message> {
    let there = inside(app, &t);
    let taken = matches!(&app.bar_edit.drag, Some((What::Tile(d), _)) if *d == t);
    let tint = if there || taken { alpha(p().muted, 0.6) } else { p().text };
    let icon: Element<'a, Message> = match (&t.pen, t.own) {
        (Some(pen), false) => crate::tablet::toolbar::pen_mark(pen, 30.0),
        _ => ui::glyph(if t.kind == "title" { Glyph::Text } else { t.glyph }, tint, 24.0),
    };
    let words = text(t.name(en()).to_string()).size(12.5).color(if there { alpha(p().muted, 0.8) } else { p().text }).align_x(iced::alignment::Horizontal::Center);
    let face = container(column![container(icon).center_y(34), words].spacing(4).align_x(Alignment::Center)).center_x(Length::Fill).center_y(90);
    let dashed: Element<'a, Message> = if there { canvas(Dashes { color: p().border, radius: theme::s().card.min(20.0), fill: None }).width(Length::Fill).height(90).into() } else { container(Space::new()).width(Length::Fill).height(90).style(|_: &Theme| container::Style { background: Some(p().surface_2.into()), border: Border { radius: theme::s().card.min(20.0).into(), ..Default::default() }, ..Default::default() }).into() };
    let name = if t.own { "own".to_string() } else { t.pen.as_ref().map_or(t.kind.to_string(), |x| x.kind.to_lowercase()) };
    let what = What::Tile(t);
    let content = container(iced::widget::stack![dashed, face]).width(Length::Fill).height(90).id(id(&format!("tile-{name}")));
    Grabbed { content: content.into(), on: Box::new(move |g| msg(Msg::Grab(what.clone(), g))), scrolls }.into()
}

/// How much text colour the small round faces take on (Fach, Ablauf, a step's number). Never the
/// border colour: some designs draw their lines as dark as their text.
const PUCK: f32 = 0.12;

/// Fach and Ablauf: what each is.
fn special<'a>(app: &'a App, t: Tile) -> Element<'a, Message> {
    let b = t.button(map::platform(), en());
    let about = if t.kind == "fach" { tr("Mehrere Knöpfe hinter einem") } else { tr("Mehrere Schritte mit einem Tipp") };
    let icon = container(bar::icon(app, &b, p().text, 28.0)).center(52).style(|_: &Theme| container::Style { background: Some(theme::tint(PUCK).into()), border: Border { radius: 17.0.into(), ..Default::default() }, ..Default::default() });
    let words = column![text(t.name(en()).to_string()).size(14.5).font(theme::SANS_BOLD).color(p().text), text(about).size(12).color(p().muted)].spacing(2);
    let face = container(row![icon, words].spacing(14).align_y(Alignment::Center)).padding([0, 16]).width(Length::Fill).center_y(Length::Fill).style(|_: &Theme| container::Style { background: Some(p().surface_2.into()), border: Border { radius: theme::s().card.min(20.0).into(), ..Default::default() }, ..Default::default() });
    let kind = t.kind;
    let what = What::Tile(t);
    container(Grabbed { content: container(face).id(id(&format!("tile-{kind}"))).height(Length::Fill).into(), on: Box::new(move |g| msg(Msg::Grab(what.clone(), g))), scrolls: false }).height(Length::Fill).max_height(126).into()
}

// --- the ⋯ menu ------------------------------------------------------------------------------------------

fn more_menu(app: &App) -> Element<'_, Message> {
    let d = def(app);
    let place = bar::place(app, d);
    let cell = |pl: Place, g: Glyph, label: &str| container(ui::icon_cell(g, label, place == pl, false, Some(msg(Msg::Place(pl))))).id(id(&format!("place-{}", pl.key()))).into();
    let rows_at = Rows::ALL.iter().position(|r| *r == d.rows).unwrap_or(2);
    let slides = d.fit.slides(false) || (d.rows == Rows::One && d.fit != Fit::Wrap);
    let mut v: Vec<Element<'_, Message>> = vec![
        container(text_input(tr("Name der Leiste"), &d.name).on_input(|s| msg(Msg::Rename(s))).padding([9, 14]).size(14).style(theme::field)).padding([4, 12]).into(),
        ui::icon_row(vec![cell(Place::Top, Glyph::UpArrow, tr("Oben")), cell(Place::Bottom, Glyph::DownArrow, tr("Unten")), cell(Place::Left, Glyph::ArrowLeft, tr("Links")), cell(Place::Right, Glyph::ArrowRight, tr("Rechts")), cell(Place::Float, Glyph::Grip, tr("Schwebt"))]),
        ui::seg(&[tr("Eine Reihe"), tr("Zwei"), tr("Wenn nötig")], rows_at, |i| msg(Msg::Rows(Rows::ALL[i.min(2)])), Some(&|i| id(&format!("rows-{i}")))),
        ui::seg(&[tr("Schieben"), tr("Umbrechen")], usize::from(!slides), |i| msg(Msg::Fit(if i == 0 { Fit::Scroll } else { Fit::Wrap })), Some(&|i| id(&format!("fit-{i}")))),
        ui::switch_item(None, tr("Eingeklappt"), d.folded, msg(Msg::Folded(!d.folded))),
        ui::switch_item(None, tr("Beim Schreiben weg"), d.hide_writing, msg(Msg::HideWriting(!d.hide_writing))),
        ui::switch_item(None, tr("Überall gleich"), app.settings.bars_scope == "all", msg(Msg::Set(bars::SCOPE_KEY, if app.settings.bars_scope == "all" { "device" } else { "all" }.into()))),
        container(ui::item_more(Glyph::Toolbar, tr("Regeln und Gesten"), None, msg(Msg::Rules(true)))).id(id("rules")).into(),
        ui::divider(),
    ];
    let act = |g: Glyph, label: &str, danger: bool, name: &str, m: Msg| container(ui::icon_cell(g, label, false, danger, Some(msg(m)))).id(id(name)).into();
    let mut acts = vec![act(Glyph::Share, tr("Teilen"), false, "share", Msg::Share), act(Glyph::Folder, tr("Öffnen"), false, "load", Msg::Load), act(Glyph::Undo, tr("Zurücksetzen"), false, "reset", Msg::Reset)];
    if app.settings.bars.bars.len() > 1 {
        acts.push(act(Glyph::Trash, tr("Löschen"), true, "remove-bar", Msg::RemoveBar));
    }
    v.push(ui::icon_row(acts));
    ui::compact(v)
}

// --- a button's settings -------------------------------------------------------------------------------------

/// A row "Tippen … Auswählen ›".
fn line<'a>(label: &str, value: String, on: Msg) -> Element<'a, Message> {
    let r = row![text(label.to_string()).size(14).color(p().muted).width(Length::Fill), text(value).size(14).font(theme::SANS_BOLD).color(p().text).wrapping(text::Wrapping::None), ui::glyph(Glyph::Forward, p().muted, 14.0)].spacing(10).align_y(Alignment::Center);
    button(container(r).center_y(38)).padding([0, 8]).width(Length::Fill).on_press(msg(on)).style(ui::item_style(false)).into()
}

fn rule_line<'a>() -> Element<'a, Message> {
    container(Space::new()).width(Length::Fill).height(1).style(|_: &Theme| container::Style { background: Some(p().border.into()), ..Default::default() }).into()
}

fn caption<'a>(t: &str) -> Element<'a, Message> {
    text(t.to_string()).size(13).font(theme::SANS_BOLD).color(p().muted).into()
}

/// A choice ticked, in the popover.
fn check<'a>(g: Option<Glyph>, title: &str, on: bool, m: Msg) -> Element<'a, Message> {
    let mut r = Row::new().spacing(14).align_y(Alignment::Center);
    if let Some(g) = g {
        r = r.push(ui::glyph(g, if on { p().accent } else { alpha(p().text, 0.85) }, 19.0));
    }
    r = r.push(text(title.to_string()).size(14).color(if on { p().accent } else { p().text }).width(Length::Fill));
    if on {
        r = r.push(ui::glyph(Glyph::Check, p().accent, 16.0));
    }
    button(container(r).center_y(40)).padding([0, 6]).width(Length::Fill).on_press(msg(m)).style(ui::item_style(false)).into()
}

/// The settings of the picked button, hanging from it (a notch points at it).
fn popover(app: &App, r: Rectangle) -> Element<'_, Message> {
    let Some(b) = app.bar_edit.picked.as_ref().and_then(|i| def(app).button(i)) else { return Space::new().into() };
    let (body, foot) = match app.bar_edit.sub {
        Sub::Main => (pop_main(app, b), pop_foot(b, def(app).stays(&b.id))),
        Sub::Event(e) => (pop_event(b, e), None),
        Sub::NewStep => (pop_new_step(app), None),
        Sub::Step(k) => (pop_step(app, b, k), None),
    };
    let g = geo(app, None, None);
    let under = g.place != Place::Bottom;
    // The foot stays in sight while the rest scrolls (in a low window).
    let round = theme::s().panel.min(26.0) - 1.0;
    let bottom = if foot.is_some() { FOOT + 14.0 } else { 18.0 };
    let list = scrollable(container(body).padding(Padding { top: 18.0, right: 20.0, bottom, left: 20.0 })).direction(theme::thin()).style(theme::scroll_thin);
    let foot: Element<'_, Message> = match foot {
        // (What scrolls under it fades out: a row is never cut hard.)
        Some(f) => {
            let fade = container(Space::new()).width(Length::Fill).height(28).style(|t: &Theme| {
                let c = match ui::menu_style(t).background {
                    Some(iced::Background::Color(c)) => c,
                    _ => p().surface,
                };
                container::Style { background: Some(iced::gradient::Linear::new(0.0).add_stop(0.0, c).add_stop(1.0, Color { a: 0.0, ..c }).into()), ..Default::default() }
            });
            let foot = iced::widget::opaque(container(f).padding([0, 20]).width(Length::Fill).center_y(FOOT).style(move |t: &Theme| container::Style { border: Border { radius: iced::border::bottom(round), ..Default::default() }, shadow: Shadow::default(), ..ui::menu_style(t) }));
            container(column![fade, foot]).align_bottom(Length::Fill).into()
        }
        None => Space::new().into(),
    };
    let card = container(iced::widget::stack![list, foot]).padding(1).width(r.width).max_height(r.height).style(|t: &Theme| { let s = ui::menu_style(t); container::Style { border: Border { radius: theme::s().panel.min(26.0).into(), color: p().border, width: 1.0 }, shadow: Shadow { color: alpha(Color::BLACK, 0.5), offset: Vector::new(0.0, 16.0), blur_radius: 40.0 }, ..s } });
    let card = container(iced::widget::opaque(card)).id(id("popover"));
    // (Over a bar at the foot it stands on the bar: its lower edge stays.)
    let card: Element<'_, Message> = if under { card.into() } else { container(card).height(r.height).align_bottom(r.height).into() };
    let at = g.rows.iter().flatten().find(|x| Some(&x.0) == app.bar_edit.picked.as_ref()).map(|x| rect(x.1)).unwrap_or_default();
    let notch: Element<'_, Message> = if g.place.upright() {
        Space::new().into()
    } else {
        let y = if under { r.y - 9.0 } else { r.y + r.height };
        pin(canvas(Notch { up: under }).width(20).height(10)).x((at.center_x() - 10.0).clamp(r.x + 20.0, r.x + r.width - 40.0)).y(y).into()
    };
    iced::widget::stack![pin(card).x(r.x).y(r.y), notch].into()
}

/// A pen's sample, colours, kinds and width; `set` tells of the pen changed.
fn pen_rows<'a>(app: &'a App, pen: &Pen, set: impl Fn(Pen) -> Msg + Clone + 'a) -> Vec<Element<'a, Message>> {
    let t = &app.tablet;
    let set_of = &t.inks[usize::from(pen.marker())];
    let mut colours: Vec<u32> = set_of.colors().iter().map(|c| c & 0x00FF_FFFF).collect();
    for c in t.recent.iter().map(|c| c & 0x00FF_FFFF).take(5) {
        if !colours.contains(&c) {
            colours.push(c);
        }
    }
    if !colours.contains(&pen.color) {
        colours.insert(0, pen.color);
    }
    let mut dots = Row::new().spacing(0);
    for c in colours {
        let on = c == pen.color;
        let m = msg(set(Pen { color: c, ..pen.clone() }));
        dots = dots.push(ui::swatch(crate::pages::argb(c | 0xFF00_0000), on).on_press(m));
    }
    const KINDS: [&str; 5] = ["FOUNTAIN", "BALLPOINT", "PENCIL", "BRUSH", "MARKER"];
    let mut kinds = Row::new().spacing(4);
    for k in KINDS {
        let on = pen.kind == k;
        let new = bl::pen_as(pen, k);
        let name = new.kind_name(en());
        let mark = crate::tablet::toolbar::pen_mark(&new, 26.0);
        let words = text(name).size(10).color(if on { p().text } else { p().muted }).wrapping(text::Wrapping::None);
        kinds = kinds.push(container(button(container(column![mark, words].spacing(2).align_x(Alignment::Center)).center_x(Length::Fill)).padding([6, 2]).width(Length::Fill).on_press(msg(set(new))).style(theme::option(on))).width(Length::Fill).id(id(&format!("pen-{}", k.to_lowercase()))));
    }
    let max = if pen.marker() { 30.0 } else { 14.0 };
    let (pen2, set2) = (pen.clone(), set.clone());
    let width = row![text(tr("Breite")).size(14).color(p().muted).width(64), ui::slider((0.4_f32).ln()..=(max as f32).ln(), pen.width.clamp(0.4, max).ln(), move |v| msg(set2(Pen { width: (v.exp() * 20.0).round() / 20.0, ..pen2.clone() }))), text(pen.mm(en())).size(12).font(theme::meta_font()).color(p().text).width(62).align_x(iced::alignment::Horizontal::Right)].spacing(10).align_y(Alignment::Center);
    vec![dots.wrap().into(), kinds.into(), container(width).center_y(40).into()]
}

fn pop_main<'a>(app: &'a App, b: &'a Button) -> Element<'a, Message> {
    let d = def(app);
    let Some(k) = b.kind() else { return Space::new().into() };
    let mut col = Column::new().spacing(10);
    // On top: a pen's line on paper, a name to write, what it is.
    if let Some(pen) = &b.pen {
        col = col.push(container(canvas(Sample { pen: pen.clone() }).width(Length::Fill).height(84)).id(id("sample")));
    }
    let shown = b.name(en());
    let sub = match (&b.pen, b.kind.as_str()) {
        (Some(pen), _) => Some(pen.mm(en())),
        (_, "flow") => Some(b.steps_line(en())),
        (_, "fach") => Some(tr("Mehrere Knöpfe hinter einem").to_string()),
        _ if !b.name.is_empty() => Some(k.name(en()).to_string()),
        _ => None,
    };
    let name: Element<'a, Message> = if k.plain && b.kind != "back" {
        text(shown.clone()).size(18).font(theme::SANS_BOLD).color(p().text).into()
    } else {
        // (The name itself is the field: emptied, the button's own name comes back.)
        text_input(&shown, &b.name).on_input(|s| msg(Msg::Name(s))).size(18).padding([2, 0]).font(theme::SANS_BOLD).style(|_, _| text_input::Style { background: Color::TRANSPARENT.into(), border: Border::default(), icon: p().muted, placeholder: p().text, value: p().text, selection: alpha(p().accent, 0.4) }).id(id("name")).into()
    };
    let mut words = column![name].spacing(0);
    if let Some(s) = sub {
        words = words.push(text(s).size(12.5).color(p().muted));
    }
    let mut top = Row::new().spacing(14).align_y(Alignment::Center);
    if b.pen.is_none() && !matches!(b.kind.as_str(), "colors" | "widths") {
        top = top.push(container(big_icon(app, b, p().text, 24.0)).center(46).style(|_: &Theme| container::Style { background: Some(p().surface_2.into()), border: Border { radius: 15.0.into(), ..Default::default() }, ..Default::default() }));
    }
    top = top.push(words.width(Length::Fill)).push(ui::glyph(Glyph::Pen, if k.plain { Color::TRANSPARENT } else { p().muted }, 15.0));
    col = col.push(top);
    // What is its own.
    if b.kind == "pen" {
        if let Some(pen) = &b.pen {
            for e in pen_rows(app, pen, Msg::Pen) {
                col = col.push(e);
            }
        }
        // The pen as it is in use, or one of its own.
        if b.pen.is_none() || b.id == "pen" {
            col = col.push(switch_line(tr("Eigener Stift"), b.pen.is_some(), Msg::OwnPen(b.pen.is_none())));
        }
    }
    match b.kind.as_str() {
        "colors" => col = col.push(count(tr("Farben in der Leiste"), d.colors, toolbar::MAX_COLORS, Msg::Colors)),
        "widths" => col = col.push(count(tr("Breiten in der Leiste"), d.widths, toolbar::MAX_WIDTHS, Msg::Widths)),
        "timer" => {
            col = col.push(minutes(b.minutes(), Msg::Minutes));
        }
        "fach" => {
            let mut cells = Row::new().spacing(8);
            for i in &b.inner {
                let words = text(crate::library::fit(&i.name(en()), 11)).size(10.5).color(p().text).wrapping(text::Wrapping::None);
                let face = container(column![container(big_icon(app, i, p().text, 24.0)).center_y(30), words].spacing(4).align_x(Alignment::Center)).center_x(76).center_y(74).style(|_: &Theme| container::Style { background: Some(p().surface_2.into()), border: Border { radius: 16.0.into(), ..Default::default() }, ..Default::default() });
                let out = button(container(ui::glyph(Glyph::Close, p().text, 11.0)).center(22)).padding(0).on_press(msg(Msg::InnerOut(i.id.clone()))).style(|_, _| button::Style { background: Some(theme::tint(PUCK).into()), border: Border { radius: 11.0.into(), ..Default::default() }, ..Default::default() });
                cells = cells.push(iced::widget::stack![face, container(out).align_right(Length::Fill).padding(2)].width(76).height(74));
            }
            let full = b.inner.len() >= bars::MAX_INNER;
            col = col.push(cells.wrap().vertical_spacing(8)).push(text(if full { tr("Voll: acht Knöpfe passen in ein Fach") } else { tr("Noch einen Knopf hineinziehen") }).size(12.5).color(p().muted));
        }
        "flow" => {
            let mut list = Column::new().spacing(8);
            for (i, s) in b.steps.iter().enumerate() {
                let n = container(text((i + 1).to_string()).size(12).font(theme::SANS_BOLD).color(p().text)).center(24).style(|_: &Theme| container::Style { background: Some(theme::tint(PUCK).into()), border: Border { radius: 12.0.into(), ..Default::default() }, ..Default::default() });
                let r = row![n, text(s.name(&app.settings.bars, en())).size(13.5).color(p().text).width(Length::Fill).wrapping(text::Wrapping::None), ui::glyph(s.glyph(), p().muted, 17.0)].spacing(12).align_y(Alignment::Center);
                list = list.push(container(button(container(r).center_y(42)).padding([0, 12]).width(Length::Fill).on_press(msg(Msg::Sub(Sub::Step(i)))).style(|_, status| button::Style { background: Some(if matches!(status, button::Status::Hovered) { p().border } else { p().surface_2 }.into()), border: Border { radius: 14.0.into(), ..Default::default() }, ..Default::default() })).id(id(&format!("step-{i}"))));
            }
            if b.steps.len() < bars::MAX_STEPS {
                let plus = row![ui::glyph(Glyph::Plus, p().accent, 18.0), text(tr("Schritt")).size(14).font(theme::SANS_BOLD).color(p().accent)].spacing(10).align_y(Alignment::Center);
                list = list.push(container(button(container(plus).center_y(36)).padding([0, 12]).on_press(msg(Msg::Sub(Sub::NewStep))).style(ui::item_style(true))).id(id("add-step")));
            }
            col = col.push(list);
        }
        _ => {}
    }
    let events = Event::of(k);
    if !events.is_empty() {
        let mut list = Column::new();
        for (i, e) in events.iter().enumerate() {
            if i > 0 {
                list = list.push(rule_line());
            }
            list = list.push(container(line(e.name(en()), bars::action_name(k, b.action(*e), en()), Msg::Sub(Sub::Event(*e)))).id(id(&format!("event-{}", e.key()))));
        }
        col = col.push(column![caption(tr("Was passiert beim")), list].spacing(6));
    }
    if !matches!(b.kind.as_str(), "divider" | "space" | "title" | "colors" | "widths" | "favourites") {
        let at = bars::Size::ALL.iter().position(|s| *s == b.size).unwrap_or(1);
        let seg = container(ui::seg(&["S", "M", "L"], at, |i| msg(Msg::Size(bars::Size::ALL[i.min(2)])), Some(&|i| id(&format!("size-{i}"))))).width(170);
        col = col.push(row![text(tr("Größe")).size(14).color(p().muted).width(Length::Fill), seg].align_y(Alignment::Center));
        col = col.push(container(switch_line(tr("Name darunter"), b.label, Msg::Label(!b.label))).id(id("label")));
    }
    // Which row it goes in when there are two.
    if d.rows != Rows::One {
        let seg = container(ui::seg(&[tr("Oben"), tr("Unten")], usize::from(b.lower), |i| msg(Msg::Lower(i == 1)), Some(&|i| id(&format!("row-{i}"))))).width(170);
        col = col.push(row![text(tr("Reihe")).size(14).color(p().muted).width(Length::Fill), seg].align_y(Alignment::Center));
    }
    col.into()
}

/// How high the foot of a button's settings is.
const FOOT: f32 = 60.0;

/// "Verdoppeln" and "Herausnehmen".
fn pop_foot<'a>(b: &Button, stays: bool) -> Option<Element<'a, Message>> {
    let k = b.kind()?;
    let mut foot = Row::new().align_y(Alignment::Center);
    if k.many && b.kind != "divider" && b.kind != "space" {
        foot = foot.push(container(ui::btn(tr("Verdoppeln"), Kind::Secondary).on_press(msg(Msg::Duplicate))).id(id("duplicate")));
    }
    foot = foot.push(Space::new().width(Length::Fill));
    if b.kind == bars::BACK {
        foot = foot.push(text(tr("Bleibt immer in der Leiste")).size(12.5).color(p().muted));
    } else if stays {
        foot = foot.push(text(tr("Bleibt, solange die Gliederung fehlt")).size(12.5).color(p().muted));
    } else {
        let out = row![ui::glyph(Glyph::Trash, p().accent, 16.0), text(tr("Herausnehmen")).size(14).font(theme::SANS_BOLD).color(p().accent)].spacing(8).align_y(Alignment::Center);
        foot = foot.push(container(button(out).padding([10, 8]).on_press(msg(Msg::TakeOut)).style(ui::item_style(true))).id(id("out")));
    }
    Some(foot.into())
}

fn switch_line<'a>(label: &str, on: bool, m: Msg) -> Element<'a, Message> {
    button(row![text(label.to_string()).size(14).color(p().muted).width(Length::Fill), ui::switch(on)].align_y(Alignment::Center)).padding([4, 0]).width(Length::Fill).on_press(msg(m)).style(ui::item_style(false)).into()
}

/// A number with − and +.
fn count<'a>(label: &str, n: u8, max: u8, set: fn(u8) -> Msg) -> Element<'a, Message> {
    row![text(label.to_string()).size(14).color(p().muted).width(Length::Fill), rows::counter(&n.to_string(), (n > 1).then(|| msg(set(n - 1))), (n < max).then(|| msg(set(n + 1))))].align_y(Alignment::Center).into()
}

/// A timer's minutes to pick.
fn minutes<'a>(now: u32, set: impl Fn(u32) -> Msg) -> Element<'a, Message> {
    let mut r = Row::new().spacing(6);
    for m in bars::MINUTES {
        r = r.push(ui::small_choice(&trf("{} min", &[&m]), m == now).on_press(msg(set(m))));
    }
    r.wrap().vertical_spacing(6).into()
}

fn back<'a>(title: &str, to: Sub) -> Element<'a, Message> {
    ui::back_item(title, msg(Msg::Sub(to)))
}

/// "Was passiert beim Halten": its choices.
fn pop_event<'a>(b: &'a Button, e: Event) -> Element<'a, Message> {
    let Some(k) = b.kind() else { return Space::new().into() };
    let mut col = column![back(e.name(en()), Sub::Main)];
    for a in bars::choices(k, e) {
        col = col.push(container(check(None, &bars::action_name(k, a, en()), b.action(e) == a, Msg::Action(e, a))).id(id(&format!("action-{a}"))));
    }
    col.into()
}

fn pop_new_step(app: &App) -> Element<'_, Message> {
    let mut col = column![back(tr("Schritt"), Sub::Main)];
    for (kind, de, e) in bars::STEPS {
        // (Nothing to switch to with one bar; no pens on the laptop.)
        if (*kind == "bar" && app.settings.bars.bars.len() < 2) || (*kind == "pen" && !has("pen")) {
            continue;
        }
        let step = match *kind {
            "page" => Step::new("page", ""),
            "pen" => Step { pen: Some(pen_in_use(app)), ..Step::new("pen", "") },
            "timer" => Step::new("timer", "25"),
            "tool" => Step::new("tool", if has("pen") { "eraser" } else { "undo" }),
            "bar" => Step::new("bar", app.settings.bars.bars.iter().find(|b| b.id != app.settings.bars.active).map_or("", |b| &b.id)),
            k => Step::new(k, ""),
        };
        let g = step.glyph();
        col = col.push(container(check(Some(g), if en() { e } else { de }, false, Msg::StepAdd(step))).id(id(&format!("new-step-{kind}"))));
    }
    col.into()
}

/// A step's own: its paper, pen, minutes, button or bar; earlier, later, out.
fn pop_step<'a>(app: &'a App, b: &'a Button, k: usize) -> Element<'a, Message> {
    let Some(s) = b.steps.get(k) else { return Space::new().into() };
    let mut col = column![back(&s.name(&app.settings.bars, en()), Sub::Main)].spacing(2);
    let with = |arg: &str| Step { arg: arg.to_string(), ..s.clone() };
    match s.kind.as_str() {
        "page" => {
            for (key, de, e) in bars::PAPERS {
                col = col.push(check(None, if en() { e } else { de }, s.arg == *key, Msg::StepSet(k, with(key))));
            }
        }
        "timer" => col = col.push(container(minutes(s.arg.parse().unwrap_or(25), |m| Msg::StepSet(k, with(&m.to_string())))).padding([8, 0])),
        "pen" => {
            let pen = s.pen.clone().unwrap_or_else(|| pen_in_use(app));
            col = col.push(canvas(Sample { pen: pen.clone() }).width(Length::Fill).height(80));
            let s = s.clone();
            for e in pen_rows(app, &pen, move |pen| Msg::StepSet(k, Step { pen: Some(pen), ..s.clone() })) {
                col = col.push(container(e).padding([4, 0]));
            }
        }
        "bar" => {
            for x in &app.settings.bars.bars {
                col = col.push(check(Some(Glyph::Toolbar), &x.name, s.arg == x.id, Msg::StepSet(k, with(&x.id))));
            }
        }
        "tool" => {
            for x in bars::KINDS.iter().filter(|x| has(x.id) && !x.plain && !x.group && !x.opens && !matches!(x.id, "fach" | "flow" | "back" | "timer")) {
                col = col.push(check(Some(x.glyph), x.name(en()), s.arg == x.id, Msg::StepSet(k, with(x.id))));
            }
        }
        _ => {}
    }
    let last = b.steps.len() - 1;
    let foot = row![
        ui::icon_cell(Glyph::UpArrow, tr("Früher"), false, false, (k > 0).then(|| msg(Msg::StepMove(k, k - 1)))),
        ui::icon_cell(Glyph::DownArrow, tr("Später"), false, false, (k < last).then(|| msg(Msg::StepMove(k, k + 1)))),
        ui::icon_cell(Glyph::Trash, tr("Löschen"), false, true, Some(msg(Msg::StepOut(k)))),
    ];
    col.push(rule_line()).push(foot).into()
}

// --- rules and gestures -----------------------------------------------------------------------------------------

/// "Wann welche Leiste" and "Gesten" as the settings' cards; the editor shows them too.
/// (`titled`: with the first card's name; the settings write it themselves.)
pub fn rules_cards(app: &App, titled: bool) -> Vec<Element<'_, Message>> {
    let bars = &app.settings.bars;
    let e = en();
    let mut v: Vec<Element<'_, Message>> = Vec::new();
    for (k, r) in bars.rules.iter().enumerate() {
        let open = Some(msg(Msg::RuleOpen(Some(k))));
        v.push(container(rows::item(Some(rows::lead_icon(r.glyph())), &r.name(e), None, None, rows::next(&r.bar_name(bars, e), open.clone()), app.bar_edit.rule == Some(k), open)).id(id(&format!("rule-{k}"))).into());
        if app.bar_edit.rule == Some(k) {
            v.push(rows::boxed(rule_choices(app, k, r)));
        }
    }
    let adding = app.bar_edit.rule == Some(usize::MAX);
    let plus = row![ui::glyph(Glyph::Plus, p().accent, 20.0), text(tr("Regel hinzufügen")).size(15).font(theme::SANS_BOLD).color(p().accent)].spacing(14).align_y(Alignment::Center);
    v.push(container(button(container(plus).center_y(44)).padding([0, 18]).width(Length::Fill).on_press(msg(Msg::RuleOpen(Some(usize::MAX)))).style(bare)).id(id("rule-add")).into());
    if adding {
        let mut col = Column::new();
        let bar = bars.bars.iter().find(|b| b.id != bars.active).unwrap_or(bars.active()).id.clone();
        for (when, de, en_name) in bars::WHENS {
            // One rule a situation (as many folders as there are).
            if *when != "folder" && bars.rules.iter().any(|r| r.when == *when) {
                continue;
            }
            let mut r = Rule::new(when, if *when == "typing" { bars::TEXT_RULE } else { &bar });
            if *when == "folder" {
                let used = |f: &String| bars.rules.iter().any(|r| r.when == "folder" && &r.folder == f);
                let all = folders(app);
                let Some(f) = all.iter().find(|f| !used(f)).or(all.first()) else { continue };
                r.folder = f.clone();
            }
            let label = if e { en_name } else { de };
            col = col.push(container(check(Some(r.glyph()), if *when == "folder" { tr("In einem Ordner") } else { label }, false, Msg::RuleAdd(r))).id(id(&format!("when-{when}"))));
        }
        v.push(rows::boxed(col));
    }
    let mut g: Vec<Element<'_, Message>> = Vec::new();
    for (key, _, de, en_name) in bars::GESTURES {
        if *key == "gesture_pen" && !has("pen") {
            continue;
        }
        let now = map::get(app, key).unwrap_or_default();
        let open = Some(msg(Msg::GestureOpen(Some(key))));
        let glyph = if *key == "gesture_pen" { Glyph::Pen } else { Glyph::Hand };
        g.push(container(rows::item(Some(rows::lead_icon(glyph)), if e { en_name } else { de }, None, None, rows::next(bars::gesture_action_name(&now, e), open.clone()), app.bar_edit.gesture == Some(*key), open)).id(id(key)).into());
        if app.bar_edit.gesture == Some(*key) {
            let mut col = Column::new();
            for a in bars::GESTURE_ACTIONS.iter().filter(|a| has("pen") || !matches!(a.0, "last" | "eraser")) {
                col = col.push(check(None, if e { a.2 } else { a.1 }, now == a.0, Msg::Set(key, a.0.into())));
            }
            g.push(rows::boxed(col));
        }
    }
    if has("pen") {
        let to = Some(msg(Msg::PenSettings));
        let what = n0te_core::settings_index::entry("pen_button").and_then(|x| map::get(app, "pen_button").map(|v| map::shown(x, &v))).unwrap_or_default();
        g.push(rows::item(Some(rows::lead_icon(Glyph::Pen)), tr("Stifttaste 1"), None, None, rows::next(&what, to.clone()), false, to));
    }
    let left = app.settings.left_handed;
    let m = Some(msg(Msg::Set(bars::LEFT_KEY, if left { "0" } else { "1" }.into())));
    g.push(container(rows::item(Some(rows::lead_icon(Glyph::Gap)), tr("Für Linkshänder spiegeln"), None, None, rows::switch(left, m.clone()), false, m)).id(id("left")).into());
    vec![rows::card(if titled { tr("Wann welche Leiste") } else { "" }, v), rows::card(tr("Gesten"), g)]
}

/// A row at a card's rounded edge: nothing behind it under the pointer.
fn bare(_: &Theme, _: button::Status) -> button::Style {
    button::Style { background: None, text_color: p().accent, ..Default::default() }
}

/// The folders a rule can name.
fn folders(app: &App) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for e in &app.entries {
        // (Its parents too: a rule holds below its folder.)
        let mut f = e.folder.as_str();
        while !f.is_empty() {
            if !v.iter().any(|x| x == f) {
                v.push(f.to_string());
            }
            f = f.rsplit_once('/').map_or("", |x| x.0);
        }
    }
    v.sort_by_key(|f| f.to_lowercase());
    v
}

/// A rule opened: which bar, small or not, which folder, out with it.
fn rule_choices<'a>(app: &'a App, k: usize, r: &'a Rule) -> Element<'a, Message> {
    let bars = &app.settings.bars;
    let mut col = Column::new().spacing(8);
    if r.when == "folder" {
        let mut f = Row::new().spacing(6);
        for x in folders(app) {
            f = f.push(ui::small_choice(&x, x == r.folder).on_press(msg(Msg::RuleSet(k, Rule { folder: x.clone(), ..r.clone() }))));
        }
        col = col.push(caption(tr("Ordner"))).push(f.wrap().vertical_spacing(6));
    }
    let mut b = Row::new().spacing(6);
    if r.when == "typing" {
        b = b.push(ui::small_choice(tr("Textwerkzeuge"), r.bar == bars::TEXT_RULE).on_press(msg(Msg::RuleSet(k, Rule { bar: bars::TEXT_RULE.into(), small: false, ..r.clone() }))));
    }
    for x in &bars.bars {
        b = b.push(ui::small_choice(&x.name, x.id == r.bar).on_press(msg(Msg::RuleSet(k, Rule { bar: x.id.clone(), ..r.clone() }))));
    }
    col = col.push(caption(tr("Leiste"))).push(b.wrap().vertical_spacing(6));
    if r.bar != bars::TEXT_RULE {
        col = col.push(switch_line(tr("Klein"), r.small, Msg::RuleSet(k, Rule { small: !r.small, ..r.clone() })));
    }
    col.push(row![Space::new().width(Length::Fill), button(text(tr("Regel löschen")).size(14).font(theme::SANS_BOLD).color(p().accent)).padding([8, 6]).on_press(msg(Msg::RuleOut(k))).style(ui::item_style(true))]).into()
}

/// The rules and gestures in the editor, in the drawer's place.
fn rules_panel(app: &App) -> Element<'_, Message> {
    let g = geo(app, None, None);
    let r = rect(g.drawer);
    let w = r.width.min(640.0);
    let top = match g.place {
        Place::Bottom => 92.0,
        Place::Left | Place::Right => 100.0,
        _ => g.frames.last().map_or(100.0, |f| f.bottom() + 24.0),
    };
    let h = if g.place == Place::Bottom { g.frames[0].y - 24.0 - top } else { room(app).height - top - 24.0 };
    let head = row![theme::heading(tr("Regeln und Gesten"), 22.0), Space::new().width(Length::Fill), ui::btn(tr("Knöpfe"), Kind::Quiet).on_press(msg(Msg::Rules(false)))].align_y(Alignment::Center);
    let body = scrollable(container(Column::with_children(rules_cards(app, true)).spacing(18)).padding(Padding { right: 10.0, ..Padding::ZERO })).direction(theme::thin()).style(theme::scroll_thin);
    let card = container(column![head, body].spacing(14)).padding([20, 22]).width(w).max_height(h.max(200.0)).style(theme::panel);
    pin(iced::widget::opaque(card)).x(r.x + (r.width - w) / 2.0).y(top).into()
}

/// The settings' "Deine Leisten": each bar in small, a new one.
pub fn settings_cards(app: &App) -> Vec<Element<'_, Message>> {
    let bars = &app.settings.bars;
    let mut v: Vec<Element<'_, Message>> = Vec::new();
    for b in &bars.bars {
        let to = Some(msg(Msg::Edit(b.id.clone())));
        let sub = trf("{} Knöpfe · {}", &[&b.buttons.iter().filter(|x| has(&x.kind) && !matches!(x.kind.as_str(), "divider" | "space")).count(), &bar::place(app, b).name(en())]);
        let now = b.id == bars.active().id;
        let row = rows::item(Some(rows::lead_icon(Glyph::Toolbar)), &b.name, Some(&sub), None, rows::next(if now && bars.bars.len() > 1 { tr("In Gebrauch") } else { "" }, to.clone()), false, to);
        v.push(container(rows::with_preview(row, preview(app, b))).id(id(&format!("list-{}", b.id))).into());
    }
    if bars.bars.len() < bars::MAX_BARS {
        let plus = row![ui::glyph(Glyph::Plus, p().accent, 20.0), text(tr("Neue Leiste")).size(15).font(theme::SANS_BOLD).color(p().accent)].spacing(14).align_y(Alignment::Center);
        v.push(button(container(plus).center_y(44)).padding([0, 18]).width(Length::Fill).on_press(msg(Msg::New)).style(bare).into());
    }
    vec![rows::card("", v)]
}

/// A bar in small.
fn preview<'a>(app: &'a App, d: &'a BarDef) -> Element<'a, Message> {
    let sk = bar_skin();
    let row_of = |r: &Vec<Slot<'a>>| -> Element<'a, Message> {
        let mut line = Row::new().spacing(7).align_y(Alignment::Center);
        for s in r {
            let Slot::Button(b) = s else { continue };
            line = line.push(match b.kind.as_str() {
                "divider" => sk.divider(false),
                "space" => Space::new().width(10).into(),
                "colors" => Row::with_children(app.tablet.set().colors().iter().take(usize::from(d.colors)).map(|c| dot(10.0, crate::pages::argb(*c | 0xFF00_0000), false))).spacing(3).into(),
                "widths" => Row::with_children(app.tablet.set().widths.iter().take(usize::from(d.widths)).map(|w| dot((2.5 + w * 1.2).min(9.0), sk.muted(), false))).spacing(3).align_y(Alignment::Center).into(),
                _ => big_icon(app, b, sk.bare(), 16.0),
            });
        }
        sk.framed(container(line).padding([6, 12]), false, false)
    };
    let rows = d.rows(|b| has(&b.kind), d.rows == Rows::Two, false);
    scrollable(Column::with_children(rows.iter().map(row_of)).spacing(4)).direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::hidden())).into()
}

// --- drawn things ----------------------------------------------------------------------------------------------------

/// A dashed outline (a gap, a dock, a tile whose button is in the bar).
struct Dashes {
    color: Color,
    radius: f32,
    fill: Option<Color>,
}

impl canvas::Program<Message> for Dashes {
    type State = ();
    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, bounds.size());
        let r = self.radius.min(bounds.width.min(bounds.height) / 2.0 - 1.0).max(0.0);
        let path = canvas::Path::rounded_rectangle(Point::new(1.0, 1.0), Size::new(bounds.width - 2.0, bounds.height - 2.0), r.into());
        if let Some(c) = self.fill {
            f.fill(&path, c);
        }
        f.stroke(&path, canvas::Stroke { line_dash: canvas::LineDash { segments: &[6.0, 5.0], offset: 0 }, ..canvas::Stroke::default().with_color(self.color).with_width(1.5) });
        vec![f.into_geometry()]
    }
}

/// The grip's six dots.
struct Dots {
    color: Color,
}

impl canvas::Program<Message> for Dots {
    type State = ();
    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, bounds.size());
        for i in 0..6 {
            let (x, y) = ((i % 2) as f32, (i / 2) as f32);
            f.fill(&canvas::Path::circle(Point::new(bounds.width / 2.0 - 3.0 + x * 6.0, bounds.height / 2.0 - 6.0 + y * 6.0), 1.5), self.color);
        }
        vec![f.into_geometry()]
    }
}

/// The popover's notch.
struct Notch {
    up: bool,
}

/// A dock's name, along it.
struct Turned {
    words: &'static str,
    bold: bool,
    turned: bool,
}

impl canvas::Program<Message> for Turned {
    type State = ();
    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, b: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, b.size());
        f.translate(Vector::new(b.width / 2.0, b.height / 2.0));
        if self.turned {
            f.rotate(std::f32::consts::FRAC_PI_2);
        }
        f.fill_text(canvas::Text {
            content: self.words.to_string(),
            position: Point::ORIGIN,
            color: p().text,
            size: 14.0.into(),
            font: if self.bold { theme::SANS_BOLD } else { theme::SANS },
            align_x: text::Alignment::Center,
            align_y: iced::alignment::Vertical::Center,
            ..Default::default()
        });
        vec![f.into_geometry()]
    }
}

impl canvas::Program<Message> for Notch {
    type State = ();
    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, b: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, b.size());
        let (tip, base) = if self.up { (0.0, b.height) } else { (b.height, 0.0) };
        f.fill(
            &canvas::Path::new(|p| {
                p.move_to(Point::new(0.0, base));
                p.line_to(Point::new(b.width / 2.0, tip));
                p.line_to(Point::new(b.width, base));
                p.close();
            }),
            p().surface,
        );
        vec![f.into_geometry()]
    }
}

/// White squared paper with a pen's line on it.
struct Sample {
    pen: Pen,
}

fn squares(f: &mut canvas::Frame, size: Size, step: f32) {
    let thin = canvas::Stroke::default().with_color(theme::PATTERN).with_width(0.7);
    let mut x = step;
    while x < size.width {
        f.stroke(&canvas::Path::line(Point::new(x, 0.0), Point::new(x, size.height)), thin);
        x += step;
    }
    let mut y = step;
    while y < size.height {
        f.stroke(&canvas::Path::line(Point::new(0.0, y), Point::new(size.width, y)), thin);
        y += step;
    }
}

impl canvas::Program<Message> for Sample {
    type State = ();
    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, b: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, b.size());
        f.fill(&canvas::Path::rounded_rectangle(Point::ORIGIN, b.size(), 16.0.into()), p().paper);
        squares(&mut f, b.size(), 16.0);
        // Three swings as a hand warms up, drawn as the pen draws them (its look: core favourite_line).
        let marker = self.pen.marker();
        let kind = n0te_core::pens::PenType::from_key(&self.pen.kind).unwrap_or(n0te_core::pens::PenType::Ballpoint);
        let look = n0te_core::pens::favourite_line(marker, kind, self.pen.width, self.pen.dash);
        let color = Color { a: look.alpha, ..crate::pages::argb(self.pen.color | 0xFF00_0000) };
        let w = (self.pen.width * 1.9).clamp(1.0, 34.0);
        let n = 90;
        let at = |t: f32| Point::new(b.width * (0.08 + 0.84 * t), b.height * (0.5 - 0.27 * (t * std::f32::consts::TAU * 3.0 - 1.2).sin() * (1.0 - 0.25 * t)));
        let swells = !marker && matches!(kind, n0te_core::pens::PenType::Fountain | n0te_core::pens::PenType::Brush);
        if marker || !swells {
            let path = canvas::Path::new(|q| {
                q.move_to(at(0.0));
                for i in 1..=n {
                    q.line_to(at(i as f32 / n as f32));
                }
            });
            let dash: &[f32] = match self.pen.dash {
                1 => &[14.0, 9.0],
                2 => &[0.1, 8.0],
                3 => &[14.0, 7.0, 0.1, 7.0],
                _ => &[],
            };
            f.stroke(&path, canvas::Stroke { line_dash: canvas::LineDash { segments: dash, offset: 0 }, line_cap: if marker { canvas::LineCap::Butt } else { canvas::LineCap::Round }, line_join: canvas::LineJoin::Round, ..canvas::Stroke::default().with_color(color).with_width(w) });
        } else {
            for i in 0..n {
                let (t0, t1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
                // Thicker going down, pointed at its ends.
                let down = (at(t1).y - at(t0).y) / (at(t1).x - at(t0).x).max(0.1);
                let taper = (t0.min(1.0 - t0) * 12.0).min(1.0);
                let sw = w * (0.8 + 0.3 * down.clamp(-1.0, 1.0)) * (0.35 + 0.65 * taper);
                f.stroke(&canvas::Path::line(at(t0), at(t1)), canvas::Stroke::default().with_color(color).with_width(sw.max(0.7)).with_line_cap(canvas::LineCap::Round));
            }
        }
        vec![f.into_geometry()]
    }
}

/// The page that stands behind the editor when no notebook is open.
struct Sheet;

impl canvas::Program<Message> for Sheet {
    type State = ();
    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, b: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, b.size());
        f.fill_rectangle(Point::ORIGIN, b.size(), p().paper);
        squares(&mut f, b.size(), 24.0);
        vec![f.into_geometry()]
    }
}

// --- grabbing ------------------------------------------------------------------------------------------------------------

/// How far the pointer goes before a press is a drag (px).
const START: f32 = 7.0;
/// In a list that scrolls a finger must rest this long before it drags (else it scrolls).
const REST: std::time::Duration = std::time::Duration::from_millis(160);

/// Something to tap or drag, with the mouse, the pen or a finger, at once.
struct Grabbed<'a> {
    content: Element<'a, Message>,
    on: Box<dyn Fn(Grab) -> Message + 'a>,
    /// It is in a list that scrolls.
    scrolls: bool,
}

#[derive(Default)]
struct GrabState {
    /// Where the press began, when, by which finger.
    from: Option<(Point, Instant, Option<iced::touch::Finger>)>,
    dragging: bool,
    at: Point,
}

impl Grabbed<'_> {
    fn moved(&self, st: &mut GrabState, at: Point, shell: &mut Shell<'_, Message>) {
        let Some((from, since, finger)) = st.from else { return };
        st.at = at;
        if !st.dragging {
            if from.distance(at) < START {
                return;
            }
            if self.scrolls && finger.is_some() && since.elapsed() < REST {
                st.from = None;
                return;
            }
            st.dragging = true;
            shell.publish((self.on)(Grab::Start(at)));
        } else {
            shell.publish((self.on)(Grab::Move(at)));
        }
        shell.capture_event();
    }
    fn lifted(&self, st: &mut GrabState, bounds: Rectangle, shell: &mut Shell<'_, Message>) {
        if st.from.take().is_none() {
            return;
        }
        if std::mem::take(&mut st.dragging) {
            shell.publish((self.on)(Grab::End(st.at)));
        } else {
            shell.publish((self.on)(Grab::Tap(bounds)));
        }
        shell.capture_event();
    }
}

impl Widget<Message, Theme, iced::Renderer> for Grabbed<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<GrabState>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(GrabState::default())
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
    fn update(&mut self, tree: &mut Tree, event: &iced::Event, layout: Layout<'_>, cursor: mouse::Cursor, _renderer: &iced::Renderer, _clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, _viewport: &Rectangle) {
        use iced::touch::Event as T;
        use mouse::{Button as B, Event as M};
        let bounds = layout.bounds();
        let st = tree.state.downcast_mut::<GrabState>();
        match event {
            iced::Event::Mouse(M::ButtonPressed(B::Left)) if cursor.is_over(bounds) => {
                // (The window's own point: inside a scrolled list the cursor is shifted.)
                let at = cursor.position().unwrap_or(st.at);
                st.from = Some((at, Instant::now(), None));
                st.at = at;
                shell.capture_event();
            }
            iced::Event::Mouse(M::CursorMoved { position }) if st.from.is_some_and(|f| f.2.is_none()) => {
                if !st.dragging && self.scrolls {
                    // The press was measured in the list's own coordinates.
                    let here = cursor.position().unwrap_or(*position);
                    if st.from.is_some_and(|f| f.0.distance(here) < START) {
                        return;
                    }
                    st.dragging = true;
                    st.at = *position;
                    shell.publish((self.on)(Grab::Start(*position)));
                    shell.capture_event();
                } else {
                    self.moved(st, *position, shell);
                }
            }
            iced::Event::Mouse(M::ButtonReleased(B::Left)) if st.from.is_some_and(|f| f.2.is_none()) => self.lifted(st, bounds, shell),
            iced::Event::Touch(T::FingerPressed { id, position }) if st.from.is_none() && cursor.is_over(bounds) => {
                st.from = Some((*position, Instant::now(), Some(*id)));
                st.at = *position;
                if !self.scrolls {
                    shell.capture_event();
                }
            }
            iced::Event::Touch(T::FingerMoved { id, position }) if st.from.is_some_and(|f| f.2 == Some(*id)) => self.moved(st, *position, shell),
            iced::Event::Touch(T::FingerLifted { id, .. }) if st.from.is_some_and(|f| f.2 == Some(*id)) => self.lifted(st, bounds, shell),
            iced::Event::Touch(T::FingerLost { id, .. }) if st.from.is_some_and(|f| f.2 == Some(*id)) => {
                st.from = None;
                if std::mem::take(&mut st.dragging) {
                    shell.publish((self.on)(Grab::End(st.at)));
                }
            }
            _ => {}
        }
    }
    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, _viewport: &Rectangle, _renderer: &iced::Renderer) -> mouse::Interaction {
        if tree.state.downcast_ref::<GrabState>().dragging {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::None
        }
    }
    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }
    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &iced::Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, Message, Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

impl<'a> From<Grabbed<'a>> for Element<'a, Message> {
    fn from(w: Grabbed<'a>) -> Self {
        Element::new(w)
    }
}
