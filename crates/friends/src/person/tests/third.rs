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
    let evil = Cards::meet(dec(&enc(&Cards { person: p, steps, now: None })).unwrap()).unwrap();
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
    let c = Cards::meet(dec(&enc(&Cards { person: p, steps, now: None })).unwrap()).unwrap();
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
        let bytes = enc(&Cards { person: p, steps, now: None });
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
    let one: Option<u64> = std::env::var("N0TE_STORM").ok().and_then(|s| s.parse().ok());
    for seed in one.map_or(0..500, |n| n..n + 1) {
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
                assert!(dec::<Trust>(&enc(&friend)).unwrap().read().is_ok(), "{seed}");
            }
        }
    }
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
