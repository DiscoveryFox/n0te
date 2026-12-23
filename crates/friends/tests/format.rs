//! What the first version (1.0.0-alpha.1) wrote has to stay readable: a folder, and letters that
//! were on their way. If this fails, the format changed for everybody who has friends already.
//! Don't write the files anew; give new fields a default instead.

mod common;
use common::*;
use n0te_friends::*;
use std::path::{Path, PathBuf};

fn data() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/alpha1")
}
const FOLDERS: [&str; 8] = ["", "friends", "groups", "chats", "out", "codes", "pending", "study"];

fn copy(from: &Path, to: &Path) {
    let _ = std::fs::remove_dir_all(to);
    for d in FOLDERS {
        let files: Vec<PathBuf> = std::fs::read_dir(from.join(d)).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file() && p.file_name().unwrap() != "lock").collect();
        if !files.is_empty() {
            std::fs::create_dir_all(to.join(d)).unwrap();
        }
        for f in &files {
            std::fs::copy(f, to.join(d).join(f.file_name().unwrap())).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        }
    }
}

/// Alex: friends with Lea (two devices) and Max, a group, an invitation, a code, someone who isn't
/// confirmed yet, a snapshot and a log, and something that waits.
#[test]
#[ignore = "only to write tests/data/alpha1, once"]
fn write_the_files_of_this_version() {
    let mut w = World::new("alpha1");
    let (a, b, c, d) = (w.person("Alex"), w.person("Lea"), w.person("Max"), w.person("Mia"));
    w.befriend(a, b);
    w.befriend(a, c);
    let laptop = w.device(b, "Laptop");
    w.link(a, b);
    w.link(a, c);
    let (pa, pb, pc) = (w.id(a), w.id(b), w.id(c));
    let g = w.devs[a].f.create_group("Lerngruppe", &[pb, pc], w.now).unwrap();
    w.devs[c].f.create_group("Einladung", &[pa], w.now).unwrap();
    w.run(3);
    w.accept(&[b, c], &g);
    let chat = w.chat(a, b);
    let gone = w.say(a, &chat, "weg");
    w.say(a, &chat, "Hallo Lea");
    w.run(2);
    w.devs[a].f.delete(&chat, &gone, w.now).unwrap(); // a snapshot
    w.say(b, &chat, "Hallo Alex");
    w.say(c, &g, "Morgen um 6");
    w.run(3);
    let code = w.devs[a].f.make_code(w.now).unwrap();
    w.devs[d].f.add_friend(&Code::parse(&code).unwrap(), w.now).unwrap();
    w.link(a, d);
    w.run(2);
    w.devs[a].f.vault(true, w.now).unwrap();
    w.links.clear();
    w.say(a, &chat, "wartet");
    w.run(1);
    let n = w.seen.len();
    w.relay();
    w.say(b, &chat, "unterwegs");
    w.say(laptop, &chat, "vom Laptop");
    w.devs[a].online = false;
    w.run(1);
    let dir = w.devs[a].dir.clone();
    w.replace(a, || copy(&dir, &data()));
    std::fs::create_dir_all(data().join("letters")).unwrap();
    for (i, x) in w.seen[n..].iter().enumerate() {
        std::fs::write(data().join(format!("letters/{i}")), x).unwrap();
    }
    std::fs::write(data().join("letters/time"), w.now.to_string()).unwrap();
}

#[test]
fn what_the_first_version_wrote_stays_readable() {
    let dir = std::env::temp_dir().join(format!("n0te-friends-alpha1-{}", std::process::id()));
    copy(&data(), &dir);
    let mut f = Friends::open_fast(&dir, Box::new(testing::SeededRandom::new(1))).unwrap();
    assert!(!f.events().iter().any(|e| matches!(e, Event::Damaged { .. })));
    let names: Vec<String> = f.friends().iter().map(|p| f.name_of(p).unwrap()).collect();
    let lea = f.friends()[names.iter().position(|n| n == "Lea").unwrap()];
    assert!(names.len() == 2 && names.contains(&"Max".to_string()), "{names:?}");
    assert_eq!((f.friend(&lea).unwrap().devices.len(), f.my_card().name.as_str(), f.pending().len(), f.waiting()), (2, "Alex", 1, 1));
    let groups: Vec<(String, usize, bool)> = f.groups().into_iter().map(|g| (g.name, g.members.len(), g.invited.is_some())).collect();
    assert!(groups.contains(&("Lerngruppe".into(), 3, false)) && groups.contains(&("Einladung".into(), 2, true)), "{groups:?}");
    let texts = |f: &Friends, c: &ChatId| f.chat(c).unwrap().messages(None, 99).into_iter().filter(|m| !m.deleted).flat_map(|m| m.parts).filter_map(|p| if let Part::Text(t) = p { Some(t) } else { None }).collect::<Vec<_>>();
    let chat = f.chat_with(&lea);
    assert_eq!(texts(&f, &chat), ["Hallo Lea", "Hallo Alex", "wartet"]);
    let g = f.groups().into_iter().find(|g| g.name == "Lerngruppe").unwrap().chat;
    assert_eq!(texts(&f, &g), ["Morgen um 6"]);
    // And the letters that were on their way.
    let now: Millis = std::fs::read_to_string(data().join("letters/time")).unwrap().parse().unwrap();
    let mut n = 0;
    while let Ok(x) = std::fs::read(data().join(format!("letters/{n}"))) {
        let _ = f.receive(&x, None, now);
        n += 1;
    }
    let mut t = texts(&f, &chat);
    t.sort();
    assert_eq!(t, ["Hallo Alex", "Hallo Lea", "unterwegs", "vom Laptop", "wartet"], "{n} letters");
    drop(f);
    let _ = std::fs::remove_dir_all(&dir);
}
