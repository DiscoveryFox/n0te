//! A n0te without friends (core `friends::enabled`): nothing of them in the bars or the settings.
//! (A test program of its own: the switch counts for the whole process.)

use n0te_core::bars::{self, Bars, Button};
use n0te_core::settings_index::{self as idx, Area, on};

#[test]
fn without_friends_nothing_names_them() {
    let shown = |on: u8| {
        let tile = bars::tiles(None, "", on).iter().any(|t| t.kind == "friends");
        let card = idx::cards(Area::Devices, "", on, |_| true).iter().any(|(_, l)| l.iter().any(|e| e.key == "friends"));
        (tile, card, idx::search("Freunde", on, false, |_| true).settings.iter().any(|h| h.entry.key == "friends"))
    };
    assert_eq!(shown(on::ALL), (true, true, true), "they are there otherwise");
    let mut b = Bars::default();
    b.bars[0].buttons.push(Button::new("friends", "friends"));
    let before = serde_json::to_string(&b).unwrap();

    n0te_core::friends::keep_off(true);
    for p in [on::ANDROID, on::LAPTOP, on::TABLET] {
        assert_eq!(shown(p), (false, false, false), "platform {p}");
    }
    assert!(bars::kind("friends").is_none());
    assert_eq!((Area::Devices.name(false), Area::Devices.name(true)), ("Geräte", "Devices"));
    assert!(!idx::HELP.iter().any(|h| h.answer(false).contains("Freunde") || h.answer(true).contains("friends")));
    // A bar that had the button keeps it, for a version with friends; it isn't drawn.
    let read = Bars::parse(&before).unwrap();
    assert!(read.bars[0].holds("friends"));
    assert!(!read.bars[0].rows(|_| true, true, false).iter().flatten().any(|s| format!("{s:?}").contains("\"friends\"")));
    assert_eq!(serde_json::to_string(&read).unwrap(), before);
}
