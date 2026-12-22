//! Die Werkstatt (Einstellungen › Design › Werkstatt, boards r4/Werkstatt4 and r3/Designs2): an
//! editor working on a COPY of the design in use. Left the parts of the app, in the middle the
//! app in the copy's look (tap a thing to edit exactly that), right the controls ("Einfach" the
//! important ones, "Genau" all). What each control does is core `workshop`'s, the same as on the
//! tablet (Workshop.kt). While it is open the whole app shows the copy; colours that are hard to
//! read are reported as on import and never shown: the last readable state stays on screen.

use iced::widget::text::Wrapping;
use iced::widget::{Space, button, column, container, row, scrollable, stack, text, text_input};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Task, Theme};
use n0te_core::design::{self, Design};
use n0te_core::look;
use n0te_core::workshop::{self as ws, Kind, Part};

use crate::app::{App, Message};
use crate::i18n::{Lang, lang, tr, trf};
use crate::theme::{self, alpha, p};
use crate::ui::{self, Glyph, Kind as BtnKind};

/// The left column (r4/Werkstatt4: 216), the right one (326).
pub const LEFT_W: f32 = 236.0;
pub const RIGHT_W: f32 = 326.0;

fn en() -> bool {
    lang() == Lang::En
}

/// The Werkstatt while it is open.
#[derive(Debug, Clone)]
pub struct State {
    /// The copy being worked on.
    pub draft: Design,
    /// The design that was showing (shown again on "Abbrechen").
    pub original: String,
    pub part: Part,
    /// "Genau" (all controls) or "Einfach".
    pub exact: bool,
    /// The list or the words opened under a row (its key).
    pub open: Option<&'static str>,
    /// What was tapped in the preview (its row is marked).
    pub focus: Option<&'static str>,
    /// The words: English ones being edited.
    pub words_en: bool,
    /// What is typed into a colour's field (its key, the text).
    pub hex: Option<(&'static str, String)>,
    pub seed: u64,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Open,
    Cancel,
    Save,
    Part(Part),
    Exact(bool),
    Set(&'static str, String),
    Word(&'static str, String),
    WordsEn(bool),
    /// Opens (or closes) a row's list.
    Toggle(&'static str),
    /// Something tapped in the preview: its part and control.
    Focus(Part, &'static str),
    Hex(&'static str, String),
    Name(String),
    Surprise,
    Photo,
    Photos(Vec<std::path::PathBuf>),
    Share,
    Ai,
    Fix,
    Listen,
}

fn wm(m: Msg) -> Message {
    Message::Workshop(m)
}

/// Shows the copy as it is (only when it is readable: else the last readable state stays).
fn show(d: &Design) {
    if design::legibility(&d.colors).0.is_empty() {
        theme::show(theme::preview(d));
    }
}

/// Handles the Werkstatt's messages.
pub fn update(app: &mut App, m: Msg) -> Task<Message> {
    if let Msg::Open = m {
        let current = theme::p();
        let base = n0te_core::design::find(&current.id, &n0te_core::design::load_dir(&app.designs_dir)).clone();
        let draft = ws::copy_of(&base, &n0te_core::design::load_dir(&app.designs_dir), en());
        app.workshop = Some(State { draft, original: current.id.clone(), part: Part::Everywhere, exact: false, open: None, focus: None, words_en: en(), hex: None, seed: 1 });
        return Task::none();
    }
    let Some(st) = app.workshop.as_mut() else { return Task::none() };
    match m {
        Msg::Open => {}
        Msg::Cancel => {
            let id = st.original.clone();
            app.workshop = None;
            theme::set_theme(&id);
            app.reopen();
            return Task::none();
        }
        Msg::Save => {
            let (errors, _) = ws::problems(&st.draft);
            if let Some(e) = errors.first() {
                app.say(trf("Noch schwer lesbar: {}", &[&e.text(en())]));
                return Task::none();
            }
            let mut d = st.draft.clone();
            d.id = design::free_id(&d, &design::load_dir(&app.designs_dir));
            match design::save(&app.designs_dir, &d) {
                Ok(_) => {
                    app.workshop = None;
                    theme::load_imported(&app.designs_dir);
                    crate::looks::sound(n0te_core::sounds::Cue::Saved);
                    app.say(trf("„{}“ gesichert", &[&d.name]));
                    return Task::done(Message::SetTheme(theme::imported().into_iter().find(|t| t.id == d.id).map_or("nothing", |t| t.id.as_str())));
                }
                Err(e) => app.say(trf("Speichern ging nicht: {}", &[&e])),
            }
            return Task::none();
        }
        Msg::Part(p) => {
            st.part = p;
            st.open = None;
            st.focus = None;
        }
        Msg::Exact(on) => st.exact = on,
        Msg::Set(key, value) => {
            st.draft = ws::set(&st.draft, key, &value);
            if matches!(ws::control(key).map(|c| c.kind), Some(Kind::List)) {
                st.open = None;
            }
            if key.starts_with("c.") || key == "accent" || key == "paper" {
                st.hex = None;
            }
            crate::looks::sound(n0te_core::sounds::Cue::Toggle);
        }
        Msg::Word(key, w) => st.draft = ws::set_word(&st.draft, key, st.words_en, &w),
        Msg::WordsEn(on) => st.words_en = on,
        Msg::Toggle(key) => st.open = if st.open == Some(key) { None } else { Some(key) },
        Msg::Focus(part, key) => {
            st.part = part;
            st.focus = Some(key);
            if matches!(ws::control(key).map(|c| c.kind), Some(Kind::List | Kind::Words)) {
                st.open = Some(key);
            }
            if !ws::controls(part, false).iter().any(|c| c.key == key) {
                st.exact = true;
            }
        }
        Msg::Hex(key, t) => {
            if let Some(c) = design::parse_color(&t).filter(|_| t.trim().trim_start_matches('#').len() == 6) {
                st.draft = ws::set(&st.draft, key, &design::hex(c));
            }
            st.hex = Some((key, t));
        }
        Msg::Name(n) => {
            let n: String = n.chars().filter(|c| !c.is_control()).take(design::MAX_NAME).collect();
            st.draft.name = n;
        }
        Msg::Surprise => {
            st.seed = st.seed.wrapping_add(0x9E37_79B9);
            let s = st.seed ^ std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
            let name = st.draft.name.clone();
            st.draft = ws::surprise(&st.draft, s);
            st.draft.name = name;
            crate::looks::sound(n0te_core::sounds::Cue::Saved);
        }
        Msg::Photo => {
            return Task::perform(crate::dialogs::off_thread(|| crate::dialogs::pick_files(tr("Farben aus einem Foto"), &[(tr("Bilder"), &crate::images::EXTENSIONS[..])], false)), |files| wm(Msg::Photos(files)));
        }
        Msg::Photos(files) => {
            let Some(path) = files.into_iter().next() else { return Task::none() };
            match crate::images::thumbnail(&path, 64) {
                Some((rgba, w, h)) => {
                    let pal = ws::palette(&rgba, w, h);
                    st.draft = ws::from_palette(&st.draft, &pal);
                }
                None => app.say(tr("Das Bild ließ sich nicht lesen")),
            }
        }
        Msg::Share => {
            let d = st.draft.clone();
            let path = crate::app::free_path(&app.export_dir, &format!("n0te-Design {}", d.name), "json");
            match n0te_core::store::write_atomic(&path, design::to_json(&d).as_bytes()) {
                Ok(()) => {
                    app.say(trf("Design gespeichert: {}", &[&path.display()]));
                    app.last_export = Some(if cfg!(target_os = "ios") { path.clone() } else { path.parent().map(std::path::Path::to_path_buf).unwrap_or(path) });
                }
                Err(e) => app.say(trf("Speichern ging nicht: {}", &[&e])),
            }
            return Task::none();
        }
        Msg::Ai => return Task::done(Message::DesignPrompt),
        Msg::Fix => st.draft = ws::fix(&st.draft),
        Msg::Listen => {
            crate::looks::play(st.draft.look.sounds, n0te_core::sounds::Cue::Saved);
            return Task::none();
        }
    }
    if let Some(st) = &app.workshop {
        show(&st.draft);
    }
    Task::none()
}

// --- the screen ------------------------------------------------------------------------------------

/// The Werkstatt over the whole window.
pub fn view<'a>(app: &'a App, st: &'a State) -> Element<'a, Message> {
    let head = row![
        column![
            text(tr("Einstellungen › Design › Werkstatt")).size(16).font(theme::SANS_BOLD).color(p().text),
            text(tr("Dein Original bleibt erhalten. Unleserliche Farben meldet n0te wie heute beim Import.")).size(13).color(p().muted).wrapping(Wrapping::None),
        ]
        .spacing(2)
        .width(Length::Fill),
        container(ui::field(tr("Name"), &st.draft.name).on_input(|n| wm(Msg::Name(n))).width(220)).id(iced::widget::Id::new("workshop-name")),
        ui::btn(tr("Abbrechen"), BtnKind::Quiet).on_press(wm(Msg::Cancel)),
        container(ui::btn(tr("Sichern"), BtnKind::Primary).on_press(wm(Msg::Save))).id(iced::widget::Id::new("workshop-save")),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    let body = row![left(st), container(Space::new()).width(1).height(Length::Fill).style(theme::hairline), middle(app, st), container(Space::new()).width(1).height(Length::Fill).style(theme::hairline), right(st)].height(Length::Fill);
    let card = container(body).width(Length::Fill).height(Length::Fill).clip(true).style(theme::group);
    container(column![head, card].spacing(14)).padding([24, 28]).width(Length::Fill).height(Length::Fill).style(theme::chrome).into()
}

/// A row of the left column: an icon and a name, the chosen one tinted.
fn side_row<'a>(g: Glyph, name: &str, on: bool, m: Message) -> Element<'a, Message> {
    let r = row![ui::glyph(g, if on { p().text } else { alpha(p().text, 0.8) }, 18.0), text(name.to_string()).size(14).font(if on { theme::SANS_BOLD } else { theme::BODY_FACE }).color(if on { p().text } else { alpha(p().text, 0.8) }).wrapping(Wrapping::None)]
        .spacing(11)
        .align_y(Alignment::Center);
    button(container(r).height(40).align_y(Alignment::Center))
        .padding([0, 12])
        .width(Length::Fill)
        .on_press(m)
        .style(move |_, status| button::Style {
            background: if on { Some(p().surface_2.into()) } else { matches!(status, button::Status::Hovered | button::Status::Pressed).then(|| alpha(p().text, 0.06).into()) },
            border: Border { radius: theme::s().button.min(12.0).into(), ..Border::default() },
            ..Default::default()
        })
        .into()
}

fn left(st: &State) -> Element<'_, Message> {
    let mut col = column![container(theme::heading(tr("Werkstatt"), 22.0)).padding(Padding { left: 12.0, bottom: 10.0, ..Padding::ZERO })].spacing(3);
    for part in Part::ALL {
        col = col.push(container(side_row(part.glyph(), part.name(en()), st.part == part, wm(Msg::Part(part)))).id(iced::widget::Id::from(format!("workshop-part-{}", part.id()))));
    }
    col = col.push(Space::new().height(Length::Fill));
    col = col.push(container(side_row(Glyph::Wand, tr("Überrasch mich"), false, wm(Msg::Surprise))).id(iced::widget::Id::new("workshop-surprise")));
    col = col.push(side_row(Glyph::Picture, tr("Farben aus einem Foto"), false, wm(Msg::Photo)));
    col = col.push(side_row(Glyph::Text, tr("Mit KI beschreiben"), false, wm(Msg::Ai)));
    col = col.push(side_row(Glyph::Share, &theme::word("share"), false, wm(Msg::Share)));
    container(col).padding([20, 12]).width(LEFT_W).height(Length::Fill).into()
}

// --- the preview ---------------------------------------------------------------------------------

/// Something in the preview that edits exactly itself when tapped.
fn tap<'a>(content: impl Into<Element<'a, Message>>, part: Part, key: &'static str, focus: Option<&'static str>) -> Element<'a, Message> {
    let marked = focus == Some(key);
    button(content)
        .padding(0)
        .on_press(wm(Msg::Focus(part, key)))
        .style(move |_, status| button::Style {
            border: Border { color: if marked { p().accent } else if matches!(status, button::Status::Hovered) { alpha(p().accent, 0.5) } else { Color::TRANSPARENT }, width: if marked { 2.0 } else { 1.0 }, radius: 6.0.into() },
            ..Default::default()
        })
        .into()
}

/// A notebook card of the preview: a page of its paper, its name.
fn mini_card<'a>(name: &str, paper: n0te_core::notebook::Background) -> Element<'a, Message> {
    let sheet = iced::widget::canvas(Sheet { paper }).width(Length::Fill).height(118);
    let col = column![container(sheet).style(|_| container::Style { background: Some(p().paper.into()), border: Border { radius: theme::corners(theme::s().card.min(10.0), 11), ..Border::default() }, ..Default::default() }).clip(true), text(name.to_string()).size(14).font(theme::title_font()).color(p().text)].spacing(8);
    crate::looks::frame(crate::looks::Role::Card, name, button(col).padding(9).width(124).style(theme::card))
}

struct Sheet {
    paper: n0te_core::notebook::Background,
}

impl<M> iced::widget::canvas::Program<M> for Sheet {
    type State = ();
    fn draw(&self, _: &(), renderer: &iced::Renderer, _: &Theme, bounds: iced::Rectangle, _: iced::mouse::Cursor) -> Vec<iced::widget::canvas::Geometry> {
        use iced::widget::canvas::{Frame, Path, Stroke};
        use n0te_core::notebook::Background as B;
        let mut f = Frame::new(renderer, bounds.size());
        let line = Color::from_rgb8(0xDD, 0xE2, 0xEA);
        let step = 10.0;
        match self.paper {
            B::Grid => {
                let mut x = 0.0;
                while x < bounds.width {
                    f.stroke(&Path::line(iced::Point::new(x, 0.0), iced::Point::new(x, bounds.height)), Stroke::default().with_color(line).with_width(1.0));
                    x += step;
                }
                let mut y = 0.0;
                while y < bounds.height {
                    f.stroke(&Path::line(iced::Point::new(0.0, y), iced::Point::new(bounds.width, y)), Stroke::default().with_color(line).with_width(1.0));
                    y += step;
                }
            }
            B::Lines => {
                let mut y = 8.0;
                while y < bounds.height {
                    f.stroke(&Path::line(iced::Point::new(0.0, y), iced::Point::new(bounds.width, y)), Stroke::default().with_color(line).with_width(1.0));
                    y += 8.0;
                }
            }
            _ => {
                let mut y = 4.0;
                while y < bounds.height {
                    let mut x = 4.0;
                    while x < bounds.width {
                        f.fill(&Path::circle(iced::Point::new(x, y), 0.8), Color::from_rgb8(0xA8, 0xB0, 0xBE));
                        x += 8.0;
                    }
                    y += 8.0;
                }
            }
        }
        vec![f.into_geometry()]
    }
}

fn middle<'a>(app: &'a App, st: &'a State) -> Element<'a, Message> {
    let f = st.focus;
    let exact = ui::seg(&[tr("Einfach"), tr("Genau")], usize::from(st.exact), |i| wm(Msg::Exact(i == 1)), None);
    let hint = row![text(tr("Tippe in der Vorschau auf etwas, um genau das zu ändern.")).size(14).color(p().muted).width(Length::Fill), container(exact).width(200)].align_y(Alignment::Center);
    // The bar: the tools, the pen chosen (in the accent).
    let tools = [Glyph::Back, Glyph::Split, Glyph::Pen, Glyph::Marker, Glyph::Lasso, Glyph::Text, Glyph::Plus];
    let mut bar = row![].spacing(5).align_y(Alignment::Center);
    for (i, g) in tools.iter().enumerate() {
        let on = i == 2;
        bar = bar.push(container(ui::glyph(*g, if on { p().on_accent } else { p().text }, 19.0)).center(36).style(move |_| container::Style {
            background: on.then(|| p().accent.into()),
            border: Border { radius: theme::corners(theme::s().button.min(18.0), 12), ..Border::default() },
            ..Default::default()
        }));
    }
    let bar = container(bar).padding([6, 10]).style(ui::bar_style(26.0));
    let title = crate::looks::title(&crate::looks::library_title(app.entries.len().max(3)), 40.0);
    let cards = row![mini_card("Analysis", n0te_core::notebook::Background::Grid), mini_card("Physik", n0te_core::notebook::Background::Lines), mini_card("Skizzen", n0te_core::notebook::Background::Dots)].spacing(18);
    // A menu, two settings rows and the buttons: Welten5's five things.
    let menu = ui::menu(220.0, vec![ui::item(Glyph::Pen, &theme::word("rename"), None, wm(Msg::Focus(Part::FontsWords, "words"))), ui::item(Glyph::Pin, &theme::word("pin"), None, wm(Msg::Focus(Part::FontsWords, "words"))), ui::item_danger(Glyph::Trash, &theme::word("delete"), wm(Msg::Focus(Part::FontsWords, "words")))]);
    let choice: Element<'a, Message> = if theme::look().choices == look::Choices::Text {
        row![text(tr("Kästchen")).size(14).color(p().muted), ui::glyph(Glyph::Forward, p().muted, 14.0)].spacing(4).align_y(Alignment::Center).into()
    } else {
        container(row![text(tr("Kästchen")).size(14).color(p().text).width(Length::Fill), ui::glyph(Glyph::ChevronDown, p().muted, 14.0)].align_y(Alignment::Center)).padding([8, 12]).width(130).style(|t| {
            let f = theme::field(t, iced::widget::text_input::Status::Active);
            container::Style { background: Some(f.background), border: f.border, ..Default::default() }
        })
        .into()
    };
    let rows = crate::rows::card(
        "",
        vec![
            container(row![text(tr("Seitenzahlen")).size(15).color(p().text).width(Length::Fill), ui::switch(true)].align_y(Alignment::Center)).padding([12, 16]).into(),
            container(row![text(tr("Papier")).size(15).color(p().text).width(Length::Fill), choice].align_y(Alignment::Center)).padding([10, 16]).into(),
        ],
    );
    let side = column![tap(menu, Part::Menus, "corners", f), tap(container(rows).width(240), Part::Menus, "choices", f)].spacing(16);
    let buttons = row![
        tap(ui::btn(&theme::word("new_notebook"), BtnKind::Primary).on_press(wm(Msg::Focus(Part::Everywhere, "accent"))), Part::Everywhere, "accent", f),
        ui::btn(tr("Importieren"), BtnKind::Secondary).on_press(wm(Msg::Focus(Part::Everywhere, "border"))),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    let toast = crate::looks::frame(crate::looks::Role::Toast, "toast", container(row![ui::glyph(Glyph::Mark, p().text, 16.0), text(crate::looks::saved_said(tr("Gemerkt"))).size(13).font(theme::meta_font()).color(p().text)].spacing(8).align_y(Alignment::Center)).padding([8, 16]).style({
        let style: Box<dyn Fn(&iced::Theme) -> iced::widget::container::Style> = if crate::looks::framed() { Box::new(theme::bare) } else { Box::new(ui::bar_style(20.0)) };
        style
    }));
    let stage = column![
        tap(bar, Part::Bar, "bar_form", f),
        Space::new().height(22),
        tap(title, Part::FontsWords, "heading_font", f),
        Space::new().height(18),
        row![tap(cards, Part::Library, "corners", f), Space::new().width(Length::Fill), side].align_y(Alignment::Start),
        Space::new().height(Length::Fill),
        row![buttons, Space::new().width(Length::Fill), tap(toast, Part::FontsWords, "words", f)].align_y(Alignment::Center),
    ]
    .padding([20, 24])
    .height(Length::Fill);
    // The backdrop behind it all (tap the empty ground: the mood and the backdrop).
    let ground = button(Space::new().width(Length::Fill).height(Length::Fill)).padding(0).on_press(wm(Msg::Focus(Part::Backdrops, "backdrop"))).style(|_, _| button::Style::default());
    let layers = match crate::looks::backdrop() {
        Some(b) => stack![b, ground],
        None => stack![ground],
    }
    .width(Length::Fill)
    .height(Length::Fill);
    let preview = container(layers.push(stage)).width(Length::Fill).height(Length::Fill).clip(true).style(|_| container::Style {
        background: Some(p().chrome.into()),
        border: Border { color: alpha(p().text, 0.18), width: 1.0, radius: theme::s().panel.min(22.0).into() },
        ..Default::default()
    });
    container(column![hint, preview].spacing(14)).padding(20).width(Length::Fill).height(Length::Fill).into()
}

// --- the controls -----------------------------------------------------------------------------------

fn caption<'a>(t: &str, marked: bool) -> Element<'a, Message> {
    text(t.to_string()).size(13.5).font(theme::SANS_BOLD).color(if marked { p().accent } else { alpha(p().text, 0.85) }).into()
}

/// A choice button of a Segments control (in its own face for the faces).
fn seg_button<'a>(name: &str, face: &str, on: bool, m: Message) -> Element<'a, Message> {
    let font = look::Font::parse(face).map(|f| theme::face(f, false)).unwrap_or(theme::BODY_FACE);
    let size = if name.chars().count() > 12 { 11.5 } else { 13.5 };
    let label = text(name.to_string()).size(size).font(font).color(p().text).wrapping(Wrapping::None);
    button(container(label).center_x(Length::Fill).center_y(44.0))
        .padding([0, 10])
        .width(Length::Fill)
        .height(44)
        .on_press(m)
        .style(move |_, status| button::Style {
            background: Some(Background::Color(if matches!(status, button::Status::Hovered) { p().surface_2 } else { p().surface })),
            border: Border { color: if on { p().accent } else { p().border }, width: 2.0, radius: theme::corners(theme::s().button.min(13.0), 41) },
            ..Default::default()
        })
        .into()
}

fn swatch<'a>(color: Color, on: bool, m: Message) -> Element<'a, Message> {
    let dot = container(Space::new()).width(34).height(34).style(move |_| container::Style { background: Some(color.into()), border: Border { color: alpha(p().text, 0.25), width: 1.0, radius: 17.0.into() }, ..Default::default() });
    button(dot).padding(3).on_press(m).style(move |_, _| button::Style { border: Border { color: if on { p().text } else { Color::TRANSPARENT }, width: 3.0, radius: 20.0.into() }, ..Default::default() }).into()
}

/// A Next-like row: the name, what it is now, › (opens its list under it).
fn list_row<'a>(name: &str, value: String, open: bool, marked: bool, m: Message) -> Element<'a, Message> {
    let r = row![
        text(name.to_string()).size(14).color(if marked { p().accent } else { p().text }).width(Length::Fill).wrapping(Wrapping::None),
        text(theme::cased(&value)).size(11).font(theme::meta_font()).color(p().muted).wrapping(Wrapping::None),
        ui::glyph(if open { Glyph::ChevronDown } else { Glyph::Forward }, p().muted, 14.0),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    button(container(r).height(40).align_y(Alignment::Center)).padding([0, 14]).width(Length::Fill).on_press(m).style(ui::item_style(false)).into()
}

fn right(st: &State) -> Element<'_, Message> {
    let d = &st.draft;
    let mut col = column![].spacing(11);
    // Hard to read: said at the top, with the way out.
    let (errors, warnings) = ws::problems(d);
    if let Some(e) = errors.first() {
        col = col.push(
            container(column![text(trf("Schwer lesbar: {}", &[&e.text(en())])).size(13).color(p().accent), row![text(tr("n0te zeigt die letzte lesbare Fassung.")).size(12).color(p().muted).width(Length::Fill), ui::btn(tr("Lesbar machen"), BtnKind::Secondary).on_press(wm(Msg::Fix))].spacing(8).align_y(Alignment::Center)].spacing(6))
                .padding(12)
                .style(theme::group),
        );
    } else if let Some(w) = warnings.first() {
        col = col.push(text(w.text(en())).size(12).color(p().muted));
    }
    let mut rows: Vec<Element<'_, Message>> = Vec::new();
    fn flush<'a>(col: &mut iced::widget::Column<'a, Message>, rows: &mut Vec<Element<'a, Message>>) {
        if !rows.is_empty() {
            let c = std::mem::replace(col, column![]);
            *col = c.push(container(iced::widget::Column::with_children(std::mem::take(rows))).padding([3, 0]).style(theme::group));
        }
    }
    for c in ws::controls(st.part, st.exact) {
        let marked = st.focus == Some(c.key);
        let value = ws::get(d, c.key);
        match c.kind {
            Kind::Segments => {
                flush(&mut col, &mut rows);
                col = col.push(caption(c.name(en()), marked));
                let opts = ws::options(c.key);
                // Long names ("Federmäppchen") take two to a row.
                let per = if c.key == "heading_font" || opts.iter().any(|o| o.de.chars().count() > 10) { 2 } else { opts.len().clamp(2, 3) };
                let mut grid = column![].spacing(8);
                for chunk in opts.chunks(per) {
                    let mut r = row![].spacing(8);
                    for o in chunk {
                        r = r.push(seg_button(if en() { &o.en } else { &o.de }, o.face, o.value == value, wm(Msg::Set(c.key, o.value.clone()))));
                    }
                    for _ in chunk.len()..per {
                        r = r.push(Space::new().width(Length::Fill));
                    }
                    grid = grid.push(r);
                }
                col = col.push(grid);
            }
            Kind::Swatches => {
                flush(&mut col, &mut rows);
                col = col.push(caption(c.name(en()), marked));
                let mut r = row![].spacing(4).align_y(Alignment::Center);
                for o in ws::options(c.key) {
                    let colr = design::parse_color(&o.value).map(theme::rgb_of).unwrap_or(Color::BLACK);
                    r = r.push(swatch(colr, o.value == value, wm(Msg::Set(c.key, o.value.clone()))));
                }
                col = col.push(r.wrap());
            }
            Kind::List => {
                let open = st.open == Some(c.key);
                rows.push(list_row(c.name(en()), ws::shown(d, c.key, en()), open, marked, wm(Msg::Toggle(c.key))));
                if open {
                    for o in ws::options(c.key) {
                        rows.push(ui::check_item(Glyph::Check, if en() { &o.en } else { &o.de }, o.value == value, wm(Msg::Set(c.key, o.value.clone()))));
                    }
                    if c.key == "sounds" {
                        rows.push(ui::item(Glyph::Speaker, tr("Anhören"), None, wm(Msg::Listen)));
                    }
                }
            }
            Kind::Words => {
                let open = st.open == Some(c.key);
                rows.push(list_row(c.name(en()), ws::shown(d, c.key, en()), open, marked, wm(Msg::Toggle(c.key))));
                if open {
                    flush(&mut col, &mut rows);
                    col = col.push(words(st));
                }
            }
            Kind::Slider { lo, hi, step } => {
                flush(&mut col, &mut rows);
                let v: f32 = value.parse().unwrap_or(lo);
                col = col.push(row![caption(c.name(en()), marked), Space::new().width(Length::Fill), text(ws::shown(d, c.key, en())).size(12).font(theme::meta_font()).color(p().muted)].align_y(Alignment::Center));
                let key = c.key;
                col = col.push(container(iced::widget::slider(lo..=hi, v, move |x| wm(Msg::Set(key, format!("{x}")))).step(step).style(theme::slider_style)).height(32).center_y(32));
            }
            Kind::Switch => {
                let on = value == "1";
                rows.push(ui::switch_item(None, c.name(en()), on, wm(Msg::Set(c.key, if on { "0" } else { "1" }.into()))));
            }
            Kind::Color => {
                flush(&mut col, &mut rows);
                let colr = design::parse_color(&value).map(theme::rgb_of).unwrap_or(Color::BLACK);
                let typed = st.hex.as_ref().filter(|(k, _)| *k == c.key).map_or(value.clone(), |(_, t)| t.clone());
                let key = c.key;
                let field = text_input("#rrggbb", &typed).on_input(move |t| wm(Msg::Hex(key, t))).padding([8, 10]).size(13).font(theme::MONO).style(theme::field).width(110);
                col = col.push(row![container(Space::new()).width(22).height(22).style(move |_| container::Style { background: Some(colr.into()), border: Border { color: alpha(p().text, 0.3), width: 1.0, radius: 11.0.into() }, ..Default::default() }), text(c.name(en()).to_string()).size(14).color(if marked { p().accent } else { p().text }).width(Length::Fill), field].spacing(10).align_y(Alignment::Center));
            }
        }
    }
    flush(&mut col, &mut rows);
    container(scrollable(container(col).padding([20, 18])).height(Length::Fill).direction(theme::thin()).style(theme::scroll_thin)).width(RIGHT_W).height(Length::Fill).into()
}

/// The words a design renames: n0te's word, the field with the design's.
fn words(st: &State) -> Element<'_, Message> {
    let mut col = column![container(ui::seg(&["Deutsch", "English"], usize::from(st.words_en), |i| wm(Msg::WordsEn(i == 1)), None)).padding([4, 0])].spacing(6);
    for &(key, de, en_word) in look::WORDS {
        let own = if st.words_en { st.draft.look.words.en.get(key) } else { st.draft.look.words.de.get(key) };
        let plain = if st.words_en { en_word } else { de };
        col = col.push(row![text(plain).size(13).color(p().muted).width(120).wrapping(Wrapping::None), text_input(plain, own.map_or("", String::as_str)).on_input(move |w| wm(Msg::Word(key, w))).padding([6, 10]).size(13).style(theme::field)].spacing(8).align_y(Alignment::Center));
    }
    container(col).padding([8, 12]).style(theme::group).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_shows_its_controls_and_every_control_has_its_words_in_english() {
        for part in Part::ALL {
            for exact in [false, true] {
                for c in ws::controls(part, exact) {
                    assert!(!c.name(true).is_empty() && !c.name(false).is_empty());
                }
            }
        }
    }
}
