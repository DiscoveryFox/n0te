//! What the review of round one found, over the public API: each of these failed before its fix.
//! (The letters and numbers are the review's: A2, p03 ... More of them, with a changed client, are
//! in `src/friends/review.rs`.)

mod common;
use common::*;
use n0te_friends::*;

/// Hands bytes to a device as a relay or an outsider would.
fn replay(w: &mut World, d: usize, wires: &[Vec<u8>]) {
    let t = w.time(d);
    for x in wires {
        let _ = w.devs[d].f.receive(x, None, t);
    }
}
fn heard(w: &World, d: usize, f: impl Fn(&Event) -> bool) -> bool {
    w.devs[d].events.iter().any(f)
}
/// The two meet, compare the four words and confirm.
fn words(w: &mut World, a: usize, b: usize) {
    w.links.clear();
    w.befriend(a, b);
}
/// Back from the vault on a new device.
fn restore(w: &mut World, vault: &[u8]) -> usize {
    let (dir, e, rng) = w.dir();
    let f = Friends::restore(&dir, vault, e, "Neu", w.now, rng).unwrap();
    w.put(f, dir, e)
}
fn has(w: &World, at: usize, who: usize, device: DeviceId) -> bool {
    w.devs[at].f.friend(&w.id(who)).unwrap().devices.iter().any(|d| d.id == device)
}

/// A2, A10: a vault from before the removal, and a tablet that turns up again.
#[test]
fn p02_an_older_vault_does_not_put_a_removed_device_back() {
    let mut w = World::new("p02");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    let lost = w.device(b, "Handy");
    let chat = w.chat(a, b);
    w.link(a, b);
    let vault = w.devs[b].f.vault(false, w.now).unwrap();
    w.run(3);
    let gone = w.devs[lost].f.my_device();
    w.links.clear();
    w.devs[b].online = false;
    // Lost together with the tablet: nobody could say so before.
    let n = restore(&mut w, &vault);
    w.link(n, a);
    w.run(5);
    assert!(!has(&w, a, b, gone) && w.devs[a].f.friend(&w.id(b)).unwrap().devices.len() == 1);
    w.link(a, lost);
    w.say(a, &chat, "geheim");
    w.run(5);
    assert!(w.texts(lost, &chat).is_empty() && w.texts(n, &chat) == ["geheim"]);
    // The vault that is made now has another key: the finder knew the old one.
    assert!(w.devs[n].f.vault_due());
    let next = w.devs[n].f.vault(false, w.now).unwrap();
    assert_eq!(w.devs[n].f.my_card().recovery.len(), 2, "the old one goes when the new vault is safe");
    w.devs[n].f.vault_stored(w.now).unwrap();
    assert_eq!(w.devs[n].f.my_card().recovery.len(), 1);
    w.run(3);
    w.devs[n].online = false;
    let old = restore(&mut w, &vault);
    w.link(old, a);
    w.run(3);
    assert!(!has(&w, a, b, w.devs[old].f.my_device()), "the old vault is worth nothing");
    let last = restore(&mut w, &next);
    w.link(last, a);
    w.run(3);
    assert!(has(&w, a, b, w.devs[last].f.my_device()));
}

/// A10: back from the vault although the tablet is still there. It hears that it is off.
#[test]
fn p23_a_device_that_was_given_up_too_early_hears_of_it() {
    let mut w = World::new("p23");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    let vault = w.devs[b].f.vault(false, w.now).unwrap();
    w.link(a, b);
    w.run(3);
    w.links.clear();
    let n = restore(&mut w, &vault);
    w.relay();
    w.run(5);
    assert!(heard(&w, b, |e| *e == Event::RemovedHere));
    assert!(w.devs[b].f.set_name("x", 0, w.now).is_err(), "nothing that nobody would hear");
    assert!(has(&w, a, b, w.devs[n].f.my_device()) && !has(&w, a, b, w.devs[b].f.my_device()));
}

/// A2: through an own device that hadn't heard yet. Unmodified app.
#[test]
fn p03_a_removed_device_never_comes_back_through_a_third_own_device() {
    for first in [true, false] {
        let mut w = World::new("p03");
        let (a, b) = (w.person("Alex"), w.person("Lea"));
        w.befriend(a, b);
        let lost = w.device(b, "Handy");
        let pc = w.device(b, "PC");
        w.link(b, lost);
        w.link(b, a);
        w.run(4);
        let gone = w.devs[lost].f.my_device();
        w.links.clear();
        w.devs[pc].online = false;
        w.devs[b].f.remove_device(&gone, &[], w.now).unwrap();
        w.link(a, b);
        w.run(4);
        assert!(!has(&w, a, b, gone));
        w.links.clear();
        // So many changes that the common card falls out of the chain.
        for i in 0..30 {
            w.devs[lost].f.set_name(&format!("Lea{}", " ".repeat(i % 2)), i as u32, w.now).unwrap();
        }
        w.devs[pc].online = true;
        w.link(lost, pc);
        w.run(3);
        w.links.clear();
        if first {
            w.link(pc, b);
        } else {
            w.link(pc, a);
        }
        w.run(3);
        w.link(pc, b);
        w.run(3);
        let on = |w: &World, d: usize| w.devs[d].f.my_card().devices.iter().map(|d| d.id).collect::<Vec<_>>();
        let both = [w.devs[b].f.my_device(), w.devs[pc].f.my_device()];
        assert_eq!((on(&w, b), on(&w, pc)), (both.to_vec(), both.to_vec()));
        w.links.clear();
        w.devs[b].f.set_name("Lea", 5, w.now).unwrap();
        w.link(a, b);
        w.run(4);
        assert!(!has(&w, a, b, gone) && has(&w, a, b, both[0]) && has(&w, a, b, both[1]));
        let chat = w.chat(a, b);
        w.link(a, lost);
        w.say(a, &chat, "geheim");
        w.run(5);
        assert!(w.texts(lost, &chat).is_empty() && w.texts(b, &chat) == ["geheim"]);
    }
}

/// A3 and "in doubt nobody": the finder takes the tablet off before Lea notices.
#[test]
fn p05_finder_first_is_said_and_words_settle_it() {
    let mut w = World::new("p05");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    let lost = w.device(b, "Handy");
    w.link(b, lost);
    w.link(a, b);
    w.run(3);
    w.links.clear();
    let (tablet, phone, chat) = (w.devs[b].f.my_device(), w.devs[lost].f.my_device(), w.chat(a, b));
    let (pa, pb) = (w.id(a), w.id(b));
    w.devs[lost].f.remove_device(&tablet, &[], w.now).unwrap();
    w.devs[lost].f.set_name("Lea", 7, w.now).unwrap();
    w.link(a, lost);
    w.run(3);
    assert!(has(&w, a, b, phone) && !has(&w, a, b, tablet), "nobody can tell yet");
    w.links.clear();
    // Lea speaks: from now on Alex believes neither, and both are told why.
    w.devs[b].f.remove_device(&phone, &[], w.now).unwrap();
    assert_eq!(w.devs[b].f.heard(), [(pa, false)]);
    w.link(a, b);
    w.run(10);
    let doubt = Event::InDoubt { person: pb, group: None };
    assert_eq!(w.devs[a].events.iter().filter(|e| **e == doubt).count(), 1);
    assert_eq!((w.devs[a].f.in_doubt(), w.devs[b].f.doubting_us()), (vec![(pb, None)], vec![pa]));
    assert!(heard(&w, b, |e| *e == Event::DoubtsUs { person: pa }) && w.devs[b].f.heard() == [(pa, false)]);
    assert!(w.devs[a].f.friend(&pb).unwrap().devices.is_empty());
    let m = w.say(a, &chat, "geheim");
    w.say(lost, &chat, "ich bin Lea");
    w.links.clear();
    w.restart(a);
    w.link(a, lost);
    w.run(5);
    assert!(w.texts(lost, &chat) == ["ich bin Lea"] && w.texts(a, &chat) == ["geheim"]);
    assert_eq!((w.devs[a].f.in_doubt().len(), w.state(a, &chat, &m)), (1, State::Waiting));
    // They compare words, by a code that either of them shows.
    words(&mut w, a, b);
    assert!(has(&w, a, b, tablet) && !has(&w, a, b, phone));
    assert!(w.devs[a].f.in_doubt().is_empty() && w.devs[b].f.doubting_us().is_empty() && w.devs[b].f.heard() == [(pa, true)]);
    w.link(a, b);
    w.run(5);
    assert_eq!((w.texts(b, &chat), w.state(a, &chat, &m)), (vec!["geheim".to_string()], State::Arrived));
    // That settles it: the finder can't bring it into doubt again.
    w.link(a, lost);
    w.devs[lost].f.set_name("Lea!", 7, w.now).unwrap();
    w.run(10);
    assert!(has(&w, a, b, tablet) && !has(&w, a, b, phone) && w.devs[a].f.in_doubt().is_empty());
}

/// The same, but the tablet itself hears from the phone that it is off.
#[test]
fn a_tablet_that_was_thrown_out_says_it_was_not_me() {
    let mut w = World::new("not-me");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    let lost = w.device(b, "Handy");
    w.link(b, lost);
    w.run(3);
    w.links.clear();
    w.relay();
    let (tablet, chat) = (w.devs[b].f.my_device(), w.chat(a, b));
    w.devs[lost].f.remove_device(&tablet, &[], w.now).unwrap();
    w.run(4);
    assert!(heard(&w, b, |e| *e == Event::RemovedHere) && !has(&w, a, b, tablet));
    w.restart(b);
    w.devs[b].f.settle_devices(&[], w.now).unwrap();
    assert_eq!(w.devs[b].f.my_card().devices.len(), 1);
    w.run(5);
    assert!(w.devs[a].f.friend(&w.id(b)).unwrap().devices.is_empty() && w.devs[a].f.in_doubt().len() == 1);
    // (The phone's list doesn't throw it out again.)
    w.devs[lost].f.set_name("Lea!", 7, w.now).unwrap();
    w.run(5);
    words(&mut w, b, a);
    let m = w.say(b, &chat, "ich bin's");
    w.run(5);
    assert_eq!((w.state(b, &chat, &m), w.texts(a, &chat)), (State::Arrived, vec!["ich bin's".to_string()]));
}

/// The price of "in doubt nobody": a device that was rightly taken off could ask for it too. So
/// only for two weeks, and what comes later changes nothing.
#[test]
fn whoever_was_taken_off_can_object_for_two_weeks() {
    for (days, doubt) in [(12, true), (16, false)] {
        let mut w = World::new("object");
        let (a, b) = (w.person("Alex"), w.person("Lea"));
        w.befriend(a, b);
        let old = w.device(b, "Altes Handy");
        w.link(a, b);
        w.run(3);
        w.links.clear();
        let (tablet, gone) = (w.devs[b].f.my_device(), w.devs[old].f.my_device());
        w.devs[b].f.remove_device(&gone, &[], w.now).unwrap();
        w.link(a, b);
        w.run(3);
        w.links.clear();
        assert_eq!(w.devs[b].f.heard(), [(w.id(a), true)]);
        w.days(days);
        assert_eq!(w.devs[a].f.expects_strangers(w.now), doubt);
        w.devs[old].f.remove_device(&tablet, &[], w.now).unwrap();
        w.relay();
        w.run(5);
        assert_eq!((w.devs[a].f.in_doubt().len() == 1, has(&w, a, b, tablet)), (doubt, !doubt));
        assert_eq!(heard(&w, a, |e| matches!(e, Event::CardRefused { .. })), !doubt);
    }
}

/// The same rule for members of a group who aren't friends: there the founder compares words.
#[test]
fn in_doubt_nobody_among_group_members() {
    let mut w = World::new("group-doubt");
    let (a, b, c) = (w.person("Alex"), w.person("Lea"), w.person("Max"));
    w.befriend(a, b);
    w.befriend(a, c);
    let lost = w.device(b, "Handy");
    w.relay();
    w.link(b, lost);
    let (pb, pc) = (w.id(b), w.id(c));
    let g = w.devs[a].f.create_group("G", &[pb, pc], w.now).unwrap();
    w.run(4);
    w.accept(&[b, c], &g);
    w.run(3);
    // Both speak while Max hears them; Alex is away.
    w.devs[a].online = false;
    let (tablet, phone) = (w.devs[b].f.my_device(), w.devs[lost].f.my_device());
    w.links.clear();
    w.devs[b].online = false;
    w.devs[lost].f.remove_device(&tablet, &[], w.now).unwrap();
    w.run(3);
    w.devs[b].f.remove_device(&phone, &[], w.now).unwrap();
    w.devs[b].online = true;
    w.run(5);
    assert!(heard(&w, c, |e| *e == Event::InDoubt { person: pb, group: Some(g) }));
    w.say(c, &g, "geheim");
    w.run(5);
    assert!(w.texts(lost, &g).is_empty() && w.texts(b, &g).is_empty());
    // Alex hears of both too, and compares words with Lea: that is enough for Max.
    w.devs[a].online = true;
    w.run(5);
    assert_eq!(w.devs[a].f.in_doubt(), [(pb, None)]);
    words(&mut w, a, b);
    w.run(8);
    assert!(w.devs[c].f.in_doubt().is_empty());
    assert_eq!((w.texts(b, &g), w.texts(lost, &g).len()), (vec!["geheim".to_string()], 0));
    w.say(b, &g, "danke");
    w.run(4);
    assert_eq!(w.texts(c, &g), ["geheim", "danke"]);
}

/// A6: whoever recorded parcels can't use up their sender's hour with them.
#[test]
fn p06_replays_cost_the_real_sender_nothing() {
    let mut w = World::new("p06");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    let chat = w.chat(a, b);
    w.link(a, b);
    w.say(a, &chat, "eins");
    let n = w.seen.len();
    w.run(1);
    let one = w.seen[n].clone();
    for _ in 0..4100 {
        replay(&mut w, b, std::slice::from_ref(&one));
    }
    // A relay's: whoever fetched it knows that it needn't come again.
    let now = w.now;
    assert_eq!(w.devs[b].f.receive(&one, None, now).unwrap(), Received::Done);
    w.restart(b);
    assert_eq!(w.devs[b].f.receive(&one, None, now).unwrap(), Received::Done);
    w.say(a, &chat, "zwei");
    w.run(2);
    assert_eq!(w.texts(b, &chat), ["eins", "zwei"]);
    assert!(!heard(&w, b, |e| matches!(e, Event::TooMuch { .. })));
}

/// A6: an old "you are out" and an old "I leave", brought again by a relay, count no more.
#[test]
fn p07_old_leave_and_out_letters_do_not_count_again() {
    let mut w = World::new("p07");
    let (a, b, c) = (w.person("Alex"), w.person("Lea"), w.person("Max"));
    w.befriend(a, b);
    w.befriend(a, c);
    w.relay();
    let (pb, pc) = (w.id(b), w.id(c));
    let g = w.devs[a].f.create_group("G", &[pb, pc], w.now).unwrap();
    w.run(3);
    w.accept(&[b, c], &g);
    let n = w.seen.len();
    w.devs[a].f.remove_member(&g, &pc, w.now).unwrap();
    w.run(3);
    let out: Vec<Vec<u8>> = w.seen[n..].to_vec();
    assert!(w.devs[c].f.groups()[0].out);
    w.devs[a].f.add_member(&g, &pc, w.now).unwrap();
    w.run(4);
    w.accept(&[c], &g);
    w.restart(c); // what was seen is only in memory (and forgotten after a day)
    replay(&mut w, c, &out);
    assert!(!w.devs[c].f.groups()[0].out);

    // Lea leaves, is taken in again, and the relay brings her old goodbye to the founder.
    let n = w.seen.len();
    w.devs[b].f.leave_group(&g, w.now).unwrap();
    w.run(3);
    let bye: Vec<Vec<u8>> = w.seen[n..].to_vec();
    assert_eq!(w.devs[a].f.groups()[0].members.len(), 2);
    w.devs[a].f.add_member(&g, &pb, w.now).unwrap();
    w.run(4);
    w.restart(a);
    replay(&mut w, a, &bye);
    assert_eq!(w.devs[a].f.groups()[0].members.len(), 3);
    // And everything that was ever sent, to everyone.
    let all = w.seen.clone();
    for d in [a, b, c] {
        w.restart(d);
        replay(&mut w, d, &all);
        assert_eq!(w.devs[d].f.groups()[0].members.len(), 3, "{d}");
        assert!(!w.devs[d].f.groups()[0].out, "{d}");
    }
}

/// A5: a conversation's file is damaged. Nothing new is lost, and what was there comes back.
#[test]
fn p09_numbers_are_not_used_twice_after_a_damaged_conversation() {
    for (cut, name) in [(false, "log"), (true, "log"), (false, "loro")] {
        let mut w = World::new("p09");
        let (a, b) = (w.person("Alex"), w.person("Lea"));
        w.befriend(a, b);
        let chat = w.chat(a, b);
        w.link(a, b);
        for i in 0..5 {
            w.say(a, &chat, &format!("alt {i}"));
        }
        if name == "loro" {
            let m = w.say(a, &chat, "weg");
            w.devs[a].f.delete(&chat, &m, w.now).unwrap(); // writes the snapshot anew
        }
        w.run(3);
        w.unlink(a, b);
        let file = w.devs[a].dir.join(format!("chats/{chat}.{name}"));
        let mut bytes = std::fs::read(&file).unwrap();
        if cut {
            bytes.truncate(bytes.len() / 2);
        } else {
            let n = bytes.len();
            bytes[n / 4] ^= 1;
        }
        std::fs::write(&file, bytes).unwrap();
        w.restart(a);
        assert!(w.texts(a, &chat).len() < 5);
        let m = w.say(a, &chat, "morgen fällt aus");
        w.relay();
        w.run(5);
        assert!(w.texts(b, &chat).contains(&"morgen fällt aus".to_string()), "{name} {cut}");
        assert_eq!(w.state(a, &chat, &m), State::Arrived);
        w.link(a, b);
        w.run(3);
        assert_eq!(w.texts(a, &chat).len(), 6);
        assert_eq!(w.texts(a, &chat), w.texts(b, &chat));
    }
}

/// A5: the whole folder goes back to an older copy (a backup, a virtual machine), and it doesn't
/// know. The numbers are used twice then, and that is put right.
#[test]
fn an_old_copy_of_the_folder_loses_nothing() {
    let copy = |from: &std::path::Path, to: &std::path::Path| {
        let _ = std::fs::remove_dir_all(to);
        for d in ["", "friends", "groups", "chats", "out", "codes", "pending"] {
            let _ = std::fs::create_dir_all(to.join(d));
            for e in std::fs::read_dir(from.join(d)).into_iter().flatten().flatten().filter(|e| e.path().is_file()) {
                std::fs::copy(e.path(), to.join(d).join(e.file_name())).unwrap();
            }
        }
    };
    for (group, direct) in [(false, true), (false, false), (true, false)] {
        let mut w = World::new("old-copy");
        let (a, b, c) = (w.person("Alex"), w.person("Lea"), w.person("Max"));
        w.befriend(a, b);
        w.befriend(a, c);
        let laptop = w.device(a, "Laptop");
        w.relay();
        let people = [w.id(b), w.id(c)];
        let g = w.devs[a].f.create_group("G", &people, w.now).unwrap();
        w.run(4);
        w.accept(&[b, c], &g);
        let chat = if group { g } else { w.chat(a, b) };
        w.say(a, &chat, "eins");
        w.run(4);
        let (dir, old) = (w.devs[a].dir.clone(), w.devs[a].dir.with_extension("old"));
        w.replace(a, || copy(&dir, &old));
        for t in ["zwei", "drei", "vier"] {
            w.say(a, &chat, t);
        }
        w.run(4);
        assert_eq!(w.texts(b, &chat).len(), 4);
        w.replace(a, || copy(&old, &dir));
        assert_eq!(w.texts(a, &chat), ["eins"]);
        if !direct {
            w.run(2); // what was read here since the copy is told anew
        }
        let ids: Vec<MsgId> = ["zwei neu", "drei neu"].iter().map(|t| w.say(a, &chat, t)).collect();
        if direct {
            w.relays[0].up = false;
            w.link(a, b);
            w.link(a, laptop);
        }
        w.run(30);
        w.link(a, b);
        w.link(a, laptop);
        w.link(b, c);
        w.run(10);
        let mut all = w.texts(a, &chat);
        assert_eq!((w.texts(b, &chat), w.texts(laptop, &chat)), (all.clone(), all.clone()), "{group} {direct}");
        if group {
            assert_eq!(w.texts(c, &chat), all);
        }
        all.sort();
        assert_eq!(all, ["drei", "drei neu", "eins", "vier", "zwei", "zwei neu"], "{group} {direct}");
        for m in w.devs[a].f.chat(&chat).unwrap().messages(None, 99) {
            assert!(w.devs[a].f.states(&chat, &m.id).iter().all(|s| s.1 == State::Arrived), "{:?} {ids:?}", m.id);
        }
    }
}

/// A8: one friend with an unmodified app can't use up all groups.
#[test]
fn p10_fifty_groups_from_one_friend() {
    let mut w = World::new("p10");
    let (a, b, m) = (w.person("Alex"), w.person("Lea"), w.person("Max"));
    w.befriend(a, b);
    w.befriend(a, m);
    let (pa, pb) = (w.id(a), w.id(b));
    w.link(a, m);
    for i in 0..50 {
        w.devs[m].f.create_group(&format!("lol {i}"), &[pa], w.now).unwrap();
    }
    w.run(3);
    assert_eq!(w.devs[a].f.groups().len(), 5, "invitations, and no more than that at a time");
    assert_eq!(w.devs[a].f.chats().len(), 2);
    for _ in 0..3 {
        for g in w.devs[a].f.groups() {
            w.devs[a].f.leave_group(&g.chat, w.now).unwrap();
        }
        w.run(65);
    }
    assert!(w.devs[a].f.groups().len() <= 5);
    assert!(std::fs::read_dir(w.devs[a].dir.join("groups")).unwrap().count() <= 2 * 5, "a no leaves nothing behind"); // (each lies there twice)
    let g = w.devs[a].f.create_group("Lerngruppe", &[pb], w.now).unwrap();
    // Also groups that were left don't count, and can go altogether.
    w.link(a, b);
    w.run(2);
    w.accept(&[b], &g);
    w.say(b, &g, "Hallo");
    w.run(2);
    assert_eq!(w.texts(a, &g), ["Hallo"]);
    let old = w.devs[a].dir.join(format!("chats/{g}.log"));
    assert!(old.exists());
    w.devs[a].f.delete_group(&g, w.now).unwrap();
    w.run(3);
    assert!(!old.exists() && w.devs[a].f.groups().iter().all(|x| x.chat != g) && w.devs[a].f.chat(&g).is_none());
    assert_eq!(w.devs[b].f.groups()[0].members.len(), 1);
    assert!(!w.devs[a].dir.join(format!("groups/{g}.bin")).exists());
}

/// A12: written while the clock stood wrong (a tablet that was empty).
#[test]
fn p11_a_clock_put_right_drops_nothing() {
    let mut w = World::new("p11");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    let chat = w.chat(a, b);
    w.devs[a].skew = -(365 * DAY as i64);
    let m = w.say(a, &chat, "wartet");
    w.run(2);
    w.devs[a].skew = 0;
    w.run(2);
    w.relay();
    // Nor does one that jumps ahead for a moment.
    let n = w.say(b, &chat, "auch");
    w.devs[b].skew = 400 * DAY as i64;
    w.relays[0].up = false;
    w.run(2);
    w.devs[b].skew = 0;
    w.relays[0].up = true;
    w.run(10);
    assert_eq!(w.texts(b, &chat).len(), 2);
    assert_eq!((w.state(a, &chat, &m), w.state(b, &chat, &n)), (State::Arrived, State::Arrived));
    // What was tried for thirty days says so, and comes at the next meeting.
    w.relays.clear();
    let m = w.say(a, &chat, "später");
    w.days(29);
    assert_eq!((w.state(a, &chat, &m), w.devs[a].f.waiting()), (State::Waiting, 1));
    w.days(3);
    assert_eq!((w.state(a, &chat, &m).name(), w.devs[a].f.waiting()), ("Beim nächsten Treffen", 0));
    w.link(a, b);
    w.run(2);
    assert_eq!(w.state(a, &chat, &m), State::Arrived);
}

/// A12: an app that is opened every third day. Its days count in full, if relays say what time it
/// is; without them each pause counts as a day.
#[test]
fn days_in_which_n0te_did_not_run_count_too() {
    for told in [true, false] {
        let mut w = World::new("pauses");
        let (a, b) = (w.person("Alex"), w.person("Lea"));
        w.befriend(a, b);
        let chat = w.chat(a, b);
        let m = w.say(a, &chat, "später");
        let mut seen = vec![];
        for _ in 0..13 {
            if told {
                w.devs[a].f.set_clock_off(0);
            }
            w.step(); // (the leap is noticed)
            if told {
                w.devs[a].f.set_clock_off(0);
            }
            w.step();
            seen.push(w.state(a, &chat, &m));
            w.now += 3 * DAY;
        }
        assert!(seen[..10].iter().all(|s| *s == State::Waiting), "{seen:?}");
        assert_eq!(seen[12], if told { State::Later } else { State::Waiting });
    }
}

/// A12: closed for the summer with a message that waited for a month already. It isn't given up at
/// the moment when n0te is opened, but tried again.
#[test]
fn after_a_long_pause_it_is_tried_again_first() {
    let mut w = World::new("summer");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    let chat = w.chat(a, b);
    w.devs[a].f.set_clock_off(0);
    let m = w.say(a, &chat, "schöne Ferien");
    w.days(30);
    assert_eq!(w.state(a, &chat, &m), State::Waiting);
    w.now += 60 * DAY;
    w.relay();
    for _ in 0..3 {
        w.devs[a].f.set_clock_off(0);
        w.run(1);
    }
    w.run(5);
    assert_eq!((w.texts(b, &chat), w.state(a, &chat, &m)), (vec!["schöne Ferien".to_string()], State::Arrived));
}

/// A4: relays keep what they get for 37 days, and not longer. What never expires is there all the
/// time, also from an app that is opened every third day only.
#[test]
fn what_never_expires_is_put_there_again_in_time() {
    let mut w = World::new("again");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    let lost = w.device(b, "Handy");
    w.link(a, b);
    w.run(3);
    w.links.clear();
    (w.devs[a].online, w.devs[lost].online) = (false, false);
    w.relay();
    let gone = w.devs[lost].f.my_device();
    w.devs[b].f.remove_device(&gone, &[], w.now).unwrap();
    let (mut last, mut n) = (w.now, 0);
    for day in 0..80 {
        for _ in 0..2 {
            w.devs[b].f.set_clock_off(0);
            w.step();
        }
        if w.relays[0].kept.len() > n {
            // (And where the friend looks now.)
            let (now, at) = (w.now, w.relays[0].kept.last().unwrap().1);
            assert!(w.devs[a].f.mailboxes(now).iter().any(|m| m.address == at));
            (last, n) = (w.now, w.relays[0].kept.len());
        }
        assert!(w.now - last <= 18 * DAY, "day {}: nothing for {} days", 3 * day, (w.now - last) / DAY);
        w.now += 3 * DAY;
    }
    assert!(n < 80, "not all the time either: {n}");
    w.relays[0].kept.drain(..n - 1); // only the last one is still there
    w.devs[a].online = true;
    w.run(4);
    assert!(!has(&w, a, b, gone));
}

/// A4: a friend who is away for more than 30 days still hears that a device was removed.
#[test]
fn p12_the_removal_waits_for_a_friend_who_is_away() {
    let mut w = World::new("p12");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    let lost = w.device(b, "Handy");
    let chat = w.chat(a, b);
    w.link(a, b);
    w.run(3);
    w.links.clear();
    w.devs[a].online = false; // the summer holidays
    let gone = w.devs[lost].f.my_device();
    w.devs[b].f.remove_device(&gone, &[], w.now).unwrap();
    w.days(80);
    assert_eq!(w.devs[b].f.heard(), [(w.id(a), false)]);
    w.relay();
    w.run(60);
    let kept = w.relays[0].kept.len();
    w.devs[a].online = true;
    w.run(5);
    w.say(a, &chat, "geheim");
    w.run(30);
    assert_eq!(w.texts(b, &chat), ["geheim"]);
    assert!(w.texts(lost, &chat).is_empty() && !has(&w, a, b, gone));
    assert_eq!(w.devs[b].f.heard(), [(w.id(a), true)]);
    assert!(kept <= 2, "an old one doesn't go out all the time: {kept}");
}

/// A9: backups that didn't reach the cloud don't make the one that did worthless.
#[test]
fn p13_every_vault_since_the_last_removal_is_good() {
    let mut w = World::new("p13");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    let phone = w.device(a, "Handy");
    w.link(a, b);
    w.link(a, phone);
    assert!(w.devs[a].f.vault_due());
    let stored = w.devs[a].f.vault(true, w.now).unwrap();
    let cards = w.devs[a].f.my_card().counter;
    for _ in 0..5 {
        let _lost_upload = w.devs[a].f.vault(true, w.now).unwrap();
        w.run(1);
    }
    assert_eq!(w.devs[a].f.my_card().counter, cards, "nor does each of them need a new card (B5)");
    w.devs[a].online = false;
    let n = restore(&mut w, &stored);
    w.link(n, b);
    w.run(5);
    let chat = w.chat(n, b);
    w.say(n, &chat, "wieder da");
    w.run(5);
    assert_eq!(w.texts(b, &chat), ["wieder da"]);
    // But not after a device is taken off: whoever has it had the key.
    let third = w.device(n, "Drittes");
    let vault = w.devs[n].f.vault(false, w.now).unwrap();
    assert!(!w.devs[n].f.vault_due());
    let gone = w.devs[third].f.my_device();
    w.devs[n].f.remove_device(&gone, &[], w.now).unwrap();
    assert!(w.devs[n].f.vault_due() && w.devs[n].f.my_card().recovery.is_empty());
    w.run(3);
    w.devs[n].online = false;
    let finder = restore(&mut w, &vault);
    w.link(finder, b);
    w.run(3);
    assert!(!has(&w, b, a, w.devs[finder].f.my_device()));
    assert!(has(&w, b, a, w.devs[n].f.my_device()), "nor may it object: it never was a device here");
}

/// B1: what someone wrote before they left a group still reaches the own second device.
#[test]
fn p14_messages_of_who_left_reach_the_second_device() {
    let mut w = World::new("p14");
    let (a, b, c) = (w.person("Alex"), w.person("Lea"), w.person("Max"));
    w.befriend(a, b);
    w.befriend(a, c);
    w.relay();
    let (pb, pc) = (w.id(b), w.id(c));
    let g = w.devs[a].f.create_group("G", &[pb, pc], w.now).unwrap();
    w.run(3);
    w.accept(&[b, c], &g);
    let pc2 = w.device(b, "PC");
    w.devs[pc2].online = false;
    w.say(c, &g, "Die Lösung ist 42");
    w.run(3);
    w.devs[a].f.remove_member(&g, &pc, w.now).unwrap();
    w.run(3);
    w.relays[0].up = false;
    w.days(32);
    w.devs[pc2].online = true;
    w.link(b, pc2);
    w.run(5);
    assert_eq!((w.texts(b, &g), w.texts(pc2, &g)), (vec!["Die Lösung ist 42".to_string()], vec!["Die Lösung ist 42".to_string()]));
}

/// B9: the program stops between writing the new snapshot and removing the old log.
#[test]
fn p15_a_deleted_text_stays_deleted_after_a_crash() {
    let mut w = World::new("p15");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    let chat = w.chat(a, b);
    for i in 0..5 {
        w.say(a, &chat, &format!("{i}"));
    }
    let m = w.say(a, &chat, "Quittenkompott");
    let log = w.devs[a].dir.join(format!("chats/{chat}.log"));
    let before = std::fs::read(&log).unwrap();
    w.devs[a].f.delete(&chat, &m, w.now).unwrap();
    assert!(!log.exists());
    // Exactly what lies there if it stopped in between.
    w.replace(a, || std::fs::write(&log, before).unwrap());
    assert_eq!(w.texts(a, &chat), ["0", "1", "2", "3", "4"]);
}

/// B5: many cards signed by a device a friend doesn't know yet.
#[test]
fn p16_a_friend_away_for_many_changes_still_follows() {
    let mut w = World::new("p16");
    let (a, b) = (w.person("Alex"), w.person("Lea"));
    w.befriend(a, b);
    w.devs[b].online = false;
    let laptop = w.device(a, "Laptop");
    for i in 0..60 {
        w.devs[laptop].f.vault(false, w.now).unwrap();
        w.devs[laptop].f.set_name("Alex", i, w.now).unwrap();
    }
    w.link(a, laptop);
    w.days(32);
    w.devs[b].online = true;
    w.link(laptop, b);
    w.link(a, b);
    w.run(5);
    assert!(!heard(&w, b, |e| matches!(e, Event::CardRefused { .. })));
    let known = w.devs[b].f.friend(&w.id(a)).unwrap().clone();
    assert_eq!((known.devices.len(), known.colour), (2, 59));
}

/// B3: what a removed device signs after it was taken off counts for nobody who has heard of it,
/// whoever brings it.
#[test]
fn p17_a_removed_device_no_longer_speaks_for_its_owner_in_a_group() {
    let mut w = World::new("p17");
    let (a, b, c) = (w.person("Alex"), w.person("Lea"), w.person("Max"));
    w.befriend(a, b);
    w.befriend(a, c);
    let lost = w.device(b, "Handy");
    let (pb, pc) = (w.id(b), w.id(c));
    w.link(a, b);
    w.link(a, c);
    w.link(b, lost);
    w.run(3);
    let g = w.devs[a].f.create_group("G", &[pb, pc], w.now).unwrap();
    w.run(3);
    w.accept(&[b, c], &g);
    w.run(5);
    w.links.clear();
    w.devs[c].online = false;
    let gone = w.devs[lost].f.my_device();
    w.devs[b].f.remove_device(&gone, &[], w.now).unwrap();
    w.link(a, b);
    w.run(5);
    w.links.clear();
    w.days(14);
    // Weeks later, the finder meets Max, who was away and can't know yet.
    w.devs[c].online = true;
    w.link(c, lost);
    w.say(lost, &g, "Ich hasse euch alle");
    w.run(3);
    w.links.clear();
    w.link(c, a);
    w.run(5);
    w.links.clear();
    w.link(c, b);
    w.run(5);
    w.links.clear();
    w.link(b, a);
    w.run(5);
    assert!(w.texts(a, &g).is_empty() && w.texts(b, &g).is_empty(), "{:?} {:?}", w.texts(a, &g), w.texts(b, &g));
    w.link(a, c);
    w.say(b, &g, "Das war nicht ich");
    w.run(5);
    assert_eq!((w.texts(a, &g).len(), w.texts(b, &g).len()), (1, 1));
}

/// A4: away for a long time while the group's list (and secret) changed several times.
#[test]
fn p18_a_member_who_was_away_finds_back_into_the_group() {
    let mut w = World::new("p18");
    let (a, b, c) = (w.person("Alex"), w.person("Lea"), w.person("Max"));
    w.befriend(a, b);
    w.befriend(a, c);
    let (pb, pc) = (w.id(b), w.id(c));
    w.relay();
    let g = w.devs[a].f.create_group("G", &[pb, pc], w.now).unwrap();
    w.run(5);
    w.accept(&[b, c], &g);
    w.devs[c].online = false; // the summer holidays
    w.relays[0].up = false;
    w.link(a, b);
    for i in 0..12 {
        w.devs[a].f.rename_group(&g, &format!("G {i}"), w.now).unwrap();
        w.days(4);
    }
    let m = w.say(a, &g, "Morgen um 6!");
    w.say(b, &g, "Ja");
    w.run(2);
    w.unlink(a, b);
    w.devs[c].online = true;
    w.link(a, c);
    w.run(5);
    assert_eq!(w.devs[c].f.groups()[0].name, "G 11");
    assert_eq!(w.texts(c, &g), ["Morgen um 6!", "Ja"]);
    assert!(w.devs[a].f.states(&g, &m).iter().all(|s| s.1 == State::Arrived));
}

/// B4: the founder's card of Lea was older than her second device.
#[test]
fn p22_a_mates_second_device_is_believed() {
    let mut w = World::new("p22");
    let (a, b, c) = (w.person("Alex"), w.person("Lea"), w.person("Max"));
    w.befriend(a, b);
    w.befriend(a, c);
    let phone = w.device(b, "Handy");
    let (pb, pc) = (w.id(b), w.id(c));
    let g = w.devs[a].f.create_group("G", &[pb, pc], w.now).unwrap();
    w.link(a, b);
    w.link(a, c);
    w.link(b, phone);
    w.run(5);
    w.accept(&[b, c], &g);
    w.run(5);
    w.links.clear();
    w.devs[b].online = false;
    w.relay();
    w.say(phone, &g, "vom Handy");
    w.run(5);
    assert_eq!((w.texts(a, &g), w.texts(c, &g)), (vec!["vom Handy".to_string()], vec!["vom Handy".to_string()]));
}

/// B2: blocked means not read either, in a common group too, and nothing is lost by it.
#[test]
fn p19_a_blocked_member_is_not_read_in_a_group() {
    let mut w = World::new("p19");
    let (a, b, c) = (w.person("Alex"), w.person("Lea"), w.person("Mia"));
    w.befriend(a, b);
    w.befriend(a, c);
    let (pb, pc) = (w.id(b), w.id(c));
    w.relay();
    let g = w.devs[a].f.create_group("G", &[pb, pc], w.now).unwrap();
    w.run(4);
    w.accept(&[b, c], &g);
    w.devs[a].f.block(&pc, w.now).unwrap();
    w.say(c, &g, "du kannst mich nicht blockieren");
    w.run(4);
    w.link(a, b);
    w.run(4);
    assert!(w.texts(a, &g).is_empty() && w.texts(b, &g).len() == 1);
    assert!(w.devs[a].f.chats().iter().find(|r| r.chat == g).is_none_or(|r| r.last.is_none() && r.unread == 0));
    w.restart(a);
    w.run(3);
    assert!(w.texts(a, &g).is_empty());
    w.say(b, &g, "Hallo ihr");
    w.run(3);
    assert_eq!(w.texts(a, &g), ["Hallo ihr"]);
    w.devs[a].f.unblock(&pc, w.now).unwrap();
    w.run(65);
    w.say(c, &g, "wieder da");
    w.run(5);
    assert!(w.texts(a, &g).contains(&"wieder da".to_string()));
}

/// B12: the warning "a friend already has this name" isn't passed by a character nobody sees, nor
/// by one that looks the same.
#[test]
fn p21_same_name_warning_and_invisible_characters() {
    for fake in ["Lea\u{200B}", "\u{202E}Lea", " LEA ", "Lеa", "Le\u{0430}", "L\u{435}\u{301}a", "Ｌｅａ"] {
        let mut w = World::new("p21");
        let (a, b) = (w.person("Alex"), w.person("Lea"));
        w.befriend(a, b);
        let fake_ = w.person(fake);
        let code = w.devs[a].f.make_code(w.now).unwrap();
        w.devs[fake_].f.add_friend(&Code::parse(&code).unwrap(), w.now).unwrap();
        w.link(a, fake_);
        w.run(3);
        let same = w.devs[a].events.iter().rev().find_map(|e| if let Event::Request { same_name, .. } = e { Some(*same_name) } else { None }).unwrap();
        assert_eq!(same, Some(w.id(b)), "{fake:?}");
    }
}
