//! The library screen, as on the tablet (LibraryActivity.kt): the head with the wordmark and
//! the main buttons, the sidebar with folders and tags (see `shelf`), and the notebooks of what
//! is picked there: the start (pages written on last, opened last, pinned, folders, the rest),
//! a folder, a tag, a search — as cards with their cover or as a list. Its dialogs (a new
//! notebook, an invite, imports, …) are the tablet's, over the dimmed library.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use iced::advanced::graphics::mesh::{self, Mesh, Renderer as _};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{Tree, Widget};
use iced::alignment::Horizontal;
use iced::widget::canvas::{self, Path as Shape, Stroke};
use iced::widget::{Space, button, canvas as canvas_widget, column, container, opaque, responsive, row, scrollable, stack, text};
use iced::{Alignment, Border, Color, Element, Length, Padding, Point, Rectangle, Renderer, Size, Task, Theme, Transformation, Vector, mouse};

use n0te_core::format;
use n0te_core::notebook::{Background, OutlineRow, SheetSpec};
use n0te_core::store::Library;

use crate::app::{App, Entry, ExportWhat, Message, Open};
use crate::i18n::{tr, trc, trf};
use crate::shelf::{self, FolderRow, Msg, Pick, Target};
use crate::ui::{self, Glyph, Kind};
use crate::{theme, widgets};

fn sm(m: Msg) -> Message {
    Message::Shelf(m)
}

// --- the screen --------------------------------------------------------------------------------

pub fn view(app: &App) -> Element<'_, Message> {
    let s = &app.shelf;
    let searching = !s.query.trim().is_empty();
    let home = s.pick == Pick::Home && !searching;
    let rows = shelf::folder_rows(app.entries.iter().map(|e| e.folder.as_str()), s.empty.iter().map(String::as_str));
    let (count, folders) = if home {
        (app.entries.len(), shelf::subfolders(&rows, "").len())
    } else {
        let tiles = match &s.pick {
            Pick::Folder(f) if !searching => shelf::subfolders(&rows, f).len(),
            _ => 0,
        };
        let n = if s.pick == Pick::Shared && !searching { app.shared_with_me.len() } else { shelf::shown(&app.entries, &s.pick, &s.query, s.sort).len() };
        (n, tiles)
    };
    let main = column![shelf::toolbar(app, count, folders), responsive(move |size| body(app, size.width))];
    let mut layers = iced::widget::Stack::new().push(main).width(Length::Fill).height(Length::Fill);
    // The design's decorations (snow, stars, …) behind the notebooks.
    if let Some(decor) = crate::decor::layer(app.settings.decor, app.settings.decor_motion) {
        layers = layers.push_under(decor);
    }
    if let Some(bar) = shelf::select_bar(app) {
        layers = layers.push(container(bar).align_bottom(Length::Fill).center_x(Length::Fill).padding(Padding { bottom: 22.0, ..Padding::ZERO }));
    }
    let mut middle = row![].height(Length::Fill);
    // Nothing in the library yet: no sidebar (as on the tablet). A narrow window: it is folded
    // away and comes out over the notebooks (☰; a tap beside or a pick puts it away).
    let folded = shelf::side_folded(app);
    if !app.entries.is_empty() && !folded {
        middle = middle.push(shelf::sidebar(app));
    }
    if folded && s.side_open {
        layers = layers.push(ui::scrim_layer(Message::Shelf(shelf::Msg::Side(false))));
        layers = layers.push(container(iced::widget::opaque(shelf::sidebar(app))).height(Length::Fill));
    }
    middle = middle.push(container(layers).width(Length::Fill).height(Length::Fill).style(theme::chrome));
    let mut page = column![head(app), container(Space::new()).height(1).width(Length::Fill).style(theme::hairline)];
    // Joining: connecting, or waiting for the owner to let us in (it may take a while).
    if let Some(busy) = &app.join_busy {
        page = page.push(container(text(busy.clone()).size(14).color(theme::p().accent)).padding([8, 28]).width(Length::Fill).style(theme::group));
    }
    // Someone at the door of one of our notebooks: let in or turn away right here (it waited
    // unseen until that notebook was opened).
    for g in &app.waiting {
        let title = app.entries.iter().find(|e| e.id == g.notebook).map_or("…", |e| e.title.as_str());
        let words = text(trf("{} möchte in „{}“", &[&g.name, &fit(title, 40)])).size(14).color(theme::p().text).width(Length::Fill);
        let knock = row![words, ui::btn(tr("Nein"), Kind::Quiet).on_press(Message::Admit(g.device.clone(), false)), ui::btn(tr("Herein"), Kind::Primary).on_press(Message::Admit(g.device.clone(), true))].spacing(8).align_y(Alignment::Center);
        page = page.push(container(knock).padding([8, 28]).width(Length::Fill).style(theme::group));
    }
    page.push(middle).into()
}

/// The head: the wordmark, then (flowing to a second line in a narrow window) the sync chip, an
/// update, "Einladung", "Importieren", "+ Neues Notizbuch" and the settings.
fn head(app: &App) -> Element<'_, Message> {
    let imports = if app.bundles.is_empty() { tr("Importieren").to_string() } else { trf("Importieren · {}", &[&app.bundles.len()]) };
    let mut flow = row![].spacing(10).align_y(Alignment::Center);
    if let Some(chip) = sync_chip(app) {
        flow = flow.push(chip);
    }
    if let Some(update) = update_button(app) {
        flow = flow.push(update);
    }
    flow = flow
        .push(ui::btn(tr("Einladung"), Kind::Secondary).on_press(Message::StartJoin))
        .push(ui::btn(&imports, Kind::Secondary).on_press(Message::ShowImports(true)))
        .push(ui::btn(tr("+ Neues Notizbuch"), Kind::Primary).on_press(Message::StartCreate))
        .push(widgets::tip(ui::icon_btn(Glyph::Settings).on_press(Message::ShowSettings(true)), tr("Einstellungen")));
    // At the right edge (Arrangement.End); a second line in a narrow window, right-aligned too.
    let flow = container(flow.wrap().vertical_spacing(8).align_x(Horizontal::Right)).align_right(Length::Fill);
    container(row![wordmark(), Space::new().width(16), flow].align_y(Alignment::Center))
        .padding(Padding { top: 16.0, right: 20.0, bottom: 14.0, left: 28.0 })
        .width(Length::Fill)
        .style(theme::chrome)
        .into()
}

/// "● Tablet verbunden" (or not reachable) once a device is paired; a click opens the settings.
fn sync_chip(app: &App) -> Option<Element<'_, Message>> {
    if app.sync.is_none() || app.devices.is_empty() {
        return None;
    }
    let d = app.devices.iter().find(|d| d.online).unwrap_or(&app.devices[0]);
    let label = if d.online { trf("{} verbunden", &[&d.name]) } else { trf("{} nicht erreichbar", &[&d.name]) };
    Some(ui::status_chip(d.online, &label).on_press(Message::ShowSettings(true)).into())
}

/// An update: ready to install (restarts n0te), or out (a portable copy: the release page).
fn update_button(app: &App) -> Option<Element<'_, Message>> {
    match &app.update {
        crate::updater::Status::Ready(v) => Some(ui::btn(&trf("Update {} installieren", &[v]), Kind::Primary).on_press(Message::UpdateNow).into()),
        crate::updater::Status::Available(v, _) => Some(ui::btn(&trf("n0te {} ist da", &[v]), Kind::Secondary).on_press(sm(Msg::UpdateNotes(true))).into()),
        _ => None,
    }
}

/// What n0te said last (Android's toast): at the bottom, with "Öffnen" after an export,
/// "Rückgängig" after a page was deleted, × to close it.
pub fn toast(app: &App) -> Option<Element<'_, Message>> {
    let said = app.status.as_ref()?;
    let mut r = row![text(said.as_str()).font(theme::meta_font()).size(13).color(theme::p().text)].spacing(6).align_y(Alignment::Center);
    if let Some(p) = &app.last_export {
        r = r.push(ui::btn(tr("Öffnen"), Kind::Quiet).padding([4, 8]).on_press(Message::OpenPath(p.clone())));
    }
    if app.tablet.snipped.is_some() {
        r = r.push(ui::btn(tr("Als Bild speichern"), Kind::Quiet).padding([4, 8]).on_press(Message::Tablet(crate::tablet::Msg::SavePicture)));
        // Onto another own device's clipboard (the tablet, the laptop), through n0te-sync.
        for d in app.devices.iter().filter(|d| d.online).take(3) {
            r = r.push(ui::btn(&trf("An {}", &[&d.name]), Kind::Quiet).padding([4, 8]).on_press(Message::Tablet(crate::tablet::Msg::SendPicture(d.id.clone()))));
        }
    }
    if app.undo_delete.as_ref().is_some_and(|nb| matches!(&app.screen, crate::app::Screen::Notebook(s) if s.shows(nb))) {
        r = r.push(ui::btn(tr("Rückgängig"), Kind::Quiet).padding([4, 8]).on_press(Message::Outline(crate::sidebar::Msg::Undo)));
    }
    r = r.push(widgets::tip(button(ui::glyph(Glyph::Close, theme::p().muted, 14.0)).padding(5).on_press(Message::DismissStatus).style(theme::ghost), tr("Meldung schließen")));
    // A tap anywhere on it closes it (the pen too: the toast is cut out of where it writes).
    let chip = button(container(r).padding(Padding { top: 6.0, right: 8.0, bottom: 6.0, left: 16.0 }).max_width(720).style(ui::bar_style(20.0))).padding(0).style(theme::ghost).on_press(Message::DismissStatus);
    Some(container(chip).align_bottom(Length::Fill).center_x(Length::Fill).padding(Padding { bottom: toast_lift(app), ..Padding::ZERO }).into())
}

fn toast_lift(app: &App) -> f32 {
    // Presenting: above the controls under the slide (slides.rs).
    let presenting = matches!(&app.screen, crate::app::Screen::Notebook(s) if s.panes.iter().any(crate::slides::presents));
    if matches!(app.screen, crate::app::Screen::Library) && app.shelf.selected.is_some() || presenting { 92.0 } else { 22.0 }
}

/// Where the toast is (window px, a little generous): the pen taps it instead of writing there.
pub fn toast_rect(app: &App, window: iced::Size) -> Option<iced::Rectangle> {
    let said = app.status.as_ref()?;
    let buttons = app.last_export.is_some() as u8 as f32 * 80.0 + app.undo_delete.is_some() as u8 as f32 * 110.0 + app.tablet.snipped.is_some() as u8 as f32 * 150.0;
    let w = (said.chars().count() as f32 * 7.6 + 24.0 + 34.0 + buttons + 24.0).min(744.0);
    let h = 52.0;
    Some(iced::Rectangle::new(iced::Point::new((window.width - w) / 2.0, window.height - toast_lift(app) - h + 4.0), iced::Size::new(w, h)))
}

// --- the notebooks -----------------------------------------------------------------------------

/// How many cards fit across `width` (at least 190 px each, 20 apart: the tablet's adaptive
/// grid) and how wide each is.
fn columns(width: f32) -> (usize, f32) {
    let cols = (((width + 20.0) / 210.0).floor() as usize).max(1);
    (cols, (width - (cols - 1) as f32 * 20.0) / cols as f32)
}

/// Cells in rows of `cols` (the grid; one to a row in the list).
fn grid_rows<'a>(items: &mut Vec<Element<'a, Message>>, cells: Vec<Element<'a, Message>>, cols: usize) {
    let mut it = cells.into_iter().peekable();
    while it.peek().is_some() {
        items.push(iced::widget::Row::with_children(it.by_ref().take(cols)).spacing(20).into());
    }
}

/// What is picked (or found), `width` wide: the start's sections, or a folder's subfolders and
/// notebooks, scrolling.
fn body(app: &App, width: f32) -> Element<'_, Message> {
    let s = &app.shelf;
    let inner = (width - 64.0).max(120.0);
    let list = app.settings.lib_list;
    let (cols, cell) = if list { (1, inner) } else { columns(inner) };
    let searching = !s.query.trim().is_empty();
    let mut items: Vec<Element<'_, Message>> = Vec::new();
    if app.entries.is_empty() {
        return App::scroll(container(empty_state()).padding(32));
    }
    if s.pick == Pick::Home && !searching {
        start(app, &mut items, cols, cell);
    } else if s.pick == Pick::Shared && !searching {
        items.extend(shared_rows(app, false));
        if app.shared_with_me.is_empty() {
            items.push(text(tr("Noch nichts. Eine Einladung öffnen: oben „Einladung“.")).size(14).color(theme::p().muted).into());
        }
    } else {
        let rows = shelf::folder_rows(app.entries.iter().map(|e| e.folder.as_str()), s.empty.iter().map(String::as_str));
        let subfolders: Vec<&FolderRow> = match &s.pick {
            Pick::Folder(f) if !searching => shelf::subfolders(&rows, f),
            _ => Vec::new(),
        };
        let shown = shelf::shown(&app.entries, &s.pick, &s.query, s.sort);
        let nothing = shown.is_empty() && subfolders.is_empty();
        let mut tiles: Vec<Element<'_, Message>> = subfolders.into_iter().map(|r| shelf::folder_tile(app, r, cell)).collect();
        // In a folder: "Neuer Unterordner" after its folders.
        if let (false, Pick::Folder(f)) = (searching, &s.pick) {
            tiles.push(shelf::new_folder_tile(app, cell, f));
        }
        grid_rows(&mut items, tiles, cols);
        // In a folder the notebooks are a section of their own below the folder tiles (a clean
        // grid: the short folder tiles never share a row with the tall covers).
        if !searching && matches!(s.pick, Pick::Folder(_)) && !shown.is_empty() {
            items.push(shelf::section_head("Notizbücher", tr("Notizbücher"), Some(shown.len())));
        }
        // Where a notebook lies says something only outside its folder.
        notebooks(app, &mut items, shown, searching || !matches!(s.pick, Pick::Folder(_)), cols, cell);
        // Searching: what the pages say, below the titles (libsearch.rs).
        let content = if searching { crate::libsearch::section(app) } else { Vec::new() };
        let nothing = nothing && content.is_empty();
        items.extend(content);
        if nothing {
            items.push(text(if searching { tr("Nichts gefunden.") } else { tr("Hier ist noch nichts.") }).size(14).color(theme::p().muted).into());
        }
    }
    let content = iced::widget::Column::with_children(items).spacing(if list { 6 } else { 20 }).padding(Padding { top: 14.0, right: 32.0, bottom: 110.0, left: 32.0 });
    App::scroll(content)
}

/// The start: the pages written on last, what was opened last (rows of their own), the pinned
/// ones, the folders (with "Neuer Ordner"), the notebooks in no folder. Everything else is a
/// click away in the sidebar.
fn start<'a>(app: &'a App, items: &mut Vec<Element<'a, Message>>, cols: usize, cell: f32) {
    let s = &app.shelf;
    let side_scroll = |r: iced::widget::Row<'a, Message>| -> Element<'a, Message> {
        scrollable(container(r).padding(Padding { bottom: 6.0, ..Padding::ZERO }))
            .direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(3).scroller_width(3)))
            .style(scroll_quiet)
            .into()
    };
    // The pages written on last, here or on another device: back to exactly that page.
    if !s.pictures.recent.is_empty() {
        items.push(shelf::section_head("Zuletzt bearbeitet", tr("Zuletzt bearbeitet"), None));
        items.push(side_scroll(iced::widget::Row::with_children(s.pictures.recent.iter().map(|p| recent_page(p))).spacing(16)));
    }
    if app.entries.len() > 3 {
        items.push(shelf::section_head("Zuletzt geöffnet", tr("Zuletzt geöffnet"), None));
        items.push(side_scroll(iced::widget::Row::with_children(recent(app).into_iter().map(|e| card(app, e, true, 150.0, true))).spacing(16)));
    }
    // Shared with me, where one can join now (the owner is in it, or reachable).
    let now = shared_rows(app, true);
    if !now.is_empty() {
        items.push(shelf::section_head("Geteilt mit mir", tr("Geteilt mit mir"), Some(now.len())));
        items.extend(now);
    }
    let pins = shelf::shown(&app.entries, &Pick::Pinned, "", s.sort);
    if !pins.is_empty() {
        items.push(shelf::section_head("Angeheftet", tr("Angeheftet"), Some(pins.len())));
        notebooks(app, items, pins, true, cols, cell);
    }
    let rows = shelf::folder_rows(app.entries.iter().map(|e| e.folder.as_str()), s.empty.iter().map(String::as_str));
    let top = shelf::subfolders(&rows, "");
    items.push(shelf::section_head("Ordner", tr("Ordner"), Some(top.len())));
    let mut tiles: Vec<Element<'a, Message>> = top.iter().map(|r| shelf::folder_tile(app, r, cell)).collect();
    tiles.push(shelf::new_folder_tile(app, cell, ""));
    grid_rows(items, tiles, cols);
    let loose: Vec<&Entry> = shelf::shown(&app.entries, &Pick::All, "", s.sort).into_iter().filter(|e| e.folder.is_empty() && !e.pinned).collect();
    if !loose.is_empty() {
        items.push(shelf::section_head("Ohne Ordner", tr("Ohne Ordner"), Some(loose.len())));
        notebooks(app, items, loose, false, cols, cell);
    }
}

/// "Geteilt mit mir": notebooks others shared with us, in the engine's order (the owner in it
/// now first, then reachable ones, then the rest, taken back last); `now`: only those that can
/// be joined now.
pub(crate) fn shared_rows(app: &App, now: bool) -> Vec<Element<'_, Message>> {
    app.shared_with_me.iter().filter(|j| !now || (j.online && !j.revoked)).map(|j| shared_row(app, j)).collect()
}

/// One notebook shared with us: its title, from whom, the rights, whether it can be joined now;
/// "Beitreten" (the owner is there) or "Öffnen" (the copy here), taken back ones greyed.
fn shared_row<'a>(app: &'a App, j: &'a crate::live::SharedNb) -> Element<'a, Message> {
    let p = theme::p();
    let here = app.entries.iter().find(|e| e.id == j.notebook);
    let title = here.map(|e| e.title.clone()).unwrap_or_else(|| j.title.clone());
    let state = if j.revoked {
        tr("zurückgenommen").to_string()
    } else if j.live {
        trf("{} ist gerade drin", &[&j.owner_name])
    } else if j.online {
        tr("erreichbar").to_string()
    } else {
        tr("gerade nicht erreichbar").to_string()
    };
    let facts = format!("{} · {} · {}", trf("von {}", &[&j.owner_name]), if j.write { tr("schreiben") } else { tr("nur lesen") }, state);
    let on = j.online && !j.revoked;
    let dot = container(Space::new()).width(8).height(8).style(move |_| container::Style {
        background: Some((if j.live { p.accent } else if on { theme::alpha(p.accent, 0.55) } else { theme::alpha(p.muted, 0.6) }).into()),
        border: iced::Border { radius: 4.0.into(), ..Default::default() },
        ..Default::default()
    });
    let words = column![
        text(fit(&title, 48)).size(15).font(theme::SANS_MEDIUM).color(if j.revoked { p.muted } else { p.text }),
        text(facts).size(12).color(p.muted),
    ]
    .spacing(2)
    .width(Length::Fill);
    let action: Element<'a, Message> = match (here, j.revoked) {
        (None, false) => text(tr("kommt noch …")).size(13).color(p.muted).into(),
        (None, true) => ui::btn(tr("Aus der Liste"), Kind::Quiet).on_press(Message::LeaveShared(j.invite.clone())).into(),
        (Some(_), true) => row![ui::btn(tr("Aus der Liste"), Kind::Quiet).on_press(Message::LeaveShared(j.invite.clone())), ui::btn(tr("Öffnen"), Kind::Secondary).on_press(Message::Open(j.notebook.clone()))].spacing(6).into(),
        (Some(_), false) if on => ui::btn(tr("Beitreten"), Kind::Primary).on_press(Message::Open(j.notebook.clone())).into(),
        (Some(_), false) => ui::btn(tr("Öffnen"), Kind::Secondary).on_press(Message::Open(j.notebook.clone())).into(),
    };
    container(row![dot, words, action].spacing(12).align_y(Alignment::Center)).padding([10, 14]).width(Length::Fill).style(theme::group).into()
}

/// A row that scrolls sideways: its scrollbar shows only while the pointer is over it.
pub(crate) fn scroll_quiet(t: &Theme, status: scrollable::Status) -> scrollable::Style {
    let mut style = theme::scroll_dark(t, status);
    if matches!(status, scrollable::Status::Active { .. }) {
        style.horizontal_rail.scroller.background = iced::Background::Color(Color::TRANSPARENT);
    }
    style
}

/// Up to eight notebooks, the one opened last first (never opened here: when it changed).
pub fn recent(app: &App) -> Vec<&Entry> {
    let opened: HashMap<&str, u64> = app.settings.lib_opened.iter().map(|(id, t)| (id.as_str(), *t)).collect();
    let ms = |t: Option<SystemTime>| t.and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0);
    let mut all: Vec<&Entry> = app.entries.iter().collect();
    all.sort_by_key(|e| std::cmp::Reverse(opened.get(e.id.as_str()).copied().unwrap_or_else(|| ms(e.modified))));
    all.truncate(8);
    all
}

/// Notebooks as cards (the grid) or as rows (the list), as chosen.
fn notebooks<'a>(app: &'a App, items: &mut Vec<Element<'a, Message>>, es: Vec<&'a Entry>, show_folder: bool, cols: usize, cell: f32) {
    if app.settings.lib_list {
        items.extend(es.into_iter().map(|e| notebook_row(app, e, show_folder)));
    } else {
        grid_rows(items, es.into_iter().map(|e| card(app, e, show_folder, cell, false)).collect(), cols);
    }
}

/// What a click, a right click, ⋯ and a drag do with a notebook (card or row): (on press, the
/// menu's target). The menu is about the ticked notebooks when this is one of them.
fn handling(app: &App, e: &Entry) -> (Message, Target) {
    let s = &app.shelf;
    let press = if s.selected.is_some() { sm(Msg::Tick(e.id.clone())) } else { Message::Open(e.id.clone()) };
    let target = match &s.selected {
        Some(sel) if sel.len() > 1 && sel.contains(&e.id) => Target::Notebooks(app.entries.iter().filter(|x| sel.contains(&x.id)).map(|x| x.id.clone()).collect()),
        _ => Target::Notebooks(vec![e.id.clone()]),
    };
    (press, target)
}

/// Where ⋯ sits: on a card's cover (a chip) or at the end of a list row.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DotsAt {
    Card,
    Row,
}

/// ⋯: the notebook's menu, opening at the card's top right corner as on the tablet (8 px in, 44
/// down), without opening the notebook.
fn dots<'a>(id: &str, target: Target, at: DotsAt) -> Element<'a, Message> {
    let (size, radius, chip) = match at {
        DotsAt::Card => (32.0, theme::s().button.min(16.0), true),
        DotsAt::Row => (34.0, 10.0, false),
    };
    let mark = container(text("⋯").size(16).line_height(1.0).color(theme::p().text)).center(size).style(move |_| container::Style {
        background: chip.then(|| theme::p().surface.into()),
        border: Border { radius: radius.into(), ..Default::default() },
        ..Default::default()
    });
    let menu = widgets::anchored(opaque(mark), move |b| {
        // The card's corner is 18 px beyond the chip (12 padding, 6 inset); a row's 12 px.
        let corner = match at {
            DotsAt::Card => Point::new(b.x + b.width + 18.0, b.y - 18.0),
            DotsAt::Row => Point::new(b.x + b.width + 12.0, b.center_y() - 34.0),
        };
        sm(Msg::MenuAt(target.clone(), Point::new(corner.x - 8.0, corner.y + 44.0)))
    });
    container(menu).id(shelf::dots_id(id)).into()
}

/// A round tick in "Auswählen": the accent with a check when picked.
fn tick<'a>(on: bool, size: f32, card: bool) -> Element<'a, Message> {
    let mark: Element<'a, Message> = if on { ui::glyph(Glyph::Check, theme::p().on_accent, size * 0.58) } else { Space::new().into() };
    container(mark)
        .center(size)
        .style(move |_| container::Style {
            background: if on { Some(theme::p().accent.into()) } else if card { Some(theme::p().surface.into()) } else { None },
            border: Border {
                color: if on { theme::p().accent } else if card { theme::alpha(theme::p().text, 0.6) } else { theme::p().muted },
                width: 1.5,
                radius: (size / 2.0).into(),
            },
            ..Default::default()
        })
        .into()
}

/// "12 Seiten · vor 2 h", where it lies first when that helps ("WS26 · …"; the whole way in the
/// list: "Uni › WS26 · …"); a guest's notebook says whose it is.
fn meta(app: &App, e: &Entry, show_folder: bool, whole_way: bool) -> String {
    if let Some(j) = app.joined.iter().find(|j| j.notebook == e.id) {
        let mut m = trf("Gast bei {}", &[&j.owner_name]);
        if !j.write {
            m += &format!(" · {}", tr("nur lesen"));
        }
        return theme::cased(&m);
    }
    let mut meta = if e.sheets == 1 { trf("{} Seite", &[&e.sheets]) } else { trf("{} Seiten", &[&e.sheets]) };
    if let Some(t) = e.modified {
        meta += &format!(" · {}", age(t));
    }
    if show_folder && !e.folder.is_empty() {
        let way = if whole_way { e.folder.replace('/', " › ") } else { shelf::name(&e.folder).to_string() };
        meta = format!("{way} · {meta}");
    }
    theme::cased(&meta)
}

fn meta_size() -> f32 {
    if theme::s().label == theme::Label::MonoCaps { 11.0 } else { 12.0 }
}

/// Up to three tags under a card's title: a dot in the tag's colour and its name; more as "+2".
fn tag_row<'a>(tags: &[String]) -> Element<'a, Message> {
    let mut r = row![].spacing(6).align_y(Alignment::Center);
    for t in tags.iter().take(3) {
        r = r.push(row![shelf::dot(shelf::tag_colour(t), 7.0), text(fit(t, 10)).size(11).color(theme::p().muted).wrapping(text::Wrapping::None)].spacing(4).align_y(Alignment::Center));
    }
    if tags.len() > 3 {
        r = r.push(text(format!("+{}", tags.len() - 3)).size(11).color(theme::p().muted));
    }
    r.into()
}

/// A notebook card (Card): its cover with the pin and ⋯ on it, title, size and age, its tags. A
/// click opens it (ticks it in "Auswählen"), a right click or ⋯ opens its menu, dragging it
/// onto a folder moves it there. `width`: the grid cell's; small: in "Zuletzt geöffnet".
fn card<'a>(app: &'a App, e: &'a Entry, show_folder: bool, width: f32, small: bool) -> Element<'a, Message> {
    let ticked = app.shelf.selected.as_ref().map(|sel| sel.contains(&e.id));
    let (press, target) = handling(app, e);
    let pad = if small { 9.0 } else { 12.0 };
    let cw = (width - 2.0 * pad).max(40.0);
    let ch = (cw / 0.78).round();
    let art = cover_art(app, &e.id, &e.cover, &e.title, cw, ch, if small { Site::Recent } else { Site::Card });
    let corner: Element<'a, Message> = match ticked {
        Some(on) => container(tick(on, 28.0, true)).padding(6).into(),
        None => {
            let mut r = row![].align_y(Alignment::Start);
            if e.pinned {
                let badge = container(ui::glyph(Glyph::Pin, theme::p().text, 16.0)).center(28).style(|_| container::Style {
                    background: Some(theme::p().surface.into()),
                    border: Border { radius: theme::s().button.min(14.0).into(), ..Default::default() },
                    ..Default::default()
                });
                r = r.push(badge);
            }
            r = r.push(Space::new().width(Length::Fill));
            // A notebook in "Zuletzt geöffnet" can show again below: its ⋯ has an id of its own.
            r = r.push(dots(&if small { format!("recent-{}", e.id) } else { e.id.clone() }, target.clone(), DotsAt::Card));
            container(r).padding(6).width(cw).into()
        }
    };
    let title_chars = (cw / if small { 7.2 } else { 8.2 }).max(4.0) as usize;
    // The title, and at its end whether the notebook reached the other devices.
    let mark = sync_mark(app, &e.id);
    let title_text = text(fit(&e.title, title_chars.saturating_sub(if mark.is_some() { 2 } else { 0 }))).font(theme::title_font()).size(if small { 13.0 } else { 15.0 }).color(theme::p().text).wrapping(text::Wrapping::None);
    let mut title_line = row![title_text, Space::new().width(Length::Fill)].align_y(Alignment::Center);
    if let Some(m) = mark {
        title_line = title_line.push(m);
    }
    let meta_chars = (cw / if theme::s().label == theme::Label::MonoCaps { 6.9 } else { 6.2 }).max(4.0) as usize;
    let mut col = column![
        stack![art, corner],
        Space::new().height(10),
        title_line,
        text(fit(&meta(app, e, show_folder, false), meta_chars)).font(theme::meta_font()).size(meta_size()).color(theme::p().muted).wrapping(text::Wrapping::None),
    ];
    if !e.tags.is_empty() && !small {
        col = col.push(container(tag_row(&e.tags)).padding(Padding { top: 6.0, ..Padding::ZERO }));
    }
    let b = button(col).padding(pad).width(width).on_press(press).style(theme::card_ticked(ticked == Some(true)));
    let id = e.id.clone();
    let card = widgets::pointer(b).on_right(move |at| sm(Msg::Menu(target.clone(), at))).on_drag(move |d| sm(Msg::Drag(id.clone(), d)));
    container(card).id(if small { shelf::recent_id(&e.id) } else { shelf::card_id(&e.id) }).into()
}

/// Whether the notebook reached the other devices (and the cloud): a check in a circle, quiet;
/// two arrows going round in the accent while somewhere hasn't got it (quiet while it is on
/// its way). Nothing without other devices or without the sync service. Its tooltip says where.
fn sync_mark<'a>(app: &App, id: &str) -> Option<Element<'a, Message>> {
    let m = app.sync_marks.get(id)?;
    let (g, color) = match m.verdict.as_str() {
        "synced" => (Glyph::Synced, theme::p().muted),
        "syncing" => (Glyph::Unsynced, theme::p().muted),
        "behind" => (Glyph::Unsynced, theme::p().accent),
        _ => return None,
    };
    let tip = container(text(m.line()).size(12)).padding([3, 8]).style(theme::chip);
    Some(iced::widget::tooltip(container(ui::glyph(g, color, 16.0)).id(shelf::sync_mark_id(id)), tip, iced::widget::tooltip::Position::Bottom).gap(4).into())
}

/// A list row's look (NotebookRow): the surface, rounded 12; picked ones lit and framed in the
/// accent; a little lighter under the pointer.
fn row_style(chosen: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let base = if chosen { theme::p().surface_2 } else { theme::p().surface };
        let bg = if hovered { Color { r: base.r * 0.94 + theme::p().text.r * 0.06, g: base.g * 0.94 + theme::p().text.g * 0.06, b: base.b * 0.94 + theme::p().text.b * 0.06, a: 1.0 } } else { base };
        button::Style {
            background: Some(bg.into()),
            text_color: theme::p().text,
            border: Border { color: if chosen { theme::p().accent } else { Color::TRANSPARENT }, width: if chosen { 1.5 } else { 0.0 }, radius: 12.0.into() },
            ..Default::default()
        }
    }
}

/// A notebook as a row of the list: small cover, title (a pin before it), where it lies and how
/// big, up to four tags, ⋯. Clicks, right click, drag and ticking work as on a card.
fn notebook_row<'a>(app: &'a App, e: &'a Entry, show_folder: bool) -> Element<'a, Message> {
    let ticked = app.shelf.selected.as_ref().map(|sel| sel.contains(&e.id));
    let (press, target) = handling(app, e);
    let mut line = row![].align_y(Alignment::Center);
    if let Some(on) = ticked {
        line = line.push(container(tick(on, 22.0, false)).padding(Padding { right: 12.0, ..Padding::ZERO }));
    }
    line = line.push(cover_art(app, &e.id, &e.cover, &e.title, 40.0, 52.0, Site::Card));
    let mut title = row![].align_y(Alignment::Center);
    if e.pinned {
        title = title.push(container(ui::glyph(Glyph::Pin, theme::p().muted, 14.0)).padding(Padding { right: 6.0, ..Padding::ZERO }));
    }
    title = title.push(text(fit(&e.title, 60)).font(theme::title_font()).size(15).color(theme::p().text).wrapping(text::Wrapping::None));
    if let Some(mark) = sync_mark(app, &e.id) {
        title = title.push(Space::new().width(8)).push(mark);
    }
    line = line.push(
        container(column![title, text(fit(&meta(app, e, show_folder, true), 80)).font(theme::meta_font()).size(12).color(theme::p().muted).wrapping(text::Wrapping::None)])
            .padding(Padding { left: 14.0, ..Padding::ZERO })
            .width(Length::Fill),
    );
    for t in e.tags.iter().take(4) {
        line = line.push(container(row![shelf::dot(shelf::tag_colour(t), 8.0), text(fit(t, 14)).size(12).color(theme::p().muted).wrapping(text::Wrapping::None)].spacing(5).align_y(Alignment::Center)).padding(Padding { left: 10.0, ..Padding::ZERO }));
    }
    if ticked.is_none() {
        line = line.push(container(dots(&e.id, target.clone(), DotsAt::Row)).padding(Padding { left: 10.0, ..Padding::ZERO }));
    }
    let b = button(line).padding([8, 12]).width(Length::Fill).on_press(press).style(row_style(ticked == Some(true)));
    let id = e.id.clone();
    let row = widgets::pointer(b).on_right(move |at| sm(Msg::Menu(target.clone(), at))).on_drag(move |d| sm(Msg::Drag(id.clone(), d)));
    container(row).id(shelf::card_id(&e.id)).into()
}

/// A page written on lately (RecentPageCard): its picture, its name, the notebook and when; a
/// click opens the notebook at it.
fn recent_page(p: &RecentPage) -> Element<'_, Message> {
    let h = 170.0;
    let aspect = (p.pic.h / p.pic.w.max(1.0)).clamp(0.4, 2.0);
    let w = (h / aspect).clamp(110.0, 260.0);
    let picture = Element::new(Picture { pic: &p.pic, width: w, height: h, radius: 10.0, border: true, site: Site::Recent, paper: Color::WHITE });
    let when = SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(p.changed.max(0) as u64);
    let chars = (w / 6.6) as usize;
    let col = column![
        picture,
        Space::new().height(7),
        text(fit(&p.label, (w / 7.5) as usize)).font(theme::SANS_MEDIUM).size(13).color(theme::p().text).wrapping(text::Wrapping::None),
        text(fit(&theme::cased(&format!("{} · {}", p.title, age(when))), chars)).font(theme::meta_font()).size(11).color(theme::p().muted).wrapping(text::Wrapping::None),
    ];
    button(col)
        .padding(0)
        .width(w)
        .on_press(sm(Msg::OpenPage(p.notebook.clone(), p.sheet.clone())))
        .style(|_, _| button::Style { text_color: theme::p().text, ..Default::default() })
        .into()
}

/// Nothing in the library yet (EmptyState).
fn empty_state<'a>() -> Element<'a, Message> {
    container(
        column![
            theme::heading(tr("Noch leer"), 24.0),
            text(tr("Ein Notizbuch pro Fach, das ganze Semester darin. Oder eine PDF importieren, zum Beispiel Vorlesungsfolien.")).size(14).color(theme::p().muted),
            row![ui::btn(tr("+ Neues Notizbuch"), Kind::Primary).on_press(Message::StartCreate), ui::btn(tr("PDF importieren"), Kind::Secondary).on_press(Message::ShowImports(true))].spacing(10),
        ]
        .spacing(12),
    )
    .padding(28)
    .max_width(620)
    .style(theme::group)
    .into()
}

// --- covers and page pictures ------------------------------------------------------------------

/// The covers' corner radius (the card's, 8 px tighter, at most 10).
pub fn cover_radius() -> f32 {
    (theme::s().card - 8.0).clamp(0.0, 10.0)
}

/// Where a picture shows: each place has its own GPU cache of the same meshes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Site {
    Card = 0,
    Recent = 1,
    Dialog = 2,
}

/// A notebook's cover at any size (cards, rows, the cover dialog): its first page when it has
/// one to show, else the tablet's covers (the initial in dots, a dot grid, stripes, a colour).
pub fn cover_art<'a>(app: &'a App, id: &str, kind: &str, title: &str, w: f32, h: f32, site: Site) -> Element<'a, Message> {
    if (kind.is_empty() || kind == "page")
        && let Some(c) = app.shelf.pictures.covers.get(id)
    {
        return Element::new(Picture { pic: &c.pic, width: w, height: h, radius: cover_radius(), border: false, site, paper: theme::p().paper });
    }
    canvas_widget(Cover { kind: kind.to_string(), title: title.to_string() }).width(w).height(h).into()
}

/// A page's picture, drawn off the UI thread: its size and paper, its ink (and graphs) as meshes
/// in page points; one GPU cache for each [`Site`] (a cache drawn twice in one frame shows only
/// where it was drawn last).
#[derive(Debug, Clone)]
pub struct PagePic {
    pub w: f32,
    pub h: f32,
    pub background: Background,
    pub spacing: f32,
    pub ink: [mesh::Cache; 3],
    /// Its pictures, small (a live web page's picture first, under the rest): pkg2 K.
    pub images: Vec<PicImage>,
}

/// A picture on a page's small picture: the image, where it lies (page points), its turn
/// (radians).
#[derive(Debug, Clone)]
pub struct PicImage {
    pub handle: iced::advanced::image::Handle,
    pub rect: Rectangle,
    pub angle: f32,
}

/// How wide a picture on a page's small picture is kept at most (px).
const PIC_IMAGE_PX: u32 = 480;

/// A page's pictures (a live web page's first), each made small; ones that can't be read are
/// left out.
fn pictures_of(lib: &Library, sheet: &n0te_core::sheet::Sheet) -> Vec<PicImage> {
    sheet
        .images_with_web()
        .into_iter()
        .take(24)
        .filter_map(|im| {
            let bytes = lib.blob(&im.blob).ok()?;
            let (rgba, w, h) = crate::images::small(&bytes, PIC_IMAGE_PX)?;
            Some(PicImage { handle: iced::advanced::image::Handle::from_rgba(w, h, rgba), rect: Rectangle::new(Point::new(im.x, im.y), Size::new(im.w, im.h)), angle: im.angle })
        })
        .collect()
}

/// A page written on lately ("Zuletzt bearbeitet").
#[derive(Debug, Clone)]
pub struct RecentPage {
    pub notebook: String,
    pub sheet: String,
    /// When (ms since 1970).
    pub changed: i64,
    /// The notebook's title and the page's name ("Seite 3", "Seite 3 · links").
    pub title: String,
    pub label: String,
    pub pic: PagePic,
}

/// A notebook's first page as its cover, with what it was drawn from (kept while neither file
/// changed).
#[derive(Debug, Clone)]
pub struct CoverPic {
    pub index: Option<SystemTime>,
    pub sheet: String,
    pub stamp: Option<SystemTime>,
    pub pic: PagePic,
}

/// The library's pictures: the pages written on last and the first pages as covers.
#[derive(Debug, Clone, Default)]
pub struct Pictures {
    pub recent: Vec<RecentPage>,
    pub covers: HashMap<String, CoverPic>,
}

/// Draws the library's pictures in the background (a new library, back from a notebook): the
/// pages written on last, the first pages of notebooks whose cover is their first page.
pub fn load_pictures(app: &App) -> Task<Message> {
    let root = app.lib.root().to_path_buf();
    let wanted: Vec<String> = app.entries.iter().filter(|e| e.cover.is_empty() || e.cover == "page").map(|e| e.id.clone()).collect();
    let kept = app.shelf.pictures.covers.clone();
    Task::perform(async move { draw_pictures(&root, &wanted, kept) }, |p| sm(Msg::Pictures(p)))
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn draw_pictures(root: &Path, wanted: &[String], kept: HashMap<String, CoverPic>) -> Pictures {
    let Ok(lib) = Library::open(root) else { return Pictures::default() };
    let mut books: HashMap<String, Option<(String, Vec<OutlineRow>)>> = HashMap::new();
    let mut book = |id: &str| books.entry(id.to_string()).or_insert_with(|| lib.load_notebook(id).ok().map(|nb| (nb.title(), nb.outline(true)))).clone();
    let mut recent = Vec::new();
    for (nb, sheet, changed) in lib.recent_sheets(30).unwrap_or_default() {
        if recent.len() >= 10 {
            break;
        }
        let Some((title, rows)) = book(&nb) else { continue };
        // Where the page is (a main page, or beside one); a page deleted since isn't shown.
        let mut n = 0;
        let mut hit = None;
        for r in &rows {
            if let OutlineRow::Sheet { sheet_id, title: name, spec, left, right, .. } = r {
                n += 1;
                if *sheet_id == sheet {
                    hit = Some((spec.clone(), if name.trim().is_empty() { trf("Seite {}", &[&n]) } else { name.clone() }));
                } else if let Some(s) = left.iter().find(|s| s.sheet_id == sheet) {
                    hit = Some((s.spec.clone(), trf("Seite {} · links", &[&n])));
                } else if let Some(s) = right.iter().find(|s| s.sheet_id == sheet) {
                    hit = Some((s.spec.clone(), trf("Seite {} · rechts", &[&n])));
                }
                if hit.is_some() {
                    break;
                }
            }
        }
        let Some((spec, label)) = hit else { continue };
        if let Some(pic) = picture(&lib, &nb, &sheet, &spec) {
            recent.push(RecentPage { notebook: nb, sheet, changed, title, label, pic });
        }
    }
    let mut covers = HashMap::new();
    for id in wanted.iter().take(200) {
        let dir = root.join("notebooks").join(id);
        let index = modified(&dir.join("index.loro"));
        // Neither the notebook nor its first page changed: the picture stays.
        if let Some(c) = kept.get(id)
            && c.index == index
            && c.stamp == modified(&dir.join("sheets").join(format!("{}.loro", c.sheet)))
        {
            covers.insert(id.clone(), c.clone());
            continue;
        }
        let Some((_, rows)) = book(id) else { continue };
        let Some((sheet, spec)) = rows.iter().find_map(|r| match r {
            OutlineRow::Sheet { sheet_id, spec, .. } => Some((sheet_id.clone(), spec.clone())),
            OutlineRow::Group { .. } => None,
        }) else {
            continue;
        };
        let stamp = modified(&dir.join("sheets").join(format!("{sheet}.loro")));
        if let Some(pic) = picture(&lib, id, &sheet, &spec) {
            covers.insert(id.clone(), CoverPic { index, sheet, stamp, pic });
        }
    }
    Pictures { recent, covers }
}

/// A page's picture: its ink and graphs as meshes (none on an empty page, as on the tablet).
fn picture(lib: &Library, notebook: &str, sheet: &str, spec: &SheetSpec) -> Option<PagePic> {
    if spec.width <= 0.0 || spec.height <= 0.0 || spec.is_board() {
        return None;
    }
    let s = lib.load_sheet(notebook, sheet).ok()?;
    let strokes = s.strokes();
    let plots: Vec<(n0te_core::ink::Brush, Vec<n0te_core::ink::InkPoint>)> = s.plots().iter().flat_map(n0te_core::plot::render_turned).collect();
    // Pictures too (a whole web page as pages, screenshots, a live web page's picture): pkg2 K.
    let images = pictures_of(lib, &s);
    if strokes.is_empty() && plots.is_empty() && images.is_empty() {
        return None;
    }
    // About half a pixel at the size the pictures show.
    let tol = spec.width.max(spec.height) / 500.0;
    let ink = plots.iter().map(|(b, p)| (p.as_slice(), b)).chain(strokes.iter().map(|s| (s.points.as_slice(), &s.brush)));
    let meshes: Arc<[Mesh]> = Arc::from(crate::pages::ink_meshes_tol(ink, tol, Rectangle::new(Point::ORIGIN, Size::new(spec.width, spec.height))));
    Some(PagePic {
        w: spec.width,
        h: spec.height,
        background: spec.background,
        spacing: spec.spacing,
        ink: [mesh::Cache::new(meshes.clone()), mesh::Cache::new(meshes.clone()), mesh::Cache::new(meshes)],
        images,
    })
}

/// A page's picture on screen: white paper, its lines, squares or dots roughly as on the page,
/// its ink, filling `width` × `height` from the top (cropped like the tablet's).
struct Picture<'a> {
    pic: &'a PagePic,
    width: f32,
    height: f32,
    radius: f32,
    border: bool,
    site: Site,
    paper: Color,
}

impl<M> Widget<M, Theme, Renderer> for Picture<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.width), Length::Fixed(self.height))
    }
    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, _limits: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::new(self.width, self.height))
    }
    fn draw(&self, _tree: &Tree, renderer: &mut Renderer, _theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, _cursor: mouse::Cursor, viewport: &Rectangle) {
        let b = layout.bounds();
        let Some(clip) = b.intersection(viewport) else { return };
        let pic = self.pic;
        let k = (b.width / pic.w).max(b.height / pic.h);
        let origin = Point::new(b.x + (b.width - pic.w * k) / 2.0, b.y);
        let radius = self.radius;
        renderer.with_layer(clip, |r| {
            r.fill_quad(renderer::Quad { bounds: b, border: Border { radius: radius.into(), ..Default::default() }, ..Default::default() }, self.paper);
            let rule = Color { a: 0.7, ..Color::from_rgb8(0xD5, 0xD8, 0xDE) };
            let step = pic.spacing.max(6.0) * k;
            let line = |r: &mut Renderer, x: f32, y: f32, w: f32, h: f32| r.fill_quad(renderer::Quad { bounds: Rectangle::new(Point::new(x, y), Size::new(w, h)), ..Default::default() }, rule);
            // How far a line `d` px from an edge stays off the corners' arcs.
            let off = |d: f32| if d < radius { radius - (radius * radius - (radius - d).powi(2)).max(0.0).sqrt() } else { 0.0 };
            let across = |r: &mut Renderer, y: f32| {
                let o = off((y - b.y).min(b.y + b.height - y));
                line(r, b.x + o, y, b.width - 2.0 * o, 1.0);
            };
            let down = |r: &mut Renderer, x: f32| {
                let o = off((x - b.x).min(b.x + b.width - x));
                line(r, x, b.y + o, 1.0, b.height - 2.0 * o);
            };
            match pic.background {
                Background::Lines | Background::Cornell => {
                    let mut y = origin.y + step * 3.0;
                    while y < b.y + b.height {
                        across(r, y.round());
                        y += step;
                    }
                    if pic.background == Background::Cornell {
                        line(r, (origin.x + pic.w * k * 0.28).round(), b.y, 1.0, pic.h * k * 0.8);
                    }
                }
                Background::Grid if step >= 2.5 => {
                    let mut x = origin.x + step;
                    while x < b.x + b.width {
                        down(r, x.round());
                        x += step;
                    }
                    let mut y = origin.y + step;
                    while y < b.y + b.height {
                        across(r, y.round());
                        y += step;
                    }
                }
                Background::Dots if step >= 2.5 => {
                    let mut y = origin.y + step;
                    while y < b.y + b.height {
                        let mut x = origin.x + step;
                        while x < b.x + b.width {
                            if inside(Point::new(x - b.x, y - b.y), b.width, b.height, radius) {
                                line(r, x - 0.6, y - 0.6, 1.2, 1.2);
                            }
                            x += step;
                        }
                        y += step;
                    }
                }
                _ => {}
            }
        });
        // Its pictures, under the ink (pkg2 K).
        if !pic.images.is_empty() {
            use iced::advanced::image::{FilterMethod, Image, Renderer as _};
            renderer.with_layer(clip, |r| {
                for im in &pic.images {
                    let at = Rectangle::new(Point::new(origin.x + im.rect.x * k, origin.y + im.rect.y * k), Size::new(im.rect.width * k, im.rect.height * k));
                    r.draw_image(Image::new(im.handle.clone()).filter_method(FilterMethod::Linear).rotation(iced::Radians(im.angle)), at, clip);
                }
            });
        }
        let ink = pic.ink[self.site as usize].clone();
        renderer.with_layer(clip, |r| {
            r.with_translation(Vector::new(origin.x, origin.y), |r| {
                r.with_transformation(Transformation::scale(k), |r| r.draw_mesh_cache(ink));
            });
        });
        if self.border {
            renderer.with_layer(clip, |r| r.fill_quad(renderer::Quad { bounds: b, border: Border { color: theme::p().border, width: 1.0, radius: radius.into() }, ..Default::default() }, Color::TRANSPARENT));
        }
    }
}

/// The tablet's 5 × 7 dot letters (DotFont.kt): capitals, digits and the wordmark's small ones.
const DOT_GLYPHS: &[(char, [&str; 7])] = &[
    ('A', [".XXX.", "X...X", "X...X", "XXXXX", "X...X", "X...X", "X...X"]),
    ('B', ["XXXX.", "X...X", "X...X", "XXXX.", "X...X", "X...X", "XXXX."]),
    ('C', [".XXX.", "X...X", "X....", "X....", "X....", "X...X", ".XXX."]),
    ('D', ["XXXX.", "X...X", "X...X", "X...X", "X...X", "X...X", "XXXX."]),
    ('E', ["XXXXX", "X....", "X....", "XXXX.", "X....", "X....", "XXXXX"]),
    ('F', ["XXXXX", "X....", "X....", "XXXX.", "X....", "X....", "X...."]),
    ('G', [".XXX.", "X...X", "X....", "X.XXX", "X...X", "X...X", ".XXXX"]),
    ('H', ["X...X", "X...X", "X...X", "XXXXX", "X...X", "X...X", "X...X"]),
    ('I', [".XXX.", "..X..", "..X..", "..X..", "..X..", "..X..", ".XXX."]),
    ('J', ["..XXX", "...X.", "...X.", "...X.", "...X.", "X..X.", ".XX.."]),
    ('K', ["X...X", "X..X.", "X.X..", "XX...", "X.X..", "X..X.", "X...X"]),
    ('L', ["X....", "X....", "X....", "X....", "X....", "X....", "XXXXX"]),
    ('M', ["X...X", "XX.XX", "X.X.X", "X.X.X", "X...X", "X...X", "X...X"]),
    ('N', ["X...X", "X...X", "XX..X", "X.X.X", "X..XX", "X...X", "X...X"]),
    ('O', [".XXX.", "X...X", "X...X", "X...X", "X...X", "X...X", ".XXX."]),
    ('P', ["XXXX.", "X...X", "X...X", "XXXX.", "X....", "X....", "X...."]),
    ('Q', [".XXX.", "X...X", "X...X", "X...X", "X.X.X", "X..X.", ".XX.X"]),
    ('R', ["XXXX.", "X...X", "X...X", "XXXX.", "X.X..", "X..X.", "X...X"]),
    ('S', [".XXXX", "X....", "X....", ".XXX.", "....X", "....X", "XXXX."]),
    ('T', ["XXXXX", "..X..", "..X..", "..X..", "..X..", "..X..", "..X.."]),
    ('U', ["X...X", "X...X", "X...X", "X...X", "X...X", "X...X", ".XXX."]),
    ('V', ["X...X", "X...X", "X...X", "X...X", "X...X", ".X.X.", "..X.."]),
    ('W', ["X...X", "X...X", "X...X", "X.X.X", "X.X.X", "X.X.X", ".X.X."]),
    ('X', ["X...X", "X...X", ".X.X.", "..X..", ".X.X.", "X...X", "X...X"]),
    ('Y', ["X...X", "X...X", ".X.X.", "..X..", "..X..", "..X..", "..X.."]),
    ('Z', ["XXXXX", "....X", "...X.", "..X..", ".X...", "X....", "XXXXX"]),
    ('0', [".XXX.", "X...X", "X..XX", "X.X.X", "XX..X", "X...X", ".XXX."]),
    ('1', ["..X..", ".XX..", "..X..", "..X..", "..X..", "..X..", ".XXX."]),
    ('2', [".XXX.", "X...X", "....X", "...X.", "..X..", ".X...", "XXXXX"]),
    ('3', ["XXXXX", "...X.", "..X..", "...X.", "....X", "X...X", ".XXX."]),
    ('4', ["...X.", "..XX.", ".X.X.", "X..X.", "XXXXX", "...X.", "...X."]),
    ('5', ["XXXXX", "X....", "XXXX.", "....X", "....X", "X...X", ".XXX."]),
    ('6', ["..XX.", ".X...", "X....", "XXXX.", "X...X", "X...X", ".XXX."]),
    ('7', ["XXXXX", "....X", "...X.", "..X..", ".X...", ".X...", ".X..."]),
    ('8', [".XXX.", "X...X", "X...X", ".XXX.", "X...X", "X...X", ".XXX."]),
    ('9', [".XXX.", "X...X", "X...X", ".XXXX", "....X", "...X.", ".XX.."]),
    ('n', [".....", ".....", "X.XX.", "XX..X", "X...X", "X...X", "X...X"]),
    ('t', [".X...", ".X...", "XXX..", ".X...", ".X...", ".X..X", "..XX."]),
    ('e', [".....", ".....", ".XXX.", "X...X", "XXXXX", "X....", ".XXX."]),
];

fn dot_glyph(c: char) -> Option<&'static [&'static str; 7]> {
    let find = |c: char| DOT_GLYPHS.iter().find(|(k, _)| *k == c).map(|(_, g)| g);
    find(c).or_else(|| find(c.to_ascii_uppercase())).or_else(|| match c.to_uppercase().next()? {
        'Ä' => find('A'),
        'Ö' => find('O'),
        'Ü' => find('U'),
        'ß' | 'S' => find('S'),
        _ => None,
    })
}

/// `text` in dots with its top left at `origin`, one dot per `cell` px (DotFont.drawDots).
fn draw_dots(f: &mut canvas::Frame, text: &str, origin: Point, cell: f32, color: Color) {
    let dots = Shape::new(|b| {
        for (i, ch) in text.chars().enumerate() {
            let Some(g) = dot_glyph(ch) else { continue };
            for (row, line) in g.iter().enumerate() {
                for (col, c) in line.bytes().enumerate() {
                    if c == b'X' {
                        b.circle(Point::new(origin.x + ((i * 6 + col) as f32 + 0.5) * cell, origin.y + (row as f32 + 0.5) * cell), cell * 0.38);
                    }
                }
            }
        }
    });
    f.fill(&dots, color);
}

/// "n0te" in the tablet's dots with the red dot, 4 px a dot (Wordmark).
pub fn wordmark<'a>() -> Element<'a, Message> {
    canvas_widget(Wordmark { cell: 4.0 }).width(4.0 * 26.0).height(4.0 * 7.0).into()
}

struct Wordmark {
    cell: f32,
}

impl<M> canvas::Program<M> for Wordmark {
    type State = ();

    fn draw(&self, _state: &(), renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, bounds.size());
        let c = self.cell;
        draw_dots(&mut f, "n0te", Point::ORIGIN, c, theme::p().text);
        f.fill(&Shape::circle(Point::new(24.6 * c, 1.6 * c), c * 0.62), theme::p().accent);
        vec![f.into_geometry()]
    }
}

/// A notebook cover like the tablet's (Covers.kt), rounded: plain paper with lines (until the
/// first page shows), the initial in dots, a dot grid, stripes, or a colour.
struct Cover {
    kind: String,
    title: String,
}

fn colour(kind: &str) -> Option<Color> {
    Some(match kind {
        "black" => iced::color!(0x161618),
        "red" => iced::color!(0xD71921),
        "blue" => iced::color!(0x1E5BD8),
        "green" => iced::color!(0x138A47),
        "orange" => iced::color!(0xE08A00),
        "purple" => iced::color!(0x7B3FD0),
        _ => return None,
    })
}

/// Whether `p` lies inside a `w` × `h` rectangle with corners rounded by `r`.
fn inside(p: Point, w: f32, h: f32, r: f32) -> bool {
    let cx = p.x.clamp(r, w - r);
    let cy = p.y.clamp(r, h - r);
    (p.x - cx).powi(2) + (p.y - cy).powi(2) <= r * r
}

/// The part of the segment `a`–`b` inside the rounded rectangle (stripes on a rounded cover).
fn clip_segment(a: Point, b: Point, w: f32, h: f32, r: f32) -> Option<(Point, Point)> {
    let at = |t: f32| Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
    // Sampled: the first and last points inside, refined by halving.
    let n = 64;
    let ts: Vec<f32> = (0..=n).map(|i| i as f32 / n as f32).filter(|t| inside(at(*t), w, h, r)).collect();
    let (&t0, &t1) = (ts.first()?, ts.last()?);
    let refine = |mut lo: f32, mut hi: f32| {
        // lo outside (or the end), hi inside.
        for _ in 0..12 {
            let m = (lo + hi) / 2.0;
            if inside(at(m), w, h, r) { hi = m } else { lo = m }
        }
        hi
    };
    let s0 = if t0 > 0.0 { refine(t0 - 1.0 / n as f32, t0) } else { 0.0 };
    let s1 = if t1 < 1.0 { refine(t1 + 1.0 / n as f32, t1) } else { 1.0 };
    Some((at(s0), at(s1)))
}

impl<M> canvas::Program<M> for Cover {
    type State = ();

    fn draw(&self, _state: &(), renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        let r = cover_radius().min(w / 2.0).min(h / 2.0);
        let dark = iced::color!(0x111113);
        let shape = Shape::rounded_rectangle(Point::ORIGIN, bounds.size(), r.into());
        let initial: String = self.title.trim().chars().find(|c| c.is_alphanumeric()).map(String::from).unwrap_or_else(|| "N".into());
        let dots_initial = |f: &mut canvas::Frame, color: Color, frac: f32| {
            let cell = w.min(h) * frac;
            draw_dots(f, &initial, Point::new((w - cell * 5.0) / 2.0, (h - cell * 7.0) / 2.0), cell, color);
        };
        match self.kind.as_str() {
            "dots" => {
                f.fill(&shape, dark);
                let step = 14.0;
                let grid = Shape::new(|b| {
                    let mut y = step / 2.0;
                    while y < h {
                        let mut x = step / 2.0;
                        while x < w {
                            if inside(Point::new(x, y), w, h, r) {
                                b.circle(Point::new(x, y), 1.6);
                            }
                            x += step;
                        }
                        y += step;
                    }
                });
                f.fill(&grid, iced::color!(0x3A3A40));
                f.fill(&Shape::circle(Point::new(w - step * 1.5, step * 1.5), 5.0), theme::p().accent);
            }
            "initial" => {
                f.fill(&shape, dark);
                dots_initial(&mut f, iced::color!(0xF2F2F4), 0.085);
                f.fill(&Shape::circle(Point::new(w * 0.78, h * 0.2), 4.0), theme::p().accent);
            }
            "stripes" => {
                f.fill(&shape, dark);
                let stroke = Stroke::default().with_color(theme::p().accent).with_width(5.0);
                f.with_clip(Rectangle::new(Point::ORIGIN, bounds.size()), |f| {
                    let mut x = -h;
                    while x < w {
                        if let Some((a, b)) = clip_segment(Point::new(x, h), Point::new(x + h, 0.0), w, h, r) {
                            f.stroke(&Shape::line(a, b), stroke);
                        }
                        x += 22.0;
                    }
                });
            }
            k if colour(k).is_some() => {
                f.fill(&shape, colour(k).expect("checked"));
                dots_initial(&mut f, Color { a: 0.9, ..Color::WHITE }, 0.07);
            }
            _ => {
                // First page (plain paper until there is a picture of it).
                f.fill(&shape, theme::p().paper);
                if !theme::p().dark {
                    f.stroke(&Shape::rounded_rectangle(Point::new(0.5, 0.5), Size::new(w - 1.0, h - 1.0), r.into()), Stroke::default().with_color(theme::p().border).with_width(1.0));
                }
                let mut y = 26.0;
                for _ in 0..6 {
                    if y < h - 6.0 {
                        f.stroke(&Shape::line(Point::new(14.0, y), Point::new(w - 14.0, y)), Stroke::default().with_color(iced::color!(0xE3E7EE)).with_width(1.0));
                    }
                    y += 18.0;
                }
            }
        }
        vec![f.into_geometry()]
    }
}

// --- the library's dialogs ---------------------------------------------------------------------

/// The app's dialog over the library, if one is open, with what closes it (a click beside it):
/// a new notebook, an invite (and its PIN), imports, a PDF to import, last time's crash, an
/// update ready to install.
pub fn dialog(app: &App) -> Option<(Element<'_, Message>, Message)> {
    if app.creating.is_some() {
        return Some((create_dialog(app), Message::CancelCreate));
    }
    if let (Some(link), Some(pin)) = (&app.joining, &app.join_pin) {
        return Some((pin_dialog(app, link, pin), Message::CancelJoin));
    }
    if let Some(link) = &app.joining {
        return Some((join_dialog(link), Message::CancelJoin));
    }
    if app.show_imports {
        return Some((imports_dialog(app), Message::ShowImports(false)));
    }
    if app.show_pdf_import {
        return Some((pdf_dialog(app), Message::ShowPdfImport(false)));
    }
    if let Some(report) = &app.crash {
        return Some((crash_dialog(report), Message::CrashDismiss));
    }
    if let crate::updater::Status::Ready(v) = &app.update
        && (app.shelf.update_asked.as_ref() != Some(v) || app.shelf.update_notes)
    {
        return Some((update_dialog(v), sm(Msg::UpdateLater(v.clone()))));
    }
    if let crate::updater::Status::Available(v, page) = &app.update
        && app.shelf.update_notes
    {
        return Some((available_dialog(v, page), sm(Msg::UpdateNotes(false))));
    }
    None
}

/// A dialog's panel: the design's, `width` wide, padded `pad`, its parts `gap` apart.
fn panel<'a>(width: f32, pad: f32, gap: f32, parts: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    container(iced::widget::Column::with_children(parts).spacing(gap)).padding(pad).width(Length::Fixed(width)).style(theme::panel).into()
}

/// The title field of "Neues Notizbuch".
pub fn create_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-create-title")
}

/// "Neues Notizbuch" (CreateDialog): title, folder, paper and its spacing, format, a preview of
/// the page, "Als Standard merken". The middle scrolls in a low window.
fn create_dialog(app: &App) -> Element<'_, Message> {
    responsive(move |room| {
        let width = 760.0f32.min(room.width - 32.0).max(360.0);
        let heading = theme::heading(tr("Neues Notizbuch"), 22.0);
        let switch = button(row![text(tr("Als Standard für neue Notizbücher merken")).size(14).color(theme::p().text).width(Length::Fill), ui::switch(app.shelf.new_default)].align_y(Alignment::Center))
            .padding([4, 0])
            .width(Length::Fill)
            .on_press(sm(Msg::NewDefault(!app.shelf.new_default)))
            .style(|_, _| button::Style::default());
        let foot = shelf::buttons(vec![ui::btn(tr("Abbrechen"), Kind::Quiet).on_press(Message::CancelCreate).into(), ui::btn(tr("Anlegen"), Kind::Primary).on_press(Message::Create).into()]);
        // Heading, switch and buttons always show; the rest scrolls.
        // A narrow window (snapped to half the screen): no preview beside, the fields get the room.
        let middle = container(scrollable(create_middle(app, width < 600.0)).style(theme::scroll_dark)).max_height((room.height - 230.0).max(160.0));
        panel(width, 26.0, 14.0, vec![heading.into(), middle.into(), switch.into(), foot])
    })
    .width(Length::Shrink)
    .height(Length::Shrink)
    .into()
}

fn create_middle(app: &App, narrow: bool) -> Element<'_, Message> {
    let title = app.creating.as_deref().unwrap_or("");
    let paper = app.new_paper;
    let spacing = app.new_spacing;
    let (w, h) = (app.settings.new_w, app.settings.new_h);
    let field = widgets::on_escape(ui::field(tr("z. B. Analysis I"), title).id(create_id()).on_input(Message::NewTitle).on_submit(Message::Create), Message::CancelCreate);
    let mut left = column![ui::labeled(tr("Titel"), field), folder_chooser(app), theme::caption(tr("Papier"))].spacing(12).width(Length::Fill);
    let mut papers = row![].spacing(8);
    for (b, label) in [(Background::Blank, tr("Leer")), (Background::Lines, tr("Linien")), (Background::Grid, tr("Kästchen")), (Background::Dots, trc("paper", "Punkte")), (Background::Cornell, "Cornell")] {
        papers = papers.push(ui::choice(label, paper == b).on_press(Message::NewPaper(b)));
    }
    left = left.push(papers.wrap().vertical_spacing(8));
    if paper != Background::Blank {
        let what = match paper {
            Background::Grid => tr("Kästchengröße"),
            Background::Dots => tr("Punktabstand"),
            _ => tr("Linienabstand"),
        };
        // 1 pt = 0.3528 mm: what you'd measure on paper.
        left = left.push(row![container(theme::caption(what)).width(Length::Fill), text(format!("{} mm", crate::i18n::number(spacing * 0.3528, 1))).font(theme::meta_font()).size(13).color(theme::p().text)].align_y(Alignment::Center));
        left = left.push(iced::widget::slider(8.0..=40.0, spacing, Message::NewSpacing).step(0.5_f32).height(40).style(theme::slider_style));
        let mut quick = row![].spacing(8);
        for (mm, l) in [(4.0f32, "4 mm"), (5.0, "5 mm"), (7.0, "7 mm"), (8.5, tr("8,5 mm"))] {
            let pt = mm / 0.3528;
            // Units keep their case, also in the mono designs ("5 mm", not "5 MM").
            let on = (spacing - pt).abs() < 0.6;
            quick = quick.push(button(text(l).font(theme::label_font()).size(theme::label_size()).wrapping(text::Wrapping::None)).padding(theme::pad()).on_press(Message::NewSpacing(pt)).style(ui::btn_style(if on { Kind::Selected } else { Kind::Secondary })));
        }
        left = left.push(quick);
    }
    left = left.push(theme::caption("Format"));
    left = left.push(format_picker(app));
    if narrow {
        return left.padding(Padding { right: 6.0, ..Padding::ZERO }).into();
    }
    // The page as it will look (the pattern to scale).
    let preview_w = if w > h { 220.0 } else { 190.0 };
    let right = column![
        theme::caption(tr("Vorschau")),
        canvas_widget(PaperPreview { background: paper, spacing, w }).width(preview_w).height((preview_w * h / w.max(1.0)).min(320.0)),
        text(tr("Neue Seiten übernehmen Papier und Format. Jede Seite lässt sich später drehen.")).size(12).line_height(iced::Pixels(15.0)).color(theme::p().muted),
    ]
    .spacing(8)
    .width(220)
    .align_x(Alignment::Center);
    row![left, right].spacing(22).padding(Padding { right: 6.0, ..Padding::ZERO }).into()
}

/// Where a new notebook goes, as pictures (FolderChooser): no folder, every folder (nested ones
/// say where they are), and a new one made right here (inside the one chosen).
fn folder_chooser(app: &App) -> Element<'_, Message> {
    let s = &app.shelf;
    let folder = s.new_in.as_str();
    let new = if folder.is_empty() { tr("Neuer Ordner") } else { tr("Neuer Unterordner") };
    let mut col = column![folder_picker(app, folder, &s.new_in_query, |f| sm(Msg::NewIn(f)), |q| sm(Msg::NewInQuery(q)), (new, s.new_in_name.is_some(), sm(Msg::NewInAdd)), "new")].spacing(8);
    if let Some(name) = &s.new_in_name {
        let hint = if folder.is_empty() { tr("Name des Ordners").to_string() } else { trf("Neuer Ordner in „{}“", &[&shelf::name(folder)]) };
        let ready = !shelf::folder_name(name).is_empty();
        col = col.push(
            row![
                container(widgets::on_escape(ui::field(&hint, name).id(shelf::new_in_id()).on_input(|t| sm(Msg::NewInName(t))).on_submit(sm(Msg::NewInMake)), sm(Msg::NewInAdd))).width(Length::Fill),
                ui::btn(tr("Anlegen"), Kind::Secondary).on_press_maybe(ready.then(|| sm(Msg::NewInMake))),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    col.into()
}

/// A row of the folder picker (`site`: "new" for the new notebook, "import" for the import).
pub fn folder_row_id(site: &str, path: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-folder-pick-{site}-{path}"))
}

/// The folder picker's search field.
pub fn folder_search_id(site: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-folder-search-{site}"))
}

/// The folders to pick from for a new notebook (the import's, "Neues Notizbuch"): the one chosen
/// (its path), a search, then "Ohne Ordner", the ones used lately and all of them as a tree (the
/// hits while searching, with their paths) in a list that scrolls, and the new folder's row
/// (`new`: label, open, message). A strip of tiles was lost with many folders.
pub(crate) fn folder_picker<'a>(app: &'a App, chosen: &str, query: &str, pick: impl Fn(String) -> Message + 'a, typed: impl Fn(String) -> Message + 'a, new: (&str, bool, Message), site: &'a str) -> Element<'a, Message> {
    let s = &app.shelf;
    let rows = shelf::folder_rows(app.entries.iter().map(|e| e.folder.as_str()), s.empty.iter().map(String::as_str));
    // Used lately: the folders of the notebooks changed last (the one chosen first).
    let mut by_age: Vec<&Entry> = app.entries.iter().collect();
    by_age.sort_by_key(|e| std::cmp::Reverse(e.modified));
    let used: Vec<&str> = std::iter::once(chosen).chain(by_age.iter().map(|e| e.folder.as_str())).collect();
    let choices = n0te_core::import::folder_choices(rows.iter().map(|r| r.path.as_str()), used, query, 4);
    let head = row![container(theme::caption(tr("Ordner"))).width(Length::Fill), text(if chosen.is_empty() { tr("Ohne Ordner").to_string() } else { chosen.replace('/', " › ") }).size(12).color(theme::p().muted)].align_y(Alignment::Center);
    let search = widgets::on_escape(ui::field(tr("Ordner suchen"), query).id(folder_search_id(site)).on_input(typed), pick(chosen.to_string()));
    let line = |g: Glyph, name: String, within: String, indent: usize, on: bool, msg: Message, id: iced::widget::Id| -> Element<'a, Message> {
        let mut r = row![Space::new().width(indent as f32 * 18.0), ui::glyph(g, if on { theme::p().accent } else { theme::p().muted }, 18.0), text(fit(&name, 40)).size(14).font(if on { theme::SANS_BOLD } else { theme::SANS }).color(theme::p().text).wrapping(text::Wrapping::None)].spacing(10).align_y(Alignment::Center);
        if !within.is_empty() {
            r = r.push(text(fit(&within, 36)).size(12).color(theme::p().muted).wrapping(text::Wrapping::None));
        }
        r = r.push(Space::new().width(Length::Fill));
        if on {
            r = r.push(ui::glyph(Glyph::Check, theme::p().accent, 16.0));
        }
        container(button(r).padding([7, 10]).width(Length::Fill).on_press(msg).style(ui::item_style(on))).id(id).into()
    };
    let searching = !query.trim().is_empty();
    let mut list = column![].spacing(1);
    if !searching {
        list = list.push(line(Glyph::Page, tr("Ohne Ordner").to_string(), String::new(), 0, chosen.is_empty(), pick(String::new()), folder_row_id(site, "")));
    }
    if !choices.recent.is_empty() {
        list = list.push(container(theme::caption(tr("Zuletzt verwendet"))).padding(Padding { top: 8.0, right: 0.0, bottom: 2.0, left: 10.0 }));
        for c in &choices.recent {
            list = list.push(line(Glyph::Folder, c.name.clone(), c.within.clone(), 0, chosen == c.path, pick(c.path.clone()), folder_row_id(site, &format!("recent-{}", c.path))));
        }
    }
    if !choices.all.is_empty() {
        if !choices.recent.is_empty() || !searching {
            list = list.push(container(theme::caption(if searching { tr("Weitere") } else { tr("Alle Ordner") })).padding(Padding { top: 8.0, right: 0.0, bottom: 2.0, left: 10.0 }));
        }
        for c in &choices.all {
            // The tree: indented; a hit of the search: with its path.
            let (indent, within) = if searching { (0, c.within.clone()) } else { (c.depth, String::new()) };
            list = list.push(line(Glyph::Folder, c.name.clone(), within, indent, chosen == c.path, pick(c.path.clone()), folder_row_id(site, &c.path)));
        }
    }
    if searching && choices.recent.is_empty() && choices.all.is_empty() {
        list = list.push(container(text(tr("Kein Ordner gefunden.")).size(13).color(theme::p().muted)).padding([8, 10]));
    }
    let (label, open, msg) = new;
    let add = line(Glyph::NewFolder, label.to_string(), String::new(), 0, open, msg, folder_row_id(site, "+"));
    let list = container(scrollable(container(list).padding(Padding { right: 10.0, ..Padding::ZERO })).style(theme::scroll_dark)).max_height(236.0);
    column![head, search, list, add].spacing(8).into()
}

/// A page of the chosen paper at its spacing, drawn to scale for the format (PaperPreview).
struct PaperPreview {
    background: Background,
    spacing: f32,
    /// The page's width (pt): the pattern's scale.
    w: f32,
}

impl<M> canvas::Program<M> for PaperPreview {
    type State = ();

    fn draw(&self, _state: &(), renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        f.fill(&Shape::rounded_rectangle(Point::ORIGIN, bounds.size(), 3.0.into()), Color::WHITE);
        let k = w / self.w.max(1.0);
        let st = (self.spacing * k).max(1.5);
        let line = Stroke::default().with_color(iced::color!(0xCBD2DD)).with_width(1.0);
        let seg = |f: &mut canvas::Frame, a: Point, b: Point, s: Stroke| f.stroke(&Shape::line(a, b), s);
        match self.background {
            Background::Lines => {
                let mut y = st * 2.0;
                while y < h {
                    seg(&mut f, Point::new(0.0, y), Point::new(w, y), line);
                    y += st;
                }
            }
            Background::Grid => {
                let mut x = st;
                while x < w {
                    seg(&mut f, Point::new(x, 0.0), Point::new(x, h), line);
                    x += st;
                }
                let mut y = st;
                while y < h {
                    seg(&mut f, Point::new(0.0, y), Point::new(w, y), line);
                    y += st;
                }
            }
            Background::Dots => {
                let dots = Shape::new(|b| {
                    let mut x = st;
                    while x < w {
                        let mut y = st;
                        while y < h {
                            b.circle(Point::new(x, y), 1.3);
                            y += st;
                        }
                        x += st;
                    }
                });
                f.fill(&dots, iced::color!(0xAEB4BF));
            }
            Background::Cornell => {
                let mut y = st * 3.0;
                while y < h * 0.78 {
                    seg(&mut f, Point::new(w * 0.28, y), Point::new(w, y), line);
                    y += st;
                }
                let red = Stroke::default().with_color(Color { a: 0.6, ..iced::color!(0xD71921) }).with_width(1.5);
                seg(&mut f, Point::new(w * 0.28, st * 2.0), Point::new(w * 0.28, h * 0.78), red);
                seg(&mut f, Point::new(0.0, h * 0.78), Point::new(w, h * 0.78), red);
            }
            _ => {}
        }
        f.stroke(&Shape::rounded_rectangle(Point::new(0.5, 0.5), Size::new(w - 1.0, h - 1.0), 3.0.into()), Stroke::default().with_color(theme::p().border).with_width(1.0));
        vec![f.into_geometry()]
    }
}

/// The new notebook's format (FormatPicker): upright or landscape (with a little page drawn the
/// same way round), A4, A5, …, or a size of its own in mm (typed, then applied).
fn format_picker(app: &App) -> Element<'_, Message> {
    let (w, h) = (app.settings.new_w, app.settings.new_h);
    let landscape = w > h;
    let square = (w - h).abs() < 1.0;
    let found = format::find(w, h).map(|(f, _)| f.id);
    let custom = app.size_text.is_some() || found.is_none();
    let orient = |turned: bool| {
        let on = turned == landscape;
        let fg = if on { theme::p().chrome } else { theme::p().text };
        let page = container(Space::new()).width(if turned { 16 } else { 12 }).height(if turned { 12 } else { 16 }).style(move |_| container::Style { border: Border { color: fg, width: 1.5, radius: 2.0.into() }, ..Default::default() });
        let label = text(theme::cased(if turned { tr("Quer") } else { tr("Hoch") })).font(theme::label_font()).size(12).color(fg).wrapping(text::Wrapping::None);
        let (a, b) = format::oriented(w, h, turned);
        ui::small_choice_content(row![page, label].spacing(7).align_y(Alignment::Center), on).on_press_maybe((!square && !on).then(|| Message::NewSize(a, b)))
    };
    let turns = row![orient(false), orient(true), Space::new().width(6), text(format!("{:.0} × {:.0} mm", format::pt_to_mm(w), format::pt_to_mm(h))).font(theme::meta_font()).size(12).color(theme::p().muted)].spacing(6).align_y(Alignment::Center);
    let mut names = row![].spacing(6);
    for f in format::FORMATS {
        // A slide lies in landscape by nature; the others keep the page's way round.
        let (a, b) = format::oriented(f.width, f.height, f.id == "slide" || landscape);
        names = names.push(ui::small_choice(tr(f.name), !custom && found == Some(f.id)).on_press(Message::NewSize(a, b)));
    }
    names = names.push(ui::small_choice(tr("Eigene …"), custom).on_press(Message::CustomSize(true)));
    let mut col = column![turns, names.wrap().vertical_spacing(6)].spacing(10);
    if let Some((tw, th)) = &app.size_text {
        let mm = |t: &str| t.trim().replace(',', ".").parse::<f32>().ok().filter(|v| (25.4..=format::MAX_MM).contains(v));
        let apply = match (mm(tw), mm(th)) {
            (Some(a), Some(b)) => Some(Message::NewSize(format::mm_to_pt(a), format::mm_to_pt(b))),
            _ => None,
        };
        let ok = apply.is_some();
        col = col.push(
            row![
                container(ui::labeled(tr("Breite (mm)"), ui::field("mm", tw).on_input(Message::SizeWidth))).width(110),
                container(ui::labeled(tr("Höhe (mm)"), ui::field("mm", th).on_input(Message::SizeHeight))).width(110),
                ui::btn(tr("Übernehmen"), Kind::Secondary).on_press_maybe(apply),
            ]
            .spacing(8)
            .align_y(Alignment::End),
        );
        if !ok {
            col = col.push(text(tr("Jede Seite zwischen 25 mm und 5 m")).size(12).color(theme::p().muted));
        }
    }
    col.into()
}

/// "Einladung öffnen": the invite link (pasted, or read off a screen with the camera), joined
/// straight from the device that shared it.
fn join_dialog(link: &str) -> Element<'_, Message> {
    let field = widgets::on_escape(ui::field("n0te://invite/…", link).font(theme::MONO).on_input(Message::JoinLink).on_submit(Message::Join), Message::CancelJoin);
    let mut actions = row![].spacing(8).align_y(Alignment::Center);
    // The invite's QR code off another screen.
    if crate::webcam::supported() {
        actions = actions.push(ui::btn(tr("QR scannen"), Kind::Secondary).on_press(Message::Scan(crate::webcam::Msg::Open(crate::webcam::Purpose::Join))));
    }
    actions = actions
        .push(Space::new().width(Length::Fill))
        .push(ui::btn(tr("Abbrechen"), Kind::Quiet).on_press(Message::CancelJoin))
        .push(ui::btn(tr("Beitreten"), Kind::Primary).on_press_maybe((!link.trim().is_empty()).then_some(Message::Join)));
    panel(
        480.0,
        24.0,
        14.0,
        vec![theme::heading(tr("Einladung öffnen"), 22.0).into(), text(tr("Das Notizbuch kommt direkt vom Gerät, das es geteilt hat, ohne Server.")).size(13).color(theme::p().muted).into(), field.into(), actions.into()],
    )
}

/// The invite needs a PIN (whoever invited you tells it); again if it was wrong.
fn pin_dialog<'a>(app: &'a App, _link: &'a str, pin: &'a str) -> Element<'a, Message> {
    let wrong = app.status.as_deref() == Some(tr("Die PIN stimmt nicht"));
    let said = if wrong { tr("Die PIN stimmt nicht. Frag nochmal nach.") } else { tr("Diese Einladung braucht eine PIN. Wer dich eingeladen hat, sagt sie dir.") };
    let field = widgets::on_escape(ui::field(tr("z. B. 4821"), pin).font(theme::MONO).on_input(Message::JoinPin).on_submit(Message::Join), Message::CancelJoin);
    let go = shelf::buttons(vec![ui::btn(tr("Abbrechen"), Kind::Quiet).on_press(Message::CancelJoin).into(), ui::btn(tr("Beitreten"), Kind::Primary).on_press_maybe((!pin.trim().is_empty()).then_some(Message::Join)).into()]);
    panel(420.0, 24.0, 14.0, vec![theme::heading(tr("PIN eingeben"), 22.0).into(), text(said).size(13).color(if wrong { theme::p().accent } else { theme::p().muted }).into(), field.into(), go])
}

/// One file to take in: its name, where and when, the button.
fn file_row<'a>(name: String, facts: String, label: &str, on: Message) -> Element<'a, Message> {
    row![
        column![text(name).size(14).color(theme::p().text).wrapping(text::Wrapping::None), text(facts).font(theme::meta_font()).size(12).color(theme::p().muted).wrapping(text::Wrapping::None)].spacing(1).width(Length::Fill),
        ui::btn(label, Kind::Secondary).on_press(on),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into()
}

fn pdf_rows(app: &App) -> Vec<Element<'_, Message>> {
    // The ones taken in lately first, each with its first page (pdf_pick.rs); a click asks where it goes.
    let list = crate::pdf_pick::recent(app);
    if list.is_empty() {
        return vec![text(tr("Keine PDFs in Downloads oder Dokumente.")).size(13).color(theme::p().muted).into()];
    }
    list.iter().enumerate().map(|(i, r)| crate::pdf_pick::pdf_row(app, r, i, Message::Incoming(crate::importer::Msg::Add(r.path.clone())))).collect()
}

/// "Importieren": notebooks the tablet sent (.n0te in Downloads) and PDFs that become a new
/// notebook; dropping a file onto the window works too.
fn imports_dialog(app: &App) -> Element<'_, Message> {
    // The iPad: notebooks come from its Files app ("n0te" there is the app's Documents).
    let ipad = crate::ios::supported();
    let source = if ipad { tr("Notizbücher in „n0te“ (Dateien-App)").to_string() } else { trf("Vom Tablet ({})", &[&crate::app::shown_path(&app.export_dir)]) };
    let mut list = column![theme::caption(&source)].spacing(10);
    if app.bundles.is_empty() {
        let none = if ipad { tr("Keine .n0te-Dateien gefunden. In der Dateien-App unter „Auf meinem iPad › n0te“ ablegen oder mit „Aus Dateien …“ wählen.") } else { tr("Keine .n0te-Dateien gefunden. Auf dem Tablet: Notizbuch halten → An den Laptop.") };
        list = list.push(text(none).size(13).color(theme::p().muted));
    }
    for b in &app.bundles {
        let name = b.path.file_stem().map(|s| s.to_string_lossy().replace('_', " ")).unwrap_or_default();
        list = list.push(file_row(fit(&name, 46), age(b.modified), trc("bundle", "Übernehmen"), Message::Import(b.path.clone())));
    }
    let merge = if ipad { tr("Übernehmen führt mit dem Stand auf dem iPad zusammen: nichts geht verloren.") } else { tr("Übernehmen führt mit dem Stand auf dem Laptop zusammen: nichts geht verloren.") };
    list = list.push(text(merge).size(12).color(theme::p().muted));
    list = list.push(Space::new().height(6));
    list = list.push(theme::caption(tr("PDF importieren: wird ein neues Notizbuch")));
    for r in pdf_rows(app) {
        list = list.push(r);
    }
    let parts = vec![
        theme::heading(tr("Importieren"), 20.0).into(),
        container(scrollable(container(list).padding(Padding { right: 10.0, ..Padding::ZERO })).style(theme::scroll_dark)).max_height(480.0).into(),
        text(if crate::ios::supported() { tr("Oder in der Dateien-App eine PDF- bzw. .n0te-Datei mit n0te öffnen.") } else { tr("Oder eine PDF- bzw. .n0te-Datei ins Fenster ziehen.") }).size(12).color(theme::p().muted).into(),
        shelf::buttons(files_button().into_iter().chain([ui::btn(tr("Schließen"), Kind::Quiet).on_press(Message::ShowImports(false)).into()]).collect()),
    ];
    panel(560.0, 24.0, 14.0, parts)
}

/// A PDF to import (Ctrl O in the library).
fn pdf_dialog(app: &App) -> Element<'_, Message> {
    let list = iced::widget::Column::with_children(pdf_rows(app)).spacing(2);
    let parts = vec![
        theme::heading(tr("PDF importieren"), 20.0).into(),
        text(tr("PDF importieren: wird ein neues Notizbuch")).size(13).color(theme::p().muted).into(),
        container(scrollable(container(list).padding(Padding { right: 10.0, ..Padding::ZERO })).style(theme::scroll_dark)).max_height(420.0).into(),
        text(if crate::ios::supported() { tr("Oder in der Dateien-App eine PDF- bzw. .n0te-Datei mit n0te öffnen.") } else { tr("Oder eine PDF- bzw. .n0te-Datei ins Fenster ziehen.") }).size(12).color(theme::p().muted).into(),
        shelf::buttons(files_button().into_iter().chain([ui::btn(tr("Schließen"), Kind::Quiet).on_press(Message::ShowPdfImport(false)).into()]).collect()),
    ];
    panel(560.0, 24.0, 14.0, parts)
}

/// The iPad: "Aus Dateien …" opens the Files picker (PDFs, notebooks, designs); None elsewhere.
fn files_button<'a>() -> Option<Element<'a, Message>> {
    crate::ios::supported().then(|| ui::btn(tr("Aus Dateien …"), Kind::Primary).on_press(Message::PickFiles).into())
}

/// n0te crashed last time (CrashDialog): what went wrong, copy the report or report it.
fn crash_dialog(report: &str) -> Element<'_, Message> {
    let actions = row![
        ui::btn(tr("Schließen"), Kind::Quiet).on_press(Message::CrashDismiss),
        Space::new().width(Length::Fill),
        ui::btn(tr("Bericht kopieren"), Kind::Secondary).on_press(Message::CrashCopy),
        ui::btn(tr("Auf GitHub melden"), Kind::Primary).on_press(Message::CrashReport),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    panel(
        520.0,
        26.0,
        12.0,
        vec![
            theme::caption(tr("Absturz")).into(),
            theme::heading(tr("n0te ist abgestürzt"), 24.0).into(),
            text(trf("Fehler: {}", &[&crate::crash::summary(report)])).font(theme::MONO).size(13).color(theme::p().muted).into(),
            text(tr("Hilf beim Beheben: kopiere den Bericht und schick ihn mit, was du gerade getan hast. Er enthält keine Notizen.")).size(14).line_height(iced::Pixels(20.0)).color(theme::p().text).into(),
            container(actions).padding(Padding { top: 6.0, ..Padding::ZERO }).into(),
        ],
    )
}

/// A new version is downloaded (UpdateDialog): install now (n0te restarts) or later (the button
/// in the head stays).
fn update_dialog(version: &str) -> Element<'_, Message> {
    let actions = row![
        ui::btn(tr("Später"), Kind::Quiet).on_press(sm(Msg::UpdateLater(version.to_string()))),
        Space::new().width(Length::Fill),
        ui::btn(tr("Update installieren"), Kind::Primary).on_press(Message::UpdateNow),
    ]
    .align_y(Alignment::Center);
    panel(
        520.0,
        26.0,
        12.0,
        vec![
            theme::caption(tr("Update bereit")).into(),
            theme::heading(&format!("n0te {version}"), 24.0).into(),
            text(trf("Installiert ist {}. Die neue Version ist heruntergeladen und kann gleich installiert werden; n0te startet danach neu.", &[&env!("CARGO_PKG_VERSION")])).size(14).color(theme::p().muted).into(),
            update_notes(),
            container(actions).padding(Padding { top: 6.0, ..Padding::ZERO }).into(),
        ],
    )
}

/// A newer version is out but installs some other way (a portable copy, a .deb / .rpm, the
/// iPad): what changed, and its release page.
fn available_dialog<'a>(version: &'a str, page: &'a str) -> Element<'a, Message> {
    let actions = row![
        ui::btn(tr("Schließen"), Kind::Quiet).on_press(sm(Msg::UpdateNotes(false))),
        Space::new().width(Length::Fill),
        ui::btn(tr("Zur Release-Seite"), Kind::Primary).on_press(Message::OpenPath(PathBuf::from(page))),
    ]
    .align_y(Alignment::Center);
    panel(
        520.0,
        26.0,
        12.0,
        vec![
            theme::caption(tr("Neue Version")).into(),
            theme::heading(&format!("n0te {version}"), 24.0).into(),
            text(trf("Installiert ist {}.", &[&env!("CARGO_PKG_VERSION")])).size(14).color(theme::p().muted).into(),
            update_notes(),
            container(actions).padding(Padding { top: 6.0, ..Padding::ZERO }).into(),
        ],
    )
}

/// What changed in the update found (every version it brings, newest first), as on Android: a
/// caption per section, a dot per item. It scrolls however long it is; the buttons stay in view.
pub fn update_notes<'a>() -> Element<'a, Message> {
    let notes = crate::updater::notes();
    let several = notes.len() > 1;
    let mut list = column![].spacing(8);
    for (version, md) in &notes {
        if several {
            list = list.push(theme::heading(&trf("Version {}", &[version]), 17.0));
        }
        for (head, items) in crate::updater::sections(md) {
            let head = match head.as_str() {
                "Neu" => tr("Neu").to_string(),
                "Geändert" => tr("Geändert").to_string(),
                "Behoben" => tr("Behoben").to_string(),
                "Entfernt" => tr("Entfernt").to_string(),
                _ => head,
            };
            if !head.is_empty() {
                list = list.push(container(theme::caption(&head)).padding(Padding { top: 6.0, ..Padding::ZERO }));
            }
            for item in items {
                list = list.push(row![text("•").size(14).color(theme::p().accent), text(item).size(14).color(theme::p().text).width(Length::Fill)].spacing(8));
            }
        }
    }
    if notes.is_empty() {
        return Space::new().height(0).into();
    }
    container(scrollable(container(list).padding(Padding { right: 12.0, ..Padding::ZERO })).style(theme::scroll_dark)).max_height(360.0).into()
}

/// Recent PDFs to import; dropping a file onto the window works too (the notebook's "PDF
/// einfügen" panel).
pub fn pdf_panel<'a>(pdfs: &'a [(PathBuf, SystemTime)], title: &'a str) -> Element<'a, Message> {
    let mut list = column![theme::caption(title)].spacing(8);
    if pdfs.is_empty() {
        list = list.push(text(tr("Keine PDFs in Downloads oder Dokumente.")).size(13).color(theme::p().muted));
    }
    for (path, modified) in pdfs.iter().take(12) {
        let name = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let dir = path.parent().and_then(|d| d.file_name()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        list = list.push(
            row![
                column![text(fit(&name, 52)).size(14).color(theme::p().text), text(format!("{dir} · {}", age(*modified))).font(theme::meta_font()).size(11.5).color(theme::p().muted)].spacing(1),
                Space::new().width(Length::Fill),
                button(theme::btn_small(tr("Nehmen"))).padding(theme::pad()).on_press(Message::ImportPdf(path.clone())).style(theme::secondary),
            ]
            .align_y(Alignment::Center),
        );
    }
    list = list.push(text(tr("Oder eine PDF- bzw. .n0te-Datei ins Fenster ziehen.")).size(12).color(theme::p().muted));
    container(list).padding(18).width(Length::Fill).max_width(900).style(theme::panel).into()
}

/// A page on the export's map: its picture in its shape with its number in the corner, framed in
/// the accent when picked. A board, or a page in a folded group (not laid out, no picture): its
/// shape and number, filled in the accent when picked.
fn map_tile<'a>(o: &'a Open, node: &str, spec: &n0te_core::notebook::SheetSpec, label: String, on: bool, small: bool) -> Element<'a, Message> {
    let k = if small { 0.8 } else { 1.0 };
    let laid = if spec.is_board() { None } else { o.pages.pages.iter().position(|p| p.placed.node == node) };
    if let Some(i) = laid {
        let w = (if spec.width > spec.height { 74.0 } else { 52.0 }) * k;
        let corner = container(text(label).font(theme::MONO).size(9).color(if on { theme::p().on_accent } else { Color::from_rgb8(0x55, 0x55, 0x5C) }))
            .padding([1, 3])
            .style(move |_: &Theme| container::Style {
                background: Some((if on { theme::p().accent } else { Color { a: 0.85, ..Color::WHITE } }).into()),
                border: Border { radius: 3.0.into(), ..Default::default() },
                ..Default::default()
            });
        let face = stack![crate::pages::thumb(&o.pages, i, w, on), container(corner).align_bottom(Length::Fill).align_left(Length::Fill).padding(2)];
        return button(face)
            .padding(0)
            .on_press(Message::TogglePick(node.to_string()))
            .style(|_: &Theme, status| button::Style {
                // Hovered: a veil over the picture, so the tile answers the pointer.
                background: matches!(status, button::Status::Hovered).then(|| theme::alpha(theme::p().accent, 0.12).into()),
                ..Default::default()
            })
            .into();
    }
    let (w, h) = if spec.is_board() { (84.0, 58.0) } else if spec.width > spec.height { (74.0, 52.0) } else { (52.0, 74.0) };
    let words = text(label).font(theme::MONO).size(10).color(if on { theme::p().on_accent } else { Color::from_rgb8(0x55, 0x55, 0x5C) });
    button(container(words).center(Length::Fill))
        .padding(0)
        .width(w * k)
        .height(h * k)
        .on_press(Message::TogglePick(node.to_string()))
        .style(move |_: &Theme, status| button::Style {
            background: Some((if on { theme::p().accent } else if matches!(status, button::Status::Hovered) { theme::alpha(theme::p().paper, 0.85) } else { theme::p().paper }).into()),
            border: Border { color: if on { theme::p().accent } else { theme::p().border }, width: 1.0, radius: 4.0.into() },
            ..Default::default()
        })
        .into()
}

/// Every page of the notebook as laid out with all groups open (numbers as in the outline):
/// for picking pages to export, which may lie in folded groups.
pub fn every_page(o: &crate::app::Open) -> Vec<n0te_core::layout::Placed> {
    let all = o.nb.outline(true);
    n0te_core::layout::layout(&all, &all, n0te_core::layout::Options { row_gap: 0.0, side_gap: 0.0 }).sheets
}

/// Export as a dialog (the tablet's ExportDialog): the scope as tiles (whole notebook, this
/// page, a selection), where the side pages go (`sides_at_end`), then one primary action.
/// Selected pages take their side pages along.
pub fn export_dialog<'a>(o: &'a Open, picked: &'a HashSet<String>, mode: ExportWhat, current: u32, sides_at_end: bool, dest: String, videos: Option<Element<'a, Message>>) -> Element<'a, Message> {
    let tile = |what: ExportWhat, title: &str, sub: String| {
        button(column![text(title.to_string()).font(theme::title_font()).size(15).color(theme::p().text), text(sub).size(12).line_height(iced::Pixels(15.0)).color(theme::p().muted)].spacing(3))
            .padding([12, 14])
            .width(Length::Fill)
            .on_press(Message::ExportMode(what))
            .style(theme::option(mode == what))
    };
    let mut parts: Vec<Element<'a, Message>> = vec![
        row![theme::heading(tr("PDF exportieren"), 22.0), Space::new().width(Length::Fill), ui::btn(tr("Schließen"), Kind::Quiet).on_press(Message::ShowExport(false))].align_y(Alignment::Center).into(),
        theme::caption(tr("Als PDF")).into(),
        row![
            tile(ExportWhat::All, tr("Ganzes Notizbuch"), trf("{} Seiten mit Seitenblättern", &[&o.pages.total_pages])),
            tile(ExportWhat::Current, tr("Diese Seite"), trf("Seite {} und ihre Seitenblätter", &[&current])),
            tile(ExportWhat::Picked, tr("Auswahl"), if picked.is_empty() { tr("Seiten unten antippen").to_string() } else if picked.len() == 1 { trf("{} Seite gewählt", &[&picked.len()]) } else { trf("{} Seiten gewählt", &[&picked.len()]) }),
        ]
        .spacing(10)
        .into(),
    ];
    if mode == ExportWhat::Picked {
        // The notebook as it lies (Android's page map): each page with its side pages left and
        // right, boards wide, groups as a line — also the pages in folded groups; a click picks.
        let mut map = column![].spacing(6).align_x(Alignment::Center);
        let mut number = 0;
        for r in o.nb.outline(true) {
            match r {
                n0te_core::notebook::OutlineRow::Group { title, depth, .. } => {
                    map = map.push(container(text(title).size(12).color(theme::p().muted).wrapping(text::Wrapping::None)).padding(Padding { top: 8.0, left: 4.0 + depth as f32 * 14.0, ..Padding::ZERO }).width(Length::Fill));
                }
                n0te_core::notebook::OutlineRow::Sheet { node, spec, left, right, .. } => {
                    number += 1;
                    let mut line = row![].spacing(6).align_y(Alignment::Center);
                    for (i, side) in left.iter().enumerate().rev() {
                        line = line.push(map_tile(o, &side.node, &side.spec, format!("L{}", i + 1), picked.contains(&side.node), true));
                    }
                    line = line.push(map_tile(o, &node, &spec, format!("{number:02}"), picked.contains(&node), false));
                    for (i, side) in right.iter().enumerate() {
                        line = line.push(map_tile(o, &side.node, &side.spec, format!("R{}", i + 1), picked.contains(&side.node), true));
                    }
                    map = map.push(line);
                }
            }
        }
        parts.push(theme::caption(tr("Seiten, wie sie liegen (L/R: Seitenblätter, einzeln wählbar)")).into());
        parts.push(scrollable(container(map).padding([4, 8]).center_x(Length::Fill)).style(theme::scroll_dark).height(Length::Fixed(260.0)).into());
    }
    parts.push(
        row![
            text(tr("Seitenblätter")).size(13).color(theme::p().muted).width(Length::Fill),
            ui::small_choice(tr("Direkt nach ihrer Seite"), !sides_at_end).on_press(Message::ExportSidesAtEnd(false)),
            ui::small_choice(tr("Am Ende"), sides_at_end).on_press(Message::ExportSidesAtEnd(true)),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into(),
    );
    // pkg2 V: how videos go in (only with videos).
    if let Some(v) = videos {
        parts.push(v);
    }
    // What the PDF will hold, before it is saved: its pages in their order, how many, formats.
    parts.push(export_preview(o, picked, mode, sides_at_end));
    let ready = mode != ExportWhat::Picked || !picked.is_empty();
    parts.push(
        row![
            text(trf("Nach {} · Seiten bleiben weiß, auch in dunklen Designs", &[&dest])).font(theme::meta_font()).size(12).color(theme::p().muted).width(Length::Fill),
            ui::btn(tr("Abbrechen"), Kind::Quiet).on_press(Message::ShowExport(false)),
            ui::btn(tr("Exportieren"), Kind::Primary).on_press_maybe(ready.then_some(Message::Export(mode))),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .into(),
    );
    ui::centered(panel(640.0, 24.0, 14.0, parts))
}

/// The sheets an export takes (None: all): this page with its side pages, or the picked ones.
pub fn export_selection(o: &Open, picked: &HashSet<String>, mode: ExportWhat) -> Option<Vec<String>> {
    let row = |main: &str| -> Vec<String> {
        let mut r: Vec<&n0te_core::layout::Placed> = o.pages.pages.iter().map(|p| &p.placed).filter(|p| p.main_node == main).collect();
        r.sort_by_key(|p| p.side);
        r.into_iter().map(|p| p.sheet_id.clone()).collect()
    };
    match mode {
        ExportWhat::All => None,
        ExportWhat::Current => {
            let current = o.pages.current_number(&o.camera);
            Some(o.pages.index_of_number(current).map(|i| row(&o.pages.pages[i].placed.node)).unwrap_or_default())
        }
        // Each picked page on its own (a side page without its page works too).
        ExportWhat::Picked => Some(every_page(o).into_iter().filter(|p| picked.contains(&p.node)).map(|p| p.sheet_id).collect()),
    }
}

/// The export dialog's id of its preview strip.
pub fn export_preview_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-export-preview")
}

/// The export's preview: how many pages, in which formats, and the pages themselves in the
/// PDF's order (pictures; a page in a folded group as its number), "L1"/"R1" for side pages.
fn export_preview<'a>(o: &'a Open, picked: &HashSet<String>, mode: ExportWhat, sides_at_end: bool) -> Element<'a, Message> {
    let order = if sides_at_end { n0te_core::notebook::ExportOrder::SidesAtEnd } else { n0te_core::notebook::ExportOrder::Inline };
    let ids = n0te_core::import::export_list(&o.nb, export_selection(o, picked, mode).as_deref(), order);
    let all = every_page(o);
    let mut formats: Vec<String> = Vec::new();
    let mut strip = row![].spacing(8).align_y(Alignment::End);
    for (k, id) in ids.iter().enumerate() {
        let placed = all.iter().find(|p| p.sheet_id == *id);
        if let Some(p) = placed {
            let f = if p.is_board() { "Board".to_string() } else { crate::sidebar::format_name(p.rect.width(), p.rect.height()) };
            if !formats.contains(&f) {
                formats.push(f);
            }
        }
        if k >= 60 {
            continue;
        }
        let label = match placed {
            Some(p) if p.side < 0 => format!("{} L{}", p.number, -p.side),
            Some(p) if p.side > 0 => format!("{} R{}", p.number, p.side),
            Some(p) => p.number.to_string(),
            None => String::new(),
        };
        let picture: Element<'a, Message> = match o.pages.pages.iter().position(|x| x.placed.sheet_id == *id) {
            Some(i) => crate::pages::thumb(&o.pages, i, 54.0, false).into(),
            None => container(text(label.clone()).size(12).color(iced::Color::from_rgb8(0x77, 0x77, 0x77))).center_x(54).center_y(72).style(|_| container::Style { background: Some(iced::Color::WHITE.into()), border: Border { color: theme::p().border, width: 1.0, radius: 3.0.into() }, ..Default::default() }).into(),
        };
        // Its place, and where it comes in the PDF when that differs ("3." under "2 L1").
        let under = if label == (k + 1).to_string() { label } else { format!("{}. {label}", k + 1) };
        strip = strip.push(column![picture, text(under).size(10).color(theme::p().muted).wrapping(text::Wrapping::None)].spacing(3).align_x(Alignment::Center));
    }
    let n = ids.len();
    let mut facts = if n == 1 { tr("1 Seite").to_string() } else { trf("{} Seiten", &[&n]) };
    if !formats.is_empty() {
        facts += &format!(" · {}", formats.join(", "));
    }
    facts += &format!(" · {}", tr("mit Papier und PDF-Seiten wie im Notizbuch"));
    let strip: Element<'a, Message> = if n == 0 {
        text(tr("Keine Seite gewählt")).size(13).color(theme::p().muted).into()
    } else {
        scrollable(container(strip).padding(Padding { bottom: 6.0, ..Padding::ZERO })).direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(3).scroller_width(3))).style(scroll_quiet).into()
    };
    container(column![row![theme::caption(tr("Vorschau")), Space::new().width(10), text(theme::cased(&facts)).font(theme::meta_font()).size(12).color(theme::p().muted)].align_y(Alignment::Center), strip].spacing(8)).id(export_preview_id()).into()
}

// --- small things ------------------------------------------------------------------------------

/// When something happened, short ("vor 5 min", "gestern", "vor 3 Tagen").
pub(crate) fn age(t: SystemTime) -> String {
    let s = SystemTime::now().duration_since(t).map(|d| d.as_secs()).unwrap_or(0);
    match s {
        0..=59 => tr("gerade eben").into(),
        60..=3599 => trf("vor {} min", &[&(s / 60)]),
        3600..=86_399 => trf("vor {} h", &[&(s / 3600)]),
        86_400..=172_799 => tr("gestern").into(),
        _ => trf("vor {} Tagen", &[&(s / 86_400)]),
    }
}

/// iced text has no ellipsis: cut long titles.
pub fn fit(s: &str, max: usize) -> String {
    let max = max.max(2);
    if s.chars().count() <= max { s.to_string() } else { format!("{}…", s.chars().take(max - 1).collect::<String>().trim_end()) }
}
