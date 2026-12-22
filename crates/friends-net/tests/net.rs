//! People with n0te on this machine, relays and a Drive that behave well and badly.

mod common;
use std::sync::atomic::Ordering::SeqCst;
use std::time::{Duration, Instant};

use common::*;
use n0te_friends::*;
use n0te_friends_net::{Mode, Net, RelayState};

fn message(e: &Event) -> bool {
    matches!(e, Event::Message { .. })
}

/// Two friends with drivers running.
fn pair(name: &str, relays: usize, a: Mode, b: Mode) -> Town {
    pair_after(name, relays, a, b, |_| {})
}

/// `first` happens before either of them connects anywhere.
fn pair_after(name: &str, relays: usize, a: Mode, b: Mode, first: impl FnOnce(&Town)) -> Town {
    let mut t = Town::new(name, relays);
    t.person("Alex");
    t.person("Lea");
    t.befriend(0, 1);
    first(&t);
    t.start(0, a);
    t.start(1, b);
    t
}

#[test]
fn nothing_happens_without_friends() {
    let mut t = Town::new("nobody", 3);
    t.person("Alex");
    t.start(0, Mode::Awake);
    t.link_drive(0);
    let r = t.round(0);
    assert!(r.finished && r.messages == 0);
    for _ in 0..5 {
        t.pass(DAY);
        a_while();
    }
    assert_eq!(t.connections(), 0);
    assert_eq!(t.cloud.uploads.load(SeqCst), 0);
    let p = &t.people[0];
    let now = p.now();
    assert_eq!(Net::wants_waking(&mut p.f(), now), None);
    // A code someone could use: now it has to listen.
    p.with(|f, now| f.make_code(now).unwrap());
    until("the line", || t.relays.iter().any(|r| r.open() > 0));
    assert!(Net::wants_waking(&mut p.f(), now).is_some());
    // Off means off.
    p.set(|s| s.on = false);
    until("hung up", || t.relays.iter().all(|r| r.open() == 0));
    assert_eq!(Net::wants_waking(&mut p.f(), now), None);
}

#[test]
fn friends_by_code_over_relays_only() {
    let mut t = Town::new("code", 8);
    t.person("Alex");
    t.person("Lea");
    t.start(0, Mode::Awake);
    t.start(1, Mode::Awake);
    let (a, b) = (&t.people[0], &t.people[1]);
    let link = a.with(|f, now| f.make_code(now).unwrap());
    b.with(|f, now| f.add_friend(&Code::parse(&link).unwrap(), now).unwrap());
    let words = |p: &common::Person| p.f().pending().first().and_then(|x| x.words.clone());
    until("the words", || words(a).is_some() && words(b).is_some());
    assert_eq!(words(a), words(b));
    let (ia, ib) = (a.id(), b.id());
    a.with(|f, now| f.confirm(&ib, now).unwrap());
    b.with(|f, now| f.confirm(&ia, now).unwrap());
    until("friends", || a.f().friend(&ib).is_some() && b.f().friend(&ia).is_some());
    let m = a.say(b, "Hallo Lea");
    until("the message", || b.texts(a) == ["Hallo Lea"]);
    until("the receipt", || a.state(b, &m) == State::Arrived);
    // Nobody at a relay can read or know anything of it.
    let secret = [data_encoding::HEXLOWER.encode(&ia.0), data_encoding::HEXLOWER.encode(&ib.0)];
    for r in &t.relays {
        let s = r.see();
        for w in ["Hallo Lea", "Tablet", &secret[0], &secret[1]] {
            assert!(!s.texts.iter().any(|x| x.contains(w)), "{w}");
        }
        // Every block has an author of its own.
        let authors: std::collections::BTreeSet<&str> = s.events.iter().map(|e| e["pubkey"].as_str().unwrap()).collect();
        assert_eq!(authors.len(), s.events.len());
    }
}

#[test]
fn liegt_bereit_only_if_it_really_lies_there() {
    let t = pair("states", 8, Mode::Awake, Mode::Asleep);
    let (a, b) = (&t.people[0], &t.people[1]);
    // They all say yes and keep nothing.
    t.relays.iter().for_each(|r| r.how(How { forgets: true, ..How::default() }));
    let m = a.say(b, "Kommst du bei Aufgabe 3 weiter?");
    until("tried", || t.relays.iter().filter(|r| r.see().published > 0).count() >= 3);
    a_while();
    assert_eq!(a.state(b, &m), State::Waiting);
    t.relays.iter().for_each(|r| r.how(How::default()));
    t.pass(HOUR);
    until("there", || a.state(b, &m) == State::Ready(WayKind::Relay));
    until("three copies", || t.lying() >= 3);
    assert_eq!(b.texts(a).len(), 0);
    // Lea's tablet wakes up, looks once, and is quiet again.
    let r = t.round(1);
    assert!(r.finished && r.messages == 1, "{r:?}");
    assert_eq!(b.texts(a), ["Kommst du bei Aufgabe 3 weiter?"]);
    until("the receipt", || a.state(b, &m) == State::Arrived);
    // (Alex stays on the line for Lea and for the code, at two relays at most.)
    until("quiet", || t.relays.iter().map(|r| r.open()).sum::<usize>() <= 2);
    // Another look brings nothing twice.
    assert_eq!(t.round(1).messages, 0);
}

#[test]
fn a_relay_sees_only_a_part_and_connections_are_few() {
    let mut t = Town::new("part", 8);
    t.person("Alex");
    for n in 1..=8 {
        t.person(&format!("Freund {n}"));
        t.befriend(0, n);
    }
    t.start(0, Mode::Asleep);
    // The first look covers everything; then every quarter of an hour.
    assert!(t.round(0).finished);
    t.relays.iter().for_each(|r| r.see().asked.clear());
    let before = t.connections();
    let p = &t.people[0];
    let now = p.now();
    let current: Vec<String> = p.f().mailboxes(now).iter().filter(|m| m.week == 0).map(|m| data_encoding::HEXLOWER.encode(&m.address)).collect();
    assert_eq!(current.len(), 8, "friends; a code that did its work isn't listened for");
    for _ in 0..3 {
        t.pass(15 * 60_000);
        assert!(t.round(0).finished);
    }
    assert!(t.connections() - before <= 3 * 6, "{}", t.connections() - before);
    // Each address is only known to the five relays it belongs to.
    let knows = |r: &FakeRelay, a: &String| r.see().asked.iter().any(|(_, l)| l.contains(a));
    assert!(current.iter().all(|a| t.relays.iter().filter(|r| knows(r, a)).count() <= 5));
    assert!(t.relays.iter().any(|r| !current.iter().all(|a| knows(r, a))), "each relay knows all of them");
    // Everything was asked in every look.
    let all: Vec<String> = t.relays.iter().flat_map(|r| r.see().asked.clone()).flat_map(|a| a.1).collect();
    assert!(current.iter().all(|c| all.iter().filter(|a| *a == c).count() >= 3));
}

/// The three first choices of this week's mailbox of Lea's are bad. Alex writes; it arrives after
/// at most `most` hours, and the receipt after at most seven more.
fn first_choices_are(what: &str, how: How, most: u64) {
    // (Bad from the start: whoever is on a relay's line already stays there when it takes nobody
    // new, and finds what lies elsewhere with the hourly look.)
    let t = pair_after(&format!("bad-{}", what.replace(' ', "-")), 8, Mode::Awake, Mode::Awake, |t| {
        let b = &t.people[1];
        let now = b.now();
        let box_ = b.f().mailboxes(now).into_iter().find(|m| m.week == 0).unwrap();
        for i in t.order(&box_.address).into_iter().take(3) {
            t.relays[i].how(how.clone());
        }
    });
    let (a, b) = (&t.people[0], &t.people[1]);
    let m = a.say(b, what);
    // Waits a little, then lets hours pass.
    let hours = |most: u64, there: &dyn Fn() -> bool| {
        let (mut next, mut hours) = (Instant::now() + Duration::from_millis(if most == 0 { 15_000 } else { 1500 }), 0);
        until(what, || {
            if Instant::now() > next {
                next = Instant::now() + Duration::from_millis(500);
                hours += 1;
                assert!(hours <= most, "{what}: {:?} {}", a.state(b, &m), t.tell());
                t.pass(HOUR);
            }
            there()
        });
    };
    hours(most, &|| b.texts(a) == [what]);
    hours(7, &|| a.state(b, &m) == State::Arrived);
    assert_eq!(b.events(message), 1);
}

#[test]
fn relays_fail_and_the_message_takes_another_way_at_once() {
    first_choices_are("silent", How { silent: true, ..How::default() }, 0);
    first_choices_are("503", How { status: Some(503), ..How::default() }, 0);
    first_choices_are("429", How { status: Some(429), ..How::default() }, 0);
    first_choices_are("html", How { status: Some(200), ..How::default() }, 0);
    first_choices_are("floods", How { floods: true, ..How::default() }, 0);
    first_choices_are("chatters", How { chatters: true, ..How::default() }, 0);
}

/// Lea can't notice these: she finds it a little later, when she looks into the other relays.
#[test]
fn relays_take_nothing_and_the_message_is_found_within_hours() {
    first_choices_are("refuses", How { refuses: Some("blocked: not for you"), ..How::default() }, 7);
    first_choices_are("restricted", How { refuses: Some("restricted: paid relay"), ..How::default() }, 7);
    first_choices_are("rate", How { refuses: Some("rate-limited: slow down"), ..How::default() }, 7);
    first_choices_are("invalid", How { refuses: Some("invalid: no such kind"), ..How::default() }, 7);
    first_choices_are("error", How { refuses: Some("error: could not connect to the database"), ..How::default() }, 7);
}

#[test]
fn relays_lie_and_the_message_is_found_within_hours() {
    first_choices_are("forgets", How { forgets: true, ..How::default() }, 7);
    // Lets her listen, but nobody write.
    first_choices_are("hangs up", How { hangs_up: 1, ..How::default() }, 7);
    first_choices_are("corrupt", How { corrupt: true, ..How::default() }, 7);
}

#[test]
fn strange_words_double_events_small_pages_and_a_sign_in_do_no_harm() {
    let strange = [
        How { babbles: true, ..How::default() },
        How { twice: true, ..How::default() },
        How { page: 7, ..How::default() },
        How { auth: true, ..How::default() },
        How { clock: 6 * 3600, ..How::default() },
        How { clock: -6 * 3600, ..How::default() },
    ];
    for (n, how) in strange.into_iter().enumerate() {
        let t = pair(&format!("strange-{n}"), 3, Mode::Asleep, Mode::Asleep);
        t.relays.iter().for_each(|r| r.how(how.clone()));
        let (a, b) = (&t.people[0], &t.people[1]);
        let texts: Vec<String> = (0..30).map(|k| format!("{k}: {}", "ä".repeat(k * 40))).collect();
        for (n, x) in texts.iter().enumerate() {
            a.say(b, x);
            // Not all in one second: that can't be asked for in small pages.
            if n % 5 == 4 {
                until("some", || t.lying() >= 3 * (n + 1));
                t.pass(1000);
            }
        }
        until("sent", || t.lying() >= 90);
        t.round(0);
        t.round(1);
        until(&format!("{how:?}"), || b.texts(a) == texts);
        assert_eq!(b.events(message), 30);
    }
}

#[test]
fn a_long_letter_in_pieces() {
    let mut t = pair("pieces", 3, Mode::Awake, Mode::Asleep);
    let (a, b) = (&t.people[0], &t.people[1]);
    let to = b.id();
    let m = a.with(|f, now| {
        let chat = f.chat_with(&to);
        f.send(&chat, vec![picture(1), picture(2)], None, now).unwrap()
    });
    until("there", || a.state(b, &m) == State::Ready(WayKind::Relay));
    until("at three relays, in pieces", || t.lying() >= 18);
    assert!(t.relays.iter().all(|r| r.see().events.iter().all(|e| e["content"].as_str().unwrap().len() <= 28_100)));
    // One relay lost a piece, and the next one too: together they have all of it.
    t.relays[0].see().events.remove(0);
    t.relays[1].see().events.pop();
    let r = t.round(1);
    assert_eq!(r.messages, 1, "{r:?}");
    // After a restart nothing comes again.
    t.stop(1);
    t.start(1, Mode::Asleep);
    assert_eq!(t.round(1).messages, 0);
}

/// A place with a picture of 60 kB.
fn picture(n: u32) -> Part {
    let picture = (0..60_000u32).map(|i| blake3::hash(&[n, i / 32].map(u32::to_le_bytes).concat()).as_bytes()[(i % 32) as usize]).collect();
    Part::Place(Place { title: "Tafelbild".into(), picture, ..Place::default() })
}

#[test]
fn clocks_that_are_wrong() {
    // Alex' clock is two days behind, Lea's three hours ahead. Relays refuse events with a wrong
    // time; they get their own.
    for no_date in [false, true] {
        let t = pair(if no_date { "clock-b" } else { "clock-a" }, 8, Mode::Awake, Mode::Awake);
        t.people[0].skew.store(-2 * DAY as i64, SeqCst);
        t.people[1].skew.store(3 * HOUR as i64, SeqCst);
        // One relay doesn't say what time it is; the others are enough to know.
        t.relays[0].how(How { no_date, ..How::default() });
        let (a, b) = (&t.people[0], &t.people[1]);
        until("noticed", || a.net().status().clock_off < -2 * 86_400 + 100);
        until("noticed too", || b.net().status().clock_off > 3 * 3600 - 100);
        let (from, m) = (Instant::now(), a.say(b, "1"));
        until("there", || {
            assert!(from.elapsed() < Duration::from_secs(20), "{no_date} {:?} {}", a.state(b, &m), t.tell());
            b.texts(a) == ["1"]
        });
        until("back", || a.state(b, &m) == State::Arrived);
        b.say(a, "2");
        until("answer", || a.texts(b) == ["1", "2"]);
    }
}

#[test]
fn weeks_later_and_after_a_long_absence() {
    let t = pair("later", 8, Mode::Awake, Mode::Asleep);
    let (a, b) = (&t.people[0], &t.people[1]);
    t.round(1);
    let mut said = vec![];
    for day in 0..20 {
        let x = format!("Tag {day}");
        let m = a.say(b, &x);
        until(&x, || a.state(b, &m) == State::Ready(WayKind::Relay));
        said.push(x);
        t.pass(DAY);
    }
    let r = t.round(1);
    assert_eq!(b.texts(a), said, "{r:?}");
    assert_eq!(b.events(message), 20);
}

#[test]
fn off_blocked_and_offline() {
    let t = pair("off", 5, Mode::Awake, Mode::Awake);
    let (a, b) = (&t.people[0], &t.people[1]);
    // Out of reach: nothing is tried.
    until("on the line", || t.relays.iter().any(|r| r.open() > 0));
    t.offline(0);
    a_while();
    let before: usize = t.relays.iter().map(|r| r.see().published).sum();
    let m = a.say(b, "im Zug");
    a_while();
    assert_eq!(a.state(b, &m), State::Waiting);
    assert_eq!(before, t.relays.iter().map(|r| r.see().published).sum::<usize>());
    t.online(0);
    until("in the station", || b.texts(a) == ["im Zug"]);
    until("arrived", || a.state(b, &m) == State::Arrived);
    // Lea doesn't want relays: Alex is told, and nothing is put there for her any more.
    b.set(|s| s.relays = false);
    until("told", || a.f().hints() == ["-"]);
    a_while();
    let before = t.lying();
    let m = a.say(b, "noch da?");
    a_while();
    assert_eq!((a.state(b, &m), t.lying()), (State::Waiting, before));
    // She wants them again. (Alex hears of it over another way or when she writes.)
    b.set(|s| s.relays = true);
    b.say(a, "ja");
    until("heard", || a.texts(b).contains(&"ja".to_string()));
    until("arrived", || b.texts(a).contains(&"noch da?".to_string()));
    // Blocked: nothing goes out, and what comes isn't read.
    let ia = a.id();
    b.with(|f, now| f.block(&ia, now).unwrap());
    a_while();
    a.say(b, "hallo?");
    a_while();
    assert_eq!(b.texts(a).iter().filter(|x| *x == "hallo?").count(), 0);
}

#[test]
fn a_relay_of_ones_own() {
    let mut t = Town::new("own", 5);
    let own = t.relay();
    t.person("Alex");
    t.person("Lea");
    // Lea only trusts her own relay.
    let name = t.relays[own].name();
    t.people[1].set(|s| s.relay_list = vec![name.clone()]);
    t.people[1].with(|f, now| f.set_hints(vec![name.clone()], now).unwrap());
    t.befriend(0, 1);
    let config = |t: &Town, p: usize| {
        let mut c = t.config(p);
        c.relays.retain(|r| r.name() != name);
        c
    };
    for p in 0..2 {
        let c = config(&t, p);
        let x = &mut t.people[p];
        x.net = Some(Net::start(x.friends.clone(), c, t.rt.handle().clone(), x.ears.clone()).unwrap());
        x.net().mode(Mode::Awake);
    }
    let (a, b) = (&t.people[0], &t.people[1]);
    let m = a.say(b, "zu dir nach Hause");
    until("there", || b.texts(a) == ["zu dir nach Hause"]);
    until("back at the usual ones", || a.state(b, &m) == State::Arrived);
    assert!(t.relays[own].see().published > 0);
    let now = b.now();
    let boxes: Vec<String> = b.f().mailboxes(now).iter().map(|m| data_encoding::HEXLOWER.encode(&m.address)).collect();
    assert!(!t.relays[..own].iter().any(|r| r.see().asked.iter().any(|(_, l)| l.iter().any(|x| boxes.contains(x)))), "she asks nobody else");
    let s = b.net().status();
    assert!(s.relays.len() == 1 && s.relays[0].own && s.relays[0].state == RelayState::Line, "{s:?}");
}

#[test]
fn a_quiet_line_is_held_and_a_lost_one_replaced() {
    let t = pair("line", 8, Mode::Awake, Mode::Awake);
    let (a, b) = (&t.people[0], &t.people[1]);
    a.say(b, "1");
    until("1", || b.texts(a) == ["1"]);
    until("asked whether still there", || t.relays.iter().any(|r| r.see().pings > 1));
    a_while();
    let connections = t.connections();
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(t.connections(), connections, "no needless connections");
    // Everything they listen at goes away.
    let gone: Vec<usize> = (0..8).filter(|i| t.relays[*i].open() > 0).collect();
    for i in &gone {
        t.relays[*i].how(How { status: Some(502), hangs_up: 1, ..How::default() });
    }
    for x in t.people.iter() {
        x.net().network(n0te_friends_net::Network { online: true, metered: false });
    }
    a.say(b, "2");
    until("2", || b.texts(a) == ["1", "2"]);
    b.say(a, "3");
    until("3", || a.texts(b).len() == 3);
}

#[test]
fn relays_that_talk_too_much_or_hang_up_are_left_alone() {
    // One relay, so that there is no better one to go to.
    let t = pair("chatters", 1, Mode::Awake, Mode::Asleep);
    until("on the line", || t.relays[0].open() > 0);
    t.relays[0].how(How { chatters: true, ..How::default() });
    t.people[0].net().network(n0te_friends_net::Network { online: true, metered: false });
    until("cut off", || t.people[0].net().status().relays.iter().any(|r| matches!(r.state, RelayState::Rests(_)) && r.trouble == "überlastet"));

    let t = pair("drops", 1, Mode::Awake, Mode::Asleep);
    until("on the line", || t.relays[0].open() > 0);
    t.relays[0].how(How { drops: true, ..How::default() });
    t.people[0].net().network(n0te_friends_net::Network { online: true, metered: false });
    let before = t.connections();
    std::thread::sleep(Duration::from_secs(6));
    // Every 0.35 s it would be 17; the rests grow to 2 s.
    let n = t.connections() - before;
    assert!((2..=9).contains(&n), "{n} connections");
    // What is there to be sent goes out all the same, if not at the first try.
    t.people[0].say(&t.people[1], "trotzdem");
    let mut next = Instant::now() + Duration::from_secs(1);
    until("sent", || {
        if Instant::now() > next {
            next = Instant::now() + Duration::from_secs(1);
            t.pass(5 * 60_000);
        }
        t.lying() >= 1
    });
}

/// Getting a letter ready takes a moment: a slow device, or a lot to seal.
struct Slow;
impl n0te_friends_net::Road for Slow {
    fn ways(&self) -> Vec<Box<dyn n0te_friends::Way>> {
        std::thread::sleep(Duration::from_millis(300));
        vec![]
    }
    fn send(&self, _: n0te_friends::Dispatch) {}
}

#[test]
fn where_every_line_is_cut_the_letters_go_first() {
    // The only relay there is hangs up on whoever wants to stay on the line. However long the
    // letter takes to get ready: it mustn't be on the connection that is cut.
    let t = pair("first", 1, Mode::Awake, Mode::Asleep);
    until("on the line", || t.relays[0].open() > 0);
    t.people[0].net().road(std::sync::Arc::new(Slow));
    t.relays[0].how(How { drops: true, ..How::default() });
    t.people[0].net().network(n0te_friends_net::Network { online: true, metered: false });
    until("cut off", || t.people[0].net().status().relays.iter().any(|r| matches!(r.state, RelayState::Rests(_))));
    for n in 1..=3 {
        t.people[0].say(&t.people[1], "trotzdem");
        // Its rests are over at once, however long they got; every look takes a while.
        until("sent", || {
            t.pass(5 * 60_000);
            std::thread::sleep(Duration::from_millis(1000));
            t.lying() >= n
        });
    }
}

// --- Drive -----------------------------------------------------------------------------------

/// A letter that is a lot for relays.
fn big(a: &common::Person, b: &common::Person) -> MsgId {
    let to = b.id();
    a.with(|f, now| {
        let chat = f.chat_with(&to);
        f.send(&chat, vec![Part::Text("Tafelbild".into()), picture(1), picture(2)], None, now).unwrap()
    })
}

#[test]
fn big_things_go_over_drive_and_dont_stay() {
    let t = pair("drive", 5, Mode::Awake, Mode::Asleep);
    t.link_drive(0);
    let (a, b) = (&t.people[0], &t.people[1]);
    let m = big(a, b);
    until("there", || a.state(b, &m) == State::Ready(WayKind::Drive));
    let sizes: Vec<usize> = t.relays.iter().flat_map(|r| r.see().events.iter().map(|e| e["content"].as_str().unwrap().len()).collect::<Vec<_>>()).collect();
    assert!(sizes.iter().all(|s| *s < 10_000), "relays only get the letter that says where it is: {sizes:?}");
    assert!(a.net().status().drive.things == 1 && a.net().status().drive.bytes > 120_000);
    // Google can't read it either.
    assert!(!t.cloud.bytes()[0].windows(9).any(|w| w == b"Tafelbild"));
    // Lea needs no Drive.
    assert_eq!(t.round(1).messages, 1);
    assert_eq!(b.texts(a), ["Tafelbild"]);
    until("arrived", || a.state(b, &m) == State::Arrived);
    until("cleared up", || t.cloud.names().is_empty());
    assert_eq!(a.net().status().drive.things, 0);
}

#[test]
fn drive_full_off_or_changed() {
    let t = pair("drive-bad", 5, Mode::Awake, Mode::Awake);
    t.link_drive(0);
    let (a, b) = (&t.people[0], &t.people[1]);
    // No relay takes anything big, so that it has to be Drive.
    t.relays.iter().for_each(|r| r.how(How { small: true, ..How::default() }));
    t.cloud.full.store(true, SeqCst);
    let m = big(a, b);
    until("tried", || t.cloud.uploads.load(SeqCst) > 0);
    until("noticed", || a.net().status().drive.rests.is_some());
    t.pass(HOUR);
    a_while();
    assert_eq!((t.cloud.uploads.load(SeqCst), a.state(b, &m)), (1, State::Waiting), "a full account isn't asked all the time");
    t.cloud.full.store(false, SeqCst);
    // Then Google answers with a web page: that doesn't count as lying there.
    t.cloud.page.store(true, SeqCst);
    t.pass(6 * HOUR);
    until("tried", || t.cloud.reads.load(SeqCst) > 0);
    a_while();
    assert_eq!(a.state(b, &m), State::Waiting);
    assert!(t.cloud.names().is_empty(), "what nobody can read doesn't stay");
    t.cloud.page.store(false, SeqCst);
    // Lea is away. It lies there, but someone changes it before she looks.
    t.offline(1);
    t.pass(HOUR);
    until("there", || a.state(b, &m) == State::Ready(WayKind::Drive));
    t.cloud.change(|x| x[1000] ^= 1);
    let reads = t.cloud.reads.load(SeqCst);
    t.online(1);
    until("fetched", || t.cloud.reads.load(SeqCst) > reads);
    a_while();
    assert_eq!(b.texts(a).len(), 0);
    t.cloud.change(|x| x[1000] ^= 1);
    t.pass(HOUR);
    until("whole", || b.texts(a) == ["Tafelbild"]);
    until("arrived", || a.state(b, &m) == State::Arrived);
}

#[test]
fn whoever_doesnt_want_drive_gets_it_over_relays() {
    let t = pair("drive-off", 5, Mode::Awake, Mode::Awake);
    t.link_drive(0);
    let (a, b) = (&t.people[0], &t.people[1]);
    b.set(|s| s.drive = false);
    until("told", || a.f().hints() == ["-drive"]);
    let m = big(a, b);
    until("there", || b.texts(a) == ["Tafelbild"]);
    until("arrived", || a.state(b, &m) == State::Arrived);
    assert_eq!(t.cloud.uploads.load(SeqCst), 0);
}

#[test]
fn a_month_unread_and_forgotten_files() {
    let t = pair("drive-old", 5, Mode::Awake, Mode::Asleep);
    t.link_drive(0);
    let (a, b) = (&t.people[0], &t.people[1]);
    // Something another device of Alex' left there.
    n0te_friends_net::drive::Store::publish(&Account(t.cloud.clone(), "Alex".into()), "verwaist", b"x").unwrap();
    let m = big(a, b);
    until("there", || a.state(b, &m) == State::Ready(WayKind::Drive));
    assert!(t.cloud.names().len() == 2);
    // (A day at a time: a leap of the clock alone counts as one.)
    let days = |n: u64| {
        (0..n).for_each(|_| {
            t.pass(DAY);
            a.with(|f, now| assert!(f.pump(now, &[]).is_empty()));
        })
    };
    days(20);
    a_while();
    assert!(t.cloud.names().contains(&"verwaist".to_string()));
    days(20);
    until("gone", || t.cloud.names().is_empty());
}

#[test]
fn a_file_for_a_friend() {
    use n0te_friends_net::FileNote;
    let t = pair("file", 5, Mode::Awake, Mode::Awake);
    t.link_drive(0);
    let (a, b) = (&t.people[0], &t.people[1]);
    let data: Vec<u8> = (0..20_000_000u32).map(|i| (i * 31 % 251) as u8).collect();
    let from = a.dir.join("Mathe.pdf");
    std::fs::write(&from, &data).unwrap();
    let offer = files::offer("Mathe.pdf", FileKind::Pdf, 12, &data[..], &mut OsRandom).unwrap();
    let to = b.id();
    let (chat, m) = a.with(|f, now| {
        let chat = f.chat_with(&to);
        (chat, f.send(&chat, vec![Part::File(offer.clone())], None, now).unwrap())
    });
    let _ = chat;
    until("offered", || b.events(message) == 1);
    let ia = a.id();
    b.with(|f, now| {
        let chat = f.chat_with(&ia);
        f.want_file(&chat, &m, &offer.hash, now).unwrap()
    });
    until("wanted", || a.events(|e| matches!(e, Event::FileWanted { .. })) == 1);
    // With mobile data it waits.
    a.net().network(n0te_friends_net::Network { online: true, metered: true });
    a.net().give_file(to, offer.clone(), &from);
    a_while();
    assert_eq!(t.cloud.uploads.load(SeqCst), 0);
    t.online(0);
    let place = || b.ears.events.lock().unwrap().iter().find_map(|e| if let Event::FileReady { place, .. } = e { Some(place.clone()) } else { None });
    until("ready", || place().is_some());
    let place = place().unwrap();
    assert_eq!(place.split(',').count(), 3, "in parts of 8 MB");
    let here = b.dir.join("Mathe von Alex.pdf");
    b.net().take_file(ia, offer.clone(), &place, &here);
    let began = Instant::now();
    // (20 MB opened and checked by a build without optimisation: up to 23 s on two busy cores.)
    until_in(120, "fetched", || {
        let files = b.ears.files.lock().unwrap();
        assert!(!files.iter().any(|n| matches!(n, FileNote::Failed { .. })), "after {:?}: {files:?}", began.elapsed());
        files.iter().any(|n| matches!(n, FileNote::Here { .. }))
    });
    println!("fetched in {:?}", began.elapsed());
    assert!(std::fs::read(&here).unwrap() == data);
    until("cleared up", || t.cloud.names().is_empty());
    // It is gone: they are told to ask again, and nothing half remains.
    let there = b.dir.join("noch einmal.pdf");
    b.net().take_file(ia, offer, &place, &there);
    until("gone", || b.ears.files.lock().unwrap().iter().any(|n| matches!(n, FileNote::Failed { gone: true, .. })));
    assert!(!there.exists());
    assert_eq!(std::fs::read_dir(&b.dir).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().contains("part")).count(), 0);
}

// --- groups, own devices, restarts --------------------------------------------------------------

#[test]
fn a_group_of_three_over_relays() {
    let mut t = Town::new("group", 8);
    for n in ["Alex", "Lea", "Mia"] {
        t.person(n);
    }
    t.befriend(0, 1);
    t.befriend(0, 2);
    t.befriend(1, 2);
    (0..3).for_each(|p| t.start(p, Mode::Awake));
    let (a, b, c) = (&t.people[0], &t.people[1], &t.people[2]);
    let people = [b.id(), c.id()];
    let g = a.with(|f, now| f.create_group("Mathe-LK", &people, now).unwrap());
    let has = |p: &common::Person| p.f().groups().iter().any(|x| x.chat == g);
    until("invited", || has(b) && has(c));
    for p in [b, c] {
        p.with(|f, now| f.accept_group(&g, now).unwrap());
    }
    c.with(|f, now| f.send(&g, vec![Part::Text("wer hat Nr. 4?".into())], None, now).unwrap());
    let got = |p: &common::Person| p.f().chat(&g).is_some_and(|x| x.messages(None, 10).len() == 1);
    until("everybody", || got(a) && got(b));
}

#[test]
fn a_restart_in_the_middle() {
    let mut t = pair("restart", 5, Mode::Asleep, Mode::Asleep);
    // Nobody there: it waits, over the restart too.
    t.relays.iter().for_each(|r| r.how(How { status: Some(500), ..How::default() }));
    let m = t.people[0].say(&t.people[1], "bleibt");
    let r = t.round(0);
    assert!(!r.finished && r.waiting == 1, "{r:?}");
    t.stop(0);
    t.relays.iter().for_each(|r| r.how(How::default()));
    t.pass(HOUR);
    t.start(0, Mode::Asleep);
    let r = t.round(0);
    assert!(r.finished && r.waiting == 1, "{r:?}");
    assert_eq!(t.people[0].state(&t.people[1], &m), State::Ready(WayKind::Relay));
    t.stop(1);
    t.start(1, Mode::Asleep);
    assert_eq!(t.round(1).messages, 1);
    assert_eq!(t.round(0).waiting, 0);
}

#[test]
fn a_round_ends_in_time() {
    let t = pair("time", 5, Mode::Asleep, Mode::Asleep);
    t.relays.iter().for_each(|r| r.how(How { silent: true, ..How::default() }));
    t.people[0].say(&t.people[1], "x");
    let from = Instant::now();
    let r = t.people[0].net().round(Duration::from_millis(700));
    assert!(!r.finished && from.elapsed() < Duration::from_millis(1500), "{r:?} {:?}", from.elapsed());
}

#[test]
fn a_new_device_leaves_what_friends_were_told_alone() {
    let t = pair("hints", 3, Mode::Asleep, Mode::Asleep);
    let (a, b) = (&t.people[0], &t.people[1]);
    // As on a device that was just added: told by the others, its own settings untouched.
    let told = vec![t.relays[0].relay().name().to_string()];
    a.with(|f, now| f.set_hints(told.clone(), now)).unwrap();
    t.round(0);
    t.round(1);
    assert_eq!(b.f().hints(), told, "what Lea knows of Alex");
    // A setting of the user's counts.
    a.set(|s| s.drive = false);
    t.round(0);
    t.round(1);
    until("told", || b.f().hints() == ["-drive"]);
}

#[test]
fn whoever_is_connected_needs_no_relay() {
    let t = pair("cable", 5, Mode::Awake, Mode::Awake);
    let (a, b) = (&t.people[0], &t.people[1]);
    until("on the line", || t.relays.iter().any(|r| r.open() > 0));
    let cables = t.plug(0, 1);
    a_while();
    let before: usize = t.relays.iter().map(|r| r.see().published).sum();
    let m = a.say(b, "sitze neben dir");
    until("there", || b.texts(a) == ["sitze neben dir"]);
    until("arrived", || a.state(b, &m) == State::Arrived);
    a_while();
    assert_eq!(t.relays.iter().map(|r| r.see().published).sum::<usize>(), before);
    // Gone: relays again.
    cables.iter().for_each(|c| c.cut());
    let m = a.say(b, "bin schon weg");
    until("there too", || b.texts(a).len() == 2);
    until("arrived", || a.state(b, &m) == State::Arrived);
    assert!(t.relays.iter().map(|r| r.see().published).sum::<usize>() > before);
}

#[test]
fn both_own_devices_get_everything() {
    let mut t = Town::new("own-devices", 8);
    t.person("Alex");
    t.person("Lea");
    t.befriend(0, 1);
    let laptop = t.device(0);
    (0..3).for_each(|p| t.start(p, Mode::Awake));
    let (tablet, lea, laptop) = (&t.people[0], &t.people[1], &t.people[laptop]);
    let alex = tablet.id();
    until("Lea knows the laptop", || lea.f().friend(&alex).unwrap().devices.len() == 2);
    lea.say(tablet, "an euch beide");
    until("both", || tablet.texts(lea) == ["an euch beide"] && laptop.texts(lea) == ["an euch beide"]);
    let m = laptop.say(lea, "vom Laptop");
    until("Lea", || lea.texts(tablet) == ["an euch beide", "vom Laptop"]);
    until("the tablet", || tablet.texts(lea) == ["an euch beide", "vom Laptop"]);
    until("arrived", || laptop.state(lea, &m) == State::Arrived);
    assert_eq!(lea.events(message), 1);
}
