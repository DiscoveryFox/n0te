//! Einstellungen › Geräte & Freunde, the card "Freunde" (board r6/Post5): core's switches with
//! what each really does at the right, who one is to friends, the ways things go, the backup,
//! how safe it is. Without a profile only the one row that leads to the friends' page.

use iced::widget::{Space, column, container, row, text_input};
use iced::{Alignment, Element, Length, Task};
use n0te_core::friends::{self as words, Overview, SWITCHES};

use super::look::{self, Mark, btn};
use super::{Msg as F, Sub, Sure, call, fm, id, page};
use crate::app::{App, Message};
use crate::friends_api as api;
use crate::i18n::{tr, trf};
use crate::rows;
use crate::settings_map::en;
use crate::theme::{self, p};
use crate::ui::{self, Glyph, Kind};

#[derive(Debug, Clone)]
pub enum Msg {
    Switch(&'static str, bool),
    /// What a row is about, at the right (or under it).
    Why(&'static str),
    Open(Option<Sub>),
    Relays(Option<String>),
    RelaysSave,
    /// The round button in the notebook (this device's own setting).
    Chip(bool),
}

/// (The settings' own lettering, which a design may set in another face.)
fn small<'a>(t: impl Into<String>) -> iced::widget::Text<'a> {
    rows::words(t.into(), 12.5).color(p().muted)
}

fn strong<'a>(t: impl Into<String>, size: f32) -> iced::widget::Text<'a> {
    rows::strong(t.into(), size).color(p().text)
}

fn sm(m: Msg) -> Message {
    fm(F::Settings(m))
}

pub fn update(app: &mut App, m: Msg) -> Task<Message> {
    match m {
        Msg::Switch(k, on) => {
            app.friends.why = Some(k);
            clear_side(app);
            // At once on screen; the engine says what it really is.
            if let Some(o) = &mut app.friends.o {
                set(&mut o.settings, k, on);
            }
            return call(app, move || api::set(k, on), |()| F::Done);
        }
        Msg::Why(k) => {
            app.friends.why = if app.friends.why == Some(k) { None } else { Some(k) };
            clear_side(app);
        }
        Msg::Open(s) => {
            app.friends.sub = s;
            app.friends.why = None;
            app.friends.relays_text = None;
            (app.friends.name, app.friends.colour) = (None, None);
        }
        Msg::Chip(on) => {
            app.settings.friends_chip = on;
            if app.persist_settings {
                app.settings.save();
            }
        }
        Msg::Relays(t) => app.friends.relays_text = t,
        Msg::RelaysSave => {
            let list: Vec<String> = app.friends.relays_text.take().unwrap_or_default().split([' ', ',', ';', '\n']).map(str::trim).filter(|t| !t.is_empty()).map(str::to_string).collect();
            return call(app, move || api::set_relays(&list), |()| F::Say(tr("Gespeichert").into()));
        }
    }
    Task::none()
}

/// The right side is for the explanation now.
fn clear_side(app: &mut App) {
    let pg = &mut app.settings_page;
    (pg.picked, pg.pairing, pg.device) = (None, false, None);
}

fn get(s: &words::Settings, k: &str) -> bool {
    match k {
        "on" => s.on,
        "online" => s.online,
        "read_marks" => s.read_marks,
        "relays" => s.relays,
        "drive" => s.drive,
        "carriers" => s.carriers,
        "carry" => s.carry,
        _ => s.instant,
    }
}

fn set(s: &mut words::Settings, k: &str, on: bool) {
    match k {
        "on" => s.on = on,
        "online" => s.online = on,
        "read_marks" => s.read_marks = on,
        "relays" => s.relays = on,
        "drive" => s.drive = on,
        "carriers" => s.carriers = on,
        "carry" => s.carry = on,
        _ => s.instant = on,
    }
}

/// The start page's light: (value, whether it is good; None: off).
pub fn light(app: &App) -> (String, Option<bool>) {
    let Some(o) = app.friends.o.as_ref().filter(|o| o.ready && !o.friends.is_empty()) else { return (tr("Noch keine").into(), None) };
    if !o.settings.on {
        return (tr("Aus").into(), None);
    }
    let doubt = o.friends.iter().any(|f| super::chat::doubt_of(f).is_some()) || !o.trouble.is_empty() || o.removed_here || !o.unclear.is_empty() || !o.paused.is_empty() || !o.removed.is_empty();
    let n = o.friends.iter().filter(|f| f.online).count();
    let words = if n == 0 { tr("Niemand").to_string() } else { trf("{} von {}", &[&n, &o.friends.len()]) };
    (words, if doubt { Some(false) } else { (n > 0).then_some(true) })
}

/// Friends who still trust a device that was taken off.
fn unheard(o: &Overview) -> Vec<&str> {
    o.friends.iter().filter(|f| !f.heard && !f.blocked).map(|f| f.name.as_str()).collect()
}

/// A row that goes somewhere or explains itself.
fn go<'a>(name: &str, sub: Option<&str>, value: &str, m: Message) -> Element<'a, Message> {
    rows::item(None, name, sub, None, rows::next(value, Some(m.clone())), false, Some(m))
}

/// Questions and notices about the own devices, on top of the settings' page for them.
pub fn own<'a>(app: &'a App) -> Vec<Element<'a, Message>> {
    app.friends.o.as_ref().map(|o| page::own(app, o)).unwrap_or_default()
}

pub fn cards<'a>(app: &'a App) -> Vec<Element<'a, Message>> {
    let f = &app.friends;
    let friends = theme::word("friends");
    let Some(o) = f.o.as_ref().filter(|o| o.ready) else {
        let mut v = vec![rows::card(&friends, vec![container(go(&friends, None, tr("Noch keine"), fm(F::Page))).id(id("settings-row")).into()])];
        if let Some(t) = f.o.as_ref().and_then(|o| page::trouble(app, o)) {
            v.push(t);
        }
        return v;
    };
    match f.sub {
        Some(Sub::Me) => return me(app, o),
        Some(Sub::Relays) => return relays(app, o),
        Some(Sub::Safe) => return safe(),
        None => {}
    }
    let mut v = Vec::new();
    v.extend(page::trouble(app, o));
    v.extend(page::twin(app, o));
    let n = o.friends.len();
    let mut l = vec![container(go(&friends, None, &if n == 0 { tr("Noch keine").to_string() } else { n.to_string() }, fm(F::Page))).id(id("settings-row")).into()];
    let missing = unheard(o);
    let me_line = if missing.is_empty() { o.me.name.clone() } else if missing.len() == 1 { trf("{} weiß es noch nicht", &[&missing[0]]) } else { trf("{} wissen es noch nicht", &[&missing.len()]) };
    l.push(go(tr("Du bei Freunden"), None, &me_line, sm(Msg::Open(Some(Sub::Me)))));
    v.push(rows::card(&friends, l));
    let mut l: Vec<Element<'a, Message>> = Vec::new();
    for k in SWITCHES.into_iter().filter(|k| *k != "instant") {
        let Some(w) = words::switch(k, en()) else { continue };
        let on = get(&o.settings, k);
        // (The row above is already "Freunde".)
        let title = if k == "on" { tr("Freunde eingeschaltet") } else { w.title.as_str() };
        // (Off as a whole: the rest waits, but can still be read about.)
        let live = k == "on" || o.settings.on;
        l.push(container(rows::item(None, title, None, None, rows::switch(on, live.then(|| sm(Msg::Switch(k, !on)))), f.why == Some(k), Some(sm(Msg::Why(k))))).id(id(&format!("switch-{k}"))).into());
        if f.why == Some(k) && !beside(app) {
            l.push(container(small(w.text).size(13.5)).padding([4, 18]).into());
        }
    }
    let chip = app.settings.friends_chip;
    l.push(container(rows::item(None, tr("Freunde im Notizbuch zeigen"), None, None, rows::switch(chip, Some(sm(Msg::Chip(!chip)))), false, Some(sm(Msg::Chip(!chip))))).id(id("switch-chip")).into());
    v.push(rows::card(tr("Einstellungen für Freunde"), l));
    v.push(rows::card(tr("Wege"), ways(o)));
    v.push(rows::card("", vec![go(tr("Wie sicher ist das?"), None, "", sm(Msg::Open(Some(Sub::Safe))))]));
    v
}

/// Whether the explanation has the settings' right column.
fn beside(app: &App) -> bool {
    crate::settings_ui::three_columns(app)
}

/// The right column: what the switch picked really does.
pub fn why<'a>(app: &'a App) -> Option<Element<'a, Message>> {
    let k = app.friends.why.filter(|_| app.friends.ready() && app.friends.sub.is_none())?;
    let w = words::switch(k, en())?;
    Some(column![ui::glyph(Glyph::People, p().accent, 34.0), strong(w.title, 19.0), rows::words(w.text, 14.5).line_height(iced::widget::text::LineHeight::Absolute(21.0.into())).color(p().text)].spacing(12).into())
}

/// Where things can go right now, a line each.
fn ways<'a>(o: &'a Overview) -> Vec<Element<'a, Message>> {
    let w = &o.ways;
    let now = super::now_ms();
    let good = w.relays.iter().filter(|r| matches!(r.state.as_str(), "good" | "line")).count();
    let mut l: Vec<Element<'a, Message>> = vec![go("Relays", None, &if o.settings.relays { trf("{} erreichbar", &[&good]) } else { tr("Aus").to_string() }, sm(Msg::Open(Some(Sub::Relays))))];
    let plain = |name: &str, line: String| rows::item(None, name, Some(&line), None, Space::new().into(), false, None);
    let drive = if !w.drive_linked {
        tr("Google-Konto unter Cloud verbinden").to_string()
    } else if w.drive_rests > now {
        trf("Drive ist voll oder erlaubt keine Links. Nächster Versuch: {}.", &[&look::clock(w.drive_rests)])
    } else {
        trf("{} Päckchen, {}", &[&w.drive_things, &look::bytes(w.drive_bytes)])
    };
    let to_cloud = (!w.drive_linked).then_some(Message::SettingsUi(crate::settings_ui::Msg::Section(crate::settings_ui::Section::Cloud)));
    l.push(match to_cloud {
        Some(m) => go("Google Drive", Some(&drive), "", m),
        None => plain("Google Drive", drive),
    });
    if w.carrying > 0 {
        l.push(plain(tr("Für Freunde unterwegs"), trf("Trägt gerade {} Päckchen für Freunde", &[&w.carrying])));
    }
    if o.waiting > 0 {
        l.push(plain(tr("Noch nicht angekommen"), trf("{} von deinen Nachrichten", &[&o.waiting])));
    }
    if w.clock_off != 0 {
        l.push(plain(tr("Uhr"), tr("Die Uhr dieses Geräts geht falsch. Nachrichten kommen vielleicht verspätet.").into()));
    }
    l
}

fn back<'a>(title: &str) -> Element<'a, Message> {
    row![look::round(Glyph::Back, Some(sm(Msg::Open(None))), false), rows::strong(title.to_string(), 17.0)].spacing(8).align_y(Alignment::Center).into()
}

/// Name and colour, the own devices, who hasn't heard yet of one that was taken off.
fn me<'a>(app: &'a App, o: &'a Overview) -> Vec<Element<'a, Message>> {
    let f = &app.friends;
    let (name, colour) = page::profile(app);
    let changed = !name.trim().is_empty() && (name.trim() != o.me.name || colour != o.me.colour);
    let mut v = vec![back(tr("Du bei Freunden")), look::card(column![page::profile_fields(app), look::buttons_row(vec![btn(tr("Speichern"), Kind::Primary, (changed && !f.busy).then_some(F::Start))])].spacing(12))];
    let mut l: Vec<Element<'a, Message>> = Vec::new();
    for d in &o.me.devices {
        let line = if d.this { tr("Dieses Gerät") } else if d.online { tr("Online") } else { tr("Nicht verbunden") };
        let out: Element<'a, Message> = if d.this { Space::new().into() } else { rows::action_danger(tr("Entfernen"), Some(fm(F::Sure(Some(Sure::Device(d.id.clone())))))) };
        let line = if d.this || d.heard { line.to_string() } else { format!("{line} · {}", tr("Kennt deine Geräteliste noch nicht")) };
        l.push(rows::item(None, &d.name, Some(&line), None, out, false, None));
    }
    v.push(rows::card(tr("Deine Geräte bei Freunden"), l));
    v.push(small(tr("Entferne ein verlorenes Gerät jetzt gleich, an jedem deiner anderen Geräte. Es kann weiter mitlesen, bis deine Freunde davon wissen.")).size(13.5).into());
    // After something was taken off: who still believes that device, and what that means.
    if !unheard(o).is_empty() {
        let mut c = column![strong(tr("Wer weiß von der Entfernung?"), 15.0), rows::words(tr("Bis ein Freund davon weiß, kann das Gerät bei ihm weiter mitlesen und als du schreiben."), 13.5).color(look::warn())].spacing(6);
        let mut all: Vec<&words::Friend> = o.friends.iter().filter(|x| !x.blocked).collect();
        all.sort_by_key(|x| x.heard);
        for x in all {
            let Some(w) = words::doubt(if x.heard { "heard" } else { "unheard" }, &x.name, "", en()) else { continue };
            c = c.push(row![look::face(&x.name, x.colour, 28.0, Mark::None), rows::words(x.name.clone(), 14.0).color(p().text).width(Length::Fill), rows::words(w.title, 13.0).color(if x.heard { p().muted } else { look::warn() })].spacing(10).align_y(Alignment::Center));
        }
        v.push(container(c).padding(16).width(Length::Fill).style(look::alert_style).id(id("unheard")).into());
    }
    v
}

fn relays<'a>(app: &'a App, o: &'a Overview) -> Vec<Element<'a, Message>> {
    let mut l: Vec<Element<'a, Message>> = Vec::new();
    for r in &o.ways.relays {
        let state = match r.state.as_str() {
            "line" => tr("verbunden").to_string(),
            "good" => tr("erreichbar").into(),
            "rests" => trf("antwortet nicht, neuer Versuch um {}", &[&look::clock(r.until)]),
            "reads" => tr("nimmt nichts an").into(),
            _ => tr("noch nicht benutzt").into(),
        };
        l.push(rows::item(None, r.name.trim_start_matches("wss://").trim_end_matches('/'), Some(&state), None, if r.own { small(tr("eigenes")).into() } else { Space::new().into() }, false, None));
    }
    let now = app.friends.relays_text.clone().unwrap_or_else(|| o.settings.relay_list.join(", "));
    let changed = app.friends.relays_text.is_some();
    let field = text_input("wss://…", &now).on_input(|t| sm(Msg::Relays(Some(t)))).on_submit(sm(Msg::RelaysSave)).padding([10, 12]).size(14).style(theme::field);
    vec![
        back("Relays"),
        rows::card("", l),
        look::card(column![strong(tr("Eigene Relays"), 14.5), field, small(tr("Mehrere mit Komma. Leer: n0te wählt.")), look::buttons_row(vec![btn(tr("Speichern"), Kind::Primary, changed.then_some(F::Settings(Msg::RelaysSave)))])].spacing(9)),
    ]
}

/// "Wie sicher ist das?"
fn safe<'a>() -> Vec<Element<'a, Message>> {
    let parts = [
        (tr("Lesen könnt es nur ihr"), tr("Alles ist verschlüsselt, bevor es dein Gerät verlässt. Relays, Google und Freunde, die etwas weitertragen, sehen nicht, was drin steht.")),
        (tr("Was andere trotzdem merken"), tr("Relays sehen Internetadresse, Zeit und Größe und können dich über Wochen wiedererkennen, aber nicht, wer du bist. Wer etwas weiterträgt, weiß, von wem es kommt und für wen es ist.")),
        (tr("Verlorenes Gerät"), tr("Wer es hat, kann mitlesen und als du schreiben, bis deine Freunde von der Entfernung wissen. Nimm es deshalb sofort von der Liste.")),
        (tr("Auf diesem Gerät"), tr("Gespräche und Schlüssel liegen hier unverschlüsselt. Es schützen sie nur die Rechte deines Benutzerkontos.")),
        (tr("Alte Nachrichten"), tr("Fällt ein Gerät in fremde Hände, lassen sich damit auch früher abgefangene Nachrichten öffnen.")),
    ];
    let mut v = vec![back(tr("Wie sicher ist das?"))];
    v.extend(parts.map(|(t, l)| look::card(column![strong(t, 15.0), rows::words(l, 14.0).color(p().text)].spacing(6))));
    v
}
