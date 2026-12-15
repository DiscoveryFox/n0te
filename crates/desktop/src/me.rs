//! The person's name: what the people you share with see (your guests, the owner of a notebook
//! you joined, your invite links). Own devices keep their device names ("Laptop", "Tablet").
//! Asked once ("Wie heißt du?": the first start with this version, or a new user) and kept in
//! SETTINGS › Tablet/Laptop; the sync service gets it at once (it tells connected devices and
//! guests) and keeps it for its next start. Beside it: this device's own name ("Name dieses
//! Geräts", what the user's other devices call it), kept by the service the same way.

use iced::widget::{Space, column, container, row, text, text_input};
use iced::{Alignment, Element, Length, Task};

use crate::app::{App, Message};
use crate::i18n::tr;
use crate::theme::{self, p};
use crate::ui::{self, Kind};

#[derive(Debug, Default)]
pub struct State {
    /// "Wie heißt du?" is open.
    pub asking: bool,
    /// The name being typed.
    pub field: String,
    /// This device's name being typed.
    pub device: String,
    /// This device's name as the service has it ("" until asked).
    pub device_now: String,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Input(String),
    Save,
    Later,
    /// A name a paired device uses already (suggested when nothing is typed yet).
    Hint(Option<String>),
    DeviceInput(String),
    DeviceSave,
    /// This device's name as the service has it (after the start or a change).
    Device(Option<String>),
}

/// Device names that aren't a person's.
const DEFAULTS: &[&str] = &["", "laptop", "tablet", "ipad", "n0te", "n0te laptop", "n0te tablet"];

pub fn is_default(name: &str) -> bool {
    DEFAULTS.contains(&name.trim().to_lowercase().as_str())
}

/// Where the name goes (true after #34: not into the cloud, which holds device names only).
pub fn privacy() -> &'static str {
    tr("Dein Name geht nur an deine eigenen Geräte und an Leute, mit denen du teilst (auch in Einladungslinks). n0te hat keinen Server.")
}

/// At the start: the service gets the saved name (it may have started before it was set), and
/// the question comes once while there is none.
pub fn start(app: &mut App) -> Task<Message> {
    app.me.field = app.settings.person_name.clone();
    let name = app.settings.person_name.clone();
    let ask = !app.settings.name_asked && is_default(&name);
    app.me.asking = ask;
    let names = Task::perform(
        crate::dialogs::off_thread(move || {
            if !name.is_empty() {
                let _ = crate::live::set_name(&name);
            }
            if ask { crate::live::names().and_then(|(_, person, hint)| Some(person).filter(|p| !is_default(p)).or(hint)) } else { None }
        }),
        |hint| Message::Me(Msg::Hint(hint)),
    );
    let device = Task::perform(crate::dialogs::off_thread(|| crate::live::names().map(|(device, _, _)| device)), |d| Message::Me(Msg::Device(d)));
    Task::batch([names, device])
}

/// A device name as the service keeps it: one line, at most 64 characters.
pub fn clean_device_name(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(64).collect()
}

pub fn update(app: &mut App, m: Msg) -> Task<Message> {
    match m {
        Msg::Input(s) => app.me.field = s,
        Msg::Hint(h) => {
            if let Some(h) = h.filter(|_| app.me.field.trim().is_empty()) {
                app.me.field = h;
            }
        }
        Msg::DeviceInput(s) => app.me.device = s,
        Msg::Device(d) => {
            if let Some(d) = d {
                // What is typed stays; an untouched field follows the service.
                if app.me.device.trim().is_empty() || app.me.device == app.me.device_now {
                    app.me.device = d.clone();
                }
                app.me.device_now = d;
            }
        }
        Msg::DeviceSave => {
            let name = clean_device_name(&app.me.device);
            app.me.device = name.clone();
            if app.persist_settings {
                n0te_platform::diag::log("ui", "Gerätename geändert");
                return Task::perform(
                    crate::dialogs::off_thread(move || {
                        crate::live::set_device_name(&name).ok()?;
                        crate::live::names().map(|(device, _, _)| device)
                    }),
                    |d| Message::Me(Msg::Device(d)),
                );
            }
            app.me.device_now = name;
        }
        Msg::Later => {
            app.me.asking = false;
            app.settings.name_asked = true;
            if app.persist_settings {
                app.settings.save();
            }
        }
        Msg::Save => {
            let name: String = app.me.field.trim().chars().filter(|c| !c.is_control()).take(64).collect();
            app.me.field = name.clone();
            app.me.asking = false;
            app.settings.person_name = name.clone();
            app.settings.name_asked = true;
            if app.persist_settings {
                app.settings.save();
                n0te_platform::diag::log("ui", "Eigener Name geändert");
                return Task::perform(crate::dialogs::off_thread(move || crate::live::set_name(&name)), |_| Message::Me(Msg::Hint(None)));
            }
        }
    }
    Task::none()
}

/// The question, over everything, once.
pub fn question(app: &App) -> Option<Element<'_, Message>> {
    if !app.me.asking || app.show_settings {
        return None;
    }
    let ok = !app.me.field.trim().is_empty();
    let panel = column![
        theme::heading(tr("Wie heißt du?"), 24.0),
        text(tr("Wer mit dir teilt oder von dir eingeladen wird, sieht diesen Namen – so ist klar, wer wer ist. Deine Geräte behalten ihre Gerätenamen.")).size(14).color(p().muted),
        text_input(tr("z. B. Alex"), &app.me.field).on_input(|s| Message::Me(Msg::Input(s))).on_submit_maybe(ok.then_some(Message::Me(Msg::Save))).padding([10, 12]).size(15).style(theme::field),
        text(privacy()).size(12).color(p().muted),
        row![ui::btn(tr("Später"), Kind::Quiet).on_press(Message::Me(Msg::Later)), Space::new().width(Length::Fill), ui::btn(tr("Speichern"), Kind::Primary).on_press_maybe(ok.then_some(Message::Me(Msg::Save)))].align_y(Alignment::Center),
    ]
    .spacing(12);
    let dialog = container(panel).padding(26).width(520).style(theme::panel);
    // Nothing behind it takes the pointer (a click beside it does nothing: "Später" says no).
    Some(iced::widget::stack![ui::scrim_layer(Message::Me(Msg::Hint(None))), ui::centered(dialog)].into())
}

/// SETTINGS › Tablet/Laptop: the name, and where it goes.
pub fn settings_card(app: &App) -> Element<'_, Message> {
    let changed = app.me.field.trim() != app.settings.person_name;
    container(
        column![
            text(tr("Dein Name")).size(14).color(p().text),
            row![
                text_input(tr("z. B. Alex"), &app.me.field).on_input(|s| Message::Me(Msg::Input(s))).on_submit(Message::Me(Msg::Save)).padding([10, 12]).size(14).style(theme::field),
                ui::btn(tr("Speichern"), Kind::Secondary).on_press_maybe(changed.then_some(Message::Me(Msg::Save))),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            text(tr("Leute, mit denen du teilst, sehen ihn; deine eigenen Geräte sehen den Gerätenamen.")).size(12).color(p().muted),
            text(privacy()).size(12).color(p().muted),
            Space::new().height(8),
            device_name(app),
        ]
        .spacing(6),
    )
    .padding([8, 16])
    .into()
}

/// "Name dieses Geräts": what the user's other devices (tablet, iPad, another laptop) call this one.
fn device_name(app: &App) -> Element<'_, Message> {
    let typed = clean_device_name(&app.me.device);
    // Empty: the default name again (the service says which).
    let changed = typed != app.me.device_now && (!typed.is_empty() || !app.me.device_now.is_empty());
    let laptop = crate::mode() == crate::Mode::Laptop;
    column![
        text(tr("Name dieses Geräts")).size(14).color(p().text),
        row![
            text_input(if laptop { tr("z. B. ThinkPad") } else { tr("z. B. Yoga") }, &app.me.device)
                .on_input(|s| Message::Me(Msg::DeviceInput(s)))
                .on_submit_maybe(changed.then_some(Message::Me(Msg::DeviceSave)))
                .padding([10, 12])
                .size(14)
                .style(theme::field),
            ui::btn(tr("Speichern"), Kind::Secondary).on_press_maybe(changed.then_some(Message::Me(Msg::DeviceSave))),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        text(if laptop { tr("So heißt dieser Laptop auf deinen anderen Geräten (Tablet, iPad).") } else { tr("So heißt dieses Gerät auf deinen anderen Geräten.") }).size(12).color(p().muted),
    ]
    .spacing(6)
    .into()
}
