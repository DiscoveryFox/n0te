//! SETTINGS › Cloud & Backup and the test mode, headless: the screens from a status snapshot
//! (the service is never reached: this test points the app at an empty runtime folder), in
//! German and English, with the recovery code, a locked account, the backups and a restore that
//! asks first.

#[path = "harness/mod.rs"]
mod harness;

use harness::Harness;
use iced::Size;
use n0te_core::store::Library;
use n0te_desktop::app::Message;
use n0te_desktop::cloud_ui::{Confirm, Msg as Cloud};
use n0te_desktop::i18n::{self, Lang};
use n0te_desktop::settings_ui::{Msg, Section};
use n0te_desktop::{App, demo, theme};
use serde_json::json;

fn shows(h: &mut Harness, label: &str) -> bool {
    [label.to_string(), theme::cased(label), label.to_uppercase(), label.to_lowercase()].iter().any(|l| h.find(l.as_str()).is_some())
}

fn status(state: &str, unconfirmed: bool) -> serde_json::Value {
    json!({
        "accounts": [{
            "id": "google-1", "kind": "google", "provider": "Google Drive", "label": "anna@example.org", "path": "",
            "state": state, "message": if state == "locked" { "Wiederherstellungscode eingeben" } else { "" }, "busy": "",
            "sync": true, "backup": true, "every_h": 24, "retention": "standard", "blobs": true, "backup_on_update": true,
            "last_push": 1_800_000_000u64, "last_pull": 1_800_000_000u64, "last_backup": 1_800_000_000u64, "next_backup": 1_800_086_400u64,
            "quota": { "used": 1_200_000_000u64, "total": 16_106_127_360u64 }, "protected": true, "recovery_unconfirmed": unconfirmed, "shared_from": "Tablet",
        }],
        "providers": { "google": true, "onedrive": false, "folder": true },
        "settings": { "pull_every_s": 120, "push_after_s": 20, "share_accounts": true, "wifi_only": true, "paused": false },
        "metered": false, "login": null, "result": "Gesichert: 3 Notizbücher", "device": "Laptop",
    })
}

#[test]
fn the_cloud_screens_show_every_state_and_ask_before_restoring() {
    // No service: requests fail at once instead of reaching a real n0te-sync.
    let run = std::env::temp_dir().join(format!("n0te-cloud-ui-run-{}", std::process::id()));
    std::fs::create_dir_all(&run).unwrap();
    // SAFETY: the only test in this binary, before any thread reads the environment.
    unsafe { std::env::set_var("XDG_RUNTIME_DIR", &run) };
    // Test mode's switch in a scratch folder, not the machine's.
    n0te_platform::diag::init(Some(run.join("diag")), "test");
    i18n::set(Lang::De);
    let root = std::env::temp_dir().join(format!("n0te-cloud-ui-{}", n0te_core::ids::new_id(9)));
    demo::save_into(&Library::open(&root).unwrap());
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 2200.0), 1.0).expect("tiny-skia renderer");
    h.message(Message::ShowSettings(true));
    h.message(Message::SettingsUi(Msg::Section(Section::Cloud)));
    h.frame();
    assert!(h.app.cloud.error.is_some(), "the status request failed (no service)");
    assert!(shows(&mut h, "Cloud & Backup"));

    // A connected account whose recovery code still needs saving.
    h.app.cloud.status = Some(status("ok", true));
    h.app.cloud.error = None;
    h.frame();
    for t in ["Wiederherstellungscode sichern", "Code anzeigen", "Über diese Cloud synchronisieren", "Täglich", "Normal (1 Jahr)", "Jetzt sichern", "Backups …", "Trennen", "Konten an meine Geräte weitergeben", "Mit Google Drive anmelden"] {
        assert!(shows(&mut h, t), "shows {t:?}");
    }
    // Connecting: signing in comes first; folders found on the computer go with one tap.
    h.message(Message::Cloud(Cloud::Suggested(vec![("Nextcloud".into(), std::path::PathBuf::from("/home/anna/Nextcloud"))])));
    h.frame();
    for t in ["Empfohlen: anmelden – kein Pfad nötig", "Mit Google Drive anmelden", "Oder ein Ordner auf diesem Computer", "Ordner wählen …", "Nextcloud", "Verbinden"] {
        assert!(shows(&mut h, t), "connecting shows {t:?}");
    }
    h.message(Message::Cloud(Cloud::GotCode("google-1".into(), Ok(json!({ "code": "ABCD-EFGH-IJKL-MNOP-QRST-UVWX-YZ23-4567" })))));
    h.frame();
    assert!(h.find("ABCD-EFGH-IJKL-MNOP-QRST-UVWX-YZ23-4567").is_some(), "the code shows");
    assert!(shows(&mut h, "Ich habe ihn gesichert"));

    // The backups, one opened: restoring asks first; cancelling leaves everything.
    let backups = json!({ "backups": [
        { "file": "1800000000-laptop.bak", "at": 1_800_000_000u64, "device": "laptop", "name": "Laptop", "app": "0.46.0", "label": "Vor der Klausur", "manual": true, "notebooks": { "n1": "Analysis I", "n2": "Physik" }, "bytes": 2_400_000u64, "mine": true },
        { "file": "1799990000-tablet.bak", "at": 1_799_990_000u64, "device": "tablet", "name": "Tablet", "app": "0.46.0", "label": "", "manual": false, "notebooks": { "n1": "Analysis I" }, "bytes": 1_200_000u64, "mine": false },
    ]});
    h.message(Message::Cloud(Cloud::GotBackups("google-1".into(), Ok(backups))));
    h.message(Message::Cloud(Cloud::OpenBackup(Some("1800000000-laptop.bak".into()))));
    h.frame();
    for t in ["Analysis I", "Physik", "Als Kopie", "Auf diesen Stand setzen", "Alles wiederherstellen", "Backup löschen"] {
        assert!(shows(&mut h, t), "backup shows {t:?}");
    }
    h.message(Message::Cloud(Cloud::Ask(Confirm::Restore("google-1".into(), "1800000000-laptop.bak".into(), Some("n1".into()), "revert"))));
    h.frame();
    assert!(shows(&mut h, "Bitte bestätigen"));
    h.message(Message::Cloud(Cloud::Cancel));
    h.frame();
    assert!(!shows(&mut h, "Bitte bestätigen"));
    assert!(h.app.cloud.confirm.is_none());

    // Protection only with consent: the question with its tick box, then the new code, then go.
    let mut s = status("ok", false);
    s["accounts"][0]["protected"] = false.into();
    s["accounts"][0]["protecting"] = "".into();
    // Offered once after connecting, never started by itself; "Einrichten" only asks for consent.
    s["accounts"][0]["suggest_code"] = true.into();
    h.app.cloud.status = Some(s.clone());
    h.frame();
    assert!(shows(&mut h, "Cloud mit einem Wiederherstellungscode schützen?") && shows(&mut h, "Nicht jetzt"));
    h.message(Message::Cloud(Cloud::CodeOffer("google-1".into(), true)));
    assert_eq!(h.app.cloud.consent, Some(("google-1".into(), false)));
    h.message(Message::Cloud(Cloud::ProtectBack));
    s["accounts"][0]["suggest_code"] = false.into();
    h.app.cloud.status = Some(s.clone());
    h.app.cloud.error = None;
    h.frame();
    assert!(!shows(&mut h, "Cloud mit einem Wiederherstellungscode schützen?"));
    h.message(Message::Cloud(Cloud::ProtectAsk("google-1".into())));
    h.frame();
    for t in ["Mit Wiederherstellungscode schützen?", "Ich habe verstanden: Ohne Wiederherstellungscode sind alle meine Cloud-Daten verloren", "Weiter: Code anzeigen"] {
        assert!(shows(&mut h, t), "consent shows {t:?}");
    }
    assert_eq!(h.app.cloud.consent, Some(("google-1".into(), false)), "not ticked until the user ticks it");
    h.message(Message::Cloud(Cloud::ProtectConsent(true)));
    assert_eq!(h.app.cloud.consent, Some(("google-1".into(), true)));
    s["accounts"][0]["protecting"] = "confirm".into();
    h.app.cloud.status = Some(s.clone());
    h.app.cloud.consent = None;
    h.message(Message::Cloud(Cloud::Prepared("google-1".into(), Ok(json!({ "code": "QRST-UVWX-YZ23-4567-ABCD-EFGH-IJKL-MNOP" })))));
    h.app.cloud.status = Some(s.clone());
    h.frame();
    assert!(h.find("QRST-UVWX-YZ23-4567-ABCD-EFGH-IJKL-MNOP").is_some(), "the new code shows before anything happens");
    assert!(shows(&mut h, "Ich habe ihn gesichert – jetzt schützen"));
    s["accounts"][0]["protecting"] = "running".into();
    s["accounts"][0]["state"] = "busy".into();
    s["accounts"][0]["busy"] = "Verschlüsselt neu … 40 %".into();
    h.app.cloud.status = Some(s);
    h.frame();
    assert!(shows(&mut h, "Verschlüsselt neu … 40 %"));
    assert!(shows(&mut h, "Kopien im Papierkorb oder Versionsverlauf deines Cloud-Anbieters können noch eine Weile mit dem alten Schlüssel lesbar sein."), "honest about the provider's copies");
    // Off asks first.
    h.app.cloud.status = Some(status("ok", false));
    h.message(Message::Cloud(Cloud::Ask(Confirm::ProtectOff("google-1".into()))));
    h.frame();
    assert!(shows(&mut h, "Bitte bestätigen") && shows(&mut h, "Ausschalten"));
    h.message(Message::Cloud(Cloud::Cancel));

    // A locked account (a new device): the code field and "Entsperren".
    h.app.cloud.status = Some(status("locked", false));
    h.frame();
    assert!(shows(&mut h, "Entsperren"));
    h.message(Message::Cloud(Cloud::Code("abcd efgh".into())));
    assert_eq!(h.app.cloud.code, "abcd efgh");

    // English.
    i18n::set(Lang::En);
    h.app.cloud.status = Some(status("ok", false));
    h.frame();
    for t in ["Cloud & backup", "Sync through this cloud", "Back up now", "How often", "Keep all", "Pass accounts on to my devices"] {
        assert!(shows(&mut h, t), "English shows {t:?}");
    }
    i18n::set(Lang::De);

    // The test mode (Über n0te › Testmodus).
    h.message(Message::SettingsUi(Msg::Goto("test_mode")));
    h.frame();
    assert!(shows(&mut h, "Testmodus"));
    assert!(shows(&mut h, "Protokoll teilen"));
    // A time limit (an hour unless chosen); the reminder and the end show over every screen.
    // (Never switched on here: the switch is the machine's own test mode.)
    assert!(shows(&mut h, "Wie lange") && shows(&mut h, "1 Stunde") && shows(&mut h, "Bis ich ihn ausschalte"));
    h.message(Message::Cloud(Cloud::DiagMinutes(15)));
    assert_eq!(h.app.cloud.diag_minutes, Some(15));
    h.app.cloud.diag_banner = Some(n0te_desktop::cloud_ui::DiagBanner::Reminder(10));
    h.message(Message::ShowSettings(false));
    h.frame();
    assert!(shows(&mut h, "Testmodus läuft seit 10 min – er zeichnet alles auf, was n0te tut"), "the reminder shows over the library");
    assert!(shows(&mut h, "Ausschalten") && shows(&mut h, "Protokoll teilen"));
    h.app.cloud.diag_banner = Some(n0te_desktop::cloud_ui::DiagBanner::Expired);
    h.frame();
    assert!(shows(&mut h, "Testmodus ist abgelaufen und jetzt aus."));
    assert!(!shows(&mut h, "Ausschalten"), "off already");
    h.message(Message::Cloud(Cloud::DiagBannerClose));
    h.frame();
    assert!(!shows(&mut h, "Testmodus ist abgelaufen und jetzt aus."));

    // The person's name: in Einstellungen › Geräte & Freunde with where it goes, and the question once.
    h.message(Message::ShowSettings(true));
    h.message(Message::SettingsUi(Msg::Section(Section::Devices)));
    h.message(Message::SettingsUi(Msg::Pick(Some("person_name"))));
    h.frame();
    assert!(shows(&mut h, "Dein Name"));
    assert!(shows(&mut h, n0te_desktop::me::privacy()), "honest about where the name goes");
    h.message(Message::Me(n0te_desktop::me::Msg::Input("  Mia ".into())));
    h.message(Message::Me(n0te_desktop::me::Msg::Save));
    assert_eq!((h.app.settings.person_name.as_str(), h.app.settings.name_asked), ("Mia", true));
    h.message(Message::ShowSettings(false));
    h.app.me.asking = true;
    h.app.me.field.clear();
    h.message(Message::Me(n0te_desktop::me::Msg::Hint(Some("Felix".into()))));
    h.frame();
    assert!(shows(&mut h, "Wie heißt du?"));
    assert_eq!(h.app.me.field, "Felix", "a paired device's name is suggested");
    h.message(Message::Me(n0te_desktop::me::Msg::Later));
    h.frame();
    assert!(!shows(&mut h, "Wie heißt du?"), "asked once");
    assert!(n0te_desktop::me::is_default("Tablet") && n0te_desktop::me::is_default(" laptop ") && !n0te_desktop::me::is_default("Mia"));

    // Formulas: built in unless the installed LaTeX is chosen (Einstellungen › Erkennen).
    assert!(n0te_desktop::latex::BUILTIN, "the desktop programs set formulas themselves");
    h.message(Message::ShowSettings(true));
    h.message(Message::SettingsUi(Msg::Section(Section::Recognize)));
    h.frame();
    assert!(shows(&mut h, "Formeln setzen mit") && shows(&mut h, "Eingebaut"));
    h.message(Message::SettingsUi(Msg::Pick(Some("formula_tex"))));
    h.frame();
    assert!(shows(&mut h, "Installiertes LaTeX"), "its choices on the right");
    assert!(!h.app.settings.formula_tex);
    h.message(Message::SettingsUi(Msg::FormulaTex(true)));
    assert!(h.app.settings.formula_tex && h.app.settings.text().contains("formula_engine=tex"));
    h.message(Message::SettingsUi(Msg::FormulaTex(false)));
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&run);
}
