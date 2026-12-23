//! "Neues Notizbuch" (1.0, boards r4/Neu4 A + B): first a real notebook lying on a desk (A,
//! "Schreibtisch"): the title is written straight onto its label, the tabs under the desk change
//! its cover, paper, format, folder and extras, each with real pictures. A click on the notebook
//! opens it (B, "Aufgeschlagen"): the inside cover with title, folder and cover on the left, the
//! first page on the right, where the squares' size is dragged on the paper and the format by its
//! corner. Every format and size of its own (25 mm to 5 m) stays reachable ("Genau"). The same
//! as the tablet's (NewNotebook.kt).

use iced::widget::canvas::{self, Path as Shape, Stroke};
use iced::widget::{Space, button, canvas as canvas_widget, column, container, pin, responsive, row, scrollable, stack, text, text_input};
use iced::{Alignment, Background as Bg, Border, Color, Element, Length, Padding, Point, Rectangle, Renderer, Shadow, Size, Theme, Vector, mouse};

use n0te_core::cover::{self, Kind};
use n0te_core::format;
use n0te_core::notebook::Background;
use n0te_core::paper;

use crate::app::{App, Message};
use crate::i18n::{tr, trc, trf};
use crate::library::{self, fit};
use crate::shelf::{self, Msg};
use crate::ui::{self, Glyph, Kind as BtnKind};
use crate::{theme, widgets};

fn sm(m: Msg) -> Message {
    Message::Shelf(m)
}

/// The tabs under the desk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    Cover,
    #[default]
    Paper,
    Format,
    Folder,
    Extras,
}

impl Tab {
    pub const ALL: [Tab; 5] = [Tab::Cover, Tab::Paper, Tab::Format, Tab::Folder, Tab::Extras];
    fn label(self) -> &'static str {
        match self {
            Tab::Cover => "Cover",
            Tab::Paper => tr("Papier"),
            Tab::Format => "Format",
            Tab::Folder => trc("tab", "Ordner"),
            Tab::Extras => tr("Extras"),
        }
    }
    fn key(self) -> &'static str {
        match self {
            Tab::Cover => "cover",
            Tab::Paper => "paper",
            Tab::Format => "format",
            Tab::Folder => "folder",
            Tab::Extras => "extras",
        }
    }
}

// --- ids (tests find the parts by them) ---------------------------------------------------------

pub fn tab_id(t: Tab) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-new-tab-{}", t.key()))
}
/// The notebook on the desk (a click opens it).
pub fn book_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-new-book")
}
/// A paper of the strip ("grid5", …, "exact").
pub fn paper_id(id: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-new-paper-{id}"))
}
/// A format ("a4", …, "exact", "turn").
pub fn format_id(id: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-new-format-{id}"))
}
/// A folder in the columns or among the hits ("" = none).
pub fn folder_id(path: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-new-folder-{path}"))
}
/// "Neuer Ordner" in the column of folder `at` ("" = the top level).
pub fn folder_new_id(at: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-new-folder-in-{at}"))
}
/// A folder under "Zuletzt".
pub fn folder_lately_id(path: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-new-folder-lately-{path}"))
}
/// A cover colour or kind.
pub fn colour_id(c: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-new-colour-{c}"))
}
pub fn kind_id(k: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-new-kind-{k}"))
}
/// The open notebook's first page (the drags).
pub fn page_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-new-page")
}
/// "Anlegen", "Abbrechen"/✕.
pub fn create_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-new-create")
}
pub fn close_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-new-close")
}
/// The name field of a new folder (both views).
pub fn folder_field_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-new-folder-field")
}

// --- what is chosen, in words ---------------------------------------------------------------------

/// "Kästchen 5 mm", "Linien 7 mm", "Punkte", "Leer".
pub fn paper_words(b: Background, spacing: f32) -> String {
    let mm = paper::spacing_label(spacing);
    match b {
        Background::Blank => tr("Leer").to_string(),
        Background::Grid => format!("{} {mm}", tr("Kästchen")),
        Background::Lines => format!("{} {mm}", tr("Linien")),
        Background::Dots => format!("{} {mm}", trc("paper", "Punkte")),
        Background::Cornell => format!("Cornell {mm}"),
        Background::Text => tr("Textseite").to_string(),
    }
}

/// "A4 hoch", "Folie 16:9", "200 × 150 mm" in the app's language.
fn format_words(w: f32, h: f32) -> String {
    crate::sidebar::format_name(w, h)
}

/// The folder in words: "Uni › WS26", "Ohne Ordner".
fn folder_words(f: &str) -> String {
    if f.is_empty() { tr("Ohne Ordner").to_string() } else { f.replace('/', " › ") }
}

/// The extras in a few words: "Keine", "Angeheftet · 2 Tags".
fn extras_words(app: &App) -> String {
    let s = &app.shelf;
    let mut parts: Vec<String> = Vec::new();
    if s.new_pinned {
        parts.push(tr("Angeheftet").to_string());
    }
    match s.new_tags.len() {
        0 => {}
        1 => parts.push(trf("Tag „{}“", &[&fit(&s.new_tags[0], 14)])),
        n => parts.push(trf("{} Tags", &[&n])),
    }
    if s.new_default {
        parts.push(tr("Gemerkt").to_string());
    }
    if parts.is_empty() { tr("Keine").to_string() } else { parts.join(" · ") }
}

// --- the dialog ------------------------------------------------------------------------------------

/// The new notebook over the dimmed library: the desk (A) or, opened, the notebook (B). A narrow
/// window: the whole window.
pub fn view(app: &App) -> Element<'_, Message> {
    responsive(move |room| {
        let narrow = room.width < 640.0;
        let w = if narrow { room.width } else { 1000.0f32.min(room.width - 48.0) };
        let h = if narrow { room.height } else { 700.0f32.min(room.height - 48.0).max(420.0) };
        let inner = if app.shelf.new_open { open_view(app, w, h, narrow) } else { desk_view(app, w, h) };
        container(inner).width(w).height(h).clip(true).style(move |t| {
            let mut st = theme::panel(t);
            if narrow {
                st.border.radius = 0.0.into();
            }
            st
        })
        .into()
    })
    .width(Length::Shrink)
    .height(Length::Shrink)
    .into()
}

/// The desk's colours: wood when the design's backdrop is wood (its colours, else a dark oak),
/// else the design's background; and the words on it.
fn desk_colours() -> (Option<(Color, Color)>, Color, Color) {
    use n0te_core::look::BackdropKind;
    match theme::look().backdrop.as_ref() {
        Some(b) if b.kind == BackdropKind::Wood => {
            let c = |i: usize, d: u32| library::rgb(b.colors.get(i).copied().unwrap_or(d));
            (Some((c(0, 0x3A2A20), c(1, 0x211813))), Color::from_rgb8(0xF3, 0xE9, 0xDC), Color::from_rgb8(0xDC, 0xCF, 0xBF))
        }
        _ => (None, theme::p().text, theme::p().muted),
    }
}

/// A: the notebook on the desk, the tabs, the choices of the tab chosen.
fn desk_view(app: &App, w: f32, h: f32) -> Element<'_, Message> {
    let s = &app.shelf;
    let tabs_h = 58.0;
    // (The folders' columns need their height in a low window too.)
    let strip_h = if s.new_tab == Tab::Folder { 236.0f32.min(h - tabs_h - 201.0) } else { 236.0f32.min(h * 0.36) };
    let desk_h = (h - strip_h - tabs_h - 1.0).max(200.0);
    let (wood, ink, quiet) = desk_colours();
    // The notebook: as tall as the desk allows (328 at full size), its paper peeking out behind.
    let bh = 328.0f32.min(desk_h - 70.0).max(150.0);
    let bw = (bh * 0.72).round();
    let bx = ((w - bw) / 2.0 - bw * 0.1).round();
    let by = ((desk_h - bh) / 2.0).max(22.0).min(36.0);
    let title = app.creating.as_deref().unwrap_or("");
    let desk = canvas_widget(Desk { wood, radius: theme::s().panel, book: Rectangle::new(Point::new(bx, by), Size::new(bw, bh)), paper: app.new_paper, spacing: app.new_spacing }).width(w).height(desk_h);
    let k = bw / 236.0;
    let label_w = bw - (40.0 + 24.0) * k;
    let field = widgets::on_escape(
        text_input(tr("Titel"), title).id(library::create_id()).on_input(Message::NewTitle).on_submit(Message::Create).size((25.0 * k).max(16.0)).font(theme::SANS_BOLD).padding(0).style(label_field),
        Message::CancelCreate,
    );
    let label = container(column![field, container(Space::new()).height(1).width(Length::Fill).style(|_| container::Style { background: Some(theme::alpha(theme::INK, 0.22).into()), ..Default::default() }), text(fit(&folder_words(&s.new_in), 30)).size(13.0 * k.max(0.8)).color(theme::PAPER_MUTED)].spacing(7.0 * k))
        .padding([14.0 * k, 14.0 * k])
        .width(label_w)
        .style(|_| container::Style { background: Some(label_paper().into()), border: Border { radius: 6.0.into(), ..Default::default() }, ..Default::default() });
    // The notebook itself opens it (the label keeps its clicks for typing).
    let book = container(button(Space::new().width(bw).height(bh)).padding(0).on_press(sm(Msg::NewOpen(true))).style(|_, _| button::Style::default())).id(book_id());
    let close = container(button(container(ui::glyph(Glyph::Close, if wood.is_some() { Color::WHITE } else { theme::p().text }, 18.0)).center(42)).padding(0).on_press(Message::CancelCreate).style(move |_, st| {
        let base = if wood.is_some() { theme::alpha(Color::BLACK, 0.45) } else { theme::p().surface_2 };
        button::Style { background: Some(Bg::Color(if matches!(st, button::Status::Hovered | button::Status::Pressed) { theme::alpha(base, base.a + 0.15) } else { base })), border: Border { radius: 21.0.into(), ..Default::default() }, ..Default::default() }
    }))
    .id(close_id());
    let create = container(ui::btn(tr("Anlegen"), BtnKind::Primary).padding([13, 24]).on_press(Message::Create)).id(create_id());
    let hint = text(tr("Tippe auf das Heft: Titel schreiben, Cover tauschen, aufklappen.")).size(15).line_height(iced::Pixels(22.0)).color(ink).width(220);
    let facts = text(format!("{}\n{}", format_words(app.settings.new_w, app.settings.new_h), paper_words(app.new_paper, app.new_spacing))).size(14).line_height(iced::Pixels(20.0)).color(quiet).width(190);
    // The cover (a new notebook has no page to show yet: "Bild" is plain paper), the spine's
    // shade and the band over it.
    let cover = canvas_widget(library::cover_canvas(&s.new_cover, if title.trim().is_empty() { "N" } else { title })).width(bw).height(bh);
    let r = library::cover_radius();
    let shade = |w: f32, a: f32, left: bool| {
        let radius = if left { iced::border::Radius { top_left: r, bottom_left: r, ..Default::default() } } else { iced::border::Radius::default() };
        container(Space::new().width(w).height(bh)).style(move |_| container::Style { background: Some(Color { a, ..Color::BLACK }.into()), border: Border { radius, ..Default::default() }, ..Default::default() })
    };
    let mut layer = stack![desk, pin(cover).x(bx).y(by), pin(shade(14.0 * k, 0.22, true)).x(bx).y(by), pin(shade(9.0 * k, 0.35, false)).x(bx + bw - 37.0 * k).y(by), pin(book).x(bx).y(by), pin(label).x(bx + 40.0 * k).y(by + 58.0 * k), pin(close).x(22.0).y(18.0), pin(create).x(w - 150.0).y(18.0)].width(w).height(desk_h);
    // The words beside the notebook only where there is room for them.
    if bx > 300.0 {
        layer = layer.push(pin(hint).x(64.0).y(by + 120.0 * k));
        layer = layer.push(pin(facts).x(w - 250.0).y(by + 214.0 * k));
    }
    let tabs = tab_row(app, w);
    let strip = container(strip(app, w - if w < 640.0 { 32.0 } else { 68.0 }, strip_h)).width(w).height(strip_h).center_y(strip_h).padding([0.0, if w < 640.0 { 16.0 } else { 34.0 }]);
    column![layer, tabs, container(Space::new()).height(1).width(Length::Fill).style(theme::hairline), strip].into()
}

/// The label's paper (the design's paper, a touch warmer on white).
fn label_paper() -> Color {
    let p = theme::p().paper;
    Color { r: p.r * 0.985, g: p.g * 0.965, b: p.b * 0.92, a: 1.0 }
}

/// The title written on the label: no frame, ink on paper, the accent's cursor.
fn label_field(_: &Theme, _status: text_input::Status) -> text_input::Style {
    text_input::Style { background: Bg::Color(Color::TRANSPARENT), border: Border::default(), icon: theme::PAPER_MUTED, placeholder: theme::alpha(theme::INK, 0.35), value: theme::INK, selection: theme::alpha(theme::p().accent, 0.3) }
}

/// "Cover · Papier · Format · Ordner · Extras", each with what is chosen under it.
fn tab_row(app: &App, w: f32) -> Element<'_, Message> {
    let s = &app.shelf;
    // (A phone-narrow window: the tabs take the whole width.)
    let mut r = row![].width(w).padding([0.0, if w < 640.0 { 8.0 } else { 60.0 }]);
    for t in Tab::ALL {
        let on = s.new_tab == t;
        let value = match t {
            Tab::Cover => shelf::cover_name(&s.new_cover),
            Tab::Paper => paper_words(app.new_paper, app.new_spacing),
            Tab::Format => format_words(app.settings.new_w, app.settings.new_h),
            Tab::Folder => if s.new_in.is_empty() { tr("Ohne").to_string() } else { shelf::name(&s.new_in).to_string() },
            Tab::Extras => extras_words(app),
        };
        let words = column![
            text(t.label()).size(15).font(if on { theme::SANS_BOLD } else { theme::SANS_MEDIUM }).color(if on { theme::p().text } else { theme::alpha(theme::p().text, 0.72) }),
            text(fit(&value, 22)).size(12.5).color(theme::p().muted).wrapping(text::Wrapping::None),
        ]
        .spacing(2)
        .align_x(Alignment::Center);
        let b = button(container(words).center_x(Length::Fill).padding(Padding { top: 10.0, bottom: 9.0, ..Padding::ZERO })).padding(0).width(Length::Fill).on_press(sm(Msg::NewTab(t))).style(move |_, st| button::Style {
            background: (!on && matches!(st, button::Status::Hovered | button::Status::Pressed)).then(|| Bg::Color(theme::alpha(theme::p().text, 0.04))),
            border: Border::default(),
            ..Default::default()
        });
        let line = container(Space::new()).height(3).width(Length::Fill).style(move |_| container::Style { background: on.then(|| theme::p().accent.into()), ..Default::default() });
        r = r.push(container(column![b, line]).width(Length::Fill).id(tab_id(t)));
    }
    container(r).height(58).into()
}

/// The choices of the tab chosen, as pictures.
fn strip(app: &App, width: f32, height: f32) -> Element<'_, Message> {
    fn sideways(content: Element<'_, Message>) -> Element<'_, Message> {
        scrollable(container(content).padding(Padding { bottom: 8.0, ..Padding::ZERO })).direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(3).scroller_width(3))).style(library::scroll_quiet).width(Length::Fill).into()
    }
    match app.shelf.new_tab {
        Tab::Paper => column![sideways(paper_strip(app)), exact_paper(app)].spacing(10).into(),
        Tab::Cover => sideways(cover_strip(app)),
        Tab::Format => column![sideways(format_strip(app)), exact_size(app)].spacing(10).into(),
        Tab::Folder => folder_strip(app, true, width, height - 24.0),
        Tab::Extras => extras_strip(app),
    }
}

/// A picture to pick: framed in the accent when chosen (3 px, 3 off it), its name under it.
fn pick<'a>(picture: Element<'a, Message>, label: String, on: bool, msg: Message, id: iced::widget::Id) -> Element<'a, Message> {
    let framed = container(picture).padding(3).style(move |_| container::Style { border: Border { color: if on { theme::p().accent } else { Color::TRANSPARENT }, width: 3.0, radius: 12.0.into() }, ..Default::default() });
    let words = text(label).size(12.5).font(if on { theme::SANS_BOLD } else { theme::SANS }).color(if on { theme::p().text } else { theme::alpha(theme::p().text, 0.72) }).wrapping(text::Wrapping::None);
    container(button(column![framed, words].spacing(5).align_x(Alignment::Center)).padding(0).on_press(msg).style(|_, _| button::Style::default())).id(id).into()
}

/// The papers at a glance (Kästchen 4 … Leer) and "Genau" for any ruling and size.
fn paper_strip(app: &App) -> Element<'_, Message> {
    let chosen = paper::preset_of(app.new_paper, app.new_spacing).map(|p| p.id);
    let mut r = row![].spacing(22).align_y(Alignment::Center);
    for p in paper::PRESETS {
        let spacing = p.mm.map(format::mm_to_pt).unwrap_or_else(|| app.settings.spacing_for(p.background));
        let picture = canvas_widget(Sheet { background: p.background, spacing, mm_px: 2.2, radius: 9.0 }).width(92).height(118);
        let name = if p.id == "dots" { trc("paper", "Punkte") } else { tr(p.name) };
        r = r.push(pick(picture.into(), name.to_string(), chosen == Some(p.id) && !app.shelf.new_exact, sm(Msg::NewPaperAt(p.background, spacing)), paper_id(p.id)));
    }
    let exact_on = app.shelf.new_exact || chosen.is_none();
    let exact = container(ui::glyph(Glyph::Ruler, if exact_on { theme::p().accent } else { theme::p().muted }, 22.0)).center_x(60).center_y(118).style(move |_| container::Style {
        border: Border { color: if exact_on { theme::p().accent } else { theme::alpha(theme::p().muted, 0.7) }, width: 2.0, radius: 9.0.into() },
        ..Default::default()
    });
    r = r.push(pick(exact.into(), tr("Genau").to_string(), false, sm(Msg::NewExact(!app.shelf.new_exact)), paper_id("exact")));
    r.into()
}

/// "Genau" (paper): the five rulings and the size, in tenths of a millimetre.
fn exact_paper(app: &App) -> Element<'_, Message> {
    // Only when asked for: a size of one's own (the usual 6 mm squares) lights "Genau" and stands
    // on the tab; the same papers a second time under the pictures read as doubled.
    if !app.shelf.new_exact {
        return Space::new().into();
    }
    let mut r = row![].spacing(8).align_y(Alignment::Center);
    for (b, label) in [(Background::Blank, tr("Leer")), (Background::Lines, tr("Linien")), (Background::Grid, tr("Kästchen")), (Background::Dots, trc("paper", "Punkte")), (Background::Cornell, "Cornell")] {
        r = r.push(container(ui::small_choice(label, app.new_paper == b).on_press(Message::NewPaper(b))).id(paper_id(&format!("exact-{label}"))));
    }
    if app.new_paper != Background::Blank {
        r = r.push(Space::new().width(10));
        r = r.push(container(iced::widget::slider(paper::MIN_SPACING..=paper::MAX_SPACING, app.new_spacing, Message::NewSpacing).step(0.25_f32).style(theme::slider_style)).width(220));
        r = r.push(text(paper::spacing_label(app.new_spacing)).font(theme::meta_font()).size(13).color(theme::p().text));
    }
    r.into()
}

/// The covers: the colours as notebooks, then the kinds on the colour chosen.
fn cover_strip(app: &App) -> Element<'_, Message> {
    let now = cover::parse(&app.shelf.new_cover);
    let mut r = row![].spacing(12).align_y(Alignment::Center);
    for c in cover::COLOURS {
        let on = now.kind != Kind::Page && now.colour == c.id;
        let kind = if now.kind == Kind::Page { Kind::Plain } else { now.kind };
        r = r.push(pick(shelf::book_swatch(c.rgb, false, 52.0, 70.0).into(), tr(c.name).to_string(), on, sm(Msg::NewCover(cover::compose(kind, c.id))), colour_id(c.id)));
    }
    r = r.push(container(Space::new()).width(1).height(90).style(theme::hairline));
    let title = app.creating.as_deref().unwrap_or("");
    for k in Kind::ALL {
        let stored = cover::compose(k, now.colour);
        let picture = canvas_widget(library::cover_canvas(&stored, title)).width(56).height(72);
        r = r.push(pick(picture.into(), shelf::kind_name(k).to_string(), now.kind == k, sm(Msg::NewCover(stored.clone())), kind_id(k.id())));
    }
    r.into()
}

/// The formats as their shapes (in proportion, the way round chosen), "Hoch"/"Quer", "Genau".
fn format_strip(app: &App) -> Element<'_, Message> {
    let (w, h) = (app.settings.new_w, app.settings.new_h);
    let landscape = w > h;
    let found = format::find(w, h).map(|(f, _)| f.id);
    let custom = app.size_text.is_some() || found.is_none();
    let mut r = row![].spacing(20).align_y(Alignment::End);
    let k = 100.0 / 1191.0;
    for f in format::FORMATS {
        let (a, b) = format::oriented(f.width, f.height, f.id == "slide" || landscape);
        let on = !custom && found == Some(f.id);
        let shape = container(Space::new().width(a * k).height(b * k)).style(move |_| container::Style {
            background: Some(theme::alpha(theme::p().paper, if on { 1.0 } else { 0.85 }).into()),
            border: Border { color: if on { theme::p().accent } else { theme::alpha(theme::p().muted, 0.8) }, width: if on { 2.5 } else { 1.0 }, radius: 3.0.into() },
            ..Default::default()
        });
        // (The shape itself carries the accent: no frame around the empty space above it.)
        let words = text(tr(f.name)).size(12.5).font(if on { theme::SANS_BOLD } else { theme::SANS }).color(if on { theme::p().text } else { theme::alpha(theme::p().text, 0.72) }).wrapping(text::Wrapping::None);
        let item = column![container(shape).height(110).align_bottom(110), words].spacing(5).align_x(Alignment::Center);
        r = r.push(container(button(item).padding(0).on_press(Message::NewSize(a, b)).style(|_, _| button::Style::default())).id(format_id(f.id)));
    }
    // Hoch / Quer: a little page each way round.
    let square = (w - h).abs() < 1.0;
    let turn = |l: bool| {
        let on = l == landscape;
        let fg = if on { theme::p().chrome } else { theme::p().text };
        let page = container(Space::new()).width(if l { 16 } else { 12 }).height(if l { 12 } else { 16 }).style(move |_| container::Style { border: Border { color: fg, width: 1.5, radius: 2.0.into() }, ..Default::default() });
        let (a, b) = format::oriented(w, h, l);
        ui::small_choice_content(row![page, text(theme::cased(if l { tr("Quer") } else { tr("Hoch") })).font(theme::label_font()).size(12).color(fg)].spacing(7).align_y(Alignment::Center), on).on_press_maybe((!square && !on).then(|| Message::NewSize(a, b)))
    };
    r = r.push(container(column![turn(false), turn(true)].spacing(8)).id(format_id("turn")).padding(Padding { bottom: 24.0, ..Padding::ZERO }));
    let exact = container(ui::glyph(Glyph::Ruler, if custom { theme::p().accent } else { theme::p().muted }, 22.0)).center_x(60).center_y(104).style(move |_| container::Style {
        border: Border { color: if custom { theme::p().accent } else { theme::alpha(theme::p().muted, 0.7) }, width: 2.0, radius: 9.0.into() },
        ..Default::default()
    });
    r = r.push(pick(exact.into(), tr("Genau").to_string(), false, Message::CustomSize(app.size_text.is_none()), format_id("exact")));
    r.into()
}

/// "Genau" (format): width and height in mm, applied with a button (typing "2" on the way to
/// "210" must not change the page).
fn exact_size(app: &App) -> Element<'_, Message> {
    let Some((tw, th)) = &app.size_text else { return Space::new().into() };
    let mm = |t: &str| t.trim().replace(',', ".").parse::<f32>().ok().filter(|v| (25.4..=format::MAX_MM).contains(v));
    let apply = match (mm(tw), mm(th)) {
        (Some(a), Some(b)) => Some(Message::NewSize(format::mm_to_pt(a), format::mm_to_pt(b))),
        _ => None,
    };
    let ok = apply.is_some();
    let mut r = row![
        text(tr("Breite (mm)")).size(13).color(theme::p().muted),
        container(ui::field("mm", tw).on_input(Message::SizeWidth)).width(90),
        text(tr("Höhe (mm)")).size(13).color(theme::p().muted),
        container(ui::field("mm", th).on_input(Message::SizeHeight)).width(90),
        ui::btn(tr("Übernehmen"), BtnKind::Secondary).on_press_maybe(apply),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    if !ok {
        r = r.push(text(tr("Jede Seite zwischen 25 mm und 5 m")).size(12).color(theme::p().muted));
    }
    r.into()
}

/// The columns of the folder chooser: the top level, then every folder of the chosen one's path
/// (its last column holds what lies in the chosen folder).
pub fn folder_levels(chosen: &str) -> Vec<String> {
    let mut levels = vec![String::new()];
    let mut at = String::new();
    for part in chosen.split('/').filter(|p| !p.is_empty()) {
        at = shelf::join(&at, part);
        levels.push(at.clone());
    }
    levels
}

/// The colours of the folder chooser: the desk's strip, or ink on the inside cover's paper.
#[derive(Clone, Copy)]
struct Ink {
    text: Color,
    quiet: Color,
    /// The chosen folder: its ground, words and icon.
    on: (Color, Color, Color),
}

impl Ink {
    fn of(big: bool) -> Ink {
        if big {
            Ink { text: theme::p().text, quiet: theme::p().muted, on: (theme::alpha(theme::p().accent, 0.2), theme::p().text, theme::p().accent) }
        } else {
            Ink { text: theme::INK, quiet: theme::PAPER_MUTED, on: (theme::INK, label_paper(), label_paper()) }
        }
    }
}

/// How the folder of a row stands to the chosen one.
#[derive(Clone, Copy, PartialEq)]
enum Stand {
    Chosen,
    /// The chosen one lies in it.
    Above,
    Apart,
}

/// A row of a column or of the hits: icon, name, where it lies (hits), "›" when more is in it.
fn folder_line<'a>(ink: Ink, g: Glyph, name: String, within: String, stand: Stand, more: bool, msg: Message) -> button::Button<'a, Message> {
    let on = stand == Stand::Chosen;
    let mut words = row![text(name).size(14).font(if on { theme::SANS_BOLD } else { theme::SANS }).color(if on { ink.on.1 } else if g == Glyph::NewFolder { ink.quiet } else { ink.text }).wrapping(text::Wrapping::None)].spacing(10).align_y(Alignment::Center);
    if !within.is_empty() {
        words = words.push(text(within).size(12).color(if on { ink.on.1 } else { ink.quiet }).wrapping(text::Wrapping::None));
    }
    let mut r = row![ui::glyph(g, if on { ink.on.2 } else { ink.quiet }, 17.0), container(words).width(Length::Fill).clip(true)].spacing(9).align_y(Alignment::Center);
    if more {
        r = r.push(ui::glyph(Glyph::Forward, if on { ink.on.1 } else { ink.quiet }, 14.0));
    }
    button(r).padding([6, 9]).width(Length::Fill).on_press(msg).style(move |_, st| {
        let hovered = matches!(st, button::Status::Hovered | button::Status::Pressed);
        let bg = match stand {
            Stand::Chosen => Some(ink.on.0),
            Stand::Above => Some(theme::alpha(ink.text, 0.1)),
            Stand::Apart => hovered.then(|| theme::alpha(ink.text, 0.05)),
        };
        button::Style { background: bg.map(Bg::Color), border: Border { radius: theme::s().button.min(9.0).into(), ..Default::default() }, ..Default::default() }
    })
}

/// The folders in columns, one per level, from left to right: what is chosen, the way to it and
/// what lies in it stay in sight, and every column makes a new folder of its own. `big`: the
/// desk's strip, with a search and the folders used lately above; else the inside cover's.
/// (Chips of every folder side by side didn't show which lies in which.)
fn folder_strip(app: &App, big: bool, width: f32, height: f32) -> Element<'_, Message> {
    let s = &app.shelf;
    let ink = Ink::of(big);
    let rows = shelf::folder_rows(app.entries.iter().map(|e| e.folder.as_str()), s.empty.iter().map(String::as_str));
    let query = if big { s.new_in_query.trim() } else { "" };
    let room = if big { (height - FOLDER_HEAD - 8.0).max(74.0) } else { height };
    fn framed<'a>(inside: Element<'a, Message>, ink: Ink, room: f32) -> Element<'a, Message> {
        container(inside).width(Length::Fill).height(room).clip(true).padding(1).style(move |_| container::Style {
            border: Border { color: theme::alpha(ink.text, 0.16), width: 1.0, radius: theme::s().card.min(14.0).into() },
            ..Default::default()
        }).into()
    }
    fn quiet_scroll<'a>(list: iced::widget::Column<'a, Message>) -> Element<'a, Message> {
        scrollable(container(list.spacing(1)).padding(5)).direction(scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(3).scroller_width(3))).style(theme::scroll_dark).width(Length::Fill).height(Length::Fill).into()
    }
    // Used lately: the folders of the notebooks changed last. With a search: what it finds.
    let mut by_age: Vec<&crate::app::Entry> = Vec::new();
    if big {
        by_age.extend(app.entries.iter());
        by_age.sort_by_key(|e| std::cmp::Reverse(e.modified));
    }
    let choices = n0te_core::import::folder_choices(rows.iter().map(|r| r.path.as_str()), by_age.iter().map(|e| e.folder.as_str()), query, 4);
    let inside: Element<'_, Message> = if !query.is_empty() {
        let mut list = column![];
        for c in choices.recent.iter().chain(&choices.all) {
            let stand = if c.path == s.new_in { Stand::Chosen } else { Stand::Apart };
            list = list.push(container(folder_line(ink, Glyph::Folder, fit(&c.name, 40), fit(&c.within, 60), stand, false, sm(Msg::NewIn(c.path.clone())))).id(folder_id(&c.path)));
        }
        if choices.recent.is_empty() && choices.all.is_empty() {
            list = list.push(container(text(tr("Kein Ordner gefunden.")).size(13).color(ink.quiet)).padding([8, 10]));
        }
        quiet_scroll(list)
    } else {
        // (Never wider than half the room: the chosen folder and what lies in it are both in sight.)
        let wide = (if big { 232.0f32 } else { 186.0 }).min(((width - 4.0) / 2.0).floor());
        let letters = ((wide - 65.0) / 7.6) as usize;
        let mut columns = row![];
        for at in folder_levels(&s.new_in) {
            let mut list = column![];
            if at.is_empty() {
                let stand = if s.new_in.is_empty() { Stand::Chosen } else { Stand::Apart };
                list = list.push(container(folder_line(ink, Glyph::Page, tr("Ohne Ordner").to_string(), String::new(), stand, false, sm(Msg::NewIn(String::new())))).id(folder_id("")));
            }
            for r in rows.iter().filter(|r| shelf::parent(&r.path) == at) {
                let stand = if r.path == s.new_in { Stand::Chosen } else if shelf::within(&s.new_in, &r.path) { Stand::Above } else { Stand::Apart };
                list = list.push(container(folder_line(ink, Glyph::Folder, fit(&r.name, letters), String::new(), stand, r.children, sm(Msg::NewIn(r.path.clone())))).id(folder_id(&r.path)));
            }
            match &s.new_in_name {
                Some(name) if s.new_in_at == at => {
                    let ready = !shelf::folder_name(name).is_empty();
                    let field = widgets::on_escape(ui::field(tr("Name des Ordners"), name).id(folder_field_id()).on_input(|t| sm(Msg::NewInName(t))).on_submit(sm(Msg::NewInMake)).padding([6, 9]).size(14), sm(Msg::NewInAdd(at.clone())));
                    let make = button(ui::glyph(Glyph::Check, if ready { theme::p().accent } else { ink.quiet }, 17.0)).padding(6).on_press_maybe(ready.then(|| sm(Msg::NewInMake))).style(|_, _| button::Style::default());
                    list = list.push(row![field, make].spacing(2).align_y(Alignment::Center));
                }
                _ => list = list.push(container(folder_line(ink, Glyph::NewFolder, tr("Neuer Ordner").to_string(), String::new(), Stand::Apart, false, sm(Msg::NewInAdd(at.clone())))).id(folder_new_id(&at))),
            }
            let edge = container(Space::new()).width(1).height(Length::Fill).style(move |_| container::Style { background: Some(theme::alpha(ink.text, 0.12).into()), ..Default::default() });
            columns = columns.push(container(quiet_scroll(list)).width(wide)).push(edge);
        }
        // (Held at its right end: the column of the chosen folder is the one in sight.)
        scrollable(columns.height(Length::Fill)).direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(3).scroller_width(3))).anchor_x(scrollable::Anchor::End).style(library::scroll_quiet).id(columns_id()).width(Length::Fill).height(Length::Fill).into()
    };
    if !big {
        return framed(inside, ink, room);
    }
    let first = choices.recent.first().or(choices.all.first()).filter(|_| !query.is_empty()).map(|c| c.path.clone());
    let mut search = ui::field(tr("Ordner suchen"), &s.new_in_query).id(library::folder_search_id("new")).on_input(|q| sm(Msg::NewInQuery(q))).padding([7, 12]).size(14);
    if let Some(path) = first {
        search = search.on_submit(sm(Msg::NewIn(path)));
    }
    let mut head = row![container(widgets::on_escape(search, sm(Msg::NewInQuery(String::new())))).width(210)].spacing(12).align_y(Alignment::Center);
    if query.is_empty() && !choices.recent.is_empty() {
        let mut lately = row![].spacing(8).align_y(Alignment::Center);
        for c in &choices.recent {
            let above = shelf::name(shelf::parent(&c.path));
            let label = if above.is_empty() { c.name.clone() } else { format!("{above} › {}", c.name) };
            let chip = ui::small_choice_content(text(fit(&label, 30)).size(13).wrapping(text::Wrapping::None), c.path == s.new_in).padding([7, 12]).on_press(sm(Msg::NewIn(c.path.clone())));
            lately = lately.push(container(chip).id(folder_lately_id(&c.path)));
        }
        let lately = scrollable(lately).direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(0).scroller_width(0))).width(Length::Fill);
        head = head.push(text(tr("Zuletzt")).size(13).color(ink.quiet)).push(lately);
    }
    column![container(head).height(FOLDER_HEAD).center_y(FOLDER_HEAD), framed(inside, ink, room)].spacing(8).into()
}

/// How tall the search and "Zuletzt" above the folder columns are.
const FOLDER_HEAD: f32 = 36.0;

fn columns_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-new-folder-columns")
}

/// The last column of the folder chooser into sight (START: counted from its right end).
pub fn show_last_column() -> iced::Task<Message> {
    iced::widget::operation::snap_to(columns_id(), iced::widget::operation::RelativeOffset::START)
}

/// The extras: pin it at once, give it tags, remember these choices for the next ones.
fn extras_strip(app: &App) -> Element<'_, Message> {
    let s = &app.shelf;
    let mut tags = row![].spacing(8).align_y(Alignment::Center);
    let known: Vec<String> = shelf::all_tags(&app.entries).into_iter().map(|(t, _)| t).chain(s.new_tags.iter().cloned()).fold(Vec::new(), |mut v, t| {
        if !v.iter().any(|x: &String| x.to_lowercase() == t.to_lowercase()) {
            v.push(t);
        }
        v
    });
    for t in known {
        let on = s.new_tags.iter().any(|x| x.to_lowercase() == t.to_lowercase());
        let content = row![shelf::dot(shelf::tag_colour(&t), 9.0), text(fit(&t, 18)).size(13)].spacing(8).align_y(Alignment::Center);
        tags = tags.push(container(ui::small_choice_content(content, on).padding([8, 12]).on_press(sm(Msg::NewTagFlip(t.clone())))).id(iced::widget::Id::from(format!("n0te-new-tag-{}", t.to_lowercase()))));
    }
    let typed = s.new_tag_text.clone().unwrap_or_default();
    let add = widgets::on_escape(ui::field(tr("Neuer Tag"), &typed).on_input(|t| sm(Msg::NewTagText(t))).on_submit(sm(Msg::NewTagAdd)).padding([7, 10]).size(13), Message::CancelCreate);
    tags = tags.push(container(add).width(150));
    let pin = ui::switch_item(Some(Glyph::Pin), tr("Gleich anheften"), s.new_pinned, sm(Msg::NewPin(!s.new_pinned)));
    let keep = ui::switch_item(Some(Glyph::Check), tr("Für neue Notizbücher merken"), s.new_default, sm(Msg::NewDefault(!s.new_default)));
    column![
        row![container(pin).width(320), container(keep).width(360)].spacing(20),
        row![text("Tags").size(13).color(theme::p().muted), scrollable(tags).direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(3).scroller_width(3))).style(library::scroll_quiet)].spacing(16).align_y(Alignment::Center),
    ]
    .spacing(18)
    .into()
}

// --- B: the notebook opened ----------------------------------------------------------------------

/// B: the inside cover on the left, the first page on the right, in a notebook of the cover's
/// colour; "neues notizbuch" with "Abbrechen" and "Anlegen" above it.
fn open_view(app: &App, w: f32, h: f32, narrow: bool) -> Element<'_, Message> {
    let head = row![
        theme::heading(&theme::word("new_notebook"), 30.0).wrapping(text::Wrapping::None),
        Space::new().width(Length::Fill),
        container(ui::btn(tr("Abbrechen"), BtnKind::Secondary).on_press(Message::CancelCreate)).id(close_id()),
        container(ui::btn(tr("Anlegen"), BtnKind::Primary).on_press(Message::Create)).id(create_id()),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    let now = cover::parse(&app.shelf.new_cover);
    let edge = if now.kind == Kind::Page { theme::alpha(theme::p().text, 0.25) } else { cover::colour(now.colour).map(|c| library::rgb(c.rgb)).unwrap_or(theme::p().accent) };
    if narrow {
        // A phone-narrow window: the two pages one under the other, scrolling.
        let pages = column![inside_cover(app, w - 32.0, 560.0), first_page(app, w - 32.0, 600.0)].spacing(14);
        return column![container(head).padding([14, 16]), scrollable(container(pages).padding([0, 16])).height(Length::Fill)].into();
    }
    let bw = w - 80.0;
    let bh = h - 110.0;
    let page_w = ((bw - 24.0) / 2.0).floor();
    let page_h = bh - 20.0;
    let book = container(row![inside_cover(app, page_w, page_h), first_page(app, page_w, page_h)])
        .padding([10, 12])
        .width(bw)
        .height(bh)
        .style(move |_| container::Style {
            background: Some(edge.into()),
            border: Border { radius: 16.0.into(), ..Default::default() },
            shadow: Shadow { color: theme::alpha(Color::BLACK, if theme::p().dark { 0.7 } else { 0.25 }), offset: Vector::new(0.0, 24.0), blur_radius: 60.0 },
            ..Default::default()
        });
    stack![pin(container(head).width(w - 52.0)).x(26.0).y(18.0), pin(book).x(40.0).y(76.0)].width(w).height(h).into()
}

/// A chip on the inside cover: paper-coloured, the chosen one in ink.
fn inside_chip<'a>(label: String, on: bool) -> button::Button<'a, Message> {
    let paper = label_paper();
    let base = Color { r: paper.r * 0.93, g: paper.g * 0.9, b: paper.b * 0.85, a: 1.0 };
    button(text(label).size(13).color(if on { paper } else { theme::INK }).wrapping(text::Wrapping::None)).padding([7, 12]).style(move |_, st| {
        let hovered = matches!(st, button::Status::Hovered | button::Status::Pressed);
        let bg = if on { theme::INK } else if hovered { Color { r: base.r * 0.96, g: base.g * 0.96, b: base.b * 0.96, a: 1.0 } } else { base };
        button::Style { background: Some(bg.into()), border: Border { radius: 8.0.into(), ..Default::default() }, ..Default::default() }
    })
}

/// The inside cover: title, folder (in columns), cover colour and kind,
/// "Für neue Notizbücher merken".
fn inside_cover(app: &App, w: f32, h: f32) -> Element<'_, Message> {
    let s = &app.shelf;
    let paper = label_paper();
    let quiet = theme::PAPER_MUTED;
    let line = || container(Space::new()).height(1.5).width(Length::Fill).style(|_| container::Style { background: Some(theme::alpha(theme::INK, 0.25).into()), ..Default::default() });
    let title = app.creating.as_deref().unwrap_or("");
    let field = widgets::on_escape(text_input(tr("z. B. Analysis I"), title).id(library::create_id()).on_input(Message::NewTitle).on_submit(Message::Create).size(23).font(theme::SANS_BOLD).padding(0).style(label_field), Message::CancelCreate);
    let label = |t: &str| text(t.to_string()).size(13.5).color(quiet).width(62);
    let title_row = column![row![label(tr("Titel")), field].spacing(12).align_y(Alignment::Center), line()].spacing(7);
    let folder_row = column![row![label(trc("tab", "Ordner")), text(fit(&folder_words(&s.new_in), 34)).size(18).font(theme::SANS_BOLD).color(theme::INK)].spacing(12).align_y(Alignment::Center), line()].spacing(7);
    let now = cover::parse(&s.new_cover);
    let mut swatches = row![].spacing(9).align_y(Alignment::Center);
    for c in cover::COLOURS {
        let on = now.kind != Kind::Page && now.colour == c.id;
        let kind = if now.kind == Kind::Page { Kind::Plain } else { now.kind };
        swatches = swatches.push(container(shelf::book_swatch(c.rgb, on, 32.0, 44.0).on_press(sm(Msg::NewCover(cover::compose(kind, c.id))))).id(colour_id(c.id)));
    }
    let mut kinds = row![].spacing(8);
    for k in Kind::ALL {
        kinds = kinds.push(container(inside_chip(shelf::kind_name(k).to_string(), now.kind == k).on_press(sm(Msg::NewCover(cover::compose(k, now.colour))))).id(kind_id(k.id())));
    }
    let keep = button(row![text(tr("Für neue Notizbücher merken")).size(14).color(theme::INK).width(Length::Fill), ui::switch(s.new_default)].align_y(Alignment::Center))
        .padding(0)
        .on_press(sm(Msg::NewDefault(!s.new_default)))
        .style(|_, _| button::Style::default());
    // (Nothing fills its height inside a scrollable: the spacer only when it doesn't scroll.)
    let spacer: Element<'_, Message> = if h >= 520.0 { Space::new().height(Length::Fill).into() } else { Space::new().height(6).into() };
    let body = column![title_row, folder_row, folder_strip(app, false, w - 72.0, 140.0), text("Cover").size(13.5).color(quiet), swatches, kinds.wrap().vertical_spacing(8), spacer, keep].spacing(18);
    // Tall enough: "merken" at the page's foot; else it all scrolls.
    let pad = Padding { top: 32.0, right: 40.0, bottom: 26.0, left: 32.0 };
    let inner: Element<'_, Message> = if h >= 520.0 { container(body).padding(pad).height(h).into() } else { scrollable(container(body).padding(pad)).style(theme::scroll_dark).height(h).into() };
    container(inner)
        .width(w)
        .height(h)
        .style(move |_| container::Style {
            background: Some(Bg::Gradient(iced::Gradient::Linear(iced::gradient::Linear::new(iced::Radians(std::f32::consts::FRAC_PI_2)).add_stop(0.0, paper).add_stop(0.86, paper).add_stop(1.0, Color { r: paper.r * 0.9, g: paper.g * 0.86, b: paper.b * 0.78, a: 1.0 })))),
            border: Border { radius: iced::border::Radius { top_left: 10.0, bottom_left: 10.0, ..Default::default() }, ..Default::default() },
            ..Default::default()
        })
        .into()
}

/// How many on-screen px a millimetre of the first page is (the squares as on the board: 5 mm
/// are 19 px).
const PAGE_MM_PX: f32 = 3.8;

/// The first page: the paper as it will be (its squares to drag), the formats' outlines (the
/// corner to drag), "Genau", the rulings at the bottom.
fn first_page(app: &App, w: f32, h: f32) -> Element<'_, Message> {
    let s = &app.shelf;
    let page = canvas_widget(FirstPage { background: app.new_paper, spacing: app.new_spacing, page: (app.settings.new_w, app.settings.new_h), span: s.new_span.unwrap_or_else(|| handle_span(app.new_spacing)) }).width(w).height(h);
    // The rulings at the bottom, on a white card.
    let mut kinds = row![].spacing(14).align_y(Alignment::End);
    for (b, label) in [(Background::Blank, tr("Leer")), (Background::Lines, tr("Linien")), (Background::Grid, tr("Kästchen")), (Background::Dots, trc("paper", "Punkte")), (Background::Cornell, "Cornell")] {
        let on = app.new_paper == b;
        let spacing = if b == app.new_paper { app.new_spacing } else { app.settings.spacing_for(b) };
        let picture = container(canvas_widget(Sheet { background: b, spacing, mm_px: 1.4, radius: 5.0 }).width(46).height(56)).style(move |_| container::Style {
            border: Border { color: if on { theme::p().accent } else { Color::from_rgb8(0xB7, 0xB7, 0xBE) }, width: if on { 2.5 } else { 1.0 }, radius: 5.0.into() },
            ..Default::default()
        });
        let words = text(label).size(11.5).font(if on { theme::SANS_BOLD } else { theme::SANS }).color(Color::from_rgb8(0x3B, 0x3B, 0x42));
        kinds = kinds.push(container(button(column![picture, words].spacing(4).align_x(Alignment::Center)).padding(0).on_press(Message::NewPaper(b)).style(|_, _| button::Style::default())).id(paper_id(&format!("kind-{}", background_key(b)))));
    }
    let strip = container(kinds).center_x(w - 50.0).height(100).center_y(100).style(|_| container::Style {
        background: Some(Color { a: 0.96, ..Color::WHITE }.into()),
        border: Border { radius: 14.0.into(), ..Default::default() },
        shadow: Shadow { color: theme::alpha(Color::BLACK, 0.22), offset: Vector::new(0.0, 6.0), blur_radius: 22.0 },
        ..Default::default()
    });
    // The format in words; "Genau" opens every format and a size of its own.
    let (pw, ph) = (app.settings.new_w, app.settings.new_h);
    let exact = button(row![text(format_words(pw, ph)).size(13).font(theme::SANS_BOLD).color(Color::from_rgb8(0x3B, 0x3B, 0x42)), text(format!("· {} ›", tr("Genau"))).size(13).color(theme::p().accent)].spacing(6))
        .padding([5, 8])
        .on_press(sm(Msg::NewExactFormat(!s.new_exact_format)))
        .style(|_, _| button::Style { background: Some(Color { a: 0.9, ..Color::WHITE }.into()), border: Border { radius: 8.0.into(), ..Default::default() }, ..Default::default() });
    let mut layer = stack![container(page).id(page_id())].width(w).height(h);
    let geo = PageGeometry::new(w, h, app.new_paper);
    layer = layer.push(pin(container(exact).id(format_id("exact"))).x(geo.outlines.x).y(geo.outlines.y + geo.outlines.height + 8.0));
    layer = layer.push(pin(strip).x(28.0).y(h - 122.0));
    if s.new_exact_format {
        let card = container(column![format_picker_small(app), exact_size(app)].spacing(10)).padding(14).max_width(w - 40.0).style(theme::panel);
        layer = layer.push(pin(card).x(20.0).y((geo.outlines.y - 20.0).max(20.0)));
    }
    container(layer)
        .width(w)
        .height(h)
        .clip(true)
        .style(|_| container::Style { border: Border { radius: iced::border::Radius { top_right: 10.0, bottom_right: 10.0, ..Default::default() }, ..Default::default() }, ..Default::default() })
        .into()
}

/// "Genau" on the first page: Hoch/Quer and every format by name, "Eigene …".
fn format_picker_small(app: &App) -> Element<'_, Message> {
    let (w, h) = (app.settings.new_w, app.settings.new_h);
    let landscape = w > h;
    let found = format::find(w, h).map(|(f, _)| f.id);
    let custom = app.size_text.is_some() || found.is_none();
    let mut names = row![].spacing(6);
    for f in format::FORMATS {
        let (a, b) = format::oriented(f.width, f.height, f.id == "slide" || landscape);
        names = names.push(ui::small_choice(tr(f.name), !custom && found == Some(f.id)).on_press(Message::NewSize(a, b)));
    }
    names = names.push(ui::small_choice(tr("Eigene …"), custom).on_press(Message::CustomSize(true)));
    let (a, b) = format::oriented(w, h, !landscape);
    let turn = ui::small_choice(if landscape { tr("Hoch") } else { tr("Quer") }, false).on_press_maybe(((w - h).abs() >= 1.0).then_some(Message::NewSize(a, b)));
    column![row![text(format!("{:.0} × {:.0} mm", format::pt_to_mm(w), format::pt_to_mm(h))).font(theme::meta_font()).size(12).color(theme::p().muted), Space::new().width(Length::Fill), turn].align_y(Alignment::Center), names.wrap().vertical_spacing(6)].spacing(10).into()
}

fn background_key(b: Background) -> &'static str {
    match b {
        Background::Blank => "blank",
        Background::Lines => "lines",
        Background::Grid => "grid",
        Background::Dots => "dots",
        Background::Cornell => "cornell",
        Background::Text => "text",
    }
}

// --- drawing ---------------------------------------------------------------------------------------

/// The desk: wood grain (the design's wood) or its background, and the notebook's paper
/// peeking out behind it, turned a little.
struct Desk {
    wood: Option<(Color, Color)>,
    radius: f32,
    book: Rectangle,
    paper: Background,
    spacing: f32,
}

impl<M> canvas::Program<M> for Desk {
    type State = ();

    fn draw(&self, _state: &(), renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        let r = self.radius;
        let top = Shape::new(|b| {
            b.move_to(Point::new(0.0, h));
            b.line_to(Point::new(0.0, r));
            b.arc_to(Point::new(0.0, 0.0), Point::new(r, 0.0), r);
            b.line_to(Point::new(w - r, 0.0));
            b.arc_to(Point::new(w, 0.0), Point::new(w, r), r);
            b.line_to(Point::new(w, h));
            b.close();
        });
        match self.wood {
            Some((light, dark)) => {
                f.fill(&top, canvas::gradient::Linear::new(Point::ORIGIN, Point::new(0.0, h)).add_stop(0.0, light).add_stop(1.0, dark));
                // The grain: long, slightly wavy lines, darker.
                let grain = Stroke::default().with_color(Color { a: 0.16, ..Color::BLACK }).with_width(2.0);
                let mut x = 6.0;
                let mut i = 0u32;
                while x < w {
                    let wave = 3.0 + (i % 5) as f32;
                    let line = Shape::new(|b| {
                        b.move_to(Point::new(x, 0.0));
                        b.bezier_curve_to(Point::new(x + wave, h * 0.33), Point::new(x - wave, h * 0.66), Point::new(x + 1.0, h));
                    });
                    f.stroke(&line, grain);
                    x += 26.0 + ((i * 7) % 11) as f32;
                    i += 1;
                }
            }
            None => {
                let base = theme::p().chrome;
                let lift = theme::p().surface;
                f.fill(&top, canvas::gradient::Linear::new(Point::ORIGIN, Point::new(0.0, h)).add_stop(0.0, lift).add_stop(1.0, base));
            }
        }
        // The first page behind the notebook, turned 7°, with its paper.
        let b = self.book;
        let (pw, ph) = (b.width, b.height * 0.975);
        f.with_save(|f| {
            f.translate(Vector::new(b.x + b.width * 0.33 + pw / 2.0, b.y + b.height * 0.04 + ph / 2.0));
            f.rotate(7f32.to_radians());
            let sheet = Shape::rounded_rectangle(Point::new(-pw / 2.0 + 4.0, -ph / 2.0 + 14.0), Size::new(pw, ph), 12.0.into());
            f.fill(&sheet, Color { a: if theme::p().dark { 0.35 } else { 0.14 }, ..Color::BLACK });
            let origin = Point::new(-pw / 2.0, -ph / 2.0);
            f.fill(&Shape::rounded_rectangle(origin, Size::new(pw, ph), iced::border::Radius { top_left: 4.0, bottom_left: 4.0, top_right: 12.0, bottom_right: 12.0 }), theme::p().paper);
            // (No clip here: a canvas clip takes no turn and draws from its own corner.)
            draw_ruling(f, Point::new(origin.x + 3.0, origin.y + 3.0), Size::new(pw - 9.0, ph - 9.0), self.paper, self.spacing, 2.6);
        });
        // The notebook's shadow on the desk (softer on a light one).
        f.fill(&Shape::rounded_rectangle(Point::new(b.x + 6.0, b.y + 20.0), Size::new(b.width, b.height), 14.0.into()), Color { a: if theme::p().dark || self.wood.is_some() { 0.4 } else { 0.16 }, ..Color::BLACK });
        vec![f.into_geometry()]
    }
}

/// A paper's ruling from `origin`, `size` big, `mm_px` on-screen px a millimetre.
fn draw_ruling(f: &mut canvas::Frame, origin: Point, size: Size, background: Background, spacing: f32, mm_px: f32) {
    let step = (format::pt_to_mm(spacing) * mm_px).max(2.5);
    let line = Stroke::default().with_color(Color::from_rgb8(0xDD, 0xE2, 0xEA)).with_width(1.0);
    let (x0, y0, x1, y1) = (origin.x, origin.y, origin.x + size.width, origin.y + size.height);
    match background {
        Background::Grid => {
            let mut x = x0 + step;
            while x < x1 {
                f.stroke(&Shape::line(Point::new(x, y0), Point::new(x, y1)), line);
                x += step;
            }
            let mut y = y0 + step;
            while y < y1 {
                f.stroke(&Shape::line(Point::new(x0, y), Point::new(x1, y)), line);
                y += step;
            }
        }
        Background::Lines | Background::Cornell => {
            let lines = Stroke::default().with_color(Color::from_rgb8(0xC9, 0xCE, 0xD8)).with_width(1.0);
            let mut y = y0 + step;
            while y < y1 {
                f.stroke(&Shape::line(Point::new(x0, y), Point::new(x1, y)), lines);
                y += step;
            }
            if background == Background::Cornell {
                let x = x0 + size.width * 0.28;
                f.stroke(&Shape::line(Point::new(x, y0), Point::new(x, y1)), Stroke::default().with_color(Color::from_rgb8(0xD7, 0x19, 0x21)).with_width(1.0));
            }
        }
        Background::Dots => {
            let dots = Shape::new(|b| {
                let mut y = y0 + step;
                while y < y1 {
                    let mut x = x0 + step;
                    while x < x1 {
                        b.circle(Point::new(x, y), 1.2);
                        x += step;
                    }
                    y += step;
                }
            });
            f.fill(&dots, Color::from_rgb8(0xA0, 0xA8, 0xB6));
        }
        Background::Blank | Background::Text => {}
    }
}

/// A small sheet of a paper (the strips' pictures): white, rounded, its ruling.
struct Sheet {
    background: Background,
    spacing: f32,
    mm_px: f32,
    radius: f32,
}

impl<M> canvas::Program<M> for Sheet {
    type State = ();

    fn draw(&self, _state: &(), renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, bounds.size());
        let size = bounds.size();
        let shape = Shape::rounded_rectangle(Point::ORIGIN, size, self.radius.into());
        f.fill(&Shape::rounded_rectangle(Point::new(0.0, 3.0), size, self.radius.into()), Color { a: 0.18, ..Color::BLACK });
        f.fill(&shape, theme::p().paper);
        draw_ruling(&mut f, Point::new(2.0, 2.0), Size::new(size.width - 4.0, size.height - 4.0), self.background, self.spacing, self.mm_px);
        if !theme::p().dark {
            f.stroke(&Shape::rounded_rectangle(Point::new(0.5, 0.5), Size::new(size.width - 1.0, size.height - 1.0), self.radius.into()), Stroke::default().with_color(theme::alpha(theme::p().text, 0.12)).with_width(1.0));
        }
        vec![f.into_geometry()]
    }
}

/// Where the first page's parts lie (px in the page): the squares' handle, the formats'
/// outlines (anchored at their lower right corner) and their scale.
#[derive(Debug, Clone, Copy)]
struct PageGeometry {
    /// The handle's start and whether it runs down (lines) or across (squares, dots).
    handle: Point,
    down: bool,
    outlines: Rectangle,
    /// Page points to px for the outlines.
    scale: f32,
}

impl PageGeometry {
    fn new(w: f32, h: f32, background: Background) -> Self {
        let ow = (w * 0.56).min(250.0);
        let oh = (h * 0.47).min(270.0);
        let outlines = Rectangle::new(Point::new(w - 24.0 - ow, (h * 0.26).max(110.0)), Size::new(ow, oh));
        let scale = (ow / 1191.0).min(oh / 1191.0);
        let down = matches!(background, Background::Lines | Background::Cornell);
        PageGeometry { handle: if down { Point::new(40.0, 70.0) } else { Point::new(64.0, 88.0) }, down, outlines, scale }
    }
}

/// The open notebook's first page: its paper at [`PAGE_MM_PX`], the squares' handle ("5 mm ·
/// ziehen": dragged, the squares grow or shrink), the formats as outlines (the chosen one in
/// the accent, its corner dragged to any size; a click on another takes it).
struct FirstPage {
    background: Background,
    spacing: f32,
    page: (f32, f32),
    /// How many squares the handle spans (fixed while it is dragged).
    span: u32,
}

/// What a press on the first page holds.
#[derive(Debug, Default)]
pub struct PageDrag {
    what: Option<Held>,
}

#[derive(Debug, Clone, Copy)]
enum Held {
    /// The squares' handle: the spacing when it was grabbed.
    Handle,
    /// The format's corner.
    Corner,
}

impl FirstPage {
    fn step(&self) -> f32 {
        format::pt_to_mm(self.spacing) * PAGE_MM_PX
    }
    fn handle_len(&self) -> f32 {
        self.span.max(1) as f32 * self.step()
    }
    /// The formats shown as outlines (the chosen one's size and the usual ones), the way round
    /// the page is.
    fn outlines(&self) -> Vec<(&'static str, f32, f32)> {
        let landscape = self.page.0 > self.page.1;
        let mut out: Vec<(&'static str, f32, f32)> = ["a3", "a4", "a5", "slide"]
            .iter()
            .filter_map(|id| format::FORMATS.iter().find(|f| f.id == *id))
            .map(|f| {
                let (a, b) = format::oriented(f.width, f.height, f.id == "slide" || landscape);
                (if f.id == "slide" { "16:9" } else { f.name }, a, b)
            })
            .collect();
        if format::find(self.page.0, self.page.1).is_none_or(|(f, _)| !["a3", "a4", "a5", "slide"].contains(&f.id)) {
            out.push(("", self.page.0, self.page.1));
        }
        out
    }
}

/// Where the squares' handle ends on a first page `w` × `h` px (tests drag it).
pub fn handle_end(w: f32, h: f32, background: Background, spacing: f32) -> Point {
    let geo = PageGeometry::new(w, h, background);
    let len = handle_span(spacing) as f32 * format::pt_to_mm(spacing) * PAGE_MM_PX;
    if geo.down { Point::new(geo.handle.x, geo.handle.y + len) } else { Point::new(geo.handle.x + len, geo.handle.y) }
}

/// Where the chosen format's corner is on a first page `w` × `h` px, and the outlines' scale.
pub fn format_corner(w: f32, h: f32, background: Background, page: (f32, f32)) -> (Point, f32) {
    let geo = PageGeometry::new(w, h, background);
    let anchor = Point::new(geo.outlines.x + geo.outlines.width, geo.outlines.y + geo.outlines.height);
    (Point::new(anchor.x - page.0 * geo.scale, anchor.y - page.1 * geo.scale), geo.scale)
}

/// Spans a handle of about 240 px for a spacing (whole squares).
pub fn handle_span(spacing: f32) -> u32 {
    ((240.0 / (format::pt_to_mm(spacing) * PAGE_MM_PX)).round() as u32).clamp(1, 24)
}

impl canvas::Program<Message> for FirstPage {
    type State = PageDrag;

    fn update(&self, state: &mut PageDrag, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        use iced::touch::Event as T;
        let geo = PageGeometry::new(bounds.width, bounds.height, self.background);
        let local = |p: Point| Point::new(p.x - bounds.x, p.y - bounds.y);
        let (pressed, at) = match event {
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => (Some(true), cursor.position_over(bounds)?),
            iced::Event::Touch(T::FingerPressed { position, .. }) if bounds.contains(*position) => (Some(true), *position),
            iced::Event::Mouse(mouse::Event::CursorMoved { position }) | iced::Event::Touch(T::FingerMoved { position, .. }) => (None, *position),
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) | iced::Event::Touch(T::FingerLifted { .. } | T::FingerLost { .. }) => {
                return state.what.take().map(|h| canvas::Action::publish(sm(Msg::NewPageDone(matches!(h, Held::Corner)))).and_capture());
            }
            _ => return None,
        };
        let p = local(at);
        let anchor = Point::new(geo.outlines.x + geo.outlines.width, geo.outlines.y + geo.outlines.height);
        let (cw, ch) = (self.page.0 * geo.scale, self.page.1 * geo.scale);
        let corner = Point::new(anchor.x - cw, anchor.y - ch);
        if pressed == Some(true) {
            let end = if geo.down { Point::new(geo.handle.x, geo.handle.y + self.handle_len()) } else { Point::new(geo.handle.x + self.handle_len(), geo.handle.y) };
            let near = |a: Point, r: f32| a.distance(p) <= r;
            // The pill and the bracket's end take the squares, the corner the format.
            let pill = if geo.down { Rectangle::new(Point::new(geo.handle.x - 8.0, geo.handle.y - 34.0), Size::new(150.0, 28.0)) } else { Rectangle::new(Point::new(geo.handle.x + self.handle_len() / 2.0 - 70.0, geo.handle.y - 34.0), Size::new(140.0, 28.0)) };
            if self.background != Background::Blank && (near(end, 18.0) || pill.contains(p)) {
                state.what = Some(Held::Handle);
                return Some(canvas::Action::publish(sm(Msg::NewPageGrab)).and_capture());
            }
            if near(corner, 18.0) {
                state.what = Some(Held::Corner);
                return Some(canvas::Action::capture());
            }
            // Another format's outline (its upper left corner region): taken.
            for (_, a, b) in self.outlines() {
                let r = Rectangle::new(Point::new(anchor.x - a * geo.scale, anchor.y - b * geo.scale), Size::new(a * geo.scale, b * geo.scale));
                if Rectangle::new(r.position(), Size::new(r.width, 22.0)).contains(p) && ((a - self.page.0).abs() > 1.0 || (b - self.page.1).abs() > 1.0) {
                    return Some(canvas::Action::publish(Message::NewSize(a, b)).and_capture());
                }
            }
            return None;
        }
        match state.what? {
            Held::Handle => {
                let len = if geo.down { p.y - geo.handle.y } else { p.x - geo.handle.x };
                let spacing = paper::stretched(self.spacing, self.handle_len(), len.max(1.0));
                Some(canvas::Action::publish(Message::NewSpacing(spacing)).and_capture())
            }
            Held::Corner => {
                let (w, h) = ((anchor.x - p.x) / geo.scale, (anchor.y - p.y) / geo.scale);
                let (w, h) = format::snap(w.max(80.0), h.max(80.0), 0.04);
                Some(canvas::Action::publish(sm(Msg::NewCorner(w, h))).and_capture())
            }
        }
    }

    fn draw(&self, _state: &PageDrag, renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        let geo = PageGeometry::new(w, h, self.background);
        f.fill_rectangle(Point::ORIGIN, bounds.size(), theme::p().paper);
        // The ruling, lined up with the handle's start.
        let step = self.step().max(2.5);
        let shift = Point::new(geo.handle.x - (geo.handle.x / step).floor() * step - step, geo.handle.y - (geo.handle.y / step).floor() * step - step);
        draw_ruling(&mut f, shift, Size::new(w - shift.x, h - shift.y), self.background, self.spacing, PAGE_MM_PX);
        // The fold's shadow at the left.
        f.fill_rectangle(Point::ORIGIN, Size::new(26.0, h), canvas::gradient::Linear::new(Point::ORIGIN, Point::new(26.0, 0.0)).add_stop(0.0, Color { a: 0.22, ..Color::BLACK }).add_stop(1.0, Color::TRANSPARENT));
        let accent = theme::p().accent;
        if self.background != Background::Blank {
            // The bracket over whole squares, the pill with the size.
            let len = self.handle_len();
            let s = Stroke::default().with_color(accent).with_width(2.0);
            let (a, b) = if geo.down { (geo.handle, Point::new(geo.handle.x, geo.handle.y + len)) } else { (geo.handle, Point::new(geo.handle.x + len, geo.handle.y)) };
            f.stroke(&Shape::line(a, b), s);
            for e in [a, b] {
                let tick = if geo.down { Shape::line(Point::new(e.x - 11.0, e.y), Point::new(e.x + 11.0, e.y)) } else { Shape::line(Point::new(e.x, e.y - 11.0), Point::new(e.x, e.y + 11.0)) };
                f.stroke(&tick, s);
            }
            f.fill(&Shape::circle(b, 6.0), accent);
            let words = format!("{} · {}", paper::spacing_label(self.spacing).replace('.', ","), tr("ziehen"));
            let pw = words.chars().count() as f32 * 7.4 + 26.0;
            let at = if geo.down { Point::new(a.x + 18.0, a.y + len / 2.0 - 13.0) } else { Point::new(a.x + len / 2.0 - pw / 2.0, a.y - 30.0) };
            f.fill(&Shape::rounded_rectangle(at, Size::new(pw, 26.0), 13.0.into()), accent);
            f.fill_text(canvas::Text { content: words, position: Point::new(at.x + pw / 2.0, at.y + 13.0), color: theme::p().on_accent, size: 13.5.into(), font: theme::SANS_BOLD, align_x: iced::advanced::text::Alignment::Center, align_y: iced::alignment::Vertical::Center, ..Default::default() });
        }
        // The formats: the usual ones dashed, the one chosen in the accent with its corner.
        let anchor = Point::new(geo.outlines.x + geo.outlines.width, geo.outlines.y + geo.outlines.height);
        let quiet = Color::from_rgb8(0x9A, 0x9A, 0xA3);
        let label = |f: &mut canvas::Frame, at: Point, words: &str, c: Color| {
            f.fill_text(canvas::Text { content: words.to_string(), position: Point::new(at.x + 5.0, at.y + 3.0), color: c, size: 11.0.into(), font: theme::SANS_BOLD, ..Default::default() });
        };
        let chosen = (self.page.0, self.page.1);
        for (name, a, b) in self.outlines() {
            let on = (a - chosen.0).abs() < 1.0 && (b - chosen.1).abs() < 1.0;
            let (rw, rh) = (a * geo.scale, b * geo.scale);
            let o = Point::new(anchor.x - rw, anchor.y - rh);
            if on {
                continue;
            }
            let dash = Stroke { line_dash: canvas::LineDash { segments: &[4.0, 3.0], offset: 0 }, ..Stroke::default().with_color(quiet).with_width(1.5) };
            f.stroke(&Shape::rounded_rectangle(o, Size::new(rw, rh), 4.0.into()), dash);
            label(&mut f, o, &trf_name(name), Color::from_rgb8(0x6A, 0x6A, 0x72));
        }
        let (cw, ch) = (chosen.0 * geo.scale, chosen.1 * geo.scale);
        let o = Point::new(anchor.x - cw, anchor.y - ch);
        f.stroke(&Shape::rounded_rectangle(o, Size::new(cw, ch), 4.0.into()), Stroke::default().with_color(accent).with_width(2.5));
        let name = format::find(chosen.0, chosen.1).map(|(f, _)| if f.id == "slide" { "16:9" } else { f.name }).unwrap_or("");
        label(&mut f, o, &if name.is_empty() { format!("{:.0} × {:.0}", format::pt_to_mm(chosen.0), format::pt_to_mm(chosen.1)) } else { trf_name(name) }, accent);
        f.fill(&Shape::circle(o, 7.0), accent);
        f.fill(&Shape::circle(o, 3.0), theme::p().on_accent);
        // How: "Ecke ziehen, um das Format zu ändern", left of the outlines.
        let hint = tr("Ecke ziehen, um das Format zu ändern");
        let hx = 40.0f32.min(geo.outlines.x - 140.0).max(30.0);
        let hy = geo.outlines.y + 40.0;
        f.fill(&Shape::rectangle(Point::new(hx, hy), Size::new(124.0, 62.0)), theme::p().paper);
        f.fill_text(canvas::Text { content: wrap_words(hint, 17), position: Point::new(hx + 6.0, hy + 4.0), color: Color::from_rgb8(0x3B, 0x3B, 0x42), size: 13.5.into(), line_height: iced::widget::text::LineHeight::Absolute(iced::Pixels(19.0)), ..Default::default() });
        vec![f.into_geometry()]
    }

    fn mouse_interaction(&self, _state: &PageDrag, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        let Some(p) = cursor.position_in(bounds) else { return mouse::Interaction::default() };
        let geo = PageGeometry::new(bounds.width, bounds.height, self.background);
        let anchor = Point::new(geo.outlines.x + geo.outlines.width, geo.outlines.y + geo.outlines.height);
        let corner = Point::new(anchor.x - self.page.0 * geo.scale, anchor.y - self.page.1 * geo.scale);
        let end = if geo.down { Point::new(geo.handle.x, geo.handle.y + self.handle_len()) } else { Point::new(geo.handle.x + self.handle_len(), geo.handle.y) };
        if corner.distance(p) <= 18.0 {
            mouse::Interaction::ResizingDiagonallyDown
        } else if self.background != Background::Blank && end.distance(p) <= 18.0 {
            if geo.down { mouse::Interaction::ResizingVertically } else { mouse::Interaction::ResizingHorizontally }
        } else {
            mouse::Interaction::default()
        }
    }
}

/// A format's name in the app's language.
fn trf_name(name: &str) -> String {
    format::FORMATS.iter().find(|f| f.name == name).map(|f| tr(f.name).to_string()).unwrap_or_else(|| name.to_string())
}

/// Words broken into lines of about `width` characters (canvas text doesn't wrap).
fn wrap_words(s: &str, width: usize) -> String {
    let mut out = String::new();
    let mut line = 0;
    for w in s.split(' ') {
        if line > 0 && line + 1 + w.chars().count() > width {
            out.push('\n');
            line = 0;
        } else if line > 0 {
            out.push(' ');
            line += 1;
        }
        out.push_str(w);
        line += w.chars().count();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_handle_spans_whole_squares_of_about_240_px() {
        // 5 mm squares are 19 px: 13 of them.
        assert_eq!(handle_span(format::mm_to_pt(5.0)), 13);
        assert_eq!(handle_span(format::mm_to_pt(14.0)), 5);
        assert_eq!(handle_span(1.0), 24, "at most 24");
        assert_eq!(wrap_words("Ecke ziehen, um das Format zu ändern", 17), "Ecke ziehen, um\ndas Format zu\nändern");
    }
}
