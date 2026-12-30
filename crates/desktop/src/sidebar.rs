//! Left sidebar of a notebook: "Gliederung · 12 Seiten" with a switch between the list and
//! page pictures, the search field, then the outline — groups fold, pages jump, the headings
//! marked on a page under it, a red ribbon on pages marked to find again (only those: "Gemerkt"),
//! a right click renames, marks or deletes — numbered like the pages; below it new pages and
//! groups, and folding every group. While there is text in the field: what the search found,
//! page by page.

use std::collections::{HashMap, HashSet};

use iced::widget::text::Span;
use iced::widget::{Column, Space, button, column, container, pin, rich_text, row, scrollable, span, stack, svg, text, text_input};
use iced::{Alignment, Color, Element, Font, Length, Padding, Point, Rectangle, Task};

use n0te_core::notebook::{Background, OutlineRow, SheetSpec};
use n0te_core::search::{HitKind, words};
use n0te_core::sheet::Heading;

use crate::app::{App, Message, Open, Screen};
use crate::library::fit;
use crate::search::{self, Search};
use crate::shelf;
use crate::i18n::{tr, trf};
use crate::{pages, pdf, split, theme, widgets};

/// The outline's width: Android's floating panel.
pub const WIDTH: f32 = 312.0;
/// Hits listed at most (a common word in a long notebook would make thousands of rows).
pub const MAX_ROWS: usize = 200;
/// Page pictures: two to a row in the pictures view, small in the list and the marked pages.
const PICTURE_W: f32 = 112.0;
const ROW_PICTURE_W: f32 = 18.0;
const MARKED_PICTURE_W: f32 = 30.0;

/// The ids of one pane's outline. Two outlines can show at once (two notebooks side by side):
/// the active pane's carry the plain ids, so focusing the search field and scrolling the list
/// reach only that one; the other pane's get an ending of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ids {
    pub other: bool,
}

impl Ids {
    pub const ACTIVE: Ids = Ids { other: false };

    fn id(self, plain: String) -> iced::widget::Id {
        iced::widget::Id::from(if self.other { format!("{plain}~other") } else { plain })
    }

    /// The search field (Ctrl+F focuses it).
    pub fn input(self) -> iced::widget::Id {
        self.id("n0te-search".into())
    }

    /// The scrolling list (outline, pictures, marked pages or results).
    pub fn list(self) -> iced::widget::Id {
        self.id("n0te-sidebar-list".into())
    }

    /// The `i`-th hit in the results.
    pub fn hit(self, i: usize) -> iced::widget::Id {
        self.id(format!("n0te-hit-{i}"))
    }

    /// A heading's row in the outline.
    pub fn heading(self, id: &str) -> iced::widget::Id {
        self.id(format!("n0te-heading-{id}"))
    }

    /// A page's or group's row (list), picture (pictures) or entry (marked pages).
    pub fn page(self, node: &str) -> iced::widget::Id {
        self.id(format!("n0te-page-{node}"))
    }

    /// One of the outline's buttons: "outline-list", "pictures", "add-page", "add-group", "fold-all".
    pub fn named(self, name: &str) -> iced::widget::Id {
        self.id(name.into())
    }
}

/// The active pane's search field.
pub fn input_id() -> iced::widget::Id {
    Ids::ACTIVE.input()
}

/// The active pane's list.
pub fn list_id() -> iced::widget::Id {
    Ids::ACTIVE.list()
}

/// The `i`-th hit in the active pane's results.
pub fn hit_id(i: usize) -> iced::widget::Id {
    Ids::ACTIVE.hit(i)
}

/// A heading's row in the active pane's outline.
pub fn heading_id(id: &str) -> iced::widget::Id {
    Ids::ACTIVE.heading(id)
}

/// A page's or group's row in the active pane's outline.
pub fn page_id(node: &str) -> iced::widget::Id {
    Ids::ACTIVE.page(node)
}

/// A row of the page menu: "rename", "mark", "beside", "delete", "fold".
pub fn menu_id(what: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-page-menu-{what}"))
}

/// The rename dialog's field.
pub fn rename_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-page-rename")
}

/// A pane's outline state: only the marked pages, the page menu, the rename dialog.
#[derive(Debug, Default)]
pub struct Outline {
    pub only_marked: bool,
    /// The menu of a page or group (node) at a window position.
    pub menu: Option<(String, Point)>,
    /// The node whose "Löschen" was clicked once.
    pub asked: Option<String>,
    /// Renaming a page or group: (node, the name typed).
    pub renaming: Option<(String, String)>,
    /// Where the list is scrolled to and how tall it shows (px): a long outline makes only the
    /// rows there (see [`Window`]).
    pub scroll: Option<(f32, f32)>,
    /// While a page or group is dragged in the list: the row it is over ("" = the end, under
    /// the list), where it goes when let go ([`drop_place`]).
    pub drop_on: Option<String>,
    /// "Verschieben …": the page or group being moved (its dialog with the places; "" = the
    /// picked pages).
    pub moving: Option<String>,
    /// Pages picked to turn, move or delete together (Strg+click, Shift+click, or a click while
    /// [`Outline::picking`]), in the order picked; the last one is where Shift+click counts from.
    pub picked: Vec<String>,
    /// "Auswählen": a click picks a page instead of showing it.
    pub picking: bool,
    /// A row dragged in the list (not the pictures or the marked pages): the gap it would land
    /// in, picked by the pointer (see [`n0te_core::outline_drop`]).
    pub gap: Option<GapDrag>,
    /// The smaller menu the page's or the group's menu shows in its place (page_menu.rs).
    pub sub: Option<crate::page_menu::Sub>,
    /// The paper's line distance while its slider is dragged (applied when let go).
    pub spacing: Option<f32>,
    /// Picking: "Drehen" clicked (right or left shown under the bar).
    pub pick_turn: bool,
}

/// The picked pages of `o`'s outline in outline order (gone ones left out).
fn picked_in_order(o: &Open) -> Vec<String> {
    o.nb.outline(true).into_iter().filter_map(|r| if let OutlineRow::Sheet { node, .. } = r { o.outline.picked.contains(&node).then_some(node) } else { None }).collect()
}

/// What `asked` holds after the first click on "Löschen" for the picked pages.
const ASKED_PICKED: &str = "\u{1}picked";

/// A row being dragged in the outline's list: where the drag started (window x: the sideways
/// move picks the depth), where the pointer is, the list's place in the window and the rows'
/// tops and bottoms in it (asked once the drag starts, again after it scrolled), where the row
/// would land now, and whether the list scrolls by itself (the pointer near its top or bottom).
#[derive(Debug, Clone, Default)]
pub struct GapDrag {
    pub start_x: f32,
    pub at: Point,
    pub list: Option<Rectangle>,
    pub rows: HashMap<String, (f32, f32)>,
    pub target: Option<n0te_core::outline_drop::Target>,
    pub scrolling: bool,
    /// Where the list was at the last step of scrolling by itself (it stops once a step
    /// didn't move it: at the top or the bottom).
    pub edge_from: Option<f32>,
}

/// One level deeper per this much sideways (px), as on the tablet.
const LEVEL_PX: f32 = 24.0;
/// Near the list's top or bottom (px) a dragged row scrolls it, this far each step.
const EDGE_PX: f32 = 36.0;
const EDGE_STEP: f32 = 14.0;

/// Outlines longer than this many rows are made only around what shows: building, laying out
/// and updating a thousand rows' widgets took most of every frame in a long notebook.
const VIRTUAL_ROWS: usize = 120;
/// Rows made above and below what shows (px), so a scroll never meets a gap.
const VIRTUAL_MARGIN: f32 = 600.0;
/// Fixed heights of the list's rows (px), so the rows not made can be counted in: a group, a
/// heading under a page; a page's row is as tall as its picture or its text ([`page_row_h`]).
const GROUP_H: f32 = 32.0;
const HEADING_H: f32 = 23.0;
const LIST_SPACING: f32 = 1.0;
/// The pictures view: a group's row, the room under a picture for its name, the spacing.
const PICTURE_GROUP_H: f32 = 28.0;
const PICTURE_LABEL_H: f32 = 22.0;
const PICTURES_SPACING: f32 = 12.0;

/// The part of a long list to make: rows ending above `top` or starting below `bottom` (px in
/// the list) stand in as empty room.
#[derive(Debug, Clone, Copy)]
struct Window {
    top: f32,
    bottom: f32,
}

impl Window {
    /// For `rows` rows scrolled as `scroll` says (None: everything, a short list).
    fn of(rows: usize, scroll: Option<(f32, f32)>) -> Option<Window> {
        if rows <= VIRTUAL_ROWS {
            return None;
        }
        let (y, h) = scroll.unwrap_or((0.0, 1000.0));
        Some(Window { top: y - VIRTUAL_MARGIN, bottom: y + h.max(400.0) + VIRTUAL_MARGIN })
    }
}

/// Builds a column row by row, making only the rows a [`Window`] shows; the others are empty
/// room of the same height (so the list scrolls as if they were there). (When the rows made
/// change as the list scrolls, a row's widget state may pass to another: a drag under way
/// doesn't rely on it, see `Msg::Drag`.)
struct Rows<'a> {
    list: Column<'a, Message>,
    window: Option<Window>,
    spacing: f32,
    /// Where the next row starts (px in the list) and the room skipped since the last row made.
    y: f32,
    skipped: f32,
}

impl<'a> Rows<'a> {
    fn new(spacing: f32, window: Option<Window>) -> Self {
        Rows { list: column![].spacing(spacing), window, spacing, y: 0.0, skipped: 0.0 }
    }

    /// A row `h` tall: made by `make` when it shows.
    fn push(&mut self, h: f32, make: impl FnOnce() -> Element<'a, Message>) {
        let shows = self.window.is_none_or(|w| self.y + h >= w.top && self.y <= w.bottom);
        if shows {
            self.flush();
            let list = std::mem::replace(&mut self.list, column![]);
            self.list = list.push(make());
        } else {
            self.skipped += h + self.spacing;
        }
        self.y += h + self.spacing;
    }

    fn flush(&mut self) {
        if self.skipped > 0.0 {
            let list = std::mem::replace(&mut self.list, column![]);
            self.list = list.push(Space::new().height(self.skipped - self.spacing));
            self.skipped = 0.0;
        }
    }

    fn finish(mut self) -> Column<'a, Message> {
        self.flush();
        self.list
    }
}

/// How tall a page's row in the list is: its small picture or its text, whichever is taller.
fn page_row_h(pages: &pages::Pages, index: Option<usize>) -> f32 {
    8.0 + index.map_or(0.0, |i| pages::thumb_height(pages, i, ROW_PICTURE_W)).max(17.0)
}

/// The rows of the list before the page `sheet` (its top, px in the list), for scrolling there
/// in a long outline whose row may not be made.
fn list_offset(o: &Open, headings: &HashMap<String, Vec<Heading>>, sheet: &str) -> Option<f32> {
    let index: HashMap<&str, usize> = o.pages.pages.iter().enumerate().map(|(i, p)| (p.placed.sheet_id.as_str(), i)).collect();
    let mut y = 0.0;
    for r in &o.rows {
        match r {
            OutlineRow::Group { .. } => y += GROUP_H + LIST_SPACING,
            OutlineRow::Sheet { sheet_id, title, .. } => {
                if sheet_id == sheet {
                    return Some(y);
                }
                y += page_row_h(&o.pages, index.get(sheet_id.as_str()).copied()) + LIST_SPACING;
                let heads = headings.get(sheet_id).map(Vec::len).unwrap_or(0);
                let named = title.trim().is_empty() && headings.get(sheet_id).is_some_and(|h| h.iter().any(|h| !h.text.trim().is_empty()));
                y += (heads - usize::from(named)) as f32 * (HEADING_H + LIST_SPACING);
            }
        }
    }
    None
}

/// Like [`list_offset`] for the pictures view (two to a row).
fn pictures_offset(o: &Open, sheet: &str) -> Option<f32> {
    let index: HashMap<&str, usize> = o.pages.pages.iter().enumerate().map(|(i, p)| (p.placed.sheet_id.as_str(), i)).collect();
    let mut y = 0.0;
    let mut pair: Vec<f32> = Vec::new();
    for r in &o.rows {
        match r {
            OutlineRow::Group { .. } => {
                if !pair.is_empty() {
                    y += pair.iter().copied().fold(0.0, f32::max) + PICTURES_SPACING;
                    pair.clear();
                }
                y += PICTURE_GROUP_H + PICTURES_SPACING;
            }
            OutlineRow::Sheet { sheet_id, .. } => {
                let Some(&i) = index.get(sheet_id.as_str()) else { continue };
                if sheet_id == sheet {
                    return Some(y);
                }
                pair.push(picture_h(&o.pages, i));
                if pair.len() == 2 {
                    y += pair.iter().copied().fold(0.0, f32::max) + PICTURES_SPACING;
                    pair.clear();
                }
            }
        }
    }
    None
}

/// How tall a page's picture with its name is in the pictures view.
fn picture_h(pages: &pages::Pages, index: usize) -> f32 {
    6.0 + pages::thumb_height(pages, index, PICTURE_W) + 5.0 + PICTURE_LABEL_H
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// Page pictures (else the list); kept in the settings.
    Pictures(bool),
    OnlyMarked(bool),
    Menu(String, Point),
    CloseMenu,
    Rename(String),
    RenameText(String),
    RenameDone,
    CloseRename,
    Mark(String, bool),
    /// The page opens beside (in the other pane when there are two).
    Beside(String),
    /// A page or group (node, sheet — empty for a group —, name) dragged in the outline:
    /// dropped on a row of the list it moves there ([`drop_place`]); a page dropped on the other
    /// pane or the right of the window opens there.
    Drag(String, String, String, widgets::Drag),
    /// The dragged row came over a row of the list (its node; "" = the end) / left it.
    DropOver(String),
    DropLeft(String),
    /// "Verschieben …" (the places to pick from), a place picked (the group, None = the main
    /// column), one place up or down among its neighbours, closed.
    Move(String),
    MoveTo(String, Option<String>),
    Shift(String, i32),
    CloseMove,
    /// The first click asks, the second deletes (undoable).
    Delete(String),
    /// The page's or the group's menu: a smaller menu in its place (None: back).
    Sub(Option<crate::page_menu::Sub>),
    /// "Verschieben" in the menu: one step that way.
    Step(String, crate::page_menu::Move),
    /// The paper's line distance dragged in the page's menu / let go.
    Spacing(f32),
    SpacingDone,
    /// A group's menu: a page / a group at its end.
    NewPageIn(String),
    NewGroupIn(String),
    /// Picking: "Drehen" shows right and left (or hides them).
    PickTurn(bool),
    Undo,
    /// Fold or unfold one group (from its menu).
    Fold(String, bool),
    /// "+ Seite" after the page in view (its paper and size), "+ Gruppe" (named right away).
    AddPage,
    AddGroup,
    /// Every group shown: folded (true) or open.
    FoldAll(bool),
    /// The list scrolled: to (y, px), showing (height, px).
    Scrolled(f32, f32),
    /// A page's row clicked (node, sheet): shows it; with Strg (or while picking) picks it,
    /// with Shift picks the pages from the last one picked to it.
    Click(String, String),
    /// "Auswählen" on / off (off lets go of what is picked).
    Picking(bool),
    /// Every page picked (or none, when all are).
    PickAll,
    /// The picked pages turned (quarter turns, −1 back), moved (the places), deleted (asks first).
    TurnPicked(i32),
    MovePicked,
    DeletePicked,
    /// While a row is dragged: the list's place in the window and its rows' tops and bottoms
    /// (from the list's top); a step of scrolling by itself near an edge.
    RowsAt(Rectangle, Vec<(String, f32, f32)>),
    EdgeScroll,
}

fn om(m: Msg) -> Message {
    Message::Outline(m)
}

/// The outline's panel (Android's Sidebar, floating over the pages): the bar's surface, rounded.
fn panel_style(t: &iced::Theme) -> container::Style {
    crate::ui::bar_style(20.0)(t)
}

/// A pane's outline (`ids`: whether it is the active pane's, see [`Ids`]): "Gliederung", the
/// notebook's title and how many pages, list or pictures, the search, all or only the marked
/// pages, the rows; a page or a group more at the bottom.
pub fn view<'a>(app: &'a App, o: &'a Open, current: u32, ids: Ids) -> Element<'a, Message> {
    use crate::ui::{self, Glyph};
    let search = &o.search;
    let pictures = app.settings.outline_pictures;
    // List or pictures, as one switch.
    let view_pick = |g: Glyph, on: bool, id: &'static str| {
        let label = if id == "pictures" { tr("Als Seitenbilder") } else { tr("Als Liste") };
        let b = button(container(ui::glyph(g, if on { theme::p().text } else { theme::p().muted }, 17.0)).center_x(36).center_y(30)).padding(0).width(36).height(30).on_press(om(Msg::Pictures(id == "pictures"))).style(move |_, status| button::Style {
            background: if on { Some(theme::p().surface_2.into()) } else if matches!(status, button::Status::Hovered) { Some(theme::alpha(theme::p().text, 0.06).into()) } else { None },
            border: iced::Border { radius: 8.0.into(), ..Default::default() },
            ..Default::default()
        });
        widgets::tip(container(b).id(ids.named(id)), label)
    };
    let pick = container(row![view_pick(Glyph::List, !pictures, "outline-list"), view_pick(Glyph::Grid, pictures, "pictures")]).padding(2).style(|_| container::Style {
        background: Some(theme::p().chrome.into()),
        border: iced::Border { color: theme::p().border, width: 1.0, radius: 10.0.into() },
        ..Default::default()
    });
    let n = o.pages.total_pages;
    let groups = o.rows.iter().filter(|r| matches!(r, OutlineRow::Group { .. })).count();
    let mut counts = vec![if n == 1 { trf("{} Seite", &[&n]) } else { trf("{} Seiten", &[&n]) }];
    if groups > 0 {
        counts.push(if groups == 1 { tr("1 Gruppe").to_string() } else { trf("{} Gruppen", &[&groups]) });
    }
    if !o.marked.is_empty() {
        counts.push(trf("{} gemerkt", &[&o.marked.len()]));
    }
    let title = o.nb.title();
    let title = if title.trim().is_empty() { tr("Ohne Titel").to_string() } else { title };
    let mut head = row![column![theme::caption(tr("Gliederung")), text(fit(&title, 24)).size(17).font(theme::SANS_BOLD).color(theme::p().text).wrapping(text::Wrapping::None), text(counts.join(" · ")).size(11.5).color(theme::p().muted).wrapping(text::Wrapping::None)].spacing(1).width(Length::Fill)].align_y(Alignment::Center);
    // The bar's ⚙ taken out of it (Leiste anpassen): here instead.
    if !crate::bar::has_settings(app) {
        head = head.push(widgets::tip(container(ui::tool(Glyph::Settings, false, true).on_press(Message::ShowSettings(true))).id(ids.named("settings")), tr("Einstellungen (Strg ,)")));
    }
    let head = head.push(pick);
    let mut body = column![
        container(head).padding(Padding { top: 4.0, right: 10.0, bottom: 8.0, left: 16.0 }),
        container(field(&search.query, ids)).padding([4, 12]),
    ];
    let pad = Padding { top: 6.0, right: 8.0, bottom: 10.0, left: 8.0 };
    if search.active() {
        body = body.push(scrollable(results(search, ids).padding(pad)).id(ids.list()).style(theme::scroll_dark).height(Length::Fill));
        return container(body).padding([10, 0]).width(WIDTH).height(Length::Fill).style(panel_style).into();
    }
    let marked: Vec<&String> = o.marked.iter().filter(|m| o.pages.pages.iter().any(|p| p.placed.node == **m)).collect();
    let only = o.outline.only_marked && !o.marked.is_empty();
    if !o.marked.is_empty() {
        body = body.push(
            container(row![ui::small_choice(tr("Alle"), !only).on_press(om(Msg::OnlyMarked(false))), ui::small_choice(&trf("Gemerkt · {}", &[&o.marked.len()]), only).on_press(om(Msg::OnlyMarked(true)))].spacing(6))
                .padding([4, 12]),
        );
    }
    let list: Element<'a, Message> = if only {
        marked_pages(o, &app.headings, &marked, current, dragging(app, o), ids).padding(pad).into()
    } else if pictures {
        pictures_view(o, &app.headings, current, dragging(app, o), ids).padding(pad).into()
    } else {
        outline(app, o, current, ids).padding(pad).into()
    };
    // Where a dragged row would land: a line in the gap, indented as deep as it goes. (Always a
    // layer over the rows, so the rows keep their state, the drag's too, when it comes and goes.)
    let line: Element<'a, Message> = match o.outline.gap.as_ref().and_then(|g| g.target.as_ref()).filter(|_| !only && !pictures && dragging(app, o)) {
        Some(n0te_core::outline_drop::Target::Gap { depth, line_y, .. }) => {
            let x = pad.left + 10.0 + *depth as f32 * 14.0;
            pin(container(drop_line()).width(Length::Fixed((WIDTH - x - pad.right - 8.0).max(40.0)))).x(x).y((line_y - 1.5).max(0.0)).into()
        }
        _ => Space::new().into(),
    };
    let list: Element<'a, Message> = stack![list, line].into();
    body = body.push(scrollable(list).id(ids.list()).on_scroll(|v| om(Msg::Scrolled(v.absolute_offset().y, v.bounds().height))).style(theme::scroll_dark).height(Length::Fill));
    if !app.read_only_nb(&o.id) {
        if dragging(app, o) && !only {
            body = body.push(end_drop(o));
        }
        body = body.push(if o.outline.picking || !o.outline.picked.is_empty() { pick_bar(o, ids) } else { footer(o, ids) });
    }
    container(body).padding([10, 0]).width(WIDTH).height(Length::Fill).style(panel_style).into()
}

/// A footer button: icon and word, framed (Android's FootBtn).
fn foot_btn<'a>(g: crate::ui::Glyph, label: &str, m: Msg, danger: bool, id: iced::widget::Id) -> Element<'a, Message> {
    let color = if danger { theme::p().accent } else { theme::p().text };
    let b = button(row![crate::ui::glyph(g, color, 15.0), text(label.to_string()).size(12.5).color(color)].spacing(6).align_y(Alignment::Center)).padding([7, 10]).on_press(om(m)).style(move |_, status| button::Style {
        background: matches!(status, button::Status::Hovered | button::Status::Pressed).then(|| theme::alpha(theme::p().text, 0.06).into()),
        border: iced::Border { color: if danger { theme::p().accent } else { theme::p().border }, width: 1.0, radius: 10.0.into() },
        ..Default::default()
    });
    container(b).id(id).into()
}

/// The outline picking pages (Strg+click, Shift+click or "Auswählen"): how many, all or none,
/// turn them (right or left under the bar), move them, delete them, done. Each is one step of
/// the undo timeline. 0.53.0: one wording, a word with every glyph.
fn pick_bar(o: &Open, ids: Ids) -> Element<'_, Message> {
    use crate::ui::Glyph;
    let n = o.outline.picked.len();
    let pages = o.rows.iter().filter(|r| matches!(r, OutlineRow::Sheet { .. })).count();
    let said = match n {
        0 => tr("Seiten anklicken zum Auswählen").to_string(),
        1 => tr("1 Seite ausgewählt").to_string(),
        n => trf("{} Seiten ausgewählt", &[&n]),
    };
    let mut r = row![foot_btn(Glyph::Check, if n == pages { tr("Keine") } else { tr("Alle") }, Msg::PickAll, false, ids.named("pick-all"))].spacing(6);
    let turning = n > 0 && o.outline.pick_turn;
    if n > 0 {
        let sure = o.outline.asked.as_deref() == Some(ASKED_PICKED);
        r = r.push(foot_btn(Glyph::Reload, &theme::word("rotate"), Msg::PickTurn(!turning), false, ids.named("pick-turn")));
        r = r.push(foot_btn(Glyph::Swap, &theme::word("move"), Msg::MovePicked, false, ids.named("pick-move")));
        r = r.push(foot_btn(Glyph::Trash, &if sure { tr("Wirklich löschen?").to_string() } else { theme::word("delete") }, Msg::DeletePicked, true, ids.named("pick-delete")));
    }
    r = r.push(foot_btn(Glyph::Close, &theme::word("done"), Msg::Picking(false), false, ids.named("pick-done")));
    let mut col = column![
        container(container(Space::new()).height(1).width(Length::Fill).style(theme::hairline)).padding([0, 12]),
        container(text(said).size(11.5).color(theme::p().muted)).padding(Padding { top: 8.0, right: 10.0, bottom: 0.0, left: 16.0 }),
        container(r.wrap().vertical_spacing(6)).padding(Padding { top: 6.0, right: 10.0, bottom: 0.0, left: 12.0 }),
    ];
    // "Drehen": which way, in words.
    if turning {
        let ways = row![
            foot_btn(Glyph::Reload, tr("Nach rechts drehen"), Msg::TurnPicked(1), false, ids.named("pick-turn-right")),
            foot_btn(Glyph::Undo, tr("Nach links drehen"), Msg::TurnPicked(-1), false, ids.named("pick-turn-left")),
        ]
        .spacing(6);
        col = col.push(container(ways.wrap().vertical_spacing(6)).padding(Padding { top: 6.0, right: 10.0, bottom: 0.0, left: 12.0 }));
    }
    col.into()
}

/// A page or a group more; every group folded or open (FootBtn: icon and word, framed).
fn footer(o: &Open, ids: Ids) -> Element<'_, Message> {
    use crate::ui::{self, Glyph};
    let foot = |g: Glyph, label: &str, m: Msg, id: &'static str| {
        let b = button(row![ui::glyph(g, theme::p().text, 15.0), text(label.to_string()).size(12.5).color(theme::p().text)].spacing(6).align_y(Alignment::Center)).padding([7, 10]).on_press(om(m)).style(|_, status| button::Style {
            background: matches!(status, button::Status::Hovered | button::Status::Pressed).then(|| theme::alpha(theme::p().text, 0.06).into()),
            border: iced::Border { color: theme::p().border, width: 1.0, radius: 10.0.into() },
            ..Default::default()
        });
        container(b).id(ids.named(id))
    };
    let mut r = row![foot(Glyph::Plus, tr("Seite"), Msg::AddPage, "add-page"), foot(Glyph::Group, tr("Gruppe"), Msg::AddGroup, "add-group"), foot(Glyph::Check, tr("Auswählen"), Msg::Picking(true), "picking"), Space::new().width(Length::Fill)].spacing(6).align_y(Alignment::Center);
    let groups: Vec<bool> = o.rows.iter().filter_map(|r| if let OutlineRow::Group { collapsed, .. } = r { Some(*collapsed) } else { None }).collect();
    if !groups.is_empty() {
        let open = groups.iter().any(|c| !c);
        r = r.push(foot(if open { Glyph::UpArrow } else { Glyph::DownArrow }, if open { tr("Zuklappen") } else { tr("Aufklappen") }, Msg::FoldAll(open), "fold-all"));
    }
    // A design with wider lettering: the last button goes onto a line of its own, not cut off.
    use n0te_core::look::Font as Face;
    let r: Element<'_, _> = if matches!(theme::look().fonts.label, Face::Grotesk | Face::Mono | Face::Serif) { r.into() } else { r.wrap().vertical_spacing(6).into() };
    column![container(container(Space::new()).height(1).width(Length::Fill).style(theme::hairline)).padding([0, 12]), container(r).padding(Padding { top: 8.0, right: 10.0, bottom: 0.0, left: 12.0 })].into()
}

/// While a row is dragged: under the list, "Ans Ende" takes it to the end of the main column.
fn end_drop(o: &Open) -> Element<'_, Message> {
    let over = o.outline.drop_on.as_deref() == Some("");
    let label = container(text(tr("Ans Ende")).size(12.5).color(if over { theme::p().accent } else { theme::p().muted })).center_x(Length::Fill).padding([9, 10]).style(move |_| container::Style {
        background: over.then(|| theme::alpha(theme::p().accent, 0.18).into()),
        border: iced::Border { color: if over { theme::p().accent } else { theme::p().border }, width: 1.0, radius: 10.0.into() },
        ..Default::default()
    });
    container(widgets::pointer(label).drop_target(true, om(Msg::DropOver(String::new())), om(Msg::DropLeft(String::new())))).padding([4, 12]).into()
}

/// What a page is called in the outline: its title, else its first heading, else a text
/// page's first line, else what it is.
pub fn page_name(title: &str, spec: &SheetSpec, first_heading: Option<&str>, first_line: Option<&str>) -> String {
    if !title.trim().is_empty() {
        return title.to_string();
    }
    if let Some(h) = first_heading.map(str::trim).filter(|h| !h.is_empty()) {
        return h.to_string();
    }
    if spec.background == Background::Text
        && let Some(l) = first_line.map(str::trim).filter(|l| !l.is_empty())
    {
        return l.to_string();
    }
    match spec.pdf {
        Some((_, page)) => trf("PDF-Seite {}", &[&(page + 1)]),
        None if spec.is_board() => "Board".into(),
        // A live web page: its host.
        None if spec.is_web() => trf("Webseite · {}", &[&n0te_core::webpage::title(spec.web.as_deref().unwrap_or_default())]),
        None if spec.background == Background::Text => tr("Textseite").into(),
        None => tr("Seite").into(),
    }
}

/// A page's name as the outline shows it (title, heading, a text page's first line, kind).
pub(crate) fn name_of(o: &Open, headings: &HashMap<String, Vec<Heading>>, title: &str, sheet_id: &str, spec: &SheetSpec) -> String {
    let heads: &[Heading] = headings.get(sheet_id).map(Vec::as_slice).unwrap_or(&[]);
    let first = heads.iter().find(|h| !h.text.trim().is_empty()).map(|h| h.text.as_str());
    let line = if title.trim().is_empty() && first.is_none() && spec.background == Background::Text { o.pages.first_line(sheet_id) } else { None };
    page_name(title, spec, first, line.as_deref())
}

/// The search field: a loupe, the query, × to empty it (Escape does too).
fn field(query: &str, ids: Ids) -> Element<'_, Message> {
    let input = text_input(tr("Suchen …"), query)
        .id(ids.input())
        .on_input(Message::SearchQuery)
        .on_submit(Message::SearchSubmit)
        .padding(Padding { top: 9.0, bottom: 9.0, left: 36.0, right: 28.0 })
        .size(14)
        .style(theme::field);
    let mut layers = stack![
        widgets::on_escape(input, Message::SearchClear),
        container(crate::ui::glyph(crate::ui::Glyph::Search, theme::p().muted, 18.0)).padding(Padding { left: 10.0, ..Padding::ZERO }).center_y(Length::Fill),
    ]
    .width(Length::Fill);
    if !query.is_empty() {
        let clear = widgets::tip(button(text("×").size(14).line_height(1.0)).padding([2, 7]).on_press(Message::SearchClear).style(theme::ghost), tr("Suche leeren (Esc)"));
        layers = layers.push(container(clear).padding(Padding { right: 4.0, ..Padding::ZERO }).align_right(Length::Fill).center_y(Length::Fill));
    }
    layers.into()
}


/// A page's row or picture: its right-click menu, and dragged onto the other pane (or the right
/// of the window) it opens there.
fn page_row<'a>(content: impl Into<Element<'a, Message>>, node: &str, sheet: &str, name: &str, drop: Drop, ids: Ids) -> Element<'a, Message> {
    let (n, sheet, name) = (node.to_string(), sheet.to_string(), name.to_string());
    let (menu, dragged) = (n.clone(), n.clone());
    let content: Element<'a, Message> = if drop.over { stack![content.into(), drop_line()].into() } else { content.into() };
    let p = widgets::pointer(content)
        .on_right(move |at| om(Msg::Menu(menu.clone(), at)))
        .on_drag(move |d| om(Msg::Drag(dragged.clone(), sheet.clone(), name.clone(), d)))
        .drop_target(drop.active, om(Msg::DropOver(n.clone())), om(Msg::DropLeft(n.clone())));
    container(p).id(ids.page(node)).into()
}

/// A group's row: its menu, dragged it moves (with what it holds), a row dropped on it goes in.
fn group_row<'a>(content: impl Into<Element<'a, Message>>, node: &str, title: &str, drop: Drop, ids: Ids) -> Element<'a, Message> {
    let (n, title) = (node.to_string(), title.to_string());
    let (menu, dragged) = (n.clone(), n.clone());
    let p = widgets::pointer(content)
        .on_right(move |at| om(Msg::Menu(menu.clone(), at)))
        .on_drag(move |d| om(Msg::Drag(dragged.clone(), String::new(), title.clone(), d)))
        .drop_target(drop.active, om(Msg::DropOver(n.clone())), om(Msg::DropLeft(n.clone())));
    container(p).id(ids.page(node)).into()
}

/// Whether a row takes a dragged row now (`active`), and whether it is over it (`over`).
#[derive(Debug, Clone, Copy, Default)]
struct Drop {
    active: bool,
    over: bool,
}

impl Drop {
    fn of(dragging: bool, o: &Open, node: &str) -> Drop {
        Drop { active: dragging, over: dragging && o.outline.drop_on.as_deref() == Some(node) }
    }
}

/// Whether a row of `o`'s outline is being dragged.
fn dragging(app: &App, o: &Open) -> bool {
    matches!(&app.screen, Screen::Notebook(s) if s.drag.as_ref().is_some_and(|d| d.from == o.key))
}

/// The accent line over a page row a dragged row would go before.
fn drop_line<'a>() -> Element<'a, Message> {
    container(Space::new()).width(Length::Fill).height(3).style(|_| container::Style { background: Some(theme::p().accent.into()), border: iced::Border { radius: 2.0.into(), ..Default::default() }, ..Default::default() }).into()
}

/// The row style of a group a dragged row would go into.
fn drop_into(t: &iced::Theme, s: button::Status) -> button::Style {
    let base = theme::row(false)(t, s);
    button::Style { background: Some(theme::alpha(theme::p().accent, 0.22).into()), border: iced::Border { color: theme::p().accent, width: 1.5, radius: 8.0.into() }, ..base }
}

/// The node and depth of every row of a whole outline (`Notebook::outline(true)`).
pub(crate) fn tree_rows(rows: &[OutlineRow]) -> Vec<(&str, u32, bool)> {
    rows.iter()
        .map(|r| match r {
            OutlineRow::Group { node, depth, .. } => (node.as_str(), *depth, true),
            OutlineRow::Sheet { node, depth, .. } => (node.as_str(), *depth, false),
        })
        .collect()
}

/// The group row `i` lies in (None: the main column).
pub(crate) fn parent_at<'r>(t: &[(&'r str, u32, bool)], i: usize) -> Option<&'r str> {
    let d = t[i].1;
    (0..i).rev().find(|&k| t[k].1 < d && t[k].2).map(|k| t[k].0)
}

/// The rows directly in `parent` (None: the main column), in order.
pub(crate) fn children<'r>(t: &[(&'r str, u32, bool)], parent: Option<&str>) -> Vec<&'r str> {
    match parent {
        None => t.iter().filter(|r| r.1 == 0).map(|r| r.0).collect(),
        Some(p) => {
            let Some(i) = t.iter().position(|r| r.0 == p) else { return Vec::new() };
            let d = t[i].1;
            t[i + 1..].iter().take_while(|r| r.1 > d).filter(|r| r.1 == d + 1).map(|r| r.0).collect()
        }
    }
}

/// Whether `inner` is `outer` or lies in it.
fn within(t: &[(&str, u32, bool)], inner: &str, outer: &str) -> bool {
    let Some(i) = t.iter().position(|r| r.0 == outer) else { return false };
    inner == outer || t[i + 1..].iter().take_while(|r| r.1 > t[i].1).any(|r| r.0 == inner)
}

/// Where `node` goes when dropped on the row `target` of the whole outline `rows`: on a group
/// into it (at its end), on a page just before that page (in its group), on "" at the end of
/// the main column. (group, index among its rows without `node`), the core's move; None when it
/// can't go there (onto itself, a group into itself or what it holds).
pub fn drop_place(rows: &[OutlineRow], node: &str, target: &str) -> Option<(Option<String>, usize)> {
    let t = tree_rows(rows);
    t.iter().position(|r| r.0 == node)?;
    if target.is_empty() {
        return Some((None, children(&t, None).iter().filter(|c| **c != node).count()));
    }
    let ti = t.iter().position(|r| r.0 == target)?;
    if within(&t, target, node) {
        return None;
    }
    if t[ti].2 {
        return Some((Some(target.to_string()), children(&t, Some(target)).iter().filter(|c| **c != node).count()));
    }
    let parent = parent_at(&t, ti);
    let index = children(&t, parent).iter().filter(|c| **c != node).position(|c| *c == target)?;
    Some((parent.map(str::to_string), index))
}

/// `node` one place up (`by` -1) or down (+1) among the rows of its group; None at the end.
pub fn shifted(rows: &[OutlineRow], node: &str, by: i32) -> Option<(Option<String>, usize)> {
    let t = tree_rows(rows);
    let i = t.iter().position(|r| r.0 == node)?;
    let parent = parent_at(&t, i);
    let kids = children(&t, parent);
    let at = kids.iter().position(|c| *c == node)? as i32 + by;
    (0..kids.len() as i32).contains(&at).then(|| (parent.map(str::to_string), at as usize))
}

/// The groups a node can go into (not itself, nor what it holds): (node, depth, title).
pub fn move_targets(rows: &[OutlineRow], node: &str) -> Vec<(String, u32, String)> {
    let t = tree_rows(rows);
    rows.iter()
        .filter_map(|r| match r {
            OutlineRow::Group { node: g, depth, title, .. } if !within(&t, g, node) => Some((g.clone(), *depth, if title.trim().is_empty() { tr("Gruppe").to_string() } else { title.clone() })),
            _ => None,
        })
        .collect()
}

fn outline<'a>(app: &'a App, o: &'a Open, current: u32, ids: Ids) -> Column<'a, Message> {
    let (rows, pages, headings) = (&o.rows, &o.pages, &app.headings);
    let numbers: HashMap<&str, u32> = pages.pages.iter().filter(|p| p.placed.side == 0).map(|p| (p.placed.node.as_str(), p.placed.number)).collect();
    // Where each sheet is laid out (looking it up row by row went through every page each time).
    let index: HashMap<&str, usize> = pages.pages.iter().enumerate().map(|(i, p)| (p.placed.sheet_id.as_str(), i)).collect();
    let marked: HashSet<&str> = o.marked.iter().map(String::as_str).collect();
    let lines = rows.len() + rows.iter().map(|r| if let OutlineRow::Sheet { sheet_id, .. } = r { headings.get(sheet_id).map_or(0, Vec::len) } else { 0 }).sum::<usize>();
    // Scrolled past the list's padding: the window counts from the first row.
    let mut list = Rows::new(LIST_SPACING, Window::of(lines, o.outline.scroll.map(|(y, h)| (y - 6.0, h))));
    let moving = dragging(app, o);
    for r in rows {
        match r {
            OutlineRow::Group { node, depth, title, collapsed, count } => list.push(GROUP_H, || {
                let drop = Drop::of(moving, o, node);
                let content = row![
                    text(if *collapsed { "▸" } else { "▾" }).font(theme::SANS_BOLD).size(12).color(theme::p().accent).width(18),
                    text(fit(if title.trim().is_empty() { tr("Gruppe") } else { title }, 24)).font(theme::SANS_MEDIUM).size(13.5).wrapping(text::Wrapping::None),
                    Space::new().width(Length::Fill),
                    text(count.to_string()).font(theme::meta_font()).size(11).color(theme::p().muted),
                ]
                .align_y(Alignment::Center);
                let b = button(content)
                    .on_press(Message::Fold(node.clone()))
                    .padding(Padding { top: 7.0, bottom: 7.0, left: 10.0 + *depth as f32 * 14.0, right: 10.0 })
                    .width(Length::Fill)
                    .height(GROUP_H)
                    .style(move |t, st| if drop.over { drop_into(t, st) } else { theme::row(false)(t, st) });
                group_row(b, node, title, drop, ids)
            }),
            OutlineRow::Sheet { node, depth, sheet_id, title, spec, left, right } => {
                let n = numbers.get(node.as_str()).copied().unwrap_or(0);
                let heads: &[Heading] = headings.get(sheet_id).map(Vec::as_slice).unwrap_or(&[]);
                // Untitled: the first heading names the page (and isn't listed again under it).
                let named_by = (title.trim().is_empty()).then(|| heads.iter().position(|h| !h.text.trim().is_empty())).flatten();
                let at = index.get(sheet_id.as_str()).copied();
                let indent = 10.0 + *depth as f32 * 14.0;
                list.push(page_row_h(pages, at), || {
                let name = name_of(o, headings, title, sheet_id, spec);
                let sides = format!("{}{}", if left.is_empty() { String::new() } else { format!("‹{} ", left.len()) }, if right.is_empty() { String::new() } else { format!("{}›", right.len()) });
                let picture: Element<'a, Message> = match at {
                    Some(i) => pages::thumb(pages, i, ROW_PICTURE_W, false).into(),
                    None => Space::new().width(ROW_PICTURE_W).into(),
                };
                let mut content = row![
                    text(format!("{n:02}")).font(theme::meta_font()).size(11.5).color(if n == current { theme::p().accent } else { theme::p().muted }).width(28),
                    picture,
                    Space::new().width(8),
                    text(fit(&name, 20)).font(theme::SANS).size(13).wrapping(text::Wrapping::None),
                    Space::new().width(Length::Fill),
                ]
                .align_y(Alignment::Center);
                if marked.contains(node.as_str()) {
                    content = content.push(shelf::icon(shelf::RIBBON, 12.0, theme::p().accent));
                    content = content.push(Space::new().width(4));
                }
                content = content.push(text(sides).font(theme::meta_font()).size(11).color(theme::p().accent));
                content = content.push(Space::new().width(6));
                // Only a page that differs from the usual A4 says its format ("A4 quer", "A5 hoch").
                content = content.push(text(format_tag(spec)).font(theme::meta_font()).size(11).color(theme::p().muted));
                let picked = o.outline.picked.contains(node);
                if picked || o.outline.picking {
                    content = content.push(Space::new().width(6));
                    content = content.push(text(if picked { "☑" } else { "☐" }).size(14).color(if picked { theme::p().accent } else { theme::p().muted }));
                }
                let b = button(content)
                    .on_press(om(Msg::Click(node.clone(), sheet_id.clone())))
                    .padding(Padding { top: 4.0, bottom: 4.0, left: indent, right: 10.0 })
                    .width(Length::Fill)
                    .height(page_row_h(pages, at))
                    .style(theme::row(n == current || picked));
                page_row(b, node, sheet_id, &name, Drop::of(moving, o, node), ids)
                });
                // The page's headings, under its name: a click shows the heading on the page.
                for (_, h) in heads.iter().enumerate().filter(|(i, _)| Some(*i) != named_by) {
                    list.push(HEADING_H, || {
                        let label = if h.text.trim().is_empty() { tr("Überschrift") } else { h.text.trim() };
                        let content = row![
                            text("—").size(11).color(theme::p().muted).width(16),
                            text(fit(label, 24)).size(12).color(theme::alpha(theme::p().text, 0.78)).wrapping(text::Wrapping::None),
                        ]
                        .align_y(Alignment::Center);
                        container(
                            button(content)
                                .on_press(Message::Reveal(sheet_id.clone(), [h.x0, h.y0, h.x1, h.y1]))
                                .padding(Padding { top: 3.0, bottom: 4.0, left: indent + 46.0, right: 10.0 })
                                .width(Length::Fill)
                                .height(HEADING_H)
                                .style(theme::row(false)),
                        )
                        .id(ids.heading(&h.id))
                        .into()
                    });
                }
            }
        }
    }
    list.finish()
}

/// The outline as page pictures, two to a row, "01 Name" under each; groups as headings
/// across that fold; the page in view outlined in the accent, marked ones with a ribbon.
fn pictures_view<'a>(o: &'a Open, headings: &HashMap<String, Vec<Heading>>, current: u32, moving: bool, ids: Ids) -> Column<'a, Message> {
    let marked: HashSet<&str> = o.marked.iter().map(String::as_str).collect();
    let index: HashMap<&str, usize> = o.pages.pages.iter().enumerate().map(|(i, p)| (p.placed.sheet_id.as_str(), i)).collect();
    let mut list = Rows::new(PICTURES_SPACING, Window::of(o.rows.len(), o.outline.scroll.map(|(y, h)| (y - 6.0, h))));
    // The pair of pictures being filled: (sheet's row, index), made when the pair is complete.
    let mut pair: Vec<(&'a OutlineRow, usize)> = Vec::new();
    let flush = |list: &mut Rows<'a>, pair: &mut Vec<(&'a OutlineRow, usize)>| {
        if pair.is_empty() {
            return;
        }
        let h = pair.iter().map(|(_, i)| picture_h(&o.pages, *i)).fold(0.0, f32::max);
        let items = std::mem::take(pair);
        list.push(h, || {
            let cells: Vec<Element<'a, Message>> = items
                .into_iter()
                .filter_map(|(r, i)| {
                    let OutlineRow::Sheet { node, sheet_id, title, spec, .. } = r else { return None };
                    let n = o.pages.pages[i].placed.number;
                    let mut picture = stack![pages::thumb(&o.pages, i, PICTURE_W, n == current)];
                    if marked.contains(node.as_str()) {
                        picture = picture.push(container(shelf::icon(shelf::RIBBON, 16.0, theme::p().accent)).padding(Padding { top: 3.0, right: 4.0, ..Padding::ZERO }).align_right(Length::Fill));
                    }
                    let name = name_of(o, headings, title, sheet_id, spec);
                    let label = row![
                        text(format!("{n:02}")).font(theme::meta_font()).size(11).color(if n == current { theme::p().accent } else { theme::p().muted }),
                        text(fit(&name, 14)).size(12).color(theme::p().text).wrapping(text::Wrapping::None),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .height(PICTURE_LABEL_H);
                    let picked = o.outline.picked.contains(node);
                    let b = button(column![picture, label].spacing(5)).on_press(om(Msg::Click(node.clone(), sheet_id.clone()))).padding(3).style(theme::row(picked));
                    Some(page_row(b, node, sheet_id, &name, Drop::of(moving, o, node), ids))
                })
                .collect();
            iced::widget::Row::with_children(cells).spacing(10).height(h).into()
        });
    };
    for r in &o.rows {
        match r {
            OutlineRow::Group { node, depth, title, collapsed, count } => {
                flush(&mut list, &mut pair);
                list.push(PICTURE_GROUP_H, || {
                let content = row![
                    text(if *collapsed { "▸" } else { "▾" }).font(theme::SANS_BOLD).size(12).color(theme::p().accent).width(18),
                    text(fit(if title.trim().is_empty() { tr("Gruppe") } else { title }, 26)).font(theme::SANS_BOLD).size(13.5).wrapping(text::Wrapping::None),
                    Space::new().width(Length::Fill),
                    text(count.to_string()).font(theme::meta_font()).size(11).color(theme::p().muted),
                ]
                .align_y(Alignment::Center);
                let drop = Drop::of(moving, o, node);
                let b = button(content).on_press(Message::Fold(node.clone())).padding(Padding { top: 6.0, bottom: 4.0, left: 4.0 + *depth as f32 * 12.0, right: 6.0 }).width(Length::Fill).height(PICTURE_GROUP_H).style(move |t, st| if drop.over { drop_into(t, st) } else { theme::row(false)(t, st) });
                group_row(b, node, title, drop, ids)
                });
            }
            OutlineRow::Sheet { sheet_id, .. } => {
                let Some(i) = index.get(sheet_id.as_str()).copied() else { continue };
                pair.push((r, i));
                if pair.len() == 2 {
                    flush(&mut list, &mut pair);
                }
            }
        }
    }
    flush(&mut list, &mut pair);
    list.finish()
}

/// The marked pages wherever they are (in folded groups they don't show): picture, number,
/// name, a ribbon that unmarks; a click shows the page.
fn marked_pages<'a>(o: &'a Open, headings: &HashMap<String, Vec<Heading>>, marked: &[&'a String], current: u32, moving: bool, ids: Ids) -> Column<'a, Message> {
    let mut list = column![].spacing(2);
    if marked.is_empty() {
        return list.push(container(text(tr("Die gemerkten Seiten liegen in zugeklappten Gruppen.")).size(12).color(theme::p().muted)).padding([8, 10]));
    }
    let titles: HashMap<&str, (&str, &SheetSpec)> = o.rows.iter().filter_map(|r| if let OutlineRow::Sheet { node, title, spec, .. } = r { Some((node.as_str(), (title.as_str(), spec))) } else { None }).collect();
    for node in marked {
        let Some(i) = o.pages.pages.iter().position(|p| p.placed.node == **node) else { continue };
        let p = &o.pages.pages[i].placed;
        let main_name = titles.get(p.main_node.as_str()).map(|(t, spec)| {
            let sheet = o.pages.pages.iter().find(|q| q.placed.node == p.main_node).map(|q| q.placed.sheet_id.clone()).unwrap_or_default();
            name_of(o, headings, t, &sheet, spec)
        });
        let name = match p.side {
            0 => main_name.unwrap_or_else(|| tr("Seite").into()),
            s => format!("{} · {}", if s < 0 { format!("L{}", -s) } else { format!("R{s}") }, main_name.unwrap_or_else(|| tr("Seite").into())),
        };
        let on = p.side == 0 && p.number == current;
        let unmark = widgets::tip(button(shelf::icon(shelf::RIBBON, 14.0, theme::p().accent)).padding([4, 6]).on_press(om(Msg::Mark((*node).clone(), false))).style(theme::ghost), tr("Nicht mehr merken"));
        let content = row![
            pages::thumb(&o.pages, i, MARKED_PICTURE_W, on),
            text(format!("{:02}", p.number)).font(theme::meta_font()).size(11.5).color(if on { theme::p().accent } else { theme::p().muted }).width(26),
            text(fit(&name, 17)).size(13).wrapping(text::Wrapping::None),
            Space::new().width(Length::Fill),
            unmark,
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        let b = button(content).on_press(Message::Jump(p.sheet_id.clone())).padding([5, 8]).width(Length::Fill).style(theme::row(on));
        // (A side page stays with its page: no drops on it.)
        list = list.push(page_row(b, node, &p.sheet_id, &name, Drop::of(moving && p.side == 0, o, node), ids));
    }
    list
}

/// The notebook under a pane's page menu and rename dialog (always these layers, so the page
/// view keeps its state when one shows). Their messages go to that pane.
pub fn layers<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    let Screen::Notebook(s) = &app.screen else { return base };
    let dialog: Element<'a, Message> = match s.panes.iter().find_map(|o| o.outline.renaming.as_ref().map(|r| (o, r))) {
        Some((o, (node, value))) => {
            let group = o.rows.iter().any(|r| matches!(r, OutlineRow::Group { node: n, .. } if n == node));
            let input = widgets::on_escape(
                text_input(if group { tr("Name der Gruppe") } else { tr("Name der Seite") }, value).id(rename_id()).on_input(|t| om(Msg::RenameText(t))).on_submit(om(Msg::RenameDone)).padding(10).size(15).style(theme::field),
                om(Msg::CloseRename),
            );
            let foot = row![
                Space::new().width(Length::Fill),
                button(theme::btn(tr("Abbrechen"))).padding(theme::pad()).on_press(om(Msg::CloseRename)).style(theme::ghost),
                button(theme::btn(&theme::word("rename"))).padding(theme::pad()).on_press(om(Msg::RenameDone)).style(theme::accent_button),
            ]
            .spacing(8);
            let sub = if group { String::new() } else { tr("Leer: die erste Überschrift benennt sie").into() };
            let key = o.key;
            shelf::dialog_layer(shelf::frame(if group { tr("Gruppe umbenennen") } else { tr("Seite umbenennen") }, sub, input.into(), foot.into(), 420.0), om(Msg::CloseRename)).map(move |m| split::route(key, m))
        }
        None => Space::new().into(),
    };
    let dialog: Element<'a, Message> = match s.panes.iter().find_map(|o| o.outline.moving.as_ref().map(|n| (o, n))) {
        Some((o, node)) => {
            let key = o.key;
            move_dialog(o, node).map(move |m| split::route(key, m))
        }
        None => dialog,
    };
    let menu: Element<'a, Message> = match s.panes.iter().find_map(|o| o.outline.menu.as_ref().map(|m| (o, m))) {
        // A group's menu at the pointer (a page's is the page panel, page_menu.rs).
        Some((o, (node, at))) => {
            let key = o.key;
            let anchor = Rectangle::new(Point::new(at.x - 4.0, at.y - 4.0), iced::Size::new(8.0, 8.0));
            let card = iced::widget::opaque(crate::page_menu::group_card(o, node));
            Element::from(stack![widgets::dismiss(om(Msg::CloseMenu)), widgets::popup(anchor, card)]).map(move |m| split::route(key, m))
        }
        None => Space::new().into(),
    };
    stack![base, dialog, menu].into()
}

/// "Verschieben …": up or down among its neighbours, or into a group (or out of every group).
fn move_dialog<'a>(o: &'a Open, node: &str) -> Element<'a, Message> {
    let all = o.nb.outline(true);
    let group = all.iter().any(|r| matches!(r, OutlineRow::Group { node: n, .. } if n == node));
    let here = {
        let t = tree_rows(&all);
        t.iter().position(|r| r.0 == node).and_then(|i| parent_at(&t, i)).map(str::to_string)
    };
    let place = |label: String, depth: u32, to: Option<String>| -> Element<'a, Message> {
        let on = to == here;
        let content = row![shelf::icon(if to.is_some() { shelf::GROUP } else { shelf::LIST }, 15.0, if on { theme::p().accent } else { theme::p().muted }), text(fit(&label, 34)).size(14).wrapping(text::Wrapping::None)]
            .spacing(10)
            .align_y(Alignment::Center);
        button(content)
            .on_press(om(Msg::MoveTo(node.to_string(), to)))
            .padding(Padding { top: 8.0, bottom: 8.0, left: 10.0 + depth as f32 * 16.0, right: 10.0 })
            .width(Length::Fill)
            .style(theme::row(on))
            .into()
    };
    let mut places = column![place(tr("Ohne Gruppe (ganz oben in der Gliederung)").to_string(), 0, None)].spacing(2);
    for (g, depth, title) in move_targets(&all, node) {
        places = places.push(place(title, depth + 1, Some(g)));
    }
    let up = shifted(&all, node, -1).is_some();
    let down = shifted(&all, node, 1).is_some();
    let step = |label: &'static str, by: i32, on: bool| {
        let b = button(theme::btn(label)).padding(theme::pad()).style(theme::ghost);
        if on { b.on_press(om(Msg::Shift(node.to_string(), by))) } else { b }
    };
    let body = column![
        row![step(tr("Eine Stelle hoch"), -1, up), step(tr("Eine Stelle runter"), 1, down)].spacing(8),
        container(scrollable(places).style(theme::scroll_dark).height(Length::Shrink)).max_height(360),
    ]
    .spacing(12);
    let foot = row![Space::new().width(Length::Fill), button(theme::btn(&theme::word("done"))).padding(theme::pad()).on_press(om(Msg::CloseMove)).style(theme::accent_button)];
    let title = if node.is_empty() { tr("Seiten verschieben") } else if group { tr("Gruppe verschieben") } else { tr("Seite verschieben") };
    shelf::dialog_layer(shelf::frame(title, tr("Tippe auf eine Gruppe: dorthin, ans Ende. In der Liste kannst du auch ziehen.").to_string(), body.into(), foot.into(), 440.0), om(Msg::CloseMove))
}

/// Brings the page in view into view in the active pane's outline too (opening, switching list
/// and pictures): its row about a third down the list.
pub fn reveal_current(app: &mut App) -> Task<Message> {
    let Screen::Notebook(s) = &app.screen else { return Task::none() };
    let o = s.active_pane();
    let current = o.pages.current_number(&o.camera);
    let Some(i) = o.pages.index_of_number(current) else { return Task::none() };
    // A long outline makes only the rows around what shows: its rows are counted instead.
    let rows = o.rows.len() + o.rows.iter().map(|r| if let OutlineRow::Sheet { sheet_id, .. } = r { app.headings.get(sheet_id).map_or(0, Vec::len) } else { 0 }).sum::<usize>();
    let pictures = app.settings.outline_pictures;
    if Window::of(if pictures { o.rows.len() } else { rows }, None).is_some() && !o.outline.only_marked {
        let sheet = &o.pages.pages[i].placed.sheet_id;
        let at = if pictures { pictures_offset(o, sheet) } else { list_offset(o, &app.headings, sheet) };
        let Some(at) = at else { return Task::none() };
        let h = o.outline.scroll.map_or(600.0, |s| s.1);
        let y = (at + 6.0 - h / 3.0).max(0.0);
        // The rows there are made right away (the list tells where it is only once scrolled by hand).
        if let Some(o) = app.pane_mut() {
            o.outline.scroll = Some((y, h));
        }
        use iced::advanced::widget::operation::scrollable::AbsoluteOffset;
        return iced::widget::operation::scroll_to(list_id(), AbsoluteOffset { x: None, y: Some(y) });
    }
    iced::advanced::widget::operate(Reveal { list: list_id(), target: page_id(&o.pages.pages[i].placed.node), end: false, scroll: None, found: None })
}

/// Scrolls `list`, which counts from its end (`anchor_bottom`), to the container `target` in it.
pub(crate) fn reveal_from_end(list: iced::widget::Id, target: iced::widget::Id) -> Task<Message> {
    iced::advanced::widget::operate(Reveal { list, target, end: true, scroll: None, found: None })
}

/// Finds the list and the rows it shows: (the list's place in the window, each row's node, top
/// and bottom from the list's top as if it weren't scrolled).
struct RowsAt {
    list: iced::widget::Id,
    rows: HashMap<iced::widget::Id, String>,
    scroll: Option<(Rectangle, Rectangle)>,
    found: Vec<(String, Rectangle)>,
}

impl iced::advanced::widget::Operation<(Rectangle, Vec<(String, f32, f32)>)> for RowsAt {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation<(Rectangle, Vec<(String, f32, f32)>)>)) {
        operate(self);
    }
    fn container(&mut self, id: Option<&iced::widget::Id>, bounds: Rectangle) {
        if let Some(n) = id.and_then(|id| self.rows.get(id)) {
            self.found.push((n.clone(), bounds));
        }
    }
    fn scrollable(&mut self, id: Option<&iced::widget::Id>, bounds: Rectangle, content: Rectangle, _translation: iced::Vector, _state: &mut dyn iced::advanced::widget::operation::Scrollable) {
        if id == Some(&self.list) {
            self.scroll = Some((bounds, content));
        }
    }
    fn finish(&self) -> iced::advanced::widget::operation::Outcome<(Rectangle, Vec<(String, f32, f32)>)> {
        use iced::advanced::widget::operation::Outcome;
        match self.scroll {
            Some((bounds, content)) => Outcome::Some((bounds, self.found.iter().map(|(n, b)| (n.clone(), b.y - content.y, b.y + b.height - content.y)).collect())),
            None => Outcome::None,
        }
    }
}

/// Finds a row and the list it is in, then scrolls the list there.
struct Reveal {
    list: iced::widget::Id,
    target: iced::widget::Id,
    /// The list counts from its end.
    end: bool,
    scroll: Option<(iced::Rectangle, iced::Rectangle)>,
    found: Option<iced::Rectangle>,
}

impl<T: 'static> iced::advanced::widget::Operation<T> for Reveal {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation<T>)) {
        operate(self);
    }
    fn container(&mut self, id: Option<&iced::widget::Id>, bounds: iced::Rectangle) {
        if id == Some(&self.target) {
            self.found = Some(bounds);
        }
    }
    fn scrollable(&mut self, id: Option<&iced::widget::Id>, bounds: iced::Rectangle, content: iced::Rectangle, _translation: iced::Vector, _state: &mut dyn iced::advanced::widget::operation::Scrollable) {
        if id == Some(&self.list) {
            self.scroll = Some((bounds, content));
        }
    }
    fn finish(&self) -> iced::advanced::widget::operation::Outcome<T> {
        use iced::advanced::widget::operation::{Outcome, scrollable::{AbsoluteOffset, scroll_to}};
        match (self.scroll, self.found) {
            (Some((bounds, content)), Some(row)) => {
                let y = (row.y - content.y - bounds.height / 3.0).max(0.0);
                let y = if self.end { ((content.height - bounds.height).max(0.0) - y).max(0.0) } else { y };
                Outcome::Chain(Box::new(scroll_to(self.list.clone(), AbsoluteOffset { x: None, y: Some(y) })))
            }
            _ => Outcome::None,
        }
    }
}

// --- what the outline does -------------------------------------------------------------------

impl App {
    /// The outline of the pane messages are for.
    fn outline_mut(&mut self) -> Option<&mut Outline> {
        self.pane_mut().map(|o| &mut o.outline)
    }

    pub(crate) fn on_outline(&mut self, m: Msg) -> Task<Message> {
        match m {
            Msg::Pictures(on) => {
                self.settings.outline_pictures = on;
                if self.persist_settings {
                    self.settings.save();
                }
                return reveal_current(self);
            }
            Msg::OnlyMarked(on) => {
                if let Some(s) = self.outline_mut() {
                    s.only_marked = on;
                }
                if !on {
                    return reveal_current(self);
                }
            }
            Msg::Menu(node, at) => {
                let read_only = self.read_only();
                let group = self.pane().is_some_and(|o| o.rows.iter().any(|r| matches!(r, OutlineRow::Group { node: n, .. } if *n == node)));
                if let Some(s) = self.outline_mut().filter(|_| !read_only) {
                    s.asked = None;
                    s.sub = None;
                    s.menu = group.then(|| (node.clone(), at));
                }
                // A page's menu is the page panel (page_menu.rs), there and about that page.
                if !group && !read_only {
                    let anchor = Rectangle::new(Point::new(at.x - 4.0, at.y - 4.0), iced::Size::new(8.0, 8.0));
                    let task = self.handle(Message::Chrome(crate::editor::Msg::PageMenu(anchor, Some(node))));
                    self.chrome.page_outline = true;
                    return task;
                }
            }
            Msg::CloseMenu => {
                if let Some(s) = self.outline_mut() {
                    s.menu = None;
                    s.asked = None;
                    s.sub = None;
                }
            }
            Msg::Sub(sub) => {
                if let Some(s) = self.outline_mut() {
                    s.sub = sub;
                    s.asked = None;
                    s.spacing = None;
                }
            }
            Msg::Step(node, m) => {
                let Some(o) = self.pane() else { return Task::none() };
                if let Some((parent, index)) = crate::page_menu::place(&o.nb.outline(true), &node, m) {
                    self.edit_notebook(|nb| nb.move_node(&node, parent.as_deref(), index));
                }
            }
            Msg::Spacing(v) => {
                if let Some(s) = self.outline_mut() {
                    s.spacing = Some(v);
                }
            }
            Msg::SpacingDone => {
                let v = self.outline_mut().and_then(|s| s.spacing.take());
                if let (Some(v), Some((node, spec))) = (v, self.page_in_view()) {
                    self.edit_notebook(|nb| nb.set_paper(&node, spec.background, v));
                }
            }
            Msg::NewPageIn(group) => return self.add_page_in(group),
            Msg::NewGroupIn(group) => {
                let mut made = None;
                self.edit_notebook(|nb| {
                    made = Some(nb.add_group(Some(group.as_str()), usize::MAX, tr("Neue Gruppe"))?);
                    Ok(())
                });
                if let Some(s) = self.outline_mut() {
                    s.menu = None;
                    if let Some(node) = made {
                        s.renaming = Some((node, tr("Neue Gruppe").into()));
                        return iced::widget::operation::focus(rename_id()).chain(iced::widget::operation::select_all(rename_id()));
                    }
                }
            }
            Msg::PickTurn(on) => {
                if let Some(s) = self.outline_mut() {
                    s.pick_turn = on;
                    s.asked = None;
                }
            }
            Msg::Rename(node) => {
                if self.page_panel {
                    let _ = self.handle(Message::ShowPage(false));
                }
                let Some(o) = self.pane_mut() else { return Task::none() };
                o.outline.menu = None;
                let title = o
                    .rows
                    .iter()
                    .find_map(|r| match r {
                        OutlineRow::Group { node: n, title, .. } | OutlineRow::Sheet { node: n, title, .. } if *n == node => Some(title.clone()),
                        _ => None,
                    })
                    .unwrap_or_default();
                o.outline.renaming = Some((node, title));
                return iced::widget::operation::focus(rename_id()).chain(iced::widget::operation::select_all(rename_id()));
            }
            Msg::RenameText(t) => {
                if let Some((_, v)) = self.outline_mut().and_then(|s| s.renaming.as_mut()) {
                    *v = t;
                }
            }
            Msg::RenameDone => {
                if let Some((node, v)) = self.outline_mut().and_then(|s| s.renaming.take()) {
                    self.edit_notebook(|nb| nb.set_title_of(&node, v.trim()));
                }
            }
            Msg::CloseRename => {
                if let Some(s) = self.outline_mut() {
                    s.renaming = None;
                }
            }
            Msg::Mark(node, on) => {
                if let Some(s) = self.outline_mut() {
                    s.menu = None;
                }
                self.edit_notebook_quietly(|nb| nb.set_marked(&node, on));
                if let Some(o) = self.pane_mut()
                    && o.marked.is_empty()
                {
                    o.outline.only_marked = false;
                }
            }
            Msg::Drag(node, sheet, name, d) => {
                // Moves and the end are the row's whose drag started (rows of a long list are
                // made anew as it scrolls; a stray end after the drag ended does nothing).
                let started = match &self.screen {
                    Screen::Notebook(s) => s.drag.as_ref().map(|g| (g.node.clone(), g.sheet.clone(), g.name.clone())),
                    Screen::Library => None,
                };
                let (node, sheet, name) = match (d, started) {
                    (widgets::Drag::Start(_), _) => (node, sheet, name),
                    (_, Some(started)) => started,
                    (_, None) => return Task::none(),
                };
                // Over "Ans Ende" under the list: to the end of the main column.
                let to_end = self.pane().is_some_and(|o| o.outline.drop_on.as_deref() == Some(""));
                // Let go in a gap of the list: it lands there, as deep as the sideways move said.
                if matches!(d, widgets::Drag::End)
                    && !to_end
                    && let Some(target) = self.outline_mut().and_then(|s| s.gap.take()).and_then(|g| g.target)
                {
                    if let Some(s) = self.outline_mut() {
                        s.drop_on = None;
                    }
                    if let Screen::Notebook(s) = &mut self.screen {
                        s.drag = None;
                    }
                    return self.land_in_gap(&node, target);
                }
                // Let go over a row (pictures, marked pages, "Ans Ende"): it moves there
                // (instead of opening beside).
                if matches!(d, widgets::Drag::End)
                    && let Some(target) = self.outline_mut().and_then(|s| s.drop_on.take())
                {
                    if let Screen::Notebook(s) = &mut self.screen {
                        s.drag = None;
                    }
                    return self.move_node_to(&node, &target);
                }
                let mut more = Task::none();
                match d {
                    widgets::Drag::Start(at) => {
                        let list_view = !self.settings.outline_pictures;
                        let mut gaps = false;
                        if let Some(o) = self.pane_mut() {
                            o.outline.drop_on = None;
                            let only = o.outline.only_marked && !o.marked.is_empty();
                            o.outline.gap = (list_view && !only && !o.search.active()).then(|| GapDrag { start_x: at.x, at, ..Default::default() });
                            gaps = o.outline.gap.is_some();
                        }
                        if gaps {
                            more = self.ask_rows_at();
                        }
                    }
                    widgets::Drag::Move(at) => more = self.gap_moved(&node, at),
                    widgets::Drag::End => {
                        if let Some(s) = self.outline_mut() {
                            s.gap = None;
                        }
                    }
                }
                return Task::batch([more, self.drag_page(node, sheet, name, d)]);
            }
            Msg::RowsAt(list, rows) => {
                let node = match &self.screen {
                    Screen::Notebook(s) => s.drag.as_ref().map(|d| d.node.clone()),
                    Screen::Library => None,
                };
                if let Some(g) = self.outline_mut().and_then(|s| s.gap.as_mut()) {
                    g.list = Some(list);
                    g.rows = rows.into_iter().map(|(n, t, b)| (n, (t, b))).collect();
                    let at = g.at;
                    if let Some(node) = node {
                        return self.gap_moved(&node, at);
                    }
                }
            }
            Msg::EdgeScroll => return self.edge_scroll(),
            Msg::DropOver(target) => {
                // In the list the gaps decide (only "Ans Ende" under it counts).
                let gaps = self.pane().and_then(|o| o.outline.gap.as_ref()).is_some_and(|g| g.target.is_some());
                if let Some(s) = self.outline_mut()
                    && (!gaps || target.is_empty())
                {
                    s.drop_on = Some(target);
                }
            }
            Msg::DropLeft(target) => {
                if let Some(s) = self.outline_mut()
                    && s.drop_on.as_deref() == Some(target.as_str())
                {
                    s.drop_on = None;
                }
            }
            Msg::Move(node) => {
                if self.page_panel {
                    let _ = self.handle(Message::ShowPage(false));
                }
                if let Some(s) = self.outline_mut() {
                    s.menu = None;
                    s.sub = None;
                    s.moving = Some(node);
                }
            }
            Msg::MoveTo(node, group) if node.is_empty() => {
                // The picked pages, in outline order, to the end of the group (or of the main column).
                let Some(o) = self.pane() else { return Task::none() };
                let picked = picked_in_order(o);
                let mut n = 0;
                self.edit_notebook(|nb| {
                    n = nb.move_nodes(&picked, group.as_deref(), usize::MAX)?;
                    Ok(())
                });
                self.say(if n == 1 { tr("1 Seite verschoben").to_string() } else { trf("{} Seiten verschoben", &[&n]) });
                if let Some(s) = self.outline_mut() {
                    s.moving = None;
                    s.picked.clear();
                    s.picking = false;
                }
            }
            Msg::MoveTo(node, group) => {
                let Some(o) = self.pane() else { return Task::none() };
                let all = o.nb.outline(true);
                let place = match &group {
                    Some(g) => drop_place(&all, &node, g),
                    None => drop_place(&all, &node, ""),
                };
                if let Some((parent, index)) = place {
                    self.edit_notebook(|nb| nb.move_node(&node, parent.as_deref(), index));
                    self.say(match &group {
                        Some(_) => tr("In die Gruppe verschoben"),
                        None => tr("Aus der Gruppe genommen"),
                    });
                }
                if let Some(s) = self.outline_mut() {
                    s.moving = None;
                }
            }
            Msg::Shift(node, by) => {
                let Some(o) = self.pane() else { return Task::none() };
                if let Some((parent, index)) = shifted(&o.nb.outline(true), &node, by) {
                    self.edit_notebook(|nb| nb.move_node(&node, parent.as_deref(), index));
                }
            }
            Msg::CloseMove => {
                if let Some(s) = self.outline_mut() {
                    s.moving = None;
                }
            }
            Msg::Beside(node) => {
                if self.page_panel {
                    let _ = self.handle(Message::ShowPage(false));
                }
                let Some(o) = self.pane_mut() else { return Task::none() };
                o.outline.menu = None;
                let sheet = o.pages.pages.iter().find(|p| p.placed.node == node).map(|p| p.placed.sheet_id.clone());
                let id = o.id.clone();
                return self.open_beside(&id, sheet);
            }
            Msg::Delete(node) => {
                let Some(o) = self.pane_mut() else { return Task::none() };
                if o.outline.asked.as_deref() != Some(node.as_str()) {
                    o.outline.asked = Some(node);
                    return Task::none();
                }
                o.outline.menu = None;
                o.outline.asked = None;
                let group = o.rows.iter().any(|r| matches!(r, OutlineRow::Group { node: n, .. } if *n == node));
                let side_sheet = o.pages.pages.iter().any(|p| p.placed.node == node && p.placed.side != 0);
                // The text page open on it: the page itself, one of its side pages, or the notes
                // docked beside it (they go with it).
                let on_it = o.text_page.as_ref().is_some_and(|t| {
                    t.main_node.as_deref() == Some(node.as_str())
                        || o.rows.iter().any(|r| matches!(r, OutlineRow::Sheet { node: n, sheet_id, .. } if *n == node && *sheet_id == t.sheet_id))
                        || o.pages.pages.iter().any(|p| (p.placed.node == node || p.placed.main_node == node) && p.placed.sheet_id == t.sheet_id)
                });
                let id = o.id.clone();
                self.finish_text();
                if group || on_it {
                    self.close_text_page();
                }
                self.edit_notebook(|nb| nb.delete(&node));
                // One history per notebook: "Rückgängig" undoes it whichever pane shows it.
                self.undo_delete = Some(id);
                if self.chrome.page_for.as_deref() == Some(node.as_str()) || self.page_panel {
                    self.page_panel = false;
                    self.chrome.page_for = None;
                }
                self.say(if group { tr("Gruppe gelöscht") } else if side_sheet { tr("Seitenblatt gelöscht") } else { tr("Seite gelöscht") });
            }
            Msg::Undo => {
                // The toast's "Rückgängig": the delete just made (the notebook's last page edit)
                // leaves the undo timeline and is taken back.
                let Some(nb) = self.undo_delete.take() else { return Task::none() };
                if let Some(i) = self.tablet.undo.iter().rposition(|e| matches!(e, crate::tablet::Edit::Notebook(n) if *n == nb)) {
                    self.tablet.undo.remove(i);
                }
                if self.page_history(&nb, true) {
                    self.say(tr("Wiederhergestellt"));
                }
            }
            Msg::Fold(node, fold) => {
                if let Some(s) = self.outline_mut() {
                    s.menu = None;
                }
                self.edit_notebook_quietly(|nb| nb.set_collapsed(&node, fold));
            }
            Msg::FoldAll(fold) => {
                let Some(o) = self.pane() else { return Task::none() };
                let groups: Vec<String> = o.rows.iter().filter_map(|r| if let OutlineRow::Group { node, collapsed, .. } = r { (*collapsed != fold).then(|| node.clone()) } else { None }).collect();
                self.edit_notebook_quietly(|nb| groups.iter().try_for_each(|g| nb.set_collapsed(g, fold)));
            }
            Msg::Click(node, sheet) => {
                let (cmd, shift) = (self.mods.command(), self.mods.shift());
                let Some(o) = self.pane_mut() else { return Task::none() };
                let pages: Vec<String> = o.rows.iter().filter_map(|r| if let OutlineRow::Sheet { node, .. } = r { Some(node.clone()) } else { None }).collect();
                let s = &mut o.outline;
                s.asked = None;
                if shift && let Some(from) = s.picked.last().cloned() {
                    // From the last one picked to this one, in outline order.
                    let (a, b) = (pages.iter().position(|n| *n == from), pages.iter().position(|n| *n == node));
                    if let (Some(a), Some(b)) = (a, b) {
                        for n in &pages[a.min(b)..=a.max(b)] {
                            if !s.picked.contains(n) {
                                s.picked.push(n.clone());
                            }
                        }
                        s.picked.retain(|n| *n != node);
                        s.picked.push(node);
                    }
                    return Task::none();
                }
                if cmd || shift || s.picking {
                    match s.picked.iter().position(|n| *n == node) {
                        Some(i) => {
                            s.picked.remove(i);
                        }
                        None => s.picked.push(node),
                    }
                    return Task::none();
                }
                s.picked.clear();
                return self.handle(Message::Jump(sheet));
            }
            Msg::Picking(on) => {
                if let Some(s) = self.outline_mut() {
                    s.picking = on;
                    s.asked = None;
                    s.pick_turn = false;
                    if !on {
                        s.picked.clear();
                    }
                }
            }
            Msg::PickAll => {
                let Some(o) = self.pane_mut() else { return Task::none() };
                let pages: Vec<String> = o.rows.iter().filter_map(|r| if let OutlineRow::Sheet { node, .. } = r { Some(node.clone()) } else { None }).collect();
                let all = pages.iter().all(|p| o.outline.picked.contains(p));
                o.outline.picked = if all { Vec::new() } else { pages };
                o.outline.picking = true;
                o.outline.asked = None;
            }
            Msg::TurnPicked(q) => {
                let Some(o) = self.pane() else { return Task::none() };
                let picked = picked_in_order(o);
                self.turn_pages(&picked, q, true);
            }
            Msg::MovePicked => {
                if let Some(s) = self.outline_mut() {
                    s.asked = None;
                    s.moving = Some(String::new());
                }
            }
            Msg::DeletePicked => {
                let Some(o) = self.pane_mut() else { return Task::none() };
                let picked = picked_in_order(o);
                if o.outline.asked.as_deref() != Some(ASKED_PICKED) {
                    o.outline.asked = Some(ASKED_PICKED.into());
                    return Task::none();
                }
                o.outline.asked = None;
                // The last page stays: not every page at once.
                if picked.len() >= o.pages.mains().len() {
                    self.say(tr("Die letzte Seite eines Notizbuchs bleibt: nicht alle löschen"));
                    return Task::none();
                }
                let id = o.id.clone();
                self.finish_text();
                self.close_text_page();
                let mut n = 0;
                self.edit_notebook(|nb| {
                    n = picked.iter().filter(|p| nb.delete(p).is_ok()).count();
                    Ok(())
                });
                self.undo_delete = Some(id);
                if let Some(s) = self.outline_mut() {
                    s.picked.clear();
                    s.picking = false;
                }
                self.say(if n == 1 { tr("Seite gelöscht").to_string() } else { trf("{} Seiten gelöscht", &[&n]) });
            }
            Msg::AddPage => return self.add_page(),
            Msg::Scrolled(y, h) => {
                let dragging = self.outline_mut().is_some_and(|s| s.gap.is_some());
                if let Some(s) = self.outline_mut() {
                    s.scroll = Some((y, h));
                }
                // Dragging: the rows made for the new place are asked for again.
                if dragging {
                    return self.ask_rows_at();
                }
            }
            Msg::AddGroup => {
                let Some(o) = self.pane() else { return Task::none() };
                let current = o.pages.current_number(&o.camera);
                let after = o.pages.index_of_number(current).map(|i| o.pages.pages[i].placed.node.clone());
                let (parent, index) = pdf::position_after(&o.nb, after.as_deref());
                let mut made = None;
                self.edit_notebook(|nb| {
                    made = Some(nb.add_group(parent.as_deref(), index, tr("Neue Gruppe"))?);
                    Ok(())
                });
                if let Some(node) = made
                    && let Some(s) = self.outline_mut()
                {
                    s.renaming = Some((node, tr("Neue Gruppe").into()));
                    return iced::widget::operation::focus(rename_id()).chain(iced::widget::operation::select_all(rename_id()));
                }
            }
        }
        Task::none()
    }

    /// Asks where the list and its rows are (a drag started, or the list scrolled under it).
    fn ask_rows_at(&self) -> Task<Message> {
        let Some(o) = self.pane() else { return Task::none() };
        let ids = self.outline_ids();
        let rows: HashMap<iced::widget::Id, String> = o.rows.iter().map(|r| {
            let n = match r {
                OutlineRow::Group { node, .. } | OutlineRow::Sheet { node, .. } => node.clone(),
            };
            (ids.page(&n), n)
        }).collect();
        iced::advanced::widget::operate(RowsAt { list: ids.list(), rows, scroll: None, found: Vec::new() }).map(|(list, rows)| om(Msg::RowsAt(list, rows)))
    }

    /// The ids of the outline of the pane messages are for.
    fn outline_ids(&self) -> Ids {
        Ids { other: matches!(&self.screen, Screen::Notebook(s) if s.key() != s.active) }
    }

    /// The dragged row's pointer moved to `at` (window): the gap it would land in now; near
    /// the list's top or bottom the list starts scrolling by itself.
    fn gap_moved(&mut self, node: &str, at: Point) -> Task<Message> {
        let Some(o) = self.pane_mut() else { return Task::none() };
        let scroll = o.outline.scroll.map_or(0.0, |s| s.0);
        let Some(g) = o.outline.gap.as_mut() else { return Task::none() };
        g.at = at;
        let Some(list) = g.list else { return Task::none() };
        // Over the list (not beside it: the other pane takes the page there).
        let over = at.x >= list.x && at.x <= list.x + list.width && at.y >= list.y && at.y <= list.y + list.height;
        g.target = if over { n0te_core::outline_drop::compute(&o.rows, &g.rows, node, at.x - g.start_x, at.y - list.y + scroll, LEVEL_PX) } else { None };
        o.outline.drop_on = match &g.target {
            Some(n0te_core::outline_drop::Target::Into(group)) => Some(group.clone()),
            _ => o.outline.drop_on.take().filter(|t| t.is_empty()),
        };
        let near = over && (at.y < list.y + EDGE_PX || at.y > list.y + list.height - EDGE_PX);
        if near && !g.scrolling {
            g.scrolling = true;
            return Task::done(om(Msg::EdgeScroll));
        }
        Task::none()
    }

    /// A step of the list scrolling by itself under a dragged row near its top or bottom; the
    /// next one a moment later while the pointer stays there.
    fn edge_scroll(&mut self) -> Task<Message> {
        let ids = self.outline_ids();
        let Some(o) = self.pane_mut() else { return Task::none() };
        let now = o.outline.scroll.map_or(0.0, |s| s.0);
        let Some(g) = o.outline.gap.as_mut() else { return Task::none() };
        // The last step didn't move it (the top or the bottom): stop until the pointer moves.
        if g.edge_from == Some(now) {
            g.scrolling = false;
            g.edge_from = None;
            return Task::none();
        }
        let dy = match g.list {
            Some(list) if g.at.y < list.y + EDGE_PX => -EDGE_STEP,
            Some(list) if g.at.y > list.y + list.height - EDGE_PX => EDGE_STEP,
            _ => {
                g.scrolling = false;
                g.edge_from = None;
                return Task::none();
            }
        };
        g.edge_from = Some(now);
        use iced::advanced::widget::operation::scrollable::AbsoluteOffset;
        let step = iced::widget::operation::scroll_by(ids.list(), AbsoluteOffset { x: 0.0, y: dy });
        Task::batch([step, Task::perform(crate::search::after(std::time::Duration::from_millis(40)), |_| om(Msg::EdgeScroll))])
    }

    /// The dragged row `node` lets go in the gap `target`: it moves there (into a group: at
    /// its end, the group opening if it was folded).
    fn land_in_gap(&mut self, node: &str, target: n0te_core::outline_drop::Target) -> Task<Message> {
        match target {
            n0te_core::outline_drop::Target::Into(group) => self.move_node_to(node, &group),
            n0te_core::outline_drop::Target::Gap { parent, index, .. } => {
                self.edit_notebook(|nb| nb.move_node(node, parent.as_deref(), index));
                Task::none()
            }
        }
    }

    /// A row dragged in the outline was let go over `target` (a row's node, "" = the end).
    fn move_node_to(&mut self, node: &str, target: &str) -> Task<Message> {
        let Some(o) = self.pane() else { return Task::none() };
        if target == node {
            return Task::none();
        }
        let all = o.nb.outline(true);
        // Side pages aren't rows of the outline: they stay with their page.
        let row = |n: &str| all.iter().any(|r| matches!(r, OutlineRow::Group { node: x, .. } | OutlineRow::Sheet { node: x, .. } if x == n));
        if !row(node) || (!target.is_empty() && !row(target)) {
            self.say(tr("Seitenblätter bleiben bei ihrer Seite"));
            return Task::none();
        }
        let into = all.iter().any(|r| matches!(r, OutlineRow::Group { node: n, .. } if n == target));
        let Some((parent, index)) = drop_place(&all, node, target) else {
            self.say(tr("Eine Gruppe kann nicht in sich selbst"));
            return Task::none();
        };
        self.edit_notebook(|nb| nb.move_node(node, parent.as_deref(), index));
        if into {
            // A folded group shows what came in.
            let folded = all.iter().any(|r| matches!(r, OutlineRow::Group { node: n, collapsed: true, .. } if n == target));
            if folded {
                self.edit_notebook_quietly(|nb| nb.set_collapsed(target, false));
            }
            self.say(tr("In die Gruppe verschoben"));
        }
        Task::none()
    }

    /// A page after the one in view, with its paper and size (after a PDF page, a board or a
    /// text page: the paper of new notebooks), then shown.
    fn add_page(&mut self) -> Task<Message> {
        let Some(o) = self.pane() else { return Task::none() };
        let current = o.pages.current_number(&o.camera);
        let at = o.pages.index_of_number(current).map(|i| &o.pages.pages[i].placed);
        let spec = self.new_page_spec();
        let (parent, index) = pdf::position_after(&o.nb, at.map(|p| p.node.as_str()));
        self.add_sheet_into(parent, index, spec)
    }

    /// The paper and size a new page gets: the page in view's (a plain page), else new pages'.
    fn new_page_spec(&self) -> SheetSpec {
        let at = self.pane().and_then(|o| o.pages.index_of_number(o.pages.current_number(&o.camera)).map(|i| &o.pages.pages[i].placed));
        match at.map(|p| &p.spec) {
            Some(s) if s.pdf.is_none() && !s.is_board() && s.background != Background::Text => SheetSpec { gaps: Vec::new(), web: None, ..s.clone() },
            _ => SheetSpec { width: self.settings.new_w, height: self.settings.new_h, background: self.new_paper, spacing: self.new_spacing, pdf: None, gaps: Vec::new(), turns: 0, web: None },
        }
    }

    /// A group's menu: "Neue Seite" at the group's end.
    fn add_page_in(&mut self, group: String) -> Task<Message> {
        if let Some(s) = self.outline_mut() {
            s.menu = None;
        }
        let spec = self.new_page_spec();
        self.add_sheet_into(Some(group), usize::MAX, spec)
    }

    /// A page of `spec` in `parent` at `index`, shown.
    fn add_sheet_into(&mut self, parent: Option<String>, index: usize, spec: SheetSpec) -> Task<Message> {
        let mut made = None;
        self.edit_notebook(|nb| {
            made = Some(nb.add_sheet(parent.as_deref(), index, &spec)?.1);
            Ok(())
        });
        if let (Some(sheet), Some(o)) = (made, self.pane_mut())
            && let Some(i) = o.pages.page_of_sheet(&sheet)
        {
            o.camera = o.pages.camera_for(i, &o.camera);
        }
        Task::none()
    }
}

/// What the search found: page by page in outline order (number and name), each hit with its
/// kind and its text, the query's words marked.
fn results(s: &Search, ids: Ids) -> Column<'_, Message> {
    let mut list = column![].spacing(1);
    let count: usize = s.found.as_ref().map(|(_, pages)| pages.iter().map(|p| p.hits.len()).sum()).unwrap_or(0);
    let head: Element<'_, Message> = match &s.found {
        None => theme::caption(tr("Sucht …")).into(),
        Some(_) => row![theme::caption(tr("Treffer")), Space::new().width(Length::Fill), text(count.to_string()).font(theme::meta_font()).size(11).color(theme::p().muted)].align_y(Alignment::Center).into(),
    };
    list = list.push(container(head).padding(Padding { top: 4.0, bottom: 6.0, left: 10.0, right: 10.0 }));
    let Some((query, pages)) = &s.found else { return list };
    // pkg2 V: places in the notebook's videos.
    if !s.videos.is_empty() {
        list = list.push(crate::video::search_results(&s.videos, query));
    }
    if pages.is_empty() && s.videos.is_empty() {
        let none = column![
            text(tr("Nichts gefunden")).size(13).color(theme::p().text),
            text(tr("Handschrift findet die Suche, sobald das Tablet sie gelesen hat.")).size(12).color(theme::p().muted),
        ]
        .spacing(4);
        return list.push(container(none).padding([2, 10]));
    }
    let w = words(query);
    let mut n = 0;
    for p in pages {
        if n >= MAX_ROWS {
            break;
        }
        let side = match p.side {
            0 => String::new(),
            s if s < 0 => format!("L{} · ", -s),
            s => format!("R{s} · "),
        };
        list = list.push(
            container(
                row![
                    text(format!("{:02}", p.number)).font(theme::meta_font()).size(11.5).color(theme::p().muted).width(28),
                    text(fit(&format!("{side}{}", p.name), 26)).font(theme::SANS_MEDIUM).size(13).wrapping(text::Wrapping::None),
                ]
                .align_y(Alignment::Center),
            )
            .padding(Padding { top: if n == 0 { 2.0 } else { 10.0 }, bottom: 3.0, left: 10.0, right: 10.0 }),
        );
        for h in &p.hits {
            if n >= MAX_ROWS {
                break;
            }
            let line = search::excerpt(&h.text, &w, 70);
            let content = row![container(kind_icon(h.kind)).padding(Padding { top: 2.0, ..Padding::ZERO }), Space::new().width(8), marked(line, &w)].align_y(Alignment::Start);
            list = list.push(
                container(
                    button(content)
                        .on_press(Message::Reveal(p.sheet_id.clone(), [h.x0, h.y0, h.x1, h.y1]))
                        .padding(Padding { top: 5.0, bottom: 5.0, left: 38.0, right: 10.0 })
                        .width(Length::Fill)
                        .style(theme::row(false)),
                )
                .id(ids.hit(n)),
            );
            n += 1;
        }
    }
    if count > n {
        list = list.push(container(text(trf("… und {} weitere — genauer suchen", &[&(count - n)])).size(12).color(theme::p().muted)).padding(Padding { top: 8.0, left: 10.0, right: 10.0, bottom: 0.0 }));
    }
    list
}

/// `line` with the query's words in the accent.
fn marked<'a>(line: String, words: &[String]) -> Element<'a, Message> {
    let plain = theme::alpha(theme::p().text, 0.88);
    let mut spans: Vec<Span<'a, (), Font>> = Vec::new();
    let mut at = 0;
    for r in search::emphasis(&line, words) {
        if r.start > at {
            spans.push(span(line[at..r.start].to_string()).color(plain));
        }
        spans.push(span(line[r.clone()].to_string()).font(theme::SANS_BOLD).color(theme::p().accent));
        at = r.end;
    }
    if at < line.len() {
        spans.push(span(line[at..].to_string()).color(plain));
    }
    rich_text(spans).font(theme::SANS).size(12.5).width(Length::Fill).into()
}

/// The small mark of a hit's kind: handwriting, typed text, heading, PDF, a function in a
/// coordinate system (the tablet's glyphs).
fn kind_icon<'a>(kind: HitKind) -> Element<'a, Message> {
    icon(glyph_of(kind), 14.0, if kind == HitKind::Heading { theme::p().accent } else { theme::p().muted })
}

/// The glyph (SVG) a hit of `kind` is listed with.
pub fn glyph_of(kind: HitKind) -> &'static [u8] {
    match kind {
        HitKind::Ink => PEN,
        HitKind::Text => TEXT,
        HitKind::Heading => HEADING,
        HitKind::Pdf => PDF,
        HitKind::Plot => PLOT,
        HitKind::Web => WEB,
    }
}

fn icon<'a>(glyph: &'static [u8], size: f32, color: Color) -> Element<'a, Message> {
    svg(svg::Handle::from_memory(glyph)).width(size).height(size).style(move |_, _| svg::Style { color: Some(color) }).into()
}

// Line glyphs on a 24 × 24 grid, drawn like the tablet's (Icons.kt).
const PEN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M5 19 6 15 16 5 19 8 9 18 5 19M14 7 17 10"/></svg>"##;
const TEXT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M5 7 5 4.5 19 4.5 19 7M12 4.5 12 19.5M9 19.5 15 19.5"/></svg>"##;
const HEADING: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 4 6 16M15 4 15 16M6 10 15 10M4 20.5 20 20.5"/></svg>"##;
const PDF: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 3 14 3 19 8 19 21 6 21ZM14 3 14 8 19 8M9 14 16 14M9 17 14 17"/></svg>"##;
// pkg2 Q: what came from the web (a globe).
const WEB: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M3 12 21 12M12 3C9.5 6 9.5 18 12 21M12 3C14.5 6 14.5 18 12 21"/></svg>"##;
/// An L-shaped pair of axes with a curve over them.
pub const PLOT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 3.5 4 20 20.5 20M6.5 5 9 12.5 12 16 15 12.5 17.5 5"/></svg>"##;

/// The format of a plain page when it isn't upright A4 (the paper is visible on the page anyway).
pub fn format_tag(spec: &n0te_core::notebook::SheetSpec) -> String {
    if spec.pdf.is_some() || spec.is_board() {
        return String::new();
    }
    match n0te_core::format::find(spec.width, spec.height) {
        Some((f, false)) if f.id == "a4" => String::new(),
        _ => format_name(spec.width, spec.height),
    }
}

/// A paper format by name in the app's language ("A4 quer", "Folie 16:9 hoch", "Quadrat",
/// "200 × 300 mm"): `n0te_core::format::describe`, translated.
pub fn format_name(width: f32, height: f32) -> String {
    use n0te_core::format;
    match format::find(width, height) {
        Some((f, _)) if f.width == f.height => tr(f.name).to_string(),
        // A slide is landscape by nature: only say so when it stands upright.
        Some((f, landscape)) if f.id == "slide" => if landscape { tr(f.name).to_string() } else { trf("{} hoch", &[&tr(f.name)]) },
        Some((f, true)) => trf("{} quer", &[&tr(f.name)]),
        Some((f, false)) => trf("{} hoch", &[&tr(f.name)]),
        None => format::describe(width, height),
    }
}

#[cfg(test)]
mod tests {
    use n0te_core::notebook::{Background, SheetSpec};

    #[test]
    fn only_pages_off_the_usual_a4_carry_a_format_tag() {
        assert_eq!(super::format_tag(&SheetSpec::a4(Background::Grid)), "");
        assert_eq!(super::format_tag(&SheetSpec { width: 842.0, height: 595.0, ..SheetSpec::a4(Background::Grid) }), "A4 quer");
        assert_eq!(super::format_tag(&SheetSpec::board()), "");
    }

    #[test]
    fn an_untitled_page_is_named_by_its_first_heading() {
        let grid = SheetSpec::a4(Background::Grid);
        assert_eq!(super::page_name("Analysis", &grid, Some("Satz 3"), None), "Analysis");
        assert_eq!(super::page_name("", &grid, Some("  Satz 3 "), None), "Satz 3");
        assert_eq!(super::page_name(" ", &grid, None, None), "Seite");
        assert_eq!(super::page_name("", &grid, Some(" "), None), "Seite");
        assert_eq!(super::page_name("", &SheetSpec { pdf: Some(("b".into(), 2)), ..grid.clone() }, None, None), "PDF-Seite 3");
        assert_eq!(super::page_name("", &SheetSpec::board(), None, None), "Board");
        let text = SheetSpec::a4(Background::Text);
        assert_eq!(super::page_name("", &text, None, None), "Textseite");
        // A text page without a name or heading: its first line.
        assert_eq!(super::page_name("", &text, None, Some(" Einkaufsliste ")), "Einkaufsliste");
        assert_eq!(super::page_name("", &text, Some("Satz 3"), Some("Einkaufsliste")), "Satz 3");
        assert_eq!(super::page_name("", &grid, None, Some("not a text page")), "Seite");
    }
}

#[cfg(test)]
mod moving {
    use super::*;

    fn g(node: &str, depth: u32) -> OutlineRow {
        OutlineRow::Group { node: node.into(), depth, title: node.to_uppercase(), collapsed: false, count: 0 }
    }
    fn p(node: &str, depth: u32) -> OutlineRow {
        OutlineRow::Sheet { node: node.into(), depth, sheet_id: format!("s{node}"), title: String::new(), spec: SheetSpec::a4(Background::Blank), left: Vec::new(), right: Vec::new() }
    }

    /// a, G1 [b, c, G2 [d]], e
    fn rows() -> Vec<OutlineRow> {
        vec![p("a", 0), g("g1", 0), p("b", 1), p("c", 1), g("g2", 1), p("d", 2), p("e", 0)]
    }

    #[test]
    fn a_row_dropped_on_a_group_goes_in_at_its_end_and_on_a_page_before_it() {
        let r = rows();
        assert_eq!(drop_place(&r, "a", "g1"), Some((Some("g1".into()), 3)), "after b, c, G2");
        assert_eq!(drop_place(&r, "e", "g2"), Some((Some("g2".into()), 1)));
        assert_eq!(drop_place(&r, "e", "c"), Some((Some("g1".into()), 1)), "before c, inside G1");
        assert_eq!(drop_place(&r, "b", "c"), Some((Some("g1".into()), 0)), "within its group: counted without itself");
        assert_eq!(drop_place(&r, "d", "a"), Some((None, 0)), "out to the top");
        assert_eq!(drop_place(&r, "b", ""), Some((None, 3)), "the end: after a, G1, e");
        assert_eq!(drop_place(&r, "a", ""), Some((None, 2)));
        // A group can't go into itself or what it holds.
        assert_eq!(drop_place(&r, "g1", "g2"), None);
        assert_eq!(drop_place(&r, "g1", "d"), None);
        assert_eq!(drop_place(&r, "g1", "g1"), None);
        assert_eq!(drop_place(&r, "g2", "a"), Some((None, 0)));
    }

    #[test]
    fn up_down_and_the_groups_offered() {
        let r = rows();
        assert_eq!(shifted(&r, "c", -1), Some((Some("g1".into()), 0)));
        assert_eq!(shifted(&r, "b", -1), None, "first in its group");
        assert_eq!(shifted(&r, "g2", 1), None);
        assert_eq!(shifted(&r, "a", 1), Some((None, 1)));
        let names: Vec<String> = move_targets(&r, "g1").into_iter().map(|t| t.0).collect();
        assert!(names.is_empty(), "G1 can't go into itself nor into G2 inside it: {names:?}");
        let names: Vec<String> = move_targets(&r, "e").into_iter().map(|t| t.0).collect();
        assert_eq!(names, vec!["g1".to_string(), "g2".to_string()]);
    }

    #[test]
    fn moves_land_where_the_core_puts_them() {
        let nb = n0te_core::notebook::Notebook::create(1, "T").unwrap();
        let spec = SheetSpec::a4(Background::Blank);
        let (a, _) = nb.add_sheet(None, 0, &spec).unwrap();
        let g1 = nb.add_group(None, 1, "G1").unwrap();
        let (b, _) = nb.add_sheet(Some(&g1), 0, &spec).unwrap();
        let (c, _) = nb.add_sheet(Some(&g1), 1, &spec).unwrap();
        let order = |nb: &n0te_core::notebook::Notebook| tree_rows(&nb.outline(true)).into_iter().map(|(n, d, _)| (n.to_string(), d)).collect::<Vec<_>>();
        // a onto G1: last in it.
        let (parent, index) = drop_place(&nb.outline(true), &a, &g1).unwrap();
        nb.move_node(&a, parent.as_deref(), index).unwrap();
        assert_eq!(order(&nb), vec![(g1.clone(), 0), (b.clone(), 1), (c.clone(), 1), (a.clone(), 1)]);
        // c onto b: before b.
        let (parent, index) = drop_place(&nb.outline(true), &c, &b).unwrap();
        nb.move_node(&c, parent.as_deref(), index).unwrap();
        assert_eq!(order(&nb), vec![(g1.clone(), 0), (c.clone(), 1), (b.clone(), 1), (a.clone(), 1)]);
        // b to the end: out of the group.
        let (parent, index) = drop_place(&nb.outline(true), &b, "").unwrap();
        nb.move_node(&b, parent.as_deref(), index).unwrap();
        assert_eq!(order(&nb), vec![(g1.clone(), 0), (c.clone(), 1), (a.clone(), 1), (b.clone(), 0)]);
    }
}
