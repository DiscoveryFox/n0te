//! The friends' windows on real engines: what n0te Laptop asks goes to an engine of this test and
//! what comes back is shown. Relays and Drive are friends-net's stand-ins; nothing leaves
//! 127.0.0.1. The words and pictures of every state are in friends.rs (a stand-in service).

#[allow(dead_code)]
#[path = "../../friends-net/tests/common/mod.rs"]
mod common;
mod friends_world;
mod harness;

use std::sync::Arc;
use std::sync::atomic::Ordering::SeqCst;

use common::{Town, quick, until};
use friends_world::*;
use harness::Harness;
use iced::Size;
use n0te_core::friends::{Part, Study, StudyTask};
use n0te_desktop::app::Message;
use n0te_desktop::friends::{Msg as F, Sure, View, study};
use n0te_desktop::shelf::{self, Pick};
use n0te_sync::{Engine, EngineOptions, FriendsOptions};

fn engine(town: &Town, name: &str) -> Arc<Engine> {
    let world = town.world.clone();
    let mut o = EngineOptions::new(name);
    o.local_only = true;
    o.friends = FriendsOptions {
        relays: Some(town.relays.iter().map(|r| r.relay()).collect()),
        pace: Some(quick()),
        clock: Some(Arc::new(move || (common::real_now() as i64 + world.load(SeqCst)) as u64)),
        shared: Some(vec![town.cloud.address()]),
        ..FriendsOptions::default()
    };
    let root = std::env::temp_dir().join(format!("n0te-friends-engine-{name}-{}-{}", std::process::id(), n0te_core::ids::new_id(21)));
    Arc::new(Engine::start(&root, o).expect("engine"))
}

/// Two become friends: a code, a request, twice yes.
fn befriend(a: &Engine, b: &Engine) {
    a.friends_start("Mia", 0xff00_8080).unwrap();
    b.friends_start("Jonas", 0xff80_4000).unwrap();
    let pa = b.friends_add(&a.friends_code().unwrap()).unwrap();
    let pb = b.friends().me.person;
    until("both see the words", || [(a, &pb), (b, &pa)].iter().all(|(d, p)| d.friends().requests.iter().any(|r| &&r.person == p && r.words.len() == 4)));
    a.friends_confirm(&pb).unwrap();
    b.friends_confirm(&pa).unwrap();
    until("both are friends", || [a, b].iter().all(|d| d.friends().friends.len() == 1));
}

/// Mia's window, on her engine.
fn window(tag: &str, e: &Arc<Engine>) -> Harness {
    let (mut h, _) = start(tag, Size::new(1360.0, 860.0));
    let e = e.clone();
    with(|w| w.real = Some(Arc::new(move |a| e.friends_command(a).map(|v| v.to_string()).map_err(|e| e.to_string()))));
    reload(&mut h);
    h.message(Message::Shelf(shelf::Msg::Pick(Pick::Friends)));
    settle(&mut h);
    h
}

#[test]
fn the_study_room_is_one_for_all_of_the_group() {
    let _t = turn();
    let town = Town::new("window-study", 3);
    let (a, b) = (engine(&town, "Mia"), engine(&town, "Jonas"));
    befriend(&a, &b);
    let (pa, pb) = (a.friends().me.person, b.friends().me.person);
    let g = a.friends_group("Lerngruppe", &[pb.clone()]).unwrap();
    until("he is invited", || b.friends().groups.iter().any(|x| x.chat == g && !x.invited.is_empty()));
    let mut h = window("engine-study", &a);
    h.message(fm(F::Show(View::Study(g.clone()))));
    settle(&mut h);
    b.friends_group_accept(&g).unwrap();
    until("he is in", || a.friends().groups[0].members.iter().all(|m| !m.waiting) && b.friends().groups[0].invited.is_empty());
    reload(&mut h);
    assert_shows(&mut h, &["Aufgaben für heute", "25:00", "Start"]);

    let room = |e: &Engine| e.friends().groups.into_iter().find(|x| x.chat == g).and_then(|x| x.study).unwrap();
    let say = |h: &mut Harness, d: study::Do| {
        h.message(fm(F::Study(study::Msg::Do(g.clone(), d))));
        settle(h);
        reload(h);
    };
    // The timer: hers runs at his place too, he pauses it for both.
    click(&mut h, "Start");
    until("it runs at his place", || room(&b).timer.running && room(&b).timer.by == "Mia" && room(&b).timer.total == 1500);
    reload(&mut h);
    assert_shows(&mut h, &["Pause"]);
    // (Paused within its first second it is as good as new: "Start".)
    std::thread::sleep(std::time::Duration::from_millis(1500));
    b.friends_study_timer(&g, "pause", 0).unwrap();
    until("it rests here", || !room(&a).timer.running);
    assert!((1400..1500).contains(&room(&a).timer.left), "{:?}", room(&a).timer);
    reload(&mut h);
    assert_shows(&mut h, &["Weiter", "Timer beenden"]);
    click(&mut h, "Weiter");
    until("it goes on", || room(&b).timer.running);
    say(&mut h, study::Do::Pause);
    until("it rests there", || !room(&b).timer.running);
    say(&mut h, study::Do::Reset);
    until("it is gone there", || room(&b).timer.total == 0);
    assert_shows(&mut h, &["25:00", "Start"]);

    // A task: hers, taken by him, done by her, open again, deleted.
    h.message(fm(F::Study(study::Msg::New(Some("Aufgabe 1".into())))));
    h.message(fm(F::Study(study::Msg::Add(g.clone()))));
    settle(&mut h);
    until("he sees it", || room(&b).tasks.len() == 1);
    reload(&mut h);
    assert_shows(&mut h, &["Aufgabe 1 · frei"]);
    let t = room(&b).tasks[0].clone();
    b.friends_study_task(&g, &t.id, &t.text, &pb, false).unwrap();
    until("it is his here", || room(&a).tasks[0].person == pb);
    reload(&mut h);
    assert_shows(&mut h, &["Aufgabe 1 · Jonas"]);
    shot(&mut h, "engine-study");
    say(&mut h, study::Do::Set(StudyTask { done: true, ..room(&a).tasks[0].clone() }));
    until("he sees who did it", || room(&b).tasks[0].done && room(&b).tasks[0].done_by == "Mia");
    say(&mut h, study::Do::Set(StudyTask { done: false, person: pa.clone(), ..room(&a).tasks[0].clone() }));
    until("open, and hers", || !room(&b).tasks[0].done && room(&b).tasks[0].name == "Mia");
    say(&mut h, study::Do::Delete(t.id));
    until("the room is empty", || room(&b) == Study::default());
    assert_not(&mut h, &["Aufgabe 1 · Mia"]);
    with(|w| w.real = None);
}

#[test]
fn the_conversation_with_a_removed_friend_can_be_read_and_deleted() {
    let _t = turn();
    let town = Town::new("window-former", 3);
    let (a, b) = (engine(&town, "Mia"), engine(&town, "Jonas"));
    befriend(&a, &b);
    let f = a.friends().friends[0].clone();
    let back = b.friends().friends[0].chat.clone();
    b.friends_send(&back, vec![Part::Text { text: "Bis morgen".into() }], "").unwrap();
    until("she has it", || a.friends_messages(&f.chat, "", 9).unwrap().len() == 1);
    let mut h = window("engine-former", &a);
    h.message(fm(F::Sure(Some(Sure::Remove(f.person.clone())))));
    h.message(fm(F::Yes(false)));
    settle(&mut h);
    until("he is off", || a.friends().friends.is_empty());
    reload(&mut h);
    assert_shows(&mut h, &["Jonas", "Kein Freund mehr"]);
    h.message(fm(F::Show(View::Chat(f.chat.clone()))));
    settle(&mut h);
    assert_shows(&mut h, &["Bis morgen", "Nur noch zum Nachlesen.", "Gespräch löschen"]);
    shot(&mut h, "engine-former");
    click(&mut h, "Gespräch löschen");
    tap(&mut h, "yes");
    until("it is gone", || a.friends().chats.is_empty());
    reload(&mut h);
    assert_eq!(h.app.friends.view, View::List);
    assert_not(&mut h, &["Kein Freund mehr"]);
    with(|w| w.real = None);
}
