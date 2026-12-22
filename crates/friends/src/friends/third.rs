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
    let key = dec::<Bundle>(&vault).unwrap().recovery.unwrap();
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
