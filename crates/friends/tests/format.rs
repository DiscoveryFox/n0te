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

/// The Lernraum came later than the other files: Alex has a timer running and tasks in the group.
#[test]
#[ignore = "only to write tests/data/alpha1/study, once"]
fn write_the_study_file_of_this_version() {
    let dir = std::env::temp_dir().join(format!("n0te-friends-alpha1-study-{}", std::process::id()));
    copy(&data(), &dir);
    let _ = std::fs::remove_dir_all(dir.join("study"));
    let mut f = Friends::open_fast(&dir, Box::new(testing::SeededRandom::new(2))).unwrap();
    let (g, now) = (f.groups().into_iter().find(|g| g.name == "Lerngruppe").unwrap(), letters_time());
    let me = f.my_card().person;
    let other = g.members.iter().map(|m| m.0).find(|p| *p != me).unwrap();
    let text = |t: &str| TaskChange { text: Some(t.into()), ..Default::default() };
    f.put_task(&g.chat, None, text("offen"), now).unwrap();
    let done = f.put_task(&g.chat, None, text("erledigt"), now).unwrap();
    f.put_task(&g.chat, Some(&done), TaskChange { done: Some(true), who: Some(Some(me)), ..Default::default() }, now).unwrap();
    f.put_task(&g.chat, None, TaskChange { who: Some(Some(other)), place: Some(0), ..text("vergeben, zuerst") }, now).unwrap();
    let gone = f.put_task(&g.chat, None, text("weg"), now).unwrap();
    f.remove_task(&g.chat, &gone, now).unwrap();
    f.set_timer(&g.chat, TimerStep::Start(3_600_000), now).unwrap();
    drop(f);
    std::fs::create_dir_all(data().join("study")).unwrap();
    let file = format!("study/{}.bin", g.chat);
    std::fs::copy(dir.join(&file), data().join(&file)).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

fn letters_time() -> Millis {
    std::fs::read_to_string(data().join("letters/time")).unwrap().parse().unwrap()
}

#[test]
fn the_study_file_of_the_first_version_stays_readable() {
    let dir = std::env::temp_dir().join(format!("n0te-friends-alpha1-study-read-{}", std::process::id()));
    copy(&data(), &dir);
    let mut f = Friends::open_fast(&dir, Box::new(testing::SeededRandom::new(3))).unwrap();
    assert!(!f.events().iter().any(|e| matches!(e, Event::Damaged { .. })));
    let (g, me) = (f.groups().into_iter().find(|g| g.name == "Lerngruppe").unwrap(), f.my_card().person);
    let other = g.members.iter().map(|m| m.0).find(|p| *p != me).unwrap();
    let ten = 600_000;
    let s = f.study(&g.chat, letters_time() + ten).unwrap();
    let t = s.timer.unwrap();
    assert_eq!((t.length, t.left, t.running, t.ends, t.by), (3_600_000, 3_600_000 - ten, true, Some(letters_time() + 3_600_000), me));
    let tasks: Vec<_> = s.tasks.iter().map(|t| (t.text.as_str(), t.who, t.done)).collect();
    assert_eq!(tasks, [("vergeben, zuerst", Some(other), None), ("offen", None, None), ("erledigt", Some(me), Some(me))]);
    assert_eq!(s.tasks.iter().map(|t| (t.id.slot, t.id.life)).collect::<Vec<_>>(), [(2, 1), (0, 1), (1, 1)]);
    // And it goes on from there.
    f.set_timer(&g.chat, TimerStep::Pause, letters_time() + ten).unwrap();
    f.put_task(&g.chat, Some(&s.tasks[1].id), TaskChange { done: Some(true), ..Default::default() }, letters_time() + ten).unwrap();
    let s = f.study(&g.chat, letters_time() + 2 * ten).unwrap();
    assert_eq!((s.timer.map(|t| (t.left, t.running)), s.tasks[1].done), (Some((3_600_000 - ten, false)), Some(me)));
    drop(f);
    let _ = std::fs::remove_dir_all(&dir);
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
    let now = letters_time();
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
