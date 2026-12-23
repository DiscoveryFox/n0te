//! Third review, the whole crate. A test that FAILS shows a fault.
use super::lab::*;
use super::*;
use crate::testing::SeededRandom;

/// t01 with real letters and the bytes of a real vault. The finder has read the vault that the
/// tablet made.
#[test]
fn u01_the_finder_comes_back_with_the_old_vault() {
    let r = Root::new("u01");
    let mut now = T;
    let (mut a, mut b) = (r.person(1, "Alex"), r.person(2, "Lea"));
    befriend(&mut a, &mut b, &mut now);
    let vault = b.vault(false, now).unwrap();
    b.vault_stored(now).unwrap();
    let mut lost = r.device(&mut b, 4, now);
    talk(&mut a, &mut b, &mut now, 3);
    b.remove_device(&lost.device(), &[], now).unwrap();
    talk(&mut b, &mut lost, &mut now, 3);
    talk(&mut a, &mut b, &mut now, 3);
    assert!(lost.removed_here && b.heard() == [(a.me(), true)] && b.my_card().recovery.is_empty());
    now += 60 * DAY;
    let mut x = Friends::restore(&r.0.join("9"), &vault, [9; 32], "Neu", now, Box::new(SeededRandom::new(9))).unwrap();
    let key = Bundle::read(&vault).unwrap().recovery.unwrap();
    x.id.me.come_back(&key, lost.id.me.cards(), &x.id.keys.entry([9; 32], "Neu", now), &mut SeededRandom::new(5));
    x.boxes = None;
    x.tell_card(now).unwrap();
    talk(&mut a, &mut x, &mut now, 3);
    let on = |f: &Friends, p: &PersonId, d: &DeviceId| f.friend(p).unwrap().device(d).is_some();
    println!("Alex believes the finder: {}, in doubt: {}", on(&a, &b.me(), &x.device()), a.in_doubt().len());
    println!("the tablet lists it: {}", b.my_card().device(&x.device()).is_some());
    let chat = a.chat_with(&b.me());
    say(&mut a, &chat, "geheim", now);
    talk(&mut a, &mut x, &mut now, 3);
    println!("the finder reads {:?}", texts(&x, &chat));
    assert!(!texts(&x, &chat).contains(&"geheim".to_string()));
}

/// t02: one letter from a friend, and Alex' friends never open again.
#[test]
fn u02_one_letter_and_the_folder_never_opens_again() {
    let r = Root::new("u02");
    let mut now = T;
    let (mut a, mut m) = (r.person(1, "Alex"), r.person(3, "Max"));
    befriend(&mut a, &mut m, &mut now);
    m.id.me.second_root(&m.id.keys.sign.clone(), &m.id.keys.entry([3; 32], "Handy", now));
    m.tell_card(now).unwrap();
    talk(&mut a, &mut m, &mut now, 3);
    drop(a);
    let again = Friends::open(&r.0.join("1"), Box::new(SeededRandom::new(1)));
    println!("{:?}", again.as_ref().err());
    assert!(again.is_ok());
}

/// The same from the own lost device, if it was the first one, also after it was taken off.
#[test]
fn u03_and_the_same_with_the_own_ones() {
    let r = Root::new("u03");
    let mut now = T;
    let mut lost = r.person(2, "Lea");
    let mut b = r.device(&mut lost, 4, now);
    meet(&mut b, &mut lost, &mut now);
    let mut lost = lost;
    now += HOUR;
    lost.id.me.second_root(&lost.id.keys.sign.clone(), &lost.id.keys.entry([2; 32], "Handy", now));
    lost.tell_own(lost.own_cards(), "card", now).unwrap();
    let from = lost.id.endpoint;
    for d in lost.pump(now, &[&Open(vec![b.id.endpoint])]) {
        for w in &d.wires {
            println!("{:?}", b.receive(w, Some(&from), now));
        }
    }
    b.remove_device(&lost.device(), &[], now).unwrap();
    drop(b);
    let again = Friends::open(&r.0.join("4"), Box::new(SeededRandom::new(1)));
    println!("{:?}", again.as_ref().err());
    assert!(again.is_ok());
}

/// The code after a lost device filled the list: can it still be read?
#[test]
fn u04_the_code_after_a_lost_device_filled_the_list() {
    let r = Root::new("u04");
    let mut now = T;
    let mut b = r.person(2, "Lea");
    let mut lost = r.device(&mut b, 4, now);
    let key = lost.id.keys.sign.clone();
    let mut rng = SeededRandom::new(3);
    println!("before: {}", b.make_code(now).unwrap().len());
    for _ in 0..90 {
        let k = DeviceKeys::new(&mut rng);
        lost.id.me.forge(&key, crate::person::Word::Device(k.entry([9; 32], "x", 0)));
    }
    lost.tell_card(now).unwrap();
    meet(&mut b, &mut lost, &mut now);
    println!("known {}; asked about {}", b.id.me.known().len(), b.brought_by(&lost.device()).len());
    if b.removed_here { println!("the tablet is off by the length of the list"); b.settle_devices(&[], now).unwrap(); } else { b.remove_device(&lost.device(), &[], now).unwrap(); }
    let code = b.make_code(now).unwrap();
    println!("after: {} characters, readable {}", code.len(), Code::parse(&code).is_ok());
    assert!(code.len() < 2953, "no QR code holds that");
}

/// A member pushes the clock of one message to the end before he is taken out: what he writes
/// afterwards still counts as written before.
#[test]
fn u05_who_was_taken_out_writes_on() {
    for far in [false, true] {
        let r = Root::new("u05");
        let mut now = T;
        let (mut a, mut l, mut m) = (r.person(1, "Alex"), r.person(2, "Lea"), r.person(3, "Max"));
        befriend(&mut a, &mut l, &mut now);
        befriend(&mut a, &mut m, &mut now);
        let g = a.create_group("G", &[l.me(), m.me()], now).unwrap();
        for x in [&mut l, &mut m] {
            talk(&mut a, x, &mut now, 3);
            x.accept_group(&g, now).unwrap();
            talk(&mut a, x, &mut now, 3);
        }
        meet(&mut l, &mut m, &mut now);
        if far { m.chat_mut(&g).begin((1 << 60) - 500); }
        say(&mut m, &g, "vorher", now);
        talk(&mut a, &mut m, &mut now, 3);
        talk(&mut l, &mut m, &mut now, 3);
        a.remove_member(&g, &m.me(), now).unwrap();
        talk(&mut a, &mut l, &mut now, 3);
        now += 10 * DAY;
        say(&mut m, &g, "nachher", now);
        meet(&mut a, &mut m, &mut now);
        meet(&mut l, &mut m, &mut now);
        println!("far {far}: Alex {:?} Lea {:?}", texts(&a, &g), texts(&l, &g));
        if far { assert!(!texts(&a, &g).contains(&"nachher".to_string()) && !texts(&l, &g).contains(&"nachher".to_string())); }
    }
}

/// What a wrong answer to "Welche davon gehoeren dir?" does, and whether it can be put right.
/// (Prints; nothing is asserted.)
#[test]
fn u06_a_wrong_answer() {
    let r = Root::new("u06");
    let mut now = T;
    let mut b = r.person(2, "Lea");
    let mut b2 = r.device(&mut b, 3, now);
    let mut lost = r.device(&mut b, 4, now);
    for _ in 0..2 { meet(&mut b, &mut b2, &mut now); meet(&mut b, &mut lost, &mut now); meet(&mut b2, &mut lost, &mut now); }
    b.remove_device(&lost.device(), &[], now).unwrap();
    lost.remove_device(&b.device(), &[b2.device()], now).unwrap();
    meet(&mut b2, &mut lost, &mut now);
    meet(&mut b, &mut b2, &mut now);
    let q = |f: &Friends| f.devices_in_question().len();
    println!("asked: tablet {} laptop {}", q(&b), q(&b2));
    // The wrong one ticked, the own laptop not.
    b.settle_devices(&[lost.device()], now).unwrap();
    for _ in 0..3 { meet(&mut b, &mut b2, &mut now); meet(&mut b, &mut lost, &mut now); }
    let names = |f: &Friends| f.my_card().devices.iter().map(|d| if d.id == b.id.keys.id() { "tablet" } else if d.id == lost.id.keys.id() { "LOST" } else { "laptop" }).collect::<Vec<_>>();
    println!("after the wrong answer: tablet {:?} q {} | laptop {:?} q {} out {}", names(&b), q(&b), names(&b2), q(&b2), b2.removed_here);
    b2.settle_devices(&[b.device()], now).unwrap();
    for _ in 0..3 { meet(&mut b, &mut b2, &mut now); }
    println!("the laptop says the right thing: tablet {:?} q {} | laptop {:?} q {} out {}", b.my_card().devices.len(), q(&b), b2.my_card().devices.len(), q(&b2), b2.removed_here);
    println!("tablet lists the lost one: {}, the laptop: {}", b.my_card().device(&lost.device()).is_some(), b.my_card().device(&b2.device()).is_some());
    if b.my_card().device(&lost.device()).is_some() { println!("{:?}", b.remove_device(&lost.device(), &[], now)); }
    for _ in 0..3 { meet(&mut b, &mut b2, &mut now); }
    println!("the lost one taken off at last: tablet {} q {} | laptop {} q {} out {}", b.my_card().devices.len(), q(&b), b2.my_card().devices.len(), q(&b2), b2.removed_here);
    println!("again on the tablet: {:?}", b.settle_devices(&[b2.device()], now));
    for _ in 0..3 { meet(&mut b, &mut b2, &mut now); }
    println!("the end: tablet {} q {} | laptop {} q {} out {}", b.my_card().devices.len(), q(&b), b2.my_card().devices.len(), q(&b2), b2.removed_here);
    println!("and once more on the laptop: {:?}", b2.settle_devices(&[b.device()], now));
    for _ in 0..3 { meet(&mut b, &mut b2, &mut now); }
    println!("then: tablet {} q {} | laptop {} q {} out {}", b.my_card().devices.len(), q(&b), b2.my_card().devices.len(), q(&b2), b2.removed_here);
}

/// Whatever makes a part unreadable, also a later n0te with stricter rules: only that part is
/// missing. (Here: a friend, a group and somebody who is becoming a friend, each with a list that
/// has two first steps, in both copies.)
#[test]
fn one_part_that_cannot_be_read_costs_only_itself() {
    let r = Root::new("one-part");
    let mut now = T;
    let (mut a, mut b, mut m) = (r.person(1, "Alex"), r.person(2, "Lea"), r.person(3, "Max"));
    befriend(&mut a, &mut b, &mut now);
    befriend(&mut a, &mut m, &mut now);
    let g = a.create_group("G", &[b.me(), m.me()], now).unwrap();
    let g2 = a.create_group("G2", &[b.me()], now).unwrap();
    let k = r.person(4, "Kim");
    let code = Code::parse(&{ let mut k = k; k.make_code(now).unwrap() }).unwrap();
    let kim = a.add_friend(&code, now).unwrap();
    let mut two = m.id.me.clone();
    two.two_roots(&m.id.keys.sign.clone(), &m.id.keys.entry([3; 32], "Handy", now));
    let bad = two.cards().clone();
    let (lea, max, tablet) = (b.me(), m.me(), a.device());
    // What n0te itself would never write.
    let write = |a: &Friends, name: &str, b: Vec<u8>| ["bin", "copy"].iter().for_each(|end| a.store.put_bytes(&format!("{name}.{end}"), &b).unwrap());
    let mut f = a.friends[&max].clone();
    f.trust = two.list.clone();
    assert!(a.store.keep(&format!("friends/{max}.bin"), &f).is_err());
    write(&a, &format!("friends/{max}"), enc(&f));
    let mut x = a.groups[&g].clone();
    x.state.members.iter_mut().for_each(|m| m.cards = bad.clone());
    write(&a, &format!("groups/{g}"), enc(&x));
    let mut p = a.pending.remove(&kim).unwrap();
    p.cards = bad.clone();
    write(&a, &format!("pending/{kim}"), enc(&p));
    a.id.split.insert(m.device(), (vec![], bad));
    write(&a, "me", enc(&a.id));
    drop(a);
    let mut a = r.open(1, 77);
    assert_eq!((a.device(), a.friends(), a.id.split.len(), a.pending.len()), (tablet, vec![lea], 0, 0));
    assert_eq!(a.groups.keys().copied().collect::<Vec<_>>(), [g2]);
    assert!(a.events().iter().filter(|e| matches!(e, Event::Damaged { .. })).count() >= 3);
    let chat = a.chat_with(&lea);
    say(&mut a, &chat, "geht noch", now);
    talk(&mut a, &mut b, &mut now, 3);
    assert_eq!(texts(&b, &chat), ["geht noch"]);
}

/// "Alex weiß es" only if Alex believes it. The laptop hears an old removal from the lost phone, and
/// has never heard that the phone is off; Alex has, long ago.
#[test]
fn what_is_not_believed_is_not_confirmed() {
    let r = Root::new("not-believed");
    let mut now = T;
    let (mut a, mut tablet) = (r.person(1, "Alex"), r.person(2, "Lea"));
    let mut laptop = r.device(&mut tablet, 3, now);
    let mut phone = r.device(&mut tablet, 4, now);
    talk(&mut laptop, &mut tablet, &mut now, 3);
    befriend(&mut a, &mut tablet, &mut now);
    talk(&mut laptop, &mut tablet, &mut now, 4);
    talk(&mut phone, &mut tablet, &mut now, 4);
    talk(&mut a, &mut laptop, &mut now, 4);
    assert_eq!(laptop.heard(), [(a.me(), true)]);
    tablet.remove_device(&phone.device(), &[laptop.device()], now).unwrap();
    talk(&mut a, &mut tablet, &mut now, 4);
    now += 20 * DAY;
    phone.remove_device(&tablet.device(), &[laptop.device()], now).unwrap();
    talk(&mut phone, &mut laptop, &mut now, 4);
    assert!(laptop.my_card().device(&tablet.device()).is_none());
    talk(&mut a, &mut laptop, &mut now, 6);
    assert_eq!(a.friend(&tablet.me()).unwrap().devices.len(), 2);
    assert_eq!(laptop.heard(), [(a.me(), false)]);
    assert!(laptop.out.values().any(|i| i.kind == CARD && i.open()), "it goes on trying");
}

/// Somebody's clock ran far ahead before they were taken out of a group: what the founder has of
/// them the others still take.
#[test]
fn the_last_words_of_somebody_whose_clock_ran_ahead() {
    let r = Root::new("last-words");
    let mut now = T;
    let (mut a, mut b, mut m) = (r.person(1, "Alex"), r.person(2, "Lea"), r.person(3, "Max"));
    befriend(&mut a, &mut b, &mut now);
    befriend(&mut a, &mut m, &mut now);
    let g = a.create_group("G", &[b.me(), m.me()], now).unwrap();
    talk(&mut a, &mut b, &mut now, 3);
    talk(&mut a, &mut m, &mut now, 3);
    b.accept_group(&g, now).unwrap();
    m.accept_group(&g, now).unwrap();
    talk(&mut a, &mut b, &mut now, 3);
    talk(&mut a, &mut m, &mut now, 3);
    say(&mut m, &g, "vorher", now);
    m.chats.get_mut(&g).unwrap().begin(1 << 40);
    say(&mut m, &g, "zuletzt", now);
    talk(&mut a, &mut m, &mut now, 3);
    assert_eq!(texts(&a, &g), ["vorher", "zuletzt"]);
    a.remove_member(&g, &m.me(), now).unwrap();
    // First only the new list; what else there is comes later, or when they meet.
    let from = a.id.endpoint;
    for d in a.pump(now, &[&Open(vec![b.id.endpoint])]) {
        if a.out.get(&d.item).is_some_and(|i| i.kind == GROUP) {
            d.wires.iter().for_each(|w| drop(b.receive(w, Some(&from), now)));
        }
        a.sent(d.ticket, Outcome::Handed, now).unwrap();
    }
    now += MINUTE;
    assert!(texts(&b, &g).is_empty() && b.groups()[0].members.len() == 2);
    for _ in 0..4 {
        meet(&mut a, &mut b, &mut now);
    }
    assert_eq!(texts(&b, &g), ["vorher", "zuletzt"]);
}

/// What lay in a folder before is still there if becoming a device in it fails.
#[test]
fn a_failed_start_takes_only_its_own_files_away() {
    let r = Root::new("failed-start");
    let mut a = r.person(1, "Alex");
    let vault = a.vault(true, T).unwrap();
    let mut b = Bundle::read(&vault).unwrap();
    b.chats.push((a.chat_with(&a.me()), vec![0xFF; 9]));
    let dir = r.0.join("5");
    std::fs::create_dir_all(dir.join("chats")).unwrap();
    std::fs::write(dir.join("chats/alt.loro"), b"alt").unwrap();
    assert!(Friends::restore(&dir, &b.write(), [5; 32], "Neu", T, Box::new(SeededRandom::new(5))).is_err());
    assert!(!Friends::exists(&dir));
    assert_eq!(std::fs::read(dir.join("chats/alt.loro")).unwrap(), b"alt");
    assert!(Friends::restore(&dir, &vault, [5; 32], "Neu", T, Box::new(SeededRandom::new(5))).is_ok());
}

/// Written by a newer n0te, by an old test version, or really damaged: three different things. Only
/// for the last one anything is touched. For every kind of file there is.
#[test]
fn newer_older_and_damaged_are_told_apart() {
    let r = Root::new("versions");
    let mut now = T;
    let (mut a, mut b, mut k) = (r.person(1, "Alex"), r.person(2, "Lea"), r.person(3, "Kim"));
    befriend(&mut a, &mut b, &mut now);
    let chat = a.chat_with(&b.me());
    a.create_group("G", &[b.me()], now).unwrap();
    a.make_code(now).unwrap();
    a.add_friend(&Code::parse(&k.make_code(now).unwrap()).unwrap(), now).unwrap();
    talk(&mut a, &mut b, &mut now, 2);
    // A snapshot and a log behind it.
    let m = say(&mut a, &chat, "weg", now);
    a.delete(&chat, &m, now).unwrap();
    say(&mut a, &chat, "da", now);
    drop(a);
    let dir = r.0.join("1");
    let all = || Store::files(&dir).into_iter().filter(|f| f.file_name().unwrap() != "lock").map(|f| (f.clone(), std::fs::read(f).unwrap())).collect::<Vec<_>>();
    let open = || Friends::open_fast(&dir, Box::new(SeededRandom::new(1)));
    let before = all();
    let kinds: BTreeSet<String> = before.iter().map(|(f, _)| f.strip_prefix(&dir).unwrap()).map(|f| format!("{}/{}", f.parent().unwrap().display(), f.extension().unwrap().display())).collect();
    for k in ["/bin", "/copy", "friends/bin", "friends/copy", "groups/bin", "pending/bin", "codes/bin", "out/bin", "chats/loro", "chats/log"] {
        assert!(kinds.contains(k), "{k} {kinds:?}");
    }
    for (f, was) in &before {
        let name = f.strip_prefix(&dir).unwrap().to_str().unwrap().to_string();
        for old in [false, true] {
            let s = Store::open(&dir, false).unwrap();
            if old { s.make_old(&name) } else { s.make_newer(&name) }
            drop(s);
            let now = all();
            let e = open().err().unwrap_or_else(|| panic!("{name} {old}"));
            assert!(if old { matches!(e, Error::TooOld) } else { matches!(e, Error::Newer) }, "{name} {e:?}");
            assert_eq!(all(), now, "{name}: nothing is touched");
            assert!(Friends::exists(&dir) && Friends::create(&dir, "x", 0, [1; 32], "x", T, Box::new(SeededRandom::new(1))).is_err());
        }
        // A number that nobody wrote is damage, and that never says "update".
        let mut b = was.clone();
        b[5] = 77;
        std::fs::write(f, &b).unwrap();
        assert!(open().is_ok(), "{name}");
        // As it was.
        Store::files(&dir).into_iter().for_each(|f| std::fs::remove_file(f).unwrap());
        before.iter().for_each(|(f, b)| std::fs::write(f, b).unwrap());
    }
    assert_eq!(texts(&open().unwrap(), &chat), ["da"]);
}

/// The same for the vault, for what two devices show each other, and for lists of devices.
#[test]
fn a_newer_vault_or_list_is_said_and_left_alone() {
    let r = Root::new("newer-vault");
    let mut now = T;
    let (mut a, mut b) = (r.person(1, "Alex"), r.person(2, "Lea"));
    befriend(&mut a, &mut b, &mut now);
    let vault = a.vault(true, now).unwrap();
    let new = NewDevice::new([7; 32], "Neu", &mut SeededRandom::new(7));
    let as_ = |b: &[u8], format, needs| {
        let mut b = b.to_vec();
        crate::store::renumber(&mut b, format, needs);
        b
    };
    let restore = |v: &[u8]| Friends::restore(&r.0.join("8"), v, [8; 32], "Neu", now, Box::new(SeededRandom::new(8))).map(drop);
    let join = |v: &[u8]| Friends::join(&r.0.join("8"), NewDevice::new([7; 32], "Neu", &mut SeededRandom::new(7)), v, Box::new(SeededRandom::new(8))).map(drop);
    for f in [&restore as &dyn Fn(&[u8]) -> Result<()>, &join, &Friends::check_vault] {
        assert!(matches!(f(&as_(&vault, 9, 9)), Err(Error::Newer)));
        assert!(matches!(f(&as_(&vault, 1, 1)), Err(Error::TooOld)));
        let mut bad = vault.clone();
        bad[40] ^= 1;
        assert!(matches!(f(&bad), Err(Error::Unreadable)));
        assert!(!Friends::exists(&r.0.join("8")));
    }
    // (Written by a newer one, but nothing in it that this one has to know.)
    assert!(Friends::check_vault(&vault).is_ok() && Friends::check_vault(&as_(&vault, 9, 2)).is_ok());
    assert!(matches!(a.add_device(&as_(&new.entry(now), 9, 9), &[7; 32], now), Err(Error::Newer)));
    // Only for the device at the other end, and nobody gets the answer with an entry that every
    // friend knows.
    assert!(matches!(a.add_device(&new.entry(now), &[9; 32], now), Err(Error::NotAllowed)));
    assert!(a.add_device(&new.entry(now), &[7; 32], now).is_ok());
    assert!(a.add_device(&new.entry(now), &[7; 32], now).is_ok());
    assert_eq!(a.my_card().device(&new.keys.id()).unwrap().name, "Neu");
    let copied = |endpoint| write_entry(&crate::person::Entry::claimed(Device { endpoint, ..new.keys.entry([7; 32], "Neu", now).device }));
    assert!(a.add_device(&copied([9; 32]), &[9; 32], now).is_err() && a.add_device(&copied([7; 32]), &[9; 32], now).is_err());
    // A friend's list with something new in it.
    let known = b.friend(&a.me()).unwrap().clone();
    b.events();
    let mut newer = a.id.me.clone();
    newer.make_newer();
    std::mem::swap(&mut a.id.me, &mut newer);
    assert!(matches!(Friends::check_vault(&a.bundle(None, false).write()), Err(Error::Newer)));
    a.tell_card(now).unwrap();
    talk(&mut a, &mut b, &mut now, 2);
    assert!(b.events().contains(&Event::Newer { person: a.me() }));
    assert_eq!(b.friend(&a.me()).unwrap(), &known);
    assert!(r.open_again(2, b).friend(&a.me()).is_some());
}

/// Rules 1 and 2 between friends: a word from nobody on the list counts for nothing, and nobody can
/// call another person's device their own.
#[test]
fn a_strangers_word_and_a_foreign_device() {
    use crate::person::{Entry, Word};
    let r = Root::new("strangers");
    let mut now = T;
    let (mut a, mut b, mut m) = (r.person(1, "Alex"), r.person(2, "Lea"), r.person(3, "Max"));
    befriend(&mut a, &mut b, &mut now);
    befriend(&mut b, &mut m, &mut now);
    let tablet = r.device(&mut m, 4, now);
    talk(&mut b, &mut m, &mut now, 3);
    let on = |b: &Friends, m: &Friends| b.friend(&m.me()).unwrap().devices.iter().map(|d| d.id).collect::<BTreeSet<_>>();
    let right = BTreeSet::from([m.device(), tablet.device()]);
    assert_eq!(on(&b, &m), right);
    let (good, own) = (m.id.me.clone(), m.id.keys.sign.clone());
    let alex = a.my_card().device(&a.device()).unwrap().clone();
    let words = [
        (Secret::new(&mut SeededRandom::new(9)), Word::Off { off: vec![tablet.device()], stay: vec![], against: vec![] }),
        (own, Word::Device(Entry::claimed(alex))),
    ];
    for (by, word) in words {
        m.id.me = good.clone();
        m.id.me.forge(&by, word);
        assert_ne!(enc(m.id.me.cards()), enc(good.cards()));
        m.tell_card(now).unwrap();
        talk(&mut b, &mut m, &mut now, 3);
        assert_eq!(on(&b, &m), right);
    }
    // And what he says rightly still arrives.
    m.id.me = good;
    m.set_name("Maxi", 0, now).unwrap();
    talk(&mut b, &mut m, &mut now, 3);
    assert_eq!(b.friend(&m.me()).unwrap().name, "Maxi");
}

/// Rule 8 between friends: the lost phone filled the list that Max knows, and another one that the
/// tablet knows. That the owner took it off still counts for Max.
#[test]
fn a_full_list_stops_no_removal_between_friends() {
    use crate::person::Word;
    let r = Root::new("full-list");
    let mut now = T;
    let (mut b, mut m) = (r.person(2, "Lea"), r.person(3, "Max"));
    let mut lost = r.device(&mut b, 4, now);
    befriend(&mut b, &mut m, &mut now);
    talk(&mut b, &mut lost, &mut now, 3);
    talk(&mut lost, &mut m, &mut now, 3);
    let (key, plain) = (lost.id.keys.sign.clone(), lost.id.me.clone());
    let mut rng = SeededRandom::new(5);
    for who in [&mut m, &mut b] {
        lost.id.me = plain.clone();
        for _ in 0..60 {
            let k = DeviceKeys::new(&mut rng);
            lost.id.me.forge(&key, Word::Device(k.entry([9; 32], "x", 0)));
        }
        lost.tell_card(now).unwrap();
        talk(&mut lost, who, &mut now, 3);
    }
    assert!(m.friend(&b.me()).unwrap().device(&lost.device()).is_some());
    if b.is_removed() { b.settle_devices(&[], now).unwrap(); } else { b.remove_device(&lost.device(), &[], now).unwrap(); }
    talk(&mut b, &mut m, &mut now, 3);
    let on: Vec<DeviceId> = m.friend(&b.me()).unwrap().devices.iter().map(|d| d.id).collect();
    assert_eq!(on, [b.device()]);
}

/// Only a device's own word makes its earlier word needless: with a helper the lost phone says "the
/// phone is off, and the tablet too", which is more than the owner said. For friends the tablet
/// doesn't just disappear.
#[test]
fn nobody_speaks_over_the_owners_removal() {
    use crate::person::Word;
    let r = Root::new("speaks-over");
    let mut now = T;
    let (mut b, mut m) = (r.person(2, "Lea"), r.person(3, "Max"));
    let mut lost = r.device(&mut b, 4, now);
    befriend(&mut b, &mut m, &mut now);
    talk(&mut b, &mut lost, &mut now, 3);
    talk(&mut lost, &mut m, &mut now, 3);
    let helper = DeviceKeys::new(&mut SeededRandom::new(6));
    lost.id.me.forge(&lost.id.keys.sign.clone(), Word::Device(helper.entry([9; 32], "Tablet", 0)));
    let off = vec![lost.device(), b.device()];
    lost.id.me.forge(&helper.sign, Word::Off { off, stay: vec![], against: vec![] });
    b.remove_device(&lost.device(), &[], now).unwrap();
    talk(&mut b, &mut m, &mut now, 3);
    let on = |m: &Friends| m.friend(&b.me()).unwrap().device(&b.device()).is_some();
    assert!(on(&m) && m.in_doubt().is_empty());
    lost.tell_card(now).unwrap();
    talk(&mut lost, &mut m, &mut now, 3);
    assert!(on(&m) || !m.in_doubt().is_empty(), "the tablet went without a word");
}

/// The first device says once more that it is the first, with other words: that step is no news, and
/// what else it brings still counts.
#[test]
fn a_second_first_step_is_left_out() {
    let r = Root::new("second-first");
    let mut now = T;
    let (mut b, mut m) = (r.person(2, "Lea"), r.person(3, "Max"));
    befriend(&mut b, &mut m, &mut now);
    let (key, e) = (m.id.keys.sign.clone(), m.id.keys.entry([3; 32], "Anders", now));
    m.id.me.second_root(&key, &e);
    m.set_name("Maxi", 0, now).unwrap();
    talk(&mut b, &mut m, &mut now, 3);
    let max = b.friend(&m.me()).unwrap();
    assert_eq!((max.name.as_str(), max.devices.len()), ("Maxi", 1));
    assert_ne!(max.devices[0].name, "Anders");
}
