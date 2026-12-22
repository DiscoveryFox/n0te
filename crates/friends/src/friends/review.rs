//! What the review of round one found with a changed client or a look inside: each of these failed
//! before its fix. (The others are in `tests/review.rs`.)

use super::lab::*;
use super::*;
use crate::testing::SeededRandom;

/// Max makes a group whose id is the one of two other people's own conversation.
fn trap(m: &mut Friends, id: ChatId, people: &[PersonId], now: Millis) {
    let secret = Secret([7; 32]);
    let member = |m: &Friends, p: &PersonId| {
        let cards = if *p == m.me() { m.id.me.cards.short() } else { m.friends[p].trust.cards().short() };
        Member { person: *p, since: 0, epoch: 1, cards, compared: 1, off: vec![], odd: false }
    };
    let members = [m.me()].iter().chain(people).map(|p| member(m, p)).collect();
    let st = GroupState { id, first: m.me(), seed: [1; 32], name: "Lea".into(), founder: m.me(), epoch: 1, lock: lock_of(&secret), members, past: vec![] };
    let signed = SignedState::make(&st, m.device(), &m.id.keys.sign);
    m.groups.insert(id, Group::new(st, signed, secret, now));
    m.chat_mut(&id);
    m.boxes = None;
    m.tell_group(&id, &[], 1, now).unwrap();
}

/// A1: a group can't have the id of two people's own conversation.
#[test]
fn q01_a_group_with_a_pairs_id_gets_nothing() {
    let r = Root::new("q01");
    let mut now = T;
    let (mut a, mut l, mut m) = (r.person(1, "Alex"), r.person(2, "Lea"), r.person(3, "Max"));
    befriend(&mut a, &mut m, &mut now);
    // Max knows Lea's and Alex' person ids (public to every friend and group mate).
    let (pa, pl) = (a.me(), l.me());
    trap(&mut m, ChatId(pair(&pa, &pl)), &[pa], now);
    talk(&mut a, &mut m, &mut now, 3);
    assert!(a.groups.is_empty());
    befriend(&mut a, &mut l, &mut now);
    let chat = a.chat_with(&pl);
    let m1 = say(&mut a, &chat, "Nur für dich, Lea", now);
    talk(&mut a, &mut l, &mut now, 3);
    talk(&mut a, &mut m, &mut now, 3);
    assert_eq!((texts(&l, &chat), texts(&m, &chat).len()), (vec!["Nur für dich, Lea".to_string()], 0));
    assert_eq!(a.states(&chat, &m1), [(pl, State::Arrived)]);
}

/// A1: nor the history with someone who was a friend, also not through an own device.
#[test]
fn q01b_nor_the_whole_history_with_someone_who_was_a_friend() {
    let r = Root::new("q01b");
    let mut now = T;
    let (mut a, mut l, mut m) = (r.person(1, "Alex"), r.person(2, "Lea"), r.person(3, "Max"));
    befriend(&mut a, &mut l, &mut now);
    befriend(&mut a, &mut m, &mut now);
    befriend(&mut l, &mut m, &mut now);
    let (pa, pl) = (a.me(), l.me());
    let chat = a.chat_with(&pl);
    say(&mut a, &chat, "Max nervt", now);
    talk(&mut a, &mut l, &mut now, 3);
    say(&mut l, &chat, "total", now);
    talk(&mut a, &mut l, &mut now, 3);
    a.remove_friend(&pl, false, now).unwrap(); // the conversation stays
    trap(&mut m, chat, &[pa, pl], now);
    talk(&mut a, &mut m, &mut now, 3);
    meet(&mut a, &mut m, &mut now);
    assert!(a.groups.is_empty() && texts(&m, &chat).is_empty());
    let mut other = r.device(&mut a, 4, now);
    let group = m.groups[&chat].clone();
    let _ = other.take_own(Own { groups: vec![group], ..Own::default() }, Some(now));
    assert!(other.groups.is_empty());
}

/// A2: a card at the end of all numbers can still be followed.
#[test]
fn q02_a_counter_at_the_end_is_followed_all_the_same() {
    let r = Root::new("q02");
    let mut now = T;
    let (mut a, mut b) = (r.person(1, "Alex"), r.person(2, "Lea"));
    befriend(&mut a, &mut b, &mut now);
    let mut third = r.device(&mut b, 4, now);
    let mut lost = r.device(&mut b, 3, now);
    talk(&mut a, &mut b, &mut now, 3);
    let (pb, gone) = (b.me(), lost.device());
    let vault = b.vault(false, now).unwrap();
    talk(&mut a, &mut b, &mut now, 3);
    talk(&mut lost, &mut b, &mut now, 3);
    // The finder, before Lea notices: one signed card, and it removes nobody.
    let key = lost.id.keys.sign.clone();
    assert!(lost.id.me.change(&key, |c| c.counter = u64::MAX - 1).is_err());
    lost.id.me.change(&key, |c| c.counter = (1 << 48) - 1).unwrap();
    lost.tell_card(now).unwrap();
    talk(&mut a, &mut lost, &mut now, 3);
    assert_eq!(a.friend(&pb).unwrap().counter, 1 << 48);
    // An own device doesn't go there with it.
    let far = lost.id.me.cards.clone();
    let _ = third.take_own(Own { cards: Some(far), ..Own::default() }, Some(now));
    third.set_name("Lea", 1, now).unwrap();
    assert!(third.my_card().counter < 1000);
    b.remove_device(&gone, now).unwrap();
    talk(&mut a, &mut b, &mut now, 5);
    let known = a.friend(&pb).unwrap();
    assert!(known.device(&gone).is_none() && known.device(&b.device()).is_some(), "{known:?}");
    // The way back from the vault works too.
    let mut n = Friends::restore(&r.0.join("9"), &vault, [9; 32], "Neu", now, Box::new(SeededRandom::new(9))).unwrap();
    assert!(n.my_card().device(&gone).is_none());
    meet(&mut n, &mut a, &mut now);
    // (That vault is from before the removal: its key went with the lost device.)
    assert!(a.friend(&pb).unwrap().device(&gone).is_none() && a.friend(&pb).unwrap().device(&n.device()).is_none());
}

/// A7: numbers with gaps. Two devices of one person come to an end with them.
#[test]
fn q03_two_own_devices_stop() {
    let r = Root::new("q03");
    let mut now = T;
    let (mut a, mut m) = (r.person(1, "Alex"), r.person(2, "Max"));
    befriend(&mut a, &mut m, &mut now);
    let (pa, chat) = (a.me(), m.chat_with(&a.me()));
    let (me, dev, key) = (m.me(), m.device(), m.id.keys.sign.clone());
    let mut ids = vec![];
    for i in 0..14_000 {
        let id = m.chat_mut(&chat).say(&Say::Message { reply: None, parts: vec![Part::Text("x".into())] }, me, dev, &key, now).unwrap();
        if i % 2 == 1 {
            ids.push(id);
        }
    }
    for c in ids.chunks(500) {
        m.post_records(&chat, Rel::Friend(pa), vec![Who::Person(pa)], c.to_vec(), true, now).unwrap();
    }
    talk(&mut a, &mut m, &mut now, 5);
    let n = a.chat(&chat).unwrap().len();
    assert!((1000..3000).contains(&n), "{n}");
    let mut a2 = r.device(&mut a, 3, now);
    assert_eq!(a2.chat(&chat).unwrap().len(), n, "both have everything");
    a.met(&[3; 32], now).unwrap();
    a2.met(&[1; 32], now).unwrap();
    let sent: Vec<usize> = (0..12)
        .map(|_| {
            now += 1000;
            round(&mut a, &mut a2, now).len()
        })
        .collect();
    assert_eq!(sent[6..].iter().sum::<usize>(), 0, "{sent:?}");
    // And with Max, whose device goes on offering the rest.
    for _ in 0..3 {
        meet(&mut a, &mut m, &mut now);
    }
    assert!(one_way(&mut a, &mut m, now).len() < 3);
    assert_eq!(a.chat(&chat).unwrap().len(), n);
}

/// A8, B6: what a friend claims to have isn't kept, let alone the union of it all.
#[test]
fn q04_what_a_friend_claims_to_have_takes_no_room() {
    let r = Root::new("q04");
    let mut now = T;
    let (mut a, mut m) = (r.person(1, "Alex"), r.person(2, "Max"));
    befriend(&mut a, &mut m, &mut now);
    let (pa, chat) = (a.me(), m.chat_with(&a.me()));
    say(&mut a, &chat, "x", now);
    talk(&mut a, &mut m, &mut now, 2);
    let own = a.device();
    let mut rng = SeededRandom::new(5);
    for i in 0..100u64 {
        let mut have = Have::default();
        for n in 0..500 {
            have.add(MsgId { device: DeviceId(random(&mut rng)), seq: 1 });
            have.add(MsgId { device: own, seq: 1000 * i + 2 * n });
        }
        let s = Summary { chat, have, reply: false, refused: Have::default(), checks: vec![], epoch: 0 };
        m.post(Rel::Friend(pa), vec![Who::Person(pa)], SUMMARY, enc(&s), None, now + i).unwrap();
    }
    talk(&mut a, &mut m, &mut now, 2);
    let (disk, known) = (r.size_of(1, &format!("chats/{chat}.log")), enc(&a.chats[&chat].known).len());
    assert!(known < 2000 && disk < 20_000, "{known} {disk}");
}

/// A6: letters in someone else's name cost that person nothing.
#[test]
fn q05_a_member_cannot_use_up_another_members_quota() {
    let r = Root::new("q05");
    let mut now = T;
    let (mut a, mut l, mut m) = (r.person(1, "Alex"), r.person(2, "Lea"), r.person(3, "Max"));
    befriend(&mut a, &mut l, &mut now);
    befriend(&mut a, &mut m, &mut now);
    let (pl, pm) = (l.me(), m.me());
    let g = a.create_group("G", &[pl, pm], now).unwrap();
    for x in [&mut l, &mut m] {
        talk(&mut a, x, &mut now, 3);
        x.accept_group(&g, now).unwrap();
        talk(&mut a, x, &mut now, 3);
    }
    now += 2 * HOUR;
    let secret = m.groups[&g].secret().clone();
    let to = parcel::address(&secret, &g.0, parcel::week(now));
    let devices = a.my_card().devices.clone();
    let (dev, key) = (m.device(), m.id.keys.sign.clone());
    let mut send = |a: &mut Friends, from: PersonId, kind: u16, n: u32| {
        let mut item = [0; 16];
        item[..4].copy_from_slice(&n.to_le_bytes());
        let letter = Letter { item, from, at: now, kind, data: vec![] };
        let w = parcel::seal(&letter, dev, &key, &secret, &to, &devices, &mut *m.rng).unwrap();
        assert!(a.receive(&w, None, now).is_err());
    };
    for i in 0..HOUR_LETTERS + 100 {
        send(&mut a, pl, if i % 2 == 0 { GROUP } else { RECORDS }, i);
    }
    let before = a.quotas.len();
    for i in 0..1000u32 {
        let mut p = [9; 32];
        p[..4].copy_from_slice(&i.to_le_bytes());
        send(&mut a, PersonId(p), GROUP, i);
    }
    assert_eq!(a.quotas.len(), before, "nor is room made for names that somebody made up");
    // Lea is heard, alone and in the group.
    let chat = l.chat_with(&a.me());
    say(&mut l, &chat, "Hilfe", now);
    say(&mut l, &g, "Hallo", now);
    l.rename_group(&g, "x", now).unwrap_err();
    one_way(&mut l, &mut a, now);
    assert_eq!((texts(&a, &chat).len(), texts(&a, &g).len()), (1, 1));
}

/// A8: one member can fill their own room in a group, not everybody's.
#[test]
fn q10_one_member_cannot_silence_the_group() {
    let r = Root::new("q10");
    let mut now = T;
    let (mut a, mut l, mut m) = (r.person(1, "Alex"), r.person(2, "Lea"), r.person(3, "Max"));
    befriend(&mut a, &mut l, &mut now);
    befriend(&mut a, &mut m, &mut now);
    let (pa, pl, pm) = (a.me(), l.me(), m.me());
    let g = a.create_group("G", &[pl, pm], now).unwrap();
    for x in [&mut l, &mut m] {
        talk(&mut a, x, &mut now, 3);
        x.accept_group(&g, now).unwrap();
        talk(&mut a, x, &mut now, 3);
    }
    let (me, dev, key) = (m.me(), m.device(), m.id.keys.sign.clone());
    let big = || Say::Message { reply: None, parts: vec![Part::Unknown { kind: 900, data: vec![1; 178 << 10] }] };
    for _ in 0..12 {
        for _ in 0..20 {
            let id = m.chat_mut(&g).say(&big(), me, dev, &key, now).unwrap();
            m.post_records(&g, Rel::Group(g), vec![Who::Person(pa)], vec![id], true, now).unwrap();
        }
        round(&mut a, &mut m, now);
        now += 20 * MINUTE;
    }
    let size = a.chat(&g).unwrap().size();
    assert!(size > MAX_MATE_BYTES / 2 && size < MAX_MATE_BYTES + (1 << 20), "{size}");
    assert!(a.events().contains(&Event::TooMuch { person: pm }));
    say(&mut l, &g, "Morgen um 6?", now);
    talk(&mut a, &mut l, &mut now, 3);
    assert_eq!(texts(&a, &g), ["Morgen um 6?"]);
}

/// B7: an old card, brought again by a relay, doesn't put old relays back in place.
#[test]
fn q11_old_hints_do_not_come_back() {
    let r = Root::new("q11");
    let mut now = T;
    let (mut a, mut b) = (r.person(1, "Alex"), r.person(2, "Lea"));
    befriend(&mut a, &mut b, &mut now);
    let pa = a.me();
    a.set_hints(vec!["wss://alt.example".into()], now).unwrap();
    let old = talk(&mut a, &mut b, &mut now, 2);
    assert_eq!(b.friend(&pa).unwrap().hints, ["wss://alt.example"]);
    a.set_hints(vec!["wss://neu.example".into()], now).unwrap();
    talk(&mut a, &mut b, &mut now, 2);
    b.seen.clear(); // as after a restart
    for w in &old {
        let _ = b.receive(w, None, now);
    }
    assert_eq!(b.friend(&pa).unwrap().hints, ["wss://neu.example"]);
}

/// B8: what a friend writes makes one item for an own device that is away, not one each.
#[test]
fn q13_a_friend_does_not_fill_the_outbox_towards_an_own_device() {
    let r = Root::new("q13");
    let mut now = T;
    let (mut a, mut m) = (r.person(1, "Alex"), r.person(2, "Max"));
    befriend(&mut a, &mut m, &mut now);
    let mut away = r.device(&mut a, 3, now);
    let chat = m.chat_with(&a.me());
    for _ in 0..3 {
        for _ in 0..1000 {
            say(&mut m, &chat, "x", now);
        }
        for _ in 0..12 {
            round(&mut a, &mut m, now);
            now += MINUTE;
        }
    }
    assert_eq!(a.chat(&chat).unwrap().len(), 3000);
    let files = std::fs::read_dir(r.0.join("1/out")).unwrap().count();
    assert!(a.out.len() < 50 && files < 50, "{} {files}", a.out.len());
    meet(&mut a, &mut away, &mut now);
    assert_eq!(away.chat(&chat).unwrap().len(), 3000);
}

/// A11: letters and files from a later n0te, with more in them everywhere.
#[test]
fn q09_a_later_version_is_understood() {
    #[derive(Serialize)]
    struct LaterSummary {
        chat: ChatId,
        have: Have,
        reply: bool,
        refused: Have,
        checks: Vec<LaterCheck>,
        epoch: u64,
        new: Vec<String>,
    }
    #[derive(Serialize)]
    struct LaterCheck {
        device: DeviceId,
        hash: [u8; 16],
        new: u64,
    }
    #[derive(Serialize, Deserialize, Debug, PartialEq)]
    struct LaterRules {
        see_online: bool,
        see_open: bool,
        see_where: bool,
        send: bool,
        write: bool,
        fetch: bool,
        quiet: bool,
        #[serde(default)]
        new: Option<String>,
    }
    let checks = (1..4).map(|n| LaterCheck { device: DeviceId([n; 32]), hash: [n; 16], new: 9 }).collect();
    let mut have = Have::default();
    have.add(MsgId { device: DeviceId([1; 32]), seq: 5 });
    let later = LaterSummary { chat: ChatId([1; 32]), have: have.clone(), reply: true, refused: Have::default(), checks, epoch: 7, new: vec!["x".into()] };
    let s: Summary = dec(&enc(&later)).unwrap();
    assert_eq!((s.chat, s.reply, s.epoch, s.checks.iter().map(|c| c.device.0[0]).collect::<Vec<_>>()), (ChatId([1; 32]), true, 7, vec![1, 2, 3]));
    assert!(s.have == have);
    // Today's, read later; and the other way round, in a list.
    let r: LaterRules = dec(&enc(&Rules { quiet: true, ..Rules::default() })).unwrap();
    assert_eq!((r.quiet, r.new), (true, None));
    let l = || LaterRules { see_online: false, see_open: true, see_where: false, send: true, write: false, fetch: true, quiet: false, new: Some("neu".into()) };
    let two: Vec<Rules> = dec(&enc(&vec![l(), l()])).unwrap();
    assert_eq!(two[1], Rules { see_online: false, see_open: true, see_where: false, send: true, write: false, fetch: true, quiet: false });
}

/// B10: a folder that a later n0te has changed beyond what this one understands isn't touched.
#[test]
fn a_folder_from_a_later_version_is_left_alone() {
    let r = Root::new("newer");
    drop(r.person(1, "Alex"));
    let f = r.0.join("1/settings.bin");
    let s = Store::open(&r.0.join("1"), false).unwrap();
    s.put("settings.bin", &Settings::default()).unwrap();
    s.make_newer("settings.bin");
    drop(s);
    let before = std::fs::read(&f).unwrap();
    let e = Friends::open_fast(&r.0.join("1"), Box::new(SeededRandom::new(1))).err().unwrap();
    assert!(matches!(e, Error::Newer), "{e:?}");
    assert_eq!(std::fs::read(&f).unwrap(), before);
}

/// B12 and B11: a friend can't make the engine fetch from an address nobody asked for, nor put
/// anything into a name that isn't text.
#[test]
fn places_and_signals_from_a_friend() {
    let r = Root::new("places");
    let mut now = T;
    let (mut a, mut m) = (r.person(1, "Alex"), r.person(2, "Max"));
    befriend(&mut a, &mut m, &mut now);
    a.events();
    let pa = a.me();
    let ready = |m: &mut Friends, now| m.post(Rel::Friend(pa), vec![Who::Person(pa)], FILE_READY, enc(&FileReady { hash: [5; 32], place: "http://10.0.0.1\n".into() }), None, now).unwrap();
    ready(&mut m, now);
    m.signal(&pa, Signal::Online { open: Some("x\u{202E}\n".repeat(500)), label: None });
    talk(&mut a, &mut m, &mut now, 2);
    let e = a.events();
    assert!(!e.iter().any(|e| matches!(e, Event::FileReady { .. })));
    let open = e.iter().find_map(|e| if let Event::Signal { signal: Signal::Online { open, .. }, .. } = e { open.clone() } else { None }).unwrap();
    assert!(open.chars().count() <= 200 && !open.contains(['\n', '\u{202E}']));
    a.wanted.insert((m.me(), [5; 32]));
    ready(&mut m, now);
    talk(&mut a, &mut m, &mut now, 2);
    assert!(a.events().contains(&Event::FileReady { person: m.me(), hash: [5; 32], place: "http://10.0.0.1".into() }));
}

/// B13: stopped between "the code is used" and writing down who asked.
#[test]
fn the_same_request_gets_the_same_answer_after_a_crash() {
    let r = Root::new("request");
    let mut now = T;
    let (mut a, mut b) = (r.person(1, "Alex"), r.person(2, "Lea"));
    let code = Code::parse(&a.make_code(now).unwrap()).unwrap();
    b.add_friend(&code, now).unwrap();
    one_way(&mut b, &mut a, now);
    let pb = b.me();
    let words = a.pending()[0].words.clone();
    // Exactly what lies there then: the code is used, nobody is known, no answer waits.
    a.forget_pending(&pb).unwrap();
    assert!(a.pending.is_empty() && a.out.is_empty() && a.codes.values().all(|c| c.used.is_some()));
    a.seen.clear();
    for _ in 0..30 {
        now += 10 * MINUTE;
        round(&mut a, &mut b, now);
    }
    assert_eq!((a.pending()[0].words.clone(), b.pending()[0].words.clone()), (words.clone(), words));
}

/// B14: stopped between the item and the conversation: nothing wrong goes out, and the next
/// message arrives.
#[test]
fn a_crash_while_sending_loses_nothing_that_was_shown() {
    let r = Root::new("crash");
    let mut now = T;
    let (mut a, mut b) = (r.person(1, "Alex"), r.person(2, "Lea"));
    befriend(&mut a, &mut b, &mut now);
    let chat = a.chat_with(&b.me());
    say(&mut a, &chat, "eins", now);
    let log = r.0.join(format!("1/chats/{chat}.log"));
    let before = std::fs::read(&log).unwrap();
    say(&mut a, &chat, "zwei", now);
    drop(a);
    std::fs::write(&log, before).unwrap();
    let mut a = r.open(1, 77);
    say(&mut a, &chat, "drei", now);
    talk(&mut a, &mut b, &mut now, 4);
    assert_eq!((texts(&a, &chat), texts(&b, &chat)), (vec!["eins".to_string(), "drei".into()], vec!["eins".to_string(), "drei".into()]));
    assert!(a.out.is_empty(), "{:?}", a.out.values().map(|i| (i.kind, i.msgs.clone())).collect::<Vec<_>>());
    // The other way round (the item is lost): it goes out at the next meeting.
    let m = say(&mut a, &chat, "vier", now);
    std::fs::read_dir(r.0.join("1/out")).unwrap().flatten().for_each(|f| std::fs::remove_file(f.path()).unwrap());
    drop(a);
    let mut a = r.open(1, 78);
    assert_ne!(a.states(&chat, &m)[0].1, State::Waiting, "it doesn't claim to be on its way");
    meet(&mut a, &mut b, &mut now);
    assert_eq!(texts(&b, &chat).len(), 3);
}

/// B15, B16, B17: kinds in between the known ones, damaged settings, a new own device.
/// Found by the storm: numbers count anew in every conversation, but a deletion went into the
/// letters of others too, where a message with the same number waited. Once those were confirmed,
/// the next message there "had arrived" before it was written.
#[test]
fn a_deletion_stays_in_its_conversation() {
    let r = Root::new("deletion");
    let mut now = T;
    let (mut a, mut l, mut m) = (r.person(1, "Alex"), r.person(2, "Lea"), r.person(3, "Max"));
    befriend(&mut a, &mut l, &mut now);
    befriend(&mut a, &mut m, &mut now);
    let (pl, pm) = (l.me(), m.me());
    let (lea, max) = (a.chat_with(&pl), a.chat_with(&pm));
    let (one, other) = (say(&mut a, &lea, "Eins", now), say(&mut a, &max, "Zwei", now));
    assert_eq!(one, other, "the same number");
    talk(&mut a, &mut m, &mut now, 2);
    assert_eq!((a.states(&lea, &one), a.states(&max, &other)), (vec![(pl, State::Waiting)], vec![(pm, State::Arrived)]));
    a.delete(&max, &other, now).unwrap();
    talk(&mut a, &mut l, &mut now, 2);
    assert_eq!(texts(&l, &lea), ["Eins"]);
    let next = say(&mut a, &lea, "Drei", now);
    assert_eq!(a.states(&lea, &next), [(pl, State::Waiting)]);
    talk(&mut a, &mut l, &mut now, 2);
    assert_eq!((texts(&l, &lea), a.states(&lea, &next)), (vec!["Eins".into(), "Drei".into()], vec![(pl, State::Arrived)]));
}

/// The same for a letter that is on its way already when something is put into it.
#[test]
fn a_receipt_counts_for_what_was_in_the_letter() {
    let r = Root::new("receipt");
    let mut now = T;
    let (mut a, mut l) = (r.person(1, "Alex"), r.person(2, "Lea"));
    befriend(&mut a, &mut l, &mut now);
    let (pl, from, to) = (l.me(), a.id.endpoint, [&Open(vec![l.id.endpoint]) as &dyn Way]);
    let chat = a.chat_with(&pl);
    let m = say(&mut a, &chat, "Ups", now);
    let on_its_way = a.pump(now, &to);
    a.delete(&chat, &m, now).unwrap();
    on_its_way.iter().flat_map(|d| &d.wires).for_each(|w| assert!(l.receive(w, Some(&from), now).is_ok()));
    assert_eq!(texts(&l, &chat), ["Ups"]);
    one_way(&mut l, &mut a, now); // the receipt for it
    talk(&mut a, &mut l, &mut now, 2);
    assert!(texts(&l, &chat).is_empty(), "the deletion came too");
}

/// Found by the storm: Max said goodbye to Lea alone. She saw him gone and wrote about him; but
/// the founder's next list still had him, and he read it.
#[test]
fn who_says_goodbye_to_one_only_is_not_shown_as_gone() {
    let r = Root::new("goodbye");
    let mut now = T;
    let (mut a, mut l, mut m) = (r.person(1, "Alex"), r.person(2, "Lea"), r.person(3, "Max"));
    befriend(&mut a, &mut l, &mut now);
    befriend(&mut a, &mut m, &mut now);
    befriend(&mut l, &mut m, &mut now);
    let (pa, pl, pm) = (a.me(), l.me(), m.me());
    let g = a.create_group("G", &[pl, pm], now).unwrap();
    talk(&mut a, &mut l, &mut now, 2);
    talk(&mut a, &mut m, &mut now, 2);
    l.accept_group(&g, now).unwrap();
    m.accept_group(&g, now).unwrap();
    for _ in 0..3 {
        talk(&mut a, &mut l, &mut now, 2);
        talk(&mut a, &mut m, &mut now, 2);
        talk(&mut l, &mut m, &mut now, 2);
    }
    m.post(Rel::Group(g), vec![Who::Person(pl)], LEAVE, enc(&Leave { chat: g, epoch: m.groups[&g].state.epoch }), None, now).unwrap();
    talk(&mut l, &mut m, &mut now, 2);
    let seen = |f: &Friends| (f.groups()[0].members.iter().map(|m| m.0).collect::<BTreeSet<_>>(), f.groups()[0].leaving.clone());
    assert_eq!(seen(&l), (BTreeSet::from([pa, pl, pm]), vec![pm]), "still there, and wants to go");
    // Nothing goes to him from here, also after a new list that has him.
    a.rename_group(&g, "H", now).unwrap();
    talk(&mut a, &mut l, &mut now, 2);
    let t = say(&mut l, &g, "Hallo", now);
    assert_eq!((seen(&l).1, l.states(&g, &t).len()), (vec![pm], 1));
    talk(&mut l, &mut m, &mut now, 2);
    assert!(texts(&m, &g).is_empty() && l.groups()[0].name == "H");
    // Once the founder knows, he is gone.
    m.leave_group(&g, now).unwrap();
    talk(&mut a, &mut m, &mut now, 2);
    talk(&mut a, &mut l, &mut now, 2);
    assert_eq!((seen(&l), seen(&a)), ((BTreeSet::from([pa, pl]), vec![]), (BTreeSet::from([pa, pl]), vec![])));
}

#[test]
fn small_things_of_the_first_round() {
    let r = Root::new("small");
    let mut now = T;
    let (mut a, mut b) = (r.person(1, "Alex"), r.person(2, "Lea"));
    befriend(&mut a, &mut b, &mut now);
    let (pa, pb) = (a.me(), b.me());
    b.events();
    a.post(Rel::Friend(pb), vec![Who::Person(pb)], 18, vec![], None, now).unwrap();
    talk(&mut a, &mut b, &mut now, 2);
    assert!(b.events().contains(&Event::Newer { person: pa }));

    a.set_hints(vec!["wss://mein.example".into()], now).unwrap();
    talk(&mut a, &mut b, &mut now, 2);
    a.set_settings(Settings { read_marks: false, ..a.settings().clone() }, now).unwrap();
    let mut second = r.device(&mut a, 3, now);
    assert_eq!(second.settings(), a.settings());
    assert_eq!(second.my_card().hints, ["wss://mein.example"]);
    second.set_name("Alex", 1, now).unwrap();
    meet(&mut second, &mut b, &mut now);
    assert_eq!(b.friend(&pa).unwrap().hints, ["wss://mein.example"]);

    a.set_settings(Settings { relays: false, ..a.settings().clone() }, now).unwrap();
    drop(a);
    let f = r.0.join("1/settings.bin");
    let mut bytes = std::fs::read(&f).unwrap();
    bytes[20] ^= 1;
    std::fs::write(&f, bytes).unwrap();
    let mut a = r.open(1, 79);
    assert!(!a.settings().on && a.events().contains(&Event::Damaged { file: "settings.bin".into() }));
    assert!(a.pump(now, &[&Open(vec![[2; 32]])]).is_empty());
}
