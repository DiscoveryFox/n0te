//! n0te Laptop without friends (core `friends::enabled`): no way in anywhere, nothing asked of the
//! service, although it has friends. (A test program of its own: the switch counts for the process.)

mod friends_world;
#[allow(dead_code)]
mod harness;

use friends_world::*;
use iced::Size;
use n0te_core::friends::News;
use n0te_desktop::app::Message;
use n0te_desktop::settings_ui::{Msg as Settings, Section};
use n0te_desktop::shelf;

#[test]
fn without_friends_nothing_of_them_shows() {
    let _t = turn();
    n0te_core::friends::keep_off(true);
    let (mut h, id) = start("off", Size::new(1360.0, 860.0));
    people(&id);
    with(|w| w.asked.clear());
    news(&mut h, News::Changed);
    news(&mut h, News::Message { chat: "c-lea".into(), id: "m1".into(), person: "lea".into(), name: "Lea".into(), title: String::new(), text: "Hallo".into(), quiet: false, ask: false, notebook: String::new(), sheet: String::new() });
    assert!(h.bounds_of(shelf::side_id("friends")).is_none(), "no row in the library");
    shot(&mut h, "off-library");
    // Links, the bar's button, a step.
    h.message(Message::HandedOver(LINK.into()));
    settle(&mut h);
    assert_eq!(h.app.status.as_deref(), Some("Freunde sind in dieser Version noch nicht dabei"));
    assert!(h.app.friends.waiting_code.is_none());
    let _ = n0te_desktop::friends::toggle(&mut h.app);
    let _ = n0te_desktop::friends::open_page(&mut h.app);
    settle(&mut h);
    assert!(h.bounds_of(shelf::side_id("friends")).is_none());
    assert_not(&mut h, &["Lea", "Freund hinzufügen", "Freunde"]);
    assert!(!n0te_desktop::bar::has("friends"));
    // The settings: no lamp, no card.
    h.message(Message::ShowSettings(true));
    settle(&mut h);
    assert_not(&mut h, &["Freunde online", "Geräte & Freunde"]);
    shot(&mut h, "off-settings");
    h.message(Message::SettingsUi(Settings::Section(Section::Devices)));
    settle(&mut h);
    assert_not(&mut h, &["Freunde", "Einstellungen für Freunde", "Geräte & Freunde"]);
    assert!(h.bounds_of(n0te_desktop::friends::id("settings-row")).is_none());
    h.message(Message::ShowSettings(false));
    // The notebook: nothing to send or share to them.
    h.message(Message::Open(id));
    h.message(Message::Chrome(n0te_desktop::editor::Msg::Open(n0te_desktop::editor::Menu::Share, iced::Rectangle::new(iced::Point::new(1200.0, 20.0), Size::new(40.0, 40.0)))));
    settle(&mut h);
    assert_shows(&mut h, &["Gäste einladen"]);
    assert_not(&mut h, &["Mit Freunden teilen"]);
    assert_eq!(with(|w| w.asked.clone()), Vec::<Vec<String>>::new(), "the service wasn't asked for friends");
}
