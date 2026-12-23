//! 1.0 (pkg M): a finger held on a page (a right click with the mouse; the pen held still, when
//! set) opens one of three menus, as picked in the settings ([`hold_settings`]): the card (big
//! tiles at the finger, the default), the bar (one row at the finger, the page's row under it)
//! or the ring (hold, drag towards a tile, let go). What shows comes from the core (`hold`): the
//! user's tiles that work there, in their order. Android has the same (HoldMenus.kt).

use iced::widget::{Space, button, canvas, column, container, row, stack, text};
use iced::{Alignment, Border, Color, Element, Length, Padding, Point, Rectangle, Renderer, Size, Task, Theme, mouse};
use n0te_core::hold::{self, Spot, Style, Tile};
use n0te_core::notebook::{Background, SheetSpec};

use crate::app::{App, Message, Open};
use crate::editor::{self, Menu};
use crate::i18n::{tr, trf};
use crate::theme::{self, p};
use crate::ui::{self, Glyph};

#[derive(Debug, Default)]
pub struct State {
    /// "Mehr" shows in the menu's place.
    pub more: bool,
    /// The ring's wedge the held pointer points at.
    pub lit: Option<usize>,
    /// The settings' list of tiles is open.
    pub sorting: bool,
    /// The settings' paper: where a menu was asked for (window px), what the last tile said.
    pub trying: Option<Point>,
    pub said: Option<String>,
}

/// What the page's row does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageAct {
    Menu,
    New,
    Mark,
    Turn,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Tile(Tile),
    Paste,
    Page(PageAct),
    More(bool),
    /// The ring: the held pointer is at a window point; `up`: let go there.
    Ring(Point, bool),
    /// The settings piece.
    Style(Style),
    Toggle(Tile),
    Move(usize, i32),
    Reset,
    Sorting(bool),
    Pen(bool),
    /// "Kacheln anpassen …": the settings at the hold menu's piece.
    Settings,
    /// Its paper: a menu asked for at a window point (None: closed); a tile chosen there.
    Try(Option<Point>),
    Tried(String),
}

fn hm(m: Msg) -> Message {
    Message::Hold(m)
}

/// A control of the hold menu or its settings ("tile-text", "page-new", "style-ring" …): tests
/// find them by it.
pub fn id(name: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-hold-{name}"))
}

fn named<'a>(el: Element<'a, Message>, name: &str) -> Element<'a, Message> {
    container(el).id(id(name)).into()
}

/// A tile's glyph.
pub fn glyph(t: Tile) -> Glyph {
    match t {
        Tile::Select => Glyph::Lasso,
        Tile::Text => Glyph::Text,
        Tile::Picture => Glyph::Picture,
        Tile::Graph => Glyph::Plot,
        Tile::Space => Glyph::Space,
        Tile::Loupe => Glyph::Loupe,
        Tile::Web => Glyph::WebPage,
        Tile::Video => Glyph::Video,
        Tile::Pdf => Glyph::Pdf,
        Tile::Browser => Glyph::Globe,
        Tile::Link => Glyph::Link,
        Tile::Snip => Glyph::Crop,
        Tile::Ruler => Glyph::Ruler,
        Tile::Laser => Glyph::Laser,
    }
}

/// A tile's name in the app's language (the core's German names are the keys).
pub fn label(t: Tile, short: bool) -> &'static str {
    tr(if short { t.short() } else { t.label() })
}

// --- what is at the spot ----------------------------------------------------------------------

/// The page under window point `at` of pane `o` (its spec, node, sheet id and the point on it).
fn page_at<'a>(o: &'a Open, at: Point) -> Option<(&'a n0te_core::layout::Placed, Point)> {
    let view = Rectangle::new(o.camera.origin, o.camera.viewport);
    let p = o.camera.to_page(view, at);
    let page = o.pages.sheet_at(p.x, p.y)?;
    Some((page, Point::new(p.x - page.rect.x0, p.y - page.rect.y0)))
}

/// What is true at window point `at` (the core decides what shows from it).
pub fn spot(app: &App, o: &Open, at: Point) -> Spot {
    let page = page_at(o, at).map(|(pg, _)| pg);
    Spot {
        read_only: app.read_only_nb(&o.id),
        board: page.is_some_and(|pg| pg.is_board()) || o.pages.board.is_some(),
        text_page: page.is_some_and(|pg| pg.spec.background == Background::Text),
        // (A cut-out still being made counts: it is pasted as soon as it is there.)
        paste: !app.tablet.clip_is_empty() || app.tablet.snipping,
        // (A copied address becomes a card in the notes here, not on the page.)
        link: false,
        loupe_open: app.tablet.loupe.is_some(),
        loupe: true,
        space: true,
        // n0te Tablet puts text boxes on pages only.
        text_on_boards: false,
        // (images.rs `put_pictures` says so.)
        pictures_on_text: false,
        off_page: page.is_none(),
    }
}

/// The user's tiles.
fn mine(app: &App) -> Vec<Tile> {
    hold::parse(&app.settings.hold_tiles)
}

/// What the held page is called ("Seite 2", "Seite 2 · links", "Board").
fn page_name(o: &Open, at: Point) -> Option<String> {
    let (pg, _) = page_at(o, at)?;
    Some(if pg.is_board() {
        "Board".into()
    } else if pg.side != 0 {
        trf(if pg.side < 0 { "Seite {} · links" } else { "Seite {} · rechts" }, &[&pg.label()])
    } else {
        trf("Seite {}", &[&pg.number])
    })
}

/// Where the ring's middle goes (window px) while the hold menu is open as a ring (it sits on
/// the finger; the card and the bar open below it, as every menu); None otherwise.
pub fn ring_at(app: &App) -> Option<Point> {
    match app.chrome.menu {
        Some((Menu::Hold, at)) if Style::from_key(&app.settings.hold_menu) == Style::Ring && !app.hold.more => Some(at.center()),
        _ => None,
    }
}

/// The ring placed with its middle at `c` (kept inside the window), over everything.
pub fn pinned<'a>(app: &App, ring: Element<'a, Message>, c: Point) -> Element<'a, Message> {
    let d = hold::RING_OUTER * 2.0;
    // The ring and the page's row under it (about 50 px).
    let (w, h) = (app.window.width.max(d + 16.0), app.window.height.max(d + 76.0));
    let x = (c.x - d / 2.0).clamp(8.0, w - d - 8.0);
    let y = (c.y - d / 2.0).clamp(8.0, h - d - 68.0);
    iced::widget::pin(ring).x(x).y(y).into()
}

// --- what happens -----------------------------------------------------------------------------

pub fn update(app: &mut App, m: Msg) -> Task<Message> {
    let at = app.chrome.menu.map(|(_, r)| r.center());
    match m {
        Msg::Tile(t) => {
            app.hold.more = false;
            let Some(at) = at else { return Task::none() };
            app.chrome.menu = None;
            return run(app, t, at);
        }
        Msg::Paste => {
            app.hold.more = false;
            app.chrome.menu = None;
            if app.tablet.snipping {
                app.tablet.paste_after_snip = true;
                app.say(tr("Der Ausschnitt wird noch aufgenommen · er kommt gleich"));
                return Task::none();
            }
            return app.handle(Message::Tablet(crate::tablet::Msg::Paste));
        }
        Msg::Page(act) => {
            app.hold.more = false;
            let Some(at) = at else { return Task::none() };
            return page(app, act, at);
        }
        Msg::More(on) => app.hold.more = on,
        Msg::Ring(p, up) => {
            let Some(c) = at else { return Task::none() };
            let ring = app.pane().map(|o| hold::ring(&mine(app), &spot(app, o, c))).unwrap_or_default();
            let lit = hold::ring_wedge(p.x - c.x, p.y - c.y, ring.len(), hold::RING_INNER);
            app.hold.lit = lit;
            if up && let Some(w) = lit {
                app.hold.lit = None;
                return match ring.get(w).copied().flatten() {
                    Some(t) => update(app, Msg::Tile(t)),
                    None => update(app, Msg::More(true)),
                };
            }
        }
        Msg::Style(s) => {
            app.settings.hold_menu = s.key().into();
            save(app);
        }
        Msg::Toggle(t) => {
            app.settings.hold_tiles = hold::text(&hold::toggled(&mine(app), t));
            save(app);
        }
        Msg::Move(i, d) => {
            app.settings.hold_tiles = hold::text(&hold::moved(&mine(app), i, d));
            save(app);
        }
        Msg::Reset => {
            app.settings.hold_tiles.clear();
            save(app);
        }
        Msg::Sorting(on) => app.hold.sorting = on,
        Msg::Settings => {
            app.chrome.menu = None;
            app.hold.more = false;
            // Einstellungen › Finger & Gesten › Kacheln und Vorschau.
            let open = app.handle(Message::ShowSettings(true));
            let at = app.handle(Message::SettingsUi(crate::settings_ui::Msg::Goto("hold_tiles")));
            return Task::batch([open, at]);
        }
        Msg::Pen(on) => {
            app.settings.hold_pen = on;
            save(app);
        }
        Msg::Try(p) => {
            app.hold.trying = p;
            app.hold.more = false;
            app.hold.lit = None;
            if p.is_some() {
                app.hold.said = None;
            }
        }
        Msg::Tried(what) => {
            app.hold.trying = None;
            app.hold.more = false;
            app.hold.said = Some(what);
        }
    }
    Task::none()
}

fn save(app: &App) {
    if app.persist_settings {
        app.settings.save();
    }
}

/// A tile at window point `at`.
fn run(app: &mut App, t: Tile, at: Point) -> Task<Message> {
    use crate::tablet::{Msg as T, Tool};
    let held = app.pane().and_then(|o| page_at(o, at).map(|(pg, pt)| (pg.sheet_id.clone(), pt)));
    let m = match t {
        Tile::Select => Message::Tablet(T::Tool(Tool::Lasso)),
        Tile::Text => match held {
            Some((sheet, pt)) => Message::NewText(sheet, pt.x, pt.y),
            None => return Task::none(),
        },
        Tile::Picture => Message::Picture(crate::images::Msg::Open(Some(at))),
        Tile::Graph => Message::InsertPlot,
        Tile::Space => Message::Tablet(T::Tool(Tool::Space)),
        Tile::Loupe => Message::Tablet(T::Loupe(true)),
        Tile::Web => match crate::webpages::add_item().2 {
            Some(m) => m,
            None => return Task::none(),
        },
        Tile::Video => Message::Video(crate::video::Msg::Ask(true)),
        Tile::Pdf => Message::ShowPdfImport(true),
        Tile::Browser => Message::Web(crate::web::pane::Msg::Start),
        Tile::Link => return Task::none(),
        Tile::Snip => Message::Tablet(T::Tool(Tool::Snip)),
        Tile::Ruler => Message::Tablet(T::Ruler(true)),
        Tile::Laser => Message::Tablet(T::Tool(Tool::Laser)),
    };
    app.handle(m)
}

/// The page's row at window point `at`: its menu, a new page after it, mark it, turn it.
fn page(app: &mut App, act: PageAct, at: Point) -> Task<Message> {
    let Some(o) = app.pane() else { return Task::none() };
    let Some((pg, _)) = page_at(o, at) else { return Task::none() };
    let node = pg.node.clone();
    match act {
        PageAct::Menu => app.handle(Message::Chrome(editor::Msg::PageMenu(Rectangle::new(Point::new(at.x - 4.0, at.y - 4.0), Size::new(8.0, 8.0)), Some(node)))),
        PageAct::Mark => {
            let on = !o.nb.marked().contains(&node);
            app.chrome.menu = None;
            let task = app.handle(Message::Outline(crate::sidebar::Msg::Mark(node, on)));
            if on {
                crate::looks::sound(n0te_core::sounds::Cue::Saved);
            }
            app.say(if on { crate::looks::saved_said(tr("Seite gemerkt")) } else { tr("Nicht mehr gemerkt").to_string() });
            task
        }
        PageAct::Turn => {
            app.chrome.menu = None;
            app.handle(Message::TurnPages(vec![node], 1))
        }
        PageAct::New => {
            // A page like this one (its size and paper), right after it.
            let spec = if pg.spec.pdf.is_none() && !pg.is_board() && !pg.spec.is_web() && pg.spec.background != Background::Text {
                SheetSpec { width: pg.spec.width, height: pg.spec.height, background: pg.spec.background, spacing: pg.spec.spacing, pdf: None, gaps: Vec::new(), turns: 0, web: None }
            } else {
                SheetSpec { width: app.settings.new_w, height: app.settings.new_h, background: app.new_paper, spacing: editor::default_spacing(app.new_paper), pdf: None, gaps: Vec::new(), turns: 0, web: None }
            };
            let (parent, index) = crate::pdf::position_after(&o.nb, Some(node.as_str()));
            app.chrome.menu = None;
            let mut made = None;
            app.edit_notebook(|nb| {
                made = Some(nb.add_sheet(parent.as_deref(), index, &spec)?.1);
                Ok(())
            });
            if let (Some(sheet), Some(o)) = (made, app.pane_mut())
                && let Some(i) = o.pages.page_of_sheet(&sheet)
            {
                o.camera = o.pages.camera_for(i, &o.camera);
            }
            Task::none()
        }
    }
}

/// How long the pen rests where it came down before the hold menu opens (ms; a picture under it
/// is picked up sooner, tablet `HOLD_SELECT_MS`).
pub const PEN_MS: u32 = 800;

/// The pen held still where it came down, on nothing (n0te Tablet, "Auch mit dem Stift halten"):
/// the hold menu at that window point.
pub fn pen_held(app: &mut App, at: Point) {
    app.hold.more = false;
    app.hold.lit = None;
    app.chrome.menu = Some((Menu::Hold, Rectangle::new(Point::new(at.x - 4.0, at.y - 4.0), Size::new(8.0, 8.0))));
}

// --- the menus --------------------------------------------------------------------------------

/// What is about to be pasted, small: n0te's clipboard (strokes or a cut-out).
fn paste_preview<'a>(app: &'a App, w: f32, h: f32) -> Element<'a, Message> {
    let inner: Element<'a, Message> = match crate::tablet::clip_picture(&app.tablet) {
        Some(pic) => canvas(ClipPicture { strokes: pic }).width(w - 8.0).height(h - 8.0).into(),
        None => ui::glyph(Glyph::Paste, Color::from_rgb8(0x55, 0x55, 0x55), 20.0),
    };
    container(inner).center_x(w).center_y(h).style(|_: &Theme| container::Style { background: Some(p().paper.into()), border: Border { radius: 8.0.into(), ..Default::default() }, ..Default::default() }).into()
}

/// "Einfügen" in the accent with what is copied (`compact`: the bar's).
fn paste_strip<'a>(app: &'a App, compact: bool) -> Element<'a, Message> {
    let (w, h) = if compact { (48.0, 36.0) } else { (58.0, 44.0) };
    let mut r = row![paste_preview(app, w, h)].spacing(10).align_y(Alignment::Center);
    let title = text(tr("Einfügen")).size(14).font(theme::SANS_BOLD).color(p().on_accent);
    if compact {
        r = r.push(title);
    } else {
        let what = if app.tablet.snipping {
            tr("Ausschnitt, wird noch aufgenommen")
        } else if app.tablet.clip_has_picture() {
            tr("Ausschnitt, gerade kopiert")
        } else {
            tr("Zeichnung, gerade kopiert")
        };
        r = r.push(column![title, text(what).size(11).color(theme::alpha(p().on_accent, 0.85)).wrapping(text::Wrapping::None)].spacing(1).width(Length::Fill));
        r = r.push(ui::glyph(Glyph::Paste, p().on_accent, 20.0));
    }
    let b = button(r).padding(6).on_press(hm(Msg::Paste)).style(|_, status| button::Style {
        background: Some(if matches!(status, button::Status::Hovered | button::Status::Pressed) { theme::alpha(p().accent, 0.88) } else { p().accent }.into()),
        border: Border { radius: 14.0.into(), ..Default::default() },
        ..Default::default()
    });
    named(if compact { b.into() } else { b.width(Length::Fill).into() }, "paste")
}

/// A tile of the card: its glyph over its name.
fn tile<'a>(t: Tile) -> Element<'a, Message> {
    let c = column![ui::glyph(glyph(t), p().text, 24.0), text(label(t, false)).size(11).color(p().text).wrapping(text::Wrapping::None)].spacing(6).align_x(Alignment::Center);
    let b = button(container(c).center(Length::Fill)).padding(2).width(Length::Fill).height(72).on_press(hm(Msg::Tile(t))).style(|_, status| button::Style {
        background: Some(match status {
            button::Status::Hovered | button::Status::Pressed => theme::alpha(p().text, 0.14),
            _ => p().surface_2,
        }
        .into()),
        border: Border { radius: theme::s().button.min(12.0).into(), ..Default::default() },
        ..Default::default()
    });
    named(b.into(), &format!("tile-{}", t.key()))
}

/// A small icon with its word under it (the page's row).
fn small<'a>(g: Glyph, words: &str, m: Message, name: &str, w: f32) -> Element<'a, Message> {
    let c = column![ui::glyph(g, p().text, 18.0), text(words.to_string()).size(10).color(p().muted).wrapping(text::Wrapping::None)].spacing(2).align_x(Alignment::Center);
    named(button(container(c).center_x(Length::Fill)).padding([5, 2]).width(w).on_press(m).style(ui::item_style(false)).into(), name)
}

/// The card's panel (the menus' surface, its own padding).
fn card_style(_: &Theme) -> container::Style {
    let mut s = ui::menu_style(&Theme::Dark);
    s.border.radius = theme::s().panel.min(22.0).into();
    s
}

/// The hold menu at window point `at` of pane `o` (Menu::Hold): the card, the bar or the ring,
/// or "Mehr" in its place.
pub fn menu<'a>(app: &'a App, o: &'a Open, at: Point) -> Element<'a, Message> {
    let s = spot(app, o, at);
    let tiles = mine(app);
    let shown = hold::shown(&tiles, &s);
    let style = Style::from_key(&app.settings.hold_menu);
    let page = hold::page_row(&s).then(|| page_name(o, at)).flatten();
    let marked = page_at(o, at).is_some_and(|(pg, _)| o.nb.marked().contains(&pg.node));
    if app.hold.more {
        let n = match style {
            Style::Card => shown.len(),
            Style::Bar => shown.len().min(hold::BAR_TILES),
            Style::Ring => hold::ring(&tiles, &s).iter().filter(|t| t.is_some()).count(),
        };
        return more_menu(shown.iter().skip(n).copied().chain(hold::more(&tiles, &s)).collect(), page, true, note_here(app, o, at));
    }
    match style {
        Style::Card => card(app, &shown, s.paste && !s.read_only, page, marked, !hold::more(&tiles, &s).is_empty()),
        Style::Bar => bar(app, &shown, s.paste && !s.read_only, page, marked, !hold::more(&tiles, &s).is_empty()),
        Style::Ring => ring(app, &hold::ring(&tiles, &s), s.paste && !s.read_only, page, marked),
    }
}

/// A note for friends at this spot (friends/), with somebody to stick it for.
fn note_here(app: &App, o: &Open, at: Point) -> Option<Message> {
    let (page, pt) = page_at(o, at).filter(|_| app.friends.any())?;
    Some(Message::Friends(crate::friends::Msg::Give(crate::friends::give::Msg::NoteHere(None, Some((page.sheet_id.clone(), [pt.x, pt.y]))))))
}

/// "Mehr": the tiles the menu had no room for or that aren't picked, the page's menu, the settings.
fn more_menu<'a>(rest: Vec<Tile>, page: Option<String>, settings: bool, note: Option<Message>) -> Element<'a, Message> {
    let mut items: Vec<Element<'a, Message>> = vec![ui::back_item(tr("Mehr"), hm(Msg::More(false)))];
    let mut seen = Vec::new();
    for t in rest {
        if !seen.contains(&t) {
            seen.push(t);
            items.push(named(ui::item(glyph(t), label(t, false), None, hm(Msg::Tile(t))), &format!("more-{}", t.key())));
        }
    }
    if let Some(m) = note {
        items.push(named(ui::item(Glyph::Note, tr("Zettel kleben"), None, m), "more-note"));
    }
    if let Some(pg) = page {
        items.push(ui::divider());
        items.push(ui::item_more(Glyph::Page, &pg, None, hm(Msg::Page(PageAct::Menu))));
    }
    if settings {
        items.push(ui::divider());
        items.push(named(ui::item(Glyph::Settings, tr("Kacheln anpassen …"), None, hm(Msg::Settings)), "more-settings"));
    }
    ui::compact(items)
}

/// The card (the default): "Einfügen" with what is copied, the tiles four to a row, the page's row.
fn card<'a>(app: &'a App, shown: &[Tile], paste: bool, page: Option<String>, marked: bool, more: bool) -> Element<'a, Message> {
    let mut col = column![].spacing(8);
    if paste {
        col = col.push(paste_strip(app, false));
    }
    for chunk in shown.chunks(4) {
        let mut r = row![].spacing(8);
        for t in chunk {
            r = r.push(tile(*t));
        }
        for _ in chunk.len()..4 {
            r = r.push(Space::new().width(Length::Fill));
        }
        col = col.push(r);
    }
    if let Some(pg) = page {
        col = col.push(container(Space::new().height(1)).width(Length::Fill).style(|_: &Theme| container::Style { background: Some(p().border.into()), ..Default::default() }));
        let sheet = container(canvas(Mini).width(34).height(44)).style(|_: &Theme| container::Style::default());
        let me = button(row![sheet, text(pg).size(13).font(theme::SANS_BOLD).wrapping(text::Wrapping::None)].spacing(10).align_y(Alignment::Center)).padding(4).on_press(hm(Msg::Page(PageAct::Menu))).style(ui::item_style(false));
        col = col.push(
            row![
                named(me.into(), "page-menu"),
                Space::new().width(Length::Fill),
                small(Glyph::PageAdd, tr("Neue"), hm(Msg::Page(PageAct::New)), "page-new", 52.0),
                small(Glyph::Mark, &if marked { tr("Gemerkt").to_string() } else { theme::word("bookmark") }, hm(Msg::Page(PageAct::Mark)), "page-mark", 52.0),
                small(Glyph::Reload, &theme::word("rotate"), hm(Msg::Page(PageAct::Turn)), "page-turn", 52.0),
                small(Glyph::More, tr("Mehr"), hm(Msg::More(true)), "more", 44.0),
            ]
            .align_y(Alignment::Center),
        );
    } else if more {
        col = col.push(row![Space::new().width(Length::Fill), small(Glyph::More, tr("Mehr"), hm(Msg::More(true)), "more", 52.0)]);
    }
    container(col).padding(10).width(CARD_W).style(card_style).into()
}

/// The card's width (px): four tiles of 72 with gaps and padding (Android's HoldLook.CARD_W).
pub const CARD_W: f32 = 336.0;

/// The bar: one row at the finger ("Einfügen" first, the first tiles), the page's row under it.
fn bar<'a>(app: &'a App, shown: &[Tile], paste: bool, page: Option<String>, marked: bool, more: bool) -> Element<'a, Message> {
    let mut top = row![].spacing(2).align_y(Alignment::Center);
    if paste {
        top = top.push(container(paste_strip(app, true)).padding(Padding { right: 4.0, ..Padding::ZERO }));
    }
    for t in shown.iter().take(hold::BAR_TILES) {
        let c = column![ui::glyph(glyph(*t), p().text, 22.0), text(label(*t, true)).size(10).color(p().text).wrapping(text::Wrapping::None)].spacing(4).align_x(Alignment::Center);
        top = top.push(named(button(container(c).center_x(Length::Fill)).padding([8, 0]).width(58).on_press(hm(Msg::Tile(*t))).style(ui::item_style(false)).into(), &format!("tile-{}", t.key())));
    }
    let mut col = column![container(top).padding(6).style(card_style)].spacing(8);
    let item = |g: Option<Glyph>, words: String, bold: bool, m: Message, name: &str| -> Element<'a, Message> {
        let mut r = row![].spacing(6).align_y(Alignment::Center);
        if let Some(g) = g {
            r = r.push(ui::glyph(g, p().text, 16.0));
        }
        if !words.is_empty() {
            r = r.push(text(words).size(13).font(if bold { theme::SANS_BOLD } else { theme::SANS }).wrapping(text::Wrapping::None));
        }
        named(button(r).padding([10, 10]).on_press(m).style(ui::item_style(false)).into(), name)
    };
    if let Some(pg) = page {
        col = col.push(
            container(row![
                item(None, pg, true, hm(Msg::Page(PageAct::Menu)), "page-menu"),
                item(Some(Glyph::PageAdd), theme::word("new_page"), false, hm(Msg::Page(PageAct::New)), "page-new"),
                item(Some(Glyph::Mark), if marked { tr("Gemerkt").to_string() } else { theme::word("bookmark") }, false, hm(Msg::Page(PageAct::Mark)), "page-mark"),
                item(Some(Glyph::Reload), theme::word("rotate"), false, hm(Msg::Page(PageAct::Turn)), "page-turn"),
                item(Some(Glyph::More), String::new(), false, hm(Msg::More(true)), "more"),
            ])
            .padding([0, 6])
            .style(card_style),
        );
    } else if more || shown.len() > hold::BAR_TILES {
        col = col.push(container(item(Some(Glyph::More), String::new(), false, hm(Msg::More(true)), "more")).padding([0, 6]).style(card_style));
    }
    col.into()
}

/// The ring around the finger: a tile in each direction (None = Mehr), "Einfügen" in its middle,
/// the page's row under it. Drag towards a tile with the button (finger) still down and let go;
/// or click a tile.
fn ring<'a>(app: &'a App, wedges: &[Option<Tile>], paste: bool, page: Option<String>, marked: bool) -> Element<'a, Message> {
    let d = hold::RING_OUTER * 2.0;
    let n = wedges.len();
    let mut layers: Vec<Element<'a, Message>> = vec![canvas(Ring { n, lit: app.hold.lit }).width(d).height(d).into()];
    for (i, w) in wedges.iter().enumerate() {
        let a = hold::wedge_angle(i, n);
        let r = (hold::RING_OUTER + hold::RING_INNER) / 2.0;
        let (x, y) = (hold::RING_OUTER + a.cos() * r, hold::RING_OUTER + a.sin() * r);
        let tint = if app.hold.lit == Some(i) { p().on_accent } else { p().text };
        let (g, words) = match w {
            Some(t) => (glyph(*t), label(*t, true)),
            None => (Glyph::More, tr("Mehr")),
        };
        let c = column![ui::glyph(g, tint, 20.0), text(words).size(10).color(tint).wrapping(text::Wrapping::None)].spacing(3).align_x(Alignment::Center);
        layers.push(iced::widget::pin(container(c).center_x(64)).x(x - 32.0).y(y - 20.0).into());
    }
    if paste {
        let hole = (hold::RING_INNER - 6.0) * 2.0;
        let mid = column![paste_preview(app, 56.0, 36.0), text(tr("Einfügen")).size(12).font(theme::SANS_BOLD)].spacing(4).align_x(Alignment::Center);
        let b = button(container(mid).center(hole)).padding(0).width(hole).height(hole).on_press(hm(Msg::Paste)).style(|_, _| button::Style {
            background: Some(p().surface_2.into()),
            border: Border { radius: 999.0.into(), ..Default::default() },
            ..Default::default()
        });
        layers.push(iced::widget::pin(named(b.into(), "paste")).x(hold::RING_OUTER - hole / 2.0).y(hold::RING_OUTER - hole / 2.0).into());
    }
    let mut col = column![named(stack(layers).width(d).height(d).into(), "ring")].spacing(10).align_x(Alignment::Center);
    if let Some(pg) = page {
        let round = |g: Glyph, m: Message, name: &str| named(button(container(ui::glyph(g, p().text, 17.0)).center(38)).padding(0).width(38).height(38).on_press(m).style(ui::item_style(false)).into(), name);
        col = col.push(
            container(
                row![
                    named(button(text(pg).size(13).font(theme::SANS_BOLD).wrapping(text::Wrapping::None)).padding([10, 10]).on_press(hm(Msg::Page(PageAct::Menu))).style(ui::item_style(false)).into(), "page-menu"),
                    round(Glyph::PageAdd, hm(Msg::Page(PageAct::New)), "page-new"),
                    round(Glyph::Mark, hm(Msg::Page(PageAct::Mark)), "page-mark"),
                    round(Glyph::Reload, hm(Msg::Page(PageAct::Turn)), "page-turn"),
                    round(Glyph::More, hm(Msg::More(true)), "more"),
                ]
                .align_y(Alignment::Center),
            )
            .padding([0, 6])
            .style(card_style),
        );
        let _ = marked;
    }
    col.into()
}

/// The ring's wedges: it lights the one the pointer points at and picks it on letting go (or a click).
struct Ring {
    n: usize,
    lit: Option<usize>,
}

impl canvas::Program<Message> for Ring {
    /// The pointer was pressed inside the ring since it opened (a click there picks).
    type State = bool;

    fn update(&self, pressed: &mut bool, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        use iced::touch::Event as T;
        let c = bounds.center();
        let (at, up) = match event {
            iced::Event::Mouse(mouse::Event::CursorMoved { position }) => (*position, false),
            iced::Event::Touch(T::FingerMoved { position, .. }) => (*position, false),
            iced::Event::Mouse(mouse::Event::ButtonPressed(_)) => {
                *pressed = cursor.is_over(bounds);
                return None;
            }
            iced::Event::Touch(T::FingerPressed { position, .. }) => {
                *pressed = bounds.contains(*position);
                return None;
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(_)) => (cursor.position()?, true),
            iced::Event::Touch(T::FingerLifted { position, .. }) => (*position, true),
            _ => return None,
        };
        // Moving lights the wedge (the menu keeps where the finger began as its middle); letting
        // go on one picks it — after the hold (still down since the menu opened) or a click.
        let wedge = hold::ring_wedge(at.x - c.x, at.y - c.y, self.n, hold::RING_INNER);
        if up {
            *pressed = false;
            return wedge.map(|_| canvas::Action::publish(hm(Msg::Ring(at, true))).and_capture());
        }
        (wedge != self.lit).then(|| canvas::Action::publish(hm(Msg::Ring(at, false))))
    }

    fn draw(&self, _: &bool, renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, bounds.size());
        let c = Point::new(bounds.width / 2.0, bounds.height / 2.0);
        let (ro, ri) = (bounds.width / 2.0 - 1.0, hold::RING_INNER);
        let step = std::f32::consts::TAU / self.n.max(1) as f32;
        for i in 0..self.n {
            let mid = hold::wedge_angle(i, self.n);
            let (a0, a1) = (mid - step / 2.0, mid + step / 2.0);
            // Along the outer edge, back along the inner one (short steps: smooth at any size).
            let wedge = canvas::Path::new(|b| {
                const STEPS: usize = 16;
                for k in 0..=STEPS {
                    let a = a0 + (a1 - a0) * k as f32 / STEPS as f32;
                    let pt = Point::new(c.x + ro * a.cos(), c.y + ro * a.sin());
                    if k == 0 { b.move_to(pt) } else { b.line_to(pt) }
                }
                for k in 0..=STEPS {
                    let a = a1 + (a0 - a1) * k as f32 / STEPS as f32;
                    b.line_to(Point::new(c.x + ri * a.cos(), c.y + ri * a.sin()));
                }
                b.close();
            });
            f.fill(&wedge, if self.lit == Some(i) { p().accent } else { p().surface });
            f.stroke(&wedge, canvas::Stroke::default().with_color(p().border).with_width(1.0));
        }
        vec![f.into_geometry()]
    }
}

/// The page held on, small: a sheet with lines.
struct Mini;

impl canvas::Program<Message> for Mini {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, bounds.size());
        f.fill(&canvas::Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 4.0.into()), p().paper);
        f.stroke(&canvas::Path::rounded_rectangle(Point::new(0.5, 0.5), Size::new(bounds.width - 1.0, bounds.height - 1.0), 4.0.into()), canvas::Stroke::default().with_color(p().border).with_width(1.0));
        let line = Color::from_rgb8(0xCB, 0xD2, 0xDD);
        let mut y = bounds.height * 0.25;
        while y < bounds.height * 0.85 {
            f.stroke(&canvas::Path::line(Point::new(bounds.width * 0.18, y), Point::new(bounds.width * 0.82, y)), canvas::Stroke::default().with_color(line).with_width(1.0));
            y += bounds.height * 0.14;
        }
        vec![f.into_geometry()]
    }
}

/// What is copied, scaled into the preview box: its strokes ((points, ink colour) in their own
/// coordinates).
struct ClipPicture {
    strokes: Vec<(Vec<(f32, f32)>, u32)>,
}

impl canvas::Program<Message> for ClipPicture {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, bounds.size());
        let pts = self.strokes.iter().flat_map(|(s, _)| s.iter());
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for (x, y) in pts {
            x0 = x0.min(*x);
            y0 = y0.min(*y);
            x1 = x1.max(*x);
            y1 = y1.max(*y);
        }
        if x1 <= x0 && y1 <= y0 {
            return vec![f.into_geometry()];
        }
        let k = (bounds.width / (x1 - x0).max(1.0)).min(bounds.height / (y1 - y0).max(1.0));
        let (ox, oy) = ((bounds.width - (x1 - x0) * k) / 2.0, (bounds.height - (y1 - y0) * k) / 2.0);
        for (s, c) in &self.strokes {
            let path = canvas::Path::new(|b| {
                for (i, (x, y)) in s.iter().enumerate() {
                    let pt = Point::new(ox + (x - x0) * k, oy + (y - y0) * k);
                    if i == 0 { b.move_to(pt) } else { b.line_to(pt) }
                }
            });
            f.stroke(&path, canvas::Stroke::default().with_color(crate::pages::argb(*c | 0xFF00_0000)).with_width(1.6).with_line_cap(canvas::LineCap::Round));
        }
        vec![f.into_geometry()]
    }
}

// --- Einstellungen › Finger halten ------------------------------------------------------------

/// The settings piece (1.0, pkg M; Einstellungen › Finger & Gesten, package E places it): the
/// three menus as pictures to pick (Karte, Leiste, Ring), "Kacheln auswählen und sortieren"
/// (which tiles, in which order), "Auch mit dem Stift halten", and a piece of paper to try the
/// picked menu on (hold a finger or right-click there). Self-contained: its messages are
/// `Message::Hold`, it reads `app.settings` (hold_menu, hold_tiles, hold_pen).
pub fn hold_settings<'a>(app: &'a App) -> Element<'a, Message> {
    let style = Style::from_key(&app.settings.hold_menu);
    let tiles = mine(app);
    let pick = |s: Style, name: &'static str, sub: &'static str| -> Element<'a, Message> {
        let on = style == s;
        let head = row![text(tr(name)).size(15).font(theme::SANS_BOLD).width(Length::Fill), if on { ui::glyph(Glyph::Check, p().accent, 16.0) } else { Space::new().into() }].align_y(Alignment::Center);
        let c = column![canvas(Picture { style: s }).width(Length::Fill).height(96), head, text(tr(sub)).size(12).color(p().muted).wrapping(text::Wrapping::None)].spacing(6);
        named(
            button(c).padding(12).width(Length::Fill).on_press(hm(Msg::Style(s))).style(move |_, status| button::Style {
                background: Some(if matches!(status, button::Status::Hovered) { theme::tint(0.05) } else { p().surface }.into()),
                border: Border { color: if on { p().accent } else { p().border }, width: if on { 2.0 } else { 1.0 }, radius: theme::s().card.min(16.0).into() },
                ..Default::default()
            })
            .into(),
            &format!("style-{}", s.key()),
        )
    };
    let styles = row![pick(Style::Card, "Karte", "Große Kacheln"), pick(Style::Bar, "Leiste", "Eine Reihe am Finger"), pick(Style::Ring, "Ring", "Halten, ziehen, loslassen")].spacing(12);
    let mut list = column![named(
        ui::item_more(Glyph::Grid, tr("Kacheln auswählen und sortieren"), Some(&trf("{} von {}", &[&tiles.len(), &Tile::ALL.len()])), hm(Msg::Sorting(!app.hold.sorting))),
        "sort",
    )];
    if app.hold.sorting {
        for (i, t) in tiles.iter().enumerate() {
            let arrow = |g: Glyph, ok: bool, d: i32, name: String| -> Element<'a, Message> {
                named(button(container(ui::glyph(g, if ok { p().text } else { p().border }, 16.0)).center(32)).padding(0).width(32).height(32).on_press_maybe(ok.then_some(hm(Msg::Move(i, d)))).style(ui::item_style(false)).into(), &name)
            };
            list = list.push(
                row![
                    named(button(check_box(true)).padding(0).on_press(hm(Msg::Toggle(*t))).style(ui::item_style(false)).into(), &format!("off-{}", t.key())),
                    ui::glyph(glyph(*t), p().text, 18.0),
                    text(label(*t, false)).size(14).width(Length::Fill),
                    arrow(Glyph::UpArrow, i > 0, -1, format!("up-{}", t.key())),
                    arrow(Glyph::DownArrow, i + 1 < tiles.len(), 1, format!("down-{}", t.key())),
                ]
                .spacing(10)
                .align_y(Alignment::Center)
                .padding(Padding { top: 2.0, right: 8.0, bottom: 2.0, left: 16.0 }),
            );
        }
        for t in Tile::ALL.into_iter().filter(|t| !tiles.contains(t)) {
            let r = row![check_box(false), ui::glyph(glyph(t), p().muted, 18.0), text(label(t, false)).size(14).color(p().muted).width(Length::Fill)].spacing(10).align_y(Alignment::Center);
            list = list.push(named(button(r).padding(Padding { top: 6.0, right: 16.0, bottom: 6.0, left: 16.0 }).width(Length::Fill).on_press(hm(Msg::Toggle(t))).style(ui::item_style(false)).into(), &format!("on-{}", t.key())));
        }
        list = list.push(container(row![Space::new().width(Length::Fill), ui::btn(tr("Wie am Anfang"), ui::Kind::Quiet).on_press(hm(Msg::Reset))]).padding([4, 16]));
    }
    list = list.push(named(ui::switch_item(Some(Glyph::Pen), tr("Auch mit dem Stift halten"), app.settings.hold_pen, hm(Msg::Pen(!app.settings.hold_pen))), "pen"));
    let said = app.hold.said.as_ref().map(|s| trf("„{}“ – das täte es jetzt", &[s])).unwrap_or_else(|| tr("Halten (oder Rechtsklick) …").into());
    let paper = crate::widgets::pointer(container(text(said).size(13).color(Color::from_rgb8(0x6B, 0x72, 0x80))).center_x(Length::Fill).center_y(140).style(|_: &Theme| container::Style {
        background: Some(p().paper.into()),
        border: Border { radius: 10.0.into(), ..Default::default() },
        ..Default::default()
    }))
    .on_right(|at| hm(Msg::Try(Some(at))));
    let tryit = column![text(tr("Ausprobieren: halte einen Finger auf das Papier")).size(12).color(p().muted), named(paper.into(), "try")].spacing(8);
    column![styles, container(list).padding([6, 0]).width(Length::Fill).style(theme::group), container(tryit).padding(12).width(Length::Fill).style(theme::group)].spacing(12).into()
}

/// A tile picked (filled in the accent, a check) or not (an outline), as Android's CheckBox.
fn check_box<'a>(on: bool) -> Element<'a, Message> {
    let inner: Element<'a, Message> = if on { ui::glyph(Glyph::Check, p().on_accent, 14.0) } else { Space::new().into() };
    container(inner)
        .center(22)
        .style(move |_: &Theme| container::Style {
            background: on.then(|| p().accent.into()),
            border: Border { color: if on { p().accent } else { p().muted }, width: 1.5, radius: 6.0.into() },
            ..Default::default()
        })
        .into()
}

/// The menu tried on the settings' paper (over the settings, at the point it was asked for):
/// its tiles only say what they would do. A layer of its own (a click beside it closes it).
pub fn try_layer(app: &App) -> Option<Element<'_, Message>> {
    let at = app.hold.trying?;
    let style = Style::from_key(&app.settings.hold_menu);
    let tiles = mine(app);
    let s = Spot { paste: false, ..Spot::plain() };
    let shown = hold::shown(&tiles, &s);
    let page = Some(trf("Seite {}", &[&2]));
    let el: Element<'_, Message> = if app.hold.more {
        more_menu(hold::more(&tiles, &s), page, false, None)
    } else {
        match style {
            Style::Card => card(app, &shown, false, page, false, !hold::more(&tiles, &s).is_empty()),
            Style::Bar => bar(app, &shown, false, page, false, true),
            Style::Ring => ring(app, &hold::ring(&tiles, &s), false, page, false),
        }
    };
    // Its tiles only say what they would do.
    let el = el.map(move |m| match m {
        Message::Hold(Msg::Tile(t)) => Message::Hold(Msg::Tried(label(t, false).to_string())),
        Message::Hold(Msg::Paste) => Message::Hold(Msg::Tried(tr("Einfügen").to_string())),
        Message::Hold(Msg::Page(a)) => Message::Hold(Msg::Tried(match a {
            PageAct::Menu => trf("Seite {}", &[&2]),
            PageAct::New => theme::word("new_page"),
            PageAct::Mark => theme::word("bookmark"),
            PageAct::Turn => theme::word("rotate"),
        })),
        other => other,
    });
    let placed: Element<'_, Message> = if style == Style::Ring && !app.hold.more { pinned(app, el, at) } else { crate::widgets::popup(Rectangle::new(at, Size::new(1.0, 1.0)), el).into() };
    Some(stack![crate::widgets::dismiss(hm(Msg::Try(None))), placed].into())
}

/// A small picture of a hold menu (the settings' choice).
struct Picture {
    style: Style,
}

impl canvas::Program<Message> for Picture {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        f.fill(&canvas::Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 8.0.into()), p().paper);
        let grid = Color::from_rgb8(0xDD, 0xE2, 0xEA);
        let mut x = 8.0;
        while x < w {
            f.stroke(&canvas::Path::line(Point::new(x, 0.0), Point::new(x, h)), canvas::Stroke::default().with_color(grid).with_width(1.0));
            x += 8.0;
        }
        let mut y = 8.0;
        while y < h {
            f.stroke(&canvas::Path::line(Point::new(0.0, y), Point::new(w, y)), canvas::Stroke::default().with_color(grid).with_width(1.0));
            y += 8.0;
        }
        let (dark, tile, accent) = (Color::from_rgb8(0x17, 0x17, 0x1A), Color::from_rgb8(0x3A, 0x3A, 0x40), p().accent);
        let c = Point::new(w / 2.0, h / 2.0);
        let u = w.min(h) / 100.0;
        let rr = |f: &mut canvas::Frame, x: f32, y: f32, ww: f32, hh: f32, r: f32, col: Color| f.fill(&canvas::Path::rounded_rectangle(Point::new(x, y), Size::new(ww, hh), r.into()), col);
        match self.style {
            Style::Bar => {
                rr(&mut f, c.x - 42.0 * u, c.y - 9.0 * u, 84.0 * u, 18.0 * u, 9.0 * u, dark);
                rr(&mut f, c.x - 39.0 * u, c.y - 6.0 * u, 20.0 * u, 12.0 * u, 6.0 * u, accent);
                for i in 0..5 {
                    rr(&mut f, c.x - 15.0 * u + i as f32 * 11.0 * u, c.y - 5.0 * u, 8.0 * u, 10.0 * u, 2.0 * u, tile);
                }
            }
            Style::Ring => {
                f.stroke(&canvas::Path::circle(c, 40.0 * u), canvas::Stroke::default().with_color(dark).with_width(24.0 * u));
                let arc = canvas::Path::new(|b| b.arc(canvas::path::Arc { center: c, radius: 40.0 * u, start_angle: iced::Radians(-0.38), end_angle: iced::Radians(0.38) }));
                f.stroke(&arc, canvas::Stroke::default().with_color(accent).with_width(24.0 * u));
            }
            Style::Card => {
                rr(&mut f, c.x - 30.0 * u, c.y - 38.0 * u, 60.0 * u, 76.0 * u, 7.0 * u, dark);
                rr(&mut f, c.x - 26.0 * u, c.y - 34.0 * u, 52.0 * u, 14.0 * u, 4.0 * u, accent);
                for r in 0..2 {
                    for k in 0..3 {
                        rr(&mut f, c.x - 26.0 * u + k as f32 * 18.0 * u, c.y - 15.0 * u + r as f32 * 18.0 * u, 15.0 * u, 15.0 * u, 3.0 * u, tile);
                    }
                }
            }
        }
        vec![f.into_geometry()]
    }
}
