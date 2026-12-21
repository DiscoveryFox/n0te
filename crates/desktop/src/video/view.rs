//! How the player looks (Android's Video.kt, the same sizes): the floating mini player, the
//! player in its frame on a video page, the panel (transcript, chapters, marks, tools), the
//! chips and the stills' badges on the pages, "+ → Video".

use iced::widget::{Space, button, column, container, mouse_area, opaque, pin, row, scrollable, slider, text, text_input};
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Length, Padding, Point, Rectangle, Shadow, Size, Vector};
use n0te_core::video::{self as v, RefKind, player};

use super::{BAR_H, Msg, Player, Tab, float_rect, vm};
use crate::app::{App, Message, Screen};
use crate::i18n::{tr, trf};
use crate::theme::{self, alpha, p};
use crate::ui::{self, Glyph};

/// A round control on the dark player (white icon), `size` px.
fn ctl<'a>(g: Glyph, size: f32, m: Option<Msg>) -> Element<'a, Message> {
    let on = m.is_some();
    button(container(ui::glyph(g, if on { Color::WHITE } else { alpha(Color::WHITE, 0.4) }, size * 0.6)).center(size))
        .padding(0)
        .width(size)
        .height(size)
        .on_press_maybe(m.map(vm))
        .style(|_, status| button::Style {
            background: matches!(status, button::Status::Hovered | button::Status::Pressed).then(|| Background::Color(alpha(Color::WHITE, 0.16))),
            border: Border { radius: 99.0.into(), ..Default::default() },
            ..Default::default()
        })
        .into()
}

/// The sound control on the dark player: the speaker, struck through (and dimmed) while muted.
fn sound_ctl<'a>(muted: bool, size: f32) -> Element<'a, Message> {
    let icon = ui::glyph(Glyph::Speaker, if muted { alpha(Color::WHITE, 0.55) } else { Color::WHITE }, size * 0.6);
    let content: Element<'a, Message> = if muted {
        let slash = iced::widget::canvas(Slash { color: p().accent }).width(size * 0.7).height(size * 0.7);
        iced::widget::stack![container(icon).center(size * 0.7), slash].into()
    } else {
        icon
    };
    button(container(content).center(size))
        .padding(0)
        .width(size)
        .height(size)
        .on_press(vm(Msg::Mute))
        .style(|_, status| button::Style {
            background: matches!(status, button::Status::Hovered | button::Status::Pressed).then(|| Background::Color(alpha(Color::WHITE, 0.16))),
            border: Border { radius: 99.0.into(), ..Default::default() },
            ..Default::default()
        })
        .into()
}

/// A line across a control (sound off).
struct Slash {
    color: Color,
}

impl<M> iced::widget::canvas::Program<M> for Slash {
    type State = ();

    fn draw(&self, _state: &(), renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, _cursor: iced::mouse::Cursor) -> Vec<iced::widget::canvas::Geometry> {
        use iced::widget::canvas::{Frame, Path, Stroke};
        let mut frame = Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        let line = Path::line(Point::new(w * 0.12, h * 0.88), Point::new(w * 0.88, h * 0.12));
        frame.stroke(&line, Stroke::default().with_color(self.color).with_width(2.0));
        vec![frame.into_geometry()]
    }
}

/// What a video of the browser's page is called in a menu: its own name, else "Video 2".
pub fn page_video_name(v: &player::PageVideo, i: usize) -> String {
    if !v.title.is_empty() { v.title.clone() } else { trf("Video {}", &[&(i + 1)]) }
}

/// Its line under the name: how long, from where, whether it plays.
pub fn page_video_meta(v: &player::PageVideo) -> String {
    let mut parts: Vec<String> = Vec::new();
    if v.duration > 0.0 {
        parts.push(v::fmt_time(v.duration));
    }
    if !v.host.is_empty() {
        parts.push(v.host.clone());
    }
    if v.playing {
        parts.push(tr("läuft").to_string());
    }
    parts.join(" · ")
}

/// "Video im Mini-Player" / "Video als Seite" on a page with several videos: which one (0.52.0;
/// a small menu where the browser's menu was).
fn pick_menu(pk: &super::Pick) -> Element<'_, Message> {
    let mut items: Vec<Element<'_, Message>> = vec![ui::section(&trf("{} Videos auf der Seite", &[&pk.videos.len()]))];
    for (i, v) in pk.videos.iter().enumerate() {
        let words = column![
            text(crate::library::fit(&page_video_name(v, i), 34)).size(14).wrapping(text::Wrapping::None),
            text(page_video_meta(v)).size(11).color(p().muted).wrapping(text::Wrapping::None),
        ]
        .spacing(1)
        .width(Length::Fill);
        let r = row![ui::glyph(if v.playing { Glyph::Play } else { Glyph::Video }, alpha(p().text, 0.85), 19.0), words].spacing(14).align_y(Alignment::Center);
        items.push(container(button(r).padding([7, 16]).width(Length::Fill).on_press(vm(Msg::PickVideo(Some(i)))).style(ui::item_style(false))).id(crate::web::pane::id(&format!("pick-video-{i}"))).into());
    }
    iced::widget::Stack::new()
        .push(crate::widgets::dismiss(vm(Msg::PickVideo(None))))
        .push(crate::widgets::popup(pk.at, opaque(crate::web::pane::compact(items))))
        .into()
}

/// A small text control on the dark player ("−10", "1,5×").
fn ctl_text<'a>(label: String, w: f32, m: Msg) -> Element<'a, Message> {
    button(container(text(label).size(12).color(Color::WHITE).font(theme::meta_font())).center_y(30).center_x(w))
        .padding(0)
        .width(w)
        .height(30)
        .on_press(vm(m))
        .style(|_, status| button::Style {
            background: matches!(status, button::Status::Hovered | button::Status::Pressed).then(|| Background::Color(alpha(Color::WHITE, 0.16))),
            border: Border { radius: 15.0.into(), ..Default::default() },
            ..Default::default()
        })
        .into()
}

fn dark(_: &iced::Theme) -> container::Style {
    container::Style { background: Some(Color::from_rgb8(0x11, 0x11, 0x14).into()), text_color: Some(Color::WHITE), ..Default::default() }
}

/// The video's picture `w` × `h` px: its part of the player page's newest picture, else what
/// is going on.
fn picture<'a>(pl: &'a Player, w: f32, h: f32) -> Element<'a, Message> {
    let frame = pl.view.as_ref().ok().and_then(|v| v.frame());
    let shown: Element<'a, Message> = match (frame, pl.state.picture_rect()) {
        (Some(f), Some([x, y, cw, ch])) => {
            let k = f.info.scale.max(0.01);
            let s = (w / (cw * k)).min(h / (ch * k));
            let (fw, fh) = (f.info.width as f32 * s, f.info.height as f32 * s);
            let (ox, oy) = ((w - cw * k * s) / 2.0, (h - ch * k * s) / 2.0);
            let img = crate::widgets::live(&f.handle, |i| i.width(Length::Fixed(fw)).height(Length::Fixed(fh)).content_fit(ContentFit::Fill));
            container(pin(img).x(ox - x * k * s).y(oy - y * k * s)).width(w).height(h).clip(true).into()
        }
        _ => {
            let why = match &pl.view {
                Err(e) => e.clone(),
                Ok(_) if pl.state.ok => String::new(),
                Ok(_) if pl.opened.elapsed().as_secs() > 8 => tr("Kein Video zu sehen – „Zur Videoseite“ zeigt die Seite (vielleicht will sie eine Anmeldung oder Zustimmung)").to_string(),
                Ok(_) => tr("Lädt …").to_string(),
            };
            container(text(why).size(12).color(alpha(Color::WHITE, 0.75)).align_x(iced::alignment::Horizontal::Center)).center(Length::Fill).padding(12).into()
        }
    };
    let area = mouse_area(container(shown).width(w).height(h).style(dark)).on_press(vm(Msg::Toggle)).interaction(iced::mouse::Interaction::Pointer);
    area.into()
}

/// The player: its picture `w` wide, the controls under it.
fn player_card<'a>(app: &'a App, pl: &'a Player, w: f32, floating: bool) -> Element<'a, Message> {
    let h = w / pl.aspect();
    let s = &pl.state;
    let t = pl.now();
    let dur = if s.duration > 0.0 { s.duration } else { pl.video.duration.max(t).max(1.0) };
    let seek = slider(0.0..=dur, t.min(dur), |x| vm(Msg::Seek(x))).step(0.5).style(|_, _| slider::Style {
        rail: slider::Rail { backgrounds: (Background::Color(p().accent), Background::Color(alpha(Color::WHITE, 0.25))), width: 3.0, border: Border { radius: 2.0.into(), ..Default::default() } },
        handle: slider::Handle { shape: slider::HandleShape::Circle { radius: 6.0 }, background: Background::Color(Color::WHITE), border_width: 0.0, border_color: Color::TRANSPARENT },
    });
    let playing = s.playing();
    let time = format!("{} / {}", v::fmt_time(t), v::fmt_time(dur));
    let wide = w >= 300.0;
    let mut bar: Vec<Element<'a, Message>> = Vec::new();
    if floating {
        bar.push(crate::widgets::tip(crate::widgets::grip("⠿", iced::mouse::Interaction::Grab, |d| vm(Msg::Drag(d)), vm(Msg::DragEnd)), tr("Ziehen: verschieben")));
    }
    bar.push(ctl(if playing { Glyph::Pause } else { Glyph::Play }, 32.0, Some(Msg::Toggle)));
    bar.push(ctl_text("−10".into(), 34.0, Msg::Skip(-player::SKIP_S)));
    bar.push(ctl_text("+10".into(), 34.0, Msg::Skip(player::SKIP_S)));
    if wide {
        bar.push(container(text(time).size(11).color(alpha(Color::WHITE, 0.8)).font(theme::meta_font()).wrapping(text::Wrapping::None)).padding([0, 4]).into());
    }
    // 0.51.1: the few things used all the time; speed, the important mark, the transcript, the
    // page and docking are under ⋯ (✕ and the size grip sit in the picture's corners).
    bar.push(Space::new().width(Length::Fill).into());
    // 0.52.0: the sound, struck through while it is off.
    bar.push(crate::widgets::tip(container(sound_ctl(s.ok && s.muted, 30.0)).id(crate::web::pane::id("video-sound")), if s.muted { tr("Ton an") } else { tr("Ton aus") }));
    let notes = !app.read_only();
    bar.push(crate::widgets::tip(ctl(Glyph::Clock, 30.0, notes.then_some(Msg::Chip)), tr("Zeitmarke einfügen (Alt+T)")));
    bar.push(crate::widgets::tip(ctl(Glyph::Camera, 30.0, notes.then_some(Msg::Still)), tr("Standbild einfügen (Alt+S)")));
    bar.push(crate::widgets::tip(container(ctl_text("⋯".into(), 32.0, Msg::More(!pl.more))).id(crate::web::pane::id("video-more")), tr("Mehr")));
    let controls = column![
        container(seek).padding([2, 8]).height(22).center_y(22),
        iced::widget::Row::with_children(bar).spacing(0).align_y(Alignment::Center).height(BAR_H - 24.0).padding([0, 4]),
    ];
    let ab = pl.ab.active().map(|(a, b)| container(text(trf("Wiederholt {}–{}", &[&v::fmt_time(a), &v::fmt_time(b)])).size(11).color(Color::WHITE)).padding([2, 8]).style(|_| container::Style { background: Some(alpha(p().accent, 0.85).into()), border: Border { radius: 8.0.into(), ..Default::default() }, ..Default::default() }));
    let mut pic = iced::widget::Stack::new().push(picture(pl, w, h));
    if let Some(ab) = ab {
        pic = pic.push(pin(ab).x(8.0).y(8.0));
    }
    // ✕ (top right) and, floating, the size grip (bottom right): always in sight.
    let round = |c: Element<'a, Message>| container(c).center(28).style(|_| container::Style { background: Some(Color { a: 0.55, ..Color::BLACK }.into()), border: Border { radius: 14.0.into(), ..Default::default() }, ..Default::default() });
    let close = button(round(ui::glyph(Glyph::Close, Color::WHITE, 14.0))).padding(0).on_press(vm(Msg::Close)).style(|_, _| button::Style::default());
    pic = pic.push(pin(crate::widgets::tip(container(close).id(crate::web::pane::id("video-close")), tr("Schließen"))).x(w - 34.0).y(6.0));
    if floating {
        let grip = crate::widgets::grip("⤡", iced::mouse::Interaction::ResizingDiagonallyDown, |d| vm(Msg::Resize(d)), vm(Msg::DragEnd));
        pic = pic.push(pin(crate::widgets::tip(round(grip.into()), tr("Ziehen: Größe"))).x(w - 32.0).y(h - 32.0));
    }
    let card = column![pic, controls].width(w);
    container(card)
        .style(|_| container::Style {
            background: Some(Color::from_rgb8(0x11, 0x11, 0x14).into()),
            border: Border { radius: 12.0.into(), ..Default::default() },
            shadow: Shadow { color: Color { a: 0.35, ..Color::BLACK }, offset: Vector::new(0.0, 6.0), blur_radius: 24.0 },
            ..Default::default()
        })
        .clip(true)
        .into()
}

/// The panel's place (window px): on the right below the editor's bar.
pub fn panel_rect(app: &App) -> Rectangle {
    // 0.51.1: not the whole height any more — at most 60 % (and 460 px), the notes stay in sight.
    let w = 340.0f32.min(app.window.width * 0.42);
    let h = ((app.window.height - 64.0 - 16.0) * 0.6).clamp(200.0, 460.0);
    Rectangle::new(Point::new(app.window.width - w - 16.0, 64.0), Size::new(w, h))
}

/// ⋯ on the player (0.51.1): a small menu above its bar's right end (`card`: the player, window px).
fn more_menu<'a>(app: &'a App, pl: &'a Player, card: Rectangle) -> Element<'a, Message> {
    let notes = !app.read_only();
    let mut items: Vec<Element<'a, Message>> = vec![
        ui::item(Glyph::Clock, tr("Tempo"), Some(&player::speed_label(pl.state.rate)), vm(Msg::Speed(true))),
    ];
    if notes {
        items.push(ui::item(Glyph::Star, tr("Wichtig-Marke"), None, vm(Msg::Mark)));
    }
    items.push(ui::item(Glyph::List, tr("Transkript & Kapitel"), None, vm(Msg::Panel(Some(Tab::Transcript)))));
    if !pl.video.url.is_empty() {
        items.push(ui::item(Glyph::Globe, tr("Zur Videoseite"), None, vm(Msg::ToPage)));
    }
    if pl.dock.is_some() {
        items.push(ui::item(Glyph::Maximize, tr("Lösen"), None, vm(Msg::Undock)));
    }
    items.push(ui::divider());
    items.push(ui::item(Glyph::Close, tr("Schließen"), None, vm(Msg::Close)));
    let rows = items.len() as f32;
    let est = rows * 38.0 + 12.0;
    let x = (card.x + card.width - crate::web::pane::COMPACT_W - 6.0).max(8.0);
    let y = (card.y + card.height - super::BAR_H - est - 6.0).max(8.0);
    let menu = crate::web::pane::compact_with(232.0, items);
    iced::widget::Stack::new()
        .push(crate::widgets::dismiss(vm(Msg::More(false))))
        .push(pin(opaque(menu)).x(x).y(y))
        .into()
}

/// Over the window: the floating player, the panel, "+ → Video".
pub fn layer(app: &App) -> Element<'_, Message> {
    let mut stack = iced::widget::Stack::new().width(Length::Fill).height(Length::Fill);
    if let Some(pl) = &app.video.player {
        let panel = pl.panel.map(|tab| panel(app, pl, tab));
        let docked = pl.dock.as_ref().is_some_and(|(s, f)| docked_rect(app, s, f).is_some());
        if !docked {
            let r = float_rect(pl, app.window);
            // (Kept clear of the panel: beside it when they'd overlap.)
            let mut at = r.position();
            if pl.panel.is_some() {
                let pr = panel_rect(app);
                if r.intersects(&pr) {
                    at.x = (pr.x - r.width - 12.0).max(16.0);
                }
            }
            stack = stack.push(pin(opaque(player_card(app, pl, r.width, true))).x(at.x).y(at.y));
            if pl.more {
                let card = Rectangle::new(at, Size::new(r.width, r.width / pl.aspect() + super::BAR_H));
                stack = stack.push(more_menu(app, pl, card));
            }
        } else if pl.more
            && let Some((s, f)) = pl.dock.as_ref()
            && let Some(r) = docked_rect(app, s, f)
        {
            stack = stack.push(more_menu(app, pl, Rectangle::new(r.position(), Size::new(r.width, r.width / pl.aspect() + super::BAR_H))));
        }
        if let Some(panel) = panel {
            let r = panel_rect(app);
            stack = stack.push(pin(opaque(panel)).x(r.x).y(r.y));
        }
    }
    if let Some(a) = &app.video.ask {
        stack = stack.push(ask_dialog(a));
    }
    if let Some(pk) = &app.video.pick {
        stack = stack.push(pick_menu(pk));
    }
    stack.into()
}

/// "+ → Video": an address or a file, the page's format.
fn ask_dialog(a: &super::Ask) -> Element<'_, Message> {
    let field = text_input(tr("Adresse des Videos (YouTube, Mediathek, Moodle …)"), &a.url)
        .id(iced::widget::Id::new("n0te-video-ask"))
        .on_input(|u| vm(Msg::AskUrl(u)))
        .on_submit(vm(Msg::AskDone))
        .padding([10, 12])
        .size(14)
        .style(theme::field);
    let formats: Vec<Element<'_, Message>> = v::PAGE_FORMATS
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let name = n0te_core::webpage::format(id).map(|f| tr(f.name)).unwrap_or(id);
            ui::small_choice(name, a.format == i).on_press(vm(Msg::AskFormat(i))).into()
        })
        .collect();
    let body = column![
        theme::heading(tr("Video-Seite"), 20.0),
        text(tr("Das Video oben auf der Seite, darunter Platz für Notizen. Es läuft im Mini-Player weiter, wenn du blätterst.")).size(13).color(p().muted),
        field,
        text(tr("Format")).size(12).color(p().muted),
        iced::widget::Row::with_children(formats).spacing(6).wrap(),
        row![
            ui::btn(tr("Videodatei wählen …"), ui::Kind::Secondary).on_press(vm(Msg::PickFile(true))),
            Space::new().width(Length::Fill),
            ui::btn(tr("Abbrechen"), ui::Kind::Secondary).on_press(vm(Msg::Ask(false))),
            ui::btn(tr("Einfügen"), ui::Kind::Primary).on_press(vm(Msg::AskDone)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(12);
    ui::modal(Space::new(), ui::dialog(460.0, body), vm(Msg::Ask(false)))
}

/// "Im Mini-Player" / "Als Video-Seite" in the browser's "In die Notizen".
pub fn pane_item<'a>(page: bool) -> Element<'a, Message> {
    // 0.51.1: a short row, shown only with a video on the page.
    let (g, title) = if page { (Glyph::Video, tr("Video als Seite")) } else { (Glyph::Play, tr("Video im Mini-Player")) };
    container(ui::item(g, title, None, vm(Msg::FromPane { page }))).id(crate::web::pane::id(if page { "video-page" } else { "video-mini" })).into()
}

// --- the panel -------------------------------------------------------------------------------------

fn row_btn<'a>(content: impl Into<Element<'a, Message>>, on: bool, m: Msg) -> Element<'a, Message> {
    button(content).padding([6, 10]).width(Length::Fill).on_press(vm(m)).style(ui::item_style(false)).style(move |t, s| {
        let mut st = ui::item_style(false)(t, s);
        if on {
            st.background = Some(alpha(p().accent, 0.16).into());
        }
        st
    }).into()
}

fn time_label<'a>(t: f64) -> Element<'a, Message> {
    text(v::fmt_time(t)).size(12).font(theme::meta_font()).color(p().accent).width(Length::Fixed(52.0)).into()
}

fn panel<'a>(app: &'a App, pl: &'a Player, tab: Tab) -> Element<'a, Message> {
    let r = panel_rect(app);
    let tabs = row![
        ui::small_choice(tr("Transkript"), tab == Tab::Transcript).on_press(vm(Msg::Panel(Some(Tab::Transcript)))),
        ui::small_choice(tr("Kapitel"), tab == Tab::Chapters).on_press(vm(Msg::Panel(Some(Tab::Chapters)))),
        ui::small_choice(tr("Wichtig"), tab == Tab::Marks).on_press(vm(Msg::Panel(Some(Tab::Marks)))),
        ui::small_choice(tr("Werkzeuge"), tab == Tab::Tools).on_press(vm(Msg::Panel(Some(Tab::Tools)))),
    ]
    .spacing(6)
    .wrap();
    let head = row![
        column![
            text(pl.video.name()).size(15).color(p().text).wrapping(text::Wrapping::None),
            // (The time playing: "Weiter bei" belongs to the frames on the pages, not to the open player.)
            text(v::fmt_time(pl.now())).size(11).color(p().muted),
        ]
        .width(Length::Fill)
        .clip(true),
        ui::tool(Glyph::Close, false, true).on_press(vm(Msg::Panel(None))),
    ]
    .align_y(Alignment::Center);
    let body: Element<'a, Message> = match tab {
        Tab::Transcript => transcript(app, pl),
        Tab::Chapters => chapters(app, pl),
        Tab::Marks => marks(app, pl),
        Tab::Tools => tools(app, pl),
    };
    container(column![head, tabs, body].spacing(10)).padding(14).width(r.width).height(r.height).style(theme::panel).into()
}

fn transcript<'a>(app: &'a App, pl: &'a Player) -> Element<'a, Message> {
    let Some(cues) = &pl.cues else {
        let note = pl.cues_note.clone().unwrap_or_default();
        let busy = note == "…";
        let mut col = column![text(if busy { tr("Untertitel werden gesucht …").to_string() } else { note }).size(13).color(p().muted)].spacing(10);
        if !busy {
            col = col.push(ui::btn(tr("Erneut suchen"), ui::Kind::Secondary).on_press(vm(Msg::LoadCues)));
        }
        return col.into();
    };
    let search = text_input(tr("Im Transkript suchen"), &pl.query).on_input(|q| vm(Msg::CueQuery(q))).padding([8, 10]).size(13).style(theme::field);
    let now = v::captions::cue_at(cues, pl.now());
    let shown: Vec<usize> = if pl.query.trim().is_empty() {
        let from = now.unwrap_or(0).saturating_sub(3);
        (from..cues.len().min(from + 80)).collect()
    } else {
        v::captions::find(cues, &pl.query).into_iter().take(200).collect()
    };
    let mut list = column![].spacing(2);
    for i in shown {
        let c = &cues[i];
        let picked = pl.picked.contains(&i);
        let tick = button(container(text(if picked { "●" } else { "○" }).size(13).color(if picked { p().accent } else { p().muted })).center(22)).padding(0).on_press(vm(Msg::CuePick(i))).style(|_, _| button::Style::default());
        let line = row![time_label(c.start), text(c.text.replace('\n', " ")).size(13).color(p().text).width(Length::Fill)].spacing(6);
        list = list.push(row![tick, row_btn(line, Some(i) == now, Msg::Seek(c.start))].spacing(2).align_y(Alignment::Center));
    }
    let mut col = column![search, scrollable(list).height(Length::Fill).style(theme::scroll_dark)].spacing(8);
    if !pl.picked.is_empty() && !app.read_only() {
        col = col.push(ui::btn(&trf("Als Zitat einfügen ({})", &[&pl.picked.len()]), ui::Kind::Primary).on_press(vm(Msg::Quote)));
    }
    col.height(Length::Fill).into()
}

fn chapters<'a>(app: &'a App, pl: &'a Player) -> Element<'a, Message> {
    let ch = &pl.video.chapters;
    if ch.is_empty() {
        return text(tr("Dieses Video hat keine Kapitel (sie kommen aus der Beschreibung des Videos oder seiner Seite)")).size(13).color(p().muted).into();
    }
    let now = v::chapter_at(ch, pl.now());
    let mut list = column![].spacing(2);
    for (i, c) in ch.iter().enumerate() {
        list = list.push(row_btn(row![time_label(c.t), text(c.title.clone()).size(13).color(p().text).width(Length::Fill)].spacing(6), Some(i) == now, Msg::Seek(c.t)));
    }
    let mut col = column![scrollable(list).height(Length::Fill).style(theme::scroll_dark)].spacing(8);
    if !app.read_only() {
        col = col.push(ui::btn(tr("Als Gliederung einfügen"), ui::Kind::Secondary).on_press(vm(Msg::Outline)));
    }
    col.height(Length::Fill).into()
}

fn marks<'a>(app: &'a App, pl: &'a Player) -> Element<'a, Message> {
    let mut list = column![].spacing(2);
    for m in &pl.video.marks {
        let editing = pl.note.as_ref().filter(|n| n.mark == m.id);
        let body: Element<'a, Message> = match editing {
            Some(n) => text_input(tr("Notiz (Enter)"), &n.text).id(iced::widget::Id::new("n0te-video-note")).on_input(|t| vm(Msg::MarkNote(t))).on_submit(vm(Msg::MarkNoteDone)).padding([6, 8]).size(13).style(theme::field).into(),
            None => row_btn(row![time_label(m.t), text(if m.note.is_empty() { tr("Wichtig").to_string() } else { m.note.clone() }).size(13).color(p().text).width(Length::Fill)].spacing(6), false, Msg::Seek(m.t)),
        };
        let mut r = row![body].spacing(2).align_y(Alignment::Center);
        if editing.is_none() && !app.read_only() {
            r = r.push(ui::tool(Glyph::Pen, false, true).on_press(vm(Msg::MarkEdit(m.id.clone()))));
            r = r.push(ui::tool(Glyph::Trash, false, true).on_press(vm(Msg::MarkDelete(m.id.clone()))));
        }
        list = list.push(r);
    }
    let mut col = column![].spacing(8);
    if !app.read_only() {
        col = col.push(ui::btn(&trf("★ Wichtig bei {}", &[&v::fmt_time(pl.now())]), ui::Kind::Primary).on_press(vm(Msg::Mark)));
    }
    if pl.video.marks.is_empty() {
        col = col.push(text(tr("Noch nichts markiert: ★ im Player oder Alt+W merkt sich die Stelle")).size(13).color(p().muted));
    }
    col.push(scrollable(list).height(Length::Fill).style(theme::scroll_dark)).height(Length::Fill).into()
}

fn tools<'a>(app: &'a App, pl: &'a Player) -> Element<'a, Message> {
    let section = |s: &str| -> Element<'a, Message> { text(s.to_string()).size(12).color(p().muted).into() };
    let ab = pl.ab;
    let a_label = ab.a.map_or(tr("A setzen").to_string(), |a| format!("A {}", v::fmt_time(a)));
    let b_label = ab.b.map_or(tr("B setzen").to_string(), |b| format!("B {}", v::fmt_time(b)));
    let speeds: Vec<Element<'a, Message>> = player::SPEEDS.iter().map(|r| ui::small_choice(&player::speed_label(*r), (pl.state.rate - r).abs() < 0.01).on_press(vm(Msg::SpeedTo(*r))).into()).collect();
    let mut col = column![
        section(tr("Stelle wiederholen")),
        row![ui::small_choice(&a_label, ab.a.is_some()).on_press(vm(Msg::LoopA)), ui::small_choice(&b_label, ab.b.is_some()).on_press(vm(Msg::LoopB)), ui::small_choice(tr("Aus"), false).on_press(vm(Msg::LoopClear))].spacing(6),
        section(tr("Tempo")),
        iced::widget::Row::with_children(speeds).spacing(6).wrap(),
        ui::switch_row(tr("Mit Video abspielen"), Some(tr("Was beim Schauen geschrieben wurde, erscheint im Takt des Videos")), pl.replay, vm(Msg::Replay(!pl.replay))),
    ]
    .spacing(8);
    if !app.read_only() {
        let count = pl.slides.as_ref().map_or(0, |s| s.count);
        col = col.push(ui::switch_row(tr("Folien sammeln"), Some(&trf("Jede neue Folie (oder Tafel) wird eine Seite mit Zeitmarke · {} bisher", &[&count])), pl.slides.is_some(), vm(Msg::Slides(pl.slides.is_none()))));
        if pl.local {
            col = col.push(match &pl.scan {
                Some(s) => row![text(trf("Folien werden geholt … {} %", &[&(s.progress.load(std::sync::atomic::Ordering::Relaxed) / 10)])).size(13).color(p().text).width(Length::Fill), ui::btn(tr("Abbrechen"), ui::Kind::Secondary).on_press(vm(Msg::StopScan))].align_y(Alignment::Center).into(),
                None => Element::from(ui::btn(tr("Alle Folien holen"), ui::Kind::Secondary).on_press(vm(Msg::SlidesAll))),
            });
        }
    }
    // Watching together: only where someone else is (sync on).
    if app.sync.is_some() {
        col = col.push(ui::switch_row(tr("Gemeinsam schauen"), Some(tr("Abspielen, Anhalten und Springen gelten für alle in diesem Notizbuch (jedes Gerät spielt seine eigene Kopie)")), pl.together, vm(Msg::Together(!pl.together))));
        if pl.together && !app.read_only() {
            col = col.push(ui::switch_row(tr("Gäste dürfen steuern"), None, pl.guests_steer, vm(Msg::GuestsSteer(!pl.guests_steer))));
        }
    }
    if pl.video.file.is_some() && !app.read_only() {
        col = col.push(ui::switch_row(tr("Videodatei abgleichen und sichern"), Some(tr("Mit „Nur ausgewählte Videos“: diese Datei kommt auf deine anderen Geräte und in Sicherungen")), pl.video.keep, vm(Msg::Keep(!pl.video.keep))));
    }
    if !app.read_only() {
        col = col.push(ui::btn(tr("Videodatei einfügen …"), ui::Kind::Secondary).on_press(vm(Msg::PickFile(false))));
    }
    // pkg2 D: the video downloaded (yt-dlp) and attached to it when done.
    if pl.video.file.is_none() && !pl.video.url.is_empty() && !app.read_only() && crate::ytdlp::State::possible() {
        // 0.52.0: the small menu opens at this button; the download runs in the background.
        let (url, name, nb, id) = (pl.video.url.clone(), pl.video.name(), pl.notebook.clone(), pl.video.id.clone());
        let b = ui::btn(tr("Video herunterladen …"), ui::Kind::Secondary).on_press(Message::VideoDl(crate::ytdlp::Msg::Pressed));
        col = col.push(container(crate::widgets::anchored(b, move |r| Message::VideoDl(crate::ytdlp::Msg::OpenFor(url.clone(), name.clone(), nb.clone(), id.clone(), r)))).id(crate::web::pane::id("video-download")));
    }
    scrollable(col).height(Length::Fill).style(theme::scroll_dark).into()
}

// --- on the pages ------------------------------------------------------------------------------------------

/// The screen rect (window px) of a video's frame `frame` on `sheet` when it is mostly in view in
/// a pane: where the player docks.
pub fn docked_rect(app: &App, sheet: &str, frame: &str) -> Option<Rectangle> {
    let Screen::Notebook(s) = &app.screen else { return None };
    for o in &s.panes {
        let c = o.camera;
        if let Some((page, r)) = o.pages.video_object(sheet, frame) {
            let view = Rectangle::new(c.origin, c.viewport);
            let tl = c.to_screen(view, page.x0 + r.x0, page.y0 + r.y0);
            let br = c.to_screen(view, page.x0 + r.x1, page.y0 + r.y1);
            let rect = Rectangle::new(tl, Size::new(br.x - tl.x, br.y - tl.y));
            let seen = rect.intersection(&view).map_or(0.0, |i| i.width * i.height);
            if rect.width >= 160.0 && seen >= rect.width * rect.height * 0.6 {
                return Some(rect);
            }
        }
    }
    None
}

/// Chips, stills' badges and videos on the pages of pane `o` (pane px): each a button into the
/// video; the player itself where it docks.
pub fn page_layers<'a>(app: &'a App, o: &'a crate::app::Open) -> Vec<Element<'a, Message>> {
    let c = o.camera;
    if c.viewport.width <= 0.0 || c.zoom < 0.15 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (sheet, page, r, obj) in o.pages.visible_videos(&c) {
        let x = (page.x0 + obj.x0 - c.x) * c.zoom;
        let y = (page.y0 + obj.y0 - c.y) * c.zoom;
        let (w, h) = ((obj.x1 - obj.x0) * c.zoom, (obj.y1 - obj.y0) * c.zoom);
        match r.kind {
            RefKind::Chip => {
                let size = (v::CHIP_SIZE * c.zoom).max(7.0);
                let body = row![ui::glyph(Glyph::Play, p().accent, size * 1.1), text(v::fmt_time(r.t)).size(size).font(theme::meta_font()).color(p().accent).wrapping(text::Wrapping::None)].spacing(size * 0.35).align_y(Alignment::Center);
                let pill = button(container(body).center_y(Length::Fill).padding(Padding { left: size * 0.7, right: size * 0.8, ..Padding::ZERO }))
                    .padding(0)
                    .width(w)
                    .height(h)
                    .on_press(vm(Msg::Jump(r.video.clone(), r.t)))
                    .style(move |_, status| button::Style {
                        background: Some(alpha(p().accent, if matches!(status, button::Status::Hovered | button::Status::Pressed) { 0.24 } else { 0.12 }).into()),
                        border: Border { color: alpha(p().accent, 0.45), width: 1.0, radius: (h / 2.0).into() },
                        ..Default::default()
                    });
                out.push(pin(crate::widgets::tip(pill, tr("Zum Video an dieser Stelle"))).x(x).y(y).into());
            }
            RefKind::Still if w >= 60.0 => {
                let size = 11.0;
                let badge = button(row![ui::glyph(Glyph::Play, Color::WHITE, 12.0), text(v::fmt_time(r.t)).size(size).color(Color::WHITE).font(theme::meta_font())].spacing(4).align_y(Alignment::Center))
                    .padding([3, 8])
                    .on_press(vm(Msg::Jump(r.video.clone(), r.t)))
                    .style(|_, status| button::Style { background: Some(Color { a: if matches!(status, button::Status::Hovered) { 0.85 } else { 0.65 }, ..Color::BLACK }.into()), border: Border { radius: 11.0.into(), ..Default::default() }, ..Default::default() });
                out.push(pin(badge).x(x + 6.0).y(y + h - 28.0).into());
            }
            RefKind::Frame => {
                let pl = app.video.player.as_ref().filter(|pl| pl.video.id == r.video && pl.dock.as_ref().is_some_and(|(s, f)| *s == sheet && *f == r.id));
                // (Where the floating player doesn't show: the same rule as there.)
                if let Some(pl) = pl.filter(|_| docked_rect(app, &sheet, &r.id).is_some()) {
                    out.push(pin(opaque(player_card(app, pl, w, false))).x(x).y(y).into());
                    continue;
                }
                if w < 80.0 {
                    continue;
                }
                let video = o.nb.video(&r.video);
                let title = video.as_ref().map(|v| v.name()).unwrap_or_default();
                let resume = video.as_ref().map(|v| v.resume_at()).unwrap_or(0.0);
                let play = button(container(ui::glyph(Glyph::Play, Color::WHITE, 28.0)).center(64))
                    .padding(0)
                    .on_press(vm(Msg::Open { video: r.video.clone(), t: None, dock: Some((sheet.clone(), r.id.clone())) }))
                    .style(|_, status| button::Style { background: Some(Color { a: if matches!(status, button::Status::Hovered) { 0.8 } else { 0.6 }, ..Color::BLACK }.into()), border: Border { radius: 32.0.into(), ..Default::default() }, ..Default::default() });
                out.push(pin(play).x(x + w / 2.0 - 32.0).y(y + h / 2.0 - 32.0).into());
                let label = if resume > 0.0 { format!("{title} · {}", trf("Weiter bei {}", &[&v::fmt_time(resume)])) } else { title };
                out.push(pin(container(text(label).size(12).color(Color::WHITE).wrapping(text::Wrapping::None)).padding([3, 8]).max_width(w - 12.0).clip(true).style(|_| container::Style { background: Some(Color { a: 0.6, ..Color::BLACK }.into()), border: Border { radius: 6.0.into(), ..Default::default() }, ..Default::default() })).x(x + 6.0).y(y + h - 28.0).into());
            }
            _ => {}
        }
    }
    out
}

/// Where the pen taps instead of writing (window px): the player, its panel, chips, stills'
/// badges, the videos' play buttons.
pub fn holes(app: &App) -> Vec<Rectangle> {
    let mut out = Vec::new();
    if let Some(pl) = &app.video.player {
        match pl.dock.as_ref().and_then(|(s, f)| docked_rect(app, s, f)) {
            Some(r) => out.push(Rectangle::new(r.position(), Size::new(r.width, r.width / pl.aspect() + BAR_H))),
            None => out.push(float_rect(pl, app.window)),
        }
        if pl.panel.is_some() {
            out.push(panel_rect(app));
        }
    }
    if app.video.ask.is_some() {
        out.push(Rectangle::new(Point::ORIGIN, app.window));
    }
    let Screen::Notebook(s) = &app.screen else { return out };
    for o in &s.panes {
        let c = o.camera;
        let view = Rectangle::new(c.origin, c.viewport);
        for (_, page, r, obj) in o.pages.visible_videos(&c) {
            let tl = c.to_screen(view, page.x0 + obj.x0, page.y0 + obj.y0);
            let (w, h) = ((obj.x1 - obj.x0) * c.zoom, (obj.y1 - obj.y0) * c.zoom);
            match r.kind {
                RefKind::Chip => out.push(Rectangle::new(tl, Size::new(w, h))),
                RefKind::Still if w >= 60.0 => out.push(Rectangle::new(Point::new(tl.x + 6.0, tl.y + h - 28.0), Size::new(90.0, 24.0))),
                RefKind::Frame if w >= 80.0 => out.push(Rectangle::new(Point::new(tl.x + w / 2.0 - 32.0, tl.y + h / 2.0 - 32.0), Size::new(64.0, 64.0))),
                _ => {}
            }
        }
    }
    out
}

/// "Videos" in the PDF export dialog (None: the notebook has no videos).
pub fn export_options<'a>(app: &'a App, o: &'a crate::app::Open) -> Option<Element<'a, Message>> {
    let videos = o.nb.videos();
    if videos.is_empty() {
        return None;
    }
    let e = app.video.export;
    let bytes: u64 = videos.iter().filter_map(|v| v.file.as_ref()).map(|f| f.bytes).sum();
    let mb = bytes.div_ceil(1 << 20);
    let set = |links: bool, attach: bool, playable: bool| vm(Msg::Export(super::ExportVideos { links, attach, playable }));
    let mut choices = row![ui::small_choice(tr("Standbild + Link"), e.links && !e.attach).on_press(set(true, false, false))].spacing(6);
    if bytes > 0 {
        choices = choices.push(ui::small_choice(&trf("+ Video als Anhang ({} MB)", &[&mb]), e.attach && !e.playable).on_press(set(true, true, false)));
        choices = choices.push(ui::small_choice(tr("+ In Acrobat abspielbar"), e.playable).on_press(set(true, true, true)));
    }
    let note = if e.playable {
        tr("Abspielen können Adobe Acrobat und Reader; andere Programme zeigen das Bild mit dem Link, die Datei liegt bei den Anhängen")
    } else if e.attach {
        tr("Die Videodateien liegen im PDF bei den Anhängen")
    } else if bytes > 0 {
        tr("Bilder und Zeitmarken führen zum Video an der Stelle (Videos, die nur Dateien sind, lassen sich anhängen)")
    } else {
        tr("Bilder und Zeitmarken führen zum Video an der Stelle")
    };
    let mut col = column![row![text(tr("Videos")).size(13).color(p().muted).width(Length::Fill), choices.wrap()].spacing(8).align_y(Alignment::Center), text(note).size(12).color(p().muted)].spacing(4);
    if e.attach && mb > 50 {
        col = col.push(text(trf("Achtung: das PDF wird etwa {} MB groß", &[&mb])).size(12).color(theme::p().accent));
    }
    Some(col.into())
}

/// The search's places in videos (above the pages' hits): a click plays the video there.
pub fn search_results<'a>(hits: &'a [v::VideoHit], query: &str) -> Element<'a, Message> {
    let words = n0te_core::search::words(query);
    let mut col = column![container(text(tr("In Videos")).size(11).color(p().muted)).padding(Padding { top: 2.0, bottom: 4.0, left: 10.0, right: 10.0 })].spacing(1);
    for h in hits.iter().take(60) {
        let what = match h.kind {
            v::HitKind::Title => tr("Video"),
            v::HitKind::Chapter => tr("Kapitel"),
            v::HitKind::Mark => tr("Wichtig"),
            v::HitKind::Transcript => tr("Gesagt"),
        };
        let line = n0te_core::search::excerpt(&h.text, &words, 60);
        let content = row![ui::glyph(Glyph::Video, p().muted, 14.0), text(format!("{} · {what}", v::fmt_time(h.t))).size(11).font(theme::meta_font()).color(p().accent), text(line).size(12.5).color(p().text).width(Length::Fill)].spacing(6).align_y(Alignment::Center);
        col = col.push(button(content).on_press(vm(Msg::Jump(h.video.clone(), h.t))).padding(Padding { top: 5.0, bottom: 5.0, left: 10.0, right: 10.0 }).width(Length::Fill).style(theme::row(false)));
    }
    col.into()
}
