//! A page the owner shares (sync `WebShare`, 0.48), as a guest sees it beside the notebook: the
//! live picture with the owner's title and address in a slim bar ("geteilt von Alex"). With
//! write rights the mouse, a finger or the pen, the wheel and the keyboard (while the picture
//! has the focus) go into the owner's page, and a field takes text for the on-screen keyboard;
//! read-only guests just watch. Closing it here only closes it for this guest (a chip brings it
//! back); the owner stopping closes it. Both modes (n0te Laptop, n0te Tablet, the iPad).
//!
//! The owner's side of the desktop (sharing this app's own browser pane) is [`Sharer`]: it
//! needs a pane that gives pictures and takes input ([`SharedPane`]), which the desktop's
//! browser pane provides.

use std::collections::{HashMap, HashSet};

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{self, Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, mouse};
use iced::widget::{Space, button, column, container, image, row, text, text_input};
use iced::{Alignment, Border, Color, Element, Event, Length, Padding, Point, Rectangle, Size, Task, Theme};
use n0te_core::webshare::{self, Button, Key, Mods, Phase, WebInput};

use crate::app::{App, Message, Screen};
use crate::i18n::{tr, trf};
use crate::ui::{self, Glyph};
use crate::{live::LiveEvent, theme};

/// A share as heard (the newest announcement per notebook).
#[derive(Debug, Clone, PartialEq)]
pub struct Heard {
    pub id: u64,
    pub url: String,
    pub title: String,
    pub by: String,
    pub w: u32,
    pub h: u32,
}

/// The page shown beside the notebook.
pub struct Viewer {
    pub notebook: String,
    pub share: Heard,
    /// The newest picture and its size (px).
    pub picture: Option<(image::Handle, u32, u32)>,
    /// What is typed in the bar's field.
    pub typed: String,
    /// Inputs sent to the owner so far, and the last one (the tests look).
    pub sent: u64,
    pub last: Option<WebInput>,
}

/// The app's side of it (`App::shared`).
#[derive(Default)]
pub struct State {
    pub viewer: Option<Viewer>,
    /// Shares heard of, by notebook.
    pub heard: HashMap<String, Heard>,
    /// Shares closed here by hand: not opened again by themselves.
    pub closed: HashSet<u64>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// Input on the picture (page px).
    Input(WebInput),
    Typed(String),
    /// The field's text goes to the page.
    SendTyped,
    /// A key pressed and let go (the bar's Enter and Backspace).
    Press(Key),
    Close,
    /// The chip: show it (again).
    Open(String),
}

fn send(app: &App, args: &[String]) {
    if let Some(s) = &app.sync {
        s.send(args);
    }
}

/// May this guest use the page shared in `nb` (write rights)?
fn writes(app: &App, nb: &str) -> bool {
    app.joined.iter().any(|j| j.notebook == nb && j.write)
}

fn on_screen(app: &App, nb: &str) -> bool {
    matches!(&app.screen, Screen::Notebook(s) if s.shows(nb))
}

/// A share to show beside a notebook on screen that this app joined as a guest.
fn showable(app: &App) -> Option<(String, Heard)> {
    let Screen::Notebook(s) = &app.screen else { return None };
    s.notebooks().into_iter().find_map(|nb| app.heard_share(&nb).map(|h| (nb, h.clone())))
}

impl App {
    fn heard_share(&self, nb: &str) -> Option<&Heard> {
        self.shared.heard.get(nb).filter(|_| self.joined.iter().any(|j| j.notebook == nb))
    }
}

/// Shows `share` of `nb` beside the notebook (its pictures are asked for).
fn open(app: &mut App, nb: String, share: Heard) {
    if let Some(v) = &app.shared.viewer {
        send(app, &["web-watch".into(), v.notebook.clone(), "0".into()]);
    }
    app.shared.closed.remove(&share.id);
    send(app, &["web-watch".into(), nb.clone(), "1".into()]);
    app.shared.viewer = Some(Viewer { notebook: nb, share, picture: None, typed: String::new(), sent: 0, last: None });
}

fn close(app: &mut App) {
    if let Some(v) = app.shared.viewer.take() {
        send(app, &["web-watch".into(), v.notebook, "0".into()]);
    }
}

/// Events of the sync service about shared pages.
pub fn on_live(app: &mut App, e: LiveEvent) -> Task<Message> {
    match e {
        LiveEvent::WebShare { notebook, id, on, url, title, w, h, by, .. } => {
            if !on {
                if app.shared.heard.get(&notebook).is_some_and(|x| x.id == id) {
                    app.shared.heard.remove(&notebook);
                }
                if app.shared.viewer.as_ref().is_some_and(|v| v.notebook == notebook && v.share.id == id) {
                    close(app);
                }
                return Task::none();
            }
            let heard = Heard { id, url, title, by, w: w.max(1), h: h.max(1) };
            app.shared.heard.insert(notebook.clone(), heard.clone());
            let shows = on_screen(app, &notebook) && app.heard_share(&notebook).is_some() && !app.shared.closed.contains(&id);
            match &mut app.shared.viewer {
                // The same notebook: its address, title or size changed (or a new share there).
                Some(v) if v.notebook == notebook => {
                    if v.share.id != id {
                        v.picture = None;
                    }
                    v.share = heard;
                }
                // Shown by itself when it is a notebook on screen (unless closed here by hand).
                None if shows => open(app, notebook, heard),
                _ => {}
            }
        }
        LiveEvent::WebFrame { notebook, id, jpeg, .. } => {
            if let Some(v) = app.shared.viewer.as_mut().filter(|v| v.notebook == notebook && v.share.id == id)
                && let Some((rgba, w, h)) = decode_frame(&jpeg)
            {
                v.picture = Some((image::Handle::from_rgba(w, h, rgba), w, h));
            }
        }
        // The owner's side (input for this app's shared pane): the browser pane takes it.
        LiveEvent::WebInput { notebook, guest, input } => app.guest_input(&notebook, &guest, input),
        _ => {}
    }
    Task::none()
}

/// Notebook `nb` was opened: a page shared there shows beside it.
pub fn opened(app: &mut App, nb: &str) {
    if app.shared.viewer.is_none()
        && let Some(h) = app.heard_share(nb).cloned()
        && !app.shared.closed.contains(&h.id)
    {
        open(app, nb.to_string(), h);
    }
}

/// Notebook `nb` left the screen: its shared page goes too.
pub fn gone(app: &mut App, nb: &str) {
    if app.shared.viewer.as_ref().is_some_and(|v| v.notebook == nb) {
        close(app);
    }
}

pub fn update(app: &mut App, m: Msg) -> Task<Message> {
    let input = |app: &mut App, i: WebInput| {
        let Some(v) = app.shared.viewer.as_mut() else { return };
        let nb = v.notebook.clone();
        v.sent += 1;
        v.last = Some(i.clone());
        if writes(app, &nb) {
            send(app, &["web-input".into(), nb, serde_json::to_string(&i).unwrap_or_default()]);
        }
    };
    match m {
        Msg::Input(i) => {
            if app.shared.viewer.as_ref().is_some_and(|v| writes(app, &v.notebook)) {
                input(app, i);
            }
        }
        Msg::Typed(t) => {
            if let Some(v) = app.shared.viewer.as_mut() {
                v.typed = t.chars().take(webshare::GUEST_TEXT_MAX).collect();
            }
        }
        Msg::SendTyped => {
            let t = app.shared.viewer.as_mut().map(|v| std::mem::take(&mut v.typed)).unwrap_or_default();
            if !t.is_empty() && app.shared.viewer.as_ref().is_some_and(|v| writes(app, &v.notebook)) {
                input(app, WebInput::Text(t));
            }
        }
        Msg::Press(k) => {
            if app.shared.viewer.as_ref().is_some_and(|v| writes(app, &v.notebook)) {
                input(app, WebInput::Key { key: k, down: true, mods: Mods::NONE });
                input(app, WebInput::Key { key: k, down: false, mods: Mods::NONE });
            }
        }
        Msg::Close => {
            if let Some(v) = &app.shared.viewer {
                app.shared.closed.insert(v.share.id);
            }
            close(app);
        }
        Msg::Open(nb) => {
            if let Some(h) = app.heard_share(&nb).cloned() {
                open(app, nb, h);
            }
        }
    }
    Task::none()
}

fn sm(m: Msg) -> Message {
    Message::Shared(m)
}

/// The notebook screen with the shared page beside it (always a row, so the notebook keeps its
/// widgets' state when the page comes and goes), and the chip offering a page not shown.
pub fn beside<'a>(app: &'a App, notebook: Element<'a, Message>) -> Element<'a, Message> {
    let mut r = row![container(notebook).width(Length::FillPortion(11)).height(Length::Fill)];
    if let Some(v) = app.shared.viewer.as_ref().filter(|v| on_screen(app, &v.notebook)) {
        r = r.push(container(Space::new()).width(1).height(Length::Fill).style(theme::hairline));
        r = r.push(container(pane(app, v).map(sm)).width(Length::FillPortion(9)).height(Length::Fill));
    }
    let offer: Element<'a, Message> = match showable(app).filter(|_| app.shared.viewer.is_none()) {
        Some((nb, h)) => {
            let who = if h.by.trim().is_empty() { tr("Der Besitzer").to_string() } else { h.by.clone() };
            let chip = button(row![ui::glyph(Glyph::Cast, Color::WHITE, 16.0), text(trf("{} teilt eine Webseite · Ansehen", &[&who])).size(13).color(Color::WHITE)].spacing(8).align_y(Alignment::Center))
                .padding([7, 14])
                .on_press(sm(Msg::Open(nb)))
                .style(|_, _| button::Style { background: Some(theme::p().accent.into()), border: Border { radius: 16.0.into(), ..Default::default() }, ..Default::default() });
            container(chip).align_bottom(Length::Fill).center_x(Length::Fill).padding(Padding { top: 0.0, right: 0.0, bottom: 64.0, left: 0.0 }).into()
        }
        None => Space::new().into(),
    };
    iced::widget::stack![r.height(Length::Fill), offer].into()
}

/// The shared page's pane: its bar, the field with write rights, the picture.
fn pane<'a>(app: &'a App, v: &'a Viewer) -> Element<'a, Msg> {
    let write = writes(app, &v.notebook);
    let round = |g: Glyph, m: Msg, tip: &'a str| -> Element<'a, Msg> { crate::widgets::tip(button(container(ui::glyph(g, theme::p().text, 18.0)).center(34)).padding(0).width(34).height(34).on_press(m).style(ui::item_style(false)), tip) };
    let title = if v.share.title.trim().is_empty() { webshare::shown(&v.share.url) } else { v.share.title.clone() };
    let by = if v.share.by.trim().is_empty() { tr("geteilt").to_string() } else { trf("geteilt von {}", &[&v.share.by]) };
    let caption = format!("{by} · {}{}", webshare::shown(&v.share.url), if write { String::new() } else { format!(" · {}", tr("nur ansehen")) });
    let head = row![
        container(ui::glyph(Glyph::Cast, theme::p().accent, 18.0)).center(34),
        column![
            text(title).font(theme::SANS_BOLD).size(13).color(theme::p().text).wrapping(text::Wrapping::None),
            text(caption).size(11).color(theme::p().muted).wrapping(text::Wrapping::None),
        ]
        .width(Length::Fill)
        .clip(true),
        round(Glyph::Close, Msg::Close, tr("Schließen")),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let mut col = column![container(head).padding([2, 6]).style(ui::bar_style(18.0))].spacing(6);
    if write {
        let field = text_input(tr("In die Seite tippen …"), &v.typed).on_input(Msg::Typed).on_submit(Msg::SendTyped).padding([7, 12]).size(14).style(theme::field).id(field_id());
        col = col.push(
            container(row![field, round(Glyph::Send, Msg::SendTyped, tr("Senden")), round(Glyph::Return, Msg::Press(Key::Enter), tr("Eingabetaste")), round(Glyph::Back, Msg::Press(Key::Backspace), tr("Zeichen löschen"))].spacing(4).align_y(Alignment::Center))
                .padding([2, 6])
                .style(ui::bar_style(18.0)),
        );
    }
    let picture: Element<'a, Msg> = match &v.picture {
        Some((h, _, _)) => image(h.clone()).content_fit(iced::ContentFit::Contain).width(Length::Fill).height(Length::Fill).into(),
        None => container(text(tr("Warte auf das Bild …")).size(14).color(theme::p().muted)).center(Length::Fill).into(),
    };
    let size = v.picture.as_ref().map_or((0.0, 0.0), |(_, w, h)| (*w as f32, *h as f32));
    col = col.push(surface(picture, size, (v.share.w, v.share.h), write, Msg::Input));
    container(col).padding(Padding { top: 8.0, right: 8.0, bottom: 8.0, left: 8.0 }).style(theme::chrome).into()
}

pub fn field_id() -> iced::widget::Id {
    iced::widget::Id::new("shared-page-field")
}

// --- the picture's input -----------------------------------------------------------------------

/// The picture of the shared page that takes input (with write rights): a press on the picture
/// (mouse, finger, pen) goes down, moves follow until it lifts, the wheel scrolls, keys go to the
/// page while the picture has the focus (a press on it gives it, one elsewhere takes it). All in
/// page px of the `page` (w × h), the picture being `picture` px shown as large as fits.
pub fn surface<'a, M: 'a>(content: Element<'a, M>, picture: (f32, f32), page: (u32, u32), write: bool, on_input: impl Fn(WebInput) -> M + 'a) -> Element<'a, M> {
    Element::new(Surface { content, picture, page, write, on_input: Box::new(on_input) })
}

struct Surface<'a, M> {
    content: Element<'a, M>,
    picture: (f32, f32),
    page: (u32, u32),
    write: bool,
    on_input: Box<dyn Fn(WebInput) -> M + 'a>,
}

#[derive(Default)]
struct Inner {
    /// The button (or finger: Left) held down on the picture.
    down: Option<Button>,
    finger: Option<u64>,
    focused: bool,
    mods: iced::keyboard::Modifiers,
}

fn mods(m: iced::keyboard::Modifiers) -> Mods {
    Mods { shift: m.shift(), ctrl: m.control(), alt: m.alt(), meta: m.logo() }
}

/// A key that isn't text.
fn named(key: &iced::keyboard::Key) -> Option<Key> {
    use iced::keyboard::key::Named as N;
    let iced::keyboard::Key::Named(n) = key else { return None };
    Some(match n {
        N::Enter => Key::Enter,
        N::Tab => Key::Tab,
        N::Backspace => Key::Backspace,
        N::Delete => Key::Delete,
        N::Escape => Key::Escape,
        N::ArrowLeft => Key::Left,
        N::ArrowRight => Key::Right,
        N::ArrowUp => Key::Up,
        N::ArrowDown => Key::Down,
        N::Home => Key::Home,
        N::End => Key::End,
        N::PageUp => Key::PageUp,
        N::PageDown => Key::PageDown,
        _ => return None,
    })
}

/// A key as input for the page: named keys, letters with Ctrl / ⌘ as shortcuts (pressed or let
/// go), other letters as text when pressed. Pure (tested).
pub fn key_input(key: &iced::keyboard::Key, m: iced::keyboard::Modifiers, text: Option<&str>, down: bool) -> Option<WebInput> {
    let mods = mods(m);
    if let Some(k) = named(key) {
        return Some(WebInput::Key { key: k, down, mods });
    }
    if mods.ctrl || mods.meta {
        let iced::keyboard::Key::Character(c) = key else { return None };
        return c.chars().next().map(|c| WebInput::Key { key: Key::Char(c.to_ascii_lowercase()), down, mods });
    }
    let t = text.filter(|t| down && !t.is_empty() && t.chars().all(|c| !c.is_control()))?;
    Some(WebInput::Text(t.to_string()))
}

impl<M> Surface<'_, M> {
    /// Where the picture shows in `b` (x, y, w, h).
    fn shown(&self, b: Rectangle) -> [f32; 4] {
        let f = webshare::fit(self.picture.0, self.picture.1, b.width, b.height);
        [b.x + f[0], b.y + f[1], f[2], f[3]]
    }

    fn pointer(&self, phase: Phase, at: Point, b: Rectangle, button: Button, m: iced::keyboard::Modifiers) -> M {
        let [x, y] = webshare::to_page(at.x, at.y, self.shown(b), self.page.0, self.page.1);
        (self.on_input)(WebInput::Pointer { phase, x, y, button, mods: mods(m) })
    }
}

impl<M> Widget<M, Theme, iced::Renderer> for Surface<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Inner>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(Inner::default())
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }
    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let size = limits.max();
        let child = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, &layout::Limits::new(Size::ZERO, size));
        layout::Node::with_children(size, vec![child])
    }
    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, _renderer: &iced::Renderer, _clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, M>, _viewport: &Rectangle) {
        use iced::touch::Event as T;
        let b = layout.bounds();
        let shown = self.shown(b);
        let on_picture = |p: Point| webshare::inside(p.x, p.y, shown);
        let st = tree.state.downcast_mut::<Inner>();
        if let Event::Keyboard(iced::keyboard::Event::ModifiersChanged(m)) = event {
            st.mods = *m;
        }
        if !self.write {
            return;
        }
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(btn)) => {
                let at = cursor.position();
                st.focused = at.is_some_and(on_picture);
                let (Some(at), true) = (at, st.focused) else { return };
                let button = match btn {
                    mouse::Button::Left => Button::Left,
                    _ => return,
                };
                st.down = Some(button);
                shell.publish(self.pointer(Phase::Down, at, b, button, st.mods));
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) if st.down.is_some() && st.finger.is_none() => {
                shell.publish(self.pointer(Phase::Move, *position, b, st.down.unwrap_or(Button::Left), st.mods));
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(_)) if st.down.is_some() && st.finger.is_none() => {
                let button = st.down.take().unwrap_or(Button::Left);
                if let Some(at) = cursor.position() {
                    shell.publish(self.pointer(Phase::Up, at, b, button, st.mods));
                }
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.position().is_some_and(on_picture) => {
                let at = cursor.position().unwrap_or_default();
                // Lines are about 40 px; the picture's px are made page px.
                let k = if shown[3] > 0.0 { self.page.1 as f32 / shown[3] } else { 1.0 };
                let (dx, dy) = match delta {
                    mouse::ScrollDelta::Lines { x, y } => (-x * 40.0 * k, -y * 40.0 * k),
                    mouse::ScrollDelta::Pixels { x, y } => (-x * k, -y * k),
                };
                let [x, y] = webshare::to_page(at.x, at.y, shown, self.page.0, self.page.1);
                shell.publish((self.on_input)(WebInput::Wheel { x, y, dx, dy, mods: mods(st.mods) }));
                shell.capture_event();
            }
            Event::Touch(T::FingerPressed { id, position }) => {
                st.focused = on_picture(*position);
                if !st.focused || st.finger.is_some() {
                    return;
                }
                st.finger = Some(id.0);
                st.down = Some(Button::Left);
                shell.publish(self.pointer(Phase::Down, *position, b, Button::Left, st.mods));
                shell.capture_event();
            }
            Event::Touch(T::FingerMoved { id, position }) if st.finger == Some(id.0) => {
                shell.publish(self.pointer(Phase::Move, *position, b, Button::Left, st.mods));
                shell.capture_event();
            }
            Event::Touch(T::FingerLifted { id, position }) if st.finger == Some(id.0) => {
                st.finger = None;
                st.down = None;
                shell.publish(self.pointer(Phase::Up, *position, b, Button::Left, st.mods));
                shell.capture_event();
            }
            // Given up (the system took it): the owner's side hears of it with the next press.
            Event::Touch(T::FingerLost { id, .. }) if st.finger == Some(id.0) => {
                st.finger = None;
                st.down = None;
            }
            Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, text, .. }) if st.focused => {
                if let Some(i) = key_input(key, *modifiers, text.as_deref(), true) {
                    shell.publish((self.on_input)(i));
                }
                shell.capture_event();
            }
            Event::Keyboard(iced::keyboard::Event::KeyReleased { key, modifiers, .. }) if st.focused => {
                if let Some(i) = key_input(key, *modifiers, None, false) {
                    shell.publish((self.on_input)(i));
                }
                shell.capture_event();
            }
            _ => {}
        }
    }
    fn mouse_interaction(&self, _tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, _viewport: &Rectangle, _renderer: &iced::Renderer) -> mouse::Interaction {
        let s = self.shown(layout.bounds());
        if self.write && cursor.position().is_some_and(|p| webshare::inside(p.x, p.y, s)) { mouse::Interaction::Pointer } else { mouse::Interaction::default() }
    }
    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        let child = layout.children().next().unwrap_or(layout);
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, child, cursor, viewport);
        // Keys go to the page: a frame in the accent says so.
        if tree.state.downcast_ref::<Inner>().focused && self.picture.0 > 0.0 {
            let [x, y, w, h] = self.shown(layout.bounds());
            renderer.fill_quad(
                renderer::Quad { bounds: Rectangle { x: x - 2.0, y: y - 2.0, width: w + 4.0, height: h + 4.0 }, border: Border { color: theme::p().accent, width: 2.0, radius: 4.0.into() }, ..Default::default() },
                Color::TRANSPARENT,
            );
        }
    }
    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn widget::Operation) {
        let child = layout.children().next().unwrap_or(layout);
        self.content.as_widget_mut().operate(&mut tree.children[0], child, renderer, operation);
    }
}

// --- the owner's side: sharing this app's browser pane ----------------------------------------

/// What the desktop's browser pane gives for sharing it: what it shows, its pictures and its
/// input. The browser pane (web/pane.rs) implements it.
pub trait SharedPane {
    /// The page's address and title.
    fn url(&self) -> String;
    fn title(&self) -> String;
    /// The page's visible area in page px (what input coordinates refer to).
    fn page_size(&self) -> (u32, u32);
    /// The newest picture if it changed since the last call: RGBA, width, height (px).
    fn take_frame(&mut self) -> Option<(Vec<u8>, u32, u32)>;
    /// Input for the page (a guest's, checked by the sync engine).
    fn input(&mut self, input: WebInput);
}

/// Shares a [`SharedPane`] with the guests of notebook `notebook` through the sync service:
/// the announcement (again when address, title or size change), pictures at the core's pace
/// (at most ten a second while it changes, at most 1280 px wide, JPEG; an unchanged one isn't
/// sent), and guests' input into the pane ([`Sharer::input`] with the service's `web_input`).
pub struct Sharer {
    pub notebook: String,
    announced: Option<(String, String, u32, u32)>,
    last: Option<std::time::Instant>,
    last_jpeg: u64,
    /// Pictures sent so far (tests).
    pub frames: u64,
}

impl Sharer {
    pub fn new(notebook: &str) -> Sharer {
        Sharer { notebook: notebook.to_string(), announced: None, last: None, last_jpeg: 0, frames: 0 }
    }

    /// Called often (every frame of the app): announces what changed and sends a picture when
    /// one is due. `send` takes a command for the sync service.
    pub fn tick(&mut self, pane: &mut dyn SharedPane, now: std::time::Instant, send: &mut dyn FnMut(Vec<String>)) {
        let (w, h) = pane.page_size();
        let page = (pane.url(), pane.title(), w.max(1), h.max(1));
        if self.announced.as_ref() != Some(&page) {
            send(vec!["web-share".into(), self.notebook.clone(), "on".into(), page.0.clone(), page.1.clone(), page.2.to_string(), page.3.to_string()]);
            self.announced = Some(page);
        }
        let since = self.last.map_or(-1, |t| now.saturating_duration_since(t).as_millis() as i64);
        if !webshare::frame_due(since, true, false) {
            return;
        }
        let Some((rgba, fw, fh)) = pane.take_frame() else { return };
        self.last = Some(now);
        let Some(jpeg) = jpeg_of(&rgba, fw, fh) else { return };
        let digest = jpeg.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01b3));
        if digest == self.last_jpeg {
            return;
        }
        self.last_jpeg = digest;
        let (jw, jh) = webshare::frame_size(fw, fh);
        self.frames += 1;
        send(vec!["web-frame".into(), self.notebook.clone(), jw.to_string(), jh.to_string(), webshare::base64(&jpeg)]);
    }

    /// Stops sharing (the guests' panes close).
    pub fn stop(&mut self, send: &mut dyn FnMut(Vec<String>)) {
        send(vec!["web-share".into(), self.notebook.clone(), "off".into()]);
        self.announced = None;
    }

    /// A guest's input from the service (`web_input`) for this notebook, into the pane.
    pub fn input(&self, pane: &mut dyn SharedPane, notebook: &str, input: WebInput) {
        if notebook == self.notebook {
            pane.input(input);
        }
    }
}

/// Someone a page in `nb` could be shared with: guests connected there or invites to it (the
/// bar's "Mit Gästen teilen" shows only then).
pub fn anyone(guests: &[crate::live::Guest], invites: &[crate::live::Invite], nb: &str) -> bool {
    guests.iter().any(|g| g.notebook == nb) || invites.iter().any(|i| i.notebook == nb && !i.revoked)
}

/// Guests who may write could use a page shared in `nb` (one connected with write rights, or a
/// write invite): sharing asks first ([`confirm`]), the marker says so ([`shared_marker`]).
pub fn writers(guests: &[crate::live::Guest], invites: &[crate::live::Invite], nb: &str) -> bool {
    guests.iter().any(|g| g.notebook == nb && g.write) || invites.iter().any(|i| i.notebook == nb && i.rw && !i.revoked)
}

/// For the browser pane's bar: share with the notebook's guests, or stop (Android's look).
pub fn share_button<'a, M: Clone + 'a>(on: bool, m: M) -> Element<'a, M> {
    let tint = if on { theme::p().accent } else { theme::p().text };
    crate::widgets::tip(button(container(ui::glyph(Glyph::Cast, tint, 20.0)).center(38)).padding(0).width(38).height(38).on_press(m).style(ui::item_style(false)), if on { tr("Teilen beenden") } else { tr("Mit Gästen teilen") })
}

/// Under the browser pane's bar while it is shared: what guests can do there, and stop. The
/// pane frames its page in the accent meanwhile (outside the page, so not in its pictures).
pub fn shared_marker<'a, M: Clone + 'a>(writers: bool, stop: M) -> Element<'a, M> {
    let label = if writers { tr("● Geteilt · Gäste mit Schreibrecht können bedienen") } else { tr("● Geteilt · Gäste sehen zu") };
    let end = button(text(tr("Beenden")).font(theme::SANS_BOLD).size(13).color(Color::WHITE)).padding([4, 10]).on_press(stop).style(|_, _| button::Style { background: None, ..Default::default() });
    container(row![text(label).size(13).color(Color::WHITE).wrapping(text::Wrapping::None), end].spacing(6).align_y(Alignment::Center))
        .padding(Padding { top: 2.0, right: 2.0, bottom: 2.0, left: 12.0 })
        .style(|_| container::Style { background: Some(theme::p().accent.into()), border: Border { radius: 16.0.into(), ..Default::default() }, ..Default::default() })
        .into()
}

/// Before the first share to guests who may write: they act in the page as the owner would.
pub fn confirm<'a, M: Clone + 'a>(cancel: M, share: M) -> Element<'a, M> {
    let col = column![
        theme::heading(tr("Mit Gästen teilen?"), 22.0),
        text(tr("Gäste mit Schreibrecht können auf dieser Seite tippen und klicken, auch wo du angemeldet bist. Gäste, die nur lesen dürfen, sehen zu.")).size(14).color(theme::p().muted),
        row![ui::btn(tr("Abbrechen"), ui::Kind::Quiet).on_press(cancel), Space::new().width(Length::Fill), ui::btn(tr("Teilen"), ui::Kind::Primary).on_press(share)].align_y(Alignment::Center),
    ]
    .spacing(12);
    ui::centered(container(col).padding(26).width(440).style(theme::panel))
}

/// A picture of a shared page as it came from the owner, made pixels (RGBA, w, h): only a JPEG,
/// its size read from its header first, none over [`webshare::MAX_SIDE`] a side or
/// [`webshare::MAX_FRAME`] bytes, decoded with limits (a hostile owner's picture can't eat
/// the guest's memory).
pub fn decode_frame(jpeg: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    use ::image::{ImageFormat, ImageReader, Limits};
    let reader = || ImageReader::with_format(std::io::Cursor::new(jpeg), ImageFormat::Jpeg);
    let (w, h) = reader().into_dimensions().ok()?;
    if !webshare::frame_ok(w, h, jpeg.len()) {
        return None;
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(webshare::MAX_SIDE);
    limits.max_image_height = Some(webshare::MAX_SIDE);
    limits.max_alloc = Some(4 * webshare::MAX_SIDE as u64 * webshare::MAX_SIDE as u64 + (8 << 20));
    let mut r = reader();
    r.limits(limits);
    let img = r.decode().ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    Some((img.into_raw(), w, h))
}

/// A picture as the guests get it: scaled to [`webshare::frame_size`], JPEG at
/// [`webshare::QUALITY`].
pub fn jpeg_of(rgba: &[u8], w: u32, h: u32) -> Option<Vec<u8>> {
    let img = ::image::RgbaImage::from_raw(w, h, rgba.to_vec())?;
    let (fw, fh) = webshare::frame_size(w, h);
    let img = if (fw, fh) != (w, h) { ::image::imageops::resize(&img, fw, fh, ::image::imageops::FilterType::Triangle) } else { img };
    let rgb = ::image::DynamicImage::ImageRgba8(img).to_rgb8();
    let mut out = Vec::new();
    ::image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, webshare::QUALITY).encode_image(&rgb).ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::keyboard::{Key as IKey, Modifiers, key::Named};

    #[test]
    fn an_owners_picture_is_decoded_only_when_it_is_a_jpeg_of_a_sane_size() {
        let ok = jpeg_of(&[90u8; 40 * 30 * 4], 40, 30).unwrap();
        let (rgba, w, h) = decode_frame(&ok).expect("a small JPEG");
        assert_eq!((w, h, rgba.len()), (40, 30, 40 * 30 * 4));
        // Wider than 4096 px by its header: refused before decoding.
        let wide = ::image::RgbImage::from_pixel(webshare::MAX_SIDE + 1, 1, ::image::Rgb([1, 2, 3]));
        let mut big = Vec::new();
        ::image::codecs::jpeg::JpegEncoder::new_with_quality(&mut big, 50).encode_image(&wide).unwrap();
        assert!(decode_frame(&big).is_none());
        // Not a JPEG (a PNG), garbage, too many bytes: refused.
        let mut png = Vec::new();
        ::image::RgbImage::from_pixel(4, 4, ::image::Rgb([0, 0, 0])).write_to(&mut std::io::Cursor::new(&mut png), ::image::ImageFormat::Png).unwrap();
        assert!(decode_frame(&png).is_none());
        assert!(decode_frame(&[0xFF, 0xD8, 1, 2, 3]).is_none());
        let mut padded = ok.clone();
        padded.resize(webshare::MAX_FRAME + 1, 0);
        assert!(decode_frame(&padded).is_none());
    }

    #[test]
    fn keys_go_to_the_page_as_keys_shortcuts_or_text() {
        assert_eq!(key_input(&IKey::Named(Named::Enter), Modifiers::empty(), None, true), Some(WebInput::Key { key: Key::Enter, down: true, mods: Mods::NONE }));
        assert_eq!(key_input(&IKey::Named(Named::ArrowLeft), Modifiers::SHIFT, None, false), Some(WebInput::Key { key: Key::Left, down: false, mods: Mods { shift: true, ..Mods::NONE } }));
        assert_eq!(key_input(&IKey::Character("a".into()), Modifiers::empty(), Some("a"), true), Some(WebInput::Text("a".into())));
        assert_eq!(key_input(&IKey::Character("a".into()), Modifiers::empty(), None, false), None, "typed text isn't let go");
        assert_eq!(key_input(&IKey::Character("A".into()), Modifiers::CTRL, Some("\u{1}"), true), Some(WebInput::Key { key: Key::Char('a'), down: true, mods: Mods { ctrl: true, ..Mods::NONE } }));
        assert_eq!(key_input(&IKey::Named(Named::F5), Modifiers::empty(), None, true), None);
    }

    struct Fake {
        url: String,
        frames: Vec<(Vec<u8>, u32, u32)>,
        got: Vec<WebInput>,
    }

    impl SharedPane for Fake {
        fn url(&self) -> String {
            self.url.clone()
        }
        fn title(&self) -> String {
            "Seite".into()
        }
        fn page_size(&self) -> (u32, u32) {
            (800, 600)
        }
        fn take_frame(&mut self) -> Option<(Vec<u8>, u32, u32)> {
            self.frames.pop()
        }
        fn input(&mut self, input: WebInput) {
            self.got.push(input);
        }
    }

    #[test]
    fn the_desktop_pane_is_announced_and_sends_new_pictures_at_most_ten_a_second() {
        let picture = |v: u8| (vec![v; 1600 * 1200 * 4], 1600, 1200);
        let mut pane = Fake { url: "https://example.org/".into(), frames: vec![picture(9), picture(9), picture(7)], got: vec![] };
        let mut s = Sharer::new("nb");
        let mut out: Vec<Vec<String>> = Vec::new();
        let t0 = std::time::Instant::now();
        s.tick(&mut pane, t0, &mut |c| out.push(c));
        assert_eq!(out[0][..5], ["web-share", "nb", "on", "https://example.org/", "Seite"]);
        assert_eq!(out[1][..4], ["web-frame", "nb", "1280", "960"], "scaled to 1280 wide");
        let jpeg = webshare::unbase64(&out[1][4]).unwrap();
        assert_eq!(&jpeg[..2], &[0xFF, 0xD8]);
        // Too soon: nothing; later the next picture; the same again: not sent.
        s.tick(&mut pane, t0 + std::time::Duration::from_millis(30), &mut |c| out.push(c));
        assert_eq!(out.len(), 2);
        s.tick(&mut pane, t0 + std::time::Duration::from_millis(150), &mut |c| out.push(c));
        s.tick(&mut pane, t0 + std::time::Duration::from_millis(300), &mut |c| out.push(c));
        assert_eq!((s.frames, out.len()), (2, 3));
        // The address changes: announced again. Input for this notebook reaches the pane.
        pane.url = "https://example.org/b".into();
        s.tick(&mut pane, t0 + std::time::Duration::from_millis(310), &mut |c| out.push(c));
        assert_eq!(out[3][3], "https://example.org/b");
        s.input(&mut pane, "nb", WebInput::Text("x".into()));
        s.input(&mut pane, "other", WebInput::Text("y".into()));
        assert_eq!(pane.got, vec![WebInput::Text("x".into())]);
        s.stop(&mut |c| out.push(c));
        assert_eq!(out.last().unwrap()[..3], ["web-share", "nb", "off"]);
    }
}
