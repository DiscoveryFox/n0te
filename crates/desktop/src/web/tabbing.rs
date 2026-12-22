//! pkg2 T, the tabs: the notebook's own tabs beside the general ones, private tabs, the tab
//! overview with "Zuletzt geschlossen", Schnellzugriff tiles (core `quick`) and the browser's
//! lists going to the person's own devices through n0te-sync (core `websync`), as the Android
//! app has them.
//!
//! - Groups: the strip and the overview show the general tabs first, then the notebook's (its
//!   name as a small label). A new tab goes to the group of the one shown; ⋮ moves the tab
//!   shown into the other group. The notebook's tabs are kept with the notebook's id (core
//!   `webtabs`) and come back whenever the browser opens beside it, on every own device.
//! - Private tabs: no history, not kept to bring back, nothing kept once the last one closes
//!   (see `web::Options::private`); the bar is tinted and shows a hat with glasses.
//! - Schnellzugriff: tiles in the address bar's list (nothing typed: a row of tiles; typing:
//!   those that fit first); ⋮ → "Zum Schnellzugriff …" pins the page shown with a scope
//!   (Überall, a folder of the notebook's, this notebook); a right click (a finger held) on a
//!   tile edits or removes it.

use std::time::Instant;

use iced::widget::{Space, button, column, container, row, scrollable, stack, text, text_input};
use iced::{Alignment, Border, Color, Element, Length, Padding, Task};

use super::pane::{Msg as PaneMsg, Pane, id};
use crate::app::{App, Message, Screen};
use crate::i18n::{tr, trf};
use crate::ui::{self, Glyph, Kind};
use crate::{theme, widgets};
use n0te_core::quick::{self, Quick, Scope};
use n0te_core::webshare;
use n0te_core::websync::{Kinds, Local, Snapshot};
use n0te_core::webtabs::{self, Closed};

/// The notebook beside the browser: its id, title and library folder.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NbInfo {
    pub id: String,
    pub title: String,
    pub folder: String,
}

/// A pane's own state of pkg2 T.
#[derive(Default)]
pub struct PaneT {
    /// The tab overview shows instead of the page.
    pub overview: bool,
    /// The Schnellzugriff dialog (pinning the page shown, or a tile being edited).
    pub quick: Option<QuickEdit>,
    /// A page's file field asks for a file (files.rs).
    pub file: Option<super::files::Ask>,
    /// n0te Tablet: a finger swiping in from an edge of the page (back / forward), files.rs.
    pub swipe: Option<Swipe>,
    /// ⋮ › Downloads shows over the page (files.rs).
    pub downloads: bool,
}

/// A finger that went down at an edge of the page: from the left (back) or the right
/// (forward), how far it has come (px).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Swipe {
    pub back: bool,
    pub dx: f32,
    pub y: f32,
}

/// The Schnellzugriff dialog: a tile (its key; None: a new one for the page shown).
#[derive(Debug, Clone, PartialEq)]
pub struct QuickEdit {
    pub key: Option<String>,
    pub url: String,
    pub name: String,
    pub scope: Scope,
}

/// What the app keeps of pkg2 T while it runs.
#[derive(Default)]
pub struct Browse {
    /// The tabs closed lately (never private ones), newest first.
    pub closed: Vec<Closed>,
    /// A hand-over of the lists to n0te-sync is on its way / another is due after it.
    pushing: bool,
    again: bool,
    /// The lists changed: hand them over after this message.
    pub dirty: bool,
    /// Downloads (files.rs).
    pub files: super::files::Files,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// The tab overview on or off.
    Overview(bool),
    /// A tab closed lately again (None: the newest, Ctrl+Shift+T).
    Reopen(Option<usize>),
    /// A new private tab.
    NewPrivate,
    /// The tab shown into the notebook's tabs (true) or the general ones.
    MoveTab(bool),
    /// "Zum Schnellzugriff …" for the page shown, or a tile to edit (its key).
    QuickNew,
    QuickEdit(String),
    QuickName(String),
    QuickScope(Scope),
    QuickSave,
    QuickRemove,
    QuickClose,
    /// What n0te-sync answered to the lists handed over (everything it keeps now).
    Synced(Result<String, String>),
}

fn tm(m: Msg) -> Message {
    Message::Web(PaneMsg::Tabs(m))
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

// --- the pane's tabs in groups ------------------------------------------------------------------

/// Whether the tab at strip place `i` is one of the notebook's own.
pub fn tab_nb(p: &Pane, i: usize) -> bool {
    match i.cmp(&p.at) {
        std::cmp::Ordering::Equal => p.nb,
        std::cmp::Ordering::Less => p.tabs.get(i).is_some_and(|t| t.nb),
        std::cmp::Ordering::Greater => p.tabs.get(i - 1).is_some_and(|t| t.nb),
    }
}

/// Whether the tab at strip place `i` is private.
pub fn tab_private(p: &Pane, i: usize) -> bool {
    match i.cmp(&p.at) {
        std::cmp::Ordering::Equal => p.private,
        std::cmp::Ordering::Less => p.tabs.get(i).is_some_and(|t| t.private),
        std::cmp::Ordering::Greater => p.tabs.get(i - 1).is_some_and(|t| t.private),
    }
}

/// The page of the tab at strip place `i`.
pub fn tab_view(p: &Pane, i: usize) -> Option<&super::WebView> {
    match i.cmp(&p.at) {
        std::cmp::Ordering::Equal => p.view.as_ref().ok(),
        std::cmp::Ordering::Less => p.tabs.get(i).and_then(|t| t.view.as_ref().ok()),
        std::cmp::Ordering::Greater => p.tabs.get(i - 1).and_then(|t| t.view.as_ref().ok()),
    }
}

/// Where a new tab of group `nb` goes in the strip (general tabs first, then the notebook's):
/// right of the one shown when it is in that group, else at the group's end.
pub fn place_for(p: &Pane, nb: bool) -> usize {
    if p.nb == nb {
        return p.at + 1;
    }
    let general = (0..p.tab_count()).filter(|i| !tab_nb(p, *i)).count();
    if nb { p.tab_count() } else { general }
}

/// The tab shown moves into the notebook's tabs (`nb`) or the general ones: first of the
/// notebook's, last of the general ones.
pub fn move_shown(p: &mut Pane, nb: bool) {
    if p.nb == nb || p.private {
        return;
    }
    p.nb = nb;
    // The others in their order; the one shown goes between the two groups.
    p.at = p.tabs.iter().filter(|t| !t.nb).count();
    let (general, mine): (Vec<_>, Vec<_>) = std::mem::take(&mut p.tabs).into_iter().partition(|t| !t.nb);
    p.tabs = general.into_iter().chain(mine).collect();
}

/// The tabs as the strip shows them: general ones, then the notebook's (its name before them);
/// shown with two or more tabs, or with one of the notebook's.
pub fn strip<'a>(p: &'a Pane) -> Element<'a, Message> {
    let n = p.tab_count();
    let any_nb = (0..n).any(|i| tab_nb(p, i));
    if n < 2 && !any_nb {
        return Space::new().into();
    }
    let mut tabs = row![].spacing(4).align_y(Alignment::Center);
    let mut labelled = false;
    for i in 0..n {
        let on = i == p.at;
        let nb = tab_nb(p, i);
        let private = tab_private(p, i);
        if nb && !labelled {
            labelled = true;
            let name: String = if p.notebook.title.is_empty() { tr("Notizbuch").to_string() } else { p.notebook.title.chars().take(24).collect() };
            let label = row![ui::glyph(Glyph::Page, theme::p().accent, 12.0), text(name).size(11).color(theme::p().muted).wrapping(text::Wrapping::None)].spacing(4).align_y(Alignment::Center);
            tabs = tabs.push(container(label).padding(Padding { top: 0.0, right: 2.0, bottom: 0.0, left: if i == 0 { 0.0 } else { 8.0 } }).id(id("strip-notebook")));
        }
        let title: String = p.tab_title(i).chars().take(24).collect();
        let close = widgets::tip(
            button(container(ui::glyph(Glyph::Close, theme::p().muted, 12.0)).center(20)).padding(0).width(20).height(20).on_press(Message::Web(PaneMsg::CloseTab(i))).style(ui::item_style(false)),
            tr("Tab schließen"),
        );
        let mut inner = row![].spacing(4).align_y(Alignment::Center);
        if private {
            inner = inner.push(ui::glyph(Glyph::Private, theme::p().muted, 13.0));
        }
        inner = inner.push(text(title).size(12).wrapping(text::Wrapping::None)).push(close);
        let accent = theme::p().accent;
        let pill = button(inner).padding(Padding { top: 3.0, right: 4.0, bottom: 3.0, left: 10.0 }).on_press(Message::Web(PaneMsg::ShowTab(i))).style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered);
            button::Style {
                background: Some(if on { theme::p().surface } else { theme::alpha(theme::p().chrome, if hovered { 0.9 } else { 0.6 }) }.into()),
                text_color: if on { theme::p().text } else { theme::p().muted },
                // The notebook's tabs: a thin line of the accent (the workspace's colour).
                border: Border { radius: 12.0.into(), width: if nb { 1.0 } else { 0.0 }, color: theme::alpha(accent, if on { 0.7 } else { 0.4 }) },
                ..Default::default()
            }
        });
        tabs = tabs.push(container(pill).id(id(&format!("tab-{i}"))).max_width(220));
    }
    let tabs = scrollable(tabs).direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(2).scroller_width(2)));
    container(tabs).padding(Padding { top: 5.0, right: 16.0, bottom: 0.0, left: 16.0 }).into()
}

/// The bar's tab button: how many tabs, a rounded square (Chrome's); a click: the overview.
pub fn count_button<'a>(p: &'a Pane) -> Element<'a, Message> {
    let n = p.tab_count();
    let on = p.t.overview;
    let square = container(text(n.to_string()).size(12).font(theme::meta_font()).color(theme::p().text))
        .center(20)
        .style(|_| container::Style { border: Border { color: theme::p().text, width: 1.6, radius: 5.0.into() }, ..Default::default() });
    let b = button(container(square).center(38)).padding(0).width(38).height(38).on_press(tm(Msg::Overview(!on))).style(move |t, st| {
        let mut b = ui::item_style(false)(t, st);
        b.border.radius = 19.0.into();
        if on {
            b.background = Some(theme::alpha(theme::p().text, 0.14).into());
        }
        b
    });
    widgets::tip(container(b).id(id("tabs")), tr("Alle Tabs"))
}

// --- the overview ----------------------------------------------------------------------------

/// The tab overview instead of the page: each tab as a card with its picture, title and ✕
/// (general ones, the notebook's under its name), a new tab and a private one, and the tabs
/// closed lately.
pub fn overview<'a>(app: &'a App, p: &'a Pane) -> Element<'a, Message> {
    let head = row![
        theme::heading(tr("Tabs"), 20.0),
        text(trf("{} offen", &[&p.tab_count()])).size(12).color(theme::p().muted),
        Space::new().width(Length::Fill),
        container(ui::btn(tr("Neuer Tab"), Kind::Secondary).on_press(Message::Web(PaneMsg::NewTab))).id(id("overview-new")),
        container(ui::btn(tr("Privater Tab"), Kind::Quiet).on_press(tm(Msg::NewPrivate))).id(id("overview-private")),
        widgets::tip(container(button(container(ui::glyph(Glyph::Close, theme::p().muted, 16.0)).center(34)).padding(0).width(34).height(34).on_press(tm(Msg::Overview(false))).style(ui::item_style(false))).id(id("overview-close")), tr("Schließen")),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    let mut col = column![head].spacing(12);
    let groups: [(bool, String); 2] = [(false, tr("Allgemein").to_string()), (true, if p.notebook.title.is_empty() { tr("Dieses Notizbuch").to_string() } else { trf("Nur in „{}“", &[&p.notebook.title]) })];
    for (nb, name) in groups {
        let places: Vec<usize> = (0..p.tab_count()).filter(|i| tab_nb(p, *i) == nb).collect();
        if places.is_empty() {
            if nb && !p.notebook.id.is_empty() {
                col = col.push(theme::caption(&name));
                col = col.push(text(tr("Noch keine: ⋮ → „Tab ins Notizbuch“ legt den Tab hierher, er kommt mit dem Notizbuch wieder")).size(12).color(theme::p().muted));
            }
            continue;
        }
        col = col.push(row![ui::glyph(if nb { Glyph::Page } else { Glyph::Globe }, theme::p().muted, 14.0), theme::caption(&name)].spacing(6).align_y(Alignment::Center));
        let mut grid = row![].spacing(12);
        let mut rows = column![].spacing(12);
        for (k, i) in places.into_iter().enumerate() {
            if k > 0 && k % 4 == 0 {
                rows = rows.push(std::mem::replace(&mut grid, row![].spacing(12)));
            }
            grid = grid.push(card(p, i));
        }
        rows = rows.push(grid);
        col = col.push(rows);
    }
    if !app.browse.closed.is_empty() {
        col = col.push(theme::caption(tr("Zuletzt geschlossen")));
        let mut list = column![].spacing(2);
        for (i, c) in app.browse.closed.iter().enumerate() {
            let head = if c.title.is_empty() { webshare::shown_full(&c.url) } else { c.title.clone() };
            let line = row![
                ui::glyph(if c.notebook.is_empty() { Glyph::Globe } else { Glyph::Page }, theme::p().muted, 14.0),
                text(head).size(14).color(theme::p().text).wrapping(text::Wrapping::None),
                text(webshare::shown(&c.url)).size(12).color(theme::p().muted).wrapping(text::Wrapping::None),
            ]
            .spacing(10)
            .align_y(Alignment::Center);
            list = list.push(container(button(container(line).clip(true)).padding([6, 10]).width(Length::Fill).on_press(tm(Msg::Reopen(Some(i)))).style(ui::item_style(false))).id(id(&format!("closed-{i}"))));
        }
        col = col.push(list);
    }
    let body = scrollable(container(col).padding(Padding { top: 16.0, right: 20.0, bottom: 20.0, left: 20.0 })).height(Length::Fill);
    container(body).width(Length::Fill).height(Length::Fill).style(|_| container::Style { background: Some(theme::p().surface.into()), border: Border { radius: 16.0.into(), ..Default::default() }, ..Default::default() }).id(id("overview")).into()
}

/// One tab in the overview: its newest picture (the top of the page), its title, ✕.
fn card<'a>(p: &'a Pane, i: usize) -> Element<'a, Message> {
    const W: f32 = 200.0;
    const H: f32 = 132.0;
    let on = i == p.at;
    let private = tab_private(p, i);
    let picture: Element<'a, Message> = match tab_view(p, i).and_then(|v| v.frame()) {
        Some(f) => {
            let (fw, fh) = f.info.page_size();
            // The top of the page, as wide as the card (a tall page shows its head).
            let h = if fw > 0.0 { (W * fh / fw).max(H) } else { H };
            container(iced::widget::image(f.handle.clone()).width(W).height(h).content_fit(iced::ContentFit::Cover)).width(W).height(H).clip(true).into()
        }
        None => container(ui::glyph(if private { Glyph::Private } else { Glyph::Globe }, theme::p().muted, 28.0)).center(H).width(W).into(),
    };
    let title: String = p.tab_title(i).chars().take(40).collect();
    let mut foot = row![].spacing(6).align_y(Alignment::Center);
    if private {
        foot = foot.push(ui::glyph(Glyph::Private, theme::p().muted, 13.0));
    }
    foot = foot.push(container(text(title).size(12).color(theme::p().text).wrapping(text::Wrapping::None)).clip(true).width(Length::Fill));
    foot = foot.push(container(button(container(ui::glyph(Glyph::Close, theme::p().muted, 12.0)).center(22)).padding(0).width(22).height(22).on_press(Message::Web(PaneMsg::CloseTab(i))).style(ui::item_style(false))).id(id(&format!("overview-close-{i}"))));
    let accent = theme::p().accent;
    let body = column![container(picture).style(|_| container::Style { background: Some(Color::WHITE.into()), border: Border { radius: 10.0.into(), ..Default::default() }, ..Default::default() }).clip(true), container(foot).padding([6, 4])].spacing(2);
    let b = button(body).padding(6).width(W + 12.0).on_press(Message::Web(PaneMsg::ShowTab(i))).style(move |_, st| button::Style {
        background: Some(theme::alpha(theme::p().chrome, if matches!(st, button::Status::Hovered) { 0.95 } else { 0.7 }).into()),
        border: Border { radius: 14.0.into(), width: if on { 2.0 } else { 0.0 }, color: accent },
        text_color: theme::p().text,
        ..Default::default()
    });
    container(b).id(id(&format!("overview-card-{i}"))).into()
}

// --- Schnellzugriff -----------------------------------------------------------------------------

/// The tiles that show beside the notebook (most specific first).
pub fn tiles_here<'a>(app: &'a App, p: &Pane) -> Vec<&'a Quick> {
    quick::shown(&app.settings.web_quick, &p.notebook.id, &p.notebook.folder)
}

/// Under the address bar with nothing typed: the Schnellzugriff tiles (letter and colour, the
/// name under it); a click opens, a right click (a finger held) edits.
pub fn tiles<'a>(app: &'a App, p: &'a Pane) -> Option<Element<'a, Message>> {
    let shown = tiles_here(app, p);
    if shown.is_empty() {
        return None;
    }
    let mut rows = column![].spacing(8);
    let mut line = row![].spacing(8);
    for (i, q) in shown.into_iter().take(16).enumerate() {
        if i > 0 && i % 8 == 0 {
            rows = rows.push(std::mem::replace(&mut line, row![].spacing(8)));
        }
        let (letter, colour) = quick::tile_look(q);
        let c = Color::from_rgb8((colour >> 16) as u8, (colour >> 8) as u8, colour as u8);
        let square = container(text(letter).size(20).font(theme::title_font()).color(Color::WHITE)).center(44).style(move |_| container::Style { background: Some(c.into()), border: Border { radius: 12.0.into(), ..Default::default() }, ..Default::default() });
        let name: String = q.title.chars().take(14).collect();
        let tile = column![square, text(name).size(11).color(theme::p().text).wrapping(text::Wrapping::None)].spacing(4).align_x(Alignment::Center).width(64);
        // A click (a tap) opens it; a right click (a finger held) edits it.
        let (url, key) = (q.url.clone(), q.key());
        let tile = widgets::anchored(container(tile).padding([6, 0]), move |_| Message::Web(PaneMsg::GoTo(url.clone()))).on_hold(move |_| tm(Msg::QuickEdit(key.clone())));
        line = line.push(widgets::tip(container(tile).id(id(&format!("quick-{i}"))), tr("Rechtsklick: bearbeiten")));
    }
    rows = rows.push(line);
    Some(column![row![ui::glyph(Glyph::Pin, theme::p().muted, 12.0), theme::caption(tr("Schnellzugriff"))].spacing(6).align_y(Alignment::Center), rows].spacing(6).into())
}

/// The tiles that fit what is typed (they come first among the suggestions).
pub fn tiles_fitting<'a>(app: &'a App, p: &Pane, typed: &str) -> Vec<&'a Quick> {
    let t = typed.trim().to_lowercase();
    if t.is_empty() {
        return Vec::new();
    }
    let bare = |u: &str| {
        let l = u.to_lowercase();
        let rest = l.split_once("://").map_or(l.clone(), |(_, r)| r.to_string());
        rest.strip_prefix("www.").map(str::to_string).unwrap_or(rest)
    };
    tiles_here(app, p).into_iter().filter(|q| bare(&q.url).starts_with(&t) || q.title.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| !w.is_empty() && w.starts_with(&t))).take(3).collect()
}

/// The Schnellzugriff dialog: the name, where it shows (Überall, a folder of the notebook's,
/// this notebook), remove / cancel / keep.
pub fn quick_dialog<'a>(p: &'a Pane) -> Option<Element<'a, Message>> {
    let q = p.t.quick.as_ref()?;
    let mut scopes: Vec<(Scope, String, String)> = vec![(Scope::Everywhere, tr("Überall").into(), tr("In jedem Notizbuch").into())];
    // The notebook's folder and the ones above it.
    let folder = n0te_core::notebook::folder_path(&p.notebook.folder);
    let mut path = String::new();
    for part in folder.split('/').filter(|s| !s.is_empty()) {
        path = if path.is_empty() { part.to_string() } else { format!("{path}/{part}") };
        scopes.push((Scope::Folder(path.clone()), trf("Ordner „{}“", &[&part]), tr("Und seine Unterordner").into()));
    }
    if !p.notebook.id.is_empty() {
        scopes.push((Scope::Notebook(p.notebook.id.clone()), trf("Notizbuch „{}“", &[&p.notebook.title]), tr("Nur in diesem Notizbuch").into()));
    }
    // A scope of another folder or notebook (the tile edited elsewhere): shown as it is.
    if !scopes.iter().any(|(s, _, _)| *s == q.scope) {
        scopes.push((q.scope.clone(), tr("Wie bisher").into(), tr("Ein anderer Ordner oder ein anderes Notizbuch").into()));
    }
    let mut choices = column![].spacing(6);
    for (k, (s, title, sub)) in scopes.into_iter().enumerate() {
        let on = s == q.scope;
        choices = choices.push(container(ui::scope_tile(&title, &sub, on, tm(Msg::QuickScope(s)))).id(id(&format!("quick-scope-{k}"))));
    }
    let name = text_input(tr("Name"), &q.name).id(id("quick-name")).on_input(|t| tm(Msg::QuickName(t))).on_submit(tm(Msg::QuickSave)).size(15).padding([9, 12]).style(theme::field);
    let mut foot = row![].spacing(10).align_y(Alignment::Center);
    if q.key.is_some() {
        foot = foot.push(container(ui::btn(tr("Entfernen"), Kind::Danger).on_press(tm(Msg::QuickRemove))).id(id("quick-remove")));
    }
    foot = foot.push(Space::new().width(Length::Fill));
    foot = foot.push(ui::btn(tr("Abbrechen"), Kind::Quiet).on_press(tm(Msg::QuickClose)));
    foot = foot.push(container(ui::btn(tr("Speichern"), Kind::Primary).on_press(tm(Msg::QuickSave))).id(id("quick-save")));
    let body = column![
        theme::heading(if q.key.is_some() { tr("Schnellzugriff bearbeiten") } else { tr("Zum Schnellzugriff") }, 22.0),
        text(webshare::shown_full(&q.url)).size(12).color(theme::p().muted),
        name,
        theme::caption(tr("Zeigen")),
        choices,
        foot,
    ]
    .spacing(12);
    Some(stack![ui::scrim_layer(tm(Msg::QuickClose)), ui::dialog(460.0, body)].into())
}

/// ⋮'s items of pkg2 T: a private tab, Schnellzugriff, the tab into the notebook / back, downloads.
pub fn more_items<'a>(_p: &'a Pane) -> Vec<Element<'a, Message>> {
    // 0.51.1: short rows (ui::item); the tab's own things are under "Diese Seite ›" (page_items).
    let item = |g: Glyph, title: &str, m: Message, what: &str| -> Element<'a, Message> { container(ui::item(g, title, None, m)).id(crate::web::pane::id(what)).into() };
    vec![
        item(Glyph::Down, tr("Downloads"), Message::Web(PaneMsg::Files(super::files::Msg::List(true))), "more-downloads"),
        item(Glyph::Private, tr("Privater Tab"), tm(Msg::NewPrivate), "more-private"),
    ]
}

/// "Diese Seite ›" in ⋮: Schnellzugriff and the tab into the notebook (or back to the general ones).
pub fn page_items<'a>(p: &'a Pane) -> Vec<Element<'a, Message>> {
    let item = |g: Glyph, title: &str, m: Message, what: &str| -> Element<'a, Message> { container(ui::item(g, title, None, m)).id(crate::web::pane::id(what)).into() };
    let mut v = Vec::new();
    if !p.private && webshare::is_web(&p.url()) {
        v.push(item(Glyph::Pin, tr("Zum Schnellzugriff …"), tm(Msg::QuickNew), "more-quick"));
    }
    if !p.private && !p.notebook.id.is_empty() {
        let (title, nb) = if p.nb { (tr("Tab zu den allgemeinen"), false) } else { (tr("Tab ins Notizbuch"), true) };
        v.push(item(Glyph::Page, title, tm(Msg::MoveTab(nb)), "more-move-tab"));
    }
    v
}

// --- what it does ----------------------------------------------------------------------------

impl App {
    /// The notebook beside the browser (its id, title, folder).
    pub(crate) fn nb_info(&self) -> NbInfo {
        match &self.screen {
            Screen::Notebook(s) => s.panes.first().map(|o| NbInfo { id: o.id.clone(), title: o.nb.title(), folder: o.nb.folder() }).unwrap_or_default(),
            Screen::Library => NbInfo::default(),
        }
    }

    /// The browser's lists as one (for n0te-sync).
    fn local_lists(&self) -> Local {
        let s = &self.settings;
        Local { bookmarks: s.web_bookmarks.clone(), history: s.web_history.clone(), quick: s.web_quick.clone(), tabs: s.web_nb_tabs.clone(), ledger: s.web_ledger.clone() }
    }

    fn sync_kinds(&self) -> Kinds {
        // pkg G: "Was überall gleich ist" › Browser each device's own: no lists go or come
        // (nor before n0te-sync said which it is).
        let same = crate::together::topic_same(self, n0te_core::together::Topic::Browser) && (self.together.known || !self.persist_settings);
        Kinds { marks: same && self.settings.web_sync_marks, history: same && self.settings.web_sync_history }
    }

    /// What n0te-sync (another own device) keeps of the lists, merged into ours; saved when it
    /// changed anything.
    pub(crate) fn browser_came(&mut self, data: &str) {
        let Some(theirs) = Snapshot::parse(data.as_bytes()) else { return };
        let kinds = self.sync_kinds();
        if !kinds.marks && !kinds.history {
            return;
        }
        let mut l = self.local_lists();
        if l.take(&theirs, kinds, now_ms()) {
            let s = &mut self.settings;
            (s.web_bookmarks, s.web_history, s.web_quick, s.web_nb_tabs, s.web_ledger) = (l.bookmarks, l.history, l.quick, l.tabs, l.ledger);
            if self.persist_settings {
                self.settings.save();
            }
        }
    }

    /// The lists to n0te-sync (it keeps them and hands them to the own devices); one at a time.
    pub(crate) fn browser_push(&mut self) -> Task<Message> {
        self.browse.dirty = false;
        let kinds = self.sync_kinds();
        if self.offline || (!kinds.marks && !kinds.history) {
            return Task::none();
        }
        if self.browse.pushing {
            self.browse.again = true;
            return Task::none();
        }
        self.browse.pushing = true;
        let json = String::from_utf8(self.local_lists().snapshot(kinds, now_ms()).json()).unwrap_or_default();
        Task::perform(crate::dialogs::off_thread(move || crate::live::request_within(&["browser-put", &json], std::time::Duration::from_secs(5))), |r| tm(Msg::Synced(r)))
    }

    /// The tab at strip place `i` closes: remembered (never a private one); the last private one
    /// gone, what private tabs kept goes.
    pub(crate) fn tab_closing(&mut self, i: usize) {
        let Screen::Notebook(s) = &self.screen else { return };
        let Some(p) = &s.web else { return };
        let private = tab_private(p, i);
        let nb = if tab_nb(p, i) { p.notebook.id.clone() } else { String::new() };
        webtabs::closed(&mut self.browse.closed, &p.tab_url(i), &p.tab_title(i), &nb, private);
        if private && (0..p.tab_count()).filter(|k| *k != i && tab_private(p, *k)).count() == 0 {
            super::forget_private();
        }
    }

    /// The whole pane closes: its tabs are remembered (the newest first).
    pub(crate) fn pane_closing(&mut self) {
        let Screen::Notebook(s) = &self.screen else { return };
        let Some(p) = &s.web else { return };
        let mut any_private = false;
        for i in (0..p.tab_count()).rev() {
            any_private |= tab_private(p, i);
            let nb = if tab_nb(p, i) { p.notebook.id.clone() } else { String::new() };
            webtabs::closed(&mut self.browse.closed, &p.tab_url(i), &p.tab_title(i), &nb, tab_private(p, i));
        }
        if any_private {
            super::forget_private();
        }
    }

    /// "+ → Browser" beside a notebook: its own tabs and (with "Tabs wiederherstellen") the
    /// general ones of last time come back, the one shown then shown. False: none to bring back.
    pub(crate) fn restore_tabs(&mut self) -> Option<Task<Message>> {
        let info = self.nb_info();
        let general: (Vec<String>, usize) = if self.settings.web_restore { self.settings.web_tabs.clone() } else { (Vec::new(), 0) };
        let mine = webtabs::tabs_of(&self.settings.web_nb_tabs, &info.id).cloned();
        let mine_urls = mine.as_ref().map(|t| t.urls.clone()).unwrap_or_default();
        if general.0.is_empty() && mine_urls.is_empty() {
            return None;
        }
        let all: Vec<(String, bool)> = general.0.iter().map(|u| (u.clone(), false)).chain(mine_urls.iter().map(|u| (u.clone(), true))).take(super::pane::MAX_TABS).collect();
        let shown = match mine.as_ref().and_then(|t| t.shown) {
            Some(i) => general.0.len() + i,
            None if !general.0.is_empty() => general.1.min(general.0.len() - 1),
            None => general.0.len(),
        };
        let opened = self.open_web(&all[0].0);
        if let Screen::Notebook(s) = &mut self.screen
            && let Some(p) = &mut s.web
        {
            p.nb = all[0].1;
            for (u, nb) in &all[1..] {
                p.open_tab(u, *nb, false);
            }
            p.show_tab(shown.min(p.tab_count() - 1));
        }
        Some(opened)
    }

    /// After every message: the notebook's tabs and the general ones are kept (the general ones
    /// with "Tabs wiederherstellen"); private tabs never. Whether anything changed.
    pub(crate) fn follow_tabs(&mut self) -> bool {
        let restore = self.settings.web_restore;
        let Screen::Notebook(s) = &self.screen else { return false };
        let Some(p) = &s.web else { return false };
        let mut changed = false;
        let n = p.tab_count();
        let url_of = |i: usize| p.tab_url(i);
        // Only once every tab has an address worth keeping (a new tab's page still opening isn't).
        let kept = |i: usize| webshare::is_web(&url_of(i));
        if !p.notebook.id.is_empty() {
            let mine: Vec<usize> = (0..n).filter(|i| tab_nb(p, *i) && !tab_private(p, *i)).collect();
            if mine.iter().all(|i| kept(*i)) {
                let urls: Vec<String> = mine.iter().map(|i| url_of(*i)).collect();
                let shown = mine.iter().position(|i| *i == p.at);
                let id = p.notebook.id.clone();
                changed |= webtabs::set_tabs(&mut self.settings.web_nb_tabs, &id, &urls, shown, now_ms());
            }
        }
        if restore {
            let general: Vec<usize> = (0..n).filter(|i| !tab_nb(p, *i) && !tab_private(p, *i)).collect();
            // (No general tab left open: none come back either.)
            if general.is_empty() && !self.settings.web_tabs.0.is_empty() {
                self.settings.web_tabs = (Vec::new(), 0);
                changed = true;
            }
            if !general.is_empty() && general.iter().all(|i| kept(*i)) {
                let urls: Vec<String> = general.iter().map(|i| url_of(*i)).collect();
                let at = general.iter().position(|i| *i == p.at).unwrap_or(self.settings.web_tabs.1.min(urls.len() - 1));
                if (urls.clone(), at) != self.settings.web_tabs {
                    self.settings.web_tabs = (urls, at);
                    changed = true;
                }
            }
        }
        changed
    }

    pub(crate) fn on_tabs(&mut self, m: Msg) -> Task<Message> {
        if let Msg::Synced(r) = m {
            self.browse.pushing = false;
            if let Ok(json) = r {
                self.browser_came(&json);
            }
            if std::mem::take(&mut self.browse.again) {
                return self.browser_push();
            }
            return Task::none();
        }
        let info = self.nb_info();
        let start = self.browser_start();
        let mut say: Option<String> = None;
        let mut task = Task::none();
        // Reopening takes from the list first (the pane may not be open).
        if let Msg::Reopen(which) = &m {
            let c = match which {
                None => webtabs::reopen(&mut self.browse.closed),
                Some(i) if *i < self.browse.closed.len() => Some(self.browse.closed.remove(*i)),
                Some(_) => None,
            };
            let Some(c) = c else {
                self.say(tr("Kein geschlossener Tab"));
                return Task::none();
            };
            let open = matches!(&self.screen, Screen::Notebook(s) if s.web.is_some());
            let nb = !c.notebook.is_empty() && c.notebook == info.id;
            if !open {
                let t = self.open_web(&c.url);
                if let Screen::Notebook(s) = &mut self.screen
                    && let Some(p) = &mut s.web
                {
                    p.nb = nb;
                }
                return t;
            }
            let Screen::Notebook(s) = &mut self.screen else { return Task::none() };
            let Some(p) = &mut s.web else { return Task::none() };
            p.t.overview = false;
            if !p.open_tab(&c.url, nb, false) {
                webtabs::closed(&mut self.browse.closed, &c.url, &c.title, &c.notebook, false);
                self.say(trf("Höchstens {} Tabs", &[&super::pane::MAX_TABS]));
            }
            return Task::none();
        }
        let Screen::Notebook(s) = &mut self.screen else { return Task::none() };
        let Some(p) = &mut s.web else { return Task::none() };
        match m {
            Msg::Synced(_) | Msg::Reopen(_) => {}
            Msg::Overview(on) => {
                p.t.overview = on;
                p.more = None;
                p.editing = None;
            }
            Msg::NewPrivate => {
                p.more = None;
                p.t.overview = false;
                if p.open_tab(&start, false, true) {
                    p.editing = Some(String::new());
                    p.edit_at = Some(Instant::now());
                    task = iced::widget::operation::focus(id("address-input"));
                    say = Some(tr("Privater Tab: kein Verlauf, nichts bleibt nach dem Schließen").into());
                } else {
                    say = Some(trf("Höchstens {} Tabs", &[&super::pane::MAX_TABS]));
                }
            }
            Msg::MoveTab(nb) => {
                p.more = None;
                move_shown(p, nb);
                say = Some(if nb { trf("Der Tab gehört jetzt zu „{}“", &[&p.notebook.title]) } else { tr("Der Tab ist jetzt ein allgemeiner").into() });
            }
            Msg::QuickNew => {
                p.more = None;
                let url = p.url();
                if webshare::is_web(&url) {
                    let name: String = p.title().trim().chars().take(quick::NAME_MAX).collect();
                    let name = if name.is_empty() || name == url { webshare::shown(&url) } else { name };
                    p.t.quick = Some(QuickEdit { key: None, url, name, scope: Scope::Everywhere });
                    task = Task::batch([iced::widget::operation::focus(id("quick-name")), iced::widget::operation::select_all(id("quick-name"))]);
                }
            }
            Msg::QuickEdit(key) => {
                if let Some(q) = self.settings.web_quick.iter().find(|q| q.key() == key) {
                    p.t.quick = Some(QuickEdit { key: Some(key), url: q.url.clone(), name: q.title.clone(), scope: q.scope.clone() });
                    task = iced::widget::operation::focus(id("quick-name"));
                }
            }
            Msg::QuickName(t) => {
                if let Some(q) = p.t.quick.as_mut() {
                    q.name = t;
                }
            }
            Msg::QuickScope(sc) => {
                if let Some(q) = p.t.quick.as_mut() {
                    q.scope = sc;
                }
            }
            Msg::QuickClose => p.t.quick = None,
            Msg::QuickSave | Msg::QuickRemove => {
                let Some(q) = p.t.quick.take() else { return Task::none() };
                let label = match &q.scope {
                    Scope::Everywhere => String::new(),
                    Scope::Folder(f) => f.rsplit('/').next().unwrap_or("").to_string(),
                    Scope::Notebook(_) => info.title.clone(),
                };
                let now = now_ms();
                let list = &mut self.settings.web_quick;
                let ledger = &mut self.settings.web_ledger;
                match (&m, &q.key) {
                    (Msg::QuickRemove, Some(k)) => {
                        quick::unpin(list, k);
                        ledger.unpinned(k, now);
                        say = Some(tr("Aus dem Schnellzugriff genommen").into());
                    }
                    (Msg::QuickSave, Some(k)) => match quick::edit(list, k, &q.name, q.scope.clone(), &label, now) {
                        Some(new_key) => {
                            if new_key != *k {
                                ledger.unpinned(k, now);
                                ledger.pinned(&new_key);
                            }
                            say = Some(tr("Schnellzugriff gespeichert").into());
                        }
                        None => say = Some(tr("Dort ist die Seite schon im Schnellzugriff").into()),
                    },
                    (Msg::QuickSave, None) => {
                        if quick::pin(list, &q.url, &q.name, q.scope.clone(), &label, now) {
                            ledger.pinned(&quick::quick_key(&q.url, &q.scope));
                            say = Some(tr("Im Schnellzugriff").into());
                        } else {
                            say = Some(trf("Höchstens {} im Schnellzugriff", &[&quick::QUICK_MAX]));
                        }
                    }
                    _ => {}
                }
                self.browse.dirty = true;
                if self.persist_settings {
                    self.settings.save();
                }
            }
        }
        if let Some(t) = say {
            self.say(t);
        }
        task
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_tabs_go_into_their_group_and_moving_keeps_the_groups_apart() {
        let mut p = Pane::open("about:blank", None);
        p.view = Err("no engine in unit tests".into());
        // Strip: [g0] ; a notebook tab goes to the end, a general one right of a general one.
        assert_eq!(place_for(&p, true), 1);
        assert_eq!(place_for(&p, false), 1);
        p.tabs = vec![];
        let tab = |nb: bool| super::super::pane::Tab { view: Err(String::new()), asked: String::new(), nb, private: false };
        // [g g* n n]: shown is general at 1.
        p.tabs = vec![tab(false), tab(true), tab(true)];
        p.at = 1;
        p.nb = false;
        assert_eq!(place_for(&p, false), 2);
        assert_eq!(place_for(&p, true), 4);
        // Shown is the notebook's at 2 of [g g n* n]: a general one goes after the general ones.
        p.tabs = vec![tab(false), tab(false), tab(true)];
        p.at = 2;
        p.nb = true;
        assert_eq!(place_for(&p, false), 2);
        assert_eq!(place_for(&p, true), 3);
        // Moved to the general ones: last of them; the strip still general first.
        move_shown(&mut p, false);
        assert!(!p.nb);
        assert_eq!(p.at, 2);
        assert_eq!((0..p.tab_count()).map(|i| tab_nb(&p, i)).collect::<Vec<_>>(), [false, false, false, true]);
        // And back: first of the notebook's.
        move_shown(&mut p, true);
        assert_eq!((0..p.tab_count()).map(|i| tab_nb(&p, i)).collect::<Vec<_>>(), [false, false, true, true]);
        assert_eq!(p.at, 2);
    }
}
