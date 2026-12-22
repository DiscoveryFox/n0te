//! Einstellungen 1.0 end to end (n0te Laptop, headless): the start page, the areas built from
//! the core's index, the seven kinds of rows, the right side that says what a row does, the
//! search with synonyms, "Zuletzt geändert" with an undo for each change, "Zurücksetzen", the
//! device page, "Vorabversionen anbieten", a narrow window. With N0TE_SETTINGS_SHOTS=<dir> it
//! also leaves pictures of the screens there (to compare with the boards).

mod harness;

use harness::Harness;
use iced::Size;
use n0te_core::settings_index::Area;
use n0te_desktop::App;
use n0te_desktop::app::Message;
use n0te_desktop::settings_ui::Msg;

/// The tests change app-wide things (the design, the updater's switch): one at a time.
static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn temp_root(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("n0te-settings-{tag}-{}-{}", std::process::id(), n0te_core::ids::new_id(9)))
}

/// No n0te-sync here: the start page's lamps ask a service that isn't there (not the machine's).
fn no_service() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let run = std::env::temp_dir().join(format!("n0te-settings-run-{}", std::process::id()));
        std::fs::create_dir_all(&run).unwrap();
        // SAFETY: once, before any harness of this binary starts a thread that reads it.
        unsafe { std::env::set_var("XDG_RUNTIME_DIR", &run) };
    });
}

fn settings(tag: &str, size: Size) -> Harness {
    no_service();
    let mut h = Harness::new(App::new(temp_root(tag)), "tiny-skia", size, 1.0).expect("tiny-skia renderer");
    // What the window reports when it opens (the harness has no window).
    h.message(Message::WindowSize(size));
    h.message(Message::SetTheme("nothing"));
    h.message(Message::ShowSettings(true));
    h.frame();
    h
}

fn shows(h: &mut Harness, label: &str) -> bool {
    [label.to_string(), n0te_desktop::theme::cased(label), label.to_uppercase(), label.to_lowercase()].iter().any(|l| h.find(l.as_str()).is_some())
}

#[track_caller]
fn assert_shows(h: &mut Harness, labels: &[&str]) {
    let missing: Vec<&&str> = labels.iter().filter(|l| !shows(h, l)).collect();
    assert!(missing.is_empty(), "not on screen: {missing:?}");
}

#[track_caller]
fn click(h: &mut Harness, label: &str) {
    let at = [n0te_desktop::theme::cased(label), label.to_string(), label.to_lowercase()].iter().find_map(|l| h.find(l.as_str())).unwrap_or_else(|| panic!("{label:?} not on screen"));
    h.click(at.center());
}

fn go(h: &mut Harness, m: Msg) {
    h.message(Message::SettingsUi(m));
    h.frame();
}

fn shot(h: &mut Harness, name: &str) {
    if let Ok(dir) = std::env::var("N0TE_SETTINGS_SHOTS") {
        let _ = std::fs::create_dir_all(&dir);
        h.screenshot(std::path::Path::new(&dir).join(format!("{name}.png")));
    }
}

#[test]
fn the_start_page_says_how_things_are_and_lists_the_areas() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = settings("start", Size::new(1440.0, 900.0));
    assert_eq!(h.app.settings_page.section, Area::Start);
    // No sync service in the tests: "fast alles gut", the lamps say why.
    assert_shows(&mut h, &["Einstellungen", "Suchen", "fast alles gut", "Letztes Backup", "Freunde online", "Noch keine", "Design", "Oft gebraucht", "Zuletzt geändert", "Noch nichts geändert"]);
    for a in n0te_desktop::settings_ui::sections() {
        assert!(shows(&mut h, n0te_desktop::settings_ui::label(a)), "the list has {a:?}");
    }
    // The areas' headings.
    assert_shows(&mut h, &["Du", "Aussehen", "Schreiben", "Notizbuch"]);
    shot(&mut h, "start");
    // An area from the list: its title, its cards.
    click(&mut h, "Seiten & Papier");
    assert_eq!(h.app.settings_page.section, Area::Pages);
    assert_shows(&mut h, &["Neue Notizbücher", "Papier", "Kästchengröße", "Format", "Abstände", "Zwischen Seiten (unten)", "Bilder einer Seite"]);
    assert!(!shows(&mut h, "Oft gebraucht"));
    shot(&mut h, "pages");
}

#[test]
fn a_field_opens_its_list_and_the_change_is_kept_and_undone_on_its_own() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = settings("log", Size::new(1440.0, 900.0));
    go(&mut h, Msg::Section(Area::View));
    assert_eq!(h.app.settings.page_scale, "100");
    // The field shows the value; pressing it opens the list at it.
    click(&mut h, "100 %");
    h.frame();
    let (key, at) = h.app.settings_page.list.expect("the list is open");
    assert_eq!(key, "page_scale");
    shot(&mut h, "view-list");
    // Its first row (40 high, under the field; "Seitenbreite" shows big on the right too).
    h.click(iced::Point::new(at.center_x(), at.y + at.height + 10.0 + 6.0 + 20.0));
    assert_eq!(h.app.settings.page_scale, "width");
    assert!(h.app.settings_page.list.is_none(), "the list closed");
    // A switch, through its message.
    go(&mut h, Msg::Set("many_panes", "1".into()));
    assert!(h.app.settings.many_panes);
    let log = n0te_core::settings_log::Log::parse(&h.app.settings.settings_log);
    assert_eq!(log.changes.iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), vec!["many_panes", "page_scale"]);
    assert_eq!((log.changes[1].was.as_str(), log.changes[1].now.as_str()), ("100 %", "Seitenbreite"));
    // The start page lists them; the arrow undoes exactly that one.
    go(&mut h, Msg::Section(Area::Start));
    assert_shows(&mut h, &["Zoom beim Öffnen", "100 % › Seitenbreite, gerade eben", "Mehr als zwei Bereiche"]);
    shot(&mut h, "start-changed");
    go(&mut h, Msg::Undo(1));
    assert_eq!(h.app.settings.page_scale, "100", "the zoom is back");
    assert!(h.app.settings.many_panes, "the other change stays");
    let log = n0te_core::settings_log::Log::parse(&h.app.settings.settings_log);
    assert_eq!(log.changes.len(), 1);
    // "Oft gebraucht" now starts with what was changed.
    assert!(log.often(|_| true, &[], 4).contains(&"page_scale".to_string()));
}

#[test]
fn the_right_side_says_what_a_row_does_and_offers_its_choices_big() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = settings("why", Size::new(1440.0, 900.0));
    go(&mut h, Msg::Section(Area::Pages));
    assert_shows(&mut h, &["Seiten & Papier", "Tippe auf eine Zeile: hier steht, was sie tut, und du kannst sie gleich ändern."]);
    go(&mut h, Msg::Pick(Some("paper")));
    assert_shows(&mut h, &["Für neue Notizbücher; ein Notizbuch behält sein Papier für neue Seiten.", "Leer", "Linien", "Punkte", "Cornell", "Gilt für", "Alle Geräte"]);
    shot(&mut h, "pages-why");
    click(&mut h, "Punkte");
    assert_eq!(h.app.settings.paper, n0te_core::notebook::Background::Dots);
    assert!(shows(&mut h, "Punktabstand"), "the spacing's row says which");
    // A switch's choices: An / Aus.
    go(&mut h, Msg::Pick(Some("snip_paper")));
    let before = h.app.settings.snip_paper;
    click(&mut h, if before { "Aus" } else { "An" });
    assert_eq!(h.app.settings.snip_paper, !before);
    // A topic of its own: Format.
    go(&mut h, Msg::Topic(Some("format")));
    assert_shows(&mut h, &["Format", "Quer", "Eigene …"]);
    click(&mut h, "Quer");
    assert!(h.app.settings.new_w > h.app.settings.new_h, "new notebooks in landscape");
    go(&mut h, Msg::Topic(None));
    assert!(shows(&mut h, "Neue Notizbücher"));
}

#[test]
fn the_search_finds_by_other_words_and_its_hits_work_in_place() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = settings("search", Size::new(1440.0, 900.0));
    go(&mut h, Msg::Query("nacht".into()));
    // (The hit's name has the word found marked: "dunkel" for "nacht".)
    assert_shows(&mut h, &["Browser & Videos › Webseiten", "Die Suche kennt auch andere Wörter: „löschen“, „Gummi“ oder „wegmachen“ finden dasselbe. Ändern kannst du gleich hier."]);
    shot(&mut h, "search");
    // The hit is the row itself: its switch switches.
    go(&mut h, Msg::Set("web_dark", "1".into()));
    assert!(h.app.settings.web_dark);
    // Old names find their settings, the questions lead there.
    go(&mut h, Msg::Query("koppeln".into()));
    assert_shows(&mut h, &["Hilfe", "Wie kopple ich ein Gerät?"]);
    // (Below the hits; a question leads to its setting.)
    go(&mut h, Msg::Goto("pair"));
    assert_eq!(h.app.settings_page.section, Area::Devices);
    assert!(h.app.settings_page.pairing && h.app.settings_page.query.is_empty());
    go(&mut h, Msg::Query("xyzzy".into()));
    assert!(shows(&mut h, "Nichts gefunden. Versuch ein anderes Wort."));
    // A topic's own setting: its topic opens with the row picked.
    go(&mut h, Msg::Goto("video_back"));
    assert_eq!((h.app.settings_page.section, h.app.settings_page.topic, h.app.settings_page.picked), (Area::Browser, Some("videos"), Some("video_back")));
}

#[test]
fn reset_asks_and_brings_the_defaults_back_each_undoable() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = settings("reset", Size::new(1440.0, 900.0));
    go(&mut h, Msg::Section(Area::View));
    assert!(!shows(&mut h, "Zurücksetzen"), "nothing to reset yet");
    go(&mut h, Msg::Set("page_scale", "width".into()));
    go(&mut h, Msg::Set("many_panes", "1".into()));
    assert!(shows(&mut h, "Zurücksetzen"));
    click(&mut h, "Zurücksetzen");
    assert!(h.app.settings_page.reset);
    assert!(shows(&mut h, "Ansicht zurücksetzen?"));
    go(&mut h, Msg::ResetNow);
    assert_eq!((h.app.settings.page_scale.as_str(), h.app.settings.many_panes), ("100", false));
    // The reset is a change of each setting, undoable on its own.
    let log = n0te_core::settings_log::Log::parse(&h.app.settings.settings_log);
    let keys: Vec<(&str, &str)> = log.changes.iter().map(|c| (c.key.as_str(), c.new.as_str())).collect();
    assert_eq!(keys[..2], [("many_panes", "0"), ("page_scale", "100")], "{keys:?}");
}

#[test]
fn devices_pairing_names_and_what_comes_with_w2() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = settings("devices", Size::new(1440.0, 900.0));
    go(&mut h, Msg::Section(Area::Devices));
    assert_shows(&mut h, &["Gerät dazu", "Was überall gleich ist", "Überall gleich", "Je Gerät", "Namen", "Dein Name", "Name dieses Geräts", "Wer was sehen darf", "Zeigen, wo Gäste hinschauen"]);
    shot(&mut h, "devices");
    go(&mut h, Msg::Pairing(true));
    assert!(h.app.settings_page.pairing);
    // The person's name, typed on the right.
    go(&mut h, Msg::Pick(Some("person_name")));
    assert!(shows(&mut h, "Speichern"));
    go(&mut h, Msg::Type("Alex".into()));
    go(&mut h, Msg::TypeSave);
    assert_eq!(h.app.settings.person_name, "Alex");
    go(&mut h, Msg::Section(Area::Start));
    assert!(shows(&mut h, "Alex"), "the start page names the person");
}

#[test]
fn pre_releases_are_offered_when_switched_on() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = settings("pre", Size::new(1440.0, 900.0));
    go(&mut h, Msg::Section(Area::About));
    let version = format!("Version {}", n0te_desktop::updater::VERSION);
    let name = n0te_desktop::app_name();
    assert!(shows(&mut h, &if name == "n0te" { version.clone() } else { format!("{name} · {version}") }));
    assert_shows(&mut h, &["Neuigkeiten", "Lizenzen", "Testmodus", "Absturzberichte", "Dateien", "Sprache"]);
    if n0te_desktop::updater::supported() {
        assert!(shows(&mut h, "Vorabversionen anbieten"));
        assert!(!h.app.settings.update_pre && !n0te_desktop::updater::prerelease(), "off out of the box");
        go(&mut h, Msg::Set("update_pre", "1".into()));
        assert!(h.app.settings.update_pre && n0te_desktop::updater::prerelease());
        go(&mut h, Msg::Set("update_pre", "0".into()));
        assert!(!n0te_desktop::updater::prerelease());
    }
    shot(&mut h, "about");
    // Neuigkeiten is a topic of its own.
    go(&mut h, Msg::Topic(Some("news")));
    let newest = &n0te_desktop::settings_ui::changes()[0];
    assert!(shows(&mut h, &newest.title), "{}", newest.title);
}

#[test]
fn a_narrow_window_shows_one_column_and_the_why_under_its_row() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = settings("narrow", Size::new(600.0, 900.0));
    assert_shows(&mut h, &["Bereiche", "Ansicht", "Über n0te"]);
    shot(&mut h, "narrow-start");
    let content = h.bounds_of(n0te_desktop::settings_ui::content_id()).expect("the column");
    assert!(content.width >= 560.0, "the whole width: {content:?}");
    click(&mut h, "Ansicht");
    assert_eq!(h.app.settings_page.section, Area::View);
    go(&mut h, Msg::Pick(Some("many_panes")));
    assert!(shows(&mut h, "Im Splitscreen bis zu vier: ⧉ → „Bereich teilen“ teilt den aktiven nebeneinander oder untereinander."), "the why under the row");
    shot(&mut h, "narrow-why");
}

#[test]
fn every_area_draws_in_every_design_and_in_a_design_with_text_choices() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let root = temp_root("looks");
    no_service();
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1440.0, 900.0), 1.0).expect("tiny-skia renderer");
    h.message(Message::WindowSize(Size::new(1440.0, 900.0)));
    // A design that writes its choices as text with › and draws the pen as a pencil.
    let dir = root.join("designs");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("skizze.json"),
        r##"{"n0te_style": 1, "name": "Skizze", "colors": {"background": "#f4efe3", "surface": "#fbf8f0", "text": "#2b2620", "accent": "#c4462b"}, "look": {"fonts": {"body": "hand", "heading": "hand", "label": "hand"}, "pen": "pencil", "choices": "text"}}"##,
    )
    .unwrap();
    n0te_desktop::theme::load_imported(&dir);
    h.message(Message::ShowSettings(true));
    for t in n0te_desktop::theme::all() {
        h.message(Message::SetTheme(t.id.as_str()));
        for a in n0te_desktop::settings_ui::sections() {
            h.message(Message::SettingsUi(Msg::Section(a)));
            h.frame();
        }
    }
    h.message(Message::SetTheme("skizze"));
    assert_eq!(n0te_desktop::theme::look().choices, n0te_core::look::Choices::Text);
    go(&mut h, Msg::Section(Area::Pages));
    assert!(shows(&mut h, "Kästchen"), "the paper as text");
    shot(&mut h, "pages-skizze");
    go(&mut h, Msg::Section(Area::Start));
    shot(&mut h, "start-skizze");
    h.message(Message::SetTheme("sepia"));
    go(&mut h, Msg::Section(Area::Pages));
    shot(&mut h, "pages-sepia");
    h.message(Message::SetTheme("nothing"));
}
