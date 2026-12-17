//! "Daneben öffnen" (⧉): a window over the notebook. On top where the choice goes — Links /
//! Rechts (upright Oben / Unten); with two notebooks open, which of them it replaces. Tabs:
//! Notizbücher (the library's places on the left — Zuletzt, Angeheftet, Alle, the folders,
//! Geteilt mit mir — their covers on the right, one search through all of them), Seiten von hier
//! (this notebook again, at a page), Webseite (an address, the browser, the bookmarks and pages
//! seen lately). One click opens. More than two panes (settings): "Bereich teilen" at its foot.
//! The tablet has the same window (BesidePicker.kt, NotebookActivity's BesideDialog).

use std::collections::{HashMap, HashSet};
use std::time::{Duration, SystemTime};

use iced::widget::{Space, button, column, container, opaque, responsive, row, scrollable, stack, text, text_input};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding};
use n0te_core::notebook::OutlineRow;

use crate::app::{App, Entry, Message, Open};
use crate::i18n::{tr, trf};
use crate::library::{Site, age, fit};
use crate::split::{MAX_PANES, Menu, Msg, Split, find_id, menu_id, sm};
use crate::ui::{self, Glyph};
use crate::{pages, theme};

/// At most this many notebooks under "Zuletzt".
pub const RECENT: usize = 24;
/// At most this many page pictures at once (they are drawn, not only listed): around the page in
/// view, or the first ones found.
const PAGES_SHOWN: usize = 48;
/// The window's size at most (smaller windows: what there is, less a margin).
const W: f32 = 780.0;
const H: f32 = 664.0;
/// Narrower than this the places are a row of chips above the covers.
const ROOMY: f32 = 620.0;
/// The left column's width.
const COLUMN: f32 = 210.0;

// --- what it shows, without any screen ---------------------------------------------------------

/// The window's tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Books,
    Pages,
    Web,
}

impl Tab {
    pub const ALL: [Tab; 3] = [Tab::Books, Tab::Pages, Tab::Web];

    /// As the settings keep it (the tablet's keys).
    pub fn key(self) -> &'static str {
        match self {
            Tab::Books => "books",
            Tab::Pages => "pages",
            Tab::Web => "web",
        }
    }

    pub fn from_key(k: &str) -> Tab {
        Tab::ALL.into_iter().find(|t| t.key() == k).unwrap_or_default()
    }

    pub fn label(self) -> &'static str {
        match self {
            Tab::Books => tr("Notizbücher"),
            Tab::Pages => tr("Seiten von hier"),
            Tab::Web => tr("Webseite"),
        }
    }
}

/// Where in the library the window looks.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Place {
    #[default]
    Recent,
    Pinned,
    All,
    Folder(String),
    Shared,
}

/// One entry of the left column: the place, its name, how deep (folders), how many notebooks.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaceRow {
    pub place: Place,
    pub name: String,
    pub depth: usize,
    pub count: Option<usize>,
}

fn opened_at(opened: &[(String, u64)], id: &str) -> u64 {
    opened.iter().find(|(i, _)| i == id).map(|(_, t)| *t).unwrap_or(0)
}

fn by_name(a: &Entry, b: &Entry) -> std::cmp::Ordering {
    a.title.to_lowercase().cmp(&b.title.to_lowercase()).then_with(|| a.id.cmp(&b.id))
}

/// The left column: Zuletzt, Angeheftet (when any are), Alle, the folder tree (counts with the
/// subfolders'), Geteilt mit mir (when any are; `shared`: the notebooks joined as a guest).
pub fn places(entries: &[Entry], shared: &HashSet<String>) -> Vec<PlaceRow> {
    let mut out = vec![PlaceRow { place: Place::Recent, name: tr("Zuletzt").into(), depth: 0, count: None }];
    let pins = entries.iter().filter(|e| e.pinned).count();
    if pins > 0 {
        out.push(PlaceRow { place: Place::Pinned, name: tr("Angeheftet").into(), depth: 0, count: Some(pins) });
    }
    out.push(PlaceRow { place: Place::All, name: tr("Alle").into(), depth: 0, count: Some(entries.len()) });
    for f in crate::shelf::folder_rows(entries.iter().map(|e| e.folder.as_str()), std::iter::empty::<&str>()) {
        out.push(PlaceRow { place: Place::Folder(f.path), name: f.name, depth: f.depth, count: Some(f.count) });
    }
    let joined = entries.iter().filter(|e| shared.contains(&e.id)).count();
    if joined > 0 {
        out.push(PlaceRow { place: Place::Shared, name: tr("Geteilt mit mir").into(), depth: 0, count: Some(joined) });
    }
    out
}

/// The notebooks shown at `place`; something typed searches the whole library (title, folder,
/// tags; the ones opened lately first). `hidden`: the notebooks already on screen. "Zuletzt":
/// opened lately, newest first; none opened yet: all of them, by name.
pub fn shown<'a>(entries: &'a [Entry], opened: &[(String, u64)], place: &Place, query: &str, shared: &HashSet<String>, hidden: &HashSet<String>) -> Vec<&'a Entry> {
    let all: Vec<&Entry> = entries.iter().filter(|e| !hidden.contains(&e.id)).collect();
    if !query.trim().is_empty() {
        let mut found: Vec<&Entry> = all.into_iter().filter(|e| crate::shelf::matches(e, query)).collect();
        found.sort_by(|a, b| opened_at(opened, &b.id).cmp(&opened_at(opened, &a.id)).then_with(|| by_name(a, b)));
        return found;
    }
    let mut out: Vec<&Entry> = match place {
        Place::Recent => {
            let mut seen: Vec<&Entry> = all.iter().copied().filter(|e| opened_at(opened, &e.id) > 0).collect();
            if !seen.is_empty() {
                seen.sort_by(|a, b| opened_at(opened, &b.id).cmp(&opened_at(opened, &a.id)).then_with(|| by_name(a, b)));
                seen.truncate(RECENT);
                return seen;
            }
            all
        }
        Place::Pinned => all.into_iter().filter(|e| e.pinned).collect(),
        Place::All => all,
        Place::Folder(path) => all.into_iter().filter(|e| crate::shelf::within(&n0te_core::notebook::folder_path(&e.folder), path)).collect(),
        Place::Shared => all.into_iter().filter(|e| shared.contains(&e.id)).collect(),
    };
    out.sort_by(|a, b| by_name(a, b));
    out
}

/// For the search: lower case, umlauts spelled out (as the library's search).
fn plain(s: &str) -> String {
    s.to_lowercase().replace('ä', "ae").replace('ö', "oe").replace('ü', "ue").replace('ß', "ss")
}

/// A page matches when its number is typed or its title holds every word typed.
pub fn page_matches(title: &str, number: u32, query: &str) -> bool {
    let q = plain(query.trim());
    if q.is_empty() || q == number.to_string() {
        return true;
    }
    let t = plain(title);
    q.split(' ').filter(|w| !w.is_empty()).all(|w| t.contains(w))
}

/// The two places' names: side by side Links / Rechts, upright Oben / Unten.
pub fn slot_names(side_by_side: bool) -> [&'static str; 2] {
    if side_by_side { [tr("Links"), tr("Rechts")] } else { [tr("Oben"), tr("Unten")] }
}

/// Where the choice goes when the window opens: with two open the pane not in use (the other
/// one), alone the side used last (`remembered`: 0 left / top, 1 right / bottom).
pub fn first_slot(panes: usize, active_slot: usize, remembered: usize) -> usize {
    if panes >= 2 { 1 - active_slot.min(1) } else { remembered.min(1) }
}

impl Menu {
    /// The window as it opens: the tab shown last, "Zuletzt", nothing typed, the place as
    /// [`first_slot`] says.
    pub fn new(settings: &crate::settings::Settings, s: &Split) -> Menu {
        let two = s.panes.len() >= 2 && s.grid.is_none();
        let active = s.index(s.active).unwrap_or(0);
        Menu { tab: Tab::from_key(&settings.beside_tab), slot: first_slot(if two { 2 } else { 1 }, active, settings.beside_slot), ..Menu::default() }
    }
}

/// What Enter in the window's field opens: the first notebook found, the first page found (this
/// notebook's id and the page), or the address typed (a search when it isn't one).
pub enum First {
    Notebook(String, Option<String>),
    Web(String),
}

pub fn first(app: &App, s: &Split, m: &Menu) -> Option<First> {
    match m.tab {
        Tab::Books => {
            let (shared, hidden) = (joined(app), on_screen(s));
            shown(&app.entries, &app.settings.lib_opened, &m.place, &m.query, &shared, &hidden).first().map(|e| First::Notebook(e.id.clone(), None))
        }
        Tab::Pages => {
            let me = s.active_pane();
            page_list(me, &m.pages).first().map(|&i| First::Notebook(me.id.clone(), Some(me.pages.pages[i].placed.sheet_id.clone())))
        }
        Tab::Web => n0te_core::webshare::address_in(app.settings.web_engine, &m.address).map(First::Web),
    }
}

fn joined(app: &App) -> HashSet<String> {
    app.joined.iter().map(|j| j.notebook.clone()).collect()
}

fn on_screen(s: &Split) -> HashSet<String> {
    s.panes.iter().map(|p| p.id.clone()).collect()
}

/// The pages' titles (the outline's), by sheet.
fn titles(me: &Open) -> HashMap<&str, &str> {
    me.rows
        .iter()
        .filter_map(|r| match r {
            OutlineRow::Sheet { sheet_id, title, .. } => Some((sheet_id.as_str(), title.as_str())),
            OutlineRow::Group { .. } => None,
        })
        .collect()
}

/// This notebook's pages that match what is typed (indexes into its pages).
fn page_list(me: &Open, query: &str) -> Vec<usize> {
    let titles = titles(me);
    me.pages
        .mains()
        .into_iter()
        .filter(|&i| {
            let p = &me.pages.pages[i].placed;
            page_matches(titles.get(p.sheet_id.as_str()).copied().unwrap_or(""), p.number, query)
        })
        .collect()
}

// --- how it looks ------------------------------------------------------------------------------

/// The window over the dimmed notebook, in the middle; a click beside it closes it (Esc too, in
/// app.rs).
pub fn layer<'a>(app: &'a App, s: &'a Split, m: &'a Menu) -> Element<'a, Message> {
    stack![
        ui::scrim_layer(sm(Msg::Menu(None))),
        responsive(move |size| {
            let (w, h) = ((size.width - 48.0).clamp(280.0, W), (size.height - 48.0).clamp(300.0, H));
            container(opaque(window(app, s, m, w, h, size.width >= size.height))).center(Length::Fill).into()
        }),
    ]
    .into()
}

fn line<'a>(vertical: bool) -> Element<'a, Message> {
    let c = container(Space::new()).style(|_| container::Style { background: Some(theme::p().border.into()), ..Default::default() });
    if vertical { c.width(1).height(Length::Fill).into() } else { c.width(Length::Fill).height(1).into() }
}

fn window<'a>(app: &'a App, s: &'a Split, m: &'a Menu, w: f32, h: f32, across: bool) -> Element<'a, Message> {
    let grid = s.grid.is_some();
    let two = s.panes.len() >= 2 && !grid;
    let mut head = row![theme::heading(tr("Daneben öffnen"), 20.0).width(Length::Fill).wrapping(text::Wrapping::None)].spacing(8).align_y(Alignment::Center);
    if !grid {
        if two {
            head = head.push(theme::caption(tr("Ersetzt")));
        }
        head = head.push(slot_switch(across, m.slot));
    }
    let close = button(container(ui::glyph(Glyph::Close, theme::p().text, 20.0)).center(40)).padding(0).width(40).height(40).on_press(sm(Msg::Menu(None))).style(ui::item_style(false));
    head = head.push(container(close).id(menu_id("close")));
    let tabs = Tab::ALL.into_iter().fold(row![].spacing(24), |r, t| r.push(tab(t, m.tab == t)));
    let roomy = w >= ROOMY;
    let body: Element<'a, Message> = match m.tab {
        Tab::Books => books(app, s, m, roomy, w),
        Tab::Pages => pages_tab(s, m, w - 40.0),
        Tab::Web => web(app, m),
    };
    let mut col = column![
        container(head).padding(Padding { top: 12.0, right: 10.0, bottom: 4.0, left: 24.0 }),
        container(tabs).padding([0, 24]),
        line(false),
        container(body).width(Length::Fill).height(Length::Fill),
    ];
    // More than two panes (settings): this pane split once more.
    if app.settings.many_panes && s.web.is_none() && s.panes.len() < MAX_PANES {
        let split = |label: &str, across: bool, what: &str| container(ui::btn(label, ui::Kind::Quiet).on_press(sm(Msg::SplitPane(across)))).id(menu_id(what));
        col = col.push(line(false)).push(
            container(row![theme::caption(tr("Bereich teilen")).width(Length::Fill), split(tr("Nebeneinander"), true, "split-across"), split(tr("Untereinander"), false, "split-down")].spacing(8).align_y(Alignment::Center))
                .padding([8, 20]),
        );
    }
    container(col).width(w).height(h).style(theme::panel).into()
}

/// Links | Rechts (Oben | Unten): where the choice goes, each with a little picture of the halves.
fn slot_switch<'a>(across: bool, slot: usize) -> Element<'a, Message> {
    let names = slot_names(across);
    let mut r = row![].spacing(2);
    for (i, name) in names.into_iter().enumerate() {
        let on = i == slot;
        let fg = if on { theme::p().chrome } else { theme::p().text };
        let content = row![half(across, i, fg), text(theme::cased(name)).font(theme::label_font()).size(11).color(fg).wrapping(text::Wrapping::None)].spacing(6).align_y(Alignment::Center);
        let b = button(content).padding([7, 10]).on_press(sm(Msg::Slot(i))).style(move |_, status| button::Style {
            background: if on { Some(theme::p().text.into()) } else { matches!(status, button::Status::Hovered | button::Status::Pressed).then(|| Background::Color(theme::alpha(theme::p().text, 0.08))) },
            border: Border { radius: 15.0.into(), ..Default::default() },
            ..Default::default()
        });
        r = r.push(container(b).id(menu_id(&format!("slot-{i}"))));
    }
    container(r)
        .padding(3)
        .style(|_| container::Style { background: Some(theme::p().chrome.into()), border: Border { color: theme::p().border, width: 1.0, radius: 18.0.into() }, ..Default::default() })
        .into()
}

/// A frame with the `half` (0: left / top) filled.
fn half<'a>(across: bool, half: usize, color: Color) -> Element<'a, Message> {
    let fill = container(Space::new())
        .width(if across { Length::Fixed(5.0) } else { Length::Fill })
        .height(if across { Length::Fill } else { Length::Fixed(3.5) })
        .style(move |_| container::Style { background: Some(color.into()), border: Border { radius: 1.0.into(), ..Default::default() }, ..Default::default() });
    let inner: Element<'a, Message> = match (across, half) {
        (true, 0) => row![fill, Space::new().width(Length::Fill)].into(),
        (true, _) => row![Space::new().width(Length::Fill), fill].into(),
        (false, 0) => column![fill, Space::new().height(Length::Fill)].into(),
        (false, _) => column![Space::new().height(Length::Fill), fill].into(),
    };
    container(inner).width(16).height(12).padding(2).style(move |_| container::Style { border: Border { color, width: 1.5, radius: 2.0.into() }, ..Default::default() }).into()
}

/// A tab: its name, underlined in the accent when chosen.
fn tab<'a>(t: Tab, on: bool) -> Element<'a, Message> {
    let label = text(t.label()).size(14).font(theme::SANS_MEDIUM).color(if on { theme::p().text } else { theme::p().muted }).wrapping(text::Wrapping::None);
    let under = container(Space::new()).width(Length::Fill).height(2).style(move |_| container::Style { background: on.then(|| Background::Color(theme::p().accent)), ..Default::default() });
    let b = button(column![container(label).padding([11, 0]), under]).padding(0).on_press(sm(Msg::Tab(t))).style(|_, _| button::Style::default());
    container(b).id(menu_id(&format!("tab-{}", t.key()))).into()
}

/// A field of the window: the icon in it, what Enter does ([`Msg::Go`]).
fn field<'a>(id: iced::widget::Id, hint: &str, value: &'a str, g: Glyph, change: fn(String) -> Msg) -> Element<'a, Message> {
    let input = text_input(hint, value).id(id).on_input(move |q| sm(change(q))).on_submit(sm(Msg::Go)).padding(Padding { top: 10.0, right: 10.0, bottom: 10.0, left: 36.0 }).size(14).style(theme::field);
    stack![input, container(ui::glyph(g, theme::p().muted, 16.0)).padding(Padding { left: 12.0, ..Padding::ZERO }).center_y(Length::Fill)].into()
}

/// Cells at least `cell` px wide, as many to a row as fit in `width` with `gap` between them.
fn grid<'a>(cells: Vec<Element<'a, Message>>, width: f32, cell: f32, gap: f32) -> Element<'a, Message> {
    let cols = (((width + gap) / (cell + gap)).floor() as usize).max(1);
    let w = cell_width(width, cell, gap);
    let mut col = column![].spacing(gap + 4.0);
    let mut it = cells.into_iter().peekable();
    while it.peek().is_some() {
        let mut r = row![].spacing(gap);
        let mut n = 0;
        for c in it.by_ref().take(cols) {
            r = r.push(container(c).width(w));
            n += 1;
        }
        for _ in n..cols {
            r = r.push(Space::new().width(w));
        }
        col = col.push(r);
    }
    col.into()
}

/// How wide the cells of a grid `width` px wide get (to size what goes into them).
fn cell_width(width: f32, cell: f32, gap: f32) -> f32 {
    let cols = (((width + gap) / (cell + gap)).floor() as usize).max(1);
    ((width - gap * (cols as f32 - 1.0)) / cols as f32).floor()
}

fn muted<'a>(words: impl Into<String>) -> Element<'a, Message> {
    container(text(words.into()).size(13).color(theme::p().muted)).padding([10, 0]).into()
}

/// "Notizbücher": the library's places (a column; chips in a narrow window), the covers there,
/// one search through all; under "Zuletzt" first this notebook again at its page.
fn books<'a>(app: &'a App, s: &'a Split, m: &'a Menu, roomy: bool, w: f32) -> Element<'a, Message> {
    let shared = joined(app);
    let hidden = on_screen(s);
    let list = shown(&app.entries, &app.settings.lib_opened, &m.place, &m.query, &shared, &hidden);
    let recent = m.place == Place::Recent && m.query.trim().is_empty();
    let searching = !m.query.trim().is_empty();
    // The covers' room: the window less the column (roomy) and the padding, less a scroll bar.
    let room = if roomy { w - COLUMN - 1.0 - 40.0 - 10.0 } else { w - 32.0 - 10.0 };
    let cw = cell_width(room, 118.0, 14.0);
    let mut cells: Vec<Element<'a, Message>> = Vec::new();
    if recent {
        cells.push(again_card(s, cw));
    }
    for &e in &list {
        cells.push(book_card(app, e, recent, cw));
    }
    let covers = grid(cells, room, 118.0, 14.0);
    let mut covers = column![covers];
    if list.is_empty() {
        let none = if app.entries.iter().all(|e| hidden.contains(&e.id)) {
            tr("Noch keine anderen Notizbücher")
        } else if searching {
            tr("Nichts gefunden")
        } else {
            tr("Hier ist nichts")
        };
        covers = covers.push(muted(none));
    }
    let covers = scrollable(container(covers).padding(Padding { right: 10.0, bottom: 16.0, ..Padding::ZERO })).style(theme::scroll_dark).height(Length::Fill);
    let search = field(find_id(), tr("Alle Notizbücher durchsuchen"), &m.query, Glyph::Search, Msg::Query);
    let rows = places(&app.entries, &shared);
    if roomy {
        let mut left = column![].spacing(2);
        for r in &rows {
            left = left.push(place_row(r, r.place == m.place && !searching));
        }
        let left = scrollable(container(left).padding([12, 10])).style(theme::scroll_dark).height(Length::Fill);
        row![container(left).width(COLUMN), line(true), container(column![search, covers].spacing(14)).padding(Padding { top: 14.0, right: 10.0, bottom: 0.0, left: 20.0 })].into()
    } else {
        let mut chips = row![].spacing(6);
        for r in &rows {
            let on = r.place == m.place && !searching;
            chips = chips.push(ui::small_choice(&r.name, on).on_press(sm(Msg::Place(r.place.clone()))));
        }
        let chips = scrollable(container(chips).padding(Padding { bottom: 6.0, ..Padding::ZERO }))
            .direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(3).scroller_width(3)))
            .style(theme::scroll_dark);
        container(column![chips, search, covers].spacing(12)).padding(Padding { top: 12.0, right: 6.0, bottom: 0.0, left: 16.0 }).into()
    }
}

/// A place in the left column: its icon, name (folders indented), how many notebooks.
fn place_row<'a>(r: &PlaceRow, on: bool) -> Element<'a, Message> {
    let g = match r.place {
        Place::Recent => Glyph::Clock,
        Place::Pinned => Glyph::Pin,
        Place::All => Glyph::Grid,
        Place::Folder(_) => Glyph::Folder,
        Place::Shared => Glyph::Share,
    };
    let mut content = row![
        ui::glyph(g, if on { theme::p().text } else { theme::p().muted }, 16.0),
        text(fit(&r.name, 22usize.saturating_sub(2 * r.depth).max(8))).size(13.5).wrapping(text::Wrapping::None).width(Length::Fill),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    if let Some(n) = r.count {
        content = content.push(text(n.to_string()).size(11).font(theme::meta_font()).color(theme::p().muted));
    }
    let what = match &r.place {
        Place::Folder(p) => format!("place-folder-{p}"),
        other => format!("place-{other:?}").to_lowercase(),
    };
    let b = button(content).padding(Padding { top: 9.0, right: 10.0, bottom: 9.0, left: 10.0 + 14.0 * r.depth as f32 }).width(Length::Fill).on_press(sm(Msg::Place(r.place.clone()))).style(ui::item_style(false));
    container(b)
        .id(menu_id(&what))
        .style(move |_| container::Style { background: on.then(|| Background::Color(theme::p().surface_2)), border: Border { radius: 10.0.into(), ..Default::default() }, ..Default::default() })
        .into()
}

/// A notebook: its cover, title, and when it was opened (under "Zuletzt") or how many pages it has.
fn book_card<'a>(app: &'a App, e: &'a Entry, recent: bool, w: f32) -> Element<'a, Message> {
    let opened = opened_at(&app.settings.lib_opened, &e.id);
    let meta = if recent && opened > 0 {
        age(SystemTime::UNIX_EPOCH + Duration::from_millis(opened))
    } else if e.sheets == 1 {
        tr("1 Seite").to_string()
    } else {
        trf("{} Seiten", &[&e.sheets])
    };
    let title = if e.title.trim().is_empty() { tr("Ohne Titel").to_string() } else { e.title.clone() };
    let cover = container(crate::library::cover_art(app, &e.id, &e.cover, &e.title, w, (w * 4.0 / 3.0).round(), Site::Dialog))
        .style(|_| container::Style { border: Border { color: theme::p().border, width: 1.0, radius: 10.0.into() }, ..Default::default() });
    let words = column![
        text(fit(&title, (w / 7.4) as usize)).size(13).font(theme::SANS_BOLD).wrapping(text::Wrapping::None),
        text(theme::cased(&meta)).size(10.5).font(theme::meta_font()).color(theme::p().muted).wrapping(text::Wrapping::None),
    ]
    .spacing(2);
    let b = button(column![cover, words].spacing(8)).padding(0).width(w).on_press(sm(Msg::Beside(e.id.clone(), None))).style(ui::item_style(false));
    container(b).id(menu_id(&format!("nb-{}", e.id))).into()
}

/// "Diese Seite nochmal": this notebook beside itself, at the page in view.
fn again_card<'a>(s: &'a Split, w: f32) -> Element<'a, Message> {
    let me = s.active_pane();
    let accent = theme::p().accent;
    let number = me.pages.current_number(&me.camera);
    let mut inside = column![ui::glyph(Glyph::Copy, accent, 28.0)].spacing(8).align_x(Alignment::Center);
    if number > 0 {
        inside = inside.push(text(theme::cased(&trf("Seite {}", &[&number]))).size(11).font(theme::meta_font()).color(accent));
    }
    let card = container(inside).center_x(w).center_y((w * 4.0 / 3.0).round()).style(move |_| container::Style {
        background: Some(theme::alpha(accent, 0.08).into()),
        border: Border { color: accent, width: 1.5, radius: 10.0.into() },
        ..Default::default()
    });
    let title = me.nb.title();
    let title = if title.trim().is_empty() { tr("Dieses Notizbuch").to_string() } else { title };
    let words = column![
        text(tr("Diese Seite nochmal")).size(13).font(theme::SANS_BOLD).wrapping(text::Wrapping::None),
        text(theme::cased(&fit(&title, (w / 7.0) as usize))).size(10.5).font(theme::meta_font()).color(theme::p().muted).wrapping(text::Wrapping::None),
    ]
    .spacing(2);
    let b = button(column![card, words].spacing(8)).padding(0).width(w).on_press(sm(Msg::Again)).style(ui::item_style(false));
    container(b).id(menu_id("again")).into()
}

/// "Seiten von hier": this notebook again beside, at a page picked from its pictures (the one in
/// view marked).
fn pages_tab<'a>(s: &'a Split, m: &'a Menu, width: f32) -> Element<'a, Message> {
    let me = s.active_pane();
    let current = me.pages.current_number(&me.camera);
    let titles = titles(me);
    let found = page_list(me, &m.pages);
    let searching = !m.pages.trim().is_empty();
    // Not searching: the pages around the one in view (the pictures are drawn; not all at once).
    let here = found.iter().position(|&i| me.pages.pages[i].placed.number == current).unwrap_or(0);
    let start = if searching { 0 } else { here.saturating_sub(6).min(found.len().saturating_sub(PAGES_SHOWN)) };
    let end = (start + PAGES_SHOWN).min(found.len());
    let room = width - 10.0;
    let cw = cell_width(room, 112.0, 12.0);
    let mut cells: Vec<Element<'a, Message>> = Vec::new();
    for &i in &found[start..end] {
        let placed = &me.pages.pages[i].placed;
        let here = placed.number == current;
        let title = titles.get(placed.sheet_id.as_str()).copied().unwrap_or("").trim();
        let label = if here {
            tr("Diese Seite").to_string()
        } else if title.is_empty() {
            trf("Seite {}", &[&placed.number])
        } else {
            fit(&format!("{} · {title}", placed.number), (cw / 6.4) as usize)
        };
        let label = text(label).size(11).font(if here { theme::SANS_BOLD } else { theme::SANS }).color(if here { theme::p().accent } else { theme::p().muted }).wrapping(text::Wrapping::None);
        let tile = column![pages::thumb(&me.pages, i, (cw - 12.0).min(104.0), here), label].spacing(5).align_x(Alignment::Center);
        let b = button(container(tile).center_x(Length::Fill)).padding(Padding { bottom: 2.0, ..Padding::ZERO }).width(cw).on_press(sm(Msg::Beside(me.id.clone(), Some(placed.sheet_id.clone())))).style(ui::item_style(false));
        cells.push(container(b).id(menu_id(&format!("page-{}", placed.sheet_id))).into());
    }
    let thumbs = grid(cells, room, 112.0, 12.0);
    let mut list = column![thumbs];
    if found.is_empty() {
        list = list.push(muted(if me.pages.mains().is_empty() { tr("Noch keine Seiten") } else { tr("Nichts gefunden") }));
    } else if end - start < found.len() {
        list = list.push(muted(trf("{} weitere Seiten: suchen findet sie", &[&(found.len() - (end - start))])));
    }
    let list = scrollable(container(list).padding(Padding { right: 10.0, bottom: 16.0, ..Padding::ZERO })).style(theme::scroll_dark).height(Length::Fill);
    container(column![field(menu_id("pages-find"), tr("Seitentitel oder Nummer"), &m.pages, Glyph::Search, Msg::PagesQuery), list].spacing(14))
        .padding(Padding { top: 14.0, right: 10.0, bottom: 0.0, left: 20.0 })
        .into()
}

/// "Webseite": an address or search words, the browser's start page, the bookmarks and pages seen lately.
fn web<'a>(app: &'a App, m: &'a Menu) -> Element<'a, Message> {
    let open = ui::btn(tr("Öffnen"), ui::Kind::Primary).on_press_maybe((!m.address.trim().is_empty()).then(|| sm(Msg::Go)));
    let top = row![container(field(menu_id("address"), tr("Adresse oder Suchbegriff"), &m.address, Glyph::Globe, Msg::Address)).width(Length::Fill), container(open).id(menu_id("go"))]
        .spacing(10)
        .align_y(Alignment::Center);
    let mut list = column![web_row(Glyph::WebPage, tr("Browser öffnen").to_string(), tr("Startseite und deine Tabs").to_string(), sm(Msg::Browser), "browser")];
    list = list.push(container(theme::caption(if m.address.trim().is_empty() { tr("Lesezeichen und zuletzt besucht") } else { tr("Vorschläge") })).padding(Padding { top: 12.0, bottom: 4.0, ..Padding::ZERO }));
    let found = n0te_core::browser::suggestions(&app.settings.web_bookmarks, &app.settings.web_history, &m.address, 8);
    if found.is_empty() {
        list = list.push(muted(if m.address.trim().is_empty() { tr("Noch keine Lesezeichen") } else { tr("Enter öffnet die Adresse oder sucht danach") }));
    }
    for (i, f) in found.into_iter().enumerate() {
        let name = if f.title.trim().is_empty() { f.url.clone() } else { f.title.clone() };
        let at = f.url.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.").to_string();
        list = list.push(web_row(if f.bookmark { Glyph::Favorite } else { Glyph::Clock }, name, at, sm(Msg::Web(f.url)), &format!("web-{i}")));
    }
    let list = scrollable(container(list).padding(Padding { right: 10.0, bottom: 16.0, ..Padding::ZERO })).style(theme::scroll_dark).height(Length::Fill);
    container(column![top, list].spacing(10)).padding(Padding { top: 14.0, right: 10.0, bottom: 0.0, left: 20.0 }).into()
}

/// A row of the Webseite tab: an icon, the page's name and its address.
fn web_row<'a>(g: Glyph, name: String, at: String, on: Message, what: &str) -> Element<'a, Message> {
    let words = column![
        text(fit(&name, 60)).size(14).wrapping(text::Wrapping::None),
        text(fit(&at, 70)).size(11).font(theme::meta_font()).color(theme::p().muted).wrapping(text::Wrapping::None),
    ]
    .spacing(1);
    let b = button(row![ui::glyph(g, theme::p().muted, 18.0), words].spacing(12).align_y(Alignment::Center)).padding([7, 6]).width(Length::Fill).on_press(on).style(ui::item_style(false));
    container(b).id(menu_id(what)).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, title: &str, folder: &str, pinned: bool, tags: &[&str]) -> Entry {
        Entry { id: id.into(), title: title.into(), folder: folder.into(), sheets: 1, cover: String::new(), modified: None, tags: tags.iter().map(|t| t.to_string()).collect(), pinned }
    }

    fn library() -> (Vec<Entry>, Vec<(String, u64)>) {
        let e = vec![
            entry("a", "Analysis Kapitel 4", "Uni/Analysis", false, &[]),
            entry("b", "Lineare Algebra", "Uni", true, &[]),
            entry("c", "Physik Mitschrift", "Uni/Physik", false, &["Klausur"]),
            entry("d", "Ideen", "", false, &[]),
            entry("e", "Rezepte", "", false, &[]),
        ];
        (e, vec![("b".into(), 900), ("a".into(), 500), ("d".into(), 100)])
    }

    #[test]
    fn the_column_shows_only_what_there_is() {
        let (e, _) = library();
        let names: Vec<String> = places(&e, &HashSet::new()).into_iter().map(|r| r.name).collect();
        assert_eq!(names, ["Zuletzt", "Angeheftet", "Alle", "Uni", "Analysis", "Physik"]);
        let unpinned: Vec<Entry> = e.into_iter().filter(|x| !x.pinned).collect();
        let rows = places(&unpinned, &HashSet::from(["e".to_string()]));
        assert_eq!(rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["Zuletzt", "Alle", "Uni", "Analysis", "Physik", "Geteilt mit mir"]);
        let uni = rows.iter().find(|r| r.name == "Uni").unwrap();
        assert_eq!((uni.depth, uni.count), (0, Some(2)), "with its subfolders");
        assert_eq!(rows.iter().find(|r| r.name == "Physik").unwrap().depth, 1);
    }

    #[test]
    fn each_place_lists_its_notebooks() {
        let (e, opened) = library();
        let shared = HashSet::from(["e".to_string()]);
        let ids = |p: Place, q: &str, hidden: &[&str]| -> Vec<String> {
            let hidden: HashSet<String> = hidden.iter().map(|h| h.to_string()).collect();
            shown(&e, &opened, &p, q, &shared, &hidden).into_iter().map(|x| x.id.clone()).collect()
        };
        assert_eq!(ids(Place::Recent, "", &[]), ["b", "a", "d"], "opened lately, newest first");
        assert_eq!(ids(Place::Pinned, "", &[]), ["b"]);
        assert_eq!(ids(Place::All, "", &[]), ["a", "d", "b", "c", "e"]);
        assert_eq!(ids(Place::Folder("Uni".into()), "", &[]), ["a", "b", "c"], "with its subfolders");
        assert_eq!(ids(Place::Folder("Uni/Analysis".into()), "", &[]), ["a"]);
        assert_eq!(ids(Place::Shared, "", &[]), ["e"]);
        assert_eq!(ids(Place::Recent, "", &["b"]), ["a", "d"], "what is on screen is left out");
        // A search looks through the whole library, wherever the window looks.
        assert_eq!(ids(Place::Pinned, "uni kap", &[]), ["a"]);
        assert_eq!(ids(Place::Pinned, "klausur", &[]), ["c"], "tags count");
        assert_eq!(ids(Place::Pinned, "uni", &[]), ["b", "a", "c"], "folder words count; opened lately first");
        // Nothing opened yet: all of them, so the window isn't empty for nothing.
        assert_eq!(shown(&e, &[], &Place::Recent, "", &shared, &HashSet::new()).len(), 5);
    }

    #[test]
    fn pages_match_by_title_or_number() {
        assert!(page_matches("V02 · Vollständigkeit", 3, "voll"));
        assert!(page_matches("Übungen", 4, "uebung"));
        assert!(page_matches("", 12, "12"));
        assert!(!page_matches("Deckblatt", 1, "12"));
        assert!(page_matches("Deckblatt", 1, " "));
    }

    #[test]
    fn the_choice_goes_beside_or_into_the_other_pane() {
        assert_eq!(slot_names(true), ["Links", "Rechts"]);
        assert_eq!(slot_names(false), ["Oben", "Unten"]);
        assert_eq!((first_slot(1, 0, 1), first_slot(1, 0, 0)), (1, 0), "alone: the side used last");
        assert_eq!((first_slot(2, 0, 0), first_slot(2, 1, 1)), (1, 0), "two: the one not in use");
        assert_eq!((Tab::from_key("pages"), Tab::from_key("nonsense")), (Tab::Pages, Tab::Books));
    }
}
