//! Giving things to friends: a notebook shared by ticking them ("{Titel} teilen"), a page or a
//! cutting with a line to it, as a message or as a note stuck on the page (board r4/Mehr4).

use std::collections::HashSet;
use std::path::PathBuf;

use iced::widget::image::{self, Handle};
use iced::widget::{Space, button, column, container, row, scrollable, text};
use iced::{Alignment, Border, ContentFit, Element, Length, Padding, Rectangle, Task, Theme};
use n0te_core::friends::{self as words, File, Part, Sent};
use n0te_core::ink::Rect;
use n0te_core::layout::Placed;
use n0te_core::store::Library;

use super::look::{self, Mark, small};
use super::{Msg as F, call, chat, fm, id};
use crate::app::{App, Message, Screen};
use crate::friends_api as api;
use crate::i18n::{tr, trf};
use crate::rows;
use crate::theme::{self, alpha, p};
use crate::ui::{self, Glyph, Kind};

/// "Ausschnitt schicken", "Seite schicken", "Zettel für …": open with what goes out.
#[derive(Debug, Clone)]
pub struct Give {
    pub part: Part,
    picture: Option<Handle>,
    /// A cutting of the page (else the whole page, or a note).
    pub cutting: bool,
    pub to: HashSet<String>,
    pub text: String,
    pub note: bool,
    sending: bool,
}

/// "{Titel} teilen".
#[derive(Debug, Clone)]
pub struct ShareNb {
    pub notebook: String,
    pub title: String,
    pub to: HashSet<String>,
    pub write: bool,
    /// Where the notebook's share menu was (the way by link goes on there).
    at: Option<Rectangle>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Close,
    Open(Box<Part>, bool, Option<String>),
    /// This page, the selection: to friends.
    Page(Option<String>),
    Selection,
    /// A new note (for this conversation), at a spot of a sheet or where the view is.
    NoteHere(Option<String>, Option<(String, [f32; 2])>),
    NoteOpen(Box<Part>, Option<String>),
    To(String),
    Text(String),
    AsNote(bool),
    Go,
    Gone(String, Option<Sent>),
    Stuck,
    NotGone(String),
    Share,
    ShareClose,
    ShareTo(String),
    ShareWrite(bool),
    ShareGo,
    ShareLink,
}

fn gm(m: Msg) -> Message {
    fm(F::Give(m))
}

/// The page in the middle of the view.
#[derive(Debug, Clone)]
pub struct Here {
    pub notebook: String,
    pub title: String,
    pub sheet: String,
    pub label: String,
    /// Its size, and the part of it in view (sheet points).
    pub size: (f32, f32),
    pub view: [f32; 4],
}

pub fn label_of(t: &Placed) -> String {
    if t.is_board() { "Board".into() } else { trf("Seite {}", &[&t.label()]) }
}

pub fn page_here(app: &App) -> Option<Here> {
    let Screen::Notebook(_) = &app.screen else { return None };
    let o = app.pane()?;
    let (sheet, view) = crate::app::view_of(o)?;
    let t = &o.pages.pages.iter().find(|t| t.placed.sheet_id == sheet)?.placed;
    Some(Here { notebook: o.id.clone(), title: o.nb.title(), label: label_of(t), size: (t.rect.width(), t.rect.height()), view, sheet })
}

/// Cutting something out needs a pen's or a mouse's selection: n0te Tablet has it.
pub fn can_cut(app: &App) -> bool {
    crate::mode() == crate::Mode::Tablet && matches!(app.screen, Screen::Notebook(_))
}

/// How big a picture in a message may be (the engine takes 64 KB).
const PICTURE: usize = 60_000;

/// A picture of the part `r` of a sheet, made away from the window, small enough for a message;
/// `then` gets the place with it. `at`: the spot (else the whole sheet).
fn place(app: &mut App, nb: &str, sheet: &str, r: Option<Rect>, at: Option<[f32; 2]>, then: impl Fn(Part) -> F + Send + 'static) -> Task<Message> {
    let Some((label, title, size)) = (match &app.screen {
        Screen::Notebook(s) => s.panes.iter().filter(|o| o.id == nb).find_map(|o| o.pages.pages.iter().find(|t| t.placed.sheet_id == sheet).map(|t| (label_of(&t.placed), o.nb.title(), (t.placed.rect.width(), t.placed.rect.height())))),
        Screen::Library => None,
    }) else {
        return Task::none();
    };
    app.save_all();
    let region = r.unwrap_or_else(|| Rect::new(0.0, 0.0, size.0, size.1.min(size.0 * 1.6)));
    let job = app.snip_job(nb, sheet, region, true).map(|(mut j, _)| {
        // About twice what a bubble shows.
        j.scale = j.scale.min(640.0 / j.region.width().max(1.0)).min(900.0 / j.region.height().max(1.0));
        j
    });
    let (nb, sheet) = (nb.to_string(), sheet.to_string());
    Task::perform(
        api::off(move || {
            let pic = job.and_then(|j| crate::snip::render(j).ok()).and_then(|pic| [82u8, 65, 45, 25, 12].into_iter().filter_map(|q| pic.jpeg(q).ok()).find(|b| b.len() <= PICTURE)).unwrap_or_default();
            Part::Place { notebook: nb, sheet, at: at.map(|a| a.to_vec()).unwrap_or_default(), title, label, picture: pic, here: true }
        }),
        move |part| fm(part.map_or(F::Nothing, &then)),
    )
}

/// The page in view, as a place.
pub fn this_page(app: &mut App, sheet: Option<String>, then: impl Fn(Part) -> F + Send + 'static) -> Task<Message> {
    let Some(h) = page_here(app) else { return Task::none() };
    place(app, &h.notebook, &sheet.unwrap_or(h.sheet), None, None, then)
}

/// "Ausschnitt" for the conversation `to` (None: choose whom to): what is selected, else the next
/// frame drawn.
pub fn cutting(app: &mut App, to: Option<String>) -> Task<Message> {
    if let Some(s) = &app.tablet.selection {
        let (nb, sheet, r) = (s.notebook.clone(), s.sheet.clone(), s.bounds.inflate(6.0));
        return cut_out(app, &nb, &sheet, r, to);
    }
    let t = app.handle(Message::Tablet(crate::tablet::Msg::Tool(crate::tablet::Tool::Snip)));
    // (Over the page the conversation makes room; it is back with the cut-out.)
    if super::covers(app) {
        app.friends.beside = false;
    }
    app.friends.cutting = Some(to);
    app.say(tr("Zieh einen Rahmen um die Stelle"));
    t
}

/// The frame was drawn (tablet/mod.rs) or something is selected.
pub fn cut_out(app: &mut App, nb: &str, sheet: &str, r: Rect, to: Option<String>) -> Task<Message> {
    let at = Some([r.x0.max(0.0), r.y0.max(0.0)]);
    match to {
        Some(c) => {
            app.friends.beside = true;
            place(app, nb, sheet, Some(r), at, move |part| F::Chat(chat::Msg::Attach(c.clone(), Box::new(part))))
        }
        None => place(app, nb, sheet, Some(r), at, |part| F::Give(Msg::Open(Box::new(part), true, None))),
    }
}

// --- copies as files ------------------------------------------------------------------------------

/// Bundles made for a message lie here until n0te-sync has its own copy.
pub fn out_dir() -> PathBuf {
    n0te_platform::paths::cache_dir().join("friends-out")
}

/// What was sent is n0te-sync's now; and whatever stayed here for more than a day goes.
pub fn handed_over(parts: &[Part]) {
    let dir = out_dir();
    for part in parts {
        if let Part::File { file } = part
            && let Some(own) = std::path::Path::new(&file.path).parent().filter(|d| d.parent() == Some(dir.as_path()))
        {
            let _ = std::fs::remove_dir_all(own);
        }
    }
    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t.as_secs() > 86_400);
        if old {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// A file for a message: `make` gives its bytes.
fn as_file(app: &mut App, c: String, title: String, what: &'static str, pages: u32, make: impl FnOnce(&Library) -> n0te_core::Result<Vec<u8>> + Send + 'static) -> Task<Message> {
    app.save_all();
    crate::saver::flush();
    let root = app.lib.root().to_path_buf();
    app.say(tr("Wird zusammengestellt …"));
    Task::perform(
        api::off(move || -> Result<File, String> {
            let bytes = Library::open(&root).and_then(|l| make(&l)).map_err(|e| e.to_string())?;
            let dir = out_dir().join(n0te_core::ids::new_id(9));
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let path = crate::app::free_path(&dir, if title.trim().is_empty() { "n0te" } else { &title }, "n0te");
            n0te_core::store::write_atomic(&path, &bytes).map_err(|e| e.to_string())?;
            Ok(File { name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), size: bytes.len() as u64, what: what.into(), pages, path: path.to_string_lossy().into_owned(), ..File::default() })
        }),
        move |r| {
            fm(match r {
                Some(Ok(file)) => F::Chat(chat::Msg::Attach(c.clone(), Box::new(Part::File { file }))),
                Some(Err(e)) => F::Failed(e),
                None => F::Nothing,
            })
        },
    )
}

/// "Ganzes Notizbuch als Kopie".
pub fn whole(app: &mut App, c: String) -> Task<Message> {
    let Some((nb, title, n)) = app.pane().map(|o| (o.id.clone(), o.nb.title(), o.nb.sheet_count() as u32)) else { return Task::none() };
    as_file(app, c, title, "notebook", n, move |l| l.export_bundle(&nb))
}

/// The pages picked in "Seiten teilen" for a conversation, as a notebook of their own.
pub fn pages_picked(app: &mut App, c: String, ids: Vec<String>) -> Task<Message> {
    let Some((nb, title)) = app.pane().map(|o| (o.id.clone(), o.nb.title())) else { return Task::none() };
    let n = ids.len() as u32;
    let name = if n == 1 { trf("{}, 1 Seite", &[&title]) } else { trf("{}, {} Seiten", &[&title, &n]) };
    let to = name.clone();
    as_file(app, c, name, "sheets", n, move |l| pages_bundle(l, &nb, &ids, &to))
}

/// A bundle holding only the sheets `ids` of a notebook: made in a library of its own that goes
/// again, so nothing else of the notebook travels.
fn pages_bundle(l: &Library, nb: &str, ids: &[String], title: &str) -> n0te_core::Result<Vec<u8>> {
    let tmp = out_dir().join(format!("make-{}", n0te_core::ids::new_id(9)));
    let make = || -> n0te_core::Result<Vec<u8>> {
        let specs = l.load_notebook(nb)?.sheet_specs();
        let out = Library::open(&tmp)?;
        let new = out.create_notebook(title)?;
        let nid = new.id();
        for (i, s) in ids.iter().enumerate() {
            let Some(spec) = specs.get(s) else { continue };
            let (_, sid) = new.add_sheet(None, i, spec)?;
            let from = l.load_sheet(nb, s)?;
            let to = out.load_sheet(&nid, &sid)?;
            to.import(&from.snapshot()?)?;
            out.save_sheet(&nid, &sid, &to)?;
            for b in from.blobs().into_iter().chain(spec.pdf.as_ref().map(|p| p.0.clone())) {
                if let Ok(data) = l.blob(&b) {
                    out.put_blob(&data)?;
                }
            }
        }
        out.save_notebook(&new)?;
        out.export_bundle(&nid)
    };
    let r = make();
    let _ = std::fs::remove_dir_all(&tmp);
    r
}

// --- what happens -----------------------------------------------------------------------------------

pub fn update(app: &mut App, m: Msg) -> Task<Message> {
    match m {
        Msg::Close => app.friends.give = None,
        Msg::Open(part, cutting, to) => {
            let picture = picture_of(&part);
            app.friends.give = Some(Give { part: *part, picture, cutting, to: to.into_iter().collect(), text: String::new(), note: false, sending: false });
        }
        Msg::Page(sheet) => {
            app.chrome.menu = None;
            return this_page(app, sheet, |part| F::Give(Msg::Open(Box::new(part), false, None)));
        }
        Msg::Selection => {
            app.chrome.menu = None;
            return cutting(app, None);
        }
        Msg::NoteHere(c, spot) => {
            app.friends.menu = None;
            app.chrome.menu = None;
            let Some(h) = page_here(app) else { return Task::none() };
            // Where the view is: right of its middle, clear of what is being read.
            let (sheet, at) = spot.unwrap_or_else(|| {
                let x = (h.view[0].max(0.0) + h.view[2].min(h.size.0)) / 2.0;
                (h.sheet.clone(), [x.clamp(0.0, (h.size.0 - 60.0).max(0.0)), (h.view[1].max(0.0) + 60.0).clamp(0.0, (h.size.1 - 40.0).max(0.0))])
            });
            return place(app, &h.notebook, &sheet, None, Some(at), move |part| F::Give(Msg::NoteOpen(Box::new(part), c.clone())));
        }
        Msg::NoteOpen(part, c) => {
            // One friend only: it is for them.
            let only = app.friends.targets();
            let to = c.or_else(|| (only.len() == 1).then(|| only[0].0.clone()));
            app.friends.give = Some(Give { part: *part, picture: None, cutting: false, to: to.into_iter().collect(), text: String::new(), note: true, sending: false });
            return iced::widget::operation::focus(id("give-text"));
        }
        Msg::To(c) => {
            if let Some(g) = &mut app.friends.give
                && !g.to.remove(&c)
            {
                g.to.insert(c);
            }
        }
        Msg::Text(t) => {
            if let Some(g) = &mut app.friends.give {
                g.text = t.chars().take(4000).collect();
            }
        }
        Msg::AsNote(on) => {
            if let Some(g) = &mut app.friends.give {
                g.note = on;
            }
        }
        Msg::Go => return go(app),
        Msg::Gone(name, sent) => {
            app.friends.give = None;
            // (Where it is now, never "geschickt".)
            app.say(match sent {
                Some(s) => trf("An {}: {}", &[&name, &super::stage(&s)]),
                None => trf("An {}", &[&name]),
            });
            return super::reload(app);
        }
        Msg::Stuck => {
            app.friends.give = None;
            app.friends.notes_due = true;
            app.say(tr("Zettel klebt. Er ist nie im PDF und nicht im Notizbuch."));
            return super::reload(app);
        }
        Msg::NotGone(e) => {
            if let Some(g) = &mut app.friends.give {
                g.sending = false;
            }
            app.say(e);
        }
        Msg::Share => {
            let Some((notebook, title)) = app.pane().map(|o| (o.id.clone(), o.nb.title())) else { return Task::none() };
            let at = app.chrome.menu.take().map(|(_, at)| at);
            app.friends.share = Some(ShareNb { notebook, title, to: HashSet::new(), write: true, at });
        }
        Msg::ShareClose => app.friends.share = None,
        Msg::ShareTo(c) => {
            if let Some(s) = &mut app.friends.share
                && !s.to.remove(&c)
            {
                s.to.insert(c);
            }
        }
        Msg::ShareWrite(on) => {
            if let Some(s) = &mut app.friends.share {
                s.write = on;
            }
        }
        Msg::ShareGo => {
            let Some(s) = app.friends.share.take().filter(|s| !s.to.is_empty()) else { return Task::none() };
            let names: Vec<String> = app.friends.targets().into_iter().filter(|t| s.to.contains(&t.0)).map(|t| t.1).collect();
            let said = trf("An {} geteilt", &[&names.join(", ")]);
            return call(app, move || s.to.iter().try_for_each(|c| api::share(c, &s.notebook, s.write, "").map(drop)), move |()| F::Say(said.clone()));
        }
        Msg::ShareLink => {
            let Some(s) = app.friends.share.take() else { return Task::none() };
            let at = s.at.unwrap_or(Rectangle { x: app.window.width - 60.0, y: 20.0, width: 40.0, height: 40.0 });
            app.chrome.menu = Some((crate::editor::Menu::Share, at));
            return app.handle(Message::Guests(crate::guests::Msg::Sub(Some(crate::guests::Sub::Invite))));
        }
    }
    Task::none()
}

fn picture_of(part: &Part) -> Option<Handle> {
    if let Part::Place { picture, .. } = part { (!picture.is_empty()).then(|| Handle::from_bytes(picture.clone())) } else { None }
}

/// Sends or sticks it to everybody ticked.
fn go(app: &mut App) -> Task<Message> {
    if app.sync.is_none() {
        app.say(tr("n0te verbindet sich noch. Versuch es gleich noch einmal."));
        return Task::none();
    }
    let names: Vec<String> = app.friends.targets().into_iter().filter(|t| app.friends.give.as_ref().is_some_and(|g| g.to.contains(&t.0))).map(|t| t.1).collect();
    let Some(g) = app.friends.give.as_mut().filter(|g| !g.to.is_empty() && !g.sending && (!g.note || !g.text.trim().is_empty())) else { return Task::none() };
    g.sending = true;
    let (to, note, name) = (g.to.clone(), g.note, names.join(", "));
    let mut parts = vec![g.part.clone()];
    if !g.text.trim().is_empty() {
        parts.push(Part::Text { text: g.text.trim().to_string() });
    }
    Task::perform(
        api::off(move || -> Result<Option<Sent>, String> {
            let mut sent = None;
            for c in &to {
                let i = if note { api::stick(c, &parts)? } else { api::send(c, &parts, "")? };
                sent = api::message(c, &i).ok().flatten().and_then(|m| m.sent);
            }
            Ok(sent.filter(|_| to.len() == 1))
        }),
        move |r| match r {
            Some(Ok(_)) if note => gm(Msg::Stuck),
            Some(Ok(s)) => gm(Msg::Gone(name.clone(), s)),
            Some(Err(e)) => gm(Msg::NotGone(e)),
            None => gm(Msg::NotGone(tr("abgebrochen").into())),
        },
    )
}

// --- what shows --------------------------------------------------------------------------------------

/// The dialog's width in this window.
fn wide(app: &App, w: f32) -> f32 {
    w.min(app.window.width - 24.0)
}

pub fn view<'a>(app: &'a App, g: &'a Give) -> Element<'a, Message> {
    let targets = app.friends.targets();
    let names: Vec<&str> = targets.iter().filter(|t| g.to.contains(&t.0)).map(|t| t.1.as_str()).collect();
    let title = if g.note {
        if names.is_empty() { tr("Zettel kleben").to_string() } else { trf("Zettel für {}", &[&look::cut(&names.join(", "), 26)]) }
    } else if g.cutting {
        tr("Ausschnitt schicken").into()
    } else {
        tr("Seite schicken").into()
    };
    let mut col = column![theme::heading(&title, 22.0)].spacing(14);
    let mut pic = column![].spacing(6);
    if let Some(h) = g.picture.as_ref() {
        pic = pic.push(container(image::Image::new(h.clone()).content_fit(ContentFit::Contain).height(190)).center_x(Length::Fill).style(|_: &Theme| container::Style { background: Some(p().surface_2.into()), border: Border { radius: theme::s().card.min(12.0).into(), ..Default::default() }, ..Default::default() }).padding(8));
    }
    col = col.push(pic.push(small(words::line(std::slice::from_ref(&g.part), false, crate::settings_map::en()))));
    // Whom: their round pictures in a row, a tick on the chosen.
    let mut faces = row![].spacing(6);
    for (c, name, colour, friend, n) in targets {
        let on = g.to.contains(&c);
        let mark = friend.map_or(Mark::Count(n), |f| Mark::Online(f.online));
        let pick = column![look::face(&name, colour, 46.0, mark), text(look::cut(&name, 9)).size(look::sz(12.0)).color(if on { p().text } else { look::muted() }).font(if on { theme::title_font() } else { crate::rows::body_font() })].spacing(5).align_x(Alignment::Center);
        let b = button(container(pick).center_x(Length::Fill)).width(74).padding([8, 2]).on_press(gm(Msg::To(c.clone()))).style(move |_, _| button::Style {
            background: on.then(|| alpha(p().accent, 0.14).into()),
            border: Border { color: if on { p().accent } else { iced::Color::TRANSPARENT }, width: 1.5, radius: theme::s().card.min(14.0).into() },
            ..Default::default()
        });
        faces = faces.push(container(b).id(id(&format!("to-{c}"))));
    }
    col = col.push(faces.wrap().vertical_spacing(6));
    let hint = if g.note { tr("Was steht darauf?") } else { tr("Dazu schreiben …") };
    col = col.push(ui::field(hint, &g.text).id(id("give-text")).on_input(|t| gm(Msg::Text(t))).on_submit(gm(Msg::Go)));
    if g.cutting {
        col = col.push(row![column![text(tr("Als Zettel")).size(look::sz(14.5)).color(p().text), small(tr("Klebt an der Stelle, nie im PDF und nicht im Notizbuch."))].spacing(2).width(Length::Fill), rows::switch(g.note, Some(gm(Msg::AsNote(!g.note))))].spacing(10).align_y(Alignment::Center));
    } else if g.note {
        col = col.push(small(tr("Zettel sind nie im PDF und nicht im Notizbuch.")));
    }
    let ok = !g.to.is_empty() && !g.sending && (!g.note || !g.text.trim().is_empty());
    let label = if g.note { tr("Kleben") } else { tr("Schicken") };
    col = col.push(row![ui::btn(tr("Abbrechen"), Kind::Quiet).on_press(gm(Msg::Close)), Space::new().width(Length::Fill), ui::btn(label, Kind::Primary).on_press_maybe(ok.then_some(gm(Msg::Go)))].align_y(Alignment::Center));
    ui::dialog(wide(app, 440.0), col)
}

pub fn share_view<'a>(app: &'a App, s: &'a ShareNb) -> Element<'a, Message> {
    let mut list = column![].spacing(2);
    for (c, name, colour, friend, n) in app.friends.targets() {
        let on = s.to.contains(&c);
        let shared = friend.and_then(|f| f.shares.iter().find(|x| x.notebook == s.notebook));
        let (line, tint) = match (shared, friend) {
            (Some(x), _) => (if x.write { tr("Schreibt mit").to_string() } else { tr("Liest mit").into() }, look::green()),
            (None, Some(f)) if s.write && !f.rules.write => (trf("{} darf nur lesen (Was {} darf).", &[&name, &name]), look::warn()),
            (None, Some(f)) if f.online => (tr("Online").into(), look::muted()),
            (None, Some(_)) => (tr("Kommt an, sobald online").into(), look::muted()),
            (None, None) => (trf("{} Personen", &[&n]), look::muted()),
        };
        let mark = friend.map_or(Mark::Count(n), |f| Mark::Online(f.online));
        list = list.push(container(look::person_row(look::face(&name, colour, 40.0, mark), &name, Some((line, tint)), look::tick(on), Some(gm(Msg::ShareTo(c.clone()))), false)).id(id(&format!("share-{c}"))));
    }
    let n = s.to.len();
    let go = if n == 0 { tr("Einladen").to_string() } else { trf("{} einladen", &[&n]) };
    let link = button(row![ui::glyph(Glyph::Link, p().text, 19.0), text(tr("Jemand anderes per Link")).size(look::sz(14.5)).color(p().text).width(Length::Fill), ui::glyph(Glyph::Forward, look::muted(), 14.0)].spacing(12).align_y(Alignment::Center)).padding([11, 12]).width(Length::Fill).on_press(gm(Msg::ShareLink)).style(ui::item_style(false));
    let col = column![
        theme::heading(&trf("{} teilen", &[&look::cut(&s.title, 24)]), 22.0),
        container(scrollable(list).style(theme::scroll_dark)).max_height((app.window.height - 340.0).max(120.0)),
        rows::segments_w(vec![(tr("Nur lesen").to_string(), !s.write, Some(gm(Msg::ShareWrite(false)))), (tr("Mitschreiben").to_string(), s.write, Some(gm(Msg::ShareWrite(true))))], Length::Fill),
        row![ui::btn(tr("Abbrechen"), Kind::Quiet).on_press(gm(Msg::ShareClose)), Space::new().width(Length::Fill), container(ui::btn(&go, Kind::Primary).on_press_maybe((n > 0).then_some(gm(Msg::ShareGo)))).id(id("share-go"))].align_y(Alignment::Center),
        container(Space::new()).height(1).width(Length::Fill).style(theme::hairline),
        container(link).padding(Padding::ZERO).id(id("share-link")),
    ]
    .spacing(14);
    ui::dialog(wide(app, 440.0), col)
}

#[cfg(test)]
mod tests {
    use super::*;
    use n0te_core::ink::{Brush, InkPoint};
    use n0te_core::notebook::{Background, SheetSpec};

    #[test]
    fn picked_pages_travel_without_the_rest_of_the_notebook() {
        let root = std::env::temp_dir().join(format!("n0te-friends-pages-{}", std::process::id()));
        n0te_platform::paths::keep_apart(&root);
        let l = Library::open(root.join("lib")).unwrap();
        let nb = l.create_notebook("Analysis").unwrap();
        let mut ids = Vec::new();
        for i in 0..3 {
            let (_, s) = nb.add_sheet(None, i, &SheetSpec::a4(Background::Grid)).unwrap();
            let sheet = l.load_sheet(&nb.id(), &s).unwrap();
            let line = |k: f32| (0..8).map(|n| InkPoint { x: 20.0 * n as f32 + k, y: 40.0 + k, pressure: 0.5, t_ms: n * 8 }).collect::<Vec<_>>();
            sheet.add_strokes(&vec![(Brush { width: 1.4, thinning: 0.5, color: 0xFF111111, kind: 0 }, line(i as f32)); i + 1]).unwrap();
            l.save_sheet(&nb.id(), &s, &sheet).unwrap();
            ids.push(s);
        }
        l.save_notebook(&nb).unwrap();
        let bytes = pages_bundle(&l, &nb.id(), &ids[1..2], "Analysis, 1 Seite").unwrap();
        let other = Library::open(root.join("other")).unwrap();
        let got = other.import_bundle(&bytes).unwrap();
        assert_ne!(got, nb.id(), "a notebook of its own, it never merges into the sender's");
        let n = other.load_notebook(&got).unwrap();
        assert_eq!((n.title().as_str(), n.sheet_count()), ("Analysis, 1 Seite", 1));
        let s = other.load_sheet(&got, &n.sheet_order()[0]).unwrap();
        assert_eq!(s.strokes().len(), 2);
        let left = std::fs::read_dir(out_dir()).map(|d| d.count()).unwrap_or(0);
        assert_eq!(left, 0, "the workshop is cleared away");
        let _ = std::fs::remove_dir_all(&root);
    }
}
