//! People, devices and ways that behave badly. No network.

mod common;
use common::*;
use n0te_friends::*;

const LEA: &str = "Kommst du bei Aufgabe 3 weiter?";

#[test]
fn friends_by_code_four_words_and_two_confirmations() {
    let mut w = World::new("code");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    let link = w.devs[a].f.make_code(w.now).unwrap();
    let code = Code::parse(&format!("Mein Code: {link} bis gleich!")).unwrap();
    assert_eq!(code.name(), "Alex");
    assert!(matches!(w.devs[a].f.add_friend(&code, w.now), Err(Error::Yourself)));
    w.devs[b].f.add_friend(&code, w.now).unwrap();
    w.link(a, b);
    w.run(3);
    let (pa, pb) = (w.id(a), w.id(b));
    assert!(w.devs[a].events.iter().any(|e| matches!(e, Event::Request { name, same_name: None, .. } if name == "Lea")));
    // One side alone is not enough, and nothing can be written yet.
    w.devs[a].f.confirm(&pb, w.now).unwrap();
    w.run(5);
    assert!(w.devs[a].f.friend(&pb).is_none() && w.devs[b].f.friend(&pa).is_none());
    let chat = w.chat(a, b);
    assert!(w.devs[a].f.send(&chat, vec![Part::Text("x".into())], None, w.now).is_err());
    assert!(w.devs[b].f.pending()[0].confirmed_there);
    w.devs[b].f.confirm(&pa, w.now).unwrap();
    w.run(3);
    assert_eq!(w.devs[a].f.friend(&pb).unwrap().name, "Lea");
    assert_eq!(w.devs[b].f.friend(&pa).unwrap().name, "Alex");
    assert!(w.devs[a].f.pending().is_empty() && w.devs[b].f.pending().is_empty());
    // The code is used up: a third person gets nowhere with it.
    let c = w.person("Mia");
    w.devs[c].f.add_friend(&code, w.now).unwrap();
    w.link(a, c);
    w.run(10);
    assert!(w.devs[a].f.pending().is_empty());
    assert!(w.devs[c].f.pending()[0].words.is_none());
    // And old after a week.
    let old = Code::parse(&w.devs[a].f.make_code(w.now).unwrap()).unwrap();
    assert!(matches!(w.devs[c].f.add_friend(&old, w.now + 9 * DAY), Err(Error::Expired)));
}

#[test]
fn someone_in_between_gives_different_words() {
    let mut w = World::new("between");
    let (a, b, m) = (w.person("Alex"), w.person("Lea"), w.person("Alex"));
    // Mallory gets Alex's code and hands Lea an own one under the same name.
    let real = Code::parse(&w.devs[a].f.make_code(w.now).unwrap()).unwrap();
    let fake = Code::parse(&w.devs[m].f.make_code(w.now).unwrap()).unwrap();
    w.devs[m].f.add_friend(&real, w.now).unwrap();
    w.devs[b].f.add_friend(&fake, w.now).unwrap();
    w.link(a, m);
    w.link(b, m);
    w.run(5);
    let at_a = w.devs[a].f.pending()[0].words.clone().unwrap();
    let at_b = w.devs[b].f.pending()[0].words.clone().unwrap();
    assert_ne!(at_a, at_b);
    let pm = w.id(m);
    w.devs[a].f.decline(&pm).unwrap();
    w.run(5);
    assert!(w.devs[m].f.friends().is_empty());
}

#[test]
fn both_scan_each_other_at_once() {
    let mut w = World::new("both");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    let (ca, cb) = (w.devs[a].f.make_code(w.now).unwrap(), w.devs[b].f.make_code(w.now).unwrap());
    w.devs[a].f.add_friend(&Code::parse(&cb).unwrap(), w.now).unwrap();
    w.devs[b].f.add_friend(&Code::parse(&ca).unwrap(), w.now).unwrap();
    w.link(a, b);
    w.run(10);
    let (wa, wb) = (w.devs[a].f.pending()[0].words.clone(), w.devs[b].f.pending()[0].words.clone());
    assert!(wa.is_some() && wa == wb);
}

#[test]
fn four_honest_states_over_a_relay() {
    let mut w = World::new("states");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    let chat = w.chat(a, b);
    w.devs[b].online = false;
    let m = w.say(a, &chat, LEA);
    w.run(3);
    assert_eq!(w.state(a, &chat, &m).name(), "Wartet hier");
    w.relay();
    w.run(2);
    assert_eq!(w.state(a, &chat, &m), State::Ready(WayKind::Relay));
    // Alex' tablet is closed now.
    w.devs[a].online = false;
    w.devs[b].online = true;
    w.run(2);
    assert_eq!(w.texts(b, &chat), [LEA]);
    assert_eq!(w.devs[b].f.chats()[0].unread, 1);
    w.devs[a].online = true;
    w.run(2);
    assert_eq!(w.state(a, &chat, &m), State::Arrived);
    w.devs[b].f.mark_read(&chat, w.now).unwrap();
    assert_eq!(w.devs[b].f.chats()[0].unread, 0);
    w.run(2);
    assert_eq!(w.state(a, &chat, &m).name(), "Gelesen");
    assert_eq!(w.devs[a].f.waiting(), 0);
    // Nothing readable went over any way, and no address twice in different friendships.
    assert!(w.seen.iter().all(|s| !s.windows(8).any(|x| x == &LEA.as_bytes()[..8] || x == &w.id(a).0[..8] || x == &w.id(b).0[..8])));
}

#[test]
fn read_marks_only_if_both_want_them() {
    let mut w = World::new("read");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    let chat = w.chat(a, b);
    w.link(a, b);
    let off = Settings { read_marks: false, ..w.devs[b].f.settings().clone() };
    w.devs[b].f.set_settings(off, w.now).unwrap();
    let m = w.say(a, &chat, "1");
    w.run(2);
    w.devs[b].f.mark_read(&chat, w.now).unwrap();
    w.run(2);
    assert_eq!(w.state(a, &chat, &m), State::Arrived);
    // Lea doesn't see Alex' marks either.
    let m = w.say(b, &chat, "2");
    w.run(2);
    w.devs[a].f.mark_read(&chat, w.now).unwrap();
    w.run(2);
    assert_eq!(w.state(b, &chat, &m), State::Arrived);
}

#[test]
fn the_own_laptop_takes_it_and_passes_it_on() {
    let mut w = World::new("laptop");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    let laptop = w.device(a, "Laptop");
    let chat = w.chat(a, b);
    w.link(a, laptop);
    let m = w.say(a, &chat, LEA);
    w.run(2);
    assert_eq!(w.state(a, &chat, &m), State::Ready(WayKind::OwnDevice));
    assert_eq!(w.texts(laptop, &chat), [LEA]);
    // The tablet goes; laptop and Lea meet.
    w.devs[a].online = false;
    w.link(laptop, b);
    w.run(4);
    assert_eq!(w.texts(b, &chat), [LEA]);
    assert_eq!(w.state(laptop, &chat, &m), State::Arrived);
    // Lea answers and reads; the tablet hears all of it from the laptop later.
    w.say(b, &chat, "Ja!");
    w.devs[b].f.mark_read(&chat, w.now).unwrap();
    w.run(3);
    w.unlink(laptop, b);
    w.devs[a].online = true;
    w.link(a, laptop);
    w.run(4);
    assert_eq!(w.texts(a, &chat), [LEA, "Ja!"]);
    assert_eq!(w.state(a, &chat, &m), State::Read);
    assert_eq!(w.devs[a].f.waiting(), 0);
    // Read on one own device is read on the other.
    w.devs[a].f.mark_read(&chat, w.now).unwrap();
    w.run(3);
    assert_eq!(w.devs[laptop].f.chats()[0].unread, 0);
}

#[test]
fn a_mutual_friend_carries_and_learns_nothing() {
    let mut w = World::new("carrier");
    let (a, b, m) = (w.person("Alex"), w.person("Lea"), w.person("Max"));
    w.befriend(a, b);
    w.befriend(a, m);
    w.befriend(b, m);
    let chat = w.chat(a, b);
    w.link(a, m);
    let id = w.say(a, &chat, LEA);
    w.run(3);
    assert_eq!(w.state(a, &chat, &id), State::Ready(WayKind::Carrier));
    assert_eq!(w.devs[m].f.carrying().0, 1);
    assert!(w.devs[m].f.chat(&chat).is_none());
    w.restart(m);
    assert_eq!(w.devs[m].f.carrying().0, 1, "kept over a restart");
    w.unlink(a, m);
    w.link(m, b);
    w.run(4);
    assert_eq!(w.texts(b, &chat), [LEA]);
    // The receipt goes back the same way.
    w.unlink(m, b);
    w.link(a, m);
    w.run(4);
    assert_eq!(w.state(a, &chat, &id), State::Arrived);
    // Who isn't a friend of both, or doesn't want to, carries nothing.
    let off = Settings { carry: false, ..w.devs[m].f.settings().clone() };
    w.devs[m].f.set_settings(off, w.now).unwrap();
    let before = w.devs[m].f.carrying().0;
    let id = w.say(a, &chat, "noch eins");
    w.run(5);
    assert_eq!(w.state(a, &chat, &id), State::Waiting);
    assert_eq!(w.devs[m].f.carrying().0, before);
}

#[test]
fn carriers_have_limits_and_let_go_after_a_week() {
    let mut w = World::new("carry-limits");
    let (a, b, m) = (w.person("Alex"), w.person("Lea"), w.person("Max"));
    w.befriend(a, b);
    w.befriend(a, m);
    w.befriend(b, m);
    let chat = w.chat(a, b);
    for i in 0..70 {
        w.say(a, &chat, &format!("{i}"));
    }
    w.link(a, m);
    w.run(6);
    let (n, bytes) = w.devs[m].f.carrying();
    assert!((40..=50).contains(&n) && bytes <= 2 << 20, "{n} {bytes}");
    w.unlink(a, m);
    w.days(9);
    assert_eq!(w.devs[m].f.carrying().0, 0);
}

#[test]
fn relays_that_lose_double_shuffle_and_lie() {
    let mut w = World::new("bad-relays");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    let chat = w.chat(a, b);
    for _ in 0..3 {
        w.relay();
    }
    for r in &mut w.relays {
        (r.loses, r.doubles, r.lies) = (30, 40, 20);
    }
    w.relays[1].forgets = true;
    // Never both at once.
    let mut ids = vec![];
    for i in 0..30 {
        ids.push(w.say(if i % 3 == 0 { b } else { a }, &chat, &format!("{i} {}", "x".repeat(i * 600))));
        (w.devs[a].online, w.devs[b].online) = (i % 2 == 0, i % 2 == 1);
        w.run(3);
    }
    for i in 0..400 {
        (w.devs[a].online, w.devs[b].online) = (i % 2 == 0, i % 2 == 1);
        w.step();
        w.now += HOUR;
    }
    assert_eq!(w.texts(a, &chat).len(), 30);
    assert_eq!(w.texts(a, &chat), w.texts(b, &chat));
    for (i, m) in ids.iter().enumerate() {
        assert_eq!(w.state(if i % 3 == 0 { b } else { a }, &chat, m), State::Arrived, "{i}");
    }
}

#[test]
fn a_lossy_connection_and_restarts_lose_nothing() {
    let mut w = World::new("lossy");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    let chat = w.chat(a, b);
    w.drop = 50;
    w.link(a, b);
    for i in 0..20 {
        w.say(a, &chat, &format!("{i}"));
        w.run(1);
        if i % 7 == 0 {
            w.restart(a);
            w.restart(b);
        }
    }
    // (Each try gets through and is confirmed one time in four; from the twelfth on it is hourly.)
    w.run(1200);
    assert_eq!(w.texts(b, &chat), (0..20).map(|i| i.to_string()).collect::<Vec<_>>());
    assert_eq!(w.devs[a].f.waiting(), 0);
}

#[test]
fn wrong_clocks() {
    let mut w = World::new("clocks");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    let chat = w.chat(a, b);
    // A year off, directly: arrives, and an answer stands after the question.
    w.devs[b].skew = -(365 * DAY as i64);
    w.link(a, b);
    w.say(a, &chat, "Frage");
    w.run(3);
    w.say(b, &chat, "Antwort");
    w.run(3);
    assert_eq!(w.texts(a, &chat), ["Frage", "Antwort"]);
    assert_eq!(w.texts(b, &chat), ["Frage", "Antwort"]);
    w.unlink(a, b);
    // Ten days off, over a relay.
    w.devs[b].skew = 10 * DAY as i64;
    w.relay();
    let m = w.say(a, &chat, "über das Relay");
    w.run(5);
    assert_eq!(w.texts(b, &chat).len(), 3);
    assert_eq!(w.state(a, &chat, &m), State::Arrived);
    // Put right again: sending still works (no pause that ends in ten days).
    w.devs[b].skew = 0;
    let m = w.say(b, &chat, "wieder richtig");
    w.run(5);
    assert_eq!(w.state(b, &chat, &m), State::Arrived);
}

#[test]
fn a_removed_device_gets_nothing_and_says_nothing() {
    let mut w = World::new("removed");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    let lost = w.device(b, "Handy");
    let chat = w.chat(a, b);
    w.link(a, b);
    w.link(a, lost);
    w.link(b, lost);
    w.run(3);
    // On its way while the device is taken off.
    w.devs[lost].online = false;
    w.devs[b].online = false;
    let m = w.say(a, &chat, "geheim");
    w.run(1);
    w.devs[b].online = true;
    let gone = w.devs[lost].f.my_device();
    w.devs[b].f.remove_device(&gone, &[], w.now).unwrap();
    w.run(5);
    assert_eq!(w.state(a, &chat, &m), State::Arrived);
    assert_eq!(w.devs[a].f.friend(&w.id(b)).unwrap().devices.len(), 1);
    // The finder switches it on: it still believes to be Lea's.
    w.devs[lost].online = true;
    w.say(a, &chat, "auch geheim");
    w.say(lost, &chat, "ich bin Lea");
    let t = w.now;
    w.devs[lost].f.set_name("Lea (neu)", 1, t).unwrap();
    w.run(30);
    assert!(w.texts(lost, &chat).iter().all(|t| !t.contains("geheim")));
    for d in [a, b] {
        assert!(!w.texts(d, &chat).contains(&"ich bin Lea".to_string()));
    }
    assert_eq!(w.devs[a].f.friend(&w.id(b)).unwrap().name, "Lea");
    assert!(!w.devs[a].f.may_connect(&w.devs[lost].endpoint));
}

#[test]
fn blocking_works_at_once_and_silently() {
    let mut w = World::new("block");
    let (a, b) = (w.person("Alex"), w.person("Mia"));
    w.befriend(a, b);
    let (chat, mia) = (w.chat(a, b), w.id(b));
    w.relay();
    w.devs[a].online = false;
    let m = w.say(b, &chat, "kommt nicht an");
    w.run(2);
    let boxes = w.devs[a].f.mailboxes(w.now).len();
    w.say(a, &chat, "schon unterwegs");
    w.devs[a].f.block(&mia, w.now).unwrap();
    assert!(w.devs[a].f.mailboxes(w.now).len() < boxes);
    w.devs[a].online = true;
    w.link(a, b);
    w.run(30);
    assert_eq!(w.texts(a, &chat), ["schon unterwegs"]);
    assert_eq!(w.texts(b, &chat), ["kommt nicht an"]);
    // Mia only sees that it lies there.
    assert_eq!(w.state(b, &chat, &m), State::Ready(WayKind::Relay));
    assert!(!w.devs[a].f.may_connect(&w.devs[b].endpoint));
    // A new request changes nothing.
    let code = w.devs[a].f.make_code(w.now).unwrap();
    w.devs[b].f.add_friend(&Code::parse(&code).unwrap(), w.now).unwrap();
    w.run(5);
    assert!(w.devs[a].f.pending().is_empty());
    w.devs[a].f.unblock(&mia, w.now).unwrap();
    w.link(a, b);
    w.run(20);
    assert_eq!(w.texts(a, &chat).len(), 2);
}

#[test]
fn groups_members_who_are_no_friends_and_removal() {
    let mut w = World::new("group");
    let (a, b, c) = (w.person("Alex"), w.person("Lea"), w.person("Max"));
    w.befriend(a, b);
    w.befriend(a, c);
    w.relay();
    let (pb, pc) = (w.id(b), w.id(c));
    let g = w.devs[a].f.create_group("Lerngruppe Analysis", &[pb, pc], w.now).unwrap();
    w.run(3);
    assert_eq!(w.devs[c].f.groups()[0].members.len(), 3);
    // They are asked first. Until then nothing of it is heard or shown.
    let pa = w.id(a);
    assert_eq!(w.devs[c].f.groups()[0].invited, Some(pa));
    assert!(w.devs[c].events.contains(&Event::Invited { chat: g, person: pa }) && w.devs[c].f.chats().iter().all(|r| r.chat != g));
    assert!(w.devs[c].f.send(&g, vec![Part::Text("?".into())], None, w.now).is_err());
    w.accept(&[b, c], &g);
    // Lea and Max aren't friends, but write to each other here.
    let m = w.say(b, &g, "Morgen um 6?");
    w.run(4);
    assert_eq!(w.texts(c, &g), ["Morgen um 6?"]);
    assert_eq!(w.devs[c].f.chats().iter().find(|r| r.chat == g).unwrap().title, "Lerngruppe Analysis");
    assert!(w.devs[b].f.states(&g, &m).iter().all(|s| s.1 == State::Arrived));
    // Only the founder decides.
    assert!(matches!(w.devs[b].f.remove_member(&g, &pc, w.now), Err(Error::NotAllowed)));
    // Max is taken out while he is away; what was still waiting for him doesn't go out either.
    w.devs[c].online = false;
    w.devs[a].f.remove_member(&g, &pc, w.now).unwrap();
    w.run(3);
    w.say(b, &g, "ohne Max");
    w.run(2);
    w.say(a, &g, "gut");
    w.run(4);
    w.devs[c].online = true;
    w.run(6);
    assert_eq!(w.texts(b, &g), ["Morgen um 6?", "ohne Max", "gut"]);
    assert_eq!(w.texts(c, &g), ["Morgen um 6?"]);
    assert!(w.devs[c].f.groups()[0].out);
    assert!(w.devs[c].f.send(&g, vec![Part::Text("hallo?".into())], None, w.now).is_err());
    // Back in: from now on, not what was in between.
    w.devs[a].f.add_member(&g, &pc, w.now).unwrap();
    w.run(4);
    assert!(w.devs[c].f.groups()[0].invited.is_some(), "asked again");
    w.accept(&[c], &g);
    w.say(a, &g, "wieder da");
    w.run(4);
    w.link(a, c);
    w.run(6);
    assert_eq!(w.texts(c, &g), ["Morgen um 6?", "wieder da"]);
}

#[test]
fn a_founder_leaves_and_the_group_goes_on() {
    let mut w = World::new("founder");
    let (a, b, c, d) = (w.person("Alex"), w.person("Lea"), w.person("Max"), w.person("Jona"));
    for x in [b, c, d] {
        w.befriend(a, x);
    }
    w.relay();
    let people = [w.id(b), w.id(c), w.id(d)];
    let g = w.devs[a].f.create_group("Physik", &people, w.now).unwrap();
    w.run(3);
    w.accept(&[b, c, d], &g);
    w.devs[a].f.leave_group(&g, w.now).unwrap();
    w.run(90);
    let next = w.devs[b].f.groups()[0].founder;
    assert!(people.contains(&next));
    for x in [b, c, d] {
        let i = &w.devs[x].f.groups()[0];
        assert_eq!((i.members.len(), i.founder), (3, next), "{x}");
    }
    let boss = [b, c, d].into_iter().find(|x| w.id(*x) == next).unwrap();
    let other = [b, c, d].into_iter().find(|x| *x != boss).unwrap();
    w.say(other, &g, "ohne Alex");
    w.run(4);
    assert_eq!(w.texts(boss, &g), ["ohne Alex"]);
    assert!(w.texts(a, &g).is_empty());
    // The new founder can take someone out, although they are no friends.
    let p = w.id(other);
    w.devs[boss].f.remove_member(&g, &p, w.now).unwrap();
    w.run(5);
    w.say(boss, &g, "zu zweit");
    w.run(5);
    assert_eq!(w.texts(other, &g), ["ohne Alex"]);
}

#[test]
fn edits_deletions_notes_and_files() {
    let mut w = World::new("content");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    let chat = w.chat(a, b);
    let m = w.say(a, &chat, "Aufgabe 2");
    let secret = w.say(a, &chat, "Quittenkompott");
    // Deleted before it left: the text never goes out, the gap is explained.
    w.devs[a].f.delete(&chat, &secret, w.now).unwrap();
    w.devs[a].f.edit(&chat, &m, vec![Part::Text("Aufgabe 3".into())], w.now).unwrap();
    w.link(a, b);
    w.run(3);
    assert_eq!(w.texts(b, &chat), ["Aufgabe 3"]);
    let all = w.devs[b].f.chat(&chat).unwrap().messages(None, 10);
    assert!(all[0].edited && all[1].deleted);
    assert_eq!(w.state(a, &chat, &secret), State::Arrived);
    w.restart(a);
    for e in std::fs::read_dir(w.devs[a].dir.join("chats")).unwrap() {
        let bytes = std::fs::read(e.unwrap().path()).unwrap();
        assert!(!bytes.windows(14).any(|x| x == b"Quittenkompott"), "gone from the disk");
    }
    // Only own messages.
    assert!(matches!(w.devs[b].f.edit(&chat, &m, vec![Part::Text("x".into())], w.now), Err(Error::NotAllowed)));
    assert!(matches!(w.devs[b].f.delete(&chat, &m, w.now), Err(Error::NotAllowed)));
    // A note on a sheet; the other one marks it done.
    let place = Place { notebook: "nb".into(), sheet: "s4".into(), at: Some([1.0, 2.0]), title: "Analysis".into(), label: "Seite 4".into(), picture: vec![] };
    let n = w.devs[a].f.stick(&chat, place, vec![Part::Text("Fast! Das Integral geht nur bis 2.".into())], w.now).unwrap();
    w.run(2);
    assert_eq!(w.devs[b].f.notes_on("nb", "s4").len(), 1);
    assert!(w.devs[b].f.notes_on("nb", "s5").is_empty());
    w.devs[b].f.set_done(&chat, &n, true, w.now).unwrap();
    w.run(2);
    assert_eq!(w.devs[a].f.notes_on("nb", "s4")[0].1.note, Some(true));
    // A sign under a message and one under a note: they come over, and neither is news to read.
    let signs = |w: &World, d: usize, m: &MsgId| w.devs[d].f.chat(&chat).unwrap().message(m).unwrap().signs.into_iter().map(|s| s.1).collect::<Vec<_>>();
    let before = w.devs[a].events.iter().filter(|e| matches!(e, Event::Message { .. })).count();
    w.devs[b].f.react(&chat, &m, Some("heart"), w.now).unwrap();
    w.devs[b].f.react(&chat, &n, Some("up"), w.now).unwrap();
    w.run(2);
    assert_eq!((signs(&w, a, &m), signs(&w, a, &n)), (vec!["heart".to_string()], vec!["up".to_string()]));
    assert_eq!(w.devs[a].f.notes_on("nb", "s4")[0].1.note, Some(true), "a sign under a note leaves it done");
    assert_eq!(w.devs[a].events.iter().filter(|e| matches!(e, Event::Message { .. })).count(), before);
    w.restart(a);
    assert_eq!(signs(&w, a, &m), ["heart"], "still there after a restart");
    w.devs[b].f.react(&chat, &m, None, w.now).unwrap();
    w.run(2);
    assert!(signs(&w, a, &m).is_empty());
    assert!(matches!(w.devs[a].f.react(&chat, &m, Some("up"), w.now), Err(Error::NotAllowed)), "not under the own one");
    assert!(matches!(w.devs[b].f.react(&chat, &secret, Some("up"), w.now), Err(Error::Unknown)), "not under a deleted one");
    assert!(matches!(w.devs[b].f.react(&chat, &m, Some("Nein!"), w.now), Err(Error::NotAllowed)));
    // A file comes when it is tapped.
    let mut rng = n0te_friends::testing::SeededRandom::new(3);
    let f = n0te_friends::files::offer("Übung.pdf", FileKind::Pdf, 3, &b"pdf"[..], &mut rng).unwrap();
    let id = w.devs[a].f.send(&chat, vec![Part::File(f.clone())], None, w.now).unwrap();
    w.run(2);
    assert!(!w.devs[a].events.iter().any(|e| matches!(e, Event::FileWanted { .. })));
    w.devs[b].f.want_file(&chat, &id, &f.hash, w.now).unwrap();
    w.run(2);
    assert!(w.devs[a].events.iter().any(|e| matches!(e, Event::FileWanted { offer, .. } if *offer == f)));
}

#[test]
fn a_later_n0te_on_the_other_side() {
    let mut w = World::new("later");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    let chat = w.chat(a, b);
    w.link(a, b);
    // A part of a kind that comes later is kept, beside what is known.
    w.devs[a].f.send(&chat, vec![Part::Text("schau".into()), Part::Unknown { kind: 700, data: vec![9; 20] }], None, w.now).unwrap();
    w.run(2);
    let m = w.devs[b].f.chat(&chat).unwrap().messages(None, 1).pop().unwrap();
    assert_eq!(m.parts, [Part::Text("schau".into()), Part::Unknown { kind: 700, data: vec![9; 20] }]);
    // A later form of parcel is refused as such.
    assert!(matches!(w.devs[b].f.receive(&[2; 200], None, w.now), Err(Error::Newer)));
    assert!(matches!(Code::parse("n0te://friend/AgAA"), Err(Error::Newer)));
}

#[test]
fn everything_back_from_the_vault() {
    let mut w = World::new("vault");
    let (a, b, c) = (w.person("Alex"), w.person("Lea"), w.person("Max"));
    w.befriend(a, b);
    w.befriend(a, c);
    let chat = w.chat(a, b);
    w.link(a, b);
    w.link(a, c);
    let people = [w.id(b), w.id(c)];
    let g = w.devs[a].f.create_group("Gruppe", &people, w.now).unwrap();
    w.say(a, &chat, "vorher");
    w.run(3);
    w.accept(&[b, c], &g);
    let vault = w.devs[a].f.vault(false, w.now).unwrap();
    // After the backup the card changes some more.
    for n in ["Alex 2", "Alex 3", "Alex"] {
        w.devs[a].f.set_name(n, 2, w.now).unwrap();
        w.run(2);
    }
    w.devs[a].online = false;
    w.unlink(a, b);
    let old = w.devs[a].endpoint;
    let (dir, e, rng) = w.dir();
    let f = Friends::restore(&dir, &vault, e, "Neues Tablet", w.now, rng).unwrap();
    let n = w.put(f, dir, e);
    assert_eq!(w.id(n), w.id(a));
    w.link(n, b);
    w.link(n, c);
    w.run(10);
    assert_eq!(w.texts(n, &chat), ["vorher"], "a friend still has the conversation");
    assert!(!w.devs[b].f.may_connect(&old));
    let m = w.say(n, &chat, "wieder da");
    w.say(n, &g, "auch hier");
    w.run(5);
    assert_eq!(w.state(n, &chat, &m), State::Arrived);
    assert_eq!(w.texts(b, &g), ["auch hier"]);
    assert!(w.devs[b].f.pending().is_empty(), "nobody has to confirm again");
}

#[test]
fn without_a_vault_it_is_a_new_person() {
    let mut w = World::new("new-person");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    let old = w.id(b);
    let again = w.person("Lea");
    let code = w.devs[a].f.make_code(w.now).unwrap();
    w.devs[again].f.add_friend(&Code::parse(&code).unwrap(), w.now).unwrap();
    w.link(a, again);
    w.run(3);
    assert!(w.devs[a].events.iter().any(|e| matches!(e, Event::Request { same_name: Some(p), .. } if *p == old)));
    assert!(w.devs[a].f.friend(&old).is_some(), "the old one stays until the user removes it");
}

#[test]
fn ten_thousand_messages() {
    let mut w = World::new("many");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    let chat = w.chat(a, b);
    // (Without optimization a fifth of them: the merge library is very slow then.)
    let many = if cfg!(debug_assertions) { 2_000 } else { 10_000 };
    let t = std::time::Instant::now();
    for i in 0..many {
        w.say(a, &chat, &format!("Nachricht {i}"));
    }
    let wrote = t.elapsed();
    // They were in the outbox too long: only the meeting brings them.
    w.days(32);
    let m = w.devs[a].f.chat(&chat).unwrap().messages(None, 1)[0].id;
    assert_eq!(w.state(a, &chat, &m).name(), "Beim nächsten Treffen");
    w.link(a, b);
    let t = std::time::Instant::now();
    w.run(30);
    let sent = t.elapsed();
    assert_eq!(w.texts(b, &chat).len(), many);
    let t = std::time::Instant::now();
    w.restart(b);
    let loaded = t.elapsed();
    let t = std::time::Instant::now();
    assert_eq!(w.devs[b].f.chats()[0].unread, many);
    assert_eq!(w.devs[b].f.chat(&chat).unwrap().messages(None, 50).len(), 50);
    let shown = t.elapsed();
    println!("{many} messages: written {wrote:?}, brought {sent:?}, opened {loaded:?}, listed {shown:?}");
    assert!(loaded.as_secs() < 5 && shown.as_millis() < 500);
}

#[test]
fn damaged_files_cost_only_themselves() {
    let mut w = World::new("damage");
    let (a, b, c) = (w.person("Alex"), w.person("Lea"), w.person("Max"));
    w.befriend(a, b);
    w.befriend(a, c);
    let (cb, cc) = (w.chat(a, b), w.chat(a, c));
    for i in 0..5 {
        w.say(a, &cb, &format!("{i}"));
        w.say(a, &cc, &format!("{i}"));
    }
    let dir = w.devs[a].dir.clone();
    // Power lost while the last entry was written.
    let log = dir.join(format!("chats/{cb}.log"));
    let b1 = std::fs::read(&log).unwrap();
    std::fs::write(&log, &b1[..b1.len() - 3]).unwrap();
    // A friend's file is garbage.
    std::fs::write(dir.join(format!("friends/{}.bin", w.id(c))), b"garbage").unwrap();
    w.restart(a);
    assert_eq!(w.devs[a].f.friends().len(), 2, "there is a copy");
    assert!(w.devs[a].f.events().iter().any(|e| matches!(e, Event::Damaged { .. })));
    for end in ["bin", "copy"] {
        std::fs::write(dir.join(format!("friends/{}.{end}", w.id(c))), b"garbage").unwrap();
    }
    w.restart(a);
    assert_eq!(w.texts(a, &cb), ["0", "1", "2", "3"]);
    assert_eq!(w.texts(a, &cc).len(), 5);
    assert_eq!(w.devs[a].f.friends(), [w.id(b)]);
    assert!(w.devs[a].f.events().iter().any(|e| matches!(e, Event::Damaged { .. })));
    // Writing goes on behind the tear.
    w.say(a, &cb, "neu");
    w.restart(a);
    assert_eq!(w.texts(a, &cb).last().unwrap(), "neu");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for f in ["me.bin".to_string(), format!("friends/{}.bin", w.id(b)), format!("chats/{cb}.log")] {
            assert_eq!(std::fs::metadata(dir.join(&f)).unwrap().permissions().mode() & 0o777, 0o600, "{f}");
        }
    }
}

#[test]
fn a_damaged_key_is_said_and_never_replaced() {
    let mut w = World::new("key");
    let (dir, e, rng) = w.dir();
    let f = Friends::create(&dir, "Alex", 0, e, "Tablet", w.now, rng).unwrap();
    let (_, _, rng) = w.dir();
    assert!(matches!(Friends::open(&dir, rng), Err(Error::InUse)), "one program at a time");
    drop(f);
    // It lies there twice: one of them is enough, and what was damaged is said.
    for file in ["me.bin", "me.copy"] {
        std::fs::write(dir.join(file), b"n0f1garbage").unwrap();
        let (_, _, rng) = w.dir();
        let mut f = Friends::open(&dir, rng).unwrap();
        let said = f.events().iter().any(|e| matches!(e, Event::Damaged { .. }));
        assert_eq!((f.my_card().name.as_str(), said), ("Alex", file == "me.bin"));
        drop(f);
        std::fs::copy(dir.join("me.bin"), dir.join("me.copy")).unwrap();
    }
    for file in ["me.bin", "me.copy"] {
        std::fs::write(dir.join(file), b"n0f1garbage").unwrap();
    }
    for _ in 0..2 {
        let (_, _, rng) = w.dir();
        assert!(matches!(Friends::open(&dir, rng), Err(Error::KeyDamaged)));
        let (_, _, rng) = w.dir();
        assert!(Friends::create(&dir, "Alex", 0, e, "Tablet", w.now, rng).is_err());
    }
}

#[test]
fn quiet_without_friends_and_when_off() {
    let mut w = World::new("quiet");
    let a = w.person("Alex");
    w.device(a, "Laptop");
    assert!(w.devs[a].f.mailboxes(w.now).is_empty());
    let b = w.person("Lea");
    w.befriend(a, b);
    let off = Settings { on: false, ..w.devs[a].f.settings().clone() };
    w.devs[a].f.set_settings(off, w.now).unwrap();
    let chat = w.chat(a, b);
    w.link(a, b);
    w.say(b, &chat, "x");
    w.run(5);
    assert!(w.texts(a, &chat).is_empty() && w.devs[a].f.mailboxes(w.now).is_empty());
}

#[test]
fn signals_only_live_and_only_what_is_allowed() {
    let mut w = World::new("signals");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    let pb = w.id(b);
    w.relay();
    w.devs[a].f.signal(&pb, Signal::Nudge);
    w.run(2);
    assert!(!w.devs[b].events.iter().any(|e| matches!(e, Event::Signal { .. })), "not over a relay");
    w.link(a, b);
    w.devs[a].f.signal(&pb, Signal::Online { open: Some("Analysis".into()), label: Some("Seite 4".into()) });
    w.run(1);
    let got = w.devs[b].events.iter().find_map(|e| if let Event::Signal { signal, .. } = e { Some(signal.clone()) } else { None });
    assert_eq!(got, Some(Signal::Online { open: Some("Analysis".into()), label: None }));
}

#[test]
fn any_bytes_from_anyone() {
    let mut w = World::new("fuzz");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    w.relay();
    let chat = w.chat(a, b);
    w.link(a, b);
    for i in 0..10 {
        w.say(a, &chat, &format!("{i}"));
        w.run(1);
    }
    let from = w.devs[a].endpoint;
    let real = w.seen.clone();
    let code = w.devs[a].f.make_code(w.now).unwrap();
    let before = w.texts(b, &chat);
    for n in 0..20_000u64 {
        let mut x = match n % 4 {
            // Noise, with and without a real head.
            0 => {
                let mut v = vec![0u8; w.rng.below(400) as usize];
                Random::fill(&mut w.rng, &mut v);
                v
            }
            1 => {
                let r = &real[w.rng.below(real.len() as u64) as usize];
                let mut v = r[..34.min(r.len())].to_vec();
                let mut rest = vec![0u8; w.rng.below(900) as usize];
                Random::fill(&mut w.rng, &mut rest);
                v.extend(rest);
                v
            }
            _ => real[w.rng.below(real.len() as u64) as usize].clone(),
        };
        if n % 4 == 2 {
            x.truncate(w.rng.below(x.len() as u64 + 1) as usize);
        } else if !x.is_empty() {
            let i = w.rng.below(x.len() as u64) as usize;
            x[i] ^= 1 << w.rng.below(8);
        }
        let _ = w.devs[b].f.receive(&x, if n % 2 == 0 { Some(&from) } else { None }, w.now);
        if n % 20 == 0 {
            let i = w.rng.below(code.len() as u64) as usize;
            let _ = Code::parse(&code[..i]);
            let mut c = code.clone().into_bytes();
            c[i] = b'A' + w.rng.below(26) as u8;
            let _ = Code::parse(&String::from_utf8(c).unwrap());
        }
    }
    // The real ones once more: nothing twice.
    for x in &real {
        let _ = w.devs[b].f.receive(x, Some(&from), w.now);
    }
    assert_eq!(w.texts(b, &chat), before);
    assert_eq!(before.len(), 10);
}

#[test]
fn many_devices_random_meetings_everything_ends_up_the_same() {
    let mut w = World::new("soak");
    let (a, b, c) = (w.person("Alex"), w.person("Lea"), w.person("Max"));
    w.befriend(a, b);
    w.befriend(a, c);
    w.befriend(b, c);
    let people = [w.id(b), w.id(c)];
    let g = w.devs[a].f.create_group("Drei", &people, w.now).unwrap();
    w.link(a, b);
    w.link(a, c);
    w.run(3);
    w.accept(&[b, c], &g);
    w.links.clear();
    // Two or three devices each; the new ones know everything their person knew.
    let (a2, a3, b2, c2) = (w.device(a, "Laptop"), w.device(a, "Handy"), w.device(b, "Laptop"), w.device(c, "Laptop"));
    let owner = [a, b, c, a, a, b, c];
    assert_eq!([a2, a3, b2, c2], [3, 4, 5, 6]);
    assert_eq!(w.devs[a3].f.groups()[0].members.len(), 3);
    w.relay();
    w.relays[0].loses = 20;
    w.drop = 20;
    let ab = w.chat(a, b);
    let mut said = 0;
    for i in 0..if cfg!(debug_assertions) { 100 } else { 300u64 } {
        let d = w.rng.below(7) as usize;
        match w.rng.below(6) {
            0 | 1 if owner[d] != c => {
                w.say(d, &ab, &format!("ab{i}"));
                said += 1;
            }
            2 => {
                w.say(d, &g, &format!("g{i}"));
            }
            3 => {
                let o = w.rng.below(7) as usize;
                if o != d {
                    w.link(d, o);
                }
            }
            4 => {
                w.links.clear();
                w.devs[d].online = !w.devs[d].online;
            }
            _ if i % 10 == 0 => w.restart(d),
            _ => {
                // They also learn together.
                let now = w.time(d);
                let tasks = w.devs[d].f.study(&g, now).unwrap().tasks;
                let one = tasks.get(w.rng.below(8) as usize).map(|t| t.id);
                let f = &mut w.devs[d].f;
                match (i % 4, one) {
                    (0, _) => f.set_timer(&g, TimerStep::Start(25 * MINUTE), now).unwrap(),
                    (1, Some(t)) => f.remove_task(&g, &t, now).unwrap(),
                    (2, Some(t)) => drop(f.put_task(&g, Some(&t), TaskChange { done: Some(true), ..TaskChange::default() }, now).unwrap()),
                    _ => drop(f.put_task(&g, None, TaskChange { text: Some(format!("Aufgabe {i}")), place: Some(0), ..TaskChange::default() }, now).unwrap()),
                }
            }
        }
        w.run(2);
    }
    // In the end everybody meets.
    w.drop = 0;
    w.relays[0].loses = 0;
    (0..7).for_each(|d| w.devs[d].online = true);
    for d in 0..7 {
        for o in 0..d {
            w.link(d, o);
        }
    }
    w.run(60);
    let group = w.texts(a, &g);
    for d in 0..7 {
        assert_eq!(w.texts(d, &g), group, "{d}");
        let tasks = |d: usize| w.devs[d].f.study(&g, w.time(d)).unwrap().tasks;
        assert!(!tasks(d).is_empty() && tasks(d) == tasks(a), "{d}");
        if owner[d] != c {
            assert_eq!(w.texts(d, &ab).len(), said, "{d}");
            assert_eq!(w.texts(d, &ab), w.texts(a, &ab));
        }
        assert_eq!(w.devs[d].f.waiting(), 0, "{d}");
    }
    assert!(w.devs[c].f.chat(&ab).is_none());
    // Reading on one device clears the others.
    w.devs[b2].f.mark_read(&ab, w.now).unwrap();
    w.run(5);
    assert_eq!(w.devs[b].f.chats().iter().find(|r| r.chat == ab).unwrap().unread, 0);
}

#[test]
fn a_code_fits_a_qr_code() {
    let mut w = World::new("qr");
    let a = w.person("Alexandra Mustermann");
    let one = w.devs[a].f.make_code(w.now).unwrap().len();
    for i in 0..3 {
        w.device(a, &format!("Gerät Nummer {i}"));
    }
    let hints = ["nos.lol", "relay.primal.net", "nostr.mom"].map(|h| format!("wss://{h}")).to_vec();
    w.devs[a].f.set_hints(hints, w.now).unwrap();
    let four = w.devs[a].f.make_code(w.now).unwrap().len();
    println!("code: {one} characters with one device, {four} with four and three relays");
    assert!(four < 2300, "{four}"); // a QR code holds 2331 bytes at correction level M
}

/// Two places with pictures of 60 kB, and a word.
fn big(w: &mut World, d: usize, chat: &ChatId) -> MsgId {
    let picture = |n: u64| {
        let mut b = vec![0u8; 60_000];
        let mut r = testing::SeededRandom::new(n);
        r.fill(&mut b);
        Part::Place(Place { title: "Tafelbild".into(), picture: b, ..Place::default() })
    };
    let parts = vec![Part::Text("Tafelbild".into()), picture(1), picture(2)];
    let t = w.time(d);
    w.devs[d].f.send(chat, parts, None, t).unwrap()
}

#[test]
fn big_letters_go_into_drive_and_relays_only_say_where() {
    let mut w = World::new("drive");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    let chat = w.chat(a, b);
    w.devs[b].online = false;
    w.drive = true;
    let m = big(&mut w, a, &chat);
    w.run(2);
    // It lies in Drive, but nobody could tell her: that isn't "liegt bereit".
    assert_eq!((w.files.len(), w.state(a, &chat, &m)), (1, State::Waiting));
    w.relay();
    w.run(2);
    assert_eq!(w.state(a, &chat, &m), State::Ready(WayKind::Drive));
    assert_eq!(w.relays[0].kept.len(), 1, "only the letter that says where");
    w.devs[b].online = true;
    w.run(2);
    assert_eq!(w.texts(b, &chat), ["Tafelbild"]);
    w.run(2);
    assert_eq!(w.state(a, &chat, &m), State::Arrived);
    assert_eq!(w.devs[a].f.waiting(), 0);
    // Nothing of it is on its way any more, the pointer neither.
    let kept = w.relays[0].kept.len();
    w.now += 2 * DAY;
    w.run(3);
    assert_eq!((w.files.len(), w.relays[0].kept.len()), (1, kept));
    // If nobody fetches it for hours, relays get it as well.
    w.devs[b].online = false;
    big(&mut w, a, &chat);
    w.run(2);
    let kept = w.relays[0].kept.len();
    w.now += 7 * HOUR;
    w.run(2);
    assert!(w.relays[0].kept.len() >= kept + 6, "{} {kept}", w.relays[0].kept.len());
}

#[test]
fn what_the_receiver_of_bytes_learns() {
    let mut w = World::new("received");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    let chat = w.chat(a, b);
    w.relay();
    w.devs[b].online = false;
    big(&mut w, a, &chat);
    w.run(2);
    let now = w.now;
    let pieces: Vec<Vec<u8>> = w.relays[0].kept.iter().map(|k| k.2.clone()).collect();
    assert!(pieces.len() > 5);
    let f = &mut w.devs[b].f;
    let mut set = None;
    for (n, p) in pieces.iter().enumerate() {
        match f.receive(p, None, now).unwrap() {
            Received::Piece(s) => assert!(n + 1 < pieces.len() && *set.get_or_insert(s) == s),
            Received::Last(s) => assert!(n + 1 == pieces.len() && set == Some(s)),
            Received::Done => panic!("a piece"),
        }
    }
    assert_eq!(w.texts(b, &chat), ["Tafelbild"]);
}

#[test]
fn mailboxes_say_which_week_and_whose() {
    let mut w = World::new("boxes");
    let (a, b, c) = (w.person("Alex"), w.person("Lea"), w.person("Mia"));
    w.befriend(a, b);
    w.befriend(a, c);
    let people = [w.id(b), w.id(c)];
    let now = w.now;
    let g = w.devs[a].f.create_group("Mathe-LK", &people, now).unwrap();
    w.link(a, b);
    w.run(3);
    w.accept(&[b], &g);
    let mine = |w: &mut World, d: usize, now| w.devs[d].f.mailboxes(now).into_iter().filter(|m| m.week == 0).collect::<Vec<_>>();
    let (at_a, at_b) = (mine(&mut w, a, now), mine(&mut w, b, now));
    assert_eq!((at_a.len(), at_b.len()), (3, 2));
    let group = |v: &[Mailbox]| v.iter().filter(|m| m.group).map(|m| m.address).collect::<Vec<_>>();
    assert_eq!(group(&at_a), group(&at_b), "everybody in it asks there");
    assert_eq!(group(&at_a).len(), 1);
    // This week's is last week's in a week.
    let later = w.devs[a].f.mailboxes(now + 7 * DAY);
    assert!(at_a.iter().all(|m| later.iter().any(|l| l.address == m.address && l.week == -1 && l.group == m.group)));
}

#[test]
fn a_fetched_file_can_go() {
    let mut w = World::new("taken");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    w.link(a, b);
    let (now, pa, pb) = (w.now, w.id(a), w.id(b));
    w.devs[b].f.file_taken(&pa, &[7; 32], now).unwrap();
    w.run(2);
    assert!(w.devs[a].events.contains(&Event::FileTaken { person: pb, hash: [7; 32] }));
}

#[test]
fn an_own_list_of_relays_is_kept_and_told() {
    let mut w = World::new("list");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    w.link(a, b);
    let now = w.now;
    let list = vec!["relay.example".to_string()];
    let s = Settings { relay_list: list.clone(), ..w.devs[a].f.settings().clone() };
    w.devs[a].f.set_settings(s.clone(), now).unwrap();
    w.devs[a].f.set_hints(list.clone(), now).unwrap();
    w.run(2);
    assert_eq!(w.devs[b].f.hints(), list);
    w.restart(a);
    assert_eq!(w.devs[a].f.settings().relay_list, list);
    assert!(w.devs[a].f.set_settings(Settings { relay_list: vec!["x".into(); 9], ..s.clone() }, now).is_err());
    assert!(w.devs[a].f.set_settings(Settings { relay_list: vec!["x".repeat(300)], ..s }, now).is_err());
}

#[test]
fn a_clock_months_behind_is_put_right_for_the_mailboxes() {
    let mut w = World::new("clock-off");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    let chat = w.chat(a, b);
    w.relay();
    w.devs[a].skew = -70 * DAY as i64;
    w.say(a, &chat, "1");
    w.run(2);
    assert!(w.texts(b, &chat).is_empty(), "nobody looks ten weeks back");
    // Relays told what time it is.
    w.devs[a].f.set_clock_off(70 * DAY as i64);
    w.say(a, &chat, "2");
    w.run(2);
    assert_eq!(w.texts(b, &chat), ["2"]);
}

#[test]
fn whoever_leaves_the_relays_says_so_once() {
    let mut w = World::new("bye");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    let chat = w.chat(a, b);
    w.relay();
    w.say(b, &chat, "1");
    w.run(2);
    let now = w.now;
    let s = Settings { relays: false, ..w.devs[b].f.settings().clone() };
    w.devs[b].f.set_settings(s, now).unwrap();
    w.devs[b].f.set_hints(vec!["-".into()], now).unwrap();
    w.say(b, &chat, "2");
    w.run(2);
    assert_eq!(w.devs[a].f.hints(), ["-"]);
    assert_eq!(w.texts(a, &chat), ["1"], "only that, no letters");
    // From then on nothing, also when the name changes.
    let kept = w.relays[0].kept.len();
    w.now += 3 * HOUR;
    let now = w.now;
    w.devs[b].f.set_name("Lea B.", 1, now).unwrap();
    w.run(5);
    assert!(w.relays[0].kept.iter().skip(kept).all(|k| w.devs[b].f.mailboxes(now).iter().any(|m| m.address == k.1)), "only things for her");
    assert_eq!(w.devs[a].f.friend(&w.id(b)).unwrap().name, "Lea");
}

/// Learning together over a relay: it gets to everybody, nobody is told of it as of a message, and
/// whoever isn't in the group any more has no say.
#[test]
fn a_group_learns_together() {
    let mut w = World::new("learns");
    let (a, b, c) = (w.person("Alex"), w.person("Lea"), w.person("Max"));
    w.befriend(a, b);
    w.befriend(a, c);
    w.befriend(b, c);
    let people = [w.id(b), w.id(c)];
    let g = w.devs[a].f.create_group("Lernraum", &people, w.now).unwrap();
    w.relay();
    w.run(3);
    w.accept(&[b, c], &g);
    w.links.clear();
    w.run(5);
    let new = |t: &str| TaskChange { text: Some(t.into()), ..TaskChange::default() };
    let now = w.time(b);
    w.devs[b].f.set_timer(&g, TimerStep::Start(25 * MINUTE), now).unwrap();
    let ids: Vec<TaskId> = (0..5).map(|i| w.devs[b].f.put_task(&g, None, new(&format!("Aufgabe {i}")), now).unwrap()).collect();
    w.run(5);
    let seen = |w: &World, d: usize| w.devs[d].f.study(&g, w.time(d)).unwrap();
    for d in [a, b, c] {
        let s = seen(&w, d);
        assert_eq!(s.tasks.iter().map(|t| t.id).collect::<Vec<_>>(), ids, "{d}");
        let t = s.timer.unwrap();
        assert!(t.running && t.by == w.id(b) && t.left.abs_diff(20 * MINUTE) <= 2 * MINUTE, "{d} {t:?}");
        let row = w.devs[d].f.chats().into_iter().find(|r| r.chat == g).unwrap();
        assert!(row.unread == 0 && w.texts(d, &g).is_empty(), "no message and nothing unread");
    }
    // Max is away, is taken out, and goes on ticking off.
    w.devs[c].online = false;
    let max = w.id(c);
    w.devs[a].f.remove_member(&g, &max, w.now).unwrap();
    let now = w.time(c);
    w.devs[c].f.put_task(&g, Some(&ids[0]), TaskChange { done: Some(true), ..TaskChange::default() }, now).unwrap();
    let now = w.time(b);
    w.devs[b].f.remove_task(&g, &ids[1], now).unwrap();
    w.run(5);
    w.devs[c].online = true;
    w.run(20);
    for d in [a, b] {
        let s = seen(&w, d);
        assert_eq!(s.tasks.iter().map(|t| (t.id, t.done)).collect::<Vec<_>>(), [ids[0], ids[2], ids[3], ids[4]].map(|i| (i, None)), "{d}");
    }
    assert!(w.devs[c].f.study(&g, w.time(c)).is_none());
}

/// Somebody who isn't a friend any more: what was written can still be read, and deleted later.
#[test]
fn the_conversation_with_a_former_friend_stays_until_it_is_deleted() {
    let mut w = World::new("former");
    let (a, b) = (w.person("Alex"), w.person("Max"));
    w.befriend(a, b);
    let a2 = w.device(a, "Laptop");
    w.link(a, b);
    w.link(a, a2);
    let chat = w.chat(a, b);
    w.say(b, &chat, "Hallo");
    w.run(3);
    let max = w.id(b);
    w.devs[a].f.remove_friend(&max, false, w.now).unwrap();
    w.run(3);
    w.restart(a);
    w.say(b, &chat, "Noch da?");
    w.run(3);
    for d in [a, a2] {
        let row = w.devs[d].f.chats().into_iter().find(|r| r.chat == chat).unwrap();
        assert_eq!((row.title.as_str(), row.friend, row.former), ("Max", None, Some(max)));
        assert_eq!(w.texts(d, &chat), ["Hallo"]);
        w.devs[d].f.mark_read(&chat, w.now).unwrap();
        assert!(w.devs[d].f.send(&chat, vec![Part::Text("x".into())], None, w.now).is_err());
    }
    w.devs[a2].f.delete_chat(&chat, w.now).unwrap();
    w.run(3);
    w.restart(a);
    for d in [a, a2] {
        assert!(w.devs[d].f.chats().is_empty() && w.devs[d].f.chat(&chat).is_none(), "{d}");
        assert!(w.devs[d].f.delete_chat(&chat, w.now).is_err());
    }
    // Friends again: that one can't be deleted without them, and one step does both.
    w.links.clear();
    w.befriend(a, b);
    w.link(a, a2);
    w.say(a, &chat, "Wieder da");
    w.run(3);
    // (Max still has the old ones, and gives them back.)
    assert_eq!(w.texts(a2, &chat).last().unwrap(), "Wieder da");
    assert!(w.devs[a].f.delete_chat(&chat, w.now).is_err());
    w.devs[a].f.remove_friend(&max, true, w.now).unwrap();
    w.run(3);
    assert!([a, a2].iter().all(|d| w.devs[*d].f.chats().is_empty()));
}
