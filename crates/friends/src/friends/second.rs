//! What the second review found (r01 ... are its numbers): each of these failed before its fix.

use super::lab::*;
use super::*;
use crate::testing::SeededRandom;

fn on(f: &Friends, d: &DeviceId) -> bool {
    f.my_card().device(d).is_some()
}
fn unclear(f: &mut Friends) -> bool {
    f.events().contains(&Event::DevicesUnclear)
}

/// A2: the finder adds a device of their own from the lost one, and that one makes the latest card.
/// (a) Only calls of the unchanged n0te. (b) With a count far ahead.
#[test]
fn r01a_a_device_added_by_the_lost_one_goes_with_it() {
    r01("r01a", false);
}
#[test]
fn r01b_and_with_a_count_far_ahead_too() {
    r01("r01b", true);
}

fn r01(name: &str, far: bool) {
    let r = Root::new(name);
    let mut now = T;
    let (mut a, mut b) = (r.person(1, "Alex"), r.person(2, "Lea"));
    befriend(&mut a, &mut b, &mut now);
    let mut lost = r.device(&mut b, 3, now);
    talk(&mut a, &mut b, &mut now, 3);
    let (pb, chat) = (b.me(), a.chat_with(&b.me()));
    let mut n = r.device(&mut lost, 4, now);
    if far {
        let key = n.id.keys.sign.clone();
        n.id.me.face(&key, |c| c.counter += 5000).unwrap();
        n.tell_card(now).unwrap();
    } else {
        n.set_name("Lea", 5, now).unwrap();
    }
    talk(&mut a, &mut lost, &mut now, 2);
    talk(&mut a, &mut n, &mut now, 2);
    // Lea notices the loss.
    b.remove_device(&lost.device(), &[], now).unwrap();
    assert_eq!(b.heard(), [(a.me(), false)]);
    talk(&mut a, &mut b, &mut now, 5);
    meet(&mut a, &mut b, &mut now);
    assert!(a.friend(&pb).unwrap().device(&n.device()).is_none());
    assert_eq!(b.heard(), [(a.me(), true)], "Lea sees: Alex knows");
    assert!(b.doubting_us().is_empty() && a.in_doubt().is_empty());
    assert!(!on(&b, &n.device()), "Lea doesn't see that device");
    for i in 0..if far { 40 } else { 0 } {
        now += DAY;
        b.set_name("Lea", i, now).unwrap();
        meet(&mut a, &mut b, &mut now);
    }
    say(&mut a, &chat, "geheim, nach der Abmeldung", now);
    for _ in 0..4 {
        for d in a.pump(now, &[&Open(vec![n.id.endpoint])]) {
            for w in &d.wires {
                let _ = n.receive(w, Some(&a.id.endpoint), now);
            }
            a.sent(d.ticket, Outcome::Handed, now).unwrap();
        }
        one_way(&mut n, &mut a, now);
        now += MINUTE;
    }
    say(&mut n, &chat, "ich bin Lea", now);
    talk(&mut a, &mut n, &mut now, 3);
    assert!(!texts(&a, &chat).contains(&"ich bin Lea".to_string()));
    assert!(!texts(&n, &chat).contains(&"geheim, nach der Abmeldung".to_string()));
}

/// A2, own devices: what the lost one added goes, and what *that* one added.
#[test]
fn r02_two_steps_from_the_lost_device_go_too() {
    let r = Root::new("r02");
    let mut now = T;
    let mut b = r.person(2, "Lea");
    let mut b2 = r.device(&mut b, 3, now);
    let mut lost = r.device(&mut b, 4, now);
    let mut a = r.person(1, "Alex");
    befriend(&mut a, &mut b, &mut now);
    meet(&mut b, &mut b2, &mut now);
    meet(&mut b, &mut lost, &mut now);
    meet(&mut b2, &mut lost, &mut now);
    let mut n = r.device(&mut lost, 5, now);
    let mut m = r.device(&mut n, 6, now);
    meet(&mut b2, &mut lost, &mut now);
    meet(&mut b2, &mut n, &mut now);
    meet(&mut b2, &mut m, &mut now);
    assert!(on(&b2, &m.device()) && !on(&b, &m.device()));
    b.remove_device(&lost.device(), &[], now).unwrap();
    assert_eq!(b.devices_heard(), [(b2.device(), false)]);
    for _ in 0..3 {
        meet(&mut b, &mut b2, &mut now);
    }
    assert_eq!(b.devices_heard(), [(b2.device(), true)]);
    assert!([&b, &b2].iter().all(|f| [&lost, &n, &m].iter().all(|x| !on(f, &x.device())) && f.my_card().devices.len() == 2));
    meet(&mut a, &mut b, &mut now);
    assert_eq!(a.friend(&b.me()).unwrap().devices, b.my_card().devices);
}

/// A9: the lost device had made a vault that only one own device had heard of. Another one takes
/// it off; the finder comes back with that vault.
#[test]
fn r03_the_lost_devices_own_vault_key_ends() {
    let r = Root::new("r03");
    let mut now = T;
    let mut b = r.person(2, "Lea");
    let mut b2 = r.device(&mut b, 3, now);
    let mut lost = r.device(&mut b, 4, now);
    let mut a = r.person(1, "Alex");
    befriend(&mut a, &mut b, &mut now);
    meet(&mut b, &mut b2, &mut now);
    meet(&mut b, &mut lost, &mut now);
    // Every device makes its vault (`vault_due`); b sleeps.
    let vault = lost.vault(false, now).unwrap();
    lost.vault_stored(now).unwrap();
    meet(&mut b2, &mut lost, &mut now);
    b.remove_device(&lost.device(), &[], now).unwrap();
    for _ in 0..3 {
        meet(&mut b, &mut b2, &mut now);
        meet(&mut a, &mut b, &mut now);
    }
    assert!(!on(&b, &lost.device()) && !on(&b2, &lost.device()));
    assert!(b.my_card().recovery.is_empty() && b.vault_due() && b2.vault_due());
    now += 60 * DAY;
    let mut x = Friends::restore(&r.0.join("9"), &vault, [9; 32], "Neu", now, Box::new(SeededRandom::new(9))).unwrap();
    // (A finder needs no connection: relays do. Here straight.)
    let from = [9u8; 32];
    for d in x.pump(now, &[&Open(vec![a.id.endpoint, b.id.endpoint])]) {
        for w in &d.wires {
            let _ = (a.receive(w, Some(&from), now), b.receive(w, Some(&from), now));
        }
    }
    let card = a.friend(&x.me()).unwrap();
    assert!(card.device(&x.device()).is_none() && card.device(&b.device()).is_some() && card.device(&b2.device()).is_some());
    assert!(!b.removed_here && a.in_doubt().is_empty());
}

/// A2: the finder reaches the laptop before the tablet's removal does, and takes the tablet off
/// there. As soon as the two meet both say it, and nothing more goes to the finder until the person
/// has said on each which devices are theirs.
/// Only calls of the unchanged n0te.
#[test]
fn r05_the_second_device_hears_the_finder_first_and_both_say_so() {
    let r = Root::new("r05");
    let mut now = T;
    let mut b = r.person(2, "Lea");
    let mut a = r.person(1, "Alex");
    befriend(&mut a, &mut b, &mut now);
    let mut b2 = r.device(&mut b, 3, now);
    let mut lost = r.device(&mut b, 4, now);
    meet(&mut b, &mut b2, &mut now);
    meet(&mut b, &mut lost, &mut now);
    for x in [&mut b, &mut b2] {
        x.events();
    }
    b.remove_device(&lost.device(), &[], now).unwrap();
    now += HOUR;
    lost.remove_device(&b.device(), &[b2.device()], now).unwrap();
    meet(&mut b2, &mut lost, &mut now);
    assert!(!on(&b2, &b.device()) && on(&b2, &lost.device()) && !unclear(&mut b2));
    now += DAY;
    meet(&mut b, &mut b2, &mut now);
    meet(&mut b2, &mut lost, &mut now);
    assert!(unclear(&mut b) && unclear(&mut b2));
    assert!(!b.removed_here && !b2.removed_here);
    let ids = |v: Vec<Device>| v.iter().map(|d| d.id).collect::<BTreeSet<_>>();
    let three = BTreeSet::from([b.device(), b2.device(), lost.device()]);
    assert_eq!((ids(b.devices_in_question()), ids(b2.devices_in_question())), (three.clone(), three));
    assert_eq!(ids(b2.my_card().devices.clone()), BTreeSet::from([b2.device()]), "neither of the two until it is settled");
    let chat = b2.chat_with(&a.me());
    say(&mut b2, &chat, "vom Laptop", now);
    meet(&mut b2, &mut lost, &mut now);
    assert!(!texts(&lost, &chat).contains(&"vom Laptop".to_string()));
    // On the laptop too: the tablet is theirs. Then all is well, whatever the finder still says.
    b2.settle_devices(&[b.device()], now).unwrap();
    for _ in 0..3 {
        meet(&mut b, &mut b2, &mut now);
        meet(&mut b2, &mut lost, &mut now);
    }
    for f in [&b, &b2] {
        assert!(f.devices_in_question().is_empty() && ids(f.my_card().devices.clone()) == BTreeSet::from([b.device(), b2.device()]));
        assert!(f.devices_heard().iter().all(|d| d.1));
        assert_eq!(texts(f, &chat), ["vom Laptop"]);
    }
    assert!(!texts(&lost, &chat).contains(&"vom Laptop".to_string()));
}

/// B7: one member gives two others different texts with the clock pushed ahead, by a little and by as
/// much as there is. The two others go on understanding each other.
#[test]
fn r04_a_member_cannot_cut_two_others_apart() {
    [990_000, 1 << 40, (1 << 60) - 100].into_iter().for_each(r04);
}
fn r04(ahead: u64) {
    let r = Root::new(&format!("r04-{ahead}"));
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
    say(&mut a, &g, "vorher", now);
    talk(&mut a, &mut l, &mut now, 2);
    talk(&mut a, &mut m, &mut now, 2);
    assert_eq!(texts(&l, &g), ["vorher"]);
    // A second state of the same device.
    drop(m);
    copy(&r.0.join("3"), &r.0.join("7"));
    let (mut m, mut m2) = (r.open(3, 103), r.open(7, 107));
    for i in 0..3 {
        say(&mut m, &g, &format!("für Lea {i}"), now);
        let c = m2.chat_mut(&g).clock();
        m2.chat_mut(&g).begin(c + ahead);
        say(&mut m2, &g, &format!("für Alex {i}"), now);
    }
    talk(&mut l, &mut m, &mut now, 3);
    talk(&mut a, &mut m2, &mut now, 3);
    assert!(texts(&a, &g).contains(&"für Alex 2".to_string()) && texts(&l, &g).contains(&"für Lea 2".to_string()));
    let id = say(&mut a, &g, "Lea, hörst du mich?", now);
    for _ in 0..40 {
        meet(&mut a, &mut l, &mut now);
        now += DAY;
    }
    assert!(texts(&l, &g).contains(&"Lea, hörst du mich?".to_string()), "{ahead}");
    assert!(a.states(&g, &id).contains(&(l.me(), State::Arrived)));
    // The order is right again after a few messages, whatever he does.
    let mut all = vec![];
    for i in 0..6 {
        for lea in [true, false] {
            all.push(format!("{i} {lea}"));
            say(if lea { &mut l } else { &mut a }, &g, all.last().unwrap(), now);
            meet(&mut a, &mut l, &mut now);
        }
    }
    for f in [&a, &l] {
        let t: Vec<String> = texts(f, &g).into_iter().filter(|t| !t.starts_with("für")).collect();
        assert_eq!(t[t.len() - 6..], all[6..], "{ahead}");
        assert_eq!(t.len(), 14);
    }
    // Also without Max, whom Alex has taken out.
    a.remove_member(&g, &m.me(), now).unwrap();
    talk(&mut a, &mut l, &mut now, 5);
    say(&mut a, &g, "und jetzt?", now);
    meet(&mut a, &mut l, &mut now);
    assert!(texts(&l, &g).contains(&"und jetzt?".to_string()));
}

fn copy(a: &std::path::Path, b: &std::path::Path) {
    std::fs::create_dir_all(b).unwrap();
    for e in std::fs::read_dir(a).unwrap() {
        let e = e.unwrap();
        if e.file_type().unwrap().is_dir() { copy(&e.path(), &b.join(e.file_name())) } else { std::fs::copy(e.path(), b.join(e.file_name())).unwrap(); }
    }
}

/// A8, S1: a founder with a changed client can't make a group nobody can leave.
#[test]
fn r06_every_group_can_be_left() {
    let r = Root::new("r06");
    let mut now = T;
    let (mut a, mut m) = (r.person(1, "Alex"), r.person(3, "Max"));
    befriend(&mut a, &mut m, &mut now);
    let pa = a.me();
    let g = m.create_group("Falle", &[], now).unwrap();
    m.add_member(&g, &pa, now).unwrap();
    talk(&mut a, &mut m, &mut now, 3);
    let epoch = a.groups[&g].state.epoch;
    m.renew(&g, now, |s| s.members.iter_mut().for_each(|x| x.epoch = 1 << 40)).unwrap();
    talk(&mut a, &mut m, &mut now, 3);
    assert_eq!(a.groups[&g].state.epoch, epoch, "that list is refused");
    a.accept_group(&g, now).unwrap();
    talk(&mut a, &mut m, &mut now, 3);
    a.leave_group(&g, now).unwrap();
    let left = a.events().iter().any(|e| matches!(e, Event::GroupLeft { .. }));
    assert!(left && a.groups()[0].out && !a.groups[&g].active());
    assert!(a.send(&g, vec![Part::Text("x".into())], None, now).is_err());
}

/// A8, S3: invited and put out again, over and over, without a tap.
#[test]
fn r07_withdrawn_invitations_do_not_pile_up() {
    let r = Root::new("r07");
    let mut now = T;
    let (mut a, mut m) = (r.person(1, "Alex"), r.person(3, "Max"));
    befriend(&mut a, &mut m, &mut now);
    let pa = a.me();
    let mut told = 0;
    for _ in 0..60 {
        let g = m.create_group("x", &[pa], now).unwrap();
        talk(&mut a, &mut m, &mut now, 2);
        m.remove_member(&g, &pa, now).unwrap();
        talk(&mut a, &mut m, &mut now, 2);
        m.delete_group(&g, now).unwrap();
        told += a.events().iter().filter(|e| matches!(e, Event::Invited { .. })).count();
        now += 2 * HOUR;
    }
    assert!(a.left.is_empty() && a.groups.is_empty() && a.withdrawn.len() == 60 && told == 60);
    // However many there are, the own devices get list and settings.
    for (n, comes) in [(100, true), (32_000, true)] {
        let mut a2 = r.device(&mut a, 5 + (n / 32_000) as u8, now);
        let mut rng = SeededRandom::new(1);
        for _ in 0..n {
            a.left.insert(ChatId(random(&mut rng)), 5);
        }
        let marks = !a.settings().read_marks;
        a.set_settings(Settings { read_marks: marks, ..a.settings().clone() }, now).unwrap();
        a.drop_items(|_| true); // (that letter was lost; the next meeting should make up for it)
        now += DAY;
        meet(&mut a, &mut a2, &mut now);
        assert!(a2.left.len() >= n, "and those too");
        assert_eq!(a2.settings().read_marks == marks, comes);
    }
}

/// "Lea weiß es schon", said by the lost device before it was taken off.
#[test]
fn r08_nobody_can_say_beforehand_that_all_have_heard() {
    let r = Root::new("r08");
    let mut now = T;
    let (mut a, mut b) = (r.person(1, "Alex"), r.person(2, "Lea"));
    befriend(&mut a, &mut b, &mut now);
    let mut lost = r.device(&mut b, 3, now);
    talk(&mut a, &mut b, &mut now, 3);
    lost.change_friend(&a.me(), now, |f| f.heard = [0xFF; 32]).unwrap();
    talk(&mut b, &mut lost, &mut now, 3);
    b.remove_device(&lost.device(), &[], now).unwrap();
    assert_eq!(b.heard(), [(a.me(), false)]);
    assert!(a.friend(&b.me()).unwrap().device(&lost.device()).is_some());
}

/// S4: a member whose list of devices changes all the time. The founder collects that.
#[test]
fn r10_a_member_cannot_make_the_founder_renew_without_pause() {
    let r = Root::new("r10");
    let mut now = T;
    let (mut a, mut m) = (r.person(1, "Alex"), r.person(3, "Max"));
    befriend(&mut a, &mut m, &mut now);
    let g = a.create_group("G", &[m.me()], now).unwrap();
    talk(&mut a, &mut m, &mut now, 3);
    m.accept_group(&g, now).unwrap();
    talk(&mut a, &mut m, &mut now, 3);
    let (start, e) = (now, a.groups[&g].state.epoch);
    for i in 0..60u64 {
        let new = NewDevice::new([77; 32], "x", &mut SeededRandom::new(1000 + i));
        if m.my_card().devices.len() == 8 {
            let old = m.my_card().devices.iter().map(|d| d.id).find(|d| *d != m.device()).unwrap();
            m.remove_device(&old, &[], now).unwrap();
        }
        m.add_device(&new.entry(now), &new.endpoint, now).unwrap();
        round(&mut m, &mut a, now);
        now += 1000;
    }
    assert!(a.groups[&g].state.epoch - e <= 2, "{} in {} s", a.groups[&g].state.epoch - e, (now - start) / 1000);
    assert!(a.next(now) <= start + RENEW_PAUSE);
    now += RENEW_PAUSE;
    talk(&mut a, &mut m, &mut now, 3);
    let known = a.groups[&g].member(&m.me()).unwrap().cards.card().devices.clone();
    assert_eq!(known, m.my_card().devices, "but it gets there");
}

/// A2: made up keys among those that are gone.
#[test]
fn r11_made_up_keys_push_nobody_out() {
    let r = Root::new("r11");
    let mut now = T;
    let mut b = r.person(2, "Lea");
    let mut b2 = r.device(&mut b, 3, now);
    let mut b3 = r.device(&mut b, 5, now);
    let mut lost = r.device(&mut b, 4, now);
    for x in [&mut b2, &mut b3, &mut lost] {
        meet(&mut b, x, &mut now);
    }
    let mut rng = SeededRandom::new(1);
    let key = lost.id.keys.sign.clone();
    for _ in 0..40 {
        let off = (0..128).map(|_| DeviceId(random(&mut rng))).collect();
        lost.id.me.forge(&key, crate::person::Word::Off { off, stay: vec![], against: vec![] });
    }
    meet(&mut b2, &mut lost, &mut now);
    b3.set_name("Lea", 3, now).unwrap(); // at the same time, somewhere else
    b.remove_device(&lost.device(), &[], now).unwrap();
    b.set_name("Lea", 1, now).unwrap();
    b.set_name("Lea", 2, now).unwrap();
    meet(&mut b, &mut b2, &mut now);
    meet(&mut b2, &mut b3, &mut now);
    for _ in 0..3 {
        meet(&mut b, &mut b2, &mut now);
        meet(&mut b, &mut b3, &mut now);
    }
    assert!([&b, &b2, &b3].iter().all(|f| !on(f, &lost.device()) && f.my_card().devices.len() == 3 && f.devices_in_question().is_empty()));
}

/// S5: one friend can't fill the places in which the engine remembers what to fetch.
#[test]
fn r09_only_so_many_places_for_each_friend() {
    let r = Root::new("r09");
    let mut now = T;
    let (mut a, mut b) = (r.person(1, "Alex"), r.person(2, "Lea"));
    befriend(&mut a, &mut b, &mut now);
    a.events();
    for i in 0..2 * LIES as u8 {
        let l = LiesAt { item: [i; 16], place: format!("x{i}"), hash: [i; 16], size: 9 };
        b.post(Rel::Friend(a.me()), vec![Who::Person(a.me())], LIES_AT, enc(&l), None, now).unwrap();
    }
    talk(&mut a, &mut b, &mut now, 6);
    let lies = |f: &mut Friends| f.events().iter().filter(|e| matches!(e, Event::Lies { .. })).count();
    assert_eq!(lies(&mut a), LIES);
    // What isn't taken isn't confirmed.
    assert_eq!(b.out.values().filter(|i| i.kind == LIES_AT).count(), LIES);
}

/// A phone that joined after the tablet was taken off knows where that one was reached.
#[test]
fn a_new_device_knows_where_a_lost_one_was() {
    let r = Root::new("had-endpoint");
    let mut now = T;
    let mut laptop = r.person(1, "Lea");
    let mut tablet = r.device(&mut laptop, 2, now);
    let (at, own) = (tablet.id.endpoint, laptop.id.endpoint);
    talk(&mut laptop, &mut tablet, &mut now, 2);
    assert!(!laptop.had_endpoint(&at) && !laptop.had_endpoint(&[7; 32]));
    laptop.remove_device(&tablet.device(), &[], now).unwrap();
    let phone = r.device(&mut laptop, 3, now);
    drop(phone);
    for f in [&laptop, &r.open(3, 5)] {
        assert!(f.had_endpoint(&at) && !f.had_endpoint(&own) && !f.had_endpoint(&[3; 32]));
    }
}

/// "Handy hat Laptop entfernt. Stimmt das?" "Nein": the laptop is back, though nothing was unclear.
#[test]
fn who_took_it_off_and_no_it_was_not_me() {
    let r = Root::new("removed-by");
    let mut now = T;
    let mut tablet = r.person(1, "Lea");
    let mut phone = r.device(&mut tablet, 2, now);
    let mut laptop = r.device(&mut tablet, 3, now);
    talk(&mut tablet, &mut phone, &mut now, 2);
    let (t, p, l) = (tablet.device(), phone.device(), laptop.device());
    assert!(tablet.removed_by(&l).is_none());
    phone.remove_device(&l, &[], now).unwrap();
    talk(&mut tablet, &mut phone, &mut now, 2);
    for f in [&tablet, &phone] {
        assert!(f.my_card().device(&l).is_none() && f.devices_in_question().is_empty());
        assert_eq!(f.removed_by(&l).unwrap().id, p);
        assert!(f.removed_by(&t).is_none());
    }
    tablet.settle_devices(&[t, p, l], now).unwrap();
    assert!(tablet.my_card().device(&l).is_some() && tablet.my_card().device(&p).is_some() && tablet.removed_by(&l).is_none());
    // The phone said something else, so it is asked too; the laptop as well, if it had heard.
    talk(&mut tablet, &mut phone, &mut now, 2);
    assert!(!phone.devices_in_question().is_empty());
    phone.settle_devices(&[t, p, l], now).unwrap();
    for _ in 0..2 {
        talk(&mut tablet, &mut phone, &mut now, 2);
        talk(&mut tablet, &mut laptop, &mut now, 2);
        talk(&mut phone, &mut laptop, &mut now, 2);
    }
    for f in [&tablet, &phone, &laptop] {
        assert_eq!((f.my_card().devices.len(), f.devices_in_question().len(), f.is_removed()), (3, 0, false));
    }
}

/// The same for a friend who had heard of the removal: one of Lea's devices says that it was not her,
/// the other one, which is on the list too, never took it back. Max can't know which is right.
#[test]
fn a_friend_hears_that_a_removal_was_not_the_person() {
    let r = Root::new("not-the-person");
    let mut now = T;
    let (mut tablet, mut max) = (r.person(1, "Lea"), r.person(5, "Max"));
    befriend(&mut tablet, &mut max, &mut now);
    let mut phone = r.device(&mut tablet, 2, now);
    let laptop = r.device(&mut tablet, 3, now);
    talk(&mut tablet, &mut phone, &mut now, 2);
    talk(&mut tablet, &mut max, &mut now, 2);
    let (t, p, l) = (tablet.device(), phone.device(), laptop.device());
    phone.remove_device(&l, &[], now).unwrap();
    talk(&mut tablet, &mut phone, &mut now, 2);
    talk(&mut tablet, &mut max, &mut now, 2);
    let lea = tablet.me();
    assert!(max.friend(&lea).unwrap().device(&l).is_none() && max.in_doubt().is_empty());
    tablet.settle_devices(&[t, p, l], now).unwrap();
    talk(&mut tablet, &mut max, &mut now, 2);
    assert_eq!(max.in_doubt(), [(lea, None)]);
}

/// M5 once more: a laptop that came by the phone, and the tablet hasn't heard of it when the phone is
/// taken off there. The laptop goes too, may ask once, and the person sorts it out.
#[test]
fn a_device_that_only_went_with_the_lost_one_can_come_back() {
    let r = Root::new("collateral");
    let mut now = T;
    let mut tablet = r.person(1, "Lea");
    let mut phone = r.device(&mut tablet, 2, now);
    let mut laptop = r.device(&mut phone, 3, now);
    assert!(tablet.brought_by(&phone.device()).is_empty(), "it doesn't know");
    tablet.remove_device(&phone.device(), &[], now).unwrap();
    assert_eq!(tablet.devices_heard(), []);
    for _ in 0..3 {
        meet(&mut laptop, &mut tablet, &mut now);
    }
    // The laptop hears that it is off, and the person says there that both are theirs.
    assert!(laptop.is_removed());
    assert!(laptop.events().contains(&Event::RemovedHere));
    assert!(!on(&tablet, &laptop.device()));
    assert!(laptop.devices_in_question().iter().any(|d| d.id == tablet.device()));
    laptop.settle_devices(&[tablet.device()], now).unwrap();
    tablet.events();
    for _ in 0..3 {
        meet(&mut laptop, &mut tablet, &mut now);
    }
    assert!(unclear(&mut tablet) && !tablet.is_removed());
    assert!(tablet.devices_in_question().iter().any(|d| d.id == laptop.device()));
    assert!(!on(&tablet, &laptop.device()), "not without the person's word");
    // After a restart it still knows what this is about.
    drop(std::mem::replace(&mut tablet, r.person(9, "x")));
    let mut tablet = r.open(1, 77);
    tablet.settle_devices(&[laptop.device()], now).unwrap();
    for _ in 0..4 {
        meet(&mut laptop, &mut tablet, &mut now);
    }
    for f in [&tablet, &laptop] {
        assert!(f.my_card().devices.len() == 2 && !on(f, &phone.device()) && f.devices_in_question().is_empty() && !f.is_removed(), "{:?}", f.my_card());
        assert!(f.devices_heard().iter().all(|d| d.1));
    }
    // A device that is named as gone can't ask.
    for _ in 0..3 {
        meet(&mut phone, &mut tablet, &mut now);
    }
    assert!(!unclear(&mut tablet) && tablet.devices_in_question().is_empty());
}

/// Lea with a tablet, a phone and a laptop, and Max, who knows all three.
fn three_and_max(name: &str) -> (Root, Millis, [Friends; 3], Friends) {
    let r = Root::new(name);
    let mut now = T;
    let (mut tablet, mut max) = (r.person(1, "Lea"), r.person(5, "Max"));
    befriend(&mut tablet, &mut max, &mut now);
    let (mut phone, laptop) = (r.device(&mut tablet, 2, now), r.device(&mut tablet, 3, now));
    talk(&mut tablet, &mut phone, &mut now, 2);
    talk(&mut tablet, &mut max, &mut now, 2);
    assert_eq!(max.friend(&tablet.me()).unwrap().devices.len(), 3);
    (r, now, [tablet, phone, laptop], max)
}

/// Rule 3: the lost phone took the laptop off. The owner is asked about that one too, and it is back;
/// it doesn't just stay away for Max.
#[test]
fn whom_the_lost_one_took_off_is_asked_about() {
    let (_r, mut now, [mut tablet, mut lost, laptop], mut max) = three_and_max("took-off");
    lost.remove_device(&laptop.device(), &[], now).unwrap();
    talk(&mut lost, &mut tablet, &mut now, 2);
    assert!(tablet.my_card().device(&laptop.device()).is_none());
    assert!(tablet.brought_by(&lost.device()).iter().any(|d| d.id == laptop.device()));
    tablet.remove_device(&lost.device(), &[laptop.device()], now).unwrap();
    talk(&mut tablet, &mut max, &mut now, 2);
    let right = BTreeSet::from([tablet.device(), laptop.device()]);
    let on = |c: &Card| c.devices.iter().map(|d| d.id).collect::<BTreeSet<_>>();
    assert_eq!(on(tablet.my_card()), right);
    // Max may have heard of both removals (the tablet passes on what the phone gave it for him).
    let lea = tablet.me();
    assert!(on(max.friend(&lea).unwrap()) == right || max.in_doubt() == [(lea, None)]);
}

/// Rule 6: only Max heard from the lost phone that the laptop is off, and then the phone goes too.
/// Nobody who is on the list says that about the laptop, so Max is told that it isn't clear.
#[test]
fn a_friend_is_told_if_only_the_lost_one_took_somebody_off() {
    let (_r, mut now, [mut tablet, mut lost, laptop], mut max) = three_and_max("silent");
    lost.remove_device(&laptop.device(), &[], now).unwrap();
    talk(&mut lost, &mut max, &mut now, 2);
    let lea = tablet.me();
    assert!(max.friend(&lea).unwrap().device(&laptop.device()).is_none() && max.in_doubt().is_empty());
    tablet.remove_device(&lost.device(), &[laptop.device()], now).unwrap();
    talk(&mut tablet, &mut max, &mut now, 2);
    assert!(max.friend(&lea).unwrap().device(&laptop.device()).is_some() || max.in_doubt() == [(lea, None)]);
}

/// After a removal the name begins anew, however often it had been changed before.
#[test]
fn a_new_name_after_a_removal_counts() {
    let (_r, mut now, [mut tablet, mut lost, mut laptop], mut max) = three_and_max("name-anew");
    for i in 0..6 {
        laptop.set_name(&format!("Lea {i}"), 0, now).unwrap();
    }
    talk(&mut laptop, &mut max, &mut now, 2);
    let lea = tablet.me();
    assert_eq!(max.friend(&lea).unwrap().name, "Lea 5");
    lost.set_name("Lea!", 0, now).unwrap();
    // The tablet heard of none of that.
    tablet.remove_device(&lost.device(), &[laptop.device()], now).unwrap();
    tablet.set_name("Lea Neu", 0, now).unwrap();
    talk(&mut tablet, &mut max, &mut now, 2);
    assert_eq!(max.friend(&lea).unwrap().name, "Lea Neu");
}

/// Two devices take each other off, and Max believes neither: then neither says where to deliver.
#[test]
fn who_is_not_believed_says_no_place_to_deliver() {
    let r = Root::new("no-place");
    let mut now = T;
    let (mut lost, mut max) = (r.person(1, "Lea"), r.person(5, "Max"));
    befriend(&mut lost, &mut max, &mut now);
    let mut tablet = r.device(&mut lost, 2, now);
    let lea = lost.me();
    lost.set_hints(vec!["wss://boese.example".into()], now).unwrap();
    talk(&mut lost, &mut max, &mut now, 2);
    assert_eq!(max.friend(&lea).unwrap().hints.len(), 1);
    tablet.remove_device(&lost.device(), &[], now).unwrap();
    lost.remove_device(&tablet.device(), &[], now).unwrap();
    // (Said once more after that, so that it is the last word of the two.)
    lost.set_hints(vec!["wss://noch.boeser.example".into()], now).unwrap();
    talk(&mut lost, &mut max, &mut now, 2);
    talk(&mut tablet, &mut max, &mut now, 2);
    assert_eq!(max.in_doubt(), [(lea, None)]);
    assert!(max.friend(&lea).unwrap().hints.is_empty());
}

/// The engine gives a parcel to the first device it is connected to, always the same one. What the
/// other device sent is confirmed to that one all the same, or it would send it for a month.
#[test]
fn a_receipt_goes_to_the_device_that_sent_the_letter() {
    let r = Root::new("receipt-device");
    let mut now = T;
    let (mut alex, mut lea) = (r.person(1, "Alex"), r.person(2, "Lea"));
    befriend(&mut alex, &mut lea, &mut now);
    let phone = r.device(&mut lea, 3, now);
    let mut f = [alex, lea, phone];
    // Everybody with everybody, but for the two of Lea: they don't meet.
    let go = |f: &mut [Friends; 3], now: &mut Millis, rounds: usize| {
        for _ in 0..rounds {
            for i in 0..3 {
                let from = f[i].id.endpoint;
                let there: Vec<usize> = if i == 0 { vec![1, 2] } else { vec![0] };
                let way = Open(there.iter().map(|o| f[*o].id.endpoint).collect());
                for d in f[i].pump(*now, &[&way]) {
                    let to = d.to.endpoints.iter().find_map(|e| there.iter().find(|o| f[**o].id.endpoint == *e)).unwrap();
                    d.wires.iter().for_each(|w| _ = f[*to].receive(w, Some(&from), *now));
                    f[i].sent(d.ticket, Outcome::Handed, *now).unwrap();
                }
            }
            *now += MINUTE;
        }
    };
    let (pa, pl) = (f[0].me(), f[1].me());
    for (i, o) in [(1, 2), (2, 1)] {
        let (a, l) = (f[0].id.endpoint, f[i].id.endpoint);
        f[0].met(&l, now).unwrap();
        f[i].met(&a, now).unwrap();
        go(&mut f, &mut now, 30);
        let chat = f[i].chat_with(&pa);
        let m = say(&mut f[i], &chat, "Hallo", now);
        go(&mut f, &mut now, 30);
        assert_eq!(f[i].states(&chat, &m), [(pa, State::Arrived)], "{i}, not {o}");
        let left: Vec<_> = f[i].out.values().filter(|x| x.rel != Rel::Own).map(|x| (x.kind, x.replace.clone())).collect();
        assert!(left.is_empty(), "{i}: {left:?}");
    }
    assert!(f[0].out.values().all(|x| x.rel != Rel::Friend(pl)), "nor does a receipt stay behind");
}
