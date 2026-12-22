//! Designs and the settings screen, in a test binary (a process) of their own: the design is
//! app-wide, and switching it while the UI tests run beside it moved their buttons between
//! finding and clicking them.

mod harness;

use harness::Harness;
use iced::Size;
use n0te_core::store::Library;
use n0te_desktop::App;
use n0te_desktop::app::{Message, Screen};
use n0te_desktop::settings_ui::{Msg, Section};

fn temp_root(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("n0te-designs-{tag}-{}-{}", std::process::id(), n0te_core::ids::new_id(9)))
}

fn open(h: &Harness) -> &n0te_desktop::app::Open {
    match &h.app.screen {
        Screen::Notebook(o) => o,
        Screen::Library => panic!("no notebook open"),
    }
}

/// A library with one empty lined page, opened.
fn blank_notebook(tag: &str) -> (Harness, std::path::PathBuf, String) {
    let root = temp_root(tag);
    let lib = Library::open(&root).unwrap();
    let nb = lib.create_notebook("Texte").unwrap();
    nb.add_sheet(None, 0, &n0te_core::notebook::SheetSpec::a4(n0te_core::notebook::Background::Lines)).unwrap();
    lib.save_notebook(&nb).unwrap();
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).unwrap();
    h.message(Message::Open(nb.id()));
    h.events(&[]);
    h.events(&[]);
    (h, root, nb.id())
}

/// The design tests take turns among themselves too.
static THEME: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn theme_and_gaps_change_and_the_view_follows() {
    let _turn = THEME.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, _root, _nb) = blank_notebook("theme");
    h.message(Message::NewTextPage);
    h.message(Message::CloseTextPage);
    let gap = |h: &Harness| {
        let o = open(h);
        o.pages.pages[1].placed.rect.y0 - o.pages.pages[0].placed.rect.y1
    };
    let before = gap(&h);
    h.message(Message::SetRowGap(100.0));
    assert!((gap(&h) - 100.0).abs() < 0.01 && before != 100.0);
    h.message(Message::SetTheme("sepia"));
    assert_eq!(n0te_desktop::theme::p().id, "sepia");
    assert!(matches!(h.app.screen, Screen::Notebook(_)), "still in the notebook");
    h.message(Message::SetTheme("nothing"));
}

#[test]
fn a_design_from_an_ai_is_previewed_saved_applied_and_deleted() {
    use n0te_desktop::app::DesignRead;
    use n0te_desktop::theme;
    let _turn = THEME.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, root, _nb) = blank_notebook("design");
    h.app.designs_dir = root.join("designs");
    h.message(Message::Back);
    h.message(Message::ShowSettings(true));
    h.message(Message::SettingsUi(Msg::Section(Section::Design)));
    // A window tall enough for the whole design section (the harness finds widgets where they
    // are laid out, not where a scroll moved them).
    h.size = Size::new(1600.0, 3200.0);
    // "Mit KI gestalten" (below the designs): the three steps in a dialog; Esc closes the
    // dialog, not the settings.
    click(&mut h, "Mit KI gestalten");
    assert!(h.app.settings_page.ai, "the AI dialog is open");
    assert!(shows(&mut h, "Anleitung kopieren") && shows(&mut h, "Antwort einfügen"));
    escape(&mut h);
    assert!(!h.app.settings_page.ai && h.app.show_settings, "Esc closed the dialog, the settings stay");
    // Junk lists its problems; the AI's whole answer (prose, fences, a trailing comma) reads.
    h.message(Message::DesignText(Some("das ist kein Design".into())));
    assert!(matches!(&h.app.design_read, Some(DesignRead::Bad { errors }) if !errors.is_empty()));
    h.frame();
    assert!(shows(&mut h, "Das Design passt noch nicht") && shows(&mut h, "Fehler kopieren"));
    escape(&mut h);
    assert!(h.app.design_read.is_none() && h.app.show_settings, "Esc put the errors away");
    let answer = "Hier:\n```json\n{\"name\":\"Minze\",\"colors\":{\"background\":\"#0b1512\",\"surface\":\"#11201b\",\"text\":\"#e8f5ef\",\"accent\":\"#2dd4a0\"},\"decorations\":[\"stars\"],}\n```";
    h.message(Message::DesignText(Some(answer.into())));
    assert!(matches!(&h.app.design_read, Some(DesignRead::Ok { design, .. }) if design.name == "Minze"));
    h.frame();
    assert!(shows(&mut h, "Neues Design") && shows(&mut h, "Minze") && shows(&mut h, "Nur speichern"), "the preview card in its dialog");
    click(&mut h, "Übernehmen");
    assert!(h.app.design_read.is_none());
    assert_eq!(theme::p().id, "minze");
    assert_eq!(h.app.settings.theme, "minze");
    assert!(root.join("designs/minze.json").is_file());
    assert!(theme::imported().iter().any(|t| t.id == "minze" && !t.builtin));
    h.frame();
    // Deleting the design in use asks first, then goes back to Nothing.
    assert!(shows(&mut h, "Eigene"), "your own designs have a group");
    click(&mut h, "Löschen");
    assert_eq!(h.app.design_deleting.as_deref(), Some("minze"));
    assert!(shows(&mut h, "„Minze“ löschen?"));
    escape(&mut h);
    assert!(h.app.design_deleting.is_none() && theme::p().id == "minze", "Esc keeps it");
    h.message(Message::DesignDelete(Some("minze".into())));
    h.frame();
    h.message(Message::DesignDeleteConfirmed("minze".into()));
    assert_eq!(theme::p().id, "nothing");
    assert!(!root.join("designs/minze.json").exists());
    assert!(theme::imported().is_empty());
    // A dropped file that isn't a design says so.
    std::fs::write(root.join("big.json"), "x".repeat(n0te_core::design::MAX_BYTES + 1)).unwrap();
    h.message(Message::FileDropped(root.join("big.json")));
    assert!(h.app.design_read.is_none());
    // A design card switches to its design.
    h.message(Message::ShowSettings(true));
    h.message(Message::SettingsUi(Msg::Section(Section::Design)));
    click(&mut h, n0te_desktop::theme::builtins()[1].title());
    assert_eq!(theme::p().id, theme::builtins()[1].id, "the card picked its design");
    h.message(Message::SetTheme("nothing"));
}

#[test]
fn every_design_draws_the_library_and_the_settings() {
    use n0te_desktop::theme;
    let _turn = THEME.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, _root, _nb) = blank_notebook("designs");
    h.message(Message::Back);
    for t in theme::builtins() {
        h.message(Message::SetTheme(t.id.as_str()));
        h.frame();
        h.message(Message::ShowSettings(true));
        // Every section in every design (shapes, voices and fills differ).
        for s in n0te_desktop::settings_ui::sections() {
            h.message(Message::SettingsUi(Msg::Section(s)));
            h.frame();
        }
        h.message(Message::ShowSettings(false));
    }
    h.message(Message::SetTheme("nothing"));
}

/// The settings are a screen of their own, as on the tablet: the areas on the left, the open
/// one in the middle; the settings change what they say; back goes where they were opened from.
#[test]
fn the_settings_are_a_screen_of_areas_and_back_goes_where_they_came_from() {
    use n0te_core::notebook::Background;
    let _turn = THEME.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, _root, _nb) = blank_notebook("screen");
    h.message(Message::SetTheme("nothing"));
    // From the notebook: the screen takes the window, the notebook waits behind it.
    h.message(Message::ShowSettings(true));
    h.frame();
    assert!(shows(&mut h, "Einstellungen"), "the heading");
    for s in n0te_desktop::settings_ui::sections() {
        assert!(shows(&mut h, n0te_desktop::settings_ui::label(s)), "the list has {s:?}");
    }
    assert!(shows(&mut h, "Oft gebraucht") && shows(&mut h, "Zuletzt geändert"), "the start page opens first");
    // Design: the designs and making your own.
    click(&mut h, "Design");
    assert!(shows(&mut h, "Klassisch") && shows(&mut h, "Besonders") && shows(&mut h, "Mit KI gestalten") && shows(&mut h, "Lesbarkeit zuerst"));
    // An area from the list.
    click(&mut h, "Seiten & Papier");
    assert_eq!(h.app.settings_page.section, Section::Pages);
    assert!(shows(&mut h, "Neue Notizbücher") && !shows(&mut h, "Klassisch"));
    h.message(Message::SettingsUi(Msg::Set("paper", "dots".into())));
    h.frame();
    assert_eq!((h.app.settings.paper, h.app.new_paper), (Background::Dots, Background::Dots), "new notebooks start with dots");
    assert!(shows(&mut h, "Punktabstand"), "the spacing of the paper chosen");
    h.message(Message::SettingsUi(Msg::Topic(Some("format"))));
    h.frame();
    click(&mut h, "Quer");
    assert!(h.app.settings.new_w > h.app.settings.new_h, "new notebooks in landscape");
    click(&mut h, "Eigene …");
    assert!(h.app.size_text.is_some() && shows(&mut h, "Breite (mm)"), "a size of its own");
    // Another area: the fields close; a switch from its row's choices.
    click(&mut h, "Erkennen");
    assert!(h.app.size_text.is_none(), "the fields closed with the area");
    let centred = h.app.settings.formula_center;
    click(&mut h, "Formeln zentrieren");
    assert_eq!(h.app.settings_page.picked, Some("formula_center"), "the row picked: the right side says what it does");
    click(&mut h, if centred { "Aus" } else { "An" });
    assert_eq!(h.app.settings.formula_center, !centred, "switched from its choices");
    click(&mut h, "Über n0te");
    assert!(shows(&mut h, "Sprache") && shows(&mut h, "Automatisch"));
    // On Windows the program's name comes first ("n0te Laptop · Version …").
    let version = format!("Version {}", n0te_desktop::updater::VERSION);
    let name = n0te_desktop::app_name();
    let line = if name == "n0te" { version } else { format!("{name} · {version}") };
    assert!(shows(&mut h, &line), "{line}");
    click(&mut h, "Neuigkeiten");
    let newest = &n0te_desktop::settings_ui::changes()[0];
    assert!(shows(&mut h, &newest.title), "the newest version's title: {}", newest.title);
    // Esc: out of the topic, then back to the notebook, which stayed open; the area is remembered.
    escape(&mut h);
    assert!(h.app.show_settings && h.app.settings_page.topic.is_none(), "Esc left the topic first");
    escape(&mut h);
    assert!(!h.app.show_settings && matches!(h.app.screen, Screen::Notebook(_)), "back in the notebook");
    h.message(Message::ShowSettings(true));
    assert_eq!(h.app.settings_page.section, Section::About, "the area stays, as on the tablet");
    // From the library, the back arrow leads back there.
    h.message(Message::SettingsUi(Msg::Close));
    h.message(Message::Back);
    h.message(Message::ShowSettings(true));
    h.frame();
    h.message(Message::SettingsUi(Msg::Close));
    assert!(!h.app.show_settings && matches!(h.app.screen, Screen::Library));
}

/// Every design card has "Teilen", built-in ones too: the design's file goes to the export
/// folder ("Öffnen" shows it), and it imports again.
#[test]
fn any_design_is_shared_as_a_file_from_its_card() {
    use n0te_desktop::theme;
    let _turn = THEME.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, root, _nb) = blank_notebook("design-share");
    h.app.export_dir = root.join("exports");
    std::fs::create_dir_all(&h.app.export_dir).unwrap();
    h.message(Message::Back);
    h.message(Message::ShowSettings(true));
    h.message(Message::SettingsUi(Msg::Section(Section::Design)));
    h.frame();
    assert!(shows(&mut h, "Teilen"), "a share action on the cards");
    // The Christmas design (a built-in, special one) shared from its card.
    let t = theme::builtins().iter().find(|t| t.id == "christmas").expect("built in");
    h.message(Message::DesignShare(t.id.clone()));
    let files: Vec<std::path::PathBuf> = std::fs::read_dir(&h.app.export_dir).unwrap().flatten().map(|e| e.path()).collect();
    assert_eq!(files.len(), 1, "{files:?}");
    assert_eq!(files[0].extension().and_then(|e| e.to_str()), Some("json"));
    let back = n0te_core::design::parse(&std::fs::read_to_string(&files[0]).unwrap()).expect("imports again");
    assert_eq!(back.design.preview, t.preview, "with its card square");
    assert!(h.app.last_export.is_some(), "\"Öffnen\" shows where it went");
    h.message(Message::ShowSettings(false));
}

/// Whether `label` shows, in whatever case the design writes it.
fn shows(h: &mut Harness, label: &str) -> bool {
    [label.to_string(), n0te_desktop::theme::cased(label), label.to_uppercase(), label.to_lowercase()].iter().any(|l| h.find(l.as_str()).is_some())
}

/// Clicks the text `label` (in the design's case).
#[track_caller]
fn click(h: &mut Harness, label: &str) {
    let at = [n0te_desktop::theme::cased(label), label.to_string()].iter().find_map(|l| h.find(l.as_str())).unwrap_or_else(|| panic!("{label:?} not on screen"));
    h.click(at.center());
}

/// Esc as the keyboard subscription delivers it (the harness doesn't run subscriptions).
fn escape(h: &mut Harness) {
    let iced::Event::Keyboard(e) = h.key_event(iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape), None)[0].clone() else { unreachable!() };
    h.message(Message::Key(e));
}
