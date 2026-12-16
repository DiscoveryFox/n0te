//! pkg2 R: reading in the web pane of n0te Laptop and n0te Tablet, as the tablet app's.
//!
//! - "Leseansicht": after each load the page is asked whether it has an article (core
//!   `reader::check_script`, cheap); then the address bar offers the book. A click (or
//!   Ctrl+Alt+R) lets Readability take the article, core cleans it and makes n0te's own reader
//!   page, which the tab loads with the article's address as its base ([`Command::Html`]); the
//!   book again (or back) shows the page as it was. "Aa" beside it: size, serif or sans, line
//!   width, colours (kept in Einstellungen › Browser), changed in place.
//! - "Vorlesen" (⋮, the selection's chip): the article (else the page's main part, or what is
//!   selected) sentence by sentence with the engine's own voices (`speechSynthesis`; Linux:
//!   speech-dispatcher's `spd-say` where WebKitGTK has none), the sentence marked and scrolled
//!   into view; a strip over the page's bottom: back, play/pause, next, speed, voice, end. It
//!   stops when the tab or its page changes.
//! - "Nachschlagen" (the selection's chip): a card under the selection with Wiktionary's
//!   meanings and Wikipedia's summary — asked directly (core `lookup::run`), in the page's
//!   language, then German, then English; "Auf Wikipedia öffnen" (a new tab), "Ins Notizbuch".
//! - "Übersetzen" runs on the device on the tablet only (ML Kit); here its items say so.

use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::widget::{Space, button, column, container, opaque, row, scrollable, text};
use iced::{Alignment, Element, Length, Padding, Rectangle, Task};
use n0te_core::lookup::{self, Found, Selection};
use n0te_core::reader::{self, Check, Font, Look, Theme, Width};
use n0te_core::speech::{self, Sentence, Voice};

use super::pane::{Msg as PaneMsg, Pane, id};
use super::{Answer, Command, Engine, WebView};
use crate::app::{App, Message, Screen};
use crate::i18n::{tr, trf};
use crate::theme;
use crate::ui::{self, Glyph};
use crate::widgets;

/// How long a script's answer may take (Readability on a long page takes a moment).
const ANSWER: Duration = Duration::from_secs(15);
/// How often reading aloud looks whether the sentence is done.
const TICK: Duration = Duration::from_millis(200);

fn wm(m: Msg) -> Message {
    Message::Web(PaneMsg::Read(m))
}

/// The reader view of one tab's page (kept with its [`WebView`], so it goes with the tab).
#[derive(Debug, Default, Clone)]
pub struct Page {
    /// The load last asked about ([`super::State::finished`]); an answer is on its way.
    checked: Option<u64>,
    asking: bool,
    /// Readability thinks there is an article: the book is offered.
    pub readable: bool,
    /// n0te's reader page shows.
    pub reader: bool,
    /// The page's language ("" unknown).
    pub lang: String,
    /// The article's address (what the bar shows while its reader page shows).
    pub article: String,
    /// Where the page was scrolled when its reader page came (px), and that it goes back there
    /// once it shows again.
    scroll: f64,
    restore: bool,
    /// The tab's history length before its reader page came: an engine that gives the reader
    /// page an entry of its own (one more) leaves it with back, else the page loads again.
    history: u32,
}

/// Asks a page's engine from any thread.
#[derive(Clone)]
pub(crate) struct Asker(Arc<dyn Engine>);

impl Asker {
    /// Runs `js` in the page; its answer as text (JSON from some engines: core `reader::answer_text`).
    pub(crate) fn ask(&self, js: String) -> Result<String, String> {
        let (tx, rx): (Answer<String>, _) = std::sync::mpsc::channel();
        self.0.send(Command::Script(js, tx));
        rx.recv_timeout(ANSWER).map_err(|_| tr("Die Seite antwortet nicht").to_string())?
    }
}

impl WebView {
    /// The reader view as it is now.
    pub fn reading(&self) -> Page {
        self.reading.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    fn reading_mut<R>(&self, f: impl FnOnce(&mut Page) -> R) -> R {
        f(&mut self.reading.lock().unwrap_or_else(|p| p.into_inner()))
    }

    /// The address the bar shows: the article's while its reader page shows.
    pub fn shown_url(&self) -> String {
        let r = self.reading();
        if r.reader && !r.article.is_empty() { r.article } else { self.url() }
    }

    /// Which engine (tab) this is.
    pub(crate) fn engine_id(&self) -> usize {
        Arc::as_ptr(&self.engine) as *const () as usize
    }

    pub(crate) fn asker(&self) -> Asker {
        Asker(self.engine.clone())
    }

    /// Runs one of n0te's own scripts and waits for its answer (as text; blocks: never on the
    /// app's thread — tests and jobs).
    pub fn ask(&self, js: String) -> Result<String, String> {
        self.asker().ask(js)
    }

    /// n0te's own script (numbers and JSON data only), its answer not needed.
    pub fn run_script(&self, js: String) {
        self.engine.send(Command::Run(js));
    }

    /// A script that may speak (the person's gesture where the engine needs one).
    pub fn speak_script(&self, js: String) {
        self.engine.send(Command::Speak(js));
    }

    /// Loads n0te's reader page `html` (its base `base`).
    pub fn show_html(&self, html: String, base: String) {
        {
            let mut s = super::lock(&self.shared);
            s.loading = true;
        }
        self.engine.send(Command::Html(html, base));
    }
}

/// What the pane keeps for reading (in [`Pane::reading`]).
#[derive(Default)]
pub struct State {
    /// How the reader page looks (from the settings).
    pub look: Look,
    /// "Aa" is open at its control (window).
    pub look_menu: Option<Rectangle>,
    /// The reader page is being made.
    pub making: bool,
    /// Reading aloud.
    pub speaking: Option<Speaking>,
    /// The voices' menu is open at its control.
    pub voices_menu: Option<Rectangle>,
    /// What is selected on the page (its chip shows over it).
    pub selection: Option<Selection>,
    asking_selection: bool,
    /// The lookup's card.
    pub card: Option<Card>,
    cache: lookup::Cache,
}

/// Reading aloud.
pub struct Speaking {
    pub sentences: Vec<Sentence>,
    pub at: usize,
    pub playing: bool,
    /// Read from what was selected.
    pub selection: bool,
    pub lang: String,
    pub rate: f32,
    /// The voice picked ("": the language's own) and the engine's voices for the language.
    pub voice: String,
    pub voices: Vec<Voice>,
    how: How,
    /// The tab and its load it reads (another: it stops).
    engine: usize,
    loads: u64,
    /// When the sentence began; a look at whether it is done is on its way.
    said_at: Instant,
    polling: bool,
}

/// What speaks.
enum How {
    /// The page's own `speechSynthesis`.
    Page,
    /// speech-dispatcher (Linux), the sentence being said.
    Spd(Option<std::process::Child>),
    /// Nothing (tests): a sentence takes a moment.
    Silent,
}

/// The lookup's card under the selection.
#[derive(Debug, Clone)]
pub struct Card {
    pub query: String,
    /// Where the selection was (CSS px of the view) and the view's size.
    pub at: Selection,
    /// None while it asks.
    pub found: Option<Found>,
    /// Its picture (from Wikipedia), decoded.
    pub thumb: Option<iced::widget::image::Handle>,
}

/// What the sentences and the engine's voices were when reading began.
#[derive(Debug, Clone)]
pub struct Planned {
    sentences: Vec<Sentence>,
    voices: Vec<Voice>,
    spd: bool,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// A page loaded (tab `engine`, its load): what it said of itself.
    Checked(usize, u64, Option<Check>),
    /// The book: the reader page, or back to the page.
    Toggle,
    /// The reader page made (its HTML, base, where the page was scrolled, the history's length
    /// before), or why not.
    Made(usize, Result<(String, String, f64, u32), String>),
    /// Leaving the reader page of tab `engine`: the history's length now.
    Leave(usize, Option<u32>),
    /// "Aa" opened at its control / closed; the look changed.
    LookMenu(Option<Rectangle>),
    Look(Look),
    /// "Vorlesen": the whole (false) or what is selected.
    Say(bool),
    Planned(usize, u64, bool, Result<Planned, String>),
    Play,
    Pause,
    Prev,
    Next,
    Speed,
    Voices(Option<Rectangle>),
    Voice(String),
    /// Reading aloud ends.
    Hush,
    /// Time to look whether the sentence is done; the page's answer (1 speaking, 0 done, -1 none).
    Tick,
    Spoken(usize, i32),
    /// The page was pressed / let go (the selection's chip goes / is asked for).
    Pressed,
    Released,
    Selected(usize, Option<Selection>),
    /// "Nachschlagen" for the selection; its answer; the card's buttons.
    Lookup,
    Found(Box<(Found, Option<iced::widget::image::Handle>)>),
    CardClose,
    CardOpen(String),
    CardNote,
    /// "Übersetzen" (not on this device).
    Translate,
    /// Einstellungen › Browser.
    Set(Set),
}

/// The reading settings (Einstellungen › Browser).
#[derive(Debug, Clone)]
pub enum Set {
    Look(Look),
    Speed(f32),
    Voice(String),
    Lookup(bool),
}

// --- what it looks like ---------------------------------------------------------------------------

/// The book (and "Aa" while the reader page shows) at the address' end, before ★; None when the
/// page has no article. Their width comes with them (the address leaves room).
pub fn address_buttons<'a>(p: &'a Pane) -> Option<(Element<'a, Message>, f32)> {
    let v = p.view.as_ref().ok()?;
    let r = v.reading();
    if !r.readable && !r.reader {
        return None;
    }
    let small = |g: Glyph, on: bool, m: Option<Message>, what: &str, label: &'static str| -> Element<'a, Message> {
        let colour = if on { theme::p().accent } else { theme::p().muted };
        let b = button(container(ui::glyph(g, colour, 17.0)).center(30)).padding(0).width(30).height(30).on_press_maybe(m).style(ui::item_style(false));
        widgets::tip(container(b).id(id(what)), label)
    };
    let book = small(Glyph::Book, r.reader, (!p.reading.making).then(|| wm(Msg::Toggle)), "reader", if r.reader { tr("Leseansicht beenden") } else { tr("Leseansicht") });
    if !r.reader {
        return Some((book, 32.0));
    }
    let aa = text("Aa").size(14).font(theme::label_font()).color(if p.reading.look_menu.is_some() { theme::p().accent } else { theme::p().muted });
    let aa = widgets::tip(
        container(widgets::anchored(button(container(aa).center(30)).padding(0).width(30).height(30).on_press(Message::Web(PaneMsg::Pressed)).style(ui::item_style(false)), |r| wm(Msg::LookMenu(Some(r))))).id(id("reader-look")),
        tr("Aussehen der Leseansicht"),
    );
    Some((row![aa, book].spacing(2).align_y(Alignment::Center).into(), 64.0))
}

/// ⋮'s items: "Vorlesen", "Seite übersetzen" (not on this device).
pub fn more_items<'a>(p: &'a Pane) -> Vec<Element<'a, Message>> {
    let ok = p.view.is_ok();
    let say = if p.reading.speaking.is_some() { (tr("Vorlesen beenden"), Msg::Hush) } else { (tr("Vorlesen"), Msg::Say(false)) };
    let mut b = button(row![ui::glyph(Glyph::Speaker, theme::p().text, 20.0), text(say.0.to_string()).size(15)].spacing(14).align_y(Alignment::Center)).padding([10, 16]).width(Length::Fill).style(ui::item_style(false));
    if ok {
        b = b.on_press(wm(say.1));
    }
    let off = theme::alpha(theme::p().text, 0.4);
    let tr_item = button(row![ui::glyph(Glyph::Translate, off, 20.0), column![text(tr("Seite übersetzen")).size(15).color(off), text(tr("Auf diesem Gerät nicht verfügbar")).size(12).color(theme::p().muted)].spacing(2)].spacing(14).align_y(Alignment::Center))
        .padding([10, 16])
        .width(Length::Fill)
        .style(ui::item_style(false));
    vec![container(b).id(id("more-say")).into(), container(tr_item).id(id("more-translate")).into()]
}

/// Over the page: the reading strip, the selection's chip, the lookup's card (None: nothing).
pub fn overlay<'a>(p: &'a Pane) -> Option<Element<'a, Message>> {
    let mut layers: Vec<Element<'a, Message>> = Vec::new();
    if let Some(s) = &p.reading.speaking {
        layers.push(strip(s));
    }
    let card_rect = p.card.get();
    if let Some(c) = &p.reading.card {
        layers.push(card(c, card_rect));
    } else if let Some(sel) = &p.reading.selection {
        layers.push(chip(sel, card_rect));
    }
    if layers.is_empty() {
        return None;
    }
    Some(iced::widget::Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into())
}

/// The selection's box in the card (px), from its CSS px in a view `vw` wide.
fn in_card(sel: &Selection, card: Rectangle) -> Rectangle {
    let k = if sel.view[0] > 0.0 && card.width > 0.0 { card.width / sel.view[0] } else { 1.0 };
    Rectangle { x: sel.rect[0] * k, y: sel.rect[1] * k, width: sel.rect[2] * k, height: sel.rect[3] * k }
}

/// Puts `content` (`w` × `h` px) by the selection: above it if there is room, else below, inside
/// the card.
fn placed<'a>(content: Element<'a, Message>, sel: &Selection, card: Rectangle, w: f32, h: f32, below_first: bool) -> Element<'a, Message> {
    let r = in_card(sel, card);
    let room_above = r.y - 8.0;
    let room_below = card.height - (r.y + r.height) - 8.0;
    let y = if below_first {
        if room_below >= h || room_below >= room_above { r.y + r.height + 8.0 } else { (r.y - h - 8.0).max(8.0) }
    } else if room_above >= h || room_above >= room_below {
        (r.y - h - 8.0).max(8.0)
    } else {
        r.y + r.height + 8.0
    };
    let x = (r.x + r.width / 2.0 - w / 2.0).clamp(8.0, (card.width - w - 8.0).max(8.0));
    let y = y.clamp(8.0, (card.height - 48.0).max(8.0));
    container(opaque(content)).padding(Padding { top: y, left: x, right: 0.0, bottom: 0.0 }).width(Length::Fill).height(Length::Fill).into()
}

/// The selection's chip: Nachschlagen, Übersetzen (not here), Vorlesen.
fn chip<'a>(sel: &'a Selection, card: Rectangle) -> Element<'a, Message> {
    let item = |g: Glyph, label: &'static str, m: Option<Msg>, what: &str| -> Element<'a, Message> {
        let on = m.is_some();
        let fg = if on { theme::p().text } else { theme::alpha(theme::p().text, 0.4) };
        let b = button(row![ui::glyph(g, fg, 17.0), text(label).size(13).color(fg).wrapping(text::Wrapping::None)].spacing(7).align_y(Alignment::Center)).padding([7, 11]).on_press_maybe(m.map(wm)).style(ui::item_style(false));
        container(b).id(id(what)).into()
    };
    let lookup_ok = lookup::query(&sel.text).is_some();
    let items: Vec<Element<'a, Message>> = vec![
        item(Glyph::Search, tr("Nachschlagen"), lookup_ok.then_some(Msg::Lookup), "sel-lookup"),
        widgets::tip(item(Glyph::Translate, tr("Übersetzen"), None, "sel-translate"), tr("Auf diesem Gerät nicht verfügbar")),
        item(Glyph::Speaker, tr("Vorlesen"), Some(Msg::Say(true)), "sel-say"),
    ];
    let bar = container(row(items).spacing(2).align_y(Alignment::Center)).padding([2, 4]).style(ui::bar_style(20.0));
    placed(bar.into(), sel, card, 380.0, 40.0, false)
}

/// The lookup's card: what Wiktionary and Wikipedia say, and what to do with it.
fn card<'a>(c: &'a Card, at: Rectangle) -> Element<'a, Message> {
    let muted = theme::p().muted;
    let close = button(container(ui::glyph(Glyph::Close, muted, 13.0)).center(26)).padding(0).width(26).height(26).on_press(wm(Msg::CardClose)).style(ui::item_style(false));
    let head = row![text(c.query.clone()).size(17).font(theme::label_font()).width(Length::Fill), container(close).id(id("card-close"))].align_y(Alignment::Center);
    let mut col = column![head].spacing(8);
    match &c.found {
        None => col = col.push(text(tr("Schlage nach …")).size(13).color(muted)),
        Some(f) if f.is_empty() => col = col.push(text(tr("Nichts gefunden (oder keine Verbindung)")).size(13).color(muted)),
        Some(f) => {
            for m in &f.meanings {
                let mut block = column![].spacing(3);
                if !m.kind.is_empty() {
                    block = block.push(text(m.kind.clone()).size(12).font(theme::meta_font()).color(muted));
                }
                for (i, l) in m.lines.iter().enumerate() {
                    block = block.push(row![text(format!("{}.", i + 1)).size(13).color(muted).width(18), text(l.clone()).size(13).width(Length::Fill)].spacing(4));
                }
                col = col.push(block);
            }
            if let Some(s) = &f.summary {
                let mut words = column![text(s.title.clone()).size(15).font(theme::label_font())].spacing(3);
                if !s.description.is_empty() {
                    words = words.push(text(s.description.clone()).size(12).color(muted));
                }
                words = words.push(text(s.extract.clone()).size(13).line_height(iced::widget::text::LineHeight::Relative(1.4)));
                let body: Element<'a, Message> = match &c.thumb {
                    Some(h) => row![container(words).width(Length::Fill), iced::widget::image(h.clone()).width(84).content_fit(iced::ContentFit::Contain)].spacing(10).into(),
                    None => words.into(),
                };
                col = col.push(body);
            }
            let mut actions = row![].spacing(8).align_y(Alignment::Center);
            if let Some(u) = f.summary.as_ref().map(|s| s.url.clone()).filter(|u| !u.is_empty()) {
                actions = actions.push(container(ui::btn(tr("Auf Wikipedia öffnen"), ui::Kind::Secondary).on_press(wm(Msg::CardOpen(u)))).id(id("card-open")));
            }
            actions = actions.push(container(ui::btn(tr("Ins Notizbuch"), ui::Kind::Primary).on_press(wm(Msg::CardNote))).id(id("card-note")));
            col = col.push(actions);
            let source = if f.summary.is_some() { tr("Aus Wikipedia (CC BY-SA), direkt gefragt") } else { tr("Aus Wiktionary (CC BY-SA), direkt gefragt") };
            col = col.push(text(source).size(11).color(muted));
        }
    }
    let panel = container(scrollable(container(col).padding(Padding { top: 0.0, right: 8.0, bottom: 0.0, left: 0.0 })).height(Length::Shrink)).padding([12, 14]).width(380).max_height(440).style(ui::menu_style);
    let panel = container(panel).id(id("card"));
    placed(panel.into(), &c.at, at, 380.0, 220.0, true)
}

/// Reading aloud's strip over the page's bottom: back, play/pause, next, the sentence count,
/// speed, voice, end.
fn strip<'a>(s: &'a Speaking) -> Element<'a, Message> {
    let tool = |g: Glyph, label: &'static str, m: Msg, what: &str| -> Element<'a, Message> { widgets::tip(container(ui::tool(g, false, true).on_press(wm(m))).id(id(what)), label) };
    let play = if s.playing { tool(Glyph::Pause, tr("Anhalten"), Msg::Pause, "say-pause") } else { tool(Glyph::Play, tr("Weiter vorlesen"), Msg::Play, "say-play") };
    let english = crate::i18n::lang() == crate::i18n::Lang::En;
    let speed = container(button(text(speech::speed_label(s.rate, english)).size(13).font(theme::meta_font())).padding([8, 10]).on_press(wm(Msg::Speed)).style(ui::item_style(false))).id(id("say-speed"));
    let voice_name = if s.voice.is_empty() { lookup::lang_name(&s.lang, english) } else { s.voice.chars().take(22).collect() };
    let voice: Element<'a, Message> = if matches!(s.how, How::Page) && s.voices.len() > 1 {
        container(widgets::anchored(button(text(voice_name).size(13).wrapping(text::Wrapping::None)).padding([8, 10]).on_press(Message::Web(PaneMsg::Pressed)).style(ui::item_style(false)), |r| wm(Msg::Voices(Some(r))))).id(id("say-voice")).into()
    } else {
        container(text(voice_name).size(13).color(theme::p().muted).wrapping(text::Wrapping::None)).padding([8, 10]).into()
    };
    let count = text(format!("{} / {}", (s.at + 1).min(s.sentences.len()), s.sentences.len())).size(12).font(theme::meta_font()).color(theme::p().muted);
    let r = row![
        ui::glyph(Glyph::Speaker, theme::p().text, 18.0),
        tool(Glyph::Back, tr("Satz zurück"), Msg::Prev, "say-prev"),
        play,
        tool(Glyph::Forward, tr("Nächster Satz"), Msg::Next, "say-next"),
        count,
        ui::bar_divider(),
        widgets::tip(speed, tr("Tempo")),
        voice,
        Space::new().width(Length::Fill),
        tool(Glyph::Close, tr("Vorlesen beenden"), Msg::Hush, "say-end"),
    ]
    .spacing(4)
    .align_y(Alignment::Center);
    let bar = container(r).padding(Padding { top: 3.0, right: 6.0, bottom: 3.0, left: 12.0 }).width(460).style(ui::bar_style(24.0));
    container(opaque(container(bar).id(id("say-strip")))).align_bottom(Length::Fill).center_x(Length::Fill).padding(Padding { bottom: 16.0, ..Padding::ZERO }).into()
}

/// Over everything: "Aa" and the voices' menus while open.
pub fn layer<'a>(p: &'a Pane) -> Option<Element<'a, Message>> {
    if let Some(at) = p.reading.look_menu {
        return Some(iced::widget::stack![widgets::dismiss(wm(Msg::LookMenu(None))), widgets::popup(at, opaque(look_menu(p.reading.look)))].into());
    }
    if let (Some(at), Some(s)) = (p.reading.voices_menu, p.reading.speaking.as_ref()) {
        let mut items = vec![ui::section(tr("Stimme"))];
        items.push(ui::menu_row(tr("Automatisch"), s.voice.is_empty(), wm(Msg::Voice(String::new()))));
        for v in s.voices.iter().take(30) {
            let label = if v.local { v.name.clone() } else { format!("{} ☁", v.name) };
            items.push(ui::menu_row(&label, s.voice == v.name, wm(Msg::Voice(v.name.clone()))));
        }
        return Some(iced::widget::stack![widgets::dismiss(wm(Msg::Voices(None))), widgets::popup(at, opaque(ui::menu(280.0, items)))].into());
    }
    None
}

/// "Aa": text size, font, line width, colours.
fn look_menu<'a>(l: Look) -> Element<'a, Message> {
    let step = |label: &str, m: Option<Look>, what: &str| -> Element<'a, Message> {
        container(button(container(text(label.to_string()).size(17)).center(34)).padding(0).width(44).height(34).on_press_maybe(m.map(|l| wm(Msg::Look(l)))).style(ui::item_style(false))).id(id(what)).into()
    };
    let bigger = (l.size + 1 < reader::SIZES.len() as u8).then(|| l.step(true));
    let smaller = (l.size > 0).then(|| l.step(false));
    let size = row![text(tr("Größe")).size(14).width(Length::Fill), step("A−", smaller, "look-smaller"), text(format!("{} px", l.px())).size(13).font(theme::meta_font()), step("A+", bigger, "look-bigger")].spacing(6).align_y(Alignment::Center);
    let choices = |items: Vec<(&str, bool, Look, String)>| -> Element<'a, Message> {
        let mut r = row![].spacing(6);
        for (label, on, look, what) in items {
            r = r.push(container(ui::small_choice(label, on).on_press(wm(Msg::Look(look)))).id(id(&what)));
        }
        r.wrap().into()
    };
    let fonts = choices(Font::ALL.iter().map(|f| (font_label(*f), l.font == *f, Look { font: *f, ..l }, format!("look-font-{}", f.key()))).collect());
    let widths = choices(Width::ALL.iter().map(|w| (width_label(*w), l.width == *w, Look { width: *w, ..l }, format!("look-width-{}", w.key()))).collect());
    let themes = choices(Theme::ALL.iter().map(|t| (theme_label(*t), l.theme == *t, Look { theme: *t, ..l }, format!("look-theme-{}", t.key()))).collect());
    let pad = |e: Element<'a, Message>| -> Element<'a, Message> { container(e).padding([4, 16]).into() };
    ui::menu(
        320.0,
        vec![
            ui::section(tr("Leseansicht")),
            pad(size.into()),
            ui::section(tr("Schrift")),
            pad(fonts),
            ui::section(tr("Zeilenbreite")),
            pad(widths),
            ui::section(tr("Farben")),
            pad(themes),
            Space::new().height(6).into(),
        ],
    )
}

pub fn font_label(f: Font) -> &'static str {
    match f {
        Font::Serif => tr("Mit Serifen"),
        Font::Sans => tr("Ohne Serifen"),
    }
}

pub fn width_label(w: Width) -> &'static str {
    match w {
        Width::Narrow => tr("Schmal"),
        Width::Normal => tr("Normal"),
        Width::Wide => tr("Breit"),
    }
}

pub fn theme_label(t: Theme) -> &'static str {
    match t {
        Theme::Auto => tr("Wie das Design"),
        Theme::Light => tr("Hell"),
        Theme::Sepia => tr("Sepia"),
        Theme::Dark => tr("Dunkel"),
    }
}

/// Einstellungen › Browser's part (pkg2 R): the reader page's look, reading aloud's speed,
/// looking up (what it asks), translating (not on this device).
pub fn settings_cards(app: &App) -> Vec<Element<'_, Message>> {
    use crate::settings_ui::{card, choices, note, toggle};
    let st = &app.settings;
    let l = Look::parse(&st.web_reader_look);
    let set = |l: Look| wm(Msg::Set(Set::Look(l)));
    let step = |label: &str, m: Option<Look>| -> Element<'_, Message> { ui::small_choice(label, false).on_press_maybe(m.map(set)).into() };
    let size = row![
        text(tr("Größe")).size(15).width(Length::Fill),
        step("A−", (l.size > 0).then(|| l.step(false))),
        text(format!("{} px", l.px())).size(13).font(theme::meta_font()),
        step("A+", (l.size + 1 < reader::SIZES.len() as u8).then(|| l.step(true))),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let english = crate::i18n::lang() == crate::i18n::Lang::En;
    let reader_body = column![
        container(size).padding([6, 16]),
        choices(Font::ALL.iter().map(|f| (font_label(*f), l.font == *f, set(Look { font: *f, ..l }))).collect()),
        choices(Width::ALL.iter().map(|w| (width_label(*w), l.width == *w, set(Look { width: *w, ..l }))).collect()),
        choices(Theme::ALL.iter().map(|t| (theme_label(*t), l.theme == *t, set(Look { theme: *t, ..l }))).collect()),
    ];
    let speed = speech::speed(st.web_say_speed);
    let labels: Vec<String> = speech::SPEEDS.iter().map(|v| speech::speed_label(*v, english)).collect();
    let speeds = choices(labels.iter().zip(speech::SPEEDS).map(|(label, v)| (label.as_str(), (v - speed).abs() < 0.01, wm(Msg::Set(Set::Speed(v))))).collect());
    let voice_note = if cfg!(target_os = "linux") {
        tr("Mit den Stimmen des Systems (WebKitGTK, sonst speech-dispatcher: spd-say)")
    } else {
        tr("Mit den Stimmen des Systems, auf dem Gerät")
    };
    vec![
        card(tr("Leseansicht"), Some(tr("Das Buch in der Adressleiste zeigt Artikel ruhig und sauber (Strg+Alt+R)")), reader_body),
        card(tr("Vorlesen"), Some(voice_note), speeds),
        card(
            tr("Nachschlagen"),
            None,
            toggle(tr("Nachschlagen"), Some(tr("Fragt Wikipedia und Wiktionary direkt, nur wenn du „Nachschlagen“ tippst – kein n0te-Server")), st.web_lookup, wm(Msg::Set(Set::Lookup(!st.web_lookup)))),
        ),
        card(tr("Übersetzen"), None, container(note(tr("Auf diesem Gerät nicht verfügbar: Übersetzen läuft auf dem Tablet, auf dem Gerät selbst (Sprachpakete einmal geladen)"))).padding([8, 16])),
    ]
}

/// While reading aloud: a tick to look whether the sentence is done.
pub fn subscription(p: &Pane) -> Option<iced::Subscription<Message>> {
    p.reading.speaking.as_ref().filter(|s| s.playing).map(|_| iced::Subscription::run(ticks).map(|_| wm(Msg::Tick)))
}

fn ticks() -> iced::futures::channel::mpsc::UnboundedReceiver<()> {
    let (tx, rx) = iced::futures::channel::mpsc::unbounded();
    std::thread::spawn(move || {
        while tx.unbounded_send(()).is_ok() {
            std::thread::sleep(TICK);
        }
    });
    rx
}

// --- what it does ---------------------------------------------------------------------------------

/// The design's colours for the reader page's "Wie das Design".
fn paper() -> reader::Paper {
    let p = theme::p();
    let c = |c: iced::Color| {
        let [r, g, b, _] = c.into_rgba8();
        (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
    };
    reader::Paper { dark: p.dark, background: c(p.chrome), text: c(p.text), muted: c(p.muted), accent: c(p.accent), border: c(p.border), paper: c(p.paper) }
}

/// Tests: reading aloud speaks with no voice (a sentence takes a moment).
static SILENT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Tests: read aloud without a voice (sentences pass by themselves).
#[doc(hidden)]
pub fn pretend_silent_voice(on: bool) {
    SILENT.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Tests: what lookups get instead of Wikipedia (an address → an answer; None: the network).
pub type FakeFetch = fn(&str) -> Option<String>;
static FAKE_FETCH: std::sync::Mutex<Option<FakeFetch>> = std::sync::Mutex::new(None);

#[doc(hidden)]
pub fn pretend_fetch(f: Option<FakeFetch>) {
    *FAKE_FETCH.lock().unwrap_or_else(|p| p.into_inner()) = f;
}

/// Whether speech-dispatcher's `spd-say` is there (Linux).
fn spd_there() -> bool {
    cfg!(target_os = "linux") && std::process::Command::new("spd-say").arg("--version").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok()
}

/// speech-dispatcher's speed for one of ours (-100..100, 0 its own).
fn spd_rate(rate: f32) -> i32 {
    let r = speech::speed(rate);
    (if r >= 1.0 { (r - 1.0) * 100.0 } else { (r - 1.0) * 200.0 }).round().clamp(-100.0, 100.0) as i32
}

/// A web address's text for a lookup: HTTPS, short timeouts, at most core's `MAX_ANSWER`.
fn fetch(url: &str) -> Option<String> {
    if let Some(f) = *FAKE_FETCH.lock().unwrap_or_else(|p| p.into_inner()) {
        return f(url);
    }
    fetch_bytes(url, lookup::MAX_ANSWER).and_then(|b| String::from_utf8(b).ok())
}

#[cfg(any(target_os = "linux", windows, target_os = "ios"))]
fn fetch_bytes(url: &str, max: usize) -> Option<Vec<u8>> {
    use std::io::Read;
    if !url.starts_with("https://") {
        return None;
    }
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::blocking::Client::builder()
        .user_agent(concat!("n0te/", env!("CARGO_PKG_VERSION"), " (+https://github.com/DiscoveryFox/n0te)"))
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::limited(3))
        .build()
        .ok()?;
    let resp = client.get(url).send().ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let mut out = Vec::new();
    resp.take(max as u64 + 1).read_to_end(&mut out).ok()?;
    (out.len() <= max).then_some(out)
}

#[cfg(not(any(target_os = "linux", windows, target_os = "ios")))]
fn fetch_bytes(_url: &str, _max: usize) -> Option<Vec<u8>> {
    None
}

/// Wikipedia's picture for the card: at most 2 MB, decoded with limits, at most 256 px.
fn thumb(url: &str) -> Option<iced::widget::image::Handle> {
    if url.is_empty() || FAKE_FETCH.lock().unwrap_or_else(|p| p.into_inner()).is_some() {
        return None;
    }
    let bytes = fetch_bytes(url, 2 * 1024 * 1024)?;
    let mut r = ::image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = ::image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    r.limits(limits);
    let img = r.decode().ok()?.thumbnail(256, 256).to_rgba8();
    let (w, h) = img.dimensions();
    Some(iced::widget::image::Handle::from_rgba(w, h, img.into_raw()))
}

impl Pane {
    /// The view with engine `id`: the one shown or a tab's.
    fn view_of(&self, eid: usize) -> Option<&WebView> {
        if let Ok(v) = &self.view
            && v.engine_id() == eid
        {
            return Some(v);
        }
        self.tabs.iter().filter_map(|t| t.view.as_ref().ok()).find(|v| v.engine_id() == eid)
    }

    /// Reading aloud ends (its voice stops, the mark goes).
    pub(crate) fn hush(&mut self) {
        self.reading.voices_menu = None;
        let Some(mut s) = self.reading.speaking.take() else { return };
        let eid = s.engine;
        stop_voice(&mut s, self.view_of(eid));
        if let Some(v) = self.view_of(s.engine) {
            v.run_script(speech::clear_script());
        }
    }
}

/// The voice stops (the sentence isn't finished).
fn stop_voice(s: &mut Speaking, v: Option<&WebView>) {
    match &mut s.how {
        How::Page => {
            if let Some(v) = v {
                v.run_script(speech::HUSH_JS.into());
            }
        }
        How::Spd(child) => {
            if let Some(mut c) = child.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
            let _ = std::process::Command::new("spd-say").arg("-C").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().map(|mut c| std::thread::spawn(move || c.wait()));
        }
        How::Silent => {}
    }
}

/// Says sentence `s.at` (marked in the page, brought into view).
fn say_now(s: &mut Speaking, v: &WebView) {
    let Some(sentence) = s.sentences.get(s.at) else { return };
    v.run_script(speech::mark_script(Some(sentence), s.selection));
    s.said_at = Instant::now();
    s.polling = false;
    match &mut s.how {
        How::Page => v.speak_script(speech::say_script(&sentence.text, &s.lang, s.rate, &s.voice)),
        How::Spd(child) => {
            if let Some(mut c) = child.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
            *child = std::process::Command::new("spd-say")
                .args(["-w", "-r", &spd_rate(s.rate).to_string(), "-l", &s.lang, "--", &sentence.text])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .ok();
        }
        How::Silent => {}
    }
}

impl App {
    /// After every message of the web pane: a page that finished loading is asked whether it has
    /// an article; reading aloud stops when its tab or page changes; the selection's chip goes
    /// with its page.
    pub(crate) fn reading_follow(&mut self) -> Task<Message> {
        let look = Look::parse(&self.settings.web_reader_look);
        let Screen::Notebook(s) = &mut self.screen else { return Task::none() };
        let Some(p) = &mut s.web else { return Task::none() };
        p.reading.look = look;
        let Ok(v) = p.view.as_ref() else {
            p.hush();
            return Task::none();
        };
        let st = v.state();
        let eid = v.engine_id();
        if p.reading.speaking.as_ref().is_some_and(|sp| sp.engine != eid || sp.loads != st.finished) {
            p.hush();
        }
        // Another page: the selection's chip and the card go.
        if st.loading {
            p.reading.selection = None;
            p.reading.card = None;
        }
        let Ok(v) = p.view.as_ref() else { return Task::none() };
        let start = !st.loading
            && v.reading_mut(|r| {
                if r.checked == Some(st.finished) || r.asking {
                    return false;
                }
                r.asking = true;
                true
            });
        if !start {
            return Task::none();
        }
        let ask = v.asker();
        let loads = st.finished;
        Task::perform(crate::dialogs::off_thread(move || ask.ask(reader::check_script()).ok().and_then(|a| reader::parse_check(&a))), move |c| wm(Msg::Checked(eid, loads, c)))
    }

    /// The reading messages (reader view, reading aloud, lookups; Einstellungen › Browser's part).
    pub(crate) fn on_reading(&mut self, m: Msg) -> Task<Message> {
        if let Msg::Set(set) = m {
            return self.reading_set(set);
        }
        let english = crate::i18n::lang() == crate::i18n::Lang::En;
        let (rate, voice, lookup_on) = (speech::speed(self.settings.web_say_speed), self.settings.web_say_voice.clone(), self.settings.web_lookup);
        let read_only = self.read_only();
        let Screen::Notebook(s) = &mut self.screen else { return Task::none() };
        let Some(p) = &mut s.web else { return Task::none() };
        let mut say: Option<String> = None;
        let mut note: Option<String> = None;
        let mut save: Option<Set> = None;
        let mut task = Task::none();
        match m {
            Msg::Set(_) => {}
            Msg::Checked(eid, loads, c) => {
                if let Some(v) = p.view_of(eid) {
                    v.reading_mut(|r| {
                        r.asking = false;
                        r.checked = Some(loads);
                        let c = c.unwrap_or_default();
                        r.readable = c.readable;
                        r.reader = c.reader;
                        // Back from the reader page: where the page was (an engine that loads it
                        // anew forgets it).
                        if !c.reader && std::mem::take(&mut r.restore) && r.scroll > 0.0 {
                            v.run_script(format!("window.scrollTo(0,{})", r.scroll.round()));
                        }
                        if !c.lang.is_empty() || !c.reader {
                            r.lang = c.lang;
                        }
                    });
                }
            }
            Msg::Toggle => {
                p.reading.look_menu = None;
                let Ok(v) = p.view.as_ref() else { return Task::none() };
                let r = v.reading();
                if r.reader {
                    // Back to the page as it was (where it was scrolled): with back where the
                    // reader page has a history entry of its own (Android, WebView2), else the
                    // page loads again (WebKitGTK puts the reader page in the page's place).
                    let (ask, eid) = (v.asker(), v.engine_id());
                    task = Task::perform(crate::dialogs::off_thread(move || ask.ask("String(history.length)".into()).ok().and_then(|a| reader::answer_text(&a).trim().parse::<u32>().ok())), move |n| wm(Msg::Leave(eid, n)));
                } else if r.readable && !p.reading.making {
                    p.reading.making = true;
                    let ask = v.asker();
                    let (look, paper, eid) = (p.reading.look, paper(), v.engine_id());
                    task = Task::perform(
                        crate::dialogs::off_thread(move || {
                            let at = ask.ask("JSON.stringify([Math.round(window.scrollY||0),history.length])".into()).ok().and_then(|a| serde_json::from_str::<(f64, u32)>(&reader::answer_text(&a)).ok()).unwrap_or((0.0, 0));
                            let answer = ask.ask(reader::extract_script())?;
                            let a = reader::parse_article(&answer).ok_or_else(|| tr("Auf dieser Seite findet die Leseansicht keinen Artikel").to_string())?;
                            let html = reader::page(&a, &look, &paper, english, Some(theme::FONT_DATA[1]));
                            Ok((html, a.url, at.0, at.1))
                        }),
                        move |r| wm(Msg::Made(eid, r)),
                    );
                }
            }
            Msg::Made(eid, r) => {
                p.reading.making = false;
                match (p.view_of(eid), r) {
                    (Some(v), Ok((html, base, y, history))) => {
                        let base = if base.is_empty() { v.url() } else { base };
                        v.reading_mut(|r| {
                            r.article = base.clone();
                            r.scroll = if y.is_finite() { y.max(0.0) } else { 0.0 };
                            r.history = history;
                        });
                        v.show_html(html, base);
                    }
                    (_, Err(e)) => say = Some(e),
                    (None, _) => {}
                }
            }
            Msg::Leave(eid, now) => {
                let Some(v) = p.view_of(eid) else { return Task::none() };
                let r = v.reading();
                if !r.reader {
                    return Task::none();
                }
                v.reading_mut(|r| r.restore = true);
                if now.is_some_and(|n| n > r.history && r.history > 0) && v.state().can_back {
                    v.back();
                } else if !r.article.is_empty() {
                    v.navigate(&r.article);
                }
            }
            Msg::LookMenu(at) => p.reading.look_menu = if p.reading.look_menu.is_some() { None } else { at },
            Msg::Look(l) => {
                p.reading.look = l;
                save = Some(Set::Look(l));
            }
            Msg::Say(selection) => {
                p.more = None;
                p.hush();
                p.reading.selection = None;
                let Ok(v) = p.view.as_ref() else { return Task::none() };
                let ask = v.asker();
                let (eid, loads) = (v.engine_id(), v.state().finished);
                task = Task::perform(
                    crate::dialogs::off_thread(move || {
                        let sentences = speech::plan(&ask.ask(speech::blocks_script(selection))?);
                        if sentences.is_empty() {
                            return Err(tr("Hier ist nichts zum Vorlesen").to_string());
                        }
                        // (Chromium hands its voices out a moment after the first ask.)
                        let mut voices = Vec::new();
                        for i in 0..5 {
                            voices = speech::parse_voices(&ask.ask(speech::VOICES_JS.into()).unwrap_or_default());
                            if !voices.is_empty() || SILENT.load(std::sync::atomic::Ordering::Relaxed) {
                                break;
                            }
                            if i < 4 {
                                std::thread::sleep(Duration::from_millis(250));
                            }
                        }
                        let spd = voices.is_empty() && spd_there();
                        Ok(Planned { sentences, voices, spd })
                    }),
                    move |r| wm(Msg::Planned(eid, loads, selection, r)),
                );
            }
            Msg::Planned(eid, loads, selection, r) => {
                let silent = SILENT.load(std::sync::atomic::Ordering::Relaxed);
                let Some(v) = p.view.as_ref().ok().filter(|v| v.engine_id() == eid && v.state().finished == loads) else { return Task::none() };
                match r {
                    Err(e) => say = Some(e),
                    Ok(plan) if plan.voices.is_empty() && !plan.spd && !silent => {
                        say = Some(if cfg!(target_os = "linux") { tr("Vorlesen braucht eine Stimme: speech-dispatcher (spd-say) installieren") } else { tr("Dieses System hat keine Stimme zum Vorlesen") }.into());
                    }
                    Ok(plan) => {
                        let text: String = plan.sentences.iter().take(20).map(|s| s.text.as_str()).collect::<Vec<_>>().join(" ");
                        let lang = speech::voice_lang(&v.reading().lang, &text, if english { "en" } else { "de" });
                        let voices = speech::voices_for(&plan.voices, &lang);
                        let voice = if voices.iter().any(|x| x.name == voice) { voice } else { String::new() };
                        let how = if silent { How::Silent } else if plan.voices.is_empty() { How::Spd(None) } else { How::Page };
                        let mut sp = Speaking { sentences: plan.sentences, at: 0, playing: true, selection, lang, rate, voice, voices, how, engine: eid, loads, said_at: Instant::now(), polling: false };
                        say_now(&mut sp, v);
                        p.reading.speaking = Some(sp);
                    }
                }
            }
            Msg::Play | Msg::Pause | Msg::Prev | Msg::Next | Msg::Speed | Msg::Voice(_) => {
                p.reading.voices_menu = None;
                let Some(sp) = p.reading.speaking.as_mut() else { return Task::none() };
                let Some(v) = p.view.as_ref().ok().filter(|v| v.engine_id() == sp.engine) else { return Task::none() };
                match m {
                    Msg::Pause => {
                        sp.playing = false;
                        stop_voice(sp, Some(v));
                    }
                    Msg::Play => {
                        if sp.at >= sp.sentences.len() {
                            sp.at = 0;
                        }
                        sp.playing = true;
                        say_now(sp, v);
                    }
                    Msg::Prev | Msg::Next => {
                        sp.at = if matches!(m, Msg::Prev) { sp.at.saturating_sub(1) } else { (sp.at + 1).min(sp.sentences.len().saturating_sub(1)) };
                        if sp.playing {
                            say_now(sp, v);
                        } else {
                            v.run_script(speech::mark_script(sp.sentences.get(sp.at), sp.selection));
                        }
                    }
                    Msg::Speed => {
                        sp.rate = speech::next_speed(sp.rate);
                        save = Some(Set::Speed(sp.rate));
                        if sp.playing {
                            say_now(sp, v);
                        }
                    }
                    Msg::Voice(name) => {
                        sp.voice = name.clone();
                        save = Some(Set::Voice(name));
                        if sp.playing {
                            say_now(sp, v);
                        }
                    }
                    _ => {}
                }
            }
            Msg::Voices(at) => p.reading.voices_menu = if p.reading.voices_menu.is_some() { None } else { at },
            Msg::Hush => {
                p.more = None;
                p.hush();
            }
            Msg::Tick => {
                let Some(sp) = p.reading.speaking.as_mut().filter(|s| s.playing) else { return Task::none() };
                let Some(v) = p.view.as_ref().ok().filter(|v| v.engine_id() == sp.engine) else { return Task::none() };
                let done = match &mut sp.how {
                    How::Silent => sp.said_at.elapsed() > Duration::from_millis(250),
                    How::Spd(child) => child.as_mut().is_none_or(|c| !matches!(c.try_wait(), Ok(None))),
                    How::Page => {
                        if !sp.polling && sp.said_at.elapsed() > Duration::from_millis(400) {
                            sp.polling = true;
                            let ask = v.asker();
                            let eid = sp.engine;
                            task = Task::perform(crate::dialogs::off_thread(move || ask.ask(speech::SPEAKING_JS.into()).ok().and_then(|a| reader::answer_text(&a).trim().parse::<i32>().ok()).unwrap_or(-1)), move |n| wm(Msg::Spoken(eid, n)));
                        }
                        false
                    }
                };
                if done {
                    next_sentence(p);
                }
            }
            Msg::Spoken(eid, n) => {
                let Some(sp) = p.reading.speaking.as_mut().filter(|s| s.engine == eid) else { return Task::none() };
                sp.polling = false;
                match n {
                    0 if sp.playing => next_sentence(p),
                    -1 => {
                        p.hush();
                        say = Some(tr("Dieses System hat keine Stimme zum Vorlesen").into());
                    }
                    _ => {}
                }
            }
            Msg::Pressed => {
                p.reading.selection = None;
                p.reading.card = None;
            }
            Msg::Released => {
                if p.reading.asking_selection || p.marking.is_some() {
                    return Task::none();
                }
                let Ok(v) = p.view.as_ref() else { return Task::none() };
                p.reading.asking_selection = true;
                let (ask, eid) = (v.asker(), v.engine_id());
                task = Task::perform(
                    crate::dialogs::off_thread(move || {
                        // The page takes the click first.
                        std::thread::sleep(Duration::from_millis(150));
                        ask.ask(lookup::selection_script()).ok().and_then(|a| lookup::parse_selection(&a))
                    }),
                    move |sel| wm(Msg::Selected(eid, sel)),
                );
            }
            Msg::Selected(eid, sel) => {
                p.reading.asking_selection = false;
                if p.view.as_ref().is_ok_and(|v| v.engine_id() == eid) && p.reading.card.is_none() {
                    p.reading.selection = sel;
                }
            }
            Msg::Lookup => {
                let Some(sel) = p.reading.selection.take() else { return Task::none() };
                let Some(q) = lookup::query(&sel.text) else { return Task::none() };
                if !lookup_on {
                    say = Some(tr("Nachschlagen ist in Einstellungen › Browser aus").into());
                } else {
                    let lang = if sel.lang.is_empty() { p.view.as_ref().map(|v| v.reading().lang).unwrap_or_default() } else { sel.lang.clone() };
                    let key = reader::primary_lang(&lang);
                    let cached = p.reading.cache.get(&q, &key);
                    p.reading.card = Some(Card { query: q.clone(), at: sel, found: None, thumb: None });
                    task = Task::perform(
                        crate::dialogs::off_thread(move || {
                            let f = cached.unwrap_or_else(|| lookup::run(&q, &lang, &fetch));
                            let t = f.summary.as_ref().and_then(|s| thumb(&s.thumb));
                            Box::new((f, t))
                        }),
                        |b| wm(Msg::Found(b)),
                    );
                }
            }
            Msg::Found(b) => {
                let (f, t) = *b;
                if let Some(c) = p.reading.card.as_mut().filter(|c| c.query == f.query) {
                    if !f.is_empty() {
                        p.reading.cache.put(&f.query, &reader::primary_lang(&f.lang), f.clone());
                    }
                    c.found = Some(f);
                    c.thumb = t;
                }
            }
            Msg::CardClose => p.reading.card = None,
            Msg::CardOpen(url) => {
                p.reading.card = None;
                if !p.new_tab(&url) {
                    say = Some(trf("Höchstens {} Tabs", &[&super::pane::MAX_TABS]));
                }
            }
            Msg::CardNote => {
                if let Some(f) = p.reading.card.take().and_then(|c| c.found) {
                    if read_only {
                        say = Some(tr("Nur lesen: hier kommt nichts dazu").into());
                    } else {
                        note = Some(lookup::note_text(&f, english));
                    }
                }
            }
            Msg::Translate => say = Some(tr("Übersetzen gibt es bisher nur auf dem Tablet (auf dem Gerät, ohne Server)").into()),
        }
        if let Some(n) = note {
            say = Some(if self.put_text(&n) { tr("In den Notizen") } else { tr("Keine Seite im Blick") }.into());
        }
        if let Some(set) = save {
            let t = self.reading_set(set);
            task = Task::batch([task, t]);
        }
        if let Some(t) = say {
            self.say(t);
        }
        task
    }

    /// Einstellungen › Browser: the reading settings (kept), the reader page that shows follows.
    fn reading_set(&mut self, set: Set) -> Task<Message> {
        match set {
            Set::Look(l) => {
                self.settings.web_reader_look = l.key();
                if let Screen::Notebook(s) = &mut self.screen
                    && let Some(p) = &mut s.web
                {
                    p.reading.look = l;
                    if let Ok(v) = &p.view {
                        v.run_script(reader::look_script(&l));
                    }
                }
            }
            Set::Speed(r) => self.settings.web_say_speed = speech::speed(r),
            Set::Voice(v) => self.settings.web_say_voice = v,
            Set::Lookup(on) => self.settings.web_lookup = on,
        }
        if self.persist_settings {
            self.settings.save();
        }
        Task::none()
    }
}

/// The next sentence, or the end (the mark goes, the strip stays to start again).
fn next_sentence(p: &mut Pane) {
    let Some(sp) = p.reading.speaking.as_mut() else { return };
    let Some(v) = p.view.as_ref().ok().filter(|v| v.engine_id() == sp.engine) else { return };
    if sp.at + 1 < sp.sentences.len() {
        sp.at += 1;
        say_now(sp, v);
    } else {
        sp.playing = false;
        sp.at = sp.sentences.len();
        v.run_script(speech::mark_script(None, false));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speech_dispatcher_speeds() {
        assert_eq!(spd_rate(1.0), 0);
        assert_eq!(spd_rate(2.0), 100);
        assert_eq!(spd_rate(0.75), -50);
        assert_eq!(spd_rate(1.5), 50);
    }

    #[test]
    fn a_selection_is_placed_in_the_card() {
        let sel = Selection { text: "x".into(), rect: [100.0, 50.0, 40.0, 20.0], view: [400.0, 300.0], lang: String::new() };
        let r = in_card(&sel, Rectangle { x: 10.0, y: 10.0, width: 800.0, height: 600.0 });
        assert_eq!((r.x, r.y, r.width, r.height), (200.0, 100.0, 80.0, 40.0), "the card shows the page twice as big");
    }
}
