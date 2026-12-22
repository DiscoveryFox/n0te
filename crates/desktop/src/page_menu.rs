//! A page's menu and a group's menu (0.53.0, Android's PageMenus.kt): one menu for a page
//! wherever it is asked for (the page chip, the hold menu's "Seite", a right click on a page in
//! the outline's list or pictures) and one for a group (a right click on it in the outline or on
//! its title on the page). The most used things as icons on top, the rest behind "›" in smaller
//! menus in the same place: Papier & Format, Drehen, Verschieben.
//!
//! The page's menu is the page panel (`App::page_panel`, about `chrome.page_for` or the page in
//! view; `chrome.page_outline` when the outline asked); the group's is the outline's
//! (`Outline::menu`). Which smaller menu shows is the pane's `Outline::sub`.

use iced::widget::{Space, column, container, row, text};
use iced::{Alignment, Element, Length, Padding};
use n0te_core::format;
use n0te_core::layout::Placed;
use n0te_core::notebook::{Background, OutlineRow};

use crate::app::{App, Message, Open};
use crate::i18n::{tr, trc, trf};
use crate::sidebar::{self, Msg as Om, menu_id};
use crate::theme::{self, p};
use crate::ui::{self, Glyph};

/// The smaller menu a page's or a group's menu shows in its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sub {
    Paper,
    Turn,
    Move,
}

/// A way "Verschieben" takes a page or a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    Up,
    Down,
    /// Into the group right above it (at its end).
    Into,
    /// Out of its group, right after it.
    Out,
}

/// What a page's menu offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Offer {
    pub rename: bool,
    pub beside: bool,
    pub device: bool,
    pub delete: bool,
    pub paper: bool,
    pub turn: bool,
    pub moves: bool,
    pub to_pages: bool,
}

/// What a page's menu offers (None for a guest who may only read: it just says so). `side` 0 is
/// a page of the column (a board too), `mains` the notebook's pages (its last one stays),
/// `device` an own device online to show it on.
pub fn offer(board: bool, side: i32, read_only: bool, mains: usize, device: bool) -> Option<Offer> {
    (!read_only).then_some(Offer {
        rename: side == 0,
        beside: side == 0,
        device,
        delete: side != 0 || mains > 1,
        paper: !board,
        turn: !board,
        moves: side == 0,
        to_pages: board,
    })
}

/// The paper's name for the heading ("Kästchen"); a PDF page's or a web page's kind instead.
pub fn paper_name(b: Background, pdf: bool, web: bool) -> &'static str {
    match b {
        _ if pdf => "PDF",
        _ if web => tr("Webseite"),
        Background::Blank => tr("Leer"),
        Background::Lines => tr("Linien"),
        Background::Grid => tr("Kästchen"),
        Background::Dots => trc("paper", "Punkte"),
        Background::Cornell => "Cornell",
        Background::Text => tr("Textseite"),
    }
}

/// The page chip's heading: "Seite 3 · A4 hoch · Kästchen", "Seite 3 L1 · links", "Board".
pub fn heading(p: &Placed) -> String {
    match p.side {
        _ if p.is_board() => "Board".to_string(),
        s if s < 0 => trf("Seite {} · links", &[&p.label()]),
        s if s > 0 => trf("Seite {} · rechts", &[&p.label()]),
        _ => format!("{} · {} · {}", trf("Seite {}", &[&p.number]), sidebar::format_name(p.spec.width, p.spec.height), paper_name(p.spec.background, p.spec.pdf.is_some(), p.spec.is_web())),
    }
}

/// In the outline: the number and the page's name, the number alone when it has none.
pub fn outline_heading(number: u32, name: &str) -> String {
    let n = trf("Seite {}", &[&number]);
    if name.trim().is_empty() || name == tr("Seite") { n } else { format!("{n} · {name}") }
}

/// The ways `node` can move in the outline `rows` (as shown): up or down among the rows of its
/// group, into the group right above it, out of its group.
pub fn moves(rows: &[OutlineRow], node: &str) -> Vec<Move> {
    let t = sidebar::tree_rows(rows);
    let Some(i) = t.iter().position(|r| r.0 == node) else { return Vec::new() };
    let parent = sidebar::parent_at(&t, i);
    let kids = sidebar::children(&t, parent);
    let Some(at) = kids.iter().position(|k| *k == node) else { return Vec::new() };
    let group = |n: &str| t.iter().any(|r| r.0 == n && r.2);
    let mut out = Vec::new();
    if at > 0 {
        out.push(Move::Up);
    }
    if at + 1 < kids.len() {
        out.push(Move::Down);
    }
    if at > 0 && group(kids[at - 1]) {
        out.push(Move::Into);
    }
    if parent.is_some() {
        out.push(Move::Out);
    }
    out
}

/// Where `node` goes for a move in the whole outline `rows`: (group, index among its rows
/// without `node`), the core's move; None when it can't.
pub fn place(rows: &[OutlineRow], node: &str, m: Move) -> Option<(Option<String>, usize)> {
    let t = sidebar::tree_rows(rows);
    let i = t.iter().position(|r| r.0 == node)?;
    let parent = sidebar::parent_at(&t, i);
    match m {
        Move::Up => sidebar::shifted(rows, node, -1),
        Move::Down => sidebar::shifted(rows, node, 1),
        Move::Into => {
            let kids = sidebar::children(&t, parent);
            let at = kids.iter().position(|k| *k == node)?;
            let above = *kids.get(at.checked_sub(1)?)?;
            t.iter().any(|r| r.0 == above && r.2).then(|| (Some(above.to_string()), sidebar::children(&t, Some(above)).len()))
        }
        Move::Out => {
            let g = parent?;
            let gi = t.iter().position(|r| r.0 == g)?;
            let outer = sidebar::parent_at(&t, gi);
            let at = sidebar::children(&t, outer).iter().position(|k| *k == g)?;
            Some((outer.map(str::to_string), at + 1))
        }
    }
}

fn om(m: Om) -> Message {
    Message::Outline(m)
}

/// A quiet line in a small menu (instead of what can't be done here).
fn muted<'a>(words: &str) -> Element<'a, Message> {
    container(text(words.to_string()).size(13).color(p().muted)).padding([10, 16]).width(Length::Fill).into()
}

/// An icon of the menu's top row, named for tests by `id` (sidebar::menu_id).
fn cell<'a>(id: &str, g: Glyph, label: &str, selected: bool, danger: bool, on: Option<Message>) -> Element<'a, Message> {
    container(ui::icon_cell(g, label, selected, danger, on)).id(menu_id(id)).into()
}

/// A row of a small menu named for tests (sidebar::menu_id).
fn named<'a>(id: &str, e: Element<'a, Message>) -> Element<'a, Message> {
    container(e).id(menu_id(id)).width(Length::Fill).into()
}

/// The page panel: the page held (hold menu, outline) or in view.
pub fn card<'a>(app: &'a App, o: &'a Open) -> Element<'a, Message> {
    let Some(target) = app.page_target() else {
        return ui::compact(vec![ui::section(&trf("Seite {}", &[&o.pages.current_number(&o.camera)]))]);
    };
    let items = match o.outline.sub {
        Some(Sub::Paper) => paper_sub(app, o, target),
        Some(Sub::Turn) => turn_sub(target),
        Some(Sub::Move) => move_sub(o, &target.node),
        None => page_items(app, o, target),
    };
    ui::compact(items)
}

fn page_items<'a>(app: &'a App, o: &'a Open, t: &'a Placed) -> Vec<Element<'a, Message>> {
    let outline = app.chrome.page_outline;
    let node = t.node.clone();
    let name = o
        .rows
        .iter()
        .find_map(|r| match r {
            OutlineRow::Sheet { node: n, title, sheet_id, spec, .. } if *n == node => Some(sidebar::name_of(o, &app.headings, title, sheet_id, spec)),
            _ => None,
        })
        .unwrap_or_default();
    let mut items: Vec<Element<'a, Message>> = vec![ui::section(&if outline { outline_heading(t.number, &name) } else { heading(t) })];
    // This page beside what an own device shows (a split there); not in someone else's notebook.
    let device = (!outline && !app.joined.iter().any(|j| j.notebook == o.id)).then(|| app.devices.iter().find(|d| d.online)).flatten();
    let Some(offer) = offer(t.is_board(), t.side, app.read_only(), o.pages.mains().len(), device.is_some()) else {
        items.push(muted(tr("Nur lesen")));
        return items;
    };
    let marked = o.marked.iter().any(|m| *m == node);
    let sure = o.outline.asked.as_deref() == Some(node.as_str());
    let mut cells = Vec::new();
    if offer.rename {
        cells.push(cell("rename", Glyph::Pen, &theme::word("rename"), false, false, Some(om(Om::Rename(node.clone())))));
    }
    if outline {
        cells.push(cell("mark", Glyph::Mark, &if marked { tr("Gemerkt").to_string() } else { theme::word("bookmark") }, marked, false, Some(om(Om::Mark(node.clone(), !marked)))));
    }
    if offer.beside {
        cells.push(cell("beside", Glyph::Split, tr("Daneben"), false, false, Some(om(Om::Beside(node.clone())))));
    }
    if let Some(d) = device {
        cells.push(cell("device", Glyph::Cast, &trf("Auf {}", &[&d.name]), false, false, Some(Message::OpenBesideOn(d.id.clone(), t.sheet_id.clone()))));
    }
    cells.push(cell("delete", Glyph::Trash, &if sure { tr("Wirklich löschen?").to_string() } else { theme::word("delete") }, sure, true, offer.delete.then(|| om(Om::Delete(node.clone())))));
    items.push(ui::icon_row(cells));
    items.push(ui::divider());
    let order = if outline { [Sub::Move, Sub::Turn, Sub::Paper] } else { [Sub::Paper, Sub::Turn, Sub::Move] };
    for s in order {
        match s {
            Sub::Paper if offer.paper => items.push(named("paper", ui::item_more(Glyph::Page, tr("Papier & Format"), None, om(Om::Sub(Some(s)))))),
            Sub::Turn if offer.turn => items.push(named("turn", ui::item_more(Glyph::Reload, &theme::word("rotate"), None, om(Om::Sub(Some(s)))))),
            Sub::Move if offer.moves => items.push(named("move", ui::item_more(Glyph::Swap, &theme::word("move"), None, om(Om::Sub(Some(s)))))),
            _ => {}
        }
    }
    // The page as a message to friends (friends/give.rs).
    if app.friends.any() {
        items.push(named("friends", ui::item(Glyph::People, tr("An Freunde schicken"), None, Message::Friends(crate::friends::Msg::Give(crate::friends::give::Msg::Page(Some(t.sheet_id.clone())))))));
    }
    // A board becomes ordinary pages (board_pages.rs).
    if offer.to_pages {
        items.push(ui::item(Glyph::Grid, tr("In Seiten umwandeln …"), None, Message::BoardPages(crate::board_pages::Msg::Open(node, t.sheet_id.clone()))));
    }
    items
}

/// Papier & Format: the paper (its line distance), upright or sideways, the format; all pages alike.
fn paper_sub<'a>(app: &'a App, o: &'a Open, t: &'a Placed) -> Vec<Element<'a, Message>> {
    let spec = &t.spec;
    let mut items = vec![ui::back_item(tr("Papier & Format"), om(Om::Sub(None)))];
    if spec.pdf.is_some() {
        items.push(muted(&trf("Papier und Format kommen aus der PDF · {}", &[&sidebar::format_name(spec.width, spec.height)])));
        return items;
    }
    if spec.background != Background::Text {
        let mut papers = row![].spacing(2);
        for (b, label) in crate::editor::papers_list() {
            papers = papers.push(container(crate::editor::paper_pick(b, label, spec.background == b, Message::PagePaper(b), 36.0)).center_x(Length::Fill));
        }
        items.push(container(papers).padding([4, 8]).into());
        if spec.background != Background::Blank {
            let now = o.outline.spacing.unwrap_or(if spec.spacing >= 4.0 { spec.spacing } else { crate::editor::default_spacing(spec.background) });
            let slider = iced::widget::slider(8.0..=40.0, now, |v| om(Om::Spacing(v))).step(0.5_f32).on_release(om(Om::SpacingDone)).style(theme::slider_style);
            items.push(
                row![
                    text(tr("Abstand")).size(13).width(66).wrapping(text::Wrapping::None),
                    container(slider).width(Length::Fill),
                    text(format!("{} mm", crate::i18n::number(now * 0.3528, 1))).size(12).font(theme::meta_font()).width(60).align_x(iced::alignment::Horizontal::Right),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .height(40)
                .padding([0, 16])
                .into(),
            );
        }
    }
    let (w, h) = (spec.width, spec.height);
    let landscape = w > h;
    let square = (w - h).abs() < 1.0;
    items.push(ui::seg(
        &[tr("Hoch"), tr("Quer")],
        landscape as usize,
        move |i| {
            let (a, b) = format::oriented(w, h, i == 1);
            if square || (i == 1) == landscape { om(Om::Sub(Some(Sub::Paper))) } else { Message::PageSize(a, b) }
        },
        Some(&|i: usize| menu_id(if i == 0 { "upright" } else { "landscape" })),
    ));
    items.push(container(formats(app, w, h)).padding(Padding { top: 6.0, right: 16.0, bottom: 4.0, left: 16.0 }).into());
    items.push(ui::divider());
    items.push(named("to-all", ui::item(Glyph::Copy, tr("Für alle Seiten"), None, Message::PageToAll)));
    items
}

/// The formats as chips (A4, A5, … "Eigene …"), a size of its own in mm under them.
fn formats<'a>(app: &'a App, w: f32, h: f32) -> Element<'a, Message> {
    let landscape = w > h;
    let found = format::find(w, h).map(|(f, _)| f.id);
    let mut names = row![].spacing(6);
    for f in format::FORMATS {
        let (a, b) = format::oriented(f.width, f.height, f.id == "slide" || landscape);
        names = names.push(ui::small_choice(tr(f.name), app.size_text.is_none() && found == Some(f.id)).on_press(Message::PageSize(a, b)));
    }
    let custom = app.size_text.is_some() || found.is_none();
    names = names.push(ui::small_choice(tr("Eigene …"), custom).on_press(Message::CustomSize(app.size_text.is_none())));
    let mut col = column![names.wrap().vertical_spacing(6)].spacing(8);
    if let Some((tw, th)) = &app.size_text {
        let mm = |t: &str| t.trim().replace(',', ".").parse::<f32>().ok().filter(|v| (25.4..=n0te_core::format::MAX_MM).contains(v));
        let apply = match (mm(tw), mm(th)) {
            (Some(a), Some(b)) => Some(Message::PageSize(format::mm_to_pt(a), format::mm_to_pt(b))),
            _ => None,
        };
        col = col.push(
            row![
                iced::widget::text_input(tr("Breite"), tw).on_input(Message::SizeWidth).padding(8).size(14).width(Length::Fill).style(theme::field),
                text("×").size(14).color(p().muted),
                iced::widget::text_input(tr("Höhe"), th).on_input(Message::SizeHeight).padding(8).size(14).width(Length::Fill).style(theme::field),
                text("mm").size(13).color(p().muted),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
        col = col.push(ui::small_choice(tr("Übernehmen"), false).on_press_maybe(apply));
    } else {
        col = col.push(text(format!("{:.0} × {:.0} mm", format::pt_to_mm(w), format::pt_to_mm(h))).font(theme::meta_font()).size(12).color(p().muted));
    }
    col.into()
}

/// Drehen: with everything on it (Hoch/Quer only changes the format).
fn turn_sub<'a>(t: &'a Placed) -> Vec<Element<'a, Message>> {
    vec![
        ui::back_item(&theme::word("rotate"), om(Om::Sub(None))),
        named("turn-right", ui::item(Glyph::Reload, tr("Nach rechts drehen"), Some("Strg+R"), Message::TurnPages(vec![t.node.clone()], 1))),
        named("turn-left", ui::item(Glyph::Undo, tr("Nach links drehen"), None, Message::TurnPages(vec![t.node.clone()], -1))),
    ]
}

/// Verschieben: up, down, into the group above, out of its group (only the ways there are); the
/// desktop's dialog with every group as well.
fn move_sub<'a>(o: &'a Open, node: &str) -> Vec<Element<'a, Message>> {
    let mut items = vec![ui::back_item(&theme::word("move"), om(Om::Sub(None)))];
    for m in moves(&o.rows, node) {
        let (g, label, id) = match m {
            Move::Up => (Glyph::UpArrow, tr("Nach oben"), "up"),
            Move::Down => (Glyph::DownArrow, tr("Nach unten"), "down"),
            Move::Into => (Glyph::Group, tr("In die Gruppe darüber"), "into"),
            Move::Out => (Glyph::Left, tr("Aus der Gruppe heraus"), "out"),
        };
        items.push(named(id, ui::item(g, label, None, om(Om::Step(node.to_string(), m)))));
    }
    items.push(named("move-to", ui::item(Glyph::Folder, tr("In eine Gruppe …"), None, om(Om::Move(node.to_string())))));
    items
}

/// A group's menu: rename, a page or a group in it, delete; fold; move.
pub fn group_card<'a>(o: &'a Open, node: &str) -> Element<'a, Message> {
    let Some((title, collapsed, count)) = o.rows.iter().find_map(|r| match r {
        OutlineRow::Group { node: n, title, collapsed, count, .. } if n == node => Some((title.clone(), *collapsed, *count)),
        _ => None,
    }) else {
        return Space::new().into();
    };
    if o.outline.sub == Some(Sub::Move) {
        return ui::compact(move_sub(o, node));
    }
    let n = node.to_string();
    let sure = o.outline.asked.as_deref() == Some(node);
    let title = if title.trim().is_empty() { tr("Ohne Titel").to_string() } else { title };
    ui::compact(vec![
        ui::section(&trf("Gruppe · {}", &[&title])),
        ui::icon_row(vec![
            cell("rename", Glyph::Pen, &theme::word("rename"), false, false, Some(om(Om::Rename(n.clone())))),
            cell("new-page", Glyph::Page, &theme::word("new_page"), false, false, Some(om(Om::NewPageIn(n.clone())))),
            cell("new-group", Glyph::Group, tr("Untergruppe"), false, false, Some(om(Om::NewGroupIn(n.clone())))),
            cell("delete", Glyph::Trash, &if sure { tr("Wirklich löschen?").to_string() } else { theme::word("delete") }, sure, true, Some(om(Om::Delete(n.clone())))),
        ]),
        ui::divider(),
        named(
            "fold",
            ui::item(if collapsed { Glyph::DownArrow } else { Glyph::UpArrow }, if collapsed { tr("Aufklappen") } else { tr("Zuklappen") }, Some(&count.to_string()), om(Om::Fold(n.clone(), !collapsed))),
        ),
        named("move", ui::item_more(Glyph::Swap, &theme::word("move"), None, om(Om::Sub(Some(Sub::Move))))),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use n0te_core::notebook::SheetSpec;

    fn sheet(n: &str, depth: u32) -> OutlineRow {
        OutlineRow::Sheet { node: n.into(), depth, sheet_id: format!("s-{n}"), title: String::new(), spec: SheetSpec::a4(Background::Grid), left: Vec::new(), right: Vec::new() }
    }

    fn group(n: &str, depth: u32) -> OutlineRow {
        OutlineRow::Group { node: n.into(), depth, title: n.into(), collapsed: false, count: 0 }
    }

    #[test]
    fn a_page_offers_everything_but_the_last_one_stays() {
        let page = offer(false, 0, false, 3, true).unwrap();
        assert!(page.rename && page.beside && page.device && page.delete && page.paper && page.turn && page.moves && !page.to_pages);
        assert!(!offer(false, 0, false, 1, false).unwrap().delete, "the notebook's last page");
        let board = offer(true, 0, false, 2, false).unwrap();
        assert!(board.to_pages && board.moves && !board.paper && !board.turn);
        let side = offer(false, 1, false, 1, true).unwrap();
        assert!(side.delete && !side.moves && !side.rename && !side.beside && side.paper);
        assert_eq!(offer(false, 0, true, 3, true), None, "only reading");
        assert_eq!(outline_heading(2, "Einleitung"), "Seite 2 · Einleitung");
        assert_eq!(outline_heading(2, "Seite"), "Seite 2");
    }

    #[test]
    fn moves_are_the_ways_there_are_and_land_where_android_puts_them() {
        // S1, G{ A, B, H{ C } }, S2
        let rows = vec![sheet("S1", 0), group("G", 0), sheet("A", 1), sheet("B", 1), group("H", 1), sheet("C", 2), sheet("S2", 0)];
        assert_eq!(moves(&rows, "S1"), vec![Move::Down]);
        assert_eq!(moves(&rows, "S2"), vec![Move::Up, Move::Into]);
        assert_eq!(moves(&rows, "A"), vec![Move::Down, Move::Out]);
        assert_eq!(moves(&rows, "B"), vec![Move::Up, Move::Down, Move::Out]);
        assert_eq!(moves(&rows, "C"), vec![Move::Out]);
        assert_eq!(moves(&rows, "H"), vec![Move::Up, Move::Out]);
        assert_eq!(moves(&rows, "G"), vec![Move::Up, Move::Down]);
        assert!(moves(&rows, "gone").is_empty());
        // Into the group above: at its end; out: right after its group.
        assert_eq!(place(&rows, "S2", Move::Into), Some((Some("G".into()), 3)));
        assert_eq!(place(&rows, "C", Move::Out), Some((Some("G".into()), 3)));
        assert_eq!(place(&rows, "A", Move::Out), Some((None, 2)));
        assert_eq!(place(&rows, "B", Move::Up), Some((Some("G".into()), 0)));
        assert_eq!(place(&rows, "S1", Move::Out), None);
    }
}
