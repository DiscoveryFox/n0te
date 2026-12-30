//! Freunde on n0te Laptop (pkg F2; boards Freunde, Chat5, Mehr4, Aktion4, Darf5, Ohne6, Post5),
//! headless, against a stand-in service (friends_world): the way in, adding a friend with the
//! four words, a conversation, pages and notes, sharing, groups, a lost device, everything off.
//! Pictures land in friends-shots (N0TE_FRIENDS_SHOTS=<dir>).

mod friends_world;
mod harness;

use friends_world::*;
use harness::Harness;
use iced::Size;
use n0te_core::friends::{File, FileState, Group, Member, MyDevice, News, OffDevice, Part, PausedDevice, RelayRow, Removed, Request, Sent, Stage, Study, StudyTask, StudyTimer, Twin};
use n0te_desktop::app::{Message, Screen};
use n0te_desktop::friends::{Menu, Msg as F, View, chat, give, study};
use n0te_desktop::shelf::{self, Pick};

const WIDE: Size = Size::new(1360.0, 860.0);

fn open_page(h: &mut Harness) {
    h.message(Message::Shelf(shelf::Msg::Pick(Pick::Friends)));
    settle(h);
}

fn sheet(h: &Harness) -> String {
    let Screen::Notebook(s) = &h.app.screen else { panic!("no notebook") };
    s.pages.pages[0].placed.sheet_id.clone()
}

fn open_nb(h: &mut Harness, id: &str) {
    h.message(Message::Open(id.into()));
    settle(h);
    h.message(fm(F::Nothing));
}

#[test]
fn without_friends_only_the_way_in_is_new() {
    let _t = turn();
    let (mut h, id) = start("none", WIDE);
    assert!(h.bounds_of(shelf::side_id("friends")).is_some(), "the row in the library");
    open_nb(&mut h, &id);
    h.message(Message::Chrome(n0te_desktop::editor::Msg::Open(n0te_desktop::editor::Menu::Share, iced::Rectangle::new(iced::Point::new(1200.0, 20.0), Size::new(40.0, 40.0)))));
    settle(&mut h);
    assert_shows(&mut h, &["Gäste einladen"]);
    assert_not(&mut h, &["Mit Freunden teilen"]);
}

#[test]
fn the_first_page_asks_for_a_name_and_starts() {
    let _t = turn();
    let (mut h, _) = start("first", WIDE);
    let at = h.bounds_of(shelf::side_id("friends")).unwrap().center();
    h.click(at);
    settle(&mut h);
    assert_shows(&mut h, &["Dein Name", "Los geht's"]);
    shot(&mut h, "first");
    tap(&mut h, "start");
    assert_eq!(heard("start")[1], "Alex", "the name the person gave n0te");
    assert!(h.app.friends.ready());
    assert_shows(&mut h, &["Noch niemand hier", "Freund hinzufügen"]);
    shot(&mut h, "empty");
}

#[test]
fn a_code_leads_to_the_four_words_and_a_friend() {
    let _t = turn();
    let (mut h, id) = start("add", WIDE);
    people(&id);
    with(|w| (w.o.friends.clear(), w.o.groups.clear(), w.threads.clear()));
    reload(&mut h);
    open_page(&mut h);
    click(&mut h, "Freund hinzufügen");
    assert_shows(&mut h, &["Für eine Person, 7 Tage gültig.", "Link kopieren", "Du hast einen Code bekommen?"]);
    shot(&mut h, "add");
    write(&mut h, "enter", LINK);
    click(&mut h, "Weiter");
    assert_shows(&mut h, &["Nora hinzufügen?"]);
    assert_eq!(times("add"), 0, "reading a code asks nobody");
    click(&mut h, "Anfragen");
    assert_shows(&mut h, &["Stimmen die Wörter?", "Apfel", "Leuchtturm", "Wolke", "Kompass"]);
    shot(&mut h, "words");
    tap(&mut h, "words-yes");
    assert_eq!(heard("confirm")[1], "nora");
    assert_eq!(h.app.friends.view, View::Chat("c-nora".into()), "on to the conversation");
    assert_shows(&mut h, &["Nora"]);
}

#[test]
fn a_code_opened_before_there_is_a_profile_waits_for_it() {
    let _t = turn();
    let (mut h, _) = start("link", WIDE);
    h.message(Message::HandedOver(LINK.into()));
    settle(&mut h);
    assert_shows(&mut h, &["Erst dein Name, dann geht es mit dem Code weiter."]);
    assert_eq!(times("read-code"), 0);
    tap(&mut h, "start");
    assert_shows(&mut h, &["Nora hinzufügen?"]);
    assert_eq!(times("add"), 0, "asking still takes a tap");
}

#[test]
fn a_request_is_answered_and_one_with_a_known_name_warns() {
    let _t = turn();
    let (mut h, id) = start("request", WIDE);
    people(&id);
    with(|w| w.o.requests = vec![Request { person: "x".into(), name: "Lea".into(), words: words(), same_name: true, ..Request::default() }]);
    reload(&mut h);
    assert_eq!(h.app.friends.unread(), 1);
    open_page(&mut h);
    assert_shows(&mut h, &["Lea möchte dich hinzufügen", "Einen Freund mit diesem Namen hast du schon. Das kann jemand anderes sein."]);
    shot(&mut h, "request");
    click(&mut h, "Annehmen");
    assert_eq!(times("confirm"), 0, "first the words");
    tap(&mut h, "words-no");
    assert_eq!(heard("decline")[1], "x");
    assert_not(&mut h, &["Lea möchte dich hinzufügen"]);
}

#[test]
fn a_conversation_is_read_written_changed_and_taken_back() {
    let _t = turn();
    let (mut h, id) = start("chat", WIDE);
    people(&id);
    with(|w| w.o.chats = vec![n0te_core::friends::ChatRow { chat: "c-lea".into(), unread: 2, ..Default::default() }]);
    reload(&mut h);
    open_page(&mut h);
    assert_eq!(h.app.friends.unread(), 2);
    tap(&mut h, "chat-c-lea");
    assert_eq!(heard("read")[1], "c-lea");
    assert_eq!(h.app.friends.unread(), 0);
    assert_shows(&mut h, &["Hast du Aufgabe 3 schon?", "Fast. Beim letzten Schritt hänge ich noch."]);
    write(&mut h, "message", "Schau mal auf Seite 3");
    assert_eq!(heard("typing")[1], "c-lea");
    tap(&mut h, "send");
    assert!(heard("send")[2].contains("Schau mal auf Seite 3"));
    assert_shows(&mut h, &["Schau mal auf Seite 3", "Liegt bereit"]);
    let m = with(|w| w.threads["c-lea"].last().unwrap().id.clone());
    h.message(fm(F::Chat(chat::Msg::Change("c-lea".into(), m.clone()))));
    settle(&mut h);
    write(&mut h, "message", "!");
    tap(&mut h, "send");
    assert_eq!(heard("edit")[2], m);
    assert_shows(&mut h, &["Schau mal auf Seite 3!"]);
    h.message(fm(F::Chat(chat::Msg::Delete("c-lea".into(), m.clone()))));
    settle(&mut h);
    assert_shows(&mut h, &["Gelöscht"]);
    // What couldn't be sent comes back into the field.
    with(|w| w.refuse.insert("send".into(), "Der Speicher ist voll.".into()));
    write(&mut h, "message", "Bleibt das?");
    tap(&mut h, "send");
    assert_eq!(h.app.status.as_deref(), Some("Der Speicher ist voll."));
    assert_eq!(h.app.friends.drafts["c-lea"].text.text().trim_end(), "Bleibt das?");
}

#[test]
fn a_message_by_hand_goes_as_ink() {
    let _t = turn();
    let (mut h, id) = start("ink", WIDE);
    people(&id);
    reload(&mut h);
    open_page(&mut h);
    tap(&mut h, "chat-c-lea");
    tap(&mut h, "by-hand");
    let b = h.bounds_of(n0te_desktop::friends::id("ink")).expect("the sheet");
    let at = |x: f32, y: f32| iced::Point::new(b.x + x, b.y + y);
    h.press_at(at(40.0, 50.0));
    for i in 1..30 {
        h.move_to(at(40.0 + 6.0 * i as f32, 60.0 + 25.0 * (i as f32 * 0.6).sin()));
    }
    h.release();
    shot(&mut h, "ink");
    tap(&mut h, "send");
    let sent = with(|w| w.threads["c-lea"].last().unwrap().clone());
    let [Part::Ink { strokes, w, .. }] = sent.parts.as_slice() else { panic!("{:?}", sent.parts) };
    assert_eq!(strokes.len(), 1);
    assert!((160.0..200.0).contains(w), "{w}");
    shot(&mut h, "ink-sent");
}

#[test]
fn a_page_goes_along_and_a_place_is_jumped_to() {
    let _t = turn();
    let (mut h, id) = start("page", WIDE);
    people(&id);
    reload(&mut h);
    open_nb(&mut h, &id);
    let s = sheet(&h);
    h.message(fm(F::Beside(true)));
    h.message(fm(F::Show(View::Chat("c-lea".into()))));
    settle(&mut h);
    assert!(h.bounds_of(n0te_desktop::friends::id("beside")).is_some());
    h.message(fm(F::Chat(chat::Msg::Page("c-lea".into()))));
    settle(&mut h);
    let Part::Place { notebook, sheet, picture, .. } = &h.app.friends.drafts["c-lea"].parts[0] else { panic!("a place") };
    assert_eq!((notebook.as_str(), sheet.as_str()), (id.as_str(), s.as_str()));
    assert!(!picture.is_empty() && picture.len() <= 60_000 && picture.starts_with(&[0xFF, 0xD8]), "{} bytes", picture.len());
    tap(&mut h, "send");
    shot(&mut h, "beside");
    // To a place further down, from the library too.
    let last = { let Screen::Notebook(o) = &h.app.screen else { panic!() }; o.pages.pages.iter().rfind(|p| p.placed.side == 0 && !p.placed.is_board()).unwrap().placed.sheet_id.clone() };
    h.message(fm(F::Chat(chat::Msg::Jump(id.clone(), last.clone(), vec![100.0, 200.0]))));
    settle(&mut h);
    assert_eq!(give::page_here(&h.app).unwrap().sheet, last);
}

#[test]
fn a_note_sticks_on_the_page_and_never_goes_out_with_the_notebook() {
    let _t = turn();
    let (mut h, id) = start("note", WIDE);
    people(&id);
    reload(&mut h);
    open_nb(&mut h, &id);
    let s = sheet(&h);
    let before = h.app.lib.export_bundle(&id).unwrap().len();
    h.message(fm(F::Give(give::Msg::NoteHere(Some("c-lea".into()), None))));
    settle(&mut h);
    assert_shows(&mut h, &["Zettel für Lea", "Zettel sind nie im PDF und nicht im Notizbuch."]);
    write(&mut h, "give-text", "Stimmt das Vorzeichen?");
    shot(&mut h, "note-new");
    click(&mut h, "Kleben");
    assert_eq!(heard("stick")[1], "c-lea");
    // Lea's own beside it.
    let place = Part::Place { notebook: id.clone(), sheet: s.clone(), at: vec![60.0, 90.0], title: "Analysis".into(), label: "Seite 1".into(), picture: vec![], here: true };
    let m = with(|w| {
        let i = w.say("c-lea", "lea", now(), vec![place, say("Warum minus?").remove(0)]);
        w.note("c-lea", &i).note = true;
        i
    });
    news(&mut h, News::Chat { chat: "c-lea".into() });
    let t = n0te_desktop::friends::tick(&mut h.app);
    h.task(t);
    settle(&mut h);
    assert_shows(&mut h, &["Lea fragt hier", "Warum minus?", "Für Lea"]);
    shot(&mut h, "note");
    tap(&mut h, &format!("note-{m}"));
    assert_shows(&mut h, &["Erledigt", "Im Gespräch"]);
    shot(&mut h, "note-open");
    click(&mut h, "Erledigt");
    assert_eq!(heard("done")[2..], [m, "on".to_string()]);
    assert_not(&mut h, &["Lea fragt hier"]);
    assert!(n0te_desktop::saver::flush());
    let sheet = h.app.lib.load_sheet(&id, &s).unwrap();
    assert!(!sheet.search_texts(595.0).iter().any(|t| format!("{t:?}").contains("Vorzeichen")), "nothing of it in the notebook");
    assert_eq!(h.app.lib.export_bundle(&id).unwrap().len(), before);
}

#[test]
fn a_notebook_is_shared_by_ticking_friends() {
    let _t = turn();
    let (mut h, id) = start("share", WIDE);
    people(&id);
    with(|w| w.o.friends[1].rules.write = false);
    reload(&mut h);
    open_nb(&mut h, &id);
    h.message(Message::Chrome(n0te_desktop::editor::Msg::Open(n0te_desktop::editor::Menu::Share, iced::Rectangle::new(iced::Point::new(1200.0, 20.0), Size::new(40.0, 40.0)))));
    settle(&mut h);
    assert_shows(&mut h, &["Mit Freunden teilen", "Gäste einladen"]);
    click(&mut h, "Mit Freunden teilen");
    assert_shows(&mut h, &["Schreibt mit", "Jonas darf nur lesen (Was Jonas darf).", "Jemand anderes per Link"]);
    tap(&mut h, "share-c-jonas");
    shot(&mut h, "share");
    click(&mut h, "Nur lesen");
    tap(&mut h, "share-go");
    let a = heard("share");
    assert_eq!((a[1].as_str(), a[2].as_str(), a[3].as_str()), ("c-jonas", id.as_str(), "read"));
    // By link, as before.
    h.message(fm(F::Give(give::Msg::Share)));
    settle(&mut h);
    tap(&mut h, "share-link");
    assert!(h.app.friends.share.is_none());
    assert!(h.app.chrome.menu.is_some(), "the guests' invitation");
}

#[test]
fn a_group_is_made_and_an_invitation_has_to_be_accepted() {
    let _t = turn();
    let (mut h, id) = start("group", WIDE);
    people(&id);
    with(|w| w.o.groups.push(Group { chat: "g-inv".into(), name: "Physik".into(), founder: "lea".into(), invited: "Lea".into(), members: vec![Member { person: "lea".into(), name: "Lea".into(), ..Member::default() }], ..Group::default() }));
    reload(&mut h);
    open_page(&mut h);
    assert_shows(&mut h, &["Lea lädt dich in „Physik“ ein", "Alle in der Gruppe sehen deinen Namen und deine Geräte."]);
    shot(&mut h, "invited");
    assert_eq!(times("group-accept"), 0);
    click(&mut h, "Annehmen");
    assert_eq!(heard("group-accept")[1], "g-inv");
    assert_eq!(h.app.friends.view, View::Chat("g-inv".into()));
    h.message(fm(F::Show(View::NewGroup)));
    settle(&mut h);
    write(&mut h, "group-name", "Lineare Algebra");
    tap(&mut h, "tick-lea");
    tap(&mut h, "tick-jonas");
    shot(&mut h, "group-new");
    tap(&mut h, "make-group");
    assert_eq!(heard("group")[1], "Lineare Algebra");
    assert_eq!(heard("group").len(), 4);
    h.message(fm(F::Show(View::Group("g-ana".into()))));
    shot(&mut h, "group");
    assert_shows(&mut h, &["Lerngruppe", "Person einladen", "Gruppe verlassen"]);
}

#[test]
fn a_lost_device_is_taken_off_and_who_does_not_know_yet_is_said() {
    let _t = turn();
    let (mut h, id) = start("lost", WIDE);
    people(&id);
    reload(&mut h);
    h.message(Message::ShowSettings(true));
    h.message(Message::SettingsUi(n0te_desktop::settings_ui::Msg::Section(n0te_desktop::settings_ui::Section::Devices)));
    h.message(fm(F::Settings(n0te_desktop::friends::settings::Msg::Open(Some(n0te_desktop::friends::Sub::Me)))));
    settle(&mut h);
    h.message(fm(F::Sure(Some(n0te_desktop::friends::Sure::Device("d2".into())))));
    settle(&mut h);
    assert_shows(&mut h, &["Tablet entfernen?"]);
    shot(&mut h, "lost-sure");
    tap(&mut h, "yes");
    assert_eq!(heard("remove-device")[1], "d2");
    assert_shows(&mut h, &["Wer weiß von der Entfernung?", "Weiß es noch nicht", "Weiß es schon", "Bis ein Freund davon weiß, kann das Gerät bei ihm weiter mitlesen und als du schreiben."]);
    shot(&mut h, "lost");
    h.message(fm(F::Settings(n0te_desktop::friends::settings::Msg::Open(None))));
    settle(&mut h);
    assert_shows(&mut h, &["Jonas weiß es noch nicht"]);
}

#[test]
fn doubts_say_what_to_do() {
    let _t = turn();
    let (mut h, id) = start("doubt", WIDE);
    people(&id);
    with(|w| w.o.friends[0].in_doubt = true);
    reload(&mut h);
    open_page(&mut h);
    assert_shows(&mut h, &["Welches Gerät ist echt?"]);
    tap(&mut h, "chat-c-lea");
    assert_shows(&mut h, &["Wörter vergleichen"]);
    shot(&mut h, "doubt");
    click(&mut h, "Wörter vergleichen");
    assert_eq!(h.app.friends.view, View::Again("lea".into()));
    assert_shows(&mut h, &["Für eine Person, 7 Tage gültig."]);
    shot(&mut h, "again");
    assert!(h.app.friends.targets().iter().all(|t| t.0 != "c-lea"), "nothing is offered to go there");
    // This device was taken off by another own one.
    with(|w| {
        w.o.removed_here = true;
        w.o.unclear = w.o.me.devices.clone();
    });
    reload(&mut h);
    assert_shows(&mut h, &["Dieses Gerät wurde entfernt", "Das war ich nicht"]);
    shot(&mut h, "removed-here");
    click(&mut h, "Das war ich nicht");
    assert_shows(&mut h, &["Welche davon gehören dir?", "Diese sind meine"]);
}

#[test]
fn everything_off_says_so_and_nothing_pretends_to_go() {
    let _t = turn();
    let (mut h, id) = start("off", WIDE);
    people(&id);
    with(|w| {
        w.o.settings.on = false;
        let i = w.say("c-lea", "", now(), say("Kommt das an?"));
        w.note("c-lea", &i).sent = Some(Sent { stage: Stage::Here, by: String::new(), why: "off".into() });
    });
    reload(&mut h);
    open_page(&mut h);
    assert_shows(&mut h, &["Freunde sind ausgeschaltet"]);
    tap(&mut h, "chat-c-lea");
    shot(&mut h, "off");
    let (title, _) = { let w = n0te_core::friends::sent(&Sent { stage: Stage::Here, by: String::new(), why: "off".into() }, "Lea", false); (w.title, w.text) };
    assert_shows(&mut h, &[title.as_str()]);
    click(&mut h, "Einschalten");
    assert_eq!(heard("set"), ["set", "on", "on"]);
    assert_not(&mut h, &["Freunde sind ausgeschaltet"]);
}

#[test]
fn things_from_a_friend_wait_for_a_tap() {
    let _t = turn();
    let (mut h, id) = start("files", WIDE);
    people(&id);
    let file = |name: &str, what: &str, state| Part::File { file: File { hash: name.into(), name: name.into(), size: 1_400_000, what: what.into(), pages: if what == "pdf" { 12 } else { 0 }, state, path: if state == FileState::Here { format!("/nowhere/{name}") } else { String::new() }, ..File::default() } };
    with(|w| {
        w.say("c-lea", "lea", now() - 9000, vec![file("Übung 4.pdf", "pdf", FileState::Offered)]);
        w.say("c-lea", "lea", now() - 8000, vec![file("setup.exe", "file", FileState::Here)]);
        w.say("c-lea", "lea", now() - 7000, vec![Part::Pen { json: r#"{"kind":"fineliner","color":3042262,"width":1.4,"dash":0}"#.into() }]);
    });
    reload(&mut h);
    open_page(&mut h);
    tap(&mut h, "chat-c-lea");
    assert_shows(&mut h, &["Übung 4.pdf", "Holen", "Sichern unter …"]);
    assert_not(&mut h, &["Öffnen"]);
    assert_eq!(times("fetch"), 0, "nothing comes by itself");
    shot(&mut h, "files");
    click(&mut h, "Holen");
    assert_eq!(heard("fetch")[3], "Übung 4.pdf");
    let pens = |h: &Harness| h.app.settings.bars.bars.iter().flat_map(|b| &b.buttons).filter(|b| b.pen.is_some()).count();
    let before = pens(&h);
    click(&mut h, "In die Leiste");
    assert_eq!(pens(&h), before + 1, "{:?}", h.app.status);
    // Someone who has to ask first: nothing shows before the tap.
    with(|w| w.o.friends[0].rules.send = false);
    reload(&mut h);
    assert_shows(&mut h, &["Lea möchte dir etwas schicken"]);
    assert_not(&mut h, &["setup.exe"]);
}

#[test]
fn news_are_quiet_in_the_open_conversation_only() {
    let _t = turn();
    let (mut h, id) = start("news", WIDE);
    people(&id);
    reload(&mut h);
    let msg = |chat: &str, name: &str, quiet| News::Message { chat: chat.into(), id: "z".into(), person: name.to_lowercase(), name: name.into(), title: String::new(), text: "Hallo".into(), quiet, ask: false, notebook: String::new(), sheet: String::new() };
    open_page(&mut h);
    tap(&mut h, "chat-c-lea");
    h.app.status = None;
    news(&mut h, msg("c-lea", "Lea", false));
    assert_eq!(h.app.status, None, "it is on the screen");
    news(&mut h, msg("c-jonas", "Jonas", true));
    assert_eq!(h.app.status, None, "muted");
    news(&mut h, msg("c-jonas", "Jonas", false));
    assert_eq!(h.app.status.as_deref(), Some("Jonas: Hallo"));
    news(&mut h, News::Typing { chat: "c-lea".into(), person: "lea".into(), name: "Lea".into(), label: "Seite 3".into() });
    assert_shows(&mut h, &["schreibt gerade auf Seite 3"]);
}

#[test]
fn a_friend_in_the_same_notebook_can_be_followed() {
    let _t = turn();
    let (mut h, id) = start("follow", WIDE);
    people(&id);
    reload(&mut h);
    open_nb(&mut h, &id);
    h.message(fm(F::Beside(true)));
    h.message(fm(F::Show(View::Chat("c-lea".into()))));
    let follow = |h: &Harness| n0te_desktop::friends::follow(&h.app, h.app.friends.friend("lea").unwrap()).map(|f| f.1);
    assert_eq!(follow(&h), None, "not there yet");
    // Somebody else who calls herself Lea is not her.
    h.app.guests = vec![n0te_desktop::live::Guest { invite: "x".into(), notebook: id.clone(), name: "Lea".into(), device: "node-other".into(), write: true }];
    assert_eq!(follow(&h), None);
    h.app.guests[0].device = "node-lea".into();
    assert_eq!(follow(&h), Some(false));
    settle(&mut h);
    shot(&mut h, "follow");
}

#[test]
fn the_study_room_shows_who_is_there_and_the_shared_things_once_the_engine_has_them() {
    let _t = turn();
    let (mut h, id) = start("study", WIDE);
    people(&id);
    reload(&mut h);
    open_page(&mut h);
    h.message(fm(F::Show(View::Study("g-ana".into()))));
    settle(&mut h);
    assert_shows(&mut h, &["Alex (du)", "Analysis, Seite 3", "Nicht da: Jonas"]);
    assert_not(&mut h, &["Aufgaben für heute"]);
    study_things();
    reload(&mut h);
    assert_shows(&mut h, &["18:42", "Weiter", "Aufgaben für heute"]);
    shot(&mut h, "study");
    // Everything goes to the engine, and shows as it comes back.
    let say = |h: &mut Harness, m: study::Msg| {
        h.message(fm(F::Study(m)));
        settle(h);
        reload(h);
    };
    let g = || "g-ana".to_string();
    say(&mut h, study::Msg::Do(g(), study::Do::Start(0)));
    assert_eq!(heard("study-timer"), ["study-timer", "g-ana", "start", "0"]);
    assert_shows(&mut h, &["Pause"]);
    say(&mut h, study::Msg::Do(g(), study::Do::Pause));
    assert_eq!(heard("study-timer")[2], "pause");
    say(&mut h, study::Msg::Do(g(), study::Do::Reset));
    assert_eq!(heard("study-timer")[2], "reset");
    assert_shows(&mut h, &["25:00", "Start"]);
    h.message(fm(F::Study(study::Msg::New(Some("Folien".into())))));
    say(&mut h, study::Msg::Add(g()));
    assert_eq!(heard("study-task"), ["study-task", "g-ana", "-", "Folien", "-", "off"]);
    let t = h.app.friends.group("g-ana").unwrap().study.as_ref().unwrap().tasks.iter().find(|t| t.text == "Folien").unwrap().clone();
    say(&mut h, study::Msg::Do(g(), study::Do::Set(StudyTask { person: "me".into(), done: true, ..t.clone() })));
    assert_eq!(heard("study-task")[1..], ["g-ana", t.id.as_str(), "Folien", "me", "on"]);
    h.message(fm(F::Menu(Menu::Task(g(), t.id.clone()), iced::Rectangle::new(iced::Point::new(500.0, 300.0), Size::new(80.0, 30.0)))));
    assert_shows(&mut h, &["Erledigt: Alex", "Wieder offen"]);
    say(&mut h, study::Msg::Do(g(), study::Do::Delete(t.id.clone())));
    assert_eq!(heard("study-task-delete"), ["study-task-delete", "g-ana", t.id.as_str()]);
}

/// A timer that was paused and three tasks, in the study room of "Analysis II".
fn study_things() {
    let task = |id: &str, text: &str, who: &str, done| StudyTask { id: id.into(), text: text.into(), person: who.to_lowercase(), name: who.into(), done, ..StudyTask::default() };
    let tasks = vec![task("1", "Aufgabe 3", "Lea", false), task("2", "Skript lesen", "", false), task("3", "Blatt drucken", "Jonas", true)];
    with(|w| w.o.groups[0].study = Some(Study { timer: StudyTimer { left: 1122, total: 1500, ..StudyTimer::default() }, tasks }));
}

fn devices() -> Vec<MyDevice> {
    let d = |id: &str, name: &str, days: u64| MyDevice { id: id.into(), name: name.into(), heard: true, added: now() - days * 86_400_000, ..MyDevice::default() };
    vec![MyDevice { this: true, online: true, ..d("d1", "Laptop", 300) }, d("d2", "Tablet", 200), d("d3", "Altes Tablet", 20)]
}

/// The own devices disagree: nothing is ticked beforehand, only what was ticked stays.
#[test]
fn own_devices_that_disagree_are_asked_about_with_nothing_ticked() {
    let _t = turn();
    let (mut h, id) = start("unclear", WIDE);
    people(&id);
    with(|w| (w.o.me.devices, w.o.unclear) = (devices(), devices()));
    reload(&mut h);
    open_page(&mut h);
    assert_shows(&mut h, &["Deine Geräte sind sich nicht einig", "Geräte auswählen"]);
    click(&mut h, "Geräte auswählen");
    assert_shows(&mut h, &["Welche davon gehören dir?", "Dieses Gerät", "Altes Tablet"]);
    assert!(h.app.friends.own_doubt.as_ref().unwrap().is_empty(), "nothing is ticked");
    assert_shows(&mut h, &["Was du nicht auswählst, wird für immer entfernt. Freunde, die von beidem gehört haben, vergleichen danach die vier Wörter noch einmal mit dir."]);
    shot(&mut h, "own-doubt");
    h.message(fm(F::OwnTick("d2".into())));
    // One that was never shown isn't told either.
    h.message(fm(F::OwnTick("gone".into())));
    // The lists change before the tap: what was on the screen counts, and stays there.
    with(|w| {
        w.o.me.devices.retain(|d| d.id != "d3");
        w.o.unclear.retain(|d| d.id != "d3");
    });
    reload(&mut h);
    assert_shows(&mut h, &["Altes Tablet"]);
    tap(&mut h, "own-settle");
    assert_eq!(heard("settle-devices"), ["settle-devices", "d1", "d2", "--", "d3"], "who was seen and not ticked is named");
    reload(&mut h);
    assert_not(&mut h, &["Welche davon gehören dir?", "Deine Geräte sind sich nicht einig"]);
    assert_eq!(h.app.friends.own_doubt, None);
}

/// Devices a lost one put on the list never go without a word.
#[test]
fn a_lost_device_asks_about_those_that_came_by_way_of_it() {
    use n0te_desktop::friends::Sure;
    let _t = turn();
    let (mut h, id) = start("brought", WIDE);
    people(&id);
    with(|w| {
        w.o.me.devices = devices();
        w.o.me.devices[1].brings = vec!["d3".into()];
    });
    reload(&mut h);
    open_page(&mut h);
    h.message(fm(F::Sure(Some(Sure::Device("d2".into())))));
    assert_shows(&mut h, &["Tablet entfernen?", "Welche hast du noch?", "Altes Tablet"]);
    assert!(h.app.friends.brought.1.is_empty(), "nothing is ticked");
    let w = n0te_core::friends::doubt("brought", "Tablet", "", false).unwrap();
    assert!(w.text.contains("Was du nicht auswählst, wird für immer entfernt."), "{}", w.text);
    assert_shows(&mut h, &[&w.text]);
    shot(&mut h, "brought");
    // Another one turns up meanwhile: asked again.
    with(|w| {
        w.o.me.devices.push(MyDevice { id: "d4".into(), name: "Windows-PC".into(), ..MyDevice::default() });
        w.o.me.devices[1].brings.push("d4".into());
    });
    reload(&mut h);
    h.message(fm(F::Keep("d3".into())));
    tap(&mut h, "yes");
    assert_eq!(times("remove-device"), 0);
    assert_shows(&mut h, &["Windows-PC"]);
    // Taken off elsewhere before the tap: still told as it was shown.
    with(|w| w.o.me.devices[1].brings.retain(|b| b != "d4"));
    reload(&mut h);
    assert_shows(&mut h, &["Windows-PC"]);
    tap(&mut h, "yes");
    assert_eq!(heard("remove-device"), ["remove-device", "d2", "d3", "--", "d4"]);
}

/// A double tap never confirms a list that has just changed: the button rests for a second.
#[test]
fn a_question_that_comes_back_changed_cannot_be_confirmed_by_the_same_double_tap() {
    use n0te_desktop::friends::Sure;
    let _t = turn();
    let (mut h, id) = start("double", WIDE);
    people(&id);
    with(|w| {
        w.o.me.devices = devices();
        w.o.me.devices[1].brings = vec!["d3".into()];
    });
    reload(&mut h);
    open_page(&mut h);
    let more = |d: &str| MyDevice { id: d.into(), name: format!("PC {d}"), ..MyDevice::default() };
    // A lost device. (The harness waits for tasks: here the one that wakes the button is held.)
    h.message(fm(F::Sure(Some(Sure::Device("d2".into())))));
    with(|w| {
        w.o.me.devices.push(more("d4"));
        w.o.me.devices[1].brings.push("d4".into());
    });
    reload(&mut h);
    drop(h.app.update(fm(F::Yes(true))));
    let at = h.app.friends.held.expect("the button rests");
    tap(&mut h, "yes");
    h.message(fm(F::Yes(true)));
    assert_eq!(times("remove-device"), 0, "neither the button nor a key");
    assert_shows(&mut h, &["PC d4"]);
    shot(&mut h, "brought-rests");
    // An older one's time doesn't end it.
    h.message(fm(F::Free(at - std::time::Duration::from_secs(1))));
    assert!(h.app.friends.held.is_some());
    h.message(fm(F::Free(at)));
    tap(&mut h, "yes");
    assert_eq!(heard("remove-device"), ["remove-device", "d2", "--", "d3", "d4"]);

    // "Welche davon gehören dir?"
    with(|w| (w.o.me.devices, w.o.unclear) = (devices(), devices()));
    reload(&mut h);
    h.message(fm(F::OwnAsk));
    with(|w| w.o.unclear.push(more("d5")));
    reload(&mut h);
    drop(h.app.update(fm(F::OwnSettle)));
    let at = h.app.friends.held.expect("the button rests");
    tap(&mut h, "own-settle");
    h.message(fm(F::OwnSettle));
    assert_eq!(times("settle-devices"), 0);
    h.message(fm(F::Free(at)));
    // By itself, after its second.
    with(|w| w.o.unclear.push(more("d6")));
    reload(&mut h);
    let before = std::time::Instant::now();
    tap(&mut h, "own-settle");
    assert!(before.elapsed().as_millis() >= 1000 && h.app.friends.held.is_none());
    assert_eq!(times("settle-devices"), 0);
    tap(&mut h, "own-settle");
    assert_eq!(heard("settle-devices")[1..3], ["d1", "--"]);
}

/// A device that is off already may be the very one that was lost: shown apart, and nothing
/// happens to it unless it was ticked by hand.
#[test]
fn a_device_that_is_off_already_stays_off_unless_it_is_ticked_by_hand() {
    use n0te_desktop::friends::Sure;
    let _t = turn();
    let off = OffDevice { id: "d8".into(), name: "Handy".into(), added: now() - 40 * 86_400_000 };
    let begin = |tag: &str, brings: &[&str]| {
        let (mut h, id) = start(tag, WIDE);
        people(&id);
        with(|w| {
            w.o.me.devices = devices();
            w.o.me.devices[1].brings = brings.iter().map(|b| b.to_string()).collect();
            w.o.me.devices[1].brings_off = vec![off.clone()];
        });
        reload(&mut h);
        open_page(&mut h);
        h.message(fm(F::Sure(Some(Sure::Device("d2".into())))));
        assert_shows(&mut h, &["Schon entfernt", "Wurde schon entfernt. Nur ankreuzen, wenn du es in der Hand hast.", "Handy"]);
        assert!(h.app.friends.brought.1.is_empty(), "nothing is ticked");
        h
    };
    let there = || with(|w| w.o.me.devices.iter().map(|d| d.id.clone()).collect::<Vec<_>>());
    // Only the other one is ticked: this one stays off.
    let mut h = begin("off-stays", &["d3", "d8"]);
    assert_shows(&mut h, &["Welche hast du noch?", "Altes Tablet"]);
    shot(&mut h, "brought-off");
    h.message(fm(F::Keep("d3".into())));
    tap(&mut h, "yes");
    assert_eq!(heard("remove-device"), ["remove-device", "d2", "d3", "--", "d8"]);
    assert_eq!(there(), ["d1", "d3"]);
    // Nothing ticked, and only such a one: no question about others.
    let mut h = begin("off-alone", &["d8"]);
    assert_not(&mut h, &["Welche hast du noch?"]);
    tap(&mut h, "yes");
    assert_eq!(heard("remove-device"), ["remove-device", "d2", "--", "d8"]);
    // Ticked by hand: it comes back.
    let mut h = begin("off-back", &["d8"]);
    tap(&mut h, "own-d8");
    tap(&mut h, "yes");
    assert_eq!(heard("remove-device"), ["remove-device", "d2", "d8", "--"]);
    assert!(there().contains(&"d8".to_string()));
    // Ticked while it still was on the list, then taken off elsewhere: the tick is gone.
    let (mut h, id) = start("off-meanwhile", WIDE);
    people(&id);
    with(|w| {
        w.o.me.devices = devices();
        w.o.me.devices[1].brings = vec!["d3".into()];
    });
    reload(&mut h);
    open_page(&mut h);
    h.message(fm(F::Sure(Some(Sure::Device("d2".into())))));
    tap(&mut h, "own-d3");
    with(|w| {
        let d = w.o.me.devices.remove(2);
        w.o.me.devices[1].brings_off = vec![OffDevice { id: d.id, name: d.name, added: d.added }];
    });
    reload(&mut h);
    tap(&mut h, "yes");
    assert_eq!(times("remove-device"), 0, "asked again");
    assert_shows(&mut h, &["Schon entfernt", "Altes Tablet"]);
    tap(&mut h, "yes");
    assert_eq!(heard("remove-device"), ["remove-device", "d2", "--", "d3"]);
    // One the list knows nothing about has no row: it isn't said to have been seen.
    let (mut h, id) = start("off-unseen", WIDE);
    people(&id);
    with(|w| {
        w.o.me.devices = devices();
        w.o.me.devices[1].brings = vec!["d3".into(), "d9".into()];
    });
    reload(&mut h);
    open_page(&mut h);
    h.message(fm(F::Sure(Some(Sure::Device("d2".into())))));
    tap(&mut h, "yes");
    assert_eq!(heard("remove-device"), ["remove-device", "d2", "--", "d3"]);
}

/// Another own device took one off: sync rests until it is answered. "Nein" asks about every own
/// device, or those not named would go for good.
#[test]
fn sync_rests_until_it_is_said_whether_a_removed_device_was_right() {
    let _t = turn();
    let (mut h, id) = start("paused", WIDE);
    people(&id);
    let phone = PausedDevice { id: "d7".into(), name: "Handy".into(), by: "Altes Tablet".into() };
    with(|w| (w.o.me.devices, w.o.paused) = (devices(), vec![phone.clone()]));
    reload(&mut h);
    open_page(&mut h);
    assert_shows(&mut h, &["Handy wurde von Altes Tablet entfernt. Stimmt das?"]);
    shot(&mut h, "paused");
    tap(&mut h, "paused-no-d7");
    assert_eq!(times("paused-answer"), 0);
    assert_shows(&mut h, &["Welche davon gehören dir?", "Handy", "Tablet", "Altes Tablet"]);
    assert!(h.app.friends.own_doubt.as_ref().unwrap().is_empty(), "nothing is ticked");
    shot(&mut h, "paused-no");
    tap(&mut h, "own-d7");
    // One that turned up since the question came isn't decided about unseen.
    with(|w| w.o.paused.push(PausedDevice { id: "d6".into(), name: "Windows-PC".into(), by: String::new() }));
    // One that was ticked, goes and comes back isn't ticked beforehand.
    tap(&mut h, "own-d3");
    let old = with(|w| w.o.me.devices.pop().unwrap());
    reload(&mut h);
    tap(&mut h, "own-settle");
    assert_eq!(times("settle-devices"), 0);
    with(|w| w.o.me.devices.push(old));
    reload(&mut h);
    tap(&mut h, "own-settle");
    assert_eq!(times("settle-devices"), 0);
    assert_eq!(h.app.friends.own_doubt.as_ref().unwrap().iter().collect::<Vec<_>>(), ["d7"]);
    tap(&mut h, "own-settle");
    let said = heard("settle-devices");
    let cut = said.iter().position(|x| x == "--").unwrap();
    let (mut mine, mut others) = (said[1..cut].to_vec(), said[cut + 1..].to_vec());
    mine.sort();
    others.sort();
    assert_eq!((mine, others), (vec!["d1".to_string(), "d7".into()], vec!["d2".to_string(), "d3".into(), "d6".into()]), "all others go");
    // The lists disagree as well: one question, each device once.
    with(|w| (w.o.me.devices, w.o.unclear, w.o.paused) = (devices(), devices(), vec![phone.clone(), PausedDevice { id: "d3".into(), name: "Altes Tablet".into(), by: "Tablet".into() }]));
    reload(&mut h);
    assert_shows(&mut h, &["Deine Geräte sind sich nicht einig"]);
    assert_not(&mut h, &["Handy wurde von Altes Tablet entfernt. Stimmt das?"]);
    shot(&mut h, "paused-unclear");
    assert_eq!(h.app.friends.in_question().iter().map(|d| d.0.as_str()).collect::<Vec<_>>(), ["d1", "d2", "d3", "d7"]);
    with(|w| w.o.unclear.clear());
    // Yes: unpaired.
    with(|w| w.o.paused = vec![phone.clone()]);
    reload(&mut h);
    tap(&mut h, "paused-yes-d7");
    assert_eq!(heard("paused-answer"), ["paused-answer", "d7", "yes"]);
    // In the list of devices, and without a profile here too, where "no" just goes on.
    with(|w| {
        w.o = Default::default();
        w.o.paused = vec![PausedDevice { name: "Tablet".into(), ..phone.clone() }];
    });
    reload(&mut h);
    h.message(Message::ShowSettings(true));
    h.message(Message::SettingsUi(n0te_desktop::settings_ui::Msg::Section(n0te_desktop::settings_ui::Section::Devices)));
    settle(&mut h);
    assert_shows(&mut h, &["Abgleich ruht", "Tablet wurde von Altes Tablet entfernt. Stimmt das?"]);
    let asked = h.bounds_of(n0te_desktop::friends::id("paused-yes-d7")).unwrap();
    assert!(asked.y + asked.height < 860.0, "seen without scrolling: {asked:?}");
    shot(&mut h, "paused-settings");
    h.message(fm(F::Paused("d7".into(), false)));
    settle(&mut h);
    assert_eq!(heard("paused-answer"), ["paused-answer", "d7", "no"]);
}

/// What removing a device did stays to be read until it is confirmed.
#[test]
fn a_removed_device_is_told_about_until_it_was_read() {
    let _t = turn();
    let (mut h, id) = start("removed-notice", WIDE);
    people(&id);
    let r = Removed { id: "d2".into(), name: "Tablet".into(), others: vec!["Handy".into()], unpaired: true, cloud: true };
    with(|w| (w.o.removed, w.o.newer_own) = (vec![r.clone()], true));
    reload(&mut h);
    open_page(&mut h);
    let title = n0te_core::friends::removed(&r, false).title;
    assert_shows(&mut h, &[title.as_str(), "Ein anderes Gerät ist neuer"]);
    shot(&mut h, "removed-notice");
    tap(&mut h, "read-d2");
    assert_eq!(heard("removed-read"), ["removed-read", "d2"]);
    reload(&mut h);
    assert_not(&mut h, &[title.as_str()]);
}

/// The settings' list of devices takes the others along too: so it asks the same.
#[test]
fn removing_a_paired_device_asks_about_those_it_let_in() {
    use n0te_desktop::friends::Sure;
    use n0te_desktop::settings_ui::Msg as S;
    let _t = turn();
    let (mut h, id) = start("unpair", WIDE);
    people(&id);
    with(|w| {
        w.o.me.devices = devices();
        w.o.me.devices[1].node = "tab".into();
    });
    reload(&mut h);
    h.message(Message::ShowSettings(true));
    h.message(Message::SettingsUi(S::Remove(Some("tab".into()))));
    assert_eq!(h.app.friends.sure, None, "it let nobody in: as ever");
    h.message(Message::SettingsUi(S::Remove(None)));
    with(|w| w.o.me.devices[1].brings = vec!["d3".into()]);
    reload(&mut h);
    h.message(Message::SettingsUi(S::Remove(Some("tab".into()))));
    assert_eq!(h.app.friends.sure, Some(Sure::Device("d2".into())));
    assert_shows(&mut h, &["Welche hast du noch?", "Altes Tablet"]);
}

/// "Hier neu anfangen" only where what is there can't be used any more.
#[test]
fn starting_anew_is_offered_for_a_damaged_or_too_old_folder_only() {
    let _t = turn();
    let (mut h, id) = start("anew", WIDE);
    people(&id);
    open_page(&mut h);
    for (trouble, anew) in [("key", true), ("old", true), ("newer", false), ("disk", false), ("busy", false), ("something", false)] {
        with(|w| w.o.trouble = trouble.into());
        reload(&mut h);
        let title = n0te_core::friends::trouble(trouble, false).title;
        assert_shows(&mut h, &[title.as_str()]);
        if anew { assert_shows(&mut h, &["Hier neu anfangen"]) } else { assert_not(&mut h, &["Hier neu anfangen"]) }
    }
}

/// "Nur entfernen": the conversation stays, to read and to delete.
#[test]
fn the_conversation_with_a_removed_friend_stays_until_it_is_deleted() {
    use n0te_desktop::friends::Sure;
    let _t = turn();
    let (mut h, id) = start("former", WIDE);
    people(&id);
    reload(&mut h);
    open_page(&mut h);
    h.message(fm(F::Sure(Some(Sure::Remove("lea".into())))));
    tap(&mut h, "yes");
    reload(&mut h);
    assert_shows(&mut h, &["Kein Freund mehr"]);
    assert!(h.app.friends.targets().iter().all(|t| t.0 != "c-lea"));
    h.message(fm(F::Show(View::Chat("c-lea".into()))));
    settle(&mut h);
    assert_shows(&mut h, &["Hast du Aufgabe 3 schon?", "Nur noch zum Nachlesen.", "Gespräch löschen"]);
    shot(&mut h, "former");
    click(&mut h, "Gespräch löschen");
    tap(&mut h, "yes");
    assert_eq!(heard("chat-delete"), ["chat-delete", "c-lea"]);
    reload(&mut h);
    assert_eq!(h.app.friends.view, View::List);
    assert_not(&mut h, &["Kein Freund mehr"]);
}

/// Who was only invited isn't a member yet.
#[test]
fn who_was_only_invited_is_called_so_and_not_counted() {
    let _t = turn();
    let (mut h, id) = start("waiting", WIDE);
    people(&id);
    with(|w| w.o.groups[0].members[2].waiting = true);
    study_things();
    reload(&mut h);
    open_page(&mut h);
    h.message(fm(F::Show(View::Group("g-ana".into()))));
    assert_shows(&mut h, &["eingeladen", "2 Personen"]);
    shot(&mut h, "invited");
    h.message(fm(F::Show(View::Study("g-ana".into()))));
    assert_not(&mut h, &["Nicht da: Jonas"]);
}

#[test]
fn settings_explain_each_switch() {
    let _t = turn();
    let (mut h, id) = start("settings", WIDE);
    people(&id);
    with(|w| {
        w.o.ways.relays = vec![RelayRow { name: "wss://relay.example".into(), state: "line".into(), ..RelayRow::default() }];
        w.o.twin = Some(Twin { device: "d9".into(), device_name: "Windows-PC".into(), name: "Alex".into(), friends: 2 });
    });
    reload(&mut h);
    h.message(Message::ShowSettings(true));
    h.message(Message::SettingsUi(n0te_desktop::settings_ui::Msg::Section(n0te_desktop::settings_ui::Section::Devices)));
    settle(&mut h);
    assert_shows(&mut h, &["Auf Windows-PC sind andere Freunde", "Du bei Freunden"]);
    let why = n0te_core::friends::switch("relays", false).unwrap();
    h.message(fm(F::Settings(n0te_desktop::friends::settings::Msg::Why("relays"))));
    settle(&mut h);
    assert_shows(&mut h, &[why.text.as_str()]);
    h.message(fm(F::Settings(n0te_desktop::friends::settings::Msg::Switch("relays", false))));
    settle(&mut h);
    assert_eq!(heard("set"), ["set", "relays", "off"]);
    h.message(fm(F::Settings(n0te_desktop::friends::settings::Msg::Open(Some(n0te_desktop::friends::Sub::Safe)))));
    settle(&mut h);
    assert_shows(&mut h, &["Auf diesem Gerät", "Verlorenes Gerät"]);
}

/// Every screen in five designs, and narrow; to be looked at.
#[test]
fn pictures_of_every_screen() {
    let _t = turn();
    let (mut h, id) = start("pictures", WIDE);
    people(&id);
    with(|w| {
        w.o.ways.relays = vec![RelayRow { name: "wss://relay.example".into(), state: "line".into(), ..RelayRow::default() }, RelayRow { name: "wss://zwei.example".into(), state: "rests".into(), until: now() + 900_000, ..RelayRow::default() }];
        w.o.friends[1].heard = false;
        let late = w.say("c-jonas", "", now() - 60_000, say("Kannst du mir die Lösung zeigen?"));
        w.note("c-jonas", &late).sent = Some(Sent { stage: Stage::Late, ..Sent::default() });
    });
    reload(&mut h);
    let designs = ["nothing", "light", "sepia", "night", "terminal", "skizzenbuch", "werkbank", "morgenzeitung", "arcade", "aquarell", "glas"];
    let views: [(&str, View); 9] = [
        ("list", View::List),
        ("chat", View::Chat("c-lea".into())),
        ("group-chat", View::Chat("g-ana".into())),
        ("person", View::Person("lea".into())),
        ("rules", View::Rules("lea".into())),
        ("add", View::Add),
        ("group", View::Group("g-ana".into())),
        ("new-group", View::NewGroup),
        ("study", View::Study("g-ana".into())),
    ];
    study_things();
    reload(&mut h);
    for d in designs {
        h.message(Message::SetTheme(d));
        open_page(&mut h);
        for (n, v) in &views {
            h.message(fm(F::Show(v.clone())));
            shot(&mut h, &format!("{d}-{n}"));
        }
        h.message(Message::ShowSettings(true));
        h.message(Message::SettingsUi(n0te_desktop::settings_ui::Msg::Section(n0te_desktop::settings_ui::Section::Devices)));
        for (n, s) in [("settings", None), ("settings-me", Some(n0te_desktop::friends::Sub::Me)), ("settings-relays", Some(n0te_desktop::friends::Sub::Relays)), ("settings-safe", Some(n0te_desktop::friends::Sub::Safe))] {
            h.message(fm(F::Settings(n0te_desktop::friends::settings::Msg::Open(s))));
            settle(&mut h);
            // (To the friends' card, below the devices.)
            h.scroll(iced::Point::new(620.0, 500.0), 0.0, -680.0);
            shot(&mut h, &format!("{d}-{n}"));
        }
        h.message(fm(F::Settings(n0te_desktop::friends::settings::Msg::Open(None))));
        h.message(Message::ShowSettings(false));
    }
    h.message(Message::SetTheme("nothing"));
}

#[test]
fn pictures_in_a_narrow_window() {
    let _t = turn();
    let (mut h, id) = start("narrow", Size::new(560.0, 820.0));
    people(&id);
    reload(&mut h);
    open_page(&mut h);
    for (n, v) in [("list", View::List), ("chat", View::Chat("c-lea".into())), ("add", View::Add), ("person", View::Person("lea".into())), ("study", View::Study("g-ana".into()))] {
        h.message(fm(F::Show(v)));
        shot(&mut h, &format!("narrow-{n}"));
    }
    open_nb(&mut h, &id);
    h.message(fm(F::Show(View::Chat("c-lea".into()))));
    h.message(fm(F::Beside(true)));
    shot(&mut h, "narrow-beside");
    h.message(fm(F::Give(give::Msg::Share)));
    shot(&mut h, "narrow-share");
}

/// The small menus and cards, in two designs.
#[test]
fn pictures_of_the_menus() {
    use n0te_desktop::friends::Sure;
    let _t = turn();
    let (mut h, id) = start("menus", WIDE);
    people(&id);
    let m = with(|w| {
        let i = w.say("c-lea", "", now(), say("Liegt das schon bei dir?"));
        w.note("c-lea", &i).sent = Some(Sent { stage: Stage::Late, ..Sent::default() });
        i
    });
    reload(&mut h);
    let at = iced::Rectangle::new(iced::Point::new(900.0, 330.0), Size::new(40.0, 30.0));
    for d in ["nothing", "sepia", "skizzenbuch"] {
        h.message(Message::SetTheme(d));
        open_nb(&mut h, &id);
        h.message(fm(F::Beside(true)));
        h.message(fm(F::Show(View::Chat("c-lea".into()))));
        for (n, menu) in [("attach", Menu::Attach("c-lea".into())), ("chat", Menu::Chat("c-lea".into())), ("group", Menu::Chat("g-ana".into())), ("note", Menu::Note("c-lea".into(), m.clone())), ("sent", Menu::Sent("c-lea".into(), m.clone()))] {
            h.message(fm(F::Menu(menu, at)));
            shot(&mut h, &format!("menu-{d}-{n}"));
        }
        assert_shows(&mut h, &["Beim nächsten Treffen", "Dafür müssen sich eure Geräte direkt verbinden können."]);
        h.message(fm(F::CloseMenu));
        h.message(fm(F::Give(give::Msg::Page(None))));
        shot(&mut h, &format!("menu-{d}-give"));
        h.message(fm(F::Give(give::Msg::Close)));
        h.message(Message::Back);
        h.message(fm(F::Sure(Some(Sure::Remove("lea".into())))));
        shot(&mut h, &format!("menu-{d}-remove"));
        h.message(fm(F::Sure(None)));
        with(|w| w.o.unclear = devices());
        reload(&mut h);
        h.message(fm(F::OwnAsk));
        h.message(fm(F::OwnTick("d2".into())));
        open_page(&mut h);
        h.message(fm(F::Show(View::List)));
        shot(&mut h, &format!("menu-{d}-own-doubt"));
        assert_shows(&mut h, &["Welche davon gehören dir?", "Diese sind meine"]);
        with(|w| w.o.unclear.clear());
        reload(&mut h);
    }
    h.message(Message::SetTheme("nothing"));
}

/// The bar's "Freunde" (and so a sequence's step) opens the pane and closes it again.
#[test]
fn the_bars_button_opens_and_closes_the_conversations() {
    let _t = turn();
    let (mut h, id) = start("toggle", WIDE);
    people(&id);
    reload(&mut h);
    open_nb(&mut h, &id);
    for on in [true, false, true] {
        let _ = n0te_desktop::friends::toggle(&mut h.app);
        settle(&mut h);
        assert_eq!(h.app.friends.beside, on);
    }
    assert_shows(&mut h, &["Lea", "Jonas"]);
}

#[test]
fn everything_is_there_in_english() {
    use n0te_desktop::i18n::{self, Lang};
    let _t = turn();
    let (mut h, id) = start("english", WIDE);
    people(&id);
    reload(&mut h);
    i18n::set(Lang::En);
    open_page(&mut h);
    shot(&mut h, "english-list");
    h.message(fm(F::Show(View::Add)));
    assert_shows(&mut h, &["Add a friend"]);
    assert_not(&mut h, &["Freund hinzufügen", "Du hast einen Code bekommen?", "Link kopieren", "Einfügen", "Für eine Person, 7 Tage gültig."]);
    shot(&mut h, "english-add");
    h.message(fm(F::Show(View::Rules("lea".into()))));
    assert_not(&mut h, &["Was Lea darf", "Was Lea sieht", "Sieht, ob ich da bin", "Darf mir Sachen schicken", "Stumm"]);
    shot(&mut h, "english-rules");
    i18n::set(Lang::De);
}

/// "Seiten …": the page picker hands them to the conversation instead of making a PDF.
#[test]
fn picked_pages_go_along() {
    use n0te_desktop::share_map::{Msg as S, Preset};
    let _t = turn();
    let (mut h, id) = start("pages", WIDE);
    people(&id);
    reload(&mut h);
    open_nb(&mut h, &id);
    h.message(fm(F::Beside(true)));
    h.message(fm(F::Show(View::Chat("c-lea".into()))));
    h.message(fm(F::Chat(chat::Msg::Pages("c-lea".into()))));
    settle(&mut h);
    h.message(Message::ShareMap(S::Preset(Preset::None)));
    let s = sheet(&h);
    h.message(Message::ShareMap(S::Tap(s)));
    shot(&mut h, "pages");
    assert_not(&mut h, &["So wird das PDF", "1 exportieren"]);
    click(&mut h, "1 anhängen");
    settle(&mut h);
    assert!(h.app.share_map.is_none());
    let Part::File { file } = &h.app.friends.drafts["c-lea"].parts[0] else { panic!("a file") };
    assert_eq!((file.what.as_str(), file.pages), ("sheets", 1));
    assert!(std::fs::metadata(&file.path).unwrap().len() > 0);
    // Closed without picking: the next export is an export again.
    h.message(fm(F::Chat(chat::Msg::Pages("c-lea".into()))));
    h.message(Message::ShareMap(S::Close));
    assert_eq!(h.app.friends.pages_for, None);
}

/// A real code has about 750 characters: its QR fits the card and a camera reads it off the screen.
#[test]
fn a_real_friends_code_can_be_scanned_off_the_screen() {
    let _t = turn();
    let code = format!("n0te://friend/{}", "aB3_xY-9Qz".repeat(74));
    for (name, size) in [("wide", WIDE), ("narrow", Size::new(560.0, 820.0))] {
        let (mut h, id) = start(&format!("qr-{name}"), size);
        people(&id);
        with(|w| w.code = code.clone());
        reload(&mut h);
        open_page(&mut h);
        h.message(fm(F::Show(View::Add)));
        shot(&mut h, &format!("qr-{name}"));
        let pic = image::open(shots().join(format!("qr-{name}.png"))).unwrap().to_luma8();
        let read = n0te_desktop::webcam::decode(pic.as_raw(), pic.width() as usize, pic.height() as usize);
        assert_eq!(read.as_deref(), Some(code.as_str()), "{name}");
    }
    with(|w| w.code.clear());
}

#[test]
fn removing_a_friend_keeps_the_conversation_unless_asked() {
    use n0te_desktop::friends::Sure;
    let _t = turn();
    let (mut h, id) = start("remove", WIDE);
    people(&id);
    reload(&mut h);
    open_page(&mut h);
    h.message(fm(F::Sure(Some(Sure::Remove("lea".into())))));
    assert_shows(&mut h, &["Lea entfernen?", "Euer Gespräch kann hier bleiben oder gleich mit gelöscht werden.", "Mit Gespräch", "Nur entfernen"]);
    tap(&mut h, "yes");
    assert_eq!(heard("remove"), ["remove", "lea", ""], "the conversation stays");
}

/// The page in view in the window: its left and right edge, and its zoom.
fn page_edges(h: &Harness) -> (f32, f32, f32) {
    let Screen::Notebook(o) = &h.app.screen else { panic!("no notebook") };
    let (c, r) = (o.camera, o.pages.pages[0].placed.rect);
    (c.origin.x + (r.x0 - c.x) * c.zoom, c.origin.x + (r.x1 - c.x) * c.zoom, c.zoom)
}

fn outline_shows(h: &Harness) -> bool {
    let Screen::Notebook(o) = &h.app.screen else { panic!("no notebook") };
    o.sidebar
}

fn chat_beside(h: &mut Harness, on: bool) {
    h.message(fm(F::Beside(on)));
    if on {
        h.message(fm(F::Show(View::Chat("c-lea".into()))));
    }
    settle(h);
    settle(h);
}

/// The outline and a conversation: the page lies between them, and as before once it is closed.
#[test]
fn the_page_lies_between_the_outline_and_the_conversation() {
    let _t = turn();
    let (mut h, id) = start("between", WIDE);
    people(&id);
    reload(&mut h);
    open_nb(&mut h, &id);
    settle(&mut h);
    let before = page_edges(&h);
    chat_beside(&mut h, true);
    assert!(outline_shows(&h));
    let outline = 10.0 + n0te_desktop::sidebar::WIDTH;
    let chat = h.bounds_of(n0te_desktop::friends::id("beside")).unwrap().x;
    let (l, r, _) = page_edges(&h);
    assert!(l >= outline && r <= chat, "{l} … {r} between {outline} and {chat}");
    shot(&mut h, "between");
    chat_beside(&mut h, false);
    let after = page_edges(&h);
    assert!((after.0 - before.0).abs() < 2.0 && (after.2 - before.2).abs() < 0.001, "{before:?} … {after:?}");
    // A jump out of the conversation doesn't put the page under the outline either.
    chat_beside(&mut h, true);
    let last = { let Screen::Notebook(o) = &h.app.screen else { panic!() }; o.pages.pages.iter().rfind(|p| p.placed.side == 0 && !p.placed.is_board()).unwrap().placed.sheet_id.clone() };
    h.message(fm(F::Chat(chat::Msg::Jump(id.clone(), last, vec![]))));
    settle(&mut h);
    let (l, r, _) = page_edges(&h);
    assert!(l >= outline && r <= chat, "after a jump: {l} … {r}");
}

/// Too narrow for both: the outline folds and comes back; the saved choice stays as it is.
#[test]
fn the_outline_makes_room_for_the_conversation_and_comes_back() {
    let _t = turn();
    let (mut h, id) = start("room", Size::new(1100.0, 820.0));
    people(&id);
    reload(&mut h);
    open_nb(&mut h, &id);
    assert!(outline_shows(&h));
    chat_beside(&mut h, true);
    assert!(!outline_shows(&h));
    assert!(h.app.sidebar, "the choice for the next notebook stays");
    let chat = h.bounds_of(n0te_desktop::friends::id("beside")).unwrap().x;
    let (l, r, _) = page_edges(&h);
    assert!(l >= 0.0 && r <= chat, "{l} … {r}");
    shot(&mut h, "between-narrow");
    chat_beside(&mut h, false);
    assert!(outline_shows(&h) && h.app.sidebar);
    // Closed by hand meanwhile: it stays closed.
    chat_beside(&mut h, true);
    h.message(Message::ToggleSidebar);
    h.message(Message::ToggleSidebar);
    settle(&mut h);
    assert!(!outline_shows(&h));
    chat_beside(&mut h, false);
    assert!(!outline_shows(&h) && !h.app.sidebar);
}

// --- friends inside the notebook -----------------------------------------------------------------

fn message(chat: &str, person: &str, name: &str, title: &str, text: &str) -> News {
    News::Message { chat: chat.into(), id: "z".into(), person: person.into(), name: name.into(), title: title.into(), text: text.into(), quiet: false, ask: false, notebook: String::new(), sheet: String::new() }
}

/// Something arrives for real: in the conversation, unread, and told.
fn arrives(h: &mut Harness, chat: &str, person: &str, name: &str, title: &str, text: &str) -> String {
    let id = with(|w| {
        let i = w.say(chat, person, now(), say(text));
        match w.o.chats.iter_mut().find(|r| r.chat == chat) {
            Some(r) => r.unread += 1,
            None => w.o.chats.push(n0te_core::friends::ChatRow { chat: chat.into(), unread: 1, ..Default::default() }),
        }
        i
    });
    news(h, message(chat, person, name, title, text));
    id
}

fn there(h: &mut Harness, name: &str) -> bool {
    h.bounds_of(n0te_desktop::friends::id(name)).is_some()
}

fn second(h: &mut Harness) {
    let t = n0te_desktop::friends::tick(&mut h.app);
    h.task(t);
    settle(h);
}

/// Presents the active notebook, or stops.
fn present(h: &mut Harness, on: bool) {
    h.message(Message::Slides(if on { n0te_desktop::slides::Msg::Start(true) } else { n0te_desktop::slides::Msg::Stop(false) }));
    settle(h);
}

#[test]
fn a_round_button_in_the_notebook_leads_to_the_last_conversation() {
    let _t = turn();
    let (mut h, id) = start("chip", WIDE);
    open_nb(&mut h, &id);
    assert!(!there(&mut h, "chip"), "nobody there yet");
    people(&id);
    reload(&mut h);
    assert!(there(&mut h, "chip"));
    arrives(&mut h, "g-ana", "lea", "Lea", "Analysis II", "Um drei?");
    let b = h.bounds_of(n0te_desktop::friends::id("chip")).unwrap();
    assert!(b.x > 900.0 && b.y > 780.0, "beside the chips: {b:?}");
    assert!((b.width - n0te_desktop::friends::quick::chip_w(&h.app)).abs() < 3.0, "as wide as the pen's gap: {b:?}");
    tap(&mut h, "chip");
    assert_eq!(h.app.friends.view, View::Chat("g-ana".into()));
    assert!(h.app.friends.beside && !there(&mut h, "chip"), "the panel is there instead");
    assert_eq!(heard("read")[1], "g-ana");
    h.message(fm(F::Beside(false)));
    settle(&mut h);
    assert!(there(&mut h, "chip"));
    present(&mut h, true);
    assert!(n0te_desktop::friends::presenting(&h.app) && !there(&mut h, "chip"));
    present(&mut h, false);
    h.message(fm(F::Settings(n0te_desktop::friends::settings::Msg::Chip(false))));
    settle(&mut h);
    assert!(!there(&mut h, "chip"), "switched off");
    let kept = n0te_desktop::settings::Settings::parse(&h.app.settings.text());
    assert!(!kept.friends_chip && n0te_desktop::settings::Settings::parse("").friends_chip);
}

#[test]
fn a_message_shows_over_the_page_and_is_answered_there() {
    let _t = turn();
    let (mut h, id) = start("quick", WIDE);
    people(&id);
    reload(&mut h);
    open_nb(&mut h, &id);
    h.app.status = None;
    arrives(&mut h, "c-lea", "lea", "Lea", "", "Kommst du mit in die Mensa?");
    assert_eq!(h.app.status, None, "in place of the line at the bottom");
    assert_shows(&mut h, &["Kommst du mit in die Mensa?", "Antworten"]);
    shot(&mut h, "quick");
    // Put away: not read. The next one is there again, another conversation takes its place.
    tap(&mut h, "quick-close");
    assert!(!there(&mut h, "quick"));
    assert_eq!((times("read"), h.app.friends.unread()), (0, 1));
    arrives(&mut h, "c-lea", "lea", "Lea", "", "Oder später?");
    arrives(&mut h, "g-ana", "lea", "Lea", "Analysis II", "Um drei?");
    assert_shows(&mut h, &["Lea in Analysis II", "Um drei?"]);
    assert_not(&mut h, &["Oder später?"]);
    // Unfolded: read, the last messages, and it keeps what is written there.
    tap(&mut h, "quick-close");
    arrives(&mut h, "c-lea", "lea", "Lea", "", "Halb eins?");
    tap(&mut h, "quick-answer");
    assert_eq!(heard("read")[1], "c-lea");
    assert_shows(&mut h, &["Halb eins?", "Oder später?", "Ja", "Nein", "Gleich", "Danke"]);
    write(&mut h, "quick-field", "Ich komme");
    assert_eq!(h.app.friends.drafts["c-lea"].text.text().trim_end(), "Ich komme", "the conversation's own draft");
    arrives(&mut h, "c-jonas", "jonas", "Jonas", "", "Hast du kurz Zeit?");
    assert_eq!(h.app.friends.quick.as_ref().unwrap().chat, "c-lea");
    assert_eq!(h.app.status.as_deref(), Some("Jonas: Hast du kurz Zeit?"));
    shot(&mut h, "quick-open");
    h.press(iced::keyboard::key::Named::Enter);
    settle(&mut h);
    assert!(heard("send")[2].contains("Ich komme"));
    tap(&mut h, "quick-Danke");
    assert!(heard("send")[2].contains("Danke"));
    assert_shows(&mut h, &["Ich komme", "Danke"]);
    // A tap on it: the panel.
    tap(&mut h, "quick-open");
    assert!(!there(&mut h, "quick") && h.app.friends.beside);
    assert_eq!(h.app.friends.view, View::Chat("c-lea".into()));
    h.app.status = None;
    arrives(&mut h, "c-lea", "lea", "Lea", "", "Bis gleich");
    assert!(!there(&mut h, "quick") && h.app.status.is_none(), "it is on the screen");
}

#[test]
fn a_message_goes_by_itself_and_never_onto_the_slides() {
    use std::time::Instant;
    let _t = turn();
    let (mut h, id) = start("quick-time", WIDE);
    people(&id);
    reload(&mut h);
    open_nb(&mut h, &id);
    let old = || Instant::now().checked_sub(n0te_desktop::friends::quick::STAYS).unwrap();
    arrives(&mut h, "c-lea", "lea", "Lea", "", "Hallo");
    second(&mut h);
    assert!(there(&mut h, "quick"), "not yet");
    // The pointer on it holds it.
    let b = h.bounds_of(n0te_desktop::friends::id("quick")).unwrap();
    h.move_to(b.center());
    settle(&mut h);
    h.app.friends.quick.as_mut().unwrap().since = old();
    second(&mut h);
    assert!(there(&mut h, "quick"));
    h.move_to(iced::Point::new(300.0, 300.0));
    settle(&mut h);
    h.app.friends.quick.as_mut().unwrap().since = old();
    second(&mut h);
    assert!(!there(&mut h, "quick"));
    // Unfolded it stays until it is answered.
    arrives(&mut h, "c-lea", "lea", "Lea", "", "Noch da?");
    tap(&mut h, "quick-answer");
    h.move_to(iced::Point::new(300.0, 300.0));
    settle(&mut h);
    h.app.friends.quick.as_mut().unwrap().since = old();
    second(&mut h);
    assert!(there(&mut h, "quick"));
    tap(&mut h, "quick-Ja");
    h.move_to(iced::Point::new(300.0, 300.0));
    settle(&mut h);
    h.app.friends.quick.as_mut().unwrap().since = old();
    second(&mut h);
    assert!(!there(&mut h, "quick"));
    // An own message is being changed: the panel, not the card's field.
    let m = with(|w| w.threads["c-lea"].last().unwrap().id.clone());
    h.message(fm(F::Chat(chat::Msg::Change("c-lea".into(), m))));
    arrives(&mut h, "c-lea", "lea", "Lea", "", "Und jetzt?");
    tap(&mut h, "quick-answer");
    assert!(h.app.friends.beside && h.app.friends.drafts["c-lea"].edit.is_some());
    h.message(fm(F::Beside(false)));
    // Presenting: neither a card nor a line, whatever comes; it waits unread.
    present(&mut h, true);
    h.app.status = None;
    arrives(&mut h, "c-jonas", "jonas", "Jonas", "", "Geheim");
    news(&mut h, News::Nudge { person: "jonas".into(), name: "Jonas".into() });
    assert_eq!(h.app.status, None);
    assert_not(&mut h, &["Geheim"]);
    present(&mut h, false);
    assert!(!there(&mut h, "quick"));
    assert!(h.app.friends.unread() > 0);
}

#[test]
fn a_sign_is_put_under_a_message_and_taken_back() {
    let _t = turn();
    let (mut h, id) = start("signs", WIDE);
    people(&id);
    let (theirs, own) = with(|w| {
        let l = &w.threads["c-lea"];
        let (a, b) = (l[0].id.clone(), l[1].id.clone());
        w.note("c-lea", &b).signs = vec![n0te_core::friends::Signed { sign: "heart".into(), names: vec!["Lea".into()], mine: false }];
        (a, b)
    });
    reload(&mut h);
    open_page(&mut h);
    tap(&mut h, "chat-c-lea");
    assert!(there(&mut h, &format!("signed-heart-{own}")));
    let at = iced::Rectangle::new(iced::Point::new(700.0, 300.0), Size::new(1.0, 1.0));
    h.message(fm(F::Menu(Menu::Note("c-lea".into(), own), at)));
    settle(&mut h);
    assert!(!there(&mut h, "sign-up"), "not under an own one");
    h.message(fm(F::Menu(Menu::Note("c-lea".into(), theirs.clone()), at)));
    shot(&mut h, "signs-menu");
    tap(&mut h, "sign-up");
    assert_eq!(heard("react")[1..], ["c-lea".to_string(), theirs.clone(), "up".into()]);
    assert!(there(&mut h, &format!("signed-up-{theirs}")));
    shot(&mut h, "signs");
    // Another one takes its place; the same again takes it back.
    h.message(fm(F::Chat(chat::Msg::Sign("c-lea".into(), theirs.clone(), "smile"))));
    settle(&mut h);
    assert!(there(&mut h, &format!("signed-smile-{theirs}")) && !there(&mut h, &format!("signed-up-{theirs}")));
    tap(&mut h, &format!("signed-smile-{theirs}"));
    assert_eq!(heard("react")[3], "-");
    assert!(!there(&mut h, &format!("signed-smile-{theirs}")));
    // Refused: it says so and isn't shown.
    with(|w| w.refuse.insert("react".into(), "Das ging nicht.".into()));
    h.message(fm(F::Chat(chat::Msg::Sign("c-lea".into(), theirs.clone(), "up"))));
    settle(&mut h);
    assert_eq!(h.app.status.as_deref(), Some("Das ging nicht."));
    assert!(!there(&mut h, &format!("signed-up-{theirs}")));
}

#[test]
fn a_note_is_answered_on_the_page() {
    let _t = turn();
    let (mut h, id) = start("note-answer", WIDE);
    people(&id);
    reload(&mut h);
    open_nb(&mut h, &id);
    let s = sheet(&h);
    let place = Part::Place { notebook: id.clone(), sheet: s, at: vec![60.0, 90.0], title: "Analysis".into(), label: "Seite 1".into(), picture: vec![], here: true };
    let m = with(|w| {
        let i = w.say("c-lea", "lea", now(), vec![place, say("Warum minus?").remove(0)]);
        w.note("c-lea", &i).note = true;
        let a = w.say("c-lea", "lea", now(), say("Ach so, wegen der Kettenregel?"));
        w.note("c-lea", &a).reply = i.clone();
        i
    });
    news(&mut h, News::Chat { chat: "c-lea".into() });
    second(&mut h);
    assert!(there(&mut h, &format!("answers-{m}")), "how many answers it has");
    tap(&mut h, &format!("note-{m}"));
    assert_shows(&mut h, &["Lea fragt hier", "1 Antwort", "Ach so, wegen der Kettenregel?", "Im Gespräch", "Erledigt"]);
    write(&mut h, "note-field", "Genau");
    shot(&mut h, "note-answers");
    h.press(iced::keyboard::key::Named::Enter);
    settle(&mut h);
    let sent = heard("send");
    assert!(sent[2].contains("Genau") && sent[3] == m, "{sent:?}");
    assert_shows(&mut h, &["2 Antworten", "Genau"]);
    assert!(!h.app.friends.beside, "still on the page");
    tap(&mut h, "sign-check");
    assert_eq!(heard("react")[1..], ["c-lea".to_string(), m.clone(), "check".into()]);
    second(&mut h);
    assert!(there(&mut h, &format!("signed-check-{m}")));
    // One that couldn't be sent is still there.
    with(|w| w.refuse.insert("send".into(), "Der Speicher ist voll.".into()));
    write(&mut h, "note-field", "Und noch was");
    tap(&mut h, "note-send");
    assert_eq!(h.app.friends.note_field.text().trim_end(), "Und noch was");
    click(&mut h, "Im Gespräch");
    assert!(h.app.friends.beside);
    assert_eq!(h.app.friends.drafts["c-lea"].reply, Some(m));
}

#[test]
fn a_long_conversation_says_what_is_new_and_leads_to_what_was_answered() {
    let _t = turn();
    let (mut h, id) = start("long", WIDE);
    people(&id);
    let (first, answer) = with(|w| {
        let t = now() - 3_000_000;
        let first = w.threads["c-lea"][0].id.clone();
        for i in 0..36 {
            w.say("c-lea", if i % 2 == 0 { "lea" } else { "" }, t + i * 1000, say(&format!("Zeile {i}")));
        }
        let a = w.say("c-lea", "lea", t + 100_000, say("Darauf noch einmal"));
        w.note("c-lea", &a).reply = first.clone();
        w.o.chats = vec![n0te_core::friends::ChatRow { chat: "c-lea".into(), unread: 2, ..Default::default() }];
        (first, a)
    });
    reload(&mut h);
    open_page(&mut h);
    tap(&mut h, "chat-c-lea");
    let new = h.visible_of(n0te_desktop::friends::id("new-from")).expect("what is new");
    let last = h.visible_of(n0te_desktop::friends::id(&format!("msg-{answer}"))).unwrap();
    assert!(new.y < last.y, "before the last two of hers");
    assert!(h.app.friends.threads["c-lea"].new_from.as_ref() != Some(&answer));
    assert!(!there(&mut h, "to-end"), "at the end already");
    shot(&mut h, "long-new");
    let hidden = |h: &mut Harness| h.visible_of(n0te_desktop::friends::id(&format!("msg-{first}"))).is_none_or(|r| r.height < 1.0);
    assert!(hidden(&mut h), "far up");
    let quote = h.visible_of(n0te_desktop::friends::id(&format!("quote-{answer}"))).unwrap();
    h.click(quote.center());
    settle(&mut h);
    assert!(!hidden(&mut h), "on the screen now");
    assert!(there(&mut h, "to-end"));
    arrives(&mut h, "c-lea", "lea", "Lea", "", "Und noch etwas");
    assert_shows(&mut h, &["1"]);
    shot(&mut h, "long-up");
    tap(&mut h, "to-end");
    settle(&mut h);
    assert!(!there(&mut h, "to-end"));
    let last = with(|w| w.threads["c-lea"].last().unwrap().id.clone());
    let at = h.visible_of(n0te_desktop::friends::id(&format!("msg-{last}"))).expect("the last one");
    assert!(at.height > 20.0, "{at:?}");
    assert!(hidden(&mut h));
    // Opened again: nothing is new any more.
    h.message(fm(F::Show(View::List)));
    h.message(fm(F::Show(View::Chat("c-lea".into()))));
    settle(&mut h);
    assert!(!there(&mut h, "new-from"));
}

/// The new pieces in four designs and in a narrow window; to be looked at.
#[test]
fn pictures_of_friends_in_the_notebook() {
    let _t = turn();
    for (size, tag) in [(WIDE, "wide"), (Size::new(560.0, 820.0), "narrow")] {
        let (mut h, id) = start(&format!("in-{tag}"), size);
        people(&id);
        reload(&mut h);
        open_nb(&mut h, &id);
        let s = sheet(&h);
        let place = Part::Place { notebook: id.clone(), sheet: s, at: vec![60.0, 90.0], title: "Analysis".into(), label: "Seite 1".into(), picture: vec![], here: true };
        let m = with(|w| {
            let i = w.say("c-lea", "lea", now(), vec![place, say("Warum minus?").remove(0)]);
            w.note("c-lea", &i).note = true;
            w.note("c-lea", &i).signs = vec![n0te_core::friends::Signed { sign: "up".into(), names: vec!["Lea".into(), "Du".into()], mine: true }, n0te_core::friends::Signed { sign: "smile".into(), names: vec!["Jonas".into()], mine: false }];
            let a = w.say("c-lea", "", now(), say("Weil außen abgeleitet wird"));
            w.note("c-lea", &a).reply = i.clone();
            i
        });
        for d in ["nothing", "light", "skizzenbuch", "terminal"] {
            h.message(Message::SetTheme(d));
            news(&mut h, News::Chat { chat: "c-lea".into() });
            second(&mut h);
            arrives(&mut h, "c-lea", "lea", "Lea", "", "Kommst du heute Abend noch in die Bibliothek? Wir sitzen im zweiten Stock hinten links, Jonas bringt die alten Klausuren mit, und danach gehen wir etwas essen.");
            shot(&mut h, &format!("in-{tag}-{d}-quick"));
            tap(&mut h, "quick-answer");
            assert!(h.app.friends.quick.as_ref().unwrap().open, "also over an open outline");
            shot(&mut h, &format!("in-{tag}-{d}-quick-open"));
            tap(&mut h, "quick-close");
            h.message(fm(F::Note(n0te_desktop::friends::notes::Msg::Open(Some(m.clone())))));
            shot(&mut h, &format!("in-{tag}-{d}-note"));
            h.message(fm(F::Note(n0te_desktop::friends::notes::Msg::Open(None))));
            h.message(fm(F::ChipOpen("c-lea".into())));
            shot(&mut h, &format!("in-{tag}-{d}-chat"));
            h.message(fm(F::Beside(false)));
            settle(&mut h);
        }
        h.message(Message::SetTheme("nothing"));
    }
}
