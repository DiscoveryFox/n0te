//! 1.0 (pkg M): guests and invites in small menus, as on Android (GuestMenus.kt). "Gäste
//! einladen" (Teilen › Gäste einladen, or the guests menu's "Einladen"): everything visible
//! before anything is sent — rights, for whom, how long, safety — then Teilen, Kopieren or
//! QR-Code; the link is made on the first of those. The guests chip's menu: who waits, who is in
//! (a person's own menu: go there, bring here, following, remove), the links (each its own menu:
//! share again, revoke, rights, validity, safety, removed devices let in again), the view's two
//! switches, "Einladen". "Einladung öffnen": what a link says before joining (title, owner,
//! rights, until when), the PIN asked right there.

use iced::widget::{Space, button, canvas, column, container, row, text};
use iced::{Alignment, Color, Element, Length, Padding, Point, Rectangle, Renderer, Size, Task, Theme, mouse};

use crate::app::{App, Message};
use crate::editor::{self, Menu};
use crate::i18n::{tr, trf};
use crate::live;
use crate::theme::{self, p};
use crate::ui::{self, Glyph, Kind};

/// The invite being put together in "Gäste einladen": made on the first Teilen / Kopieren / QR.
#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    pub write: bool,
    pub person: bool,
    /// Days valid (0: no end).
    pub days: u64,
    pub approve: bool,
    pub single: bool,
    pub pin: Option<String>,
    /// The link once made, and its id.
    pub link: Option<String>,
    pub id: Option<String>,
}

impl Default for Draft {
    fn default() -> Self {
        Draft { write: false, person: false, days: 7, approve: false, single: false, pin: None, link: None, id: None }
    }
}

/// What a link says before joining (the service's `invite-info-json`, sync `invite_facts`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Facts {
    pub title: String,
    pub owner: String,
    pub write: bool,
    pub expires: u64,
    pub pin: bool,
    pub approve: bool,
}

/// The smaller menu shown in the share or guests menu's place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sub {
    Invite,
    For,
    Valid,
    Safety,
    Qr,
    /// The links (from "Gäste einladen" when nobody is in).
    Links,
    Link(String),
    LinkValid(String),
    LinkSafety(String),
    LinkQr(String),
    Person(String),
    View,
}

/// What happens once the link is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Then {
    Share,
    Copy,
    Qr,
}

#[derive(Debug, Default)]
pub struct State {
    pub draft: Draft,
    pub sub: Option<Sub>,
    /// This notebook's links (not revoked), newest first; read when a menu opens and after changes.
    pub links: Vec<live::Invite>,
    /// Asked once: a guest to remove, a link to revoke (its device / id).
    pub sure: Option<String>,
    /// The QR code shown: its link and the code.
    pub qr: Option<(String, iced::widget::qr_code::Data)>,
    /// The join dialog: the link it shows and what it says (None: not an invite, or no service).
    pub join: Option<(String, Option<Facts>)>,
    /// The join dialog shows the field (no link, or "Anderen Link einfügen").
    pub join_typing: bool,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Sub(Option<Sub>),
    Write(bool),
    Person(bool),
    Days(u64),
    Approve(bool),
    Single(bool),
    /// The PIN asked or not (a new random one).
    Pin(bool),
    NewPin,
    Make(Then),
    /// Link `id` again: share, copy, its QR code.
    LinkDo(String, Then),
    /// A link's validity: days (0: no end).
    LinkDays(String, u64),
    Sure(Option<String>),
    RemoveGuest(String),
    Revoke(String),
    /// The clipboard when "Einladung" was pressed: a link in it shows at once.
    JoinClip(Option<String>),
    /// "Anderen Link einfügen".
    JoinOther,
}

fn gm(m: Msg) -> Message {
    Message::Guests(m)
}

/// A control of these menus ("invite-share", "invite-for", "link-<id>" …): tests find them by it.
pub fn id(name: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-guests-{name}"))
}

fn named<'a>(el: Element<'a, Message>, name: &str) -> Element<'a, Message> {
    container(el).id(id(name)).into()
}

// --- words ------------------------------------------------------------------------------------

/// "25. Dez." / "Dec 25" in local time.
pub fn day(unix: u64) -> String {
    const DE: [&str; 12] = ["Jan.", "Feb.", "März", "Apr.", "Mai", "Juni", "Juli", "Aug.", "Sept.", "Okt.", "Nov.", "Dez."];
    const EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let t = n0te_platform::local_time(unix);
    let month: usize = t.get(5..7).and_then(|m| m.parse().ok()).unwrap_or(1);
    let d: u32 = t.get(8..10).and_then(|m| m.parse().ok()).unwrap_or(1);
    let m = month.clamp(1, 12) - 1;
    if crate::i18n::lang() == crate::i18n::Lang::En { format!("{} {d}", EN[m]) } else { format!("{d}. {}", DE[m]) }
}

/// "Bis 25. Dez.", "Ohne Ablauf", "Abgelaufen".
pub fn until(expires: u64, now: u64) -> String {
    match expires {
        0 => tr("Ohne Ablauf").into(),
        e if e < now => tr("Abgelaufen").into(),
        e => trf("Bis {}", &[&day(e)]),
    }
}

/// "1 Tag", "7 Tage", "30 Tage", "Unbegrenzt".
pub fn days_label(d: u64) -> String {
    match d {
        0 => tr("Unbegrenzt").into(),
        1 => tr("1 Tag").into(),
        n => trf("{} Tage", &[&n]),
    }
}

/// What "Sicherheit" says at its end: "Aus", "PIN 4821", "Bestätigen", "Ein Gerät", how many.
pub fn safety(approve: bool, single: bool, pin: Option<&str>) -> String {
    let mut on: Vec<String> = Vec::new();
    if approve {
        on.push(tr("Bestätigen").into());
    }
    if single {
        on.push(tr("Ein Gerät").into());
    }
    if let Some(p) = pin {
        on.push(format!("PIN {p}"));
    }
    match (on.len(), pin) {
        (0, _) => tr("Aus").into(),
        (1, _) => on.remove(0),
        (n, Some(p)) => format!("PIN {p} +{}", n - 1),
        (n, None) => trf("{} an", &[&n]),
    }
}

/// The line under a QR code: "Handschrift · nur lesen · 7 Tage".
fn qr_line(title: &str, write: bool, valid: &str) -> String {
    let title = if title.trim().is_empty() { tr("Notizbuch") } else { title };
    format!("{title} · {} · {valid}", if write { tr("mitschreiben") } else { tr("nur lesen") })
}

/// The text sent with a link.
fn share_text(title: &str, link: &str) -> String {
    if title.trim().is_empty() { trf("Einladung zu meinem Notizbuch in n0te: {}", &[&link]) } else { trf("Einladung zu „{}“ in n0te: {}", &[&title, &link]) }
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// A new random 4-digit PIN.
fn new_pin() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(now());
    format!("{}", 1000 + h.finish() % 9000)
}

// --- what happens -----------------------------------------------------------------------------

/// This notebook's links read anew.
pub fn refresh(app: &mut App) {
    // (Tests have no service: what they set stays.)
    if app.offline {
        return;
    }
    let nb = app.notebook_id().unwrap_or_default();
    let mut list: Vec<live::Invite> = live::invites().into_iter().filter(|i| i.notebook == nb && !i.revoked).collect();
    list.reverse();
    app.guest_ui.links = list;
}

/// A share or guests menu opened (or closed): at its first step, nothing asked.
pub fn opened(app: &mut App, menu: Option<Menu>) {
    app.guest_ui.sub = None;
    app.guest_ui.sure = None;
    app.guest_ui.draft = Draft::default();
    if matches!(menu, Some(Menu::Share | Menu::Guests)) {
        refresh(app);
    }
}

/// "Teilen / Gäste einladen" from the palette: the share menu at its button, at "Gäste einladen".
pub fn open_invite(app: &mut App) {
    let w = app.window.width.max(400.0);
    let at = Rectangle::new(Point::new(w - 60.0, 10.0), Size::new(40.0, 40.0));
    app.chrome.menu = Some((Menu::Share, at));
    opened(app, Some(Menu::Share));
    app.guest_ui.sub = Some(Sub::Invite);
}

pub fn update(app: &mut App, m: Msg) -> Task<Message> {
    let d = &mut app.guest_ui.draft;
    // A change after the link was made goes to it too (the service's commands).
    let made = d.id.clone();
    match m {
        Msg::Sub(s) => {
            app.guest_ui.sure = None;
            if let Some(Sub::LinkQr(id)) = &s
                && let Some(i) = app.guest_ui.links.iter().find(|i| &i.id == id)
            {
                app.guest_ui.qr = iced::widget::qr_code::Data::new(i.link.as_bytes()).ok().map(|q| (i.link.clone(), q));
            }
            if matches!(s, Some(Sub::Links) | Some(Sub::Link(_)) | None) {
                refresh(app);
            }
            app.guest_ui.sub = s;
        }
        Msg::Write(w) => {
            d.write = w;
            if let Some(id) = made {
                return app.handle(Message::SetRole(id, w));
            }
        }
        Msg::Person(on) => {
            // Another kind of link: the one made (if any) stays in the links; the next is new.
            if d.person != on {
                d.person = on;
                d.link = None;
                d.id = None;
            }
            app.guest_ui.sub = Some(Sub::Invite);
        }
        Msg::Days(n) => {
            d.days = n;
            app.guest_ui.sub = Some(Sub::Invite);
            if let Some(id) = made {
                return app.handle(Message::SetExpiry(id, n));
            }
        }
        Msg::Approve(on) => {
            d.approve = on;
            if let Some(id) = made {
                let single = d.single && !d.person;
                return app.handle(Message::SetInviteOptions(id, on, single));
            }
        }
        Msg::Single(on) => {
            d.single = on;
            if let Some(id) = made {
                let approve = d.approve;
                return app.handle(Message::SetInviteOptions(id, approve, on));
            }
        }
        Msg::Pin(on) => {
            d.pin = on.then(new_pin);
            if let Some(id) = made {
                let pin = d.pin.clone().unwrap_or_else(|| "off".into());
                set_pin(app, &id, &pin);
            }
        }
        Msg::NewPin => {
            d.pin = Some(new_pin());
            if let Some(id) = made {
                let pin = d.pin.clone().unwrap_or_default();
                set_pin(app, &id, &pin);
            }
        }
        Msg::Make(then) => {
            let Some(link) = make(app) else { return Task::none() };
            return after_made(app, &link, then, None);
        }
        Msg::LinkDo(id, then) => {
            let Some(link) = app.guest_ui.links.iter().find(|i| i.id == id).map(|i| i.link.clone()) else { return Task::none() };
            return after_made(app, &link, then, Some(id));
        }
        Msg::LinkDays(id, n) => {
            app.guest_ui.sub = Some(Sub::Link(id.clone()));
            let task = app.handle(Message::SetExpiry(id, n));
            refresh(app);
            return task;
        }
        Msg::Sure(what) => app.guest_ui.sure = what,
        Msg::RemoveGuest(device) => {
            app.guest_ui.sure = None;
            app.guest_ui.sub = None;
            let name = app.guests.iter().find(|g| g.device == device).map(|g| g.name.clone()).unwrap_or_else(|| tr("Der Gast").into());
            match live::request(&["remove-guest", &device]) {
                Ok(_) => app.say(trf("{} ist entfernt und kommt mit dem Link nicht mehr herein", &[&name])),
                Err(e) => app.say(trf("Entfernen: {}", &[&e])),
            }
            app.refresh_guests();
        }
        Msg::Revoke(id) => {
            app.guest_ui.sure = None;
            app.guest_ui.sub = None;
            match live::request(&["revoke", &id]) {
                Ok(_) => app.say(tr("Widerrufen: der Gast ist getrennt")),
                Err(e) => app.say(trf("Widerrufen: {}", &[&e])),
            }
            refresh(app);
        }
        Msg::JoinClip(text) => {
            if let Some(link) = text.as_deref().and_then(crate::invite_in).or_else(|| text.as_deref().and_then(web_link_in)) {
                app.joining = Some(link);
            }
            join_changed(app);
        }
        Msg::JoinOther => {
            app.joining = Some(String::new());
            app.join_pin = None;
            app.guest_ui.join_typing = true;
            app.guest_ui.join = None;
        }
    }
    Task::none()
}

/// The web form of a link in a text (the service reads both; `invite_in` gives the `n0te://` one).
fn web_link_in(text: &str) -> Option<String> {
    text.split_whitespace().find(|w| w.starts_with("https://discoveryfox.github.io/n0te/j")).map(|w| w.trim_end_matches(['.', ',', ')']).to_string())
}

fn set_pin(app: &mut App, invite: &str, pin: &str) {
    if let Err(e) = live::request(&["set-pin", invite, pin]) {
        app.say(format!("PIN: {e}"));
    }
}

/// The draft's link, made now if it isn't yet (None: the service said no).
fn make(app: &mut App) -> Option<String> {
    let d = app.guest_ui.draft.clone();
    if let Some(l) = d.link {
        return Some(l);
    }
    let nb = app.notebook_id()?;
    let days = d.days.to_string();
    let mut args: Vec<&str> = vec!["invite", nb.as_str()];
    if d.write {
        args.push("--rw");
    }
    if d.person {
        args.push("--person");
    }
    if d.days != 0 {
        args.extend(["--days", days.as_str()]);
    }
    if d.approve {
        args.push("--approve");
    }
    if d.single && !d.person {
        args.push("--single");
    }
    if let Some(p) = &d.pin {
        args.extend(["--pin", p.as_str()]);
    }
    match live::request(&args) {
        Ok(link) => {
            let link = link.trim().to_string();
            refresh(app);
            app.guest_ui.draft.id = app.guest_ui.links.iter().find(|i| i.link == link).map(|i| i.id.clone());
            app.guest_ui.draft.link = Some(link.clone());
            Some(link)
        }
        Err(e) => {
            app.say(trf("Einladen: {}", &[&e]));
            None
        }
    }
}

/// A link made (or one of the links): shared (a mail with it; the sentence is copied too),
/// copied, or shown as a QR code (`link_id`: one of the links, else the draft's).
fn after_made(app: &mut App, link: &str, then: Then, link_id: Option<String>) -> Task<Message> {
    let title = app.pane().map(|o| o.nb.title()).unwrap_or_default();
    match then {
        Then::Share => {
            let text = share_text(&title, link);
            let subject = if title.trim().is_empty() { tr("Einladung zu meinem Notizbuch").to_string() } else { trf("Einladung zu „{}“", &[&title]) };
            if !app.offline {
                let _ = n0te_platform::open_path(&format!("mailto:?subject={}&body={}", percent(&subject), percent(&text)));
            }
            app.chrome.menu = None;
            app.say(tr("Einladung kopiert · auch in einer E-Mail geöffnet"));
            iced::clipboard::write(text)
        }
        Then::Copy => {
            app.say(tr("Link kopiert"));
            iced::clipboard::write(link.to_string())
        }
        Then::Qr => {
            app.guest_ui.qr = iced::widget::qr_code::Data::new(link.as_bytes()).ok().map(|q| (link.to_string(), q));
            app.guest_ui.sub = Some(match link_id {
                Some(id) => Sub::LinkQr(id),
                None => Sub::Qr,
            });
            Task::none()
        }
    }
}

/// Text for a mailto: link.
fn percent(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The join dialog's link changed: what it says, asked of the service (None: not a link, or no service).
pub fn join_changed(app: &mut App) {
    let link = app.joining.clone().unwrap_or_default();
    let looks = crate::invite_in(&link).is_some() || web_link_in(&link).is_some();
    if app.guest_ui.join.as_ref().is_some_and(|(l, _)| *l == link) {
        return;
    }
    let facts = if looks && !app.offline { live::request(&["invite-info-json", link.trim()]).ok().and_then(|j| parse_facts(&j)) } else { None };
    app.guest_ui.join_typing = facts.is_none();
    app.guest_ui.join = Some((link, facts));
}

/// The service's `invite-info-json`.
pub fn parse_facts(json: &str) -> Option<Facts> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    Some(Facts {
        title: v["title"].as_str()?.to_string(),
        owner: v["owner"].as_str().unwrap_or_default().to_string(),
        write: v["write"].as_bool().unwrap_or(false),
        expires: v["expires"].as_u64().unwrap_or(0),
        pin: v["pin"].as_bool().unwrap_or(false),
        approve: v["approve"].as_bool().unwrap_or(false),
    })
}

// --- the menus --------------------------------------------------------------------------------

/// A choice in a small menu: a check when it is the one picked.
fn pick<'a>(title: &str, on: bool, m: Message) -> Element<'a, Message> {
    let mut r = row![Space::new().width(19), text(title.to_string()).size(14).wrapping(text::Wrapping::None).width(Length::Fill)].spacing(14).align_y(Alignment::Center);
    if on {
        r = r.push(ui::glyph(Glyph::Check, p().accent, 16.0));
    }
    button(r).padding([9, 16]).width(Length::Fill).on_press(m).style(ui::item_style(false)).into()
}

/// A quiet explaining line in a smaller menu.
fn note_line<'a>(words: &str) -> Element<'a, Message> {
    container(text(words.to_string()).size(12).color(p().muted)).padding([6, 16]).width(Length::Fill).into()
}

/// The menu "Gäste einladen" (or one of its smaller menus) for the share menu or the guests menu
/// (`back`: where "‹" goes).
pub fn invite_menu<'a>(app: &'a App, back: Message) -> Vec<Element<'a, Message>> {
    let d = &app.guest_ui.draft;
    let mut items: Vec<Element<'a, Message>> = Vec::new();
    let to_main = gm(Msg::Sub(Some(Sub::Invite)));
    match app.guest_ui.sub.as_ref() {
        Some(Sub::For) => {
            items.push(ui::back_item(tr("Für"), to_main));
            items.push(named(pick(tr("Alle mit Link"), !d.person, gm(Msg::Person(false))), "for-all"));
            items.push(named(pick(tr("Eine Person"), d.person, gm(Msg::Person(true))), "for-one"));
            items.push(note_line(tr("Eine Person: wer den Link als Erstes öffnet, mit den eigenen Geräten – sonst niemand.")));
            return items;
        }
        Some(Sub::Valid) => {
            items.push(ui::back_item(tr("Gültig"), to_main));
            for n in [1, 7, 30, 0] {
                items.push(named(pick(&days_label(n), d.days == n, gm(Msg::Days(n))), &format!("valid-{n}")));
            }
            return items;
        }
        Some(Sub::Safety) => {
            items.push(ui::back_item(tr("Sicherheit"), to_main));
            items.extend(safety_rows(d.approve, d.single, d.person, d.pin.as_deref(), gm(Msg::Approve(!d.approve)), gm(Msg::Single(!d.single)), gm(Msg::Pin(d.pin.is_none())), gm(Msg::NewPin)));
            return items;
        }
        Some(Sub::Qr) => {
            items.push(ui::back_item(tr("QR-Code"), to_main));
            let title = app.pane().map(|o| o.nb.title()).unwrap_or_default();
            items.push(qr_card(app, &qr_line(&title, d.write, &days_label(d.days))));
            return items;
        }
        Some(Sub::Links) | Some(Sub::Link(_)) | Some(Sub::LinkValid(_)) | Some(Sub::LinkSafety(_)) | Some(Sub::LinkQr(_)) => {
            return links_menu(app, gm(Msg::Sub(Some(Sub::Invite))));
        }
        _ => {}
    }
    items.push(ui::back_item(tr("Gäste einladen"), back));
    items.push(ui::seg(&[tr("Nur lesen"), tr("Mitschreiben")], usize::from(d.write), |i| gm(Msg::Write(i == 1)), Some(&|i: usize| id(if i == 1 { "invite-write" } else { "invite-read" }))));
    items.push(named(ui::item_more(Glyph::Person, tr("Für"), Some(if d.person { tr("Eine Person") } else { tr("Alle mit Link") }), gm(Msg::Sub(Some(Sub::For)))), "invite-for"));
    items.push(named(ui::item_more(Glyph::Clock, tr("Gültig"), Some(&days_label(d.days)), gm(Msg::Sub(Some(Sub::Valid)))), "invite-valid"));
    items.push(named(ui::item_more(Glyph::Shield, tr("Sicherheit"), Some(&safety(d.approve, d.single && !d.person, d.pin.as_deref())), gm(Msg::Sub(Some(Sub::Safety)))), "invite-safety"));
    items.push(ui::divider());
    items.push(ui::icon_row(vec![
        named(ui::icon_cell(Glyph::Share, &crate::theme::word("share"), false, false, Some(gm(Msg::Make(Then::Share)))), "invite-share"),
        named(ui::icon_cell(Glyph::Copy, &crate::theme::word("copy"), false, false, Some(gm(Msg::Make(Then::Copy)))), "invite-copy"),
        named(ui::icon_cell(Glyph::Qr, tr("QR-Code"), false, false, Some(gm(Msg::Make(Then::Qr)))), "invite-qr"),
    ]));
    if !app.guest_ui.links.is_empty() {
        items.push(ui::divider());
        items.push(named(ui::item_more(Glyph::Link, tr("Bestehende Links"), Some(&app.guest_ui.links.len().to_string()), gm(Msg::Sub(Some(Sub::Links)))), "invite-links"));
    }
    items
}

/// Sicherheit: approve first, one device (not with "Eine Person"), a PIN (shown, a new one).
fn safety_rows<'a>(approve: bool, single: bool, person: bool, pin: Option<&str>, on_approve: Message, on_single: Message, on_pin: Message, on_new: Message) -> Vec<Element<'a, Message>> {
    let mut items = vec![named(ui::switch_item(None, tr("Erst bestätigen"), approve, on_approve), "safety-approve")];
    if !person {
        items.push(named(ui::switch_item(None, tr("Nur ein Gerät"), single, on_single), "safety-single"));
    }
    items.push(named(ui::switch_item(None, tr("PIN verlangen"), pin.is_some(), on_pin), "safety-pin"));
    if let Some(p) = pin {
        let r = row![ui::glyph(Glyph::Reload, theme::alpha(p_text(), 0.85), 19.0), text(tr("Neue PIN")).size(14).width(Length::Fill), text(p.to_string()).size(15).font(theme::MONO).color(p_text())].spacing(14).align_y(Alignment::Center);
        items.push(named(button(r).padding([9, 16]).width(Length::Fill).on_press(on_new).style(ui::item_style(false)).into(), "safety-new-pin"));
        items.push(note_line(tr("Sag die PIN getrennt vom Link.")));
    }
    items
}

fn p_text() -> Color {
    p().text
}

/// The QR code of the link shown (big, on white) and what it is.
fn qr_card<'a>(app: &'a App, line: &str) -> Element<'a, Message> {
    let code: Element<'a, Message> = match &app.guest_ui.qr {
        Some((_, data)) => {
            let qr = iced::widget::qr_code(data).total_size(188.0).style(|_| iced::widget::qr_code::Style { cell: Color::BLACK, background: Color::WHITE });
            container(qr).padding(12).style(|_| container::Style { background: Some(Color::WHITE.into()), border: iced::Border { radius: 12.0.into(), ..Default::default() }, ..Default::default() }).into()
        }
        None => text(tr("Kein Link")).size(13).color(p().muted).into(),
    };
    let words = text(line.to_string()).size(12).color(p().muted).align_x(iced::alignment::Horizontal::Center).width(Length::Fill);
    container(column![code, words].spacing(10).align_x(Alignment::Center)).padding([8, 16]).width(Length::Fill).center_x(Length::Fill).into()
}

/// "Bestehende Links" / a link's own menu (and its smaller menus), in place.
fn links_menu<'a>(app: &'a App, back: Message) -> Vec<Element<'a, Message>> {
    let mut items: Vec<Element<'a, Message>> = Vec::new();
    let find = |id: &str| app.guest_ui.links.iter().find(|i| i.id == id);
    match app.guest_ui.sub.as_ref() {
        Some(Sub::Link(id)) | Some(Sub::LinkValid(id)) | Some(Sub::LinkSafety(id)) | Some(Sub::LinkQr(id)) if find(id).is_some() => {
            let i = find(id).expect("there");
            return link_menu(app, i, back);
        }
        _ => {}
    }
    items.push(ui::back_item(&trf("Links · {}", &[&app.guest_ui.links.len()]), back));
    for i in &app.guest_ui.links {
        items.push(link_row(i));
    }
    if app.guest_ui.links.is_empty() {
        items.push(note_line(tr("Keine Links mehr.")));
    }
    items
}

/// One link: what guests may do, until when, "›".
fn link_row<'a>(i: &live::Invite) -> Element<'a, Message> {
    named(ui::item_more(Glyph::Link, if i.rw { tr("Mitschreiben") } else { tr("Nur lesen") }, Some(&until(i.expires, now())), gm(Msg::Sub(Some(Sub::Link(i.id.clone()))))), &format!("link-{}", i.id))
}

/// A link's own menu: share again, copy, QR, revoke (asks once); rights, validity, safety;
/// removed devices let in again.
fn link_menu<'a>(app: &'a App, i: &'a live::Invite, back: Message) -> Vec<Element<'a, Message>> {
    let mut items: Vec<Element<'a, Message>> = Vec::new();
    let here = gm(Msg::Sub(Some(Sub::Link(i.id.clone()))));
    match app.guest_ui.sub.as_ref() {
        Some(Sub::LinkValid(_)) => {
            items.push(ui::back_item(tr("Gültig"), here));
            for n in [1u64, 7, 30, 0] {
                let on = if n == 0 { i.expires == 0 } else { i.days == Some(n as u32) };
                items.push(named(pick(&days_label(n), on, gm(Msg::LinkDays(i.id.clone(), n))), &format!("link-valid-{n}")));
            }
            return items;
        }
        Some(Sub::LinkSafety(_)) => {
            items.push(ui::back_item(tr("Sicherheit"), here));
            items.extend(safety_rows(
                i.approve,
                i.single,
                i.person,
                i.pin.as_deref(),
                Message::SetInviteOptions(i.id.clone(), !i.approve, i.single),
                Message::SetInviteOptions(i.id.clone(), i.approve, !i.single),
                Message::SetPin(i.id.clone(), i.pin.is_none()),
                Message::SetPin(i.id.clone(), true),
            ));
            return items;
        }
        Some(Sub::LinkQr(_)) => {
            items.push(ui::back_item(tr("QR-Code"), here));
            let title = app.pane().map(|o| o.nb.title()).unwrap_or_default();
            items.push(qr_card(app, &qr_line(&title, i.rw, &until(i.expires, now()))));
            return items;
        }
        _ => {}
    }
    let sure = app.guest_ui.sure.as_deref() == Some(i.id.as_str());
    items.push(ui::back_item(&format!("{} · {}", tr("Link"), if i.rw { tr("mitschreiben") } else { tr("nur lesen") }), back));
    let revoke = if sure { gm(Msg::Revoke(i.id.clone())) } else { gm(Msg::Sure(Some(i.id.clone()))) };
    items.push(ui::icon_row(vec![
        named(ui::icon_cell(Glyph::Share, &crate::theme::word("share"), false, false, Some(gm(Msg::LinkDo(i.id.clone(), Then::Share)))), "link-share"),
        named(ui::icon_cell(Glyph::Copy, &crate::theme::word("copy"), false, false, Some(gm(Msg::LinkDo(i.id.clone(), Then::Copy)))), "link-copy"),
        named(ui::icon_cell(Glyph::Qr, tr("QR-Code"), false, false, Some(gm(Msg::LinkDo(i.id.clone(), Then::Qr)))), "link-qr"),
        named(ui::icon_cell(Glyph::Trash, if sure { tr("Wirklich?") } else { tr("Widerrufen") }, sure, true, Some(revoke)), "link-revoke"),
    ]));
    items.push(ui::divider());
    let rid = i.id.clone();
    items.push(ui::seg(&[tr("Nur lesen"), tr("Mitschreiben")], usize::from(i.rw), move |k| Message::SetRole(rid.clone(), k == 1), Some(&|k: usize| id(if k == 1 { "link-write" } else { "link-read" }))));
    items.push(named(ui::item_more(Glyph::Clock, tr("Gültig"), Some(&until(i.expires, now())), gm(Msg::Sub(Some(Sub::LinkValid(i.id.clone()))))), "link-valid"));
    items.push(named(ui::item_more(Glyph::Shield, tr("Sicherheit"), Some(&safety(i.approve, i.single && !i.person, i.pin.as_deref())), gm(Msg::Sub(Some(Sub::LinkSafety(i.id.clone()))))), "link-safety"));
    if i.person {
        items.push(note_line(tr("Für eine Person")));
    }
    if !i.banned.is_empty() {
        items.push(ui::divider());
        items.push(ui::section(&trf("Entfernt · {}", &[&i.banned.len()])));
        for (device, name) in &i.banned {
            items.push(named(ui::item(Glyph::Person, &crate::library::fit(name, 16), Some(tr("Wieder zulassen")), Message::AllowAgain(i.id.clone(), device.clone())), &format!("allow-{device}")));
        }
    }
    items
}

/// The guests chip's menu: as a guest, the owner (jump, follow, its frame); as the owner, who
/// waits, who is in, the links, everyone follows me, all to me, the view, "Einladen".
pub fn guests_menu<'a>(app: &'a App, o: &'a crate::app::Open) -> Element<'a, Message> {
    let nb = o.id.as_str();
    let cm = |m: editor::Msg| Message::Chrome(m);
    let mut items: Vec<Element<'a, Message>> = Vec::new();
    if let Some(j) = app.joined.iter().find(|j| j.notebook == nb) {
        let name = j.owner_name.clone();
        // (What the old window said: whose guest, what one may do.)
        items.push(ui::section(&trf("Gast bei {} · {}", &[&name, &if j.write { tr("darf mitschreiben") } else { tr("nur lesen") }])));
        items.push(ui::item(Glyph::ArrowRight, &trf("Zu {} springen", &[&name]), None, Message::JumpTo(j.owner.clone())));
        let follows = app.follow_host.is_some();
        // Led by the owner: on, and only the owner ends it.
        if app.led.contains_key(nb) {
            items.push(ui::switch_item(Some(Glyph::Hand), &trf("{} führt", &[&name]), true, cm(editor::Msg::Hover)));
        } else {
            items.push(ui::switch_item(Some(Glyph::Hand), &trf("{} folgen", &[&name]), follows, Message::FollowHost(!follows)));
        }
        items.push(ui::switch_item(Some(Glyph::Page), &trf("Rahmen von {} zeigen", &[&name]), app.settings.guest_frames, Message::GuestFrames(!app.settings.guest_frames)));
        return ui::compact(items);
    }
    let here: Vec<&live::Guest> = app.guests.iter().filter(|g| g.notebook == nb).collect();
    let (all, one) = app.leading.get(nb).cloned().unwrap_or_default();
    let back = gm(Msg::Sub(None));
    match app.guest_ui.sub.as_ref() {
        Some(Sub::Invite | Sub::For | Sub::Valid | Sub::Safety | Sub::Qr) => return ui::compact(invite_menu(app, back)),
        Some(Sub::Links | Sub::Link(_) | Sub::LinkValid(_) | Sub::LinkSafety(_) | Sub::LinkQr(_)) => return ui::compact(links_menu(app, back)),
        Some(Sub::View) => {
            return ui::compact(vec![
                ui::back_item(tr("Ansicht"), back),
                named(ui::switch_item(None, tr("Zeigen, wo Gäste hinschauen"), app.settings.guest_frames, Message::GuestFrames(!app.settings.guest_frames)), "view-frames"),
                named(ui::switch_item(None, tr("Gäste sehen, wo ich hinschaue"), app.settings.share_view, Message::ShareView(!app.settings.share_view)), "view-share"),
            ]);
        }
        Some(Sub::Person(dev)) => {
            if let Some(g) = here.iter().find(|g| &g.device == dev) {
                items.push(ui::back_item(&g.name, back));
                items.push(ui::item(Glyph::ArrowRight, &trf("Zu {} springen", &[&g.name]), None, cm(editor::Msg::Run(Box::new(Message::JumpTo(g.device.clone()))))));
                items.push(container(ui::item(Glyph::Hand, tr("Zu mir holen"), None, cm(editor::Msg::Run(Box::new(Message::Summon(Some(g.device.clone()))))))).id(editor::id("guest-summon")).into());
                let following = app.follow_host.as_deref() == Some(g.device.as_str());
                let led = all || one.contains(&g.device);
                let now = if led { 2 } else if following { 1 } else { 0 };
                let dev = g.device.clone();
                items.push(ui::seg(&[tr("Frei"), tr("Ich folge"), tr("Folgt mir")], now, move |i| cm(editor::Msg::GuestMode(dev.clone(), i)), Some(&|i: usize| editor::id(&format!("guest-mode-{i}")))));
                items.push(ui::divider());
                let sure = app.guest_ui.sure.as_deref() == Some(g.device.as_str());
                let remove = if sure { gm(Msg::RemoveGuest(g.device.clone())) } else { gm(Msg::Sure(Some(g.device.clone()))) };
                items.push(named(ui::item_danger(Glyph::Trash, if sure { tr("Wirklich entfernen?") } else { tr("Entfernen") }, remove), "guest-remove"));
                return ui::compact(items);
            }
        }
        _ => {}
    }
    for g in app.waiting.iter().filter(|g| g.notebook == nb) {
        let end = vec![editor::round_btn(Glyph::Close, false, Message::Admit(g.device.clone(), false)), editor::round_btn(Glyph::Check, true, Message::Admit(g.device.clone(), true))];
        items.push(editor::person_row(&g.name, Some(tr("möchte herein")), None, end));
    }
    if !here.is_empty() {
        items.push(ui::section(&trf("Im Notizbuch · {}", &[&here.len()])));
    }
    for g in &here {
        let note = if g.write { tr("schreibt") } else { tr("liest") };
        let row = editor::person_row(&g.name, Some(note), Some(gm(Msg::Sub(Some(Sub::Person(g.device.clone()))))), vec![ui::glyph(Glyph::Forward, p().muted, 14.0)]);
        items.push(container(row).id(editor::id(&format!("guest-{}", g.device))).into());
    }
    if !app.guest_ui.links.is_empty() {
        if !items.is_empty() {
            items.push(ui::divider());
        }
        items.push(ui::section(&trf("Links · {}", &[&app.guest_ui.links.len()])));
        for i in &app.guest_ui.links {
            items.push(link_row(i));
        }
    }
    if !items.is_empty() {
        items.push(ui::divider());
    }
    if !here.is_empty() {
        items.push(container(ui::switch_item(Some(Glyph::Hand), tr("Alle folgen mir"), all, Message::Lead(None, !all))).id(editor::id("guests-all-follow")).into());
    }
    if here.len() > 1 {
        items.push(ui::item(Glyph::Hand, tr("Alle zu mir holen"), None, cm(editor::Msg::Run(Box::new(Message::Summon(None))))));
    }
    items.push(named(ui::item_more(Glyph::Eye, tr("Ansicht"), None, gm(Msg::Sub(Some(Sub::View)))), "view"));
    items.push(container(ui::item_more(Glyph::Plus, tr("Einladen"), None, gm(Msg::Sub(Some(Sub::Invite))))).id(editor::id("guests-manage")).into());
    ui::compact(items)
}

// --- Einladung öffnen -------------------------------------------------------------------------

/// "Einladung öffnen": a link (from the clipboard, handed over, scanned) as a card — title, from
/// whom, rights, until when — with "Beitreten" (the PIN field when it asks for one); "QR-Code
/// scannen", "Anderen Link einfügen". No link: a field to paste one.
pub fn join_dialog(app: &App) -> Element<'_, Message> {
    let link = app.joining.clone().unwrap_or_default();
    let facts = app.guest_ui.join.as_ref().filter(|(l, _)| *l == link).and_then(|(_, f)| f.clone());
    let close = button(container(ui::glyph(Glyph::Close, p().muted, 18.0)).center(36)).padding(0).width(36).height(36).on_press(Message::CancelJoin).style(ui::item_style(false));
    let head = row![theme::heading(tr("Einladung"), 20.0).width(Length::Fill), close].align_y(Alignment::Center);
    let mut col = column![container(head).padding(Padding { top: 6.0, right: 8.0, bottom: 6.0, left: 16.0 })];
    let scan: Option<Element<'_, Message>> = crate::webcam::supported().then(|| named(ui::item(Glyph::Qr, tr("QR-Code scannen"), None, Message::Scan(crate::webcam::Msg::Open(crate::webcam::Purpose::Join))), "join-scan"));
    match facts.filter(|_| !app.guest_ui.join_typing) {
        Some(f) => {
            let title = if f.title.trim().is_empty() { tr("Notizbuch").to_string() } else { f.title.clone() };
            let from = trf("von {} · {}", &[&if f.owner.is_empty() { tr("jemandem").to_string() } else { f.owner.clone() }, &if f.write { tr("darf mitschreiben") } else { tr("nur lesen") }]);
            let mut valid = match f.expires {
                0 => tr("ohne Ablauf").to_string(),
                e if e < now() => tr("abgelaufen").to_string(),
                e => trf("gültig bis {}", &[&day(e)]),
            };
            if f.approve {
                valid = format!("{valid} · {}", tr("mit Bestätigung"));
            }
            let words = column![
                text(title).size(16).font(theme::SANS_BOLD).color(p().text),
                text(from).size(13).color(theme::alpha(p().text, 0.8)).wrapping(text::Wrapping::None),
                text(valid).size(12).color(p().muted).wrapping(text::Wrapping::None),
            ]
            .spacing(2)
            .width(Length::Fill);
            let card = container(row![canvas(Thumb).width(56).height(56), words].spacing(14).align_y(Alignment::Center)).padding(10).width(Length::Fill).style(theme::group);
            col = col.push(container(container(card).id(id("join-card"))).padding([4, 14]));
            // The PIN: when the link says so, or when the owner asked for one since.
            let wants_pin = f.pin || app.join_pin.is_some();
            let pin = app.join_pin.clone().unwrap_or_default();
            if wants_pin {
                let wrong = app.status.as_deref() == Some(tr("Die PIN stimmt nicht"));
                let field = crate::widgets::on_escape(ui::field(tr("z. B. 4821"), &pin).font(theme::MONO).on_input(Message::JoinPin).on_submit(Message::Join).id(id("join-pin")), Message::CancelJoin);
                let said = if wrong { tr("Die PIN stimmt nicht. Frag nochmal nach.") } else { tr("PIN · wer dich eingeladen hat, sagt sie dir") };
                col = col.push(container(column![theme::caption(said).color(if wrong { p().accent } else { p().muted }), field].spacing(6)).padding([6, 14]));
            }
            let ok = !wants_pin || pin.trim().len() >= 4;
            let go = ui::btn(tr("Beitreten"), Kind::Primary).on_press_maybe(ok.then_some(Message::Join));
            col = col.push(container(row![Space::new().width(Length::Fill), container(go).id(id("join-go"))]).padding([8, 14]));
            col = col.push(ui::divider());
            if let Some(s) = scan {
                col = col.push(s);
            }
            col = col.push(named(ui::item(Glyph::Paste, tr("Anderen Link einfügen"), None, gm(Msg::JoinOther)), "join-other"));
        }
        None => {
            let field = crate::widgets::on_escape(ui::field(tr("Link einfügen"), &link).font(if link.is_empty() { theme::SANS } else { theme::MONO }).on_input(Message::JoinLink).on_submit(Message::Join).id(id("join-field")), Message::CancelJoin);
            col = col.push(container(field).padding([4, 14]));
            if !link.trim().is_empty() && crate::invite_in(&link).is_none() && web_link_in(&link).is_none() {
                col = col.push(note_line(tr("Das ist kein n0te-Einladungslink.")));
            } else if !link.trim().is_empty() {
                // A link whose facts the service didn't give (an older one): joining still works.
                col = col.push(container(row![Space::new().width(Length::Fill), ui::btn(tr("Beitreten"), Kind::Primary).on_press(Message::Join)]).padding([8, 14]));
            }
            if let Some(s) = scan {
                col = col.push(s);
            }
        }
    }
    container(col.spacing(2)).padding([6, 0]).width(380).style(theme::panel).into()
}

/// The join card's picture: a sheet of squared paper with a line written on it.
struct Thumb;

impl canvas::Program<Message> for Thumb {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut f = canvas::Frame::new(renderer, bounds.size());
        let w = bounds.width;
        f.fill(&canvas::Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 8.0.into()), p().paper);
        let grid = Color::from_rgb8(0xCB, 0xD2, 0xDD);
        let step = w / 8.0;
        for i in 1..8 {
            let x = i as f32 * step;
            f.stroke(&canvas::Path::line(Point::new(x, 0.0), Point::new(x, w)), canvas::Stroke::default().with_color(grid).with_width(1.0));
            f.stroke(&canvas::Path::line(Point::new(0.0, x), Point::new(w, x)), canvas::Stroke::default().with_color(grid).with_width(1.0));
        }
        let ink = Color::from_rgb8(0x1E, 0x5B, 0xD8);
        let wave = canvas::Path::new(|b| {
            b.move_to(Point::new(w * 0.12, w * 0.42));
            b.bezier_curve_to(Point::new(w * 0.25, w * 0.30), Point::new(w * 0.32, w * 0.52), Point::new(w * 0.45, w * 0.40));
            b.bezier_curve_to(Point::new(w * 0.56, w * 0.30), Point::new(w * 0.62, w * 0.48), Point::new(w * 0.74, w * 0.38));
        });
        f.stroke(&wave, canvas::Stroke::default().with_color(ink).with_width(w * 0.035).with_line_cap(canvas::LineCap::Round));
        f.fill(&canvas::Path::circle(Point::new(w * 0.82, w * 0.36), w * 0.07), Color { a: 0.35, ..ink });
        f.stroke(&canvas::Path::line(Point::new(w * 0.14, w * 0.66), Point::new(w * 0.62, w * 0.66)), canvas::Stroke::default().with_color(Color { a: 0.6, ..ink }).with_width(w * 0.03));
        f.stroke(&canvas::Path::rounded_rectangle(Point::new(0.5, 0.5), Size::new(w - 1.0, bounds.height - 1.0), 8.0.into()), canvas::Stroke::default().with_color(p().border).with_width(1.0));
        vec![f.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_of_the_invite_menus() {
        assert_eq!(safety(false, false, None), "Aus");
        assert_eq!(safety(false, false, Some("4821")), "PIN 4821");
        assert_eq!(safety(true, false, None), "Bestätigen");
        assert_eq!(safety(true, true, None), "2 an");
        assert_eq!(safety(true, false, Some("4821")), "PIN 4821 +1");
        assert_eq!(days_label(0), "Unbegrenzt");
        assert_eq!(days_label(1), "1 Tag");
        assert_eq!(days_label(30), "30 Tage");
        assert_eq!(until(0, 10), "Ohne Ablauf");
        assert_eq!(until(5, 10), "Abgelaufen");
        assert!(until(1_766_620_800, 10).starts_with("Bis 2"), "{}", until(1_766_620_800, 10));
        assert_eq!(qr_line("Handschrift", false, "7 Tage"), "Handschrift · nur lesen · 7 Tage");
        assert_eq!(percent("a b&c"), "a%20b%26c");
        let f = parse_facts(r#"{"title":"Handschrift","owner":"Max","write":false,"expires":1766620800,"pin":true,"approve":false,"person":false}"#).unwrap();
        assert_eq!(f, Facts { title: "Handschrift".into(), owner: "Max".into(), write: false, expires: 1_766_620_800, pin: true, approve: false });
        assert_eq!(parse_facts("kein json"), None);
        assert_eq!(web_link_in("schau https://discoveryfox.github.io/n0te/j#ABC."), Some("https://discoveryfox.github.io/n0te/j#ABC".into()));
    }
}
