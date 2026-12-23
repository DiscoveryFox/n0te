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
use n0te_core::webmark::{self, MarkKind, WebMark};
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
    /// Pictures are being decoded (off the window's thread); what came meanwhile waits: the
    /// newest whole picture and the changed parts after it (older ones are dropped).
    decoding: bool,
    waiting: Vec<Pic>,
    /// The picture as painted so far (changed parts go onto it).
    canvas: Option<Canvas>,
    /// The owner lets guests type (else the field goes), who typed a moment ago (a name).
    pub typing: bool,
    pub typist: String,
    /// Marking the page with the pen (write rights), while on; how it marked last.
    pub marking: Option<crate::web::pane::Marking>,
    pub mark_look: (MarkKind, u32),
    /// Marks sent to the owner so far, and the last one (the tests look).
    pub marks: u64,
    pub last_mark: Option<WebMark>,
}

/// How long a guest's own stroke shows over the picture (the owner's picture has it by then).
pub const TAIL: std::time::Duration = std::time::Duration::from_millis(900);

/// A picture as it came: whole, or changed parts over picture `base`.
#[derive(Debug, Clone)]
pub enum Pic {
    Whole(u32, Vec<u8>),
    Parts { seq: u32, base: u32, w: u32, h: u32, tiles: Vec<webshare::Tile> },
}

/// A picture as painted: RGBA, its size, its number.
#[derive(Debug, Clone)]
pub struct Canvas {
    pub rgba: Vec<u8>,
    pub w: u32,
    pub h: u32,
    pub seq: u32,
}

/// At most this many pictures wait for decoding (else the changed parts go until the next
/// whole one).
const MAX_WAITING: usize = 240;

/// Paints `pics` in order onto `canvas` (a whole one starts anew; changed parts only onto the
/// picture they belong to, decoded with [`decode_frame`]'s limits).
pub fn paint(mut canvas: Option<Canvas>, pics: Vec<Pic>) -> Option<Canvas> {
    for p in pics {
        match p {
            Pic::Whole(seq, jpeg) => {
                if let Some((rgba, w, h)) = decode_frame(&jpeg) {
                    canvas = Some(Canvas { rgba, w, h, seq });
                }
            }
            Pic::Parts { seq, base, w, h, tiles } => {
                let Some(c) = canvas.as_mut().filter(|c| c.seq == base && (c.w, c.h) == (w, h) && webshare::tiles_ok(&tiles, w, h)) else { continue };
                for t in tiles {
                    let Some((rgba, tw, th)) = decode_frame(&t.jpeg) else { continue };
                    for row in 0..th.min(t.h) {
                        let src = (row * tw * 4) as usize;
                        let dst = (((t.y + row) * w + t.x) * 4) as usize;
                        let n = (tw.min(t.w) * 4) as usize;
                        c.rgba[dst..dst + n].copy_from_slice(&rgba[src..src + n]);
                    }
                }
                c.seq = seq;
            }
        }
    }
    canvas
}

/// The app's side of it (`App::shared`).
#[derive(Default)]
pub struct State {
    pub viewer: Option<Viewer>,
    /// Shares heard of, by notebook.
    pub heard: HashMap<String, Heard>,
    /// Shares closed here by hand: not opened again by themselves.
    pub closed: HashSet<u64>,
    /// This device's id (from the sync service's hello): a field the owner says is ours brings
    /// up our keyboard.
    pub me: String,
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
    /// Pictures of share `id` painted (the picture as it is now), or not.
    Decoded(u64, Option<Canvas>),
    /// "Markieren" on or off (write rights): the pen (the mouse, a finger) marks the page.
    Mark(bool),
    MarkKind(MarkKind),
    MarkColour(u32),
    /// "Meine löschen": this guest's marks off the page.
    ClearMine,
    /// Marking at a point of the page (page px).
    Draw(Phase, f32, f32),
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
    app.shared.viewer = Some(Viewer { notebook: nb, share, picture: None, typed: String::new(), sent: 0, last: None, decoding: false, waiting: Vec::new(), canvas: None, typing: true, typist: String::new(), marking: None, mark_look: (MarkKind::Marker, webmark::COLOURS[0]), marks: 0, last_mark: None });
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
                        v.waiting.clear();
                        v.canvas = None;
                    }
                    v.share = heard;
                }
                // Shown by itself when it is a notebook on screen (unless closed here by hand).
                None if shows => open(app, notebook, heard),
                _ => {}
            }
        }
        LiveEvent::WebFrame { notebook, id, seq, jpeg, .. } => {
            if let Some(v) = app.shared.viewer.as_mut().filter(|v| v.notebook == notebook && v.share.id == id) {
                // A whole picture: what waited before it is no longer needed.
                v.waiting.clear();
                v.waiting.push(Pic::Whole(seq, jpeg));
                return start_painting(v);
            }
        }
        LiveEvent::WebTiles { notebook, id, seq, base, w, h, tiles } => {
            if let Some(v) = app.shared.viewer.as_mut().filter(|v| v.notebook == notebook && v.share.id == id) {
                if v.waiting.len() < MAX_WAITING {
                    v.waiting.push(Pic::Parts { seq, base, w, h, tiles });
                }
                return start_painting(v);
            }
        }
        // The owner's side: someone watching takes whole pictures only (or not).
        LiveEvent::WebWhole { notebook, on } => app.web_whole(&notebook, on),
        // The owner's side (input for this app's shared pane): the browser pane takes it.
        LiveEvent::WebInput { notebook, guest, input } => app.guest_input(&notebook, &guest, input),
        // A guest's mark on it (checked by the service): into the page.
        LiveEvent::WebMark { notebook, guest, mark } => app.guest_mark(&notebook, &guest, mark),
        // The owner's word on the page: may we type, who typed, whose field has the focus (ours:
        // the field takes the keys, the on-screen keyboard may come).
        LiveEvent::WebState { notebook, id, typing, field, typist } => {
            let me = app.shared.me.clone();
            let write = writes(app, &notebook);
            if let Some(v) = app.shared.viewer.as_mut().filter(|v| v.notebook == notebook && v.share.id == id) {
                v.typing = typing;
                v.typist = typist;
                if write && typing && !me.is_empty() && field == me {
                    return Task::batch([iced::widget::operation::focus(field_id()), Task::done(Message::FocusLook)]);
                }
            }
        }
        _ => {}
    }
    Task::none()
}

/// Paints what waits off the window's thread (unless that runs already).
fn start_painting(v: &mut Viewer) -> Task<Message> {
    if v.decoding || v.waiting.is_empty() {
        return Task::none();
    }
    v.decoding = true;
    let (id, canvas, pics) = (v.share.id, v.canvas.take(), std::mem::take(&mut v.waiting));
    Task::perform(crate::dialogs::off_thread(move || paint(canvas, pics)), move |c| Message::Shared(Msg::Decoded(id, c)))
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
    let mark = |app: &mut App, marks: Vec<WebMark>| {
        let Some(v) = app.shared.viewer.as_mut() else { return };
        let nb = v.notebook.clone();
        let json: Vec<String> = marks.iter().map(|m| serde_json::to_string(m).unwrap_or_default()).collect();
        v.marks += marks.len() as u64;
        if let Some(m) = marks.into_iter().last() {
            v.last_mark = Some(m);
        }
        for j in json {
            send(app, &["web-mark".into(), nb.clone(), j]);
        }
    };
    match m {
        Msg::Mark(on) => {
            let write = app.shared.viewer.as_ref().is_some_and(|v| writes(app, &v.notebook));
            if let Some(v) = app.shared.viewer.as_mut() {
                v.marking = (on && write).then(|| crate::web::pane::Marking::new(v.mark_look.0, v.mark_look.1));
            }
        }
        Msg::MarkKind(k) => {
            if let Some(v) = app.shared.viewer.as_mut() {
                v.mark_look.0 = k;
                if let Some(m) = v.marking.as_mut() {
                    m.drawing.kind = k;
                }
            }
        }
        Msg::MarkColour(c) => {
            if let Some(v) = app.shared.viewer.as_mut() {
                v.mark_look.1 = c;
                if let Some(m) = v.marking.as_mut() {
                    m.drawing.colour = c;
                }
            }
        }
        Msg::ClearMine => {
            if app.shared.viewer.as_ref().is_some_and(|v| writes(app, &v.notebook)) {
                mark(app, vec![WebMark::Clear]);
            }
        }
        Msg::Draw(phase, x, y) => {
            let write = app.shared.viewer.as_ref().is_some_and(|v| writes(app, &v.notebook));
            let Some(v) = app.shared.viewer.as_mut() else { return Task::none() };
            let (w, h) = (v.share.w as f32, v.share.h as f32);
            let marks = match v.marking.as_mut() {
                Some(m) if write => m.point(phase, x.clamp(0.0, w), y.clamp(0.0, h)),
                _ => Vec::new(),
            };
            mark(app, marks);
        }
        Msg::Input(i) => {
            if app.shared.viewer.as_ref().is_some_and(|v| writes(app, &v.notebook)) {
                input(app, i);
            }
        }
        Msg::Typed(t) => {
            if let Some(v) = app.shared.viewer.as_mut() {
                v.typed = t.chars().take(PASTE_MAX).collect();
            }
        }
        Msg::SendTyped => {
            let t = app.shared.viewer.as_mut().map(|v| std::mem::take(&mut v.typed)).unwrap_or_default();
            if !t.is_empty() && app.shared.viewer.as_ref().is_some_and(|v| writes(app, &v.notebook)) {
                // (A long paste goes in pieces the owner takes.)
                for piece in webshare::text_pieces(&t) {
                    input(app, WebInput::Text(piece));
                }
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
        Msg::Decoded(id, canvas) => {
            let Some(v) = app.shared.viewer.as_mut() else { return Task::none() };
            v.decoding = false;
            // (A picture of a share that ended meanwhile isn't shown.)
            if v.share.id == id {
                if let Some(c) = &canvas {
                    v.picture = Some((image::Handle::from_rgba(c.w, c.h, c.rgba.clone()), c.w, c.h));
                }
                v.canvas = canvas;
            }
            return start_painting(v);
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
    // Who typed a moment ago (the owner says so).
    let caption = if v.typist.trim().is_empty() { caption } else { format!("{caption} · {}", trf("{} tippt", &[&v.typist])) };
    // The owner switched typing off: no field (clicks and scrolling still go).
    let write_keys = write && v.typing;
    let head = row![
        container(ui::glyph(Glyph::Cast, theme::p().accent, 18.0)).center(34),
        column![
            text(title).font(theme::SANS_BOLD).size(13).color(theme::p().text).wrapping(text::Wrapping::None),
            text(caption).size(11).color(theme::p().muted).wrapping(text::Wrapping::None),
        ]
        .width(Length::Fill)
        .clip(true),
        // With write rights: marking with the pen (the strip under the bar while on).
        if write { mark_button(v.marking.is_some()) } else { Space::new().into() },
        round(Glyph::Close, Msg::Close, tr("Schließen")),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let mut col = column![container(head).padding([2, 6]).style(ui::bar_style(18.0))].spacing(6);
    if let Some(m) = v.marking.as_ref().filter(|_| write) {
        let id_of = |w: &str| iced::widget::Id::from(format!("n0te-shared-{w}"));
        col = col.push(crate::web::pane::strip_of(m.drawing.kind, m.drawing.colour, tr("Meine löschen"), Msg::MarkKind, Msg::MarkColour, Msg::ClearMine, Msg::Mark(false), &id_of, Length::Fill));
    }
    if write_keys {
        let field = text_input(tr("In die Seite tippen …"), &v.typed).on_input(Msg::Typed).on_submit(Msg::SendTyped).padding([7, 12]).size(14).style(theme::field).id(field_id());
        col = col.push(
            container(row![field, round(Glyph::Send, Msg::SendTyped, tr("Senden")), round(Glyph::Return, Msg::Press(Key::Enter), tr("Eingabetaste")), round(Glyph::Back, Msg::Press(Key::Backspace), tr("Zeichen löschen"))].spacing(4).align_y(Alignment::Center))
                .padding([2, 6])
                .style(ui::bar_style(18.0)),
        );
    }
    let picture: Element<'a, Msg> = match &v.picture {
        Some((h, _, _)) => crate::widgets::live(h, |i| i.content_fit(iced::ContentFit::Contain).width(Length::Fill).height(Length::Fill)).into(),
        None => container(text(tr("Warte auf das Bild …")).size(14).color(theme::p().muted)).center(Length::Fill).into(),
    };
    let size = v.picture.as_ref().map_or((0.0, 0.0), |(_, w, h)| (*w as f32, *h as f32));
    let marking = v.marking.as_ref().filter(|_| write).map(|m| (m.tail.newest(TAIL), Box::new(|p: Phase, x: f32, y: f32| Msg::Draw(p, x, y)) as Box<dyn Fn(Phase, f32, f32) -> Msg>));
    col = col.push(surface_marking(picture, size, (v.share.w, v.share.h), write, Msg::Input, marking));
    container(col).padding(Padding { top: 8.0, right: 8.0, bottom: 8.0, left: 8.0 }).style(theme::chrome).into()
}

/// "Markieren" in the shared page's bar (on: filled).
fn mark_button<'a>(on: bool) -> Element<'a, Msg> {
    let tint = if on { theme::p().chrome } else { theme::p().text };
    let b = button(container(ui::glyph(Glyph::Marker, tint, 18.0)).center(34)).padding(0).width(34).height(34).on_press(Msg::Mark(!on)).style(move |t, st| if on { button::Style { background: Some(theme::p().text.into()), border: Border { radius: 17.0.into(), ..Default::default() }, ..Default::default() } } else { ui::item_style(false)(t, st) });
    crate::widgets::tip(container(b).id(mark_id()), if on { tr("Markieren beenden") } else { tr("Markieren") })
}

/// The shared page's "Markieren" button.
pub fn mark_id() -> iced::widget::Id {
    iced::widget::Id::new("shared-page-mark")
}

/// What the guest's field takes at most (a paste, sent in pieces).
pub const PASTE_MAX: usize = 4096;

pub fn field_id() -> iced::widget::Id {
    iced::widget::Id::new("shared-page-field")
}

// --- the picture's input -----------------------------------------------------------------------

/// The picture of the shared page that takes input (with write rights): a press on the picture
/// (mouse, finger, pen) goes down, moves follow until it lifts, the wheel scrolls, keys go to the
/// page while the picture has the focus (a press on it gives it, one elsewhere takes it). All in
/// page px of the `page` (w × h), the picture being `picture` px shown as large as fits.
pub fn surface<'a, M: 'a>(content: Element<'a, M>, picture: (f32, f32), page: (u32, u32), write: bool, on_input: impl Fn(WebInput) -> M + 'a) -> Element<'a, M> {
    surface_marking(content, picture, page, write, on_input, None)
}

/// The stroke shown over the picture while marking (its newest points, page px, kind, colour)
/// and what a point of the pen becomes.
pub type MarkingOn<'a, M> = (Option<(Vec<[f32; 2]>, MarkKind, u32)>, Box<dyn Fn(Phase, f32, f32) -> M + 'a>);

/// [`surface`], marking (`marking`): a press, drag and lift on the picture (the mouse, a finger,
/// the pen) are a mark in page px instead of input; the wheel still scrolls.
pub fn surface_marking<'a, M: 'a>(content: Element<'a, M>, picture: (f32, f32), page: (u32, u32), write: bool, on_input: impl Fn(WebInput) -> M + 'a, marking: Option<MarkingOn<'a, M>>) -> Element<'a, M> {
    Element::new(Surface { content, picture, page, write, on_input: Box::new(on_input), marking })
}

struct Surface<'a, M> {
    content: Element<'a, M>,
    picture: (f32, f32),
    page: (u32, u32),
    write: bool,
    on_input: Box<dyn Fn(WebInput) -> M + 'a>,
    marking: Option<MarkingOn<'a, M>>,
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
/// go), other letters as text when pressed — also what AltGr types (Ctrl+Alt on Windows: @, €,
/// { on a German keyboard). Pure (tested).
pub fn key_input(key: &iced::keyboard::Key, m: iced::keyboard::Modifiers, text: Option<&str>, down: bool) -> Option<WebInput> {
    let mods = mods(m);
    if let Some(k) = named(key) {
        return Some(WebInput::Key { key: k, down, mods });
    }
    let printable = |t: &&str| !t.is_empty() && t.chars().all(|c| !c.is_control());
    let alt_gr = mods.ctrl && mods.alt && !mods.meta && text.is_some_and(|t| printable(&t));
    if (mods.ctrl || mods.meta) && !alt_gr {
        let iced::keyboard::Key::Character(c) = key else { return None };
        return c.chars().next().map(|c| WebInput::Key { key: Key::Char(c.to_ascii_lowercase()), down, mods });
    }
    let t = text.filter(|t| down && printable(t))?;
    Some(WebInput::Text(t.to_string()))
}

/// Ctrl+V / ⌘V (or Shift+Insert): a paste, from the guest's own clipboard.
fn is_paste(key: &iced::keyboard::Key, m: iced::keyboard::Modifiers) -> bool {
    use iced::keyboard::{Key as K, key::Named as N};
    match key.as_ref() {
        K::Character(c) => (m.control() || m.logo()) && !m.alt() && c.eq_ignore_ascii_case("v"),
        K::Named(N::Insert) => m.shift(),
        _ => false,
    }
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
    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, _renderer: &iced::Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, M>, _viewport: &Rectangle) {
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
        if let Some((_, on_mark)) = &self.marking {
            let page = |p: Point| {
                let [x, y] = webshare::to_page(p.x, p.y, shown, self.page.0, self.page.1);
                (x, y)
            };
            let mark = |shell: &mut Shell<'_, M>, phase: Phase, p: Point| {
                let (x, y) = page(p);
                shell.publish(on_mark(phase, x, y));
                shell.capture_event();
            };
            match event {
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if cursor.position().is_some_and(on_picture) => {
                    st.focused = true;
                    st.down = Some(Button::Left);
                    mark(shell, Phase::Down, cursor.position().unwrap_or_default());
                    return;
                }
                Event::Mouse(mouse::Event::CursorMoved { position }) if st.down.is_some() && st.finger.is_none() => return mark(shell, Phase::Move, *position),
                Event::Mouse(mouse::Event::ButtonReleased(_)) if st.down.is_some() && st.finger.is_none() => {
                    st.down = None;
                    return mark(shell, Phase::Up, cursor.position().unwrap_or_default());
                }
                Event::Touch(T::FingerPressed { id, position }) if on_picture(*position) && st.finger.is_none() => {
                    st.focused = true;
                    st.finger = Some(id.0);
                    return mark(shell, Phase::Down, *position);
                }
                Event::Touch(T::FingerMoved { id, position }) if st.finger == Some(id.0) => return mark(shell, Phase::Move, *position),
                Event::Touch(T::FingerLifted { id, position } | T::FingerLost { id, position }) if st.finger == Some(id.0) => {
                    st.finger = None;
                    return mark(shell, Phase::Up, *position);
                }
                _ => {}
            }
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
            // A paste: the guest's own clipboard as text (in pieces the owner takes).
            Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. }) if st.focused && is_paste(key, *modifiers) => {
                if let Some(t) = clipboard.read(iced::advanced::clipboard::Kind::Standard) {
                    for piece in webshare::text_pieces(&t) {
                        shell.publish((self.on_input)(WebInput::Text(piece)));
                    }
                }
                shell.capture_event();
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
        let over = self.write && cursor.position().is_some_and(|p| webshare::inside(p.x, p.y, s));
        match (over, self.marking.is_some()) {
            (true, true) => mouse::Interaction::Crosshair,
            (true, false) => mouse::Interaction::Pointer,
            _ => mouse::Interaction::default(),
        }
    }
    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        let child = layout.children().next().unwrap_or(layout);
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, child, cursor, viewport);
        // Keys go to the page: a thin quiet line says so (no coloured frame).
        if tree.state.downcast_ref::<Inner>().focused && self.picture.0 > 0.0 {
            let [x, y, w, h] = self.shown(layout.bounds());
            renderer.fill_quad(
                renderer::Quad { bounds: Rectangle { x: x - 1.0, y: y - 1.0, width: w + 2.0, height: h + 2.0 }, border: Border { color: theme::alpha(theme::p().text, 0.25), width: 1.0, radius: 3.0.into() }, ..Default::default() },
                Color::TRANSPARENT,
            );
        }
        // Marking: this guest's stroke at once (the owner's picture brings it a moment later).
        if let Some((Some((pts, kind, colour)), _)) = &self.marking
            && self.picture.0 > 0.0
        {
            let [x, y, w, h] = self.shown(layout.bounds());
            let (kx, ky) = (w / self.page.0.max(1) as f32, h / self.page.1.max(1) as f32);
            crate::web::pane::draw_tail_scaled(renderer, Rectangle { x, y, width: w, height: h }, pts, kx, ky, *kind, *colour);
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
    /// The newest picture if it changed since the last call: RGBA (shared, not copied), width,
    /// height (px).
    fn take_frame(&mut self) -> Option<(bytes::Bytes, u32, u32)>;
    /// Input for the page (a guest's, checked by the sync engine).
    fn input(&mut self, input: WebInput);
}

/// Where the sharer's commands for the sync service go (the app's session; tests collect them).
pub type Sink = std::sync::Arc<dyn Fn(Vec<String>) + Send + Sync>;

/// Shares a [`SharedPane`] with the guests of notebook `notebook` through the sync service:
/// the announcement (again when address, title or size change), pictures at the core's pace
/// ([`webshare::next_shot`]: up to thirty a second while it changes, rough while it moves,
/// sharp again once it rests; an unchanged one isn't sent), and guests' input into the pane
/// ([`Sharer::input`] with the service's `web_input`). Pictures are scaled and encoded on a
/// thread of their own (never the window's): the newest waiting one wins, none queue up.
pub struct Sharer {
    pub notebook: String,
    sink: Sink,
    announced: Option<(String, String, u32, u32)>,
    /// When the last picture went to the encoder and whether it went rough.
    last: Option<std::time::Instant>,
    rough_last: bool,
    /// The newest picture not handed over yet, and the last one handed over (for its sharp
    /// second go once the page rests).
    fresh: Option<(bytes::Bytes, u32, u32)>,
    held: Option<(bytes::Bytes, u32, u32)>,
    encoder: Encoder,
    /// The state last told (guests may type, whose field, who typed).
    told: Option<(bool, String, String)>,
}

impl Sharer {
    pub fn new(notebook: &str, sink: Sink) -> Sharer {
        Sharer { notebook: notebook.to_string(), encoder: Encoder::start(notebook, sink.clone()), sink, announced: None, last: None, rough_last: false, fresh: None, held: None, told: None }
    }

    /// Pictures sent so far (tests).
    pub fn frames(&self) -> u64 {
        self.encoder.shared.sent.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Of those, the ones that went as changed parts only (tests).
    pub fn parts(&self) -> u64 {
        self.encoder.shared.parts.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Whole pictures only (the sync engine: someone watching takes no changed parts), or not.
    pub fn whole(&self, on: bool) {
        self.encoder.whole(on);
    }

    /// Whether no picture waits for or is in the encoder (tests).
    pub fn idle(&self) -> bool {
        !self.encoder.busy()
    }

    /// Called often (on each new picture of the page, and ten times a second while shared):
    /// announces what changed and hands a picture to the encoder when one is due.
    pub fn tick(&mut self, pane: &mut dyn SharedPane, now: std::time::Instant) {
        let (w, h) = pane.page_size();
        let page = (pane.url(), pane.title(), w.max(1), h.max(1));
        if self.announced.as_ref() != Some(&page) {
            (self.sink)(vec!["web-share".into(), self.notebook.clone(), "on".into(), page.0.clone(), page.1.clone(), page.2.to_string(), page.3.to_string()]);
            self.announced = Some(page);
        }
        if let Some(f) = pane.take_frame() {
            self.fresh = Some(f);
        }
        let since = self.last.map_or(-1, |t| now.saturating_duration_since(t).as_millis() as i64);
        let Some(shot) = webshare::next_shot(since, self.fresh.is_some(), self.encoder.busy(), self.rough_last) else { return };
        let Some(picture) = self.fresh.take().or_else(|| self.held.clone()) else { return };
        self.held = Some(picture.clone());
        self.last = Some(now);
        self.rough_last = shot == webshare::Shot::Rough;
        self.encoder.put(picture, shot);
    }

    /// The page's state for its viewers (told when it changed, after the announcement): guests
    /// may type, whose tap focused a field (a guest's device id, "" none), who typed a moment
    /// ago (a name, "" no one).
    pub fn state(&mut self, typing: bool, field: &str, typist: &str) {
        let next = (typing, field.to_string(), typist.to_string());
        if self.announced.is_none() || self.told.as_ref() == Some(&next) {
            return;
        }
        (self.sink)(vec!["web-state".into(), self.notebook.clone(), if typing { "1" } else { "0" }.into(), next.1.clone(), next.2.clone()]);
        self.told = Some(next);
    }

    /// Stops sharing (the guests' panes close).
    pub fn stop(&mut self) {
        (self.sink)(vec!["web-share".into(), self.notebook.clone(), "off".into()]);
        self.announced = None;
        self.told = None;
    }

    /// A guest's input from the service (`web_input`) for this notebook, into the pane.
    pub fn input(&self, pane: &mut dyn SharedPane, notebook: &str, input: WebInput) {
        if notebook == self.notebook {
            pane.input(input);
        }
    }
}

/// The sharer's encoder thread: takes the newest picture waiting ([`Encoder::put`] replaces
/// one not taken yet), scales and encodes it as it goes ([`webshare::Shot`]), drops it when it
/// is the same as the last one sent, else sends it. Ends with its sharer.
struct Encoder {
    shared: std::sync::Arc<EncoderShared>,
}

#[derive(Default)]
struct EncoderShared {
    /// The picture waiting, or None; `stop` once the sharer is gone.
    slot: std::sync::Mutex<(Option<Job>, bool)>,
    ready: std::sync::Condvar,
    /// A picture is being encoded right now.
    working: std::sync::atomic::AtomicBool,
    sent: std::sync::atomic::AtomicU64,
    /// Of those, only changed parts (tests).
    parts: std::sync::atomic::AtomicU64,
    /// Someone watching takes whole pictures only (the sync engine says so).
    whole: std::sync::atomic::AtomicBool,
}

/// A picture for the encoder: RGBA, its size, how it goes.
type Job = (bytes::Bytes, u32, u32, webshare::Shot);

/// What the guests have, as the encoder last sent it: the picture (RGB, as sent), when it went
/// whole, how many bytes that was and how many changed parts went since.
struct Sent {
    rgb: Vec<u8>,
    w: u32,
    h: u32,
    at: std::time::Instant,
    whole_bytes: usize,
    part_bytes: usize,
}

/// A whole picture at least this often (a guest that lost a part gets right again).
const WHOLE_EVERY: std::time::Duration = std::time::Duration::from_secs(3);

/// What changed against what the guests have.
enum Change {
    /// Nothing.
    Same,
    /// These parts, of a picture `w` × `h` px.
    Parts(Vec<webshare::Tile>, u32, u32),
}

/// The change of picture `rgba` (`w` × `h`) against what the guests have (`g`, updated when parts
/// go): sharp parts while their picture is sharp, else parts of the size the shot asks for;
/// None: send it whole (much changed, another size, a whole one is due).
fn changed_on(g: &mut Sent, rgba: &[u8], w: u32, h: u32, shot: webshare::Shot) -> Option<Change> {
    if g.at.elapsed() >= WHOLE_EVERY || g.part_bytes > 2 * g.whole_bytes.max(64 << 10) {
        return None;
    }
    let sharp = webshare::shot_size(w, h, webshare::Shot::Sharp);
    let size = if (g.w, g.h) == sharp { webshare::Shot::Sharp } else if (g.w, g.h) == webshare::shot_size(w, h, shot) { shot } else { return None };
    let (rgb, sw, sh) = scaled_rgb(rgba, w, h, size)?;
    let parts = webshare::changed_parts(&g.rgb, &rgb, sw, sh, 3)?;
    if parts.is_empty() {
        return Some(Change::Same);
    }
    let q = webshare::shot_quality(size);
    let mut tiles = Vec::with_capacity(parts.len());
    for [x, y, tw, th] in parts {
        let mut part = Vec::with_capacity((tw * th * 3) as usize);
        for row in y..y + th {
            let i = ((row * sw + x) * 3) as usize;
            part.extend_from_slice(&rgb[i..i + (tw * 3) as usize]);
        }
        tiles.push(webshare::Tile { x, y, w: tw, h: th, jpeg: jpeg_rgb(&part, tw, th, q)? });
    }
    g.part_bytes += tiles.iter().map(|t| t.jpeg.len()).sum::<usize>();
    g.rgb = rgb;
    Some(Change::Parts(tiles, sw, sh))
}

impl Encoder {
    fn start(notebook: &str, sink: Sink) -> Encoder {
        let shared = std::sync::Arc::new(EncoderShared::default());
        let (me, nb) = (shared.clone(), notebook.to_string());
        let _ = std::thread::Builder::new().name("n0te-web-share".into()).spawn(move || {
            let mut last_digest = 0u64;
            let mut guests: Option<Sent> = None;
            loop {
                let job = {
                    let mut slot = me.slot.lock().unwrap_or_else(|p| p.into_inner());
                    loop {
                        if slot.1 {
                            return;
                        }
                        if let Some(j) = slot.0.take() {
                            me.working.store(true, std::sync::atomic::Ordering::SeqCst);
                            break j;
                        }
                        slot = me.ready.wait(slot).unwrap_or_else(|p| p.into_inner());
                    }
                };
                let (rgba, w, h, shot) = job;
                let whole = me.whole.load(std::sync::atomic::Ordering::Relaxed);
                // Only the changed parts, on the picture the guests have, when that is possible.
                match (!whole).then(|| guests.as_mut().and_then(|g| changed_on(g, &rgba, w, h, shot))).flatten() {
                    Some(Change::Same) => {}
                    Some(Change::Parts(tiles, tw, th)) => {
                        let json = serde_json::to_string(&tiles.iter().map(|t| (t.x, t.y, t.w, t.h, webshare::base64(&t.jpeg))).collect::<Vec<_>>()).unwrap_or_default();
                        sink(vec!["web-tiles".into(), nb.clone(), tw.to_string(), th.to_string(), json]);
                        // (A whole picture like the one before these parts is new again.)
                        last_digest = 0;
                        me.sent.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        me.parts.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                    None => {
                        if let Some((rgb, jw, jh)) = scaled_rgb(&rgba, w, h, shot)
                            && let Some(jpeg) = jpeg_rgb(&rgb, jw, jh, webshare::shot_quality(shot))
                        {
                            let digest = jpeg.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01b3));
                            if digest != last_digest {
                                last_digest = digest;
                                sink(vec!["web-frame".into(), nb.clone(), jw.to_string(), jh.to_string(), webshare::base64(&jpeg)]);
                                me.sent.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                guests = Some(Sent { rgb, w: jw, h: jh, at: std::time::Instant::now(), whole_bytes: jpeg.len(), part_bytes: 0 });
                            }
                        }
                    }
                }
                me.working.store(false, std::sync::atomic::Ordering::SeqCst);
            }
        });
        Encoder { shared }
    }

    fn put(&self, rgba: (bytes::Bytes, u32, u32), shot: webshare::Shot) {
        let mut slot = self.shared.slot.lock().unwrap_or_else(|p| p.into_inner());
        slot.0 = Some((rgba.0, rgba.1, rgba.2, shot));
        self.shared.ready.notify_one();
    }

    /// Whole pictures only (someone watching takes no changed parts), or changed parts again.
    fn whole(&self, on: bool) {
        self.shared.whole.store(on, std::sync::atomic::Ordering::Relaxed);
    }

    /// A picture waits or is being encoded.
    fn busy(&self) -> bool {
        // Both under the lock: the encoder takes a picture and says "working" under it, so one
        // just taken can't be missed by both questions.
        let slot = self.shared.slot.lock().unwrap_or_else(|p| p.into_inner());
        slot.0.is_some() || self.shared.working.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        let mut slot = self.shared.slot.lock().unwrap_or_else(|p| p.into_inner());
        slot.1 = true;
        self.shared.ready.notify_one();
    }
}

/// Someone a page in `nb` could be shared with: guests connected there or invites to it (the
/// bar's "Mit Gästen teilen" shows only then).
pub fn anyone(guests: &[crate::live::Guest], invites: &[crate::live::Invite], nb: &str) -> bool {
    guests.iter().any(|g| g.notebook == nb) || invites.iter().any(|i| i.notebook == nb && !i.revoked)
}

/// Guests who may write could use a page shared in `nb` (one connected with write rights, or a
/// write invite): sharing asks first ([`confirm`]), the badge's tip says so ([`shared_badge`]).
pub fn writers(guests: &[crate::live::Guest], invites: &[crate::live::Invite], nb: &str) -> bool {
    guests.iter().any(|g| g.notebook == nb && g.write) || invites.iter().any(|i| i.notebook == nb && i.rw && !i.revoked)
}

/// For the browser pane's bar: share with the notebook's guests, or stop (Android's look).
pub fn share_button<'a, M: Clone + 'a>(on: bool, m: M) -> Element<'a, M> {
    let tint = if on { theme::p().accent } else { theme::p().text };
    crate::widgets::tip(button(container(ui::glyph(Glyph::Cast, tint, 20.0)).center(38)).padding(0).width(38).height(38).on_press(m).style(ui::item_style(false)), if on { tr("Teilen beenden") } else { tr("Mit Gästen teilen") })
}

/// In the browser pane's bar while it is shared (at the end of the address), small: a dot and
/// "Geteilt", or who types in the page right now ("Mia tippt"); its tip says what guests can do.
/// No frame, no banner (the share button stops it).
pub fn shared_badge<'a, M: 'a>(writers: bool, typing: Option<&str>) -> Element<'a, M> {
    let label = match typing {
        Some(who) => trf("{} tippt", &[&who]),
        None => tr("Geteilt").to_string(),
    };
    let dot = container(Space::new()).width(6).height(6).style(|_| container::Style { background: Some(theme::p().accent.into()), border: Border { radius: 3.0.into(), ..Default::default() }, ..Default::default() });
    let chip = container(row![dot, ui::chip_text(&label, theme::p().muted)].spacing(5).align_y(Alignment::Center))
        .padding([2, 8])
        .style(|_| container::Style { background: Some(theme::alpha(theme::p().surface, 0.9).into()), border: Border { radius: 10.0.into(), ..Default::default() }, ..Default::default() });
    crate::widgets::tip(chip, if writers { tr("Geteilt · Gäste mit Schreibrecht können bedienen") } else { tr("Geteilt · Gäste sehen zu") })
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
    encode_shot(rgba, w, h, webshare::Shot::Sharp).map(|(j, _, _)| j)
}

/// A picture as it goes ([`webshare::shot_size`], [`webshare::shot_quality`]): the JPEG and
/// its size. Scaled straight to RGB (no second copy of the pixels).
pub fn encode_shot(rgba: &[u8], w: u32, h: u32, shot: webshare::Shot) -> Option<(Vec<u8>, u32, u32)> {
    let (rgb, fw, fh) = scaled_rgb(rgba, w, h, shot)?;
    Some((jpeg_rgb(&rgb, fw, fh, webshare::shot_quality(shot))?, fw, fh))
}

/// RGBA pixels scaled to the size a picture goes as ([`webshare::shot_size`]), as RGB.
fn scaled_rgb(rgba: &[u8], w: u32, h: u32, shot: webshare::Shot) -> Option<(Vec<u8>, u32, u32)> {
    if w == 0 || h == 0 || rgba.len() < (w as usize) * (h as usize) * 4 {
        return None;
    }
    let (fw, fh) = webshare::shot_size(w, h, shot);
    let rgb = if (fw, fh) == (w, h) {
        rgba[..(w as usize) * (h as usize) * 4].as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect()
    } else {
        let view = ::image::ImageBuffer::<::image::Rgba<u8>, &[u8]>::from_raw(w, h, &rgba[..(w as usize) * (h as usize) * 4])?;
        let scaled = ::image::imageops::resize(&view, fw, fh, ::image::imageops::FilterType::Triangle);
        ::image::DynamicImage::ImageRgba8(scaled).into_rgb8().into_raw()
    };
    Some((rgb, fw, fh))
}

/// RGB pixels as a JPEG.
fn jpeg_rgb(rgb: &[u8], w: u32, h: u32, quality: u8) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    ::image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality).encode(rgb, w, h, ::image::ExtendedColorType::Rgb8).ok()?;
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
        // AltGr (Ctrl+Alt on Windows) types its sign, it is no shortcut.
        assert_eq!(key_input(&IKey::Character("q".into()), Modifiers::CTRL | Modifiers::ALT, Some("@"), true), Some(WebInput::Text("@".into())));
        assert!(is_paste(&IKey::Character("V".into()), Modifiers::CTRL) && is_paste(&IKey::Named(Named::Insert), Modifiers::SHIFT));
        assert!(!is_paste(&IKey::Character("v".into()), Modifiers::empty()) && !is_paste(&IKey::Character("v".into()), Modifiers::CTRL | Modifiers::ALT));
    }

    struct Fake {
        url: String,
        frames: Vec<(bytes::Bytes, u32, u32)>,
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
        fn take_frame(&mut self) -> Option<(bytes::Bytes, u32, u32)> {
            self.frames.pop()
        }
        fn input(&mut self, input: WebInput) {
            self.got.push(input);
        }
    }

    #[test]
    fn after_a_whole_picture_only_the_changed_parts_go_and_a_guest_paints_them_on() {
        let (w, h) = (640u32, 480u32);
        let page = |dot: Option<(u32, u32)>| {
            let mut px = vec![240u8; (w * h * 4) as usize];
            if let Some((x, y)) = dot {
                for yy in y..y + 20 {
                    for xx in x..x + 12 {
                        let i = ((yy * w + xx) * 4) as usize;
                        px[i..i + 3].copy_from_slice(&[10, 10, 10]);
                    }
                }
            }
            (bytes::Bytes::from(px), w, h)
        };
        let mut pane = Fake { url: "https://example.org/".into(), frames: vec![page(Some((300, 200))), page(Some((100, 40))), page(None)], got: vec![] };
        let out: std::sync::Arc<std::sync::Mutex<Vec<Vec<String>>>> = Default::default();
        let sink: Sink = { let out = out.clone(); std::sync::Arc::new(move |c| out.lock().unwrap().push(c)) };
        let mut s = Sharer::new("nb", sink);
        let t0 = std::time::Instant::now();
        let ms = |n: u64| std::time::Duration::from_millis(n);
        for at in [0, 400, 800] {
            s.tick(&mut pane, t0 + ms(at));
            settled(&s);
        }
        let got: Vec<Vec<String>> = out.lock().unwrap().iter().filter(|c| c[0] != "web-share" && c[0] != "web-state").cloned().collect();
        assert_eq!(got.iter().map(|c| c[0].as_str()).collect::<Vec<_>>(), ["web-frame", "web-tiles", "web-tiles"], "one whole picture, then the parts");
        assert_eq!((s.frames(), s.parts()), (3, 2));
        let parts: Vec<(u32, u32, u32, u32, String)> = serde_json::from_str(&got[1][4]).unwrap();
        assert_eq!(parts.iter().map(|p| (p.0, p.1, p.2, p.3)).collect::<Vec<_>>(), vec![(96, 32, 32, 32)], "the glyph's block");
        // The guest: the whole picture, then the parts on it; parts on another picture are left.
        let whole = webshare::unbase64(&got[0][4]).unwrap();
        let tiles = |c: &Vec<String>| -> Vec<webshare::Tile> { serde_json::from_str::<Vec<(u32, u32, u32, u32, String)>>(&c[4]).unwrap().into_iter().map(|(x, y, w, h, b)| webshare::Tile { x, y, w, h, jpeg: webshare::unbase64(&b).unwrap() }).collect() };
        let c = paint(None, vec![Pic::Whole(1, whole.clone()), Pic::Parts { seq: 2, base: 1, w, h, tiles: tiles(&got[1]) }]).unwrap();
        let px = |c: &Canvas, x: u32, y: u32| c.rgba[((y * c.w + x) * 4) as usize];
        assert!(px(&c, 105, 50) < 60, "the new glyph is painted");
        assert_eq!(c.seq, 2);
        let c = paint(Some(c), vec![Pic::Parts { seq: 9, base: 7, w, h, tiles: tiles(&got[2]) }]).unwrap();
        assert_eq!(c.seq, 2, "parts of another picture are left");
        // Someone watching takes whole pictures only: whole again.
        s.whole(true);
        pane.frames = vec![page(Some((10, 10)))];
        s.tick(&mut pane, t0 + ms(1200));
        settled(&s);
        assert_eq!(out.lock().unwrap().last().unwrap()[0], "web-frame");
    }

    /// Waits (a few seconds at most) until the sharer's encoder is done.
    fn settled(s: &Sharer) {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !s.idle() && std::time::Instant::now() < end {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn the_desktop_pane_is_announced_and_sends_new_pictures_rough_while_moving_sharp_at_rest() {
        let picture = |v: u8| (bytes::Bytes::from(vec![v; 1600 * 1200 * 4]), 1600, 1200);
        let mut pane = Fake { url: "https://example.org/".into(), frames: vec![picture(9), picture(9), picture(7)], got: vec![] };
        let out: std::sync::Arc<std::sync::Mutex<Vec<Vec<String>>>> = Default::default();
        let sink: Sink = { let out = out.clone(); std::sync::Arc::new(move |c| out.lock().unwrap().push(c)) };
        let mut s = Sharer::new("nb", sink);
        let ms = |n: u64| std::time::Duration::from_millis(n);
        let t0 = std::time::Instant::now();
        let took = |out: &std::sync::Arc<std::sync::Mutex<Vec<Vec<String>>>>| out.lock().unwrap().clone();
        s.tick(&mut pane, t0);
        settled(&s);
        let got = took(&out);
        assert_eq!(got[0][..5], ["web-share", "nb", "on", "https://example.org/", "Seite"]);
        assert_eq!(got[1][..4], ["web-frame", "nb", "1280", "960"], "the first sharp, scaled to 1280 wide");
        let jpeg = webshare::unbase64(&got[1][4]).unwrap();
        assert_eq!(&jpeg[..2], &[0xFF, 0xD8]);
        // Too soon: nothing; a moment later the next, rough (the page moves); the same again
        // isn't sent.
        s.tick(&mut pane, t0 + ms(10));
        settled(&s);
        assert_eq!(took(&out).len(), 2);
        s.tick(&mut pane, t0 + ms(40));
        settled(&s);
        assert_eq!(took(&out)[2][..4], ["web-frame", "nb", "960", "720"], "moving: rough");
        s.tick(&mut pane, t0 + ms(80));
        settled(&s);
        assert_eq!((s.frames(), took(&out).len()), (2, 3), "nothing new, still moving maybe");
        // At rest: the last one once more, sharp.
        s.tick(&mut pane, t0 + ms(40 + webshare::SETTLE_MS as u64));
        settled(&s);
        assert_eq!(took(&out)[3][..4], ["web-frame", "nb", "1280", "960"], "rested: sharp again");
        // The refresh a while later is the same picture: not sent again.
        s.tick(&mut pane, t0 + ms(40 + webshare::SETTLE_MS as u64 + webshare::REFRESH_MS as u64));
        settled(&s);
        assert_eq!((s.frames(), took(&out).len()), (3, 4), "the same picture isn't sent twice");
        // The address changes: announced again. Input for this notebook reaches the pane.
        pane.url = "https://example.org/b".into();
        s.tick(&mut pane, t0 + ms(2400));
        assert!(took(&out).iter().any(|c| c[0] == "web-share" && c[3] == "https://example.org/b"));
        s.input(&mut pane, "nb", WebInput::Text("x".into()));
        s.input(&mut pane, "other", WebInput::Text("y".into()));
        assert_eq!(pane.got, vec![WebInput::Text("x".into())]);
        // The state: told once, again only when it changes.
        s.state(true, "mia", "Mia");
        s.state(true, "mia", "Mia");
        s.state(false, "", "");
        let states: Vec<Vec<String>> = took(&out).into_iter().filter(|c| c[0] == "web-state").collect();
        assert_eq!(states, vec![vec!["web-state".to_string(), "nb".into(), "1".into(), "mia".into(), "Mia".into()], vec!["web-state".to_string(), "nb".into(), "0".into(), "".into(), "".into()]]);
        s.stop();
        assert_eq!(took(&out).last().unwrap()[..3], ["web-share", "nb", "off"]);
    }
}
