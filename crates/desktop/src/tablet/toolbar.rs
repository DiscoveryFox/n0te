//! n0te Tablet's pens in the editor's bar, as the Android app's ToolGroup: pen, marker, bucket,
//! eraser, selection, laser, text, the current palette's six colours, four widths, the favourite
//! pens; and the menus they open (a second click or a right click — Android's long press): the
//! pen (type, line, the fountain pen's character), the eraser, the selection, the bucket, the
//! instruments, a width, the palettes. A selection's actions float over the page beside it.

use iced::widget::{Space, canvas, column, container, mouse_area, row, stack, text};
use iced::{Alignment, Border, Color, Element, Length, Padding, Point, Rectangle, Renderer, Size, Theme, mouse};
use n0te_core::pens::{self, Nib, PenType};

use super::{EraserMode, FountainSet, MAX_FAVOURITES, Msg, Tablet, Tool};
use crate::app::{App, Message};
use crate::editor::{self, Menu};
use crate::i18n::{tr, trf};
use crate::pages::argb;
use crate::theme::{self, p};
use crate::ui::{self, Glyph};
use crate::widgets::{self, anchored};

fn msg(m: Msg) -> Message {
    Message::Tablet(m)
}

fn open(m: Menu, at: Rectangle) -> Message {
    Message::Chrome(editor::Msg::Open(m, at))
}

fn hover() -> Message {
    Message::Chrome(editor::Msg::Hover)
}

/// A tool in the bar, by name ("pen", "marker", "fill", "eraser", "select", "laser", "text",
/// "color-0", "width-0", …): tests find them by it.
pub fn tool_id(name: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-tool-{name}"))
}

pub fn pen_label(p: PenType) -> &'static str {
    match p {
        PenType::Fountain => tr("Füller"),
        PenType::Ballpoint => tr("Kugelschreiber"),
        PenType::Pencil => tr("Bleistift"),
        PenType::Brush => tr("Pinsel"),
    }
}

/// The pen's short name under its sample in the pen menu.
fn pen_short(p: PenType) -> &'static str {
    if p == PenType::Ballpoint { tr("Kugelschr.") } else { pen_label(p) }
}

// --- the tool group ---------------------------------------------------------------------------

/// The widths of the bar's pieces (px), to know whether everything fits one bar.
const TOOL: f32 = 38.0;
const WIDE: f32 = 44.0;
const GAP: f32 = 2.0;
const DIVIDER: f32 = 13.0;

/// How wide pen-tool item `id` of the bar is (px; None: not one of the pens'), as many colours
/// and widths as the bar shows; the favourites with every one there is (a page of them) and "+",
/// so the bar keeps its rows (and its height) whatever tool is picked.
pub fn item_w(t: &Tablet, bar: &n0te_core::toolbar::Bar, id: &str) -> Option<f32> {
    let favs = t.favourites.len().min(super::FAVOURITES_PAGE) as f32;
    Some(match id {
        "pen" | "marker" | "laser" | "text" => TOOL,
        "eraser" | "select" => WIDE,
        "colors" => f32::from(bar.colors) * 30.0,
        "widths" => f32::from(bar.widths) * (32.0 + GAP) - GAP,
        "favourites" => favs * (32.0 + GAP) + TOOL,
        _ => return None,
    })
}

/// The eraser's icon: the area mode carries a small ring at its foot.
fn eraser_icon<'a>(area: bool, tint: Color) -> Element<'a, Message> {
    let base: Element<'a, Message> = container(ui::glyph(Glyph::Eraser, tint, 22.0)).width(22).height(22).into();
    if !area {
        return base;
    }
    let ring_color = if tint == p().chrome { tint } else { p().accent };
    let ring = container(Space::new()).width(9).height(9).style(move |_: &Theme| container::Style { border: Border { color: ring_color, width: 1.5, radius: 4.5.into() }, ..Default::default() });
    stack![base, container(ring).padding(Padding { left: 20.0, top: 15.0, ..Padding::ZERO })].into()
}

/// The selection tool's icon: the lasso, or the space tool while that is the way it selects.
fn select_icon<'a>(tool: Tool, tint: Color) -> Element<'a, Message> {
    match tool {
        Tool::Space => ui::glyph(Glyph::Space, tint, 22.0),
        Tool::Rect => canvas::Canvas::new(DashedBox(tint)).width(22).height(22).into(),
        Tool::Snip => ui::glyph(Glyph::Crop, tint, 22.0),
        _ => ui::glyph(Glyph::Lasso, tint, 22.0),
    }
}

/// The rectangle selection's icon: a dashed box (as on the tablet).
struct DashedBox(Color);

impl canvas::Program<Message> for DashedBox {
    type State = ();

    fn draw(&self, _state: &(), renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let rect = canvas::Path::rectangle(Point::new(2.5, 4.0), Size::new(bounds.width - 5.0, bounds.height - 8.0));
        frame.stroke(&rect, canvas::Stroke { line_dash: canvas::LineDash { segments: &[4.0, 2.5], offset: 0 }, ..canvas::Stroke::default().with_color(self.0).with_width(1.7) });
        vec![frame.into_geometry()]
    }
}

/// A favourite pen's mark (core n0te_core::pens::favourite_line): the line it draws, small.
struct FavouriteLine {
    marker: bool,
    pen: PenType,
    color: u32,
    width: f32,
    dash: u8,
}

impl canvas::Program<Message> for FavouriteLine {
    type State = ();

    fn draw(&self, _state: &(), renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let look = pens::favourite_line(self.marker, self.pen, self.width, self.dash);
        let color = Color { a: look.alpha, ..argb(self.color | 0xFF00_0000) };
        let k = bounds.width / 24.0;
        for seg in look.segments {
            let line = canvas::Path::line(Point::new(seg.0 * k, seg.1 * k), Point::new(seg.2 * k, seg.3 * k));
            let cap = if self.marker { canvas::LineCap::Butt } else { canvas::LineCap::Round };
            frame.stroke(&line, canvas::Stroke::default().with_color(color).with_width((seg.4 * k).max(0.8)).with_line_cap(cap));
        }
        vec![frame.into_geometry()]
    }
}

/// A favourite: a pen as a short line it draws — its colour, about its width, its kind (the
/// fountain pen and the brush swell and taper, the ballpoint is even, the pencil grainy, the
/// marker a flat see-through band) and its line (dashed, dotted, dash-dot) — another tool as its
/// icon (the bucket in its colour), ringed when it is the tool in use.
fn favourite<'a>(_t: &Tablet, f: super::Favourite, on: bool, i: usize) -> Element<'a, Message> {
    use super::Favourite as F;
    let mark: Element<'a, Message> = match f {
        F::Pen { marker, pen, color, width, dash } => canvas(FavouriteLine { marker, pen, color, width, dash }).width(26).height(26).into(),
        F::Eraser { area, .. } => container(eraser_icon(area, p().text)).padding(Padding { right: if area { 4.0 } else { 0.0 }, ..Padding::ZERO }).into(),
        F::Select(tool) => select_icon(tool, p().text),
        F::Laser => ui::glyph(Glyph::Laser, p().text, 20.0),
        F::Fill { color, hatch } => {
            let c = argb(color | 0xFF00_0000);
            ui::glyph(Glyph::Bucket, if hatch { Color { a: 0.75, ..c } } else { c }, 20.0)
        }
    };
    let b = iced::widget::button(container(mark).center(32))
        .padding(0)
        .width(32)
        .height(32)
        .on_press(msg(Msg::Favourite(i)))
        .style(move |_: &Theme, status| iced::widget::button::Style {
            background: Some((if on { theme::alpha(p().text, 0.18) } else if matches!(status, iced::widget::button::Status::Hovered) { theme::alpha(p().text, 0.08) } else { Color::TRANSPARENT }).into()),
            border: Border { color: if on { p().text } else { theme::alpha(p().muted, 0.5) }, width: 1.0, radius: 16.0.into() },
            ..Default::default()
        });
    // A right click or a held finger lets go of it.
    crate::widgets::pointer(b).on_right(move |_| msg(Msg::RemoveFavourite(i))).into()
}

/// A pen-tool item of the bar by its id (core toolbar.rs; as the Android app's ToolGroup): pen,
/// marker, eraser, selection, laser, text, the colours, the widths, the favourites (empty for
/// any other id). A second click on the pen, the eraser or the selection opens its menu, as
/// does a right click on it (and on a colour or a width). There is no bucket: a colour dragged
/// out of the bar into a closed area fills it.
pub fn tool_item<'a>(app: &'a App, id: &str) -> Vec<Element<'a, Message>> {
    let t = &app.tablet;
    let menu = app.chrome.menu.map(|(m, _)| m);
    let mut out: Vec<Element<'a, Message>> = Vec::new();
    let tip = |e: Element<'static, Message>, label: &'static str| widgets::tip(e, label);
    match id {
        "pen" => {
            let pen_on = t.tool == Tool::Pen;
            out.push(tip(
                anchored(container(ui::tool(Glyph::Pen, pen_on, true).on_press(hover())).id(tool_id("pen")), move |b| if pen_on { open(Menu::Pen, b) } else { msg(Msg::Tool(Tool::Pen)) }).on_hold(|b| open(Menu::Pen, b)).into(),
                tr("Stift · nochmal klicken: Stiftart"),
            ));
        }
        "marker" => out.push(tip(container(ui::tool(Glyph::Marker, t.tool == Tool::Marker, true).on_press(msg(Msg::Tool(Tool::Marker)))).id(tool_id("marker")).into(), tr("Marker"))),
        "eraser" => {
            let eraser_on = t.tool == Tool::Eraser;
            let tint = if eraser_on { p().chrome } else { p().text };
            out.push(tip(
                anchored(container(ui::round(eraser_icon(t.eraser_mode == EraserMode::Area, tint), WIDE, eraser_on).on_press(hover())).id(tool_id("eraser")), move |b| if eraser_on { open(Menu::Eraser, b) } else { msg(Msg::Tool(Tool::Eraser)) })
                    .on_hold(|b| open(Menu::Eraser, b))
                    .into(),
                tr("Radierer"),
            ));
        }
        "select" => {
            let select_on = matches!(t.tool, Tool::Lasso | Tool::Rect | Tool::Snip | Tool::Space);
            let tint = if select_on { p().chrome } else { p().text };
            let last = app.chrome.select_last.unwrap_or(Tool::Lasso);
            let shown = if select_on { t.tool } else { last };
            out.push(tip(
                anchored(container(ui::round(select_icon(shown, tint), WIDE, select_on).on_press(hover())).id(tool_id("select")), move |b| {
                    if select_on { open(Menu::Select, b) } else { msg(Msg::Tool(last)) }
                })
                .on_hold(|b| open(Menu::Select, b))
                .into(),
                tr("Auswahl"),
            ));
        }
        // The laser: chosen, a click opens its look (colour, size, trail), as does a right click;
        // while strokes it keeps show (trails that stay), a click lets go of them first.
        "laser" => {
            let laser_on = t.tool == Tool::Laser;
            let held = laser_on && app.laser_held();
            out.push(tip(
                anchored(container(ui::tool(Glyph::Laser, laser_on, true).on_press(hover())).id(tool_id("laser")), move |b| if held { msg(Msg::LaserClear) } else if laser_on { open(Menu::Laser, b) } else { msg(Msg::Tool(Tool::Laser)) }).on_hold(|b| open(Menu::Laser, b)).into(),
                tr("Laser · nochmal klicken: Farbe, Größe, Spur"),
            ))
        }
        "text" => out.push(tip(container(ui::tool(Glyph::Text, t.tool == Tool::Text, true).on_press(msg(Msg::Tool(Tool::Text)))).id(tool_id("text")).into(), tr("Text: tippen schreibt"))),
        // Colours (as many as the bar shows): a click picks, a right click opens the palettes
        // (the menu says which colour), dragged out into a closed area a colour fills it, a
        // swipe sideways across them switches the palette (as on the tablet).
        "colors" => {
            let set = t.set();
            let pal = set.colors();
            let mut colors = row![].spacing(0).align_y(Alignment::Center);
            for (i, c) in pal.iter().enumerate().take(usize::from(app.settings.toolbar.colors)) {
                let on = i == set.color && set.free.is_none() && matches!(t.tool, Tool::Pen | Tool::Marker) || (menu == Some(Menu::Color(i)));
                let rgb = *c & 0x00FF_FFFF;
                let swatch = anchored(ui::swatch(argb(*c | 0xFF00_0000), on).on_press(msg(Msg::Color(i))), |_| hover()).on_hold(move |b| open(Menu::Color(i), b));
                let dragged = widgets::drag_source(swatch, move |at| Message::Chrome(crate::editor::Msg::ColorDrag(rgb, at)), move |at| Message::Chrome(crate::editor::Msg::ColorDrop(rgb, at)));
                colors = colors.push(tip(container(dragged).id(tool_id(&format!("color-{i}"))).into(), tr("Farbe · in eine umrandete Fläche ziehen füllt sie")));
            }
            let n = set.palettes.len();
            let at = set.palette % n;
            out.push(widgets::swipe(colors, move |d| msg(Msg::Palette(if d < 0 { (at + 1) % n } else { (at + n - 1) % n }))).into());
        }
        // Widths (as many as the bar shows): a click picks, a right click opens its slider.
        "widths" => {
            let set = t.set();
            for (i, w) in set.widths.iter().enumerate().take(usize::from(app.settings.toolbar.widths)) {
                out.push(container(anchored(ui::width_dot(*w, i == set.width && set.free_width.is_none()).on_press(msg(Msg::Width(i))), |_| hover()).on_hold(move |b| open(Menu::Width(i), b))).id(tool_id(&format!("width-{i}"))).into());
            }
        }
        // Favourites: a click picks one, a right click lets it go, "+" keeps the tool as it is now.
        // Six to a page; a swipe across them pages on (dots under them say where).
        "favourites" => {
            let now = t.current_favourite();
            let addable = now.is_some_and(|f| !t.favourites.contains(&f)) && t.favourites.len() < MAX_FAVOURITES;
            let (page, pages) = t.favourite_pages();
            let first = page * super::FAVOURITES_PAGE;
            let mut favs = row![].spacing(GAP).align_y(Alignment::Center);
            for (i, f) in t.favourites.iter().enumerate().skip(first).take(super::FAVOURITES_PAGE) {
                favs = favs.push(favourite(t, *f, now == Some(*f), i));
            }
            if pages > 1 {
                let mut dots = row![].spacing(4);
                for k in 0..pages {
                    let c = if k == page { p().accent } else { p().border };
                    dots = dots.push(container(Space::new()).width(4).height(4).style(move |_: &Theme| container::Style { background: Some(c.into()), border: Border { radius: 2.0.into(), ..Default::default() }, ..Default::default() }));
                }
                let paged = column![favs, dots].spacing(1).align_x(Alignment::Center);
                out.push(container(widgets::swipe(paged, |d| msg(Msg::FavouritePage(if d < 0 { 1 } else { -1 })))).id(tool_id("favourites")).into());
            } else if !t.favourites.is_empty() {
                out.push(container(favs).id(tool_id("favourites")).into());
            }
            // "+" keeps its place while it can't be used (another tool): the bar doesn't shift.
            if addable {
                out.push(tip(container(ui::tool(Glyph::Favorite, false, true).on_press(msg(Msg::AddFavourite))).id(tool_id("favourite")).into(), tr("Als Favorit merken · Rechtsklick entfernt")));
            } else {
                out.push(Space::new().width(TOOL).height(TOOL).into());
            }
        }
        _ => {}
    }
    out
}

// --- the menus --------------------------------------------------------------------------------

/// The menu `m` of the tool group (None: not one of the pens' menus).
pub fn menu(app: &App, m: Menu) -> Option<Element<'_, Message>> {
    let t = &app.tablet;
    Some(match m {
        Menu::Pen => pen_menu(t),
        Menu::Eraser => eraser_menu(t),
        Menu::Select => select_menu(t),
        Menu::Instrument => instrument_menu(t, app.chrome.sub),
        Menu::Angle => ui::compact(angle_items(t)),
        Menu::Line => line_menu(app),
        Menu::Arrows => arrow_menu(),
        Menu::Width(i) => width_menu(t, i),
        Menu::Color(i) => color_menu(app, i),
        _ => return None,
    })
}

/// The pen menu: the four pens with a sample each, the line (not for pencils), the fountain
/// pen's character (pressure, tempo, nib, tapering), Mitwandern.
fn pen_menu(t: &Tablet) -> Element<'_, Message> {
    let ink = argb(t.inks[0].ink() | 0xFF00_0000);
    let w = t.inks[0].width_now();
    let mut pens_row = row![].spacing(6);
    for pt in PenType::ALL {
        let on = t.pen == pt && t.tool == Tool::Pen;
        let content = column![sample(pt, ink, w, 70.0, 26.0, &t.fountain), text(pen_short(pt)).size(12).color(p().text).wrapping(text::Wrapping::None)].spacing(4).align_x(Alignment::Center);
        pens_row = pens_row.push(
            iced::widget::button(container(content).center_x(Length::Fill))
                .padding([8, 0])
                .width(Length::Fill)
                .on_press(msg(Msg::Pen(pt)))
                .style(move |_: &Theme, status| {
                    let r = theme::s().button.min(12.0);
                    let bg = if on { Some(if theme::s().fill == theme::Fill::Tonal { ui::tonal() } else { p().surface_2 }) } else if matches!(status, iced::widget::button::Status::Hovered) { Some(theme::alpha(p().text, 0.06)) } else { None };
                    iced::widget::button::Style { background: bg.map(Into::into), border: Border { color: if on { p().accent } else { Color::TRANSPARENT }, width: if on { 1.5 } else { 0.0 }, radius: r.into() }, ..Default::default() }
                }),
        );
    }
    let mut col = column![ui::section(tr("Stift")), container(pens_row).padding([0, 12])];
    if t.pen != PenType::Pencil {
        let mut dashes = row![].spacing(6);
        for (d, label) in [(0u8, "────"), (1, "─ ─ ─"), (2, "· · · ·"), (3, "─ · ─")] {
            dashes = dashes.push(iced::widget::button(text(label).size(theme::label_size()).font(theme::label_font()).wrapping(text::Wrapping::None)).padding(theme::pad()).on_press(msg(Msg::Dash(d))).style(ui::btn_style(if t.dash == d { ui::Kind::Selected } else { ui::Kind::Secondary })));
        }
        col = col.push(ui::divider()).push(ui::section(tr("Linie"))).push(container(dashes).padding([0, 12]));
    }
    if t.pen == PenType::Fountain {
        let f = &t.fountain;
        let opt = |label: &str, v: f32, range: std::ops::RangeInclusive<f32>, set: fn(f32) -> FountainSet| {
            container(row![text(label.to_string()).size(13).width(60), ui::slider(range, v, move |x| msg(Msg::Fountain(set(x))))].align_y(Alignment::Center)).padding([0, 16]).height(40)
        };
        let mut nibs = row![].spacing(5);
        for (n, l) in [(Nib::Round, tr("Rund")), (Nib::Oblique, tr("Schräg")), (Nib::Flat, tr("Breit"))] {
            nibs = nibs.push(ui::small_choice(l, f.nib == n).on_press(msg(Msg::Fountain(FountainSet::Nib(n)))));
        }
        col = col
            .push(ui::divider())
            .push(ui::section(tr("Füller")))
            .push(container(sample(PenType::Fountain, ink, w, 348.0, 48.0, f)).padding([2, 16]))
            .push(opt(tr("Druck"), f.sensitivity, 0.2..=0.95, FountainSet::Sensitivity))
            .push(opt(tr("Tempo"), f.speed, 0.0..=1.0, FountainSet::Speed))
            .push(container(row![text(tr("Feder")).size(13).width(60), nibs].align_y(Alignment::Center)).padding(Padding { top: 4.0, right: 12.0, bottom: 6.0, left: 16.0 }))
            .push(
                iced::widget::button(row![text(tr("Spitz beginnen und enden")).size(13).width(Length::Fill), ui::switch(f.taper)].align_y(Alignment::Center))
                    .padding(Padding { top: 2.0, right: 16.0, bottom: 8.0, left: 16.0 })
                    .width(Length::Fill)
                    .on_press(msg(Msg::Fountain(FountainSet::Taper(!f.taper))))
                    .style(ui::item_style(false)),
            );
    }
    // The desktop's own: zoomed in, a lift at the right moves the page on.
    col = col.push(ui::divider()).push(
        iced::widget::button(row![text(tr("Mitwandern beim Schreiben")).size(13).width(Length::Fill), ui::switch(t.write_flow)].align_y(Alignment::Center))
            .padding([4, 16])
            .width(Length::Fill)
            .on_press(msg(Msg::WriteFlow(!t.write_flow)))
            .style(ui::item_style(false)),
    );
    col = col.push(Space::new().height(4));
    ui::menu(380.0, vec![col.into()])
}

/// The eraser: whole strokes or only what it touches, and its size.
fn eraser_menu(t: &Tablet) -> Element<'_, Message> {
    let area = t.eraser_mode == EraserMode::Area;
    let size = t.eraser_size;
    let ring = (size * 1.6).clamp(4.0, 44.0);
    let dot = container(container(Space::new()).width(ring).height(ring).style(move |_: &Theme| container::Style { border: Border { color: p().text, width: 1.5, radius: (ring / 2.0).into() }, ..Default::default() })).center(44);
    ui::menu(
        400.0,
        vec![
            ui::section(tr("Radierer")),
            ui::check_row(tr("Ganze Striche"), tr("Ein Strich verschwindet, sobald du ihn berührst"), !area, msg(Msg::EraserMode(EraserMode::Stroke))),
            ui::check_row(tr("Nur Bereich"), tr("Nur was unter dem Radierer liegt, wie ein echter Radiergummi"), area, msg(Msg::EraserMode(EraserMode::Area))),
            ui::divider(),
            ui::section(tr("Größe")),
            container(row![dot, ui::slider(3.0..=60.0, size, |v| msg(Msg::EraserSize(v))), text(format!("{} px", size.round())).size(12).font(theme::meta_font()).width(64)].spacing(8).align_y(Alignment::Center)).padding([0, 16]).into(),
            ui::note(tr("Gilt auch für die Taste am Stift.")),
        ],
    )
}

/// The selection: the lasso, or putting space into a page.
fn select_menu(t: &Tablet) -> Element<'_, Message> {
    ui::menu(
        400.0,
        vec![
            ui::section(tr("Auswahl")),
            ui::item(Glyph::Lasso, tr("Lasso"), (t.tool == Tool::Lasso).then_some("✓"), msg(Msg::Tool(Tool::Lasso))),
            ui::item(Glyph::Page, tr("Rechteck"), (t.tool == Tool::Rect).then_some("✓"), msg(Msg::Tool(Tool::Rect))),
            ui::item(Glyph::Crop, tr("Ausschnitt"), (t.tool == Tool::Snip).then_some("✓"), msg(Msg::Tool(Tool::Snip))),
            ui::item(Glyph::Space, tr("Platz einfügen"), (t.tool == Tool::Space).then_some("✓"), msg(Msg::Tool(Tool::Space))),
        ],
    )
}

/// The bucket: a see-through tint, or hatching.
/// The instrument's name.
/// The instrument's icon (the ruler button shows the one picked).
pub fn instrument_glyph(k: u8) -> Glyph {
    match k {
        1 => Glyph::SetSquare,
        2 => Glyph::Protractor,
        3 => Glyph::Compass,
        _ => Glyph::Ruler,
    }
}

fn instrument_label(k: u8) -> &'static str {
    match k {
        1 => tr("Geodreieck"),
        2 => tr("Winkelmesser"),
        3 => tr("Zirkel"),
        _ => tr("Lineal"),
    }
}

/// The instruments (0.53.0): the four as icons on top (the one on the page chosen), its angle
/// (not the compass's), "An Ansicht anpassen", the opacity in a smaller menu (`sub` "opacity").
/// How to use one is said the first time it comes onto the page (App::instrument_hint).
fn instrument_menu<'a>(t: &'a Tablet, sub: Option<&'static str>) -> Element<'a, Message> {
    let (lo, hi) = (n0te_core::instruments::OPACITY_MIN, n0te_core::instruments::OPACITY_MAX);
    let opacity = format!("{:.0} %", t.instrument_opacity * 100.0);
    if sub == Some("opacity") {
        // How see-through the body is: more to see what is under it, less to see the instrument.
        let slider = row![ui::slider(lo..=hi, t.instrument_opacity, move |v| msg(Msg::InstrumentOpacity(v))), text(opacity).size(12).font(theme::meta_font()).width(52)].spacing(10).align_y(Alignment::Center);
        return ui::compact(vec![ui::back_item(tr("Deckkraft"), Message::Chrome(editor::Msg::Sub(None))), container(slider).padding([0, 16]).into()]);
    }
    let laid = t.ruler.is_some() || t.compass.is_some();
    let cells: Vec<Element<'a, Message>> = (0..4u8).map(|k| container(ui::icon_cell(instrument_glyph(k), instrument_label(k), laid && t.instrument == k, false, Some(msg(Msg::Instrument(k))))).id(tool_id(&format!("instrument-{k}"))).into()).collect();
    let mut items = vec![ui::icon_row(cells)];
    if let Some((_, r)) = t.ruler {
        items.push(ui::divider());
        items.extend(angle_items(t));
        items.push(ui::divider());
        // Its size: whole in the view again (far zoomed in it is larger than the screen).
        let size = format!("{:.0} %", r.size() * 100.0);
        items.push(ui::item(Glyph::Maximize, tr("An Ansicht anpassen"), Some(size.as_str()), msg(Msg::InstrumentFit)));
    } else {
        items.push(ui::divider());
    }
    items.push(container(ui::item_more(Glyph::Marker, tr("Deckkraft"), Some(opacity.as_str()), Message::Chrome(editor::Msg::Sub(Some("opacity"))))).id(tool_id("instrument-opacity")).into());
    ui::compact(items)
}

/// The instrument's angle (its menu, a finger tap on it): − / the degrees, typed / +, and the
/// usual angles at one tap (180° for the protractor), 264 px wide. It turns about its point (the
/// Geodreieck's 0) at once.
fn angle_items(t: &Tablet) -> Vec<Element<'_, Message>> {
    let Some((_, r)) = t.ruler else { return Vec::new() };
    let deg = r.shown_degrees();
    let field = iced::widget::text_input("0", &t.angle_text)
        .id(tool_id("angle"))
        .on_input(|s| msg(Msg::AngleText(s)))
        .on_submit(Message::Chrome(editor::Msg::Close))
        .padding([7, 8])
        .size(15)
        .font(theme::meta_font())
        .align_x(Alignment::End)
        .style(theme::field);
    let step = row![
        ui::glyph(Glyph::Protractor, theme::alpha(p().text, 0.85), 19.0),
        text(tr("Winkel")).size(14).wrapping(text::Wrapping::None).width(Length::Fill),
        step_btn("−", msg(Msg::Angle(deg as f32 - 1.0))),
        row![field, text("°").size(15).font(theme::meta_font()).color(p().text)].spacing(2).align_y(Alignment::Center).width(70),
        step_btn("+", msg(Msg::Angle(deg as f32 + 1.0))),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .padding(Padding { top: 2.0, right: 8.0, bottom: 2.0, left: 16.0 });
    let usual: Vec<i32> = if t.instrument == 2 { vec![0, 30, 45, 60, 90, 180] } else { vec![0, 30, 45, 60, 90] };
    let labels: Vec<String> = usual.iter().map(|a| format!("{a}°")).collect();
    let names: Vec<&str> = labels.iter().map(String::as_str).collect();
    let at = usual.iter().position(|a| *a == deg).unwrap_or(usize::MAX);
    let ids = |i: usize| tool_id(&format!("angle-{}", [0, 30, 45, 60, 90, 180][i.min(5)]));
    vec![step.into(), ui::seg(&names, at, move |i| msg(Msg::Angle(usual[i] as f32)), Some(&ids))]
}

/// A round − or + of the angle row, as the zoom's (ui::stepper).
fn step_btn<'a>(label: &str, m: Message) -> Element<'a, Message> {
    iced::widget::button(container(text(label.to_string()).size(18).color(p().text)).center(34))
        .padding(0)
        .width(34)
        .height(34)
        .on_press(m)
        .style(|_: &Theme, status| {
            let lit = matches!(status, iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed);
            iced::widget::button::Style { background: Some(if lit { theme::alpha(p().text, 0.12) } else { p().surface_2 }.into()), border: Border { radius: 17.0.into(), ..Default::default() }, ..Default::default() }
        })
        .into()
}

/// A line width as pens are sold: "0,35 mm", "1,2 mm".
fn pen_mm(pt: f32) -> String {
    let mm = pt * 0.3528;
    format!("{} mm", crate::i18n::number(mm, if mm < 1.0 { 2 } else { 1 }))
}

/// Width `i`: a sample and its slider.
fn width_menu(t: &Tablet, i: usize) -> Element<'_, Message> {
    let w = t.set().widths[i % 4];
    // The marker's width as the marker draws it (wide, see-through), the pen's as the pen.
    let (pen, ink, shown) = if t.marker_shown() { (PenType::Ballpoint, Color { a: 0.45, ..argb(t.ink()) }, w * pens::MARKER_WIDTH_MUL / PenType::Ballpoint.width_mul()) } else { (t.pen, argb(t.ink() | 0xFF00_0000), w) };
    ui::menu(
        400.0,
        vec![
            ui::section(&format!("{} {}", tr("Strichstärke"), i + 1)),
            container(sample(pen, ink, shown, 368.0, 44.0, &t.fountain)).padding([6, 16]).into(),
            container(row![ui::slider(0.0..=1.0, pens::width_to_slider(w), move |v| msg(Msg::SetWidth(i, pens::slider_to_width(v)))), text(pen_mm(w)).size(12).font(theme::meta_font()).width(72)].spacing(10).align_y(Alignment::Center)).padding([0, 16]).into(),
        ],
    )
}

/// Colour slot `slot` of the palette shown (the pen's or the marker's), as on the tablet. Left
/// the colour itself: saturation × brightness, the hue, old | new with its hex, "Übernehmen".
/// Right the palette (its six slots: a click edits that one; a swipe or the arrows switch the
/// palette; "Palette zurücksetzen"), presets and recent colours (a click applies). Below how a
/// colour dragged into an area fills it. One column in a narrow window.
fn color_menu(app: &App, slot: usize) -> Element<'_, Message> {
    let t = &app.tablet;
    let set = t.set();
    let old = set.slot(slot);
    let (h, sat, v) = t.color_edit.filter(|e| e.slot == slot && e.from == old && e.marker == t.marker_shown() && e.palette == set.palette).map_or_else(|| pens::to_hsv(old), |e| (e.h, e.s, e.v));
    let cur = pens::from_hsv(h, sat, v);
    let wide = app.window.width >= 620.0;
    let pw = if wide { 260.0 } else { 308.0 };
    let edit = move |h: f32, s: f32, v: f32| msg(Msg::ColorHsv(slot, h, s, v));
    // The picker.
    let pad = canvas(SvPad { h, s: sat, v, slot }).width(pw).height(150);
    let hue = canvas(HueBar { h, s: sat, v, slot }).width(pw).height(22);
    let (oh, os, ov) = pens::to_hsv(old);
    let half = |c: u32, left: bool| container(Space::new()).width(28).height(32).style(move |_: &Theme| container::Style { background: Some(argb(c | 0xFF00_0000).into()), border: Border { radius: if left { iced::border::Radius::default().left(16.0) } else { iced::border::Radius::default().right(16.0) }, ..Default::default() }, ..Default::default() });
    let compare = row![iced::widget::button(half(old, true)).padding(0).on_press(edit(oh, os, ov)).style(|_: &Theme, _| iced::widget::button::Style::default()), half(cur, false)];
    let compare = container(compare).style(|_: &Theme| container::Style { border: Border { color: p().border, width: 1.0, radius: 16.0.into() }, ..Default::default() });
    let hex = text(format!("#{:06X}", cur & 0x00FF_FFFF)).size(13).font(iced::Font::MONOSPACE).color(p().text);
    let apply = ui::btn(tr("Übernehmen"), ui::Kind::Primary).on_press(msg(Msg::SetColor(slot, cur)));
    // The pipette: the next touch on a page takes the ink there.
    let pipette = widgets::tip(iced::widget::button(container(ui::glyph(Glyph::Pipette, p().text, 20.0)).center(36)).padding(0).width(36).height(36).on_press(msg(Msg::Pipette(slot))).style(ui::item_style(false)), tr("Farbe aufnehmen"));
    let picker = column![pad, hue, row![compare, hex, Space::new().width(Length::Fill), pipette].spacing(10).align_y(Alignment::Center), container(container(apply).id(tool_id("color-apply"))).align_right(pw)].spacing(10).width(pw);
    // The palette, presets, recent colours.
    let n = set.palettes.len();
    let at = set.palette % n;
    let arrow = |g: &'static str, to: usize| iced::widget::button(container(text(g).size(20).color(p().text)).center(28)).padding(0).width(28).height(28).on_press(msg(Msg::Palette(to))).style(ui::item_style(false));
    let head = row![theme::caption(tr("Palette")), Space::new().width(Length::Fill), arrow("‹", (at + n - 1) % n), text(tr(set.names()[at])).size(13).font(theme::SANS_MEDIUM).wrapping(text::Wrapping::None), arrow("›", (at + 1) % n)].spacing(4).align_y(Alignment::Center);
    let mut slots = row![].spacing(6).align_y(Alignment::Center);
    for (j, c) in set.colors().iter().enumerate() {
        let on = j == slot;
        let c = argb(*c | 0xFF00_0000);
        let d = if on { 26.0 } else { 30.0 };
        let dot = container(Space::new()).width(d).height(d).style(move |_: &Theme| container::Style { background: Some(c.into()), border: Border { color: theme::alpha(p().border, 0.5), width: 1.0, radius: (d / 2.0).into() }, ..Default::default() });
        slots = slots.push(
            iced::widget::button(container(dot).center(36)).padding(0).width(36).height(36).on_press(msg(Msg::EditSlot(j))).style(move |_: &Theme, status| iced::widget::button::Style {
                background: if matches!(status, iced::widget::button::Status::Hovered) { Some(theme::alpha(p().text, 0.08).into()) } else { None },
                border: Border { color: if on { p().text } else { Color::TRANSPARENT }, width: 2.0, radius: 18.0.into() },
                ..Default::default()
            }),
        );
    }
    let slots = widgets::swipe(slots, move |d| msg(Msg::Palette(if d < 0 { (at + 1) % n } else { (at + n - 1) % n })));
    let mut pages = row![].spacing(4);
    for k in 0..n {
        let c = if k == at { p().accent } else { p().border };
        pages = pages.push(container(Space::new()).width(5).height(5).style(move |_: &Theme| container::Style { background: Some(c.into()), border: Border { radius: 2.5.into(), ..Default::default() }, ..Default::default() }));
    }
    let reset = iced::widget::button(text(tr("Palette zurücksetzen")).size(11).color(p().muted)).padding([4, 6]).on_press(msg(Msg::ResetPalette)).style(ui::item_style(false));
    let small = |c: u32| {
        let col = argb(c | 0xFF00_0000);
        let on = c | 0xFF00_0000 == old;
        iced::widget::button(Space::new().width(26).height(26)).padding(0).on_press(msg(Msg::SetColor(slot, c))).style(move |_: &Theme, _| iced::widget::button::Style {
            background: Some(col.into()),
            border: Border { color: if on { p().text } else { theme::alpha(p().border, 0.4) }, width: 2.0, radius: 13.0.into() },
            ..Default::default()
        })
    };
    let mut presets = row![].spacing(6);
    for c in pens::PRESETS {
        presets = presets.push(small(c));
    }
    let mut right = column![head, slots, row![pages, Space::new().width(Length::Fill), reset].align_y(Alignment::Center), theme::caption(tr("Vorlagen")), presets.wrap().vertical_spacing(6)].spacing(6);
    if !t.recent.is_empty() {
        let mut recent = row![].spacing(6);
        for c in t.recent.iter().take(8) {
            recent = recent.push(small(*c));
        }
        right = right.push(container(theme::caption(tr("Zuletzt"))).padding(Padding { top: 4.0, ..Padding::ZERO })).push(recent);
    }
    let body: Element<'_, Message> = if wide { row![picker, right.width(Length::Fill)].spacing(20).into() } else { column![picker, right].spacing(12).into() };
    // The head: the colour, its slot, whose inks.
    let dot = container(Space::new()).width(18).height(18).style(move |_: &Theme| container::Style { background: Some(argb(cur).into()), border: Border { color: p().border, width: 1.0, radius: 9.0.into() }, ..Default::default() });
    let whose = if t.marker_shown() { tr("Marker") } else { tr("Stift") };
    let title = row![dot, text(trf("Farbe {}", &[&(slot + 1)])).size(15).font(theme::SANS_MEDIUM), text(format!("· {whose}")).size(13).color(p().muted)].spacing(10).align_y(Alignment::Center);
    let check = |on: bool| on;
    let fill = row![
        ui::glyph(Glyph::Bucket, p().muted, 18.0),
        theme::caption(tr("Füllen")),
        ui::small_choice(tr("Fläche"), check(!t.fill_hatch)).on_press(msg(Msg::FillHatch(false))),
        ui::small_choice(tr("Schraffur"), check(t.fill_hatch)).on_press(msg(Msg::FillHatch(true))),
        Space::new().width(Length::Fill),
        widgets::tip(iced::widget::button(container(ui::glyph(Glyph::Favorite, p().text, 18.0)).center(34)).padding(0).width(34).height(34).on_press(msg(Msg::AddFillFavourite)).style(ui::item_style(false)), tr("Füllen als Favorit merken")),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    ui::menu(
        if wide { 600.0 } else { 340.0 },
        vec![
            container(title).padding([8, 16]).into(),
            container(body).padding([0, 16]).into(),
            ui::divider(),
            container(fill).padding([0, 16]).into(),
            container(text(tr("Eine Farbe aus der Leiste in eine umrandete Fläche ziehen füllt sie")).size(11).color(p().muted)).padding(Padding { top: 2.0, right: 16.0, bottom: 6.0, left: 16.0 }).into(),
        ],
    )
}

/// The colour menu's saturation (across) × brightness (down) for its hue: a click or a drag
/// (mouse, finger or pen) sets them.
struct SvPad {
    h: f32,
    s: f32,
    v: f32,
    slot: usize,
}

/// A press on a picker and where it is: (x, y) inside `bounds` while it is held.
fn picker_drag(event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor, held: &mut bool) -> Option<Point> {
    use iced::touch::Event as T;
    let at = match event {
        iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
            let p = cursor.position_over(bounds)?;
            *held = true;
            p
        }
        iced::Event::Touch(T::FingerPressed { position, .. }) if bounds.contains(*position) => {
            *held = true;
            *position
        }
        iced::Event::Mouse(mouse::Event::CursorMoved { position }) | iced::Event::Touch(T::FingerMoved { position, .. }) if *held => *position,
        iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) | iced::Event::Touch(T::FingerLifted { .. } | T::FingerLost { .. }) => {
            *held = false;
            return None;
        }
        _ => return None,
    };
    Some(Point::new(((at.x - bounds.x) / bounds.width.max(1.0)).clamp(0.0, 1.0), ((at.y - bounds.y) / bounds.height.max(1.0)).clamp(0.0, 1.0)))
}

impl canvas::Program<Message> for SvPad {
    type State = bool;

    fn update(&self, held: &mut bool, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        let f = picker_drag(event, bounds, cursor, held)?;
        Some(canvas::Action::publish(msg(Msg::ColorHsv(self.slot, self.h, f.x, 1.0 - f.y))).and_capture())
    }

    fn draw(&self, _: &bool, renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        // White → the pure hue across, transparent → black down (as Android's two gradients).
        let across = canvas::gradient::Linear::new(Point::ORIGIN, Point::new(w, 0.0)).add_stop(0.0, Color::WHITE).add_stop(1.0, argb(pens::from_hsv(self.h, 1.0, 1.0)));
        let down = canvas::gradient::Linear::new(Point::ORIGIN, Point::new(0.0, h)).add_stop(0.0, Color::TRANSPARENT).add_stop(1.0, Color::BLACK);
        let card = canvas::Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 12.0.into());
        frame.fill(&card, across);
        frame.fill(&card, down);
        let o = Point::new(self.s * w, (1.0 - self.v) * h);
        frame.fill(&canvas::Path::circle(o, 8.0), argb(pens::from_hsv(self.h, self.s, self.v)));
        frame.stroke(&canvas::Path::circle(o, 11.0), canvas::Stroke::default().with_color(Color::WHITE).with_width(2.5));
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, _: &bool, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if cursor.is_over(bounds) { mouse::Interaction::Crosshair } else { mouse::Interaction::default() }
    }
}

/// The colour menu's hue: a rainbow bar, a click or a drag sets the hue.
struct HueBar {
    h: f32,
    s: f32,
    v: f32,
    slot: usize,
}

impl canvas::Program<Message> for HueBar {
    type State = bool;

    fn update(&self, held: &mut bool, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        let f = picker_drag(event, bounds, cursor, held)?;
        Some(canvas::Action::publish(msg(Msg::ColorHsv(self.slot, f.x * 360.0, self.s, self.v))).and_capture())
    }

    fn draw(&self, _: &bool, renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        let mut rainbow = canvas::gradient::Linear::new(Point::ORIGIN, Point::new(w, 0.0));
        for k in 0..=6 {
            rainbow = rainbow.add_stop(k as f32 / 6.0, argb(pens::from_hsv(k as f32 * 60.0, 1.0, 1.0)));
        }
        frame.fill(&canvas::Path::rounded_rectangle(Point::ORIGIN, bounds.size(), (h / 2.0).into()), rainbow);
        let x = (self.h / 360.0 * w).clamp(h / 2.0, w - h / 2.0);
        frame.stroke(&canvas::Path::circle(Point::new(x, h / 2.0), h / 2.0 - 1.0), canvas::Stroke::default().with_color(Color::WHITE).with_width(2.5));
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, _: &bool, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if cursor.is_over(bounds) { mouse::Interaction::Pointer } else { mouse::Interaction::default() }
    }
}

// --- a pen's sample ---------------------------------------------------------------------------

/// A pen's line on a strip of paper (StrokePreview / PenSample): a wave in its colour, about as
/// wide as it writes, thick and thin as the pen makes it.
fn sample<'a>(pen: PenType, ink: Color, width: f32, w: f32, h: f32, f: &pens::FountainOptions) -> Element<'a, Message> {
    canvas(Sample { pen, ink, width, sensitivity: f.sensitivity, taper: f.taper }).width(w).height(h).into()
}

struct Sample {
    pen: PenType,
    ink: Color,
    width: f32,
    sensitivity: f32,
    taper: bool,
}

impl canvas::Program<Message> for Sample {
    type State = ();

    fn draw(&self, _state: &(), renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let paper = canvas::Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 8.0.into());
        frame.fill(&paper, theme::p().paper);
        let (w, h) = (bounds.width, bounds.height);
        let margin = (w * 0.08).min(22.0);
        let amp = h * 0.22;
        let n = 48;
        let base = (self.width * if h < 30.0 { 1.0 } else { 1.3 }).clamp(1.0, h * 0.4);
        let point = |i: usize| {
            let t = i as f32 / n as f32;
            Point::new(margin + (w - 2.0 * margin) * t, h / 2.0 - amp * (t * std::f32::consts::TAU).sin())
        };
        let alpha = if self.pen == PenType::Pencil { 0.55 } else { 1.0 };
        let color = Color { a: alpha, ..self.ink };
        for i in 0..n {
            let t = (i as f32 + 0.5) / n as f32;
            let slope = (t * std::f32::consts::TAU).cos();
            let k = match self.pen {
                PenType::Fountain => 1.0 - self.sensitivity * 0.6 + self.sensitivity * 0.9 * slope.abs(),
                PenType::Brush => 0.35 + 1.5 * slope.abs(),
                _ => 1.0,
            };
            let ends = if self.taper && matches!(self.pen, PenType::Fountain | PenType::Brush) { (t * 6.0).min((1.0 - t) * 6.0).min(1.0) } else { 1.0 };
            let line = canvas::Path::line(point(i), point(i + 1));
            frame.stroke(&line, canvas::Stroke::default().with_color(color).with_width((base * k * ends).max(0.6)).with_line_cap(canvas::LineCap::Round));
        }
        vec![frame.into_geometry()]
    }
}

// --- the selection's bar ----------------------------------------------------------------------

/// The selection's actions as icons with a small label (Android's SelectionBar).
fn selection_actions() -> [(Glyph, &'static str, Msg); 5] {
    [
        (Glyph::Copy, tr("Kopieren"), Msg::Copy),
        (Glyph::Cut, tr("Ausschneiden"), Msg::Cut),
        (Glyph::Trash, tr("Löschen"), Msg::DeleteSelection),
        // Its part of the page as a picture file (export folder).
        (Glyph::Picture, tr("Als Bild"), Msg::SelectionPicture),
        // Slanted lines of handwriting onto the level.
        (Glyph::Ruler, tr("Begradigen"), Msg::Straighten),
    ]
}

/// The lines' names, and as said after a change ("3 Striche gestrichelt").
pub const LINE_NAMES: [&str; 4] = ["Durchgezogen", "Gestrichelt", "Gepunktet", "Strich-Punkt"];
pub const LINE_DONE: [&str; 4] = ["durchgezogen", "gestrichelt", "gepunktet", "strichpunktiert"];

/// The selection's line: the four lines drawn, the selection's ticked (when its strokes that can
/// have one share it); a word when none can (pencil, marker).
/// The selection's lines: how many strokes can be dashed, how many can't (pencil, marker), and
/// the line they all share (None: mixed, or none to dash).
pub fn selection_line(app: &App) -> (usize, usize, Option<u8>) {
    let t = &app.tablet;
    let (mut n, mut others, mut dashes) = (0, 0, std::collections::BTreeSet::new());
    if let Some(sel) = &t.selection
        // The selection's sheet is loaded (selecting loaded it): read, not loaded again.
        && let Some((s, _)) = t.sheets.get(&(sel.notebook.clone(), sel.sheet.clone()))
    {
        for id in &sel.ids {
            match s.stroke(id).ok().flatten() {
                Some(st) if st.brush.dashable() => {
                    n += 1;
                    dashes.insert(st.brush.dash());
                }
                Some(_) => others += 1,
                None => {}
            }
        }
    }
    let shared = if dashes.len() == 1 { dashes.first().copied() } else { None };
    (n, others, shared)
}

/// The arrowhead choices, as on the tablet: none, at the end, at the start, at both.
pub const ARROW_NAMES: [&str; 4] = ["Keine", "Am Ende", "Am Anfang", "An beiden Enden"];

fn arrow_menu<'a>() -> Element<'a, Message> {
    let mut items = vec![ui::section(tr("Pfeilspitzen"))];
    for (mode, name) in ARROW_NAMES.iter().enumerate() {
        let sample: Element<'_, Message> = canvas(ArrowSample(mode as u8)).width(56).height(16).into();
        let r = row![sample, text(tr(name)).size(14).width(Length::Fill)].spacing(14).align_y(Alignment::Center);
        items.push(iced::widget::button(r).padding([10, 16]).width(Length::Fill).on_press(msg(Msg::SetSelectionArrows(mode as u8))).style(ui::item_style(false)).into());
    }
    ui::menu(260.0, items)
}

/// A line with its heads, as the menu shows each choice.
struct ArrowSample(u8);

impl<M> canvas::Program<M> for ArrowSample {
    type State = ();
    fn draw(&self, _: &(), r: &iced::Renderer, _: &iced::Theme, b: iced::Rectangle, _: iced::mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(r, b.size());
        let (w, y, h) = (b.width, b.height / 2.0, 5.0);
        let stroke = canvas::Stroke::default().with_color(p().text).with_width(2.0).with_line_cap(canvas::LineCap::Round);
        f.stroke(&canvas::Path::line(iced::Point::new(h, y), iced::Point::new(w - h, y)), stroke.clone());
        let head = |f: &mut canvas::Frame, x: f32, dir: f32| {
            f.stroke(&canvas::Path::line(iced::Point::new(x, y), iced::Point::new(x - dir * h * 1.4, y - h)), stroke.clone());
            f.stroke(&canvas::Path::line(iced::Point::new(x, y), iced::Point::new(x - dir * h * 1.4, y + h)), stroke.clone());
        };
        if self.0 == 1 || self.0 == 3 {
            head(&mut f, w - h, 1.0);
        }
        if self.0 == 2 || self.0 == 3 {
            head(&mut f, h, -1.0);
        }
        vec![f.into_geometry()]
    }
}

fn line_menu(app: &App) -> Element<'_, Message> {
    let (n, others, shared) = selection_line(app);
    let mut items = vec![ui::section(tr("Linie"))];
    if n == 0 {
        items.push(container(text(tr("Bleistift und Marker zeichnen nur durchgezogen; Linien gibt es für Stift-Striche und Füllungen.")).size(12).color(p().muted)).padding([8, 16]).into());
        return ui::menu(280.0, items);
    }
    for d in 0..4u8 {
        let sample: Element<'_, Message> = canvas(DashSample(d)).width(56).height(14).into();
        let mut r = row![sample, text(tr(LINE_NAMES[d as usize])).size(14).width(Length::Fill)].spacing(14).align_y(Alignment::Center);
        if shared == Some(d) {
            r = r.push(ui::glyph(Glyph::Check, p().accent, 18.0));
        }
        items.push(iced::widget::button(r).padding([10, 16]).width(Length::Fill).on_press(msg(Msg::SetSelectionDash(d))).style(ui::item_style(false)).into());
    }
    if others > 0 {
        items.push(ui::divider());
        let note = if others == 1 { tr("1 Strich aus Bleistift oder Marker bleibt durchgezogen").to_string() } else { trf("{} Striche aus Bleistift oder Marker bleiben durchgezogen", &[&others]) };
        items.push(container(text(note).size(12).color(p().muted)).padding([4, 16]).into());
    }
    ui::menu(280.0, items)
}

/// A line as it looks: solid, dashed, dotted or dash-dot.
struct DashSample(u8);

impl<M> canvas::Program<M> for DashSample {
    type State = ();
    fn draw(&self, _: &(), renderer: &iced::Renderer, _: &Theme, bounds: iced::Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let y = bounds.height / 2.0;
        let segments: &'static [f32] = match self.0 {
            1 => &[12.0, 8.0],
            2 => &[0.01, 7.0],
            3 => &[12.0, 6.0, 0.01, 6.0],
            _ => &[],
        };
        let stroke = canvas::Stroke::default().with_color(p().text).with_width(2.4).with_line_cap(canvas::LineCap::Round);
        let stroke = canvas::Stroke { line_dash: canvas::LineDash { segments, offset: 0 }, ..stroke };
        frame.stroke(&canvas::Path::line(iced::Point::new(2.0, y), iced::Point::new(bounds.width - 2.0, y)), stroke);
        vec![frame.into_geometry()]
    }
}

/// What the selection can do, in a bar over the page above (or below) it: the palette's colours
/// (recolour), copy, cut, delete, the line, done. `at`: its place in the pane (see
/// [`App::selection_bar`](crate::app::App)).
pub fn selection_bar<'a>(t: &'a Tablet) -> Option<Element<'a, Message>> {
    t.selection.as_ref()?;
    let mut bar = row![].spacing(6).align_y(Alignment::Center);
    for raw in t.set().colors() {
        let c = argb(raw | 0xFF00_0000);
        let dot = container(Space::new()).width(22).height(22).style(move |_: &Theme| container::Style { background: Some(c.into()), border: Border { radius: 11.0.into(), ..Default::default() }, ..Default::default() });
        bar = bar.push(mouse_area(dot).on_press(msg(Msg::Recolor(raw))).interaction(mouse::Interaction::Pointer));
    }
    bar = bar.push(ui::bar_divider());
    for (g, l, m) in selection_actions() {
        bar = bar.push(ui::labeled_btn(g, l, msg(m)));
    }
    // pkg2 V: written while a video ran (or a chip, a still): the video there.
    if let Some((video, at)) = selection_video(t) {
        bar = bar.push(ui::labeled_btn(Glyph::Play, tr("Zur Videostelle"), Message::Video(crate::video::Msg::Jump(video, at))));
    }
    // Handwriting → LaTeX (the formula reader, on this device or n0bridge's).
    bar = bar.push(ui::labeled_btn(Glyph::Text, tr("Formel"), Message::Formula(crate::formula_ui::Msg::Read)));
    // The line: its menu at the button (the four lines, the selection's ticked).
    bar = bar.push(container(anchored(ui::labeled_btn(Glyph::Pen, tr("Linie"), hover()), |b| open(Menu::Line, b))).id(tool_id("line")));
    // Arrowheads for the selected lines.
    bar = bar.push(container(anchored(ui::labeled_btn(Glyph::ArrowRight, tr("Pfeil"), hover()), |b| open(Menu::Arrows, b))).id(tool_id("arrows")));
    bar = bar.push(ui::bar_divider());
    bar = bar.push(widgets::tip(ui::tool(Glyph::Check, false, true).on_press(msg(Msg::ClearSelection)), tr("Fertig (Esc)")));
    Some(container(bar).padding([8, 12]).style(ui::bar_style(24.0)).into())
}

/// pkg2 V: the video time the selection was written at (its earliest), if any.
fn selection_video(t: &Tablet) -> Option<(String, f64)> {
    let sel = t.selection.as_ref()?;
    let (s, _) = t.sheets.get(&(sel.notebook.clone(), sel.sheet.clone()))?;
    s.video_time_of(&sel.ids)
}

/// How big [`selection_bar`] is (logical px), for its place and to keep the pen off it.
pub fn selection_bar_size(t: &Tablet) -> Option<Size> {
    t.selection.as_ref()?;
    let video = selection_video(t).is_some();
    let actions: f32 = selection_actions().iter().map(|(_, l, _)| ui::labeled_btn_w(l)).sum::<f32>() + ui::labeled_btn_w(tr("Formel")) + if video { ui::labeled_btn_w(tr("Zur Videostelle")) } else { 0.0 };
    let items = 6.0 + 1.0 + 5.0 + 1.0 + 1.0 + f32::from(u8::from(video));
    let w = 24.0 + 6.0 * 22.0 + 2.0 * DIVIDER + actions + TOOL + (items - 1.0) * 6.0;
    Some(Size::new(w, 54.0))
}
