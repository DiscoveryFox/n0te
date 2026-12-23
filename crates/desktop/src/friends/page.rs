//! The friends' page of the library and what shows beside the notebook (boards r3/Freunde,
//! r5/Chat5, r5/Darf5, r6/Ohne6): the first page, requests, the conversations, adding a friend
//! with the four words, a friend, what they may do, groups, the study room.

use iced::widget::text::Wrapping;
use iced::widget::{Space, button, column, container, responsive, row, scrollable, text};
use iced::{Alignment, Border, Color, Element, Length, Padding, Theme};
use n0te_core::friends::{self as words, Friend, Group, Member, Overview, Request, Words};

use super::look::{self, Mark, btn, card, notice, person_row, round, small, strong};
use super::{Menu, Msg as F, Sure, View, chat, fm, id, study};
use crate::app::{App, Message};
use crate::i18n::{tr, trf};
use crate::rows;
use crate::settings_map::en;
use crate::theme::{self, alpha, p};
use crate::ui::{self, Glyph, Kind};

/// From this width on the list and what is open stand side by side.
const TWO: f32 = 760.0;
const LIST: f32 = 340.0;

/// The library's page.
pub fn library<'a>(app: &'a App) -> Element<'a, Message> {
    responsive(move |size| {
        if !app.friends.ready() {
            let page = column![].push(unfold(app)).push(intro(app)).spacing(10);
            return scroll(page.into(), 560.0);
        }
        if size.width < TWO {
            return single(app, size.width);
        }
        let right = if app.friends.view == View::List { empty_side(app) } else { detail(app, size.width - LIST - 1.0, false) };
        row![container(list(app, true)).width(LIST), container(Space::new()).width(1).height(Length::Fill).style(theme::hairline), container(right).width(Length::Fill).height(Length::Fill)].into()
    })
    .into()
}

/// A narrow window: ☰ brings the sidebar out.
fn unfold<'a>(app: &'a App) -> Option<Element<'a, Message>> {
    (matches!(app.screen, crate::app::Screen::Library) && crate::shelf::side_folded(app)).then(|| round(Glyph::Menu, Some(Message::Shelf(crate::shelf::Msg::Side(!app.shelf.side_open))), false).into())
}

/// Beside the notebook.
pub fn pane<'a>(app: &'a App) -> Element<'a, Message> {
    let w = if super::covers(app) { app.window.width } else { super::PANE };
    single(app, w)
}

fn single<'a>(app: &'a App, w: f32) -> Element<'a, Message> {
    if app.friends.view == View::List { list(app, false) } else { detail(app, w, true) }
}

/// Scrolls `content`, at most `max` wide, in the middle.
fn scroll<'a>(content: Element<'a, Message>, max: f32) -> Element<'a, Message> {
    scrollable(container(container(content).max_width(max).width(Length::Fill)).center_x(Length::Fill).padding(Padding { top: 18.0, right: 18.0, bottom: 28.0, left: 18.0 })).direction(scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(5).scroller_width(5))).width(Length::Fill).height(Length::Fill).style(theme::scroll_dark).into()
}

/// Nothing chosen: what one could do.
fn empty_side<'a>(app: &'a App) -> Element<'a, Message> {
    let alone = app.friends.o.as_ref().is_none_or(|o| o.friends.is_empty() && o.requests.is_empty());
    let mut c = column![ui::glyph(Glyph::People, look::muted(), 40.0), text(if alone { tr("Noch niemand hier") } else { tr("Such dir ein Gespräch aus") }).size(look::sz(15.0)).font(rows::body_font()).color(look::muted())].spacing(14).align_x(Alignment::Center);
    if alone {
        c = c.push(btn(tr("Freund hinzufügen"), Kind::Primary, Some(F::Show(View::Add))));
    }
    container(c).center(Length::Fill).into()
}

fn detail<'a>(app: &'a App, w: f32, back: bool) -> Element<'a, Message> {
    let f = &app.friends;
    let gone = || scroll(column![look::top(tr("Freunde"), true, vec![]), small(tr("Das gibt es nicht mehr."))].spacing(16).into(), 560.0);
    match &f.view {
        View::List => empty_side(app),
        View::Chat(c) => chat::view(app, c, w, back),
        View::Add => scroll(add(app, None, w), 560.0),
        View::Again(p) => scroll(add(app, f.friend(p), w), 560.0),
        View::Words(p) => scroll(four_words(app, p), 560.0),
        View::Person(p) => f.friend(p).map_or_else(gone, |x| scroll(person(app, x), 600.0)),
        View::Rules(p) => f.friend(p).map_or_else(gone, |x| scroll(rules(x), 600.0)),
        View::NewGroup => scroll(new_group(app), 560.0),
        View::Group(c) => f.group(c).map_or_else(gone, |g| scroll(group(app, g), 600.0)),
        View::Invite(c) => f.group(c).map_or_else(gone, |g| scroll(invite(app, g), 560.0)),
        View::Study(c) => f.group(c).map_or_else(gone, |g| scroll(column![look::top(&g.name, true, vec![]), study::view(app, g, w - 36.0)].spacing(16).into(), 900.0)),
    }
}

// --- the first page --------------------------------------------------------------------------------

/// The name and colour the profile gets.
pub fn profile(app: &App) -> (String, u32) {
    let f = &app.friends;
    let me = f.o.as_ref().filter(|o| o.ready).map(|o| &o.me);
    let name = f.name.clone().or_else(|| me.map(|m| m.name.clone())).unwrap_or_else(|| app.settings.person_name.clone());
    (name, f.colour.or_else(|| me.map(|m| m.colour)).unwrap_or(look::COLOURS[0]))
}

/// The field for the name and the colours of the round picture.
pub fn profile_fields<'a>(app: &'a App) -> Element<'a, Message> {
    let (name, colour) = profile(app);
    let mut dots = row![].spacing(4);
    for c in look::COLOURS {
        dots = dots.push(ui::swatch(look::colour(c), c == colour).on_press(fm(F::Colour(c))));
    }
    column![
        row![
            look::face(&name, colour, 58.0, Mark::None),
            column![strong(tr("Dein Name"), 13.5), ui::field(tr("z. B. Alex"), &name).id(id("name")).on_input(|t| fm(F::Name(t))).on_submit(fm(F::Start)), small(tr("So sehen dich deine Freunde"))].spacing(5).width(Length::Fill)
        ]
        .spacing(16)
        .align_y(Alignment::Center),
        column![strong(tr("Deine Farbe"), 13.5), dots.wrap()].spacing(5)
    ]
    .spacing(14)
    .into()
}

fn intro<'a>(app: &'a App) -> Element<'a, Message> {
    let f = &app.friends;
    let mut col = column![theme::heading(&theme::word("friends"), 32.0)].spacing(16);
    let Some(o) = &f.o else {
        let line = if app.sync.is_none() { tr("Dafür läuft gerade kein Abgleich auf diesem Gerät. n0te versucht es weiter.") } else { tr("Einen Moment …") };
        return col.push(small(line)).into();
    };
    col = col.extend(own(app, o));
    if let Some(t) = trouble(app, o) {
        return col.push(t).into();
    }
    col = col.push(look::words(tr("Teile Notizbücher mit einem Tipp und schreibt euch, auch wenn ihr nie gleichzeitig online seid.")).size(look::sz(16.0)).font(rows::body_font()));
    col = col.push(small(tr("Kein Konto, kein Server von n0te. Nur ihr könnt lesen, was ihr schickt. Vorher geht nichts ins Netz.")).size(look::sz(14.0)).font(rows::body_font()));
    col = col.push(small(tr("Noch eine Vorschau: Die Verschlüsselung hat noch niemand von außen geprüft. Schreib hier nichts, was geheim bleiben muss.")).size(look::sz(14.0)).font(rows::body_font()));
    if let Some(t) = twin(app, o) {
        col = col.push(t);
    }
    col = col.push(card(profile_fields(app)));
    let mut names: Vec<String> = vec![app.me.device_now.clone()];
    names.extend(app.devices.iter().map(|d| d.name.clone()));
    names.retain(|n| !n.trim().is_empty());
    if !names.is_empty() {
        col = col.push(small(trf("Freunde sehen auch die Namen deiner Geräte: {}.", &[&names.join(", ")])));
    }
    if f.waiting_code.is_some() {
        col = col.push(text(tr("Erst dein Name, dann geht es mit dem Code weiter.")).size(look::sz(14.0)).font(rows::body_font()).color(p().text));
    }
    let ok = !profile(app).0.trim().is_empty() && !f.busy;
    col = col.push(
        container(btn(tr("Los geht's"), Kind::Primary, ok.then_some(F::Start))).id(id("start")),
    );
    if f.busy {
        col = col.push(small(tr("Einen Moment …")));
    }
    col.into()
}

pub fn friends_n(n: u32) -> String {
    if n == 1 { tr("1 Freund").into() } else { trf("{} Freunde", &[&n]) }
}

/// Why friends don't work here, with what to do about it.
pub fn trouble<'a>(app: &'a App, o: &Overview) -> Option<Element<'a, Message>> {
    if o.removed_here {
        let w = words::doubt("removed_here", "", "", en())?;
        return Some(notice(&w, vec![btn(tr("Das war ich nicht"), Kind::Secondary, Some(F::NotMe)), btn(tr("Ja, das war ich"), Kind::Primary, Some(F::SeenRemoved))], true));
    }
    if o.trouble.is_empty() {
        return None;
    }
    let w = words::trouble(&o.trouble, en());
    // (Never for "newer": what is there is fine, only this n0te is too old for it.)
    let b = if matches!(o.trouble.as_str(), "key" | "old") { vec![btn(tr("Hier neu anfangen"), Kind::Primary, Some(F::Sure(Some(Sure::Anew))))] } else { vec![] };
    let _ = app;
    Some(notice(&w, b, true))
}

/// Another own device has other friends.
pub fn twin<'a>(app: &'a App, o: &Overview) -> Option<Element<'a, Message>> {
    let t = o.twin.as_ref().filter(|_| !app.friends.twin_later)?;
    let mut text = trf("Dort: {}, {}. Dieses Gerät kann sie übernehmen.", &[&t.name, &friends_n(t.friends)]);
    if o.ready {
        text += " ";
        text += tr("Die hiesigen werden dann beiseite gelegt.");
    }
    let w = Words { title: trf("Auf {} sind andere Freunde", &[&t.device_name]), text };
    Some(notice(&w, vec![btn(tr("So lassen"), Kind::Quiet, Some(F::TwinLater)), btn(&trf("Von {} übernehmen", &[&t.device_name]), Kind::Primary, Some(F::TakeTwin(t.device.clone())))], true))
}

/// The own devices disagree about which of them are the person's: said, then asked. Nothing is
/// ticked beforehand; this device always is theirs.
pub fn own_doubt<'a>(app: &'a App) -> Option<Element<'a, Message>> {
    let f = &app.friends;
    let o = f.o.as_ref()?;
    let Some(mine) = &f.own_doubt else {
        if o.unclear.is_empty() {
            return None;
        }
        // (Taken off by another one: that is said above, and asks the same.)
        let w = words::doubt("own", "", "", en()).filter(|_| !o.removed_here)?;
        return Some(notice(&w, vec![btn(tr("Geräte auswählen"), Kind::Primary, Some(F::OwnAsk))], true));
    };
    let mut c = column![strong(tr("Welche davon gehören dir?"), 15.0)].spacing(6);
    for (i, name, at, this) in &f.own_shown {
        let line = if *this { tr("Dieses Gerät").to_string() } else { added(*at) };
        c = c.push(own_row(i, name, line, *this || mine.contains(i), (!this).then(|| F::OwnTick(i.clone()))));
    }
    c = c.push(text(tr("Was du nicht auswählst, wird für immer entfernt. Freunde, die von beidem gehört haben, vergleichen danach die vier Wörter noch einmal mit dir.")).size(look::sz(13.5)).font(rows::body_font()).color(p().text));
    c = c.push(look::buttons_row(vec![btn(tr("Abbrechen"), Kind::Quiet, Some(F::OwnLater)), container(btn(tr("Diese sind meine"), Kind::Primary, f.held.is_none().then_some(F::OwnSettle))).id(id("own-settle")).into()]));
    Some(container(c).padding(16).width(Length::Fill).style(look::alert_style).into())
}

/// What there is to say and to ask about the own devices, on top of the friends' page and of
/// their settings; also while nobody uses friends here (sync rests all the same).
pub fn own<'a>(app: &'a App, o: &'a Overview) -> Vec<Element<'a, Message>> {
    let f = &app.friends;
    let mut out: Vec<Element<'a, Message>> = Vec::new();
    for r in &o.removed {
        let b = container(btn(tr("Verstanden"), Kind::Primary, Some(F::RemovedRead(r.id.clone())))).id(id(&format!("read-{}", r.id))).into();
        out.push(notice(&words::removed(r, en()), vec![b], true));
    }
    // (While it is asked which are theirs, or while that is to be asked, all of them are in that
    // question.)
    if f.own_doubt.is_none() && o.unclear.is_empty() {
        for d in &o.paused {
            let name = if d.name.trim().is_empty() { tr("Unbekanntes Gerät") } else { d.name.as_str() };
            let b = |label: &str, kind: Kind, right: bool| -> Element<'a, Message> { container(btn(label, kind, Some(F::Paused(d.id.clone(), right)))).id(id(&format!("paused-{}-{}", if right { "yes" } else { "no" }, d.id))).into() };
            out.push(notice(&words::paused(name, &d.by, en()), vec![b(tr("Nein"), Kind::Secondary, false), b(tr("Ja, entkoppeln"), Kind::Primary, true)], true));
        }
    }
    out.extend(own_doubt(app));
    if o.newer_own {
        out.push(notice(&words::trouble("newer_own", en()), vec![], true));
    }
    out
}

fn added(at: u64) -> String {
    if at == 0 { String::new() } else { trf("Hinzugefügt am {}", &[&look::date(at)]) }
}

/// An own device to tick.
fn own_row<'a>(device: &str, name: &str, line: String, on: bool, m: Option<F>) -> Element<'a, Message> {
    let name = if name.trim().is_empty() { tr("Unbekanntes Gerät") } else { name };
    let row = person_row(ui::glyph(Glyph::Laptop, p().text, 22.0), name, (!line.is_empty()).then(|| (line, look::muted())), look::tick(on), m.map(fm), false);
    container(row).id(id(&format!("own-{device}"))).into()
}

// --- the list ----------------------------------------------------------------------------------------

fn list<'a>(app: &'a App, side: bool) -> Element<'a, Message> {
    let f = &app.friends;
    let Some(o) = &f.o else { return intro(app) };
    let plus = crate::widgets::anchored(
        container(container(ui::glyph(Glyph::Plus, p().on_accent, 20.0)).center(38)).style(|_: &Theme| container::Style { background: Some(p().accent.into()), border: Border { radius: 19.0.into(), ..Default::default() }, ..Default::default() }),
        |at| fm(F::Menu(Menu::New, at)),
    );
    let mut right: Vec<Element<'a, Message>> = vec![container(plus).id(id("new")).into()];
    if super::beside_shows(app) {
        right.push(container(round(Glyph::Close, Some(fm(F::Beside(false))), false)).id(id("close")).into());
    }
    let head = row![].push(unfold(app)).push(look::top(&theme::word("friends"), false, right)).spacing(6).align_y(Alignment::Center);
    let mut col = column![container(head).padding(Padding { left: 6.0, right: 4.0, bottom: 4.0, top: 0.0 })].spacing(10);
    if let Some(t) = trouble(app, o) {
        col = col.push(t);
    }
    col = col.extend(own(app, o));
    if let Some(t) = twin(app, o) {
        col = col.push(t);
    }
    if !o.settings.on {
        let w = Words { title: tr("Freunde sind ausgeschaltet").into(), text: tr("Es geht nichts hinaus und es kommt nichts herein.").into() };
        col = col.push(notice(&w, vec![btn(tr("Einschalten"), Kind::Primary, Some(F::Settings(super::settings::Msg::Switch("on", true))))], false));
    }
    for r in &o.requests {
        col = col.push(request(o, r));
    }
    for g in o.groups.iter().filter(|g| !g.invited.is_empty()) {
        col = col.push(card(invitation(g)));
    }
    let rows = chats(app, o);
    if rows.is_empty() && o.requests.is_empty() && !side {
        col = col.push(container(column![small(tr("Noch niemand hier")).size(look::sz(14.0)).font(rows::body_font()), btn(tr("Freund hinzufügen"), Kind::Primary, Some(F::Show(View::Add)))].spacing(12).align_x(Alignment::Center)).center_x(Length::Fill).padding([36, 0]));
    }
    col = col.push(column(rows).spacing(2));
    if !side && super::beside_shows(app) && o.friends.iter().any(|f| !f.blocked) {
        let share = fm(F::Give(super::give::Msg::Share));
        col = col.push(container(ui::btn(tr("Dieses Notizbuch teilen"), Kind::Secondary).on_press(share)).padding([6, 8]));
    }
    scrollable(container(col).padding(Padding { top: 14.0, right: 12.0, bottom: 20.0, left: 12.0 })).width(Length::Fill).height(Length::Fill).style(theme::scroll_dark).into()
}

fn request<'a>(o: &Overview, r: &'a Request) -> Element<'a, Message> {
    let known = o.friends.iter().find(|f| f.person == r.person);
    let title = if r.asked && r.words.is_empty() {
        trf("Anfrage an {} ist unterwegs", &[&r.name])
    } else if r.again {
        trf("{} möchte die vier Wörter noch einmal vergleichen.", &[&r.name])
    } else if r.asked {
        trf("{} ist da: vergleicht die vier Wörter", &[&r.name])
    } else {
        trf("{} möchte dich hinzufügen", &[&r.name])
    };
    let mut c = column![row![look::face(&r.name, known.map_or(0xFF6B7280, |f| f.colour), 38.0, Mark::None), strong(title, 14.5).width(Length::Fill)].spacing(11).align_y(Alignment::Center)].spacing(10);
    if r.same_name {
        c = c.push(text(tr("Einen Freund mit diesem Namen hast du schon. Das kann jemand anderes sein.")).size(look::sz(13.0)).font(rows::body_font()).color(look::warn()));
    }
    let b = if r.asked && r.words.is_empty() {
        vec![btn(tr("Zurückziehen"), Kind::Quiet, Some(F::Decline(r.person.clone())))]
    } else if r.confirmed {
        c = c.push(small(trf("Warte auf {} …", &[&r.name])));
        vec![btn(tr("Wörter ansehen"), Kind::Quiet, Some(F::Show(View::Words(r.person.clone()))))]
    } else {
        vec![btn(if r.asked { tr("Zurückziehen") } else { tr("Nein") }, Kind::Quiet, Some(F::Decline(r.person.clone()))), btn(if r.asked { tr("Wörter vergleichen") } else { tr("Annehmen") }, Kind::Primary, Some(F::Show(View::Words(r.person.clone()))))]
    };
    container(card(c.push(look::buttons_row(b)))).id(id("request")).into()
}

pub fn invitation<'a>(g: &'a Group) -> Element<'a, Message> {
    column![
        strong(trf("{} lädt dich in „{}“ ein", &[&g.invited, &g.name]), 14.5),
        small(tr("Alle in der Gruppe sehen deinen Namen und deine Geräte.")),
        look::buttons_row(vec![btn(tr("Nein"), Kind::Quiet, Some(F::LeaveInvite(g.chat.clone()))), btn(tr("Annehmen"), Kind::Primary, Some(F::AcceptGroup(g.chat.clone())))])
    ]
    .spacing(8)
    .into()
}

/// Everybody: the conversations, the latest first, then friends nothing was written with.
fn chats<'a>(app: &'a App, o: &'a Overview) -> Vec<Element<'a, Message>> {
    let f = &app.friends;
    let now = super::now_ms();
    let mut out = Vec::new();
    let open = |c: &str| matches!(&f.view, View::Chat(x) if x == c);
    for r in &o.chats {
        let friend = f.friend_of(&r.chat);
        let group = f.group(&r.chat);
        if group.is_some_and(|g| !g.invited.is_empty()) || (friend.is_none() && group.is_none() && r.last.is_none() && r.former.is_empty()) {
            continue;
        }
        if f.former(&r.chat) {
            out.push(chat_row(&r.chat, look::face(&r.title, 0, 44.0, Mark::None), &r.title, (tr("Kein Freund mehr").into(), look::muted()), r.last.as_ref().map_or(0, |m| m.at), r.unread, r.quiet, open(&r.chat), now));
            continue;
        }
        let name = friend.map_or(r.title.as_str(), |x| x.name.as_str());
        let face = match (friend, group) {
            (Some(x), _) => look::face(&x.name, x.colour, 44.0, Mark::Online(x.online)),
            (_, Some(g)) => look::face(&g.name, 0xFF6B7280, 44.0, Mark::Count(super::joined(g))),
            _ => look::face(name, 0, 44.0, Mark::None),
        };
        let doubt = friend.and_then(chat::doubt_of).and_then(|d| words::doubt(d, name, "", en()));
        let line = if let Some(w) = doubt {
            (w.title, look::warn())
        } else if let Some((who, _)) = f.writing(&r.chat) {
            (if group.is_some() { trf("{} schreibt gerade …", &[&who]) } else { tr("schreibt gerade …").into() }, p().accent)
        } else if let Some(m) = &r.last {
            let t = m.line(en());
            match &m.sent {
                Some(s) if m.mine && super::waits(s.stage) => (format!("{} · {t}", super::stage(s)), look::muted()),
                _ if m.mine => (trf("Du: {}", &[&t]), look::muted()),
                _ if group.is_some() => (format!("{}: {t}", m.name), look::muted()),
                _ => (t, if r.unread > 0 { p().text } else { look::muted() }),
            }
        } else if let Some(x) = friend {
            (look::state(x, now), look::muted())
        } else {
            (group.map(|g| trf("{} Personen", &[&super::joined(g)])).unwrap_or_default(), look::muted())
        };
        out.push(chat_row(&r.chat, face, name, (look::cut(&line.0, 160), line.1), r.last.as_ref().map_or(0, |m| m.at), r.unread, r.quiet || friend.is_some_and(|x| x.rules.quiet), open(&r.chat), now));
    }
    for x in o.friends.iter().filter(|x| !o.chats.iter().any(|r| r.chat == x.chat)) {
        let line = chat::doubt_of(x).and_then(|d| words::doubt(d, &x.name, "", en())).map_or_else(|| (look::state(x, now), look::muted()), |w| (w.title, look::warn()));
        out.push(chat_row(&x.chat, look::face(&x.name, x.colour, 44.0, Mark::Online(x.online)), &x.name, line, 0, 0, x.rules.quiet, open(&x.chat), now));
    }
    for g in o.groups.iter().filter(|g| g.invited.is_empty() && !o.chats.iter().any(|r| r.chat == g.chat)) {
        out.push(chat_row(&g.chat, look::face(&g.name, 0xFF6B7280, 44.0, Mark::Count(super::joined(g))), &g.name, (trf("{} Personen", &[&super::joined(g)]), look::muted()), 0, 0, false, open(&g.chat), now));
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn chat_row<'a>(chat: &str, face: Element<'a, Message>, name: &str, line: (String, Color), at: u64, unread: u32, quiet: bool, open: bool, now: u64) -> Element<'a, Message> {
    let mut top = row![].spacing(5).align_y(Alignment::Center);
    if quiet {
        top = top.push(ui::glyph(Glyph::BellOff, look::muted(), 13.0));
    }
    top = top.push(small(look::when(at, now)).size(look::sz(12.0)).font(rows::body_font()).wrapping(Wrapping::None));
    let mut end = column![top].spacing(5).align_x(Alignment::End);
    if unread > 0 {
        end = end.push(look::unread(unread));
    }
    container(person_row(face, name, Some(line), end.into(), Some(fm(F::Show(View::Chat(chat.into())))), open)).id(id(&format!("chat-{chat}"))).into()
}

// --- adding a friend -----------------------------------------------------------------------------------

/// Whole pixels a square of the QR code of `len` bytes may have in `room` px, its white edge
/// (4 squares a side) included.
fn qr_cell(len: usize, room: f32) -> f32 {
    // Bytes that fit into a code of version 1, 2, 3 … (squares a side: 17 + 4 · version), at the
    // error correction mod.rs picks: medium for short codes, low for long ones.
    const MEDIUM: [usize; 13] = [14, 26, 42, 62, 84, 106, 122, 152, 180, 213, 251, 287, 331];
    const LOW: [usize; 24] = [17, 32, 53, 78, 106, 134, 154, 192, 230, 271, 321, 367, 425, 458, 520, 586, 644, 718, 792, 858, 929, 1003, 1091, 1171];
    let fits: &[usize] = if len > 300 { &LOW } else { &MEDIUM };
    let version = fits.iter().position(|n| len <= *n).unwrap_or(fits.len()) + 1;
    (room / (17 + 4 * version + 8) as f32).floor().clamp(2.0, 6.0)
}

fn add<'a>(app: &'a App, again: Option<&'a Friend>, w: f32) -> Element<'a, Message> {
    let f = &app.friends;
    let title = if again.is_some() { tr("Wörter vergleichen") } else { tr("Freund hinzufügen") };
    let mut col = column![look::top(title, true, vec![])].spacing(16);
    if let Some(x) = again {
        col = col.push(look::words(trf("Dafür tauscht ihr noch einmal einen Code: Einer zeigt ihn, der andere scannt ihn. {} bleibt dein Freund, euer Gespräch auch.", &[&x.name])));
    }
    if let Some(c) = &f.read {
        let title = if c.friend { trf("{} ist schon dein Freund.", &[&c.name]) } else if c.pending { tr("Die Anfrage läuft schon.").to_string() } else { trf("{} hinzufügen?", &[&c.name]) };
        let mut q = column![row![look::face(&c.name, 0xFF6B7280, 52.0, Mark::None), strong(title, 17.0).width(Length::Fill)].spacing(14).align_y(Alignment::Center)].spacing(14);
        if !c.friend && !c.pending && f.o.as_ref().is_some_and(|o| o.friends.iter().any(|x| x.name.trim().to_lowercase() == c.name.trim().to_lowercase())) {
            q = q.push(text(tr("Einen Freund mit diesem Namen hast du schon. Das kann jemand anderes sein.")).size(look::sz(13.5)).font(rows::body_font()).color(look::warn()));
        }
        let yes = if c.pending { None } else { Some(btn(if c.friend { tr("Wörter noch einmal vergleichen") } else { tr("Anfragen") }, Kind::Primary, Some(F::Ask))) };
        q = q.push(look::buttons_row(std::iter::once(btn(tr("Abbrechen"), Kind::Quiet, Some(F::NoCode))).chain(yes).collect()));
        return col.push(card(q)).into();
    }
    let name = f.o.as_ref().map(|o| o.me.name.clone()).unwrap_or_default();
    let qr: Element<'a, Message> = match &f.qr {
        // (Beside the page's and the card's padding; no larger than reads well on a big window.)
        Some(q) => crate::settings_ui::qr(q, qr_cell(f.code.as_ref().map_or(0, String::len), (w.min(560.0) - 72.0).min(430.0))),
        None => container(small(tr("Einen Moment …"))).center_x(Length::Fill).padding([80, 0]).into(),
    };
    col = col.push(card(column![container(qr).center_x(Length::Fill), strong(trf("Dein Code · {}", &[&name]), 14.5), small(tr("Für eine Person, 7 Tage gültig.")), btn(tr("Link kopieren"), Kind::Secondary, f.code.is_some().then_some(F::CopyCode))].spacing(8).align_x(Alignment::Center)));
    let field = ui::field(tr("Code oder Link"), &f.enter).id(id("enter")).on_input(|t| fm(F::Enter(t))).on_submit(fm(F::ReadCode));
    let some = !f.enter.trim().is_empty();
    let mut b = vec![btn(if some { tr("Weiter") } else { tr("Einfügen") }, Kind::Secondary, Some(if some { F::ReadCode } else { F::Paste }))];
    if crate::webcam::supported() {
        b.push(ui::btn(tr("Scannen"), Kind::Primary).on_press(Message::Scan(crate::webcam::Msg::Open(crate::webcam::Purpose::Friend))).into());
    }
    col = col.push(card(column![strong(tr("Du hast einen Code bekommen?"), 14.5), field, look::buttons_row(b)].spacing(10)));
    col.push(small(tr("Beide bestätigen. Beide Geräte zeigen dieselben vier Wörter, damit niemand dazwischen sitzt.")).size(look::sz(13.5)).font(rows::body_font())).into()
}

fn four_words<'a>(app: &'a App, person: &'a str) -> Element<'a, Message> {
    let f = &app.friends;
    let r = f.o.as_ref().and_then(|o| o.requests.iter().find(|r| r.person == person));
    let name = r.map(|r| r.name.clone()).or_else(|| f.friend(person).map(|x| x.name.clone())).unwrap_or_default();
    let mut col = column![look::top(tr("Stimmen die Wörter?"), true, vec![])].spacing(16);
    let Some(r) = r.filter(|r| !r.words.is_empty()) else {
        // Someone who asked: their words come once this side says yes to comparing.
        return col.push(card(column![strong(trf("Warte auf {} …", &[&name]), 16.0), look::words(trf("Die Wörter kommen, sobald {} online war.", &[&name]))].spacing(8))).into();
    };
    let one = |i: usize| -> Element<'a, Message> {
        let w = r.words.get(i).map(String::as_str).unwrap_or_default();
        container(row![small(format!("{}", i + 1)).size(look::sz(14.0)).font(rows::body_font()), text(w).size(look::sz(23.0)).font(theme::title_font()).color(p().text).wrapping(Wrapping::None)].spacing(12).align_y(Alignment::Center)).padding([15, 16]).width(Length::Fill).style(|_: &Theme| container::Style { background: Some(p().surface_2.into()), border: Border { radius: theme::s().card.min(14.0).into(), ..Default::default() }, ..Default::default() }).into()
    };
    col = col.push(row![look::face(&name, 0xFF6B7280, 44.0, Mark::None), strong(name.clone(), 18.0)].spacing(12).align_y(Alignment::Center));
    col = col.push(column![row![one(0), one(1)].spacing(10), row![one(2), one(3)].spacing(10)].spacing(10));
    if r.same_name {
        col = col.push(text(tr("Einen Freund mit diesem Namen hast du schon. Das kann jemand anderes sein.")).size(look::sz(13.5)).font(rows::body_font()).color(look::warn()));
    }
    col = col.push(look::words(tr("Lest sie euch vor, am besten am Telefon oder nebeneinander. Nur wenn alle vier gleich sind, sitzt niemand dazwischen.")));
    if r.confirmed {
        return col.push(card(strong(trf("Warte auf {} …", &[&name]), 15.0))).into();
    }
    col = col.push(row![container(btn(tr("Nein, abbrechen"), Kind::Quiet, Some(F::Decline(person.into())))).id(id("words-no")), Space::new().width(Length::Fill), container(btn(tr("Ja, sie stimmen"), Kind::Primary, Some(F::Confirm(person.into())))).id(id("words-yes"))].align_y(Alignment::Center));
    col.push(small(trf("{} erfährt nichts davon, wenn du abbrichst.", &[&name]))).into()
}

// --- a friend ------------------------------------------------------------------------------------------

fn person<'a>(app: &'a App, x: &'a Friend) -> Element<'a, Message> {
    let f = &app.friends;
    let mut col = column![look::top(&trf("Über {}", &[&x.name]), true, vec![])].spacing(18);
    col = col.push(column![look::face(&x.name, x.colour, 84.0, Mark::Online(x.online)), strong(x.name.clone(), 22.0), small(look::state(x, super::now_ms())).size(look::sz(14.0)).font(rows::body_font())].spacing(8).align_x(Alignment::Center).width(Length::Fill));
    if let Some(w) = chat::doubt_of(x).and_then(|d| words::doubt(d, &x.name, "", en())) {
        col = col.push(notice(&w, vec![btn(tr("Wörter vergleichen"), Kind::Primary, Some(F::Show(View::Again(x.person.clone()))))], true));
    }
    if x.newer {
        col = col.push(small(trf("{} hat ein neueres n0te. Manches siehst du erst nach einem Update.", &[&x.name])));
    }
    if !x.blocked {
        let mut cells = Vec::new();
        if let Some(nb) = super::joinable(app, x) {
            cells.push(ui::icon_cell(Glyph::Pen, tr("Mitmachen"), false, false, Some(Message::Open(nb))));
        }
        cells.push(ui::icon_cell(Glyph::Send, tr("Schreiben"), false, false, Some(fm(F::Show(View::Chat(x.chat.clone()))))));
        cells.push(ui::icon_cell(Glyph::Bell, tr("Anstupsen"), false, false, Some(fm(F::Nudge(x.person.clone())))));
        if let Some((m, on)) = super::follow(app, x) {
            cells.push(ui::icon_cell(Glyph::Eye, if on { tr("Nicht mehr folgen") } else { tr("Folgen") }, on, false, Some(m)));
        }
        col = col.push(look::boxed("actions", [6, 4], ui::icon_row(cells), false));
    }
    // What we share.
    let groups: Vec<&Group> = f.o.iter().flat_map(|o| &o.groups).filter(|g| g.invited.is_empty() && !g.out && g.members.iter().any(|m| m.person == x.person)).collect();
    let n = x.shares.len() + groups.len();
    if n > 0 {
        let mut list = column![].spacing(2);
        for s in &x.shares {
            let line = if !s.taken { tr("noch nicht angenommen") } else if s.write { tr("schreibt") } else { tr("liest") };
            let line = if s.open { format!("{line} · {}", tr("gerade offen")) } else { line.to_string() };
            let (person, invite) = (x.person.clone(), s.invite.clone());
            let more = chat::more(move |at| fm(F::Menu(Menu::Share(person.clone(), invite.clone()), at)));
            list = list.push(person_row(ui::glyph(Glyph::Book, p().text, 22.0), &s.title, Some((line, look::muted())), more, app.entries.iter().any(|e| e.id == s.notebook).then(|| Message::Open(s.notebook.clone())), false));
        }
        for g in groups {
            list = list.push(person_row(ui::glyph(Glyph::People, p().text, 22.0), &g.name, Some((trf("{} Personen", &[&super::joined(g)]), look::muted())), Space::new().into(), Some(fm(F::Show(View::Group(g.chat.clone())))), false));
        }
        col = col.push(column![rows::card_title(&trf("Gemeinsam · {}", &[&n])), look::boxed("list", 6, list, false)].spacing(8));
    }
    let line = match x.line.as_str() {
        "wifi" => tr("Gleiches WLAN"),
        "direct" => tr("Direkt"),
        "relay" => tr("Über einen Vermittler"),
        _ => tr("Nicht verbunden"),
    };
    let sure = |s: Sure| Some(fm(F::Sure(Some(s))));
    let mut l: Vec<Element<'a, Message>> = vec![
        rows::item(None, &trf("Was {} darf", &[&x.name]), None, None, rows::next("", Some(fm(F::Show(View::Rules(x.person.clone()))))), false, Some(fm(F::Show(View::Rules(x.person.clone()))))),
        rows::item(None, tr("Verbindung"), None, None, small(line).into(), false, None),
        rows::item(None, tr("Wörter noch einmal vergleichen"), None, None, rows::next("", Some(fm(F::Show(View::Again(x.person.clone()))))), false, Some(fm(F::Show(View::Again(x.person.clone()))))),
    ];
    l.push(if x.blocked { rows::item(None, tr("Blockiert"), None, None, rows::action(tr("Aufheben"), Some(fm(F::Unblock(x.person.clone())))), false, None) } else { rows::item(None, tr("Blockieren"), None, None, rows::next("", sure(Sure::Block(x.person.clone()))), false, sure(Sure::Block(x.person.clone()))) });
    l.push(rows::item(None, tr("Freund entfernen"), None, None, rows::next("", sure(Sure::Remove(x.person.clone()))), false, sure(Sure::Remove(x.person.clone()))));
    col.push(rows::card("", l)).into()
}

/// What `x` may do: the switches, each with core's words.
fn rules<'a>(x: &'a Friend) -> Element<'a, Message> {
    let r = &x.rules;
    let part = |title: String, list: &[(&'static str, bool)]| -> Element<'a, Message> {
        let items = list
            .iter()
            .filter_map(|(k, on)| {
                let w = words::rule(k, en())?;
                let m = fm(F::Rule(x.person.clone(), k, !on));
                Some(container(rows::item(None, &w.title, (!w.text.is_empty()).then_some(w.text.as_str()), None, rows::switch(*on, Some(m.clone())), false, Some(m))).id(id(&format!("rule-{k}"))).into())
            })
            .collect();
        rows::card(&title, items)
    };
    column![
        look::top(&trf("Was {} darf", &[&x.name]), true, vec![]),
        part(trf("Was {} sieht", &[&x.name]), &[("see_online", r.see_online), ("see_open", r.see_open), ("see_where", r.see_where)]),
        part(trf("{} darf ohne Nachfrage", &[&x.name]), &[("send", r.send), ("write", r.write), ("fetch", r.fetch)]),
        part(tr("Bei dir").into(), &[("quiet", r.quiet)]),
    ]
    .spacing(18)
    .into()
}

// --- groups ----------------------------------------------------------------------------------------------

const GROUP: usize = 8;

/// How many more can be ticked: a group is eight people, the own one among them.
pub fn room_left(app: &App) -> usize {
    match &app.friends.view {
        View::Invite(_) => 1,
        _ => GROUP - 1,
    }
}

fn pick<'a>(app: &'a App, out: &[&str]) -> Element<'a, Message> {
    let f = &app.friends;
    let list = f.o.iter().flat_map(|o| &o.friends).filter(|x| !x.blocked && !x.in_doubt && !out.contains(&x.person.as_str()));
    let rows: Vec<Element<'a, Message>> = list.map(|x| container(person_row(look::face(&x.name, x.colour, 40.0, Mark::Online(x.online)), &x.name, None, look::tick(f.ticked.contains(&x.person)), Some(fm(F::Tick(x.person.clone()))), false)).id(id(&format!("tick-{}", x.person))).into()).collect();
    if rows.is_empty() {
        return card(small(tr("Dafür brauchst du erst einen Freund.")));
    }
    look::boxed("list", 6, column(rows).spacing(2), false)
}

fn new_group<'a>(app: &'a App) -> Element<'a, Message> {
    let f = &app.friends;
    let n = f.ticked.len();
    let ok = n > 0 && !f.group_name.trim().is_empty();
    column![
        look::top(tr("Neue Gruppe"), true, vec![]),
        ui::field(tr("Name der Gruppe"), &f.group_name).id(id("group-name")).on_input(|t| fm(F::GroupName(t))),
        pick(app, &[]),
        small(tr("Bis zu acht Personen. Alle sehen, wer dabei ist.")),
        container(btn(&if n == 0 { tr("Einladen").to_string() } else { trf("{} einladen", &[&n]) }, Kind::Primary, ok.then_some(F::MakeGroup))).id(id("make-group")),
    ]
    .spacing(14)
    .into()
}

fn invite<'a>(app: &'a App, g: &'a Group) -> Element<'a, Message> {
    let inside: Vec<&str> = g.members.iter().map(|m| m.person.as_str()).collect();
    let who = app.friends.ticked.iter().next().cloned();
    column![
        look::top(tr("Person einladen"), true, vec![]),
        pick(app, &inside),
        btn(tr("Einladen"), Kind::Primary, who.map(|w| F::AddMember(g.chat.clone(), w))),
    ]
    .spacing(14)
    .into()
}

fn group<'a>(app: &'a App, g: &'a Group) -> Element<'a, Message> {
    let f = &app.friends;
    let me = f.o.as_ref().map(|o| o.me.person.as_str()).unwrap_or_default();
    let leads = g.founder == me && !me.is_empty();
    let founder = g.members.iter().find(|m| m.person == g.founder).map(|m| m.name.as_str()).unwrap_or_default();
    let mut col = column![look::top(&g.name, true, vec![])].spacing(16);
    if let Some(t) = &f.renaming {
        col = col.push(row![ui::field(tr("Name der Gruppe"), t).on_input(|t| fm(F::Rename(Some(t)))).on_submit(fm(F::RenameSave(g.chat.clone()))), btn(&theme::word("done"), Kind::Primary, Some(F::RenameSave(g.chat.clone())))].spacing(8).align_y(Alignment::Center));
    }
    let mut list = column![].spacing(2);
    for m in &g.members {
        list = list.push(member(app, g, m, leads));
        if m.leaving {
            list = list.push(container(small(trf("{} möchte gehen und liest vielleicht noch mit.", &[&m.name])).color(look::warn())).padding(Padding { left: 64.0, bottom: 6.0, ..Padding::ZERO }));
        }
        if m.in_doubt && let Some(w) = words::doubt("group", &m.name, founder, en()) {
            list = list.push(notice(&w, if leads { vec![btn(tr("Wörter vergleichen"), Kind::Primary, Some(F::Show(if m.friend { View::Again(m.person.clone()) } else { View::Add })))] } else { vec![] }, true));
        }
    }
    col = col.push(column![rows::card_title(&trf("{} Personen", &[&super::joined(g)])), look::boxed("list", 6, list, false)].spacing(8));
    let mut l: Vec<Element<'a, Message>> = Vec::new();
    let mut item = |name: &str, m: F| l.push(rows::item(None, name, None, None, rows::next("", Some(fm(m.clone()))), false, Some(fm(m))));
    if g.out {
        item(tr("Gespräch löschen"), F::Sure(Some(Sure::DeleteChat(g.chat.clone()))));
    } else {
        item(tr("Lerngruppe"), F::Show(View::Study(g.chat.clone())));
        if leads {
            if g.members.len() < GROUP {
                item(tr("Person einladen"), F::Show(View::Invite(g.chat.clone())));
            }
            item(&theme::word("rename"), F::Rename(Some(g.name.clone())));
        }
        item(tr("Gruppe verlassen"), F::Sure(Some(Sure::Leave(g.chat.clone()))));
    }
    col.push(rows::card("", l)).push(small(tr("Alle sehen, wer dabei ist."))).into()
}

fn member<'a>(app: &'a App, g: &'a Group, m: &'a Member, leads: bool) -> Element<'a, Message> {
    let mut tags = Vec::new();
    if m.person == g.founder {
        tags.push(tr("leitet"));
    }
    if m.me {
        tags.push(tr("du"));
    }
    if m.leaving {
        tags.push(tr("möchte gehen"));
    }
    if m.waiting {
        tags.push(tr("eingeladen"));
    }
    if tags.is_empty() && m.online {
        tags.push(tr("Online"));
    }
    let out: Element<'a, Message> = if leads && !m.me { button(ui::glyph(Glyph::Close, look::muted(), 16.0)).padding(8).on_press(fm(F::Sure(Some(Sure::RemoveMember(g.chat.clone(), m.person.clone()))))).style(theme::ghost).into() } else { Space::new().into() };
    let open = app.friends.friend(&m.person).map(|x| fm(F::Show(View::Person(x.person.clone()))));
    person_row(look::face(&m.name, m.colour, 40.0, if m.me || m.waiting { Mark::None } else { Mark::Online(m.online) }), &m.name, Some((tags.join(" · "), look::muted())), out, open, false)
}

// --- menus and questions ---------------------------------------------------------------------------------

pub fn menu<'a>(app: &'a App, m: &'a Menu) -> Element<'a, Message> {
    let f = &app.friends;
    match m {
        Menu::New => {
            let mut l = vec![ui::item(Glyph::Person, tr("Freund hinzufügen"), None, fm(F::Show(View::Add)))];
            if f.o.as_ref().is_some_and(|o| !o.friends.is_empty()) {
                l.push(ui::item(Glyph::People, tr("Neue Gruppe"), None, fm(F::Show(View::NewGroup))));
            }
            ui::compact(l)
        }
        Menu::Chat(c) => {
            let mut l = Vec::new();
            if let Some(x) = f.friend_of(c) {
                l.push(ui::item(Glyph::Person, &trf("Über {}", &[&look::cut(&x.name, 18)]), None, fm(F::Show(View::Person(x.person.clone())))));
                if super::beside_shows(app) && !x.blocked {
                    l.push(ui::item(Glyph::Share, tr("Dieses Notizbuch teilen"), None, fm(F::Give(super::give::Msg::Share))));
                }
                let w = words::rule("quiet", en()).map(|w| w.title).unwrap_or_default();
                l.push(ui::switch_item(Some(Glyph::BellOff), &w, x.rules.quiet, fm(F::Rule(x.person.clone(), "quiet", !x.rules.quiet))));
            } else if let Some(g) = f.group(c) {
                if !g.out {
                    l.push(ui::item(Glyph::Timer, tr("Lerngruppe"), None, fm(F::Show(View::Study(c.clone())))));
                }
                l.push(ui::item(Glyph::People, tr("Gruppe"), None, fm(F::Show(View::Group(c.clone())))));
                let quiet = f.o.as_ref().is_some_and(|o| o.chats.iter().any(|r| r.chat == *c && r.quiet));
                l.push(ui::switch_item(Some(Glyph::BellOff), tr("Stumm"), quiet, fm(F::Quiet(c.clone(), !quiet))));
            } else {
                l.push(ui::item_danger(Glyph::Trash, tr("Gespräch löschen"), fm(F::Sure(Some(Sure::DeleteChat(c.clone()))))));
            }
            ui::compact(l)
        }
        Menu::Note(c, m) => chat::note_menu(app, c, m),
        Menu::Sent(c, m) => chat::sent_card(app, c, m),
        Menu::Attach(c) => chat::attach_menu(app, c),
        Menu::Share(person, invite) => {
            let name = f.friend(person).map(|x| x.name.clone()).unwrap_or_default();
            ui::compact(vec![ui::item_danger(Glyph::Close, tr("Nicht mehr teilen"), fm(F::Unshare(invite.clone()))), container(small(trf("{} behält den Stand von jetzt.", &[&name]))).padding([4, 16]).into()])
        }
        Menu::Minutes(c) => study::minutes_menu(c),
        Menu::Task(c, t) => study::task_menu(app, c, t),
    }
}

/// Asked before it is done.
pub fn sure<'a>(app: &'a App, s: &Sure) -> Element<'a, Message> {
    let f = &app.friends;
    let name = |p: &str| f.friend(p).map(|x| x.name.clone()).unwrap_or_default();
    let of = |c: &str, p: &str| f.group(c).and_then(|g| g.members.iter().find(|m| m.person == p)).map(|m| m.name.clone()).unwrap_or_default();
    let (title, text_, yes): (String, String, String) = match s {
        Sure::Block(p) => (trf("{} blockieren?", &[&name(p)]), trf("Solange {} blockiert ist, kommt nichts an und geht nichts hin. Was {} in der Zeit schreibt, kann danach noch kommen. Geteilte Notizbücher werden zurückgenommen. {} erfährt es nicht.", &[&name(p), &name(p), &name(p)]), tr("Blockieren").into()),
        Sure::Remove(p) => (trf("{} entfernen?", &[&name(p)]), tr("Euer Gespräch kann hier bleiben oder gleich mit gelöscht werden.").into(), tr("Nur entfernen").into()),
        Sure::Leave(c) => (trf("„{}“ verlassen?", &[&f.title(c)]), tr("Bis es alle wissen, kann noch etwas an dich gehen. Lesen kannst du das Gespräch weiter.").into(), tr("Verlassen").into()),
        Sure::DeleteChat(_) => (tr("Gespräch löschen?").into(), tr("Es verschwindet auf allen deinen Geräten.").into(), theme::word("delete")),
        Sure::RemoveMember(c, p) => (trf("{} aus der Gruppe nehmen?", &[&of(c, p)]), tr("Was schon angekommen ist, bleibt dort.").into(), tr("Aus der Gruppe nehmen").into()),
        Sure::Device(d) => {
            let w = words::doubt("remove", f.o.iter().flat_map(|o| &o.me.devices).find(|x| &x.id == d).map(|x| x.name.as_str()).unwrap_or_default(), "", en()).unwrap_or(Words { title: tr("Entfernen").into(), text: String::new() });
            (w.title, format!("{}\n\n{}", w.text, tr("Bis ein Freund davon weiß, kann das Gerät bei ihm weiter mitlesen und als du schreiben.")), tr("Entfernen").into())
        }
        Sure::Anew => (tr("Wirklich neu anfangen?").into(), tr("Freunde und Gespräche auf diesem Gerät werden beiseite gelegt. Sie kommen zurück, wenn du dieses Gerät danach neu mit einem anderen deiner Geräte koppelst, sonst nicht.").into(), tr("Neu anfangen").into()),
    };
    // A lost device may have put others on the list: which of those are really there?
    let mut brought = column![].spacing(6);
    if let Sure::Device(d) = s
        && !f.brought.0.is_empty()
    {
        let lost = f.o.iter().flat_map(|o| &o.me.devices).find(|x| &x.id == d);
        let row = |(i, name, at, _): &super::Asked| own_row(i, name, added(*at), f.brought.1.contains(i), Some(F::Keep(i.clone())));
        let (off, on): (Vec<_>, Vec<_>) = f.brought.0.iter().partition(|x| x.3);
        if !on.is_empty() && let Some(w) = words::doubt("brought", lost.map(|x| x.name.as_str()).unwrap_or_default(), "", en()) {
            brought = brought.push(strong(w.title, 15.0)).push(text(w.text).size(look::sz(13.5)).font(rows::body_font()).color(p().text));
            brought = brought.extend(on.into_iter().map(row));
        }
        // Those that are off already, apart: one of them may be the one that was lost.
        if !off.is_empty() && let Some(w) = words::doubt("brought_off", "", "", en()) {
            brought = brought.push(strong(w.title, 15.0)).push(text(w.text).size(look::sz(13.5)).font(rows::body_font()).color(look::warn()));
            brought = brought.extend(off.into_iter().map(row));
        }
        brought = brought.push(Space::new().height(2));
    }
    let mut b = vec![btn(tr("Abbrechen"), Kind::Quiet, Some(F::Sure(None)))];
    if matches!(s, Sure::Remove(_)) {
        b.push(container(btn(tr("Mit Gespräch"), Kind::Secondary, Some(F::Yes(true)))).id(id("with-chat")).into());
    }
    // (Removing a friend keeps the conversation unless one asks for it to go.)
    let all = !matches!(s, Sure::Remove(_));
    let rests = f.held.is_some() && matches!(s, Sure::Device(_));
    b.push(container(btn(&yes, Kind::Primary, (!rests).then_some(F::Yes(all)))).id(id("yes")).into());
    let col = column![theme::heading(&title, 22.0), text(text_).size(look::sz(14.0)).font(rows::body_font()).color(alpha(p().text, 0.9))].spacing(16);
    let col = if matches!(s, Sure::Device(_)) && !f.brought.0.is_empty() {
        // (Many of them: they scroll, the buttons stay.)
        col.push(container(scrollable(brought).style(theme::scroll_dark)).max_height((app.window.height - 340.0).max(160.0)))
    } else { col }.push(look::buttons_row(b));
    ui::dialog(440.0_f32.min(app.window.width - 24.0), col)
}
