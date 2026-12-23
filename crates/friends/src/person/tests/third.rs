//! Third review. A test that FAILS shows a fault.
use super::*;

/// Rule 4. The finder has read the vault: K, which the tablet itself put on the list. After the
/// removal three steps keep each other alive: K puts K2 on the list, K2 says once more that K is a
/// vault key "that knew of the removal", and `Net::new` adds that up whoever says it.
#[test]
fn t01_a_vault_key_from_before_brings_the_finder_back() {
    let mut rng = SeededRandom::new(1);
    let mut tablet = Dev::first(&mut rng);
    let mut laptop = tablet.add(3, &mut rng);
    let k = Secret::new(&mut rng);
    tablet.me.add_key(&tablet.keys.sign, sign_public(&k)).unwrap();
    let phone = tablet.add(2, &mut rng);
    laptop.hear(&tablet.cards(), T);
    let mut friend = trust(&tablet);
    tablet.off(&phone, &[]);
    laptop.hear(&tablet.cards(), T);
    friend.learn(&tablet.cards(), T).unwrap();
    assert!(friend.card().recovery.is_empty());
    let r: Vec<StepId> = tablet.me.cards().steps.iter().filter(|s| s.is_off()).map(Step::id).collect();
    // 60 days later. The phone was told of its removal, so the finder has that step.
    let later = T + 60 * DAY;
    let mut x = Dev { me: phone.me.clone(), keys: DeviceKeys::new(&mut rng) };
    x.me.list.learn(&tablet.cards(), 0).unwrap();
    let k2 = Secret::new(&mut rng);
    // (All together: each alone wouldn't hold. K's own step has to be there: from the old list.)
    let mut steps = phone.me.cards().steps.clone();
    steps.extend(x.me.cards().steps.iter().filter(|s| !phone.me.cards().has(&s.id())).cloned().collect::<Vec<_>>());
    let p = x.me.cards().person;
    steps.push(Step::make(&p, Word::Key { key: sign_public(&k2), seen: r.clone() }, &k, None));
    steps.push(Step::make(&p, Word::Key { key: sign_public(&k), seen: r }, &k2, None));
    steps.push(Step::make(&p, Word::Device(x.keys.entry([9; 32], "Fund", 7)), &k, None));
    let evil = Cards::meet(dec(&enc(&Cards { person: p, steps, needs: CARDS, now: None })).unwrap()).unwrap();
    let h = friend.learn(&evil, later);
    println!("friend: {h:?} believes the finder: {} odd {}", friend.card().device(&x.id()).is_some(), friend.odd());
    let m = laptop.hear(&evil, later);
    let t = tablet.hear(&evil, later);
    println!("laptop {m:?} {}; tablet {t:?} {}", laptop.ids().contains(&x.id()), tablet.ids().contains(&x.id()));
    // And does it get rid of the owner?
    let mut y = Dev { me: Me::from(x.me.secret.clone(), evil.clone()), keys: x.keys };
    y.me.take_off(&y.keys.sign, &tablet.id(), &[], &[]).map(|()| drop(friend.learn(&y.cards(), later))).ok();
    println!("after it takes off the tablet: tablet {} finder {} odd {}", friend.card().device(&tablet.id()).is_some(), friend.card().device(&y.id()).is_some(), friend.odd());
    assert!(friend.card().device(&y.id()).is_none());
}

/// The first device with two entries, both signed with the person key as well: a set that is taken
/// in and can never be read again.
#[test]
fn t02_two_first_entries_are_never_read_again() {
    let mut rng = SeededRandom::new(2);
    let phone = Dev::first(&mut rng);
    let mut friend = trust(&phone);
    let p = phone.me.cards().person;
    let mut steps = phone.me.cards().steps.clone();
    steps.retain(|s| s.root.is_empty());
    steps.push(Step::make(&p, Word::Device(phone.keys.entry([7; 32], "Handy", 9)), &phone.keys.sign, Some(&phone.me.secret)));
    let c = Cards::meet(dec(&enc(&Cards { person: p, steps, needs: CARDS, now: None })).unwrap()).unwrap();
    let h = friend.learn(&c, T);
    println!("{h:?}, {} steps with the person key", friend.cards.steps.iter().filter(|s| !s.root.is_empty()).count());
    let r = dec::<Trust>(&enc(&friend)).unwrap().read();
    assert!(r.is_ok(), "{:?}", r.err());
}

/// The person has to be asked about every device that came by the lost one, also by a key out of the
/// vault that it could read.
#[test]
fn t03_who_came_by_the_vaults_key_is_not_asked_about() {
    let mut rng = SeededRandom::new(3);
    let mut tablet = Dev::first(&mut rng);
    let k = Secret::new(&mut rng);
    tablet.me.add_key(&tablet.keys.sign, sign_public(&k)).unwrap();
    let phone = tablet.add(2, &mut rng);
    let mut n = Dev { me: phone.me.clone(), keys: DeviceKeys::new(&mut rng) };
    n.me.sign(&k, vec![Word::Device(n.keys.entry([9; 32], "Tablet 2", 7))]).unwrap();
    tablet.hear(&n.cards(), T);
    let asked: Vec<DeviceId> = tablet.me.brought(&phone.id(), &tablet.id()).iter().map(|d| d.id).collect();
    tablet.off(&phone, &[]);
    println!("asked {asked:?}, stays {}", tablet.ids().contains(&n.id()));
    assert!(asked.contains(&n.id()) || !tablet.ids().contains(&n.id()));
}

/// A name with the highest number but one, and an honest device that changes anything after it.
#[test]
fn t04_the_end_of_the_numbers() {
    let mut rng = SeededRandom::new(4);
    let mut tablet = Dev::first(&mut rng);
    let mut laptop = tablet.add(3, &mut rng);
    let mut phone = tablet.add(2, &mut rng);
    laptop.hear(&tablet.cards(), T);
    phone.me.forge(&phone.keys.sign, Word::Face { name: "Lea".into(), colour: 1, counter: MAX_COUNTER - 1, hints: vec![], seen: vec![] });
    laptop.hear(&phone.cards(), T);
    laptop.name("Lea L.");
    tablet.hear(&laptop.cards(), T);
    tablet.off(&phone, &[]);
    laptop.hear(&tablet.cards(), T);
    for d in [&mut tablet, &mut laptop] {
        let r = d.me.face(&d.keys.sign, |c| c.hints = vec!["wss://neu.example".into()]);
        println!("{r:?} at {}", d.me.card().counter);
        assert!(r.is_ok(), "no name and no address can be changed any more");
    }
}

/// How long does it take to read what somebody says about themselves?
#[test]
fn t05_cost() {
    for (n, wide) in [(24usize, true), (100, true), (240, false), (240, true)] {
        let mut rng = SeededRandom::new(5);
        let first = Dev::first(&mut rng);
        let mut friend = trust(&first);
        let p = first.me.cards().person;
        let mut steps = first.me.cards().steps.clone();
        // One hundred devices in a row or fewer, then removals none of which contains another.
        let devs: Vec<DeviceKeys> = (0..n / 3).map(|_| DeviceKeys::new(&mut rng)).collect();
        let mut by = first.keys.sign.clone();
        for d in &devs {
            steps.push(Step::make(&p, Word::Device(d.entry([1; 32], "x", 1)), &by, None));
            by = if wide { first.keys.sign.clone() } else { d.sign.clone() };
        }
        for i in 0..n - devs.len() {
            let mut off: Vec<DeviceId> = (0..100).map(|_| DeviceId(crate::crypto::random(&mut rng))).collect();
            off.push(devs[(i + 1) % devs.len()].id());
            steps.push(Step::make(&p, Word::Off { off, stay: vec![], against: vec![] }, &devs[i % devs.len()].sign, None));
        }
        let bytes = enc(&Cards { person: p, steps, needs: CARDS, now: None });
        let t = std::time::Instant::now();
        let c = Cards::meet(dec(&bytes).unwrap()).unwrap();
        let meet = t.elapsed();
        let r = friend.learn(&c, T).map(|_| ());
        println!("{n} steps wide {wide}: {} bytes, meet {meet:?}, all {:?}, {r:?}, {} steps left", bytes.len(), t.elapsed(), friend.cards.steps.len());
    }
}

/// How big is what an honest person says of themselves, after a lost device filled the list?
#[test]
fn t06_a_code_after_a_lost_device_filled_the_list() {
    let mut rng = SeededRandom::new(6);
    let mut tablet = Dev::first(&mut rng);
    let phone = tablet.add(2, &mut rng);
    let before = enc(&tablet.me.cards().short()).len();
    let mut m = phone.me.clone();
    for i in 0..90 {
        let k = DeviceKeys::new(&mut rng);
        m.forge(&phone.keys.sign, Word::Device(k.entry([i; 32], "x", 0)));
    }
    let _ = tablet.hear(&Cards::meet(dec(&enc(m.cards())).unwrap()).unwrap(), T);
    println!("known {} on the list {}", tablet.me.known().len(), tablet.ids().len());
    tablet.off(&phone, &[]);
    println!("before {before}, after {} bytes, in all {}", enc(&tablet.me.cards().short()).len(), enc(tablet.me.cards()).len());
}

/// Two lost devices that work together, the owner's two devices take off one each at the same time.
#[test]
fn t07_two_lost_ones_two_removals() {
    many(500, |seed| {
        let mut rng = SeededRandom::new(seed);
        let mut a = Dev::first(&mut rng);
        let mut b = a.add(2, &mut rng);
        let mut x = if rng.below(2) == 0 { a.add(3, &mut rng) } else { b.add(3, &mut rng) };
        let mut y = if rng.below(2) == 0 { a.add(4, &mut rng) } else { x.add(4, &mut rng) };
        for _ in 0..2 {
            for c in [a.cards(), b.cards(), x.cards(), y.cards()] {
                [&mut a, &mut b, &mut x, &mut y].into_iter().for_each(|d| _ = d.hear(&c, T));
            }
        }
        let mut friend = trust(&a);
        let k = Secret::new(&mut rng);
        a.me.add_key(&a.keys.sign, sign_public(&k)).unwrap();
        for d in [&mut b, &mut x, &mut y] {
            d.hear(&a.cards(), T);
        }
        let mut f = Finder { keys: vec![x.keys.sign.clone(), y.keys.sign.clone(), k], lists: vec![x.me.clone(), y.me.clone()] };
        for _ in 0..rng.below(10) {
            f.act(&mut rng, &[a.cards(), b.cards()]);
            if rng.below(3) == 0 { friend.learn(&f.says(&mut rng), T).ok(); }
        }
        a.off(&x, &[b.id(), y.id()]);
        b.off(&y, &[a.id(), x.id()]);
        if std::env::var("N0TE_STORM").ok() == Some(seed.to_string()) { println!("a: {:?}\nb: {:?}", say(&a.me.list), say(&b.me.list)); }
        let honest = set(&[&a, &b]);
        let mut now = T;
        for n in 0..40 {
            f.act(&mut rng, &[a.cards(), b.cards()]);
            now += rng.below(DAY);
            friend.learn(&f.says(&mut rng), now).ok();
            if n == 5 { friend.learn(&a.cards(), now).unwrap(); }
            if n == 9 { friend.learn(&b.cards(), now).unwrap(); }
            if std::env::var("N0TE_STORM").ok() == Some(seed.to_string()) { println!("{n} {} {:?} odd {}\n  a {} b {} x {} y {} refused {:?}", (now - T) / DAY, say(&friend), friend.odd(), a.id(), b.id(), x.id(), y.id(), friend.refused.iter().map(|r| hex(&r[..3])).collect::<Vec<_>>()); }
            if n >= 9 {
                assert!(friend.card().devices.iter().all(|d| honest.contains(&d.id)), "{seed} {n} {:?}", say(&friend));
                // Nobody disappears without a word.
                assert!(friend.odd() || friend.card().devices.len() == 2, "{seed} {n} {}", friend.tell());
                assert!(dec::<Trust>(&enc(&friend)).unwrap().read().is_ok(), "{seed}");
            }
        }
    });
}

/// The finder uses the vault as it is meant to be used (`restore`, unchanged n0te), and a friend
/// hears that first. Then the owner takes the phone off. The owner's removal ends that key, but it is
/// thrown away as "says nothing new": no doubt, and the friend goes on believing the finder.
#[test]
fn t08_restored_by_the_finder_first() {
    let mut rng = SeededRandom::new(8);
    let mut tablet = Dev::first(&mut rng);
    let k = Secret::new(&mut rng);
    tablet.me.add_key(&tablet.keys.sign, sign_public(&k)).unwrap();
    let phone = tablet.add(2, &mut rng);
    let mut friend = trust(&tablet);
    let mut x = Dev { me: Me::from(phone.me.secret.clone(), phone.cards()), keys: DeviceKeys::new(&mut rng) };
    let e = x.keys.entry([9; 32], "Neu", 7);
    x.me.restore(&k, e).unwrap();
    println!("{:?}", friend.learn(&x.cards(), T).unwrap());
    tablet.off(&phone, &[]);
    let h = friend.learn(&tablet.cards(), T + HOUR_).unwrap();
    println!("the owner's removal: {h:?}; on the list: finder {}, tablet {}; odd {}", friend.card().device(&x.id()).is_some(), friend.card().device(&tablet.id()).is_some(), friend.odd());
    assert!(friend.odd() || friend.card().device(&x.id()).is_none());
}
const HOUR_: Millis = 3_600_000;

/// The laptop came by the phone. The tablet took both off by mistake (nothing ticked), and the person
/// put that right there at once ("Welche davon gehoeren dir?"). The friend only heard the second
/// removal, all is well for a month. Then the finder sends the first one, which the phone was told.
#[test]
fn t10_a_removal_that_was_taken_back_is_sent_again() {
    let mut rng = SeededRandom::new(10);
    let mut tablet = Dev::first(&mut rng);
    let mut phone = tablet.add(2, &mut rng);
    let laptop = phone.add(3, &mut rng);
    tablet.hear(&laptop.cards(), T);
    let mut friend = trust(&tablet);
    tablet.off(&phone, &[]);
    let first = tablet.cards();
    tablet.me.settle(&tablet.keys.sign, &[laptop.id()], &[laptop.cards()]).unwrap();
    assert_eq!(tablet.ids(), set(&[&tablet, &laptop]));
    let mut l = Dev { me: Me::from(tablet.me.secret.clone(), tablet.cards()), keys: laptop.keys };
    friend.learn(&tablet.cards(), T).unwrap();
    assert_eq!((ids(friend.card()), friend.odd()), (set(&[&tablet, &l]), false));
    let later = T + 30 * DAY;
    println!("{:?}", friend.learn(&first, later).unwrap());
    let m = l.hear(&first, later);
    println!("friend: {} devices, in doubt {}; laptop: {m:?}, {} devices", friend.card().devices.len(), friend.odd(), l.ids().len());
    assert_eq!((ids(friend.card()), friend.odd()), (set(&[&tablet, &l]), false));
}

/// The lost first device says that the new vault key is one "made without knowing of the removal".
/// `trace` meets it first, so `from` names it; in a code only its word is kept and the tablet's is
/// not: whoever scans the code has a list without the laptop that was restored with that key.
#[test]
fn t11_a_code_keeps_only_the_first_word_about_a_key() {
    let mut rng = SeededRandom::new(11);
    let mut phone = Dev::first(&mut rng);
    let mut tablet = phone.add(2, &mut rng);
    tablet.off(&phone, &[]);
    let k = Secret::new(&mut rng);
    tablet.me.add_key(&tablet.keys.sign, sign_public(&k)).unwrap();
    // The new laptop is put on the list with the key; the tablet stays.
    let keys = DeviceKeys::new(&mut rng);
    tablet.me.forge(&k, Word::Device(keys.entry([5; 32], "Laptop", 9)));
    let l = DeviceId(sign_public(&keys.sign));
    assert!(tablet.ids().contains(&l), "the laptop is on the list");
    let friend = trust(&tablet);
    // The finder was told all of that, and says something about K.
    let mut f = Dev { me: tablet.me.clone(), keys: phone.keys.clone() };
    f.me.forge(&phone.keys.sign, Word::Key { key: sign_public(&k), seen: vec![] });
    println!("{:?}", tablet.hear(&f.cards(), T + 60 * DAY));
    let mut fr = friend.clone();
    println!("{:?}", fr.learn(&f.cards(), T + 60 * DAY));
    println!("tablet {} friend {}", tablet.ids().contains(&l), ids(fr.card()).contains(&l));
    let code = Trust::new(Cards::meet(tablet.cards().short()).unwrap());
    println!("code: {} devices of {}", code.card().devices.len(), tablet.ids().len());
    assert_eq!((ids(fr.card()), ids(code.card())), (tablet.ids(), tablet.ids()));
}

/// Words about one key are all kept. A lost device that isn't known as lost yet says very many.
#[test]
fn t12_very_many_words_about_one_key() {
    for many in [1usize, 40, 90, 230] {
        let mut rng = SeededRandom::new(12);
        let mut tablet = Dev::first(&mut rng);
        let mut phone = tablet.add(2, &mut rng);
        let laptop = tablet.add(3, &mut rng);
        let mut laptop = Dev { me: Me::from(laptop.me.secret.clone(), tablet.cards()), keys: laptop.keys };
        let mut friend = trust(&tablet);
        let k = sign_public(&Secret::new(&mut rng));
        let mut heard = [0; 3];
        for i in 0..many {
            let mut one = phone.me.clone();
            one.forge(&phone.keys.sign, Word::Key { key: k, seen: vec![[(i % 250) as u8; 16]; 1 + i / 250] });
            let c = one.cards().clone();
            phone.me = one;
            let id = tablet.id();
            heard[0] += tablet.me.merge(&c, &id, T).is_ok() as usize;
            let id = laptop.id();
            heard[1] += laptop.me.merge(&c, &id, T).is_ok() as usize;
            heard[2] += friend.learn(&c, T).is_ok() as usize;
        }
        println!("{many}: taken {heard:?}; steps tablet {} laptop {} friend {}", tablet.me.cards().steps.len(), laptop.me.cards().steps.len(), friend.cards.steps.len());
        let r = tablet.me.take_off(&tablet.keys.sign, &phone.id(), &[], &[]);
        println!("   the removal: {r:?}, steps {}", tablet.me.cards().steps.len());
        r.unwrap();
        let c = tablet.cards();
        println!("   friend {:?} laptop {:?}", friend.learn(&c, T + 1), { let id = laptop.id(); laptop.me.merge(&c, &id, T + 1) });
        assert!(friend.card().device(&phone.id()).is_none() && laptop.me.card().device(&phone.id()).is_none(), "{many}");
        assert!(tablet.me.add(&tablet.keys.sign, DeviceKeys::new(&mut rng).entry([4; 32], "x", 0)).is_ok());
    }
}

/// Only the person key makes a first device: without that anybody could write a list for a person
/// who isn't them.
#[test]
fn t13_only_the_person_key_vouches_for_the_first_device() {
    let mut rng = SeededRandom::new(13);
    let real = Dev::first(&mut rng);
    let (person, other) = (real.cards().person, Secret::new(&mut rng));
    // Somebody else's device, everything as it should be but for the key under the first step.
    let keys = DeviceKeys::new(&mut rng);
    let list = |key: &Secret| {
        let face = Word::Face { name: "Lea".into(), colour: 1, counter: 1, hints: vec![], seen: vec![] };
        Cards { person, steps: vec![Step::make(&person, Word::Device(keys.entry([9; 32], "Tablet", 5)), &keys.sign, Some(key)), Step::make(&person, face, &keys.sign, None)], needs: CARDS, now: None }
    };
    let read = |c: Cards| Cards::meet(dec(&enc(&c)).unwrap());
    assert!(matches!(read(list(&other)), Err(Error::Forged)));
    assert!(matches!(read(list(&keys.sign)), Err(Error::Forged)));
    assert!(read(list(&real.me.secret)).is_ok());
    for i in [0, 31, 63] {
        let mut c = real.cards();
        c.steps[0].root[i] ^= 1;
        assert!(matches!(read(c), Err(Error::Forged)));
    }
    let mut c = real.cards();
    c.steps[0].root.pop();
    assert!(read(c).is_err());
}

/// Who came by a device that may object may do so as well, also if they were never heard of here.
#[test]
fn t14_who_came_by_it_may_object_too() {
    let mut rng = SeededRandom::new(14);
    let mut tablet = Dev::first(&mut rng);
    let mut phone = tablet.add(2, &mut rng);
    let friend = trust(&tablet);
    let mut x = phone.add(3, &mut rng);
    x.off(&tablet, &[]);
    tablet.off(&phone, &[]);
    for (days, doubt) in [(3, true), (20, false)] {
        let mut f = friend.clone();
        f.learn(&tablet.cards(), T).unwrap();
        let heard = f.learn(&x.cards(), T + days * DAY).unwrap();
        assert_eq!((matches!(heard, Heard::Doubt(_)), f.odd(), f.card().device(&tablet.id()).is_none()), (doubt, doubt, doubt), "{days} {heard:?}");
    }
}

/// Everybody who vouches for a device is remembered: it stays if one of them goes.
#[test]
fn t15_one_of_two_who_vouch_is_enough() {
    let mut rng = SeededRandom::new(15);
    let mut first = Dev::first(&mut rng);
    let (mut a, mut b) = (first.add(2, &mut rng), first.add(3, &mut rng));
    b.hear(&first.cards(), T);
    let before = first.me.clone();
    let x = DeviceKeys::new(&mut rng);
    for d in [&mut a, &mut b] {
        d.me.forge(&d.keys.sign, Word::Device(x.entry([4; 32], "Laptop", 7)));
    }
    let mut friend = trust(&first);
    friend.learn(&a.cards(), T).unwrap();
    friend.learn(&b.cards(), T).unwrap();
    assert!(friend.card().device(&x.id()).is_some());
    for gone in [a.id(), b.id()] {
        // Only the removal: who else vouched isn't said again.
        let mut me = before.clone();
        me.forge(&first.keys.sign, Word::Off { off: vec![gone], stay: vec![], against: vec![] });
        let mut f = friend.clone();
        f.learn(me.cards(), T).unwrap();
        assert!(f.card().device(&gone).is_none() && f.card().device(&x.id()).is_some());
        assert!(f.clone().read().unwrap().card().device(&x.id()).is_some());
    }
}

/// A removal that the person said was not them, by a device that is theirs all the same: it doesn't
/// count for who compared words with them, nor on that one's other devices.
#[test]
fn t16_what_was_taken_back_never_counts_again() {
    let mut rng = SeededRandom::new(16);
    let mut tablet = Dev::first(&mut rng);
    let mut phone = tablet.add(2, &mut rng);
    let mut other = trust(&tablet);
    phone.off(&tablet, &[]);
    let wrong = phone.cards();
    tablet.hear(&wrong, T);
    let mine = phone.id();
    tablet.me.settle(&tablet.keys.sign, &[mine], std::slice::from_ref(&wrong)).unwrap();
    assert_eq!(tablet.ids(), set(&[&tablet, &phone]));
    let compared = Trust::new(Cards::meet(tablet.cards()).unwrap());
    other.join(&compared, T).unwrap();
    for mut t in [compared, other] {
        t.learn(&wrong, T + DAY).unwrap();
        assert_eq!((ids(t.card()), t.odd()), (set(&[&tablet, &phone]), false));
        t = t.read().unwrap();
        t.learn(&wrong, T + 2 * DAY).unwrap();
        assert_eq!((ids(t.card()), t.odd()), (set(&[&tablet, &phone]), false));
    }
}

/// Words were compared with a device that was taken off by one it has never heard of: that one is
/// off from then on.
#[test]
fn t17_who_took_off_the_one_that_words_were_compared_with() {
    let mut rng = SeededRandom::new(17);
    let mut tablet = Dev::first(&mut rng);
    let mut laptop = tablet.add(2, &mut rng);
    let mut before = trust(&tablet);
    let mut lost = laptop.add(3, &mut rng);
    let keep = laptop.id();
    lost.off(&tablet, &[keep]);
    before.learn(&lost.cards(), T).unwrap();
    assert!(before.card().device(&tablet.id()).is_none());
    let mut t = Trust::new(Cards::meet(tablet.cards()).unwrap()).settled(&before, &tablet.id());
    for days in [0, 1, 30] {
        let _ = t.learn(&lost.cards(), T + days * DAY);
        assert_eq!((ids(t.card()), t.odd()), (set(&[&tablet, &laptop]), false), "{days}");
    }
}

/// The finder takes the laptop off, then the owner takes the finder off. Before that they are asked
/// about the laptop too, which nobody else took off; if they have it, it is on the list again.
#[test]
fn t20_whom_the_lost_one_took_off() {
    let mut rng = SeededRandom::new(20);
    let mut tablet = Dev::first(&mut rng);
    let laptop = tablet.add(2, &mut rng);
    let mut phone = tablet.add(3, &mut rng);
    let mut friend = trust(&tablet);
    let keep = tablet.id();
    phone.off(&laptop, &[keep]);
    assert!(!tablet.hear(&phone.cards(), T).out);
    friend.learn(&phone.cards(), T).unwrap();
    assert_eq!((tablet.ids(), ids(friend.card())), (set(&[&tablet, &phone]), set(&[&tablet, &phone])));
    let asked = |d: &Dev, off: &Dev| d.me.brought(&off.id(), &d.id()).iter().map(|x| x.id).collect::<Vec<_>>();
    assert_eq!(asked(&tablet, &phone), [laptop.id()]);
    // No: it stays off, and nobody is in doubt.
    let mut no = Dev { me: tablet.me.clone(), keys: tablet.keys.clone() };
    no.off(&phone, &[]);
    let mut f = friend.clone();
    f.learn(&no.cards(), T + DAY).unwrap();
    assert_eq!((no.ids(), ids(f.card()), f.odd(), no.me.list.odd()), (set(&[&tablet]), set(&[&tablet]), false, false));
    // Yes: the friend hears that something was not the person, and compares words.
    tablet.off(&phone, &[laptop.id()]);
    assert_eq!((tablet.ids(), tablet.me.list.odd()), (set(&[&tablet, &laptop]), false));
    assert!(matches!(friend.learn(&tablet.cards(), T + DAY).unwrap(), Heard::Doubt(_)));
    let mut friend = Trust::new(Cards::meet(tablet.cards()).unwrap()).settled(&friend, &tablet.id());
    friend.learn(&phone.cards(), T + 2 * DAY).unwrap();
    assert_eq!((ids(friend.card()), friend.odd()), (set(&[&tablet, &laptop]), false));
    // Another one that is taken off by the owner is not asked about.
    let other = tablet.add(4, &mut rng);
    tablet.off(&laptop, &[]);
    assert_eq!(asked(&tablet, &other), []);
}

/// Only the friends hear from the lost phone that the laptop is off: that is a conflict, although
/// the phone says nothing of the tablet that took it off.
#[test]
fn t21_nobody_disappears_silently() {
    let mut rng = SeededRandom::new(21);
    let mut tablet = Dev::first(&mut rng);
    let laptop = tablet.add(2, &mut rng);
    let mut phone = tablet.add(3, &mut rng);
    let mut friend = trust(&tablet);
    tablet.off(&phone, &[]);
    friend.learn(&tablet.cards(), T).unwrap();
    let before = friend.clone();
    // What it brought itself and takes off again is nobody's: no doubt from that.
    let puppet = phone.add(9, &mut rng);
    let rest = [tablet.id(), laptop.id()];
    phone.off(&puppet, &rest);
    assert!(!matches!(friend.learn(&phone.cards(), T + DAY).unwrap(), Heard::Doubt(_)));
    assert_eq!((ids(friend.card()), friend.odd()), (set(&[&tablet, &laptop]), false));
    let mut friend = before;
    phone.off(&laptop, &rest[..1]);
    assert!(matches!(friend.learn(&phone.cards(), T + DAY).unwrap(), Heard::Doubt(_)));
    let friend = Trust::new(Cards::meet(tablet.cards()).unwrap()).settled(&friend, &tablet.id());
    assert_eq!((ids(friend.card()), friend.odd()), (set(&[&tablet, &laptop]), false));
}

/// The finder puts more on the list than a removal can name, and takes them off again; then the
/// owner takes it off: nobody is in doubt because of that.
#[test]
fn t22_a_full_list_is_no_doubt() {
    let mut rng = SeededRandom::new(22);
    let mut tablet = Dev::first(&mut rng);
    let laptop = tablet.add(2, &mut rng);
    let mut phone = tablet.add(3, &mut rng);
    let mut friend = trust(&tablet);
    for n in 0..200u32 {
        let k = DeviceKeys::new(&mut rng);
        let mut one = phone.me.clone();
        one.forge(&phone.keys.sign, Word::Device(k.entry([9; 32], "x", 5)));
        if n % 3 == 0 {
            one.forge(&phone.keys.sign, Word::Off { off: vec![k.id()], stay: vec![], against: vec![] });
        }
        let c = one.cards().clone();
        if n % 40 < 38 {
            phone.me = one;
        }
        let _ = (friend.learn(&c, T), tablet.hear(&c, T));
    }
    tablet.off(&phone, &[]);
    friend.learn(&tablet.cards(), T + DAY).unwrap();
    for t in [&friend, &tablet.me.list] {
        assert_eq!((ids(t.card()), t.odd()), (set(&[&tablet, &laptop]), false), "{}", t.tell());
    }
    let _ = friend.learn(phone.me.cards(), T + 2 * DAY);
    assert_eq!((ids(friend.card()), friend.odd()), (set(&[&tablet, &laptop]), false));
}

/// Rule 6. An old phone, long off by the owner's word, had brought the laptop. The lost phone is off
/// too; within its 14 days it says (as itself) that the old phone is gone, and that is all: it
/// names nobody who is on the list. Alone that removal takes nobody off, because the lost phone's
/// own puppet has vouched for the laptop as well. With the owner's removals the laptop is off.
#[test]
fn t31_off_only_by_all_of_it_together() {
    let mut rng = SeededRandom::new(31);
    let mut tablet = Dev::first(&mut rng);
    let mut old = tablet.add(2, &mut rng);
    let laptop = old.add(3, &mut rng);
    tablet.hear(&old.cards(), T);
    let mut phone = tablet.add(4, &mut rng);
    tablet.off(&old, &[laptop.id()]);
    let mut friend = trust(&tablet);
    // The finder's puppet vouches for the laptop before anybody knows that the phone is lost.
    phone.hear(&tablet.cards(), T);
    let mut puppet = phone.add(5, &mut rng);
    let e = tablet.me.cards().steps.iter().find_map(|s| if let Word::Device(e) = s.word() { (e.device.id == laptop.id()).then(|| e.clone()) } else { None }).unwrap();
    puppet.me.forge(&puppet.keys.sign, Word::Device(e));
    phone.hear(&puppet.cards(), T);
    tablet.hear(&phone.cards(), T);
    friend.learn(&phone.cards(), T).unwrap();
    tablet.off(&phone, &[laptop.id()]);
    friend.learn(&tablet.cards(), T).unwrap();
    println!("before: friend {:?} odd {}, laptop on it {}", ids(friend.card()).len(), friend.odd(), ids(friend.card()).contains(&laptop.id()));
    assert!(ids(friend.card()).contains(&laptop.id()) && !friend.odd());
    phone.hear(&tablet.cards(), T);
    phone.me.forge(&phone.keys.sign, Word::Off { off: vec![old.id()], stay: vec![], against: vec![] });
    let h = friend.learn(&phone.cards(), T + DAY).unwrap();
    println!("after: {h:?}; laptop on it {}, odd {}", ids(friend.card()).contains(&laptop.id()), friend.odd());
    assert!(ids(friend.card()).contains(&laptop.id()) || friend.odd(), "off without a word");
}

/// The lost phone took the laptop off, and forty puppets of its own as well. Is the laptop still
/// among those the owner is asked about?
#[test]
fn t32_the_laptop_among_many_puppets() {
    let mut hidden = 0;
    for seed in 0..20 {
        let mut rng = SeededRandom::new(3200 + seed);
        let mut tablet = Dev::first(&mut rng);
        let laptop = tablet.add(3, &mut rng);
        let mut phone = tablet.add(2, &mut rng);
        let mut off = vec![laptop.id()];
        for i in 0..40 {
            let k = DeviceKeys::new(&mut rng);
            phone.me.forge(&phone.keys.sign, Word::Device(k.entry([9; 32], "Laptop", i)));
            off.push(k.id());
        }
        phone.me.forge(&phone.keys.sign, Word::Off { off, stay: vec![], against: vec![] });
        tablet.hear(&phone.cards(), T);
        let asked = tablet.me.brought(&phone.id(), &tablet.id());
        println!("{seed}: tablet lists {}, asked about {}, the laptop among them {}", tablet.ids().len(), asked.len(), asked.iter().any(|d| d.id == laptop.id()));
        hidden += !asked.iter().any(|d| d.id == laptop.id()) as usize;
    }
    assert_eq!(hidden, 0, "of 20");
}

/// A removal that came too late, because who made it was off: it counts once that one is on the
/// list after all.
#[test]
fn t27_late_only_as_long_as_they_are_off() {
    let mut rng = SeededRandom::new(27);
    let mut tablet = Dev::first(&mut rng);
    let old = tablet.add(2, &mut rng);
    let mut phone = tablet.add(3, &mut rng);
    let mut friend = trust(&tablet);
    let mut x = phone.add(4, &mut rng);
    let keep = [tablet.id(), phone.id()];
    x.off(&old, &keep);
    tablet.off(&phone, &[]);
    friend.learn(&tablet.cards(), T).unwrap();
    let later = T + 20 * DAY;
    assert_eq!(friend.learn(&x.cards(), later).unwrap(), Heard::Refused);
    assert_eq!(ids(friend.card()), set(&[&tablet, &old]));
    // The tablet never heard of it before, and puts it on the list itself.
    tablet.me.add(&tablet.keys.sign, x.keys.entry([4; 32], "Gerät", 6)).unwrap();
    friend.learn(&tablet.cards(), later).unwrap();
    assert_eq!(ids(friend.card()), set(&[&tablet, &old, &x]));
    friend.learn(&x.cards(), later).unwrap();
    assert_eq!((ids(friend.card()), friend.odd()), (set(&[&tablet, &x]), false));
}

/// A phone came by a vault key, and the finder's removal, which names nobody, ended that key. The
/// owner says that the phone is theirs: that holds on both, whoever is asked (seed 701944).
#[test]
fn t33_the_answer_holds_for_who_came_by_a_vault_key() {
    let mut rng = SeededRandom::new(33);
    let mut tablet = Dev::first(&mut rng);
    let mut lost = tablet.add(2, &mut rng);
    let k = Secret::new(&mut rng);
    tablet.me.add_key(&tablet.keys.sign, sign_public(&k)).unwrap();
    let keys = DeviceKeys::new(&mut rng);
    tablet.me.sign(&k, vec![Word::Device(keys.entry([3; 32], "Handy", 6))]).unwrap();
    let mut phone = Dev { me: Me::from(tablet.me.secret.clone(), tablet.cards()), keys };
    lost.me.forge(&lost.keys.sign, Word::Off { off: vec![], stay: vec![], against: vec![] });
    let phone_id = phone.id();
    for d in [&mut tablet, &mut phone] {
        d.hear(&lost.cards(), T);
        assert!(d.me.card().device(&phone_id).is_none());
    }
    let (mine, said) = ([tablet.id(), phone.id()], [tablet.cards(), phone.cards()]);
    for d in [&mut tablet, &mut phone] {
        d.me.settle(&d.keys.sign, &mine, &said).unwrap();
        assert_eq!(d.ids(), mine.iter().copied().collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>());
    }
    for _ in 0..2 {
        phone.hear(&tablet.cards(), T);
        tablet.hear(&phone.cards(), T);
    }
    for d in [&tablet, &phone] {
        assert_eq!((ids(d.me.card()), d.me.clash()), (set(&[&tablet, &phone]), vec![]));
    }
}
