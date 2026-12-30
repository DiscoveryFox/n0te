//! A tablet that was reset and set up again from the cloud, with friends: real engines on
//! localhost, relays that live in this test (never the network). Its chats go on both ways, no
//! message is lost or there twice, files and groups too; from the newest state and an older one.

// (The relays and their manners are friends-net's.)
#[allow(dead_code)]
#[path = "../../friends-net/tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::{Town, quick, until_in};
use n0te_cloud::backend::{Backend, Mem};
use n0te_core::friends::{File, FileState, Overview, Part, Stage};
use n0te_core::notebook::{Background, SheetSpec};
use n0te_core::store::Library;
use n0te_sync::{Engine, EngineOptions, FriendsOptions};
use serde_json::{Value, json};

/// One device of somebody.
struct Dev {
    e: Engine,
    root: PathBuf,
}

impl std::ops::Deref for Dev {
    type Target = Engine;
    fn deref(&self) -> &Engine {
        &self.e
    }
}

fn root(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("n0te-sync-restore-{name}-{}-{}", std::process::id(), n0te_core::ids::new_id(21)))
}

#[track_caller]
fn until(what: &str, f: impl FnMut() -> bool) {
    until_in(60, what, f);
}

fn dev(town: &Town, root: &Path, name: &str, mem: Option<&Arc<Mem>>) -> Dev {
    let mut o = EngineOptions::new(name);
    o.local_only = true;
    let world = town.world.clone();
    o.friends = FriendsOptions {
        relays: Some(town.relays.iter().map(|r| r.relay()).collect()),
        pace: Some(quick()),
        clock: Some(Arc::new(move || (common::real_now() as i64 + world.load(std::sync::atomic::Ordering::SeqCst)) as u64)),
        shared: Some(vec![town.cloud.address()]),
        ..FriendsOptions::default()
    };
    if let Some(m) = mem.cloned() {
        o.cloud_backends = Some(Arc::new(move |_, _| Ok(m.clone() as Arc<dyn Backend>)));
    }
    Dev { e: Engine::start(root, o).expect("engine"), root: root.to_path_buf() }
}

fn account(root: &Path, setup: bool) {
    std::fs::create_dir_all(root.join("cloud")).unwrap();
    let s = json!({
        "accounts": [{ "id": "google-1", "kind": "google", "label": "x", "setup": setup, "token": { "access": "x", "refresh": "y", "expires": 4_000_000_000u64 } }],
        "pull_every_s": 15, "push_after_s": 0, "share_accounts": false, "last_version": env!("CARGO_PKG_VERSION"),
    });
    std::fs::write(root.join("cloud/cloud.json"), s.to_string()).unwrap();
}

impl Dev {
    fn cloud(&self, args: &[&str]) -> Value {
        self.cloud_command(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap()
    }
    fn state(&self) -> Value {
        self.cloud(&["status"])["accounts"][0].clone()
    }
    fn o(&self) -> Overview {
        self.friends()
    }
    fn chat(&self, with: &str) -> String {
        self.o().friends.into_iter().find(|f| f.person == with).expect("a friend").chat
    }
    fn send(&self, chat: &str, text: &str) -> String {
        self.friends_send(chat, vec![Part::Text { text: text.into() }], "").unwrap()
    }
    fn lines(&self, chat: &str) -> Vec<String> {
        self.friends_messages(chat, "", 90).unwrap_or_default().iter().filter(|m| m.parts.iter().any(|p| matches!(p, Part::Text { .. }))).map(|m| m.line(false)).collect()
    }
    fn stage(&self, chat: &str, m: &str) -> Stage {
        self.friends_message(chat, m).unwrap().unwrap().sent.unwrap().stage
    }
    fn file(&self, chat: &str) -> Option<(String, File)> {
        self.friends_messages(chat, "", 90).unwrap_or_default().iter().rev().find_map(|m| m.parts.iter().find_map(|p| if let Part::File { file } = p { Some((m.id.clone(), file.clone())) } else { None }))
    }
    /// Everything into the cloud, as "Jetzt sichern" does.
    fn save(&self) {
        let last = self.state()["last_whole"].as_u64().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1100));
        self.cloud(&["backup-now", "google-1", ""]);
        until("everything is saved", || self.state()["last_whole"].as_u64().unwrap() > last && self.state()["busy"] == "");
    }
    fn clean(self) {
        let r = self.root.clone();
        drop(self);
        let _ = std::fs::remove_dir_all(r);
    }
}

fn befriend(a: &Dev, an: &str, b: &Dev, bn: &str) {
    for (d, n) in [(a, an), (b, bn)] {
        if !d.o().ready {
            d.friends_start(n, 0xff00_8080).unwrap();
        }
    }
    let code = a.friends_code().unwrap();
    let (pa, pb) = (b.friends_add(&code).unwrap(), b.o().me.person);
    until("both see the words", || [(a, &pb), (b, &pa)].iter().all(|(d, p)| d.o().requests.iter().any(|r| r.person == **p && r.words.len() == 4)));
    a.friends_confirm(&pb).unwrap();
    b.friends_confirm(&pa).unwrap();
    until("both are friends", || a.o().friends.iter().any(|f| f.person == pb) && b.o().friends.iter().any(|f| f.person == pa));
}

/// They learn where the other is and are connected. (Asked for before that, a file may wait for
/// the next try, which is as long as `until`.)
fn meet(a: &Dev, b: &Dev) {
    a.friends_where(b.addr());
    b.friends_where(a.addr());
    let (pa, pb) = (a.o().me.person, b.o().me.person);
    until("they are connected", || a.friends_nudge(&pb).unwrap() && b.friends_nudge(&pa).unwrap());
}

/// Every one of `want` once, in this order, and nothing else twice.
#[track_caller]
fn once(d: &Dev, chat: &str, want: &[&str]) {
    let l = d.lines(chat);
    let at: Vec<Option<usize>> = want.iter().map(|w| l.iter().position(|x| x == w)).collect();
    assert!(at.iter().all(Option::is_some) && at.is_sorted(), "{want:?} in {l:?}");
    let mut each = l.clone();
    each.sort();
    each.dedup();
    assert_eq!(each.len(), l.len(), "twice: {l:?}");
}

fn chats_go_on(older: bool) {
    let town = Town::new(if older { "restore-older" } else { "restore" }, 3);
    let mem = Arc::new(Mem::new());
    let (rt, rn) = (root("tablet"), root("new"));
    account(&rt, false);
    let t = dev(&town, &rt, "Tablet", Some(&mem));
    let (b, c) = (dev(&town, &root("jonas"), "Jonas", None), dev(&town, &root("emma"), "Emma", None));
    befriend(&t, "Mia", &b, "Jonas");
    befriend(&t, "Mia", &c, "Emma");
    let (pt, pb, pc) = (t.o().me.person, b.o().me.person, c.o().me.person);
    let (tb, bt) = (t.chat(&pb), b.chat(&pt));
    t.send(&tb, "eins");
    until("eins", || b.lines(&bt).len() == 1);
    b.send(&bt, "zwei");
    until("zwei", || t.lines(&tb).len() == 2);
    // A file that came, a group, a notebook she shares with him.
    let bytes: Vec<u8> = (0..700_000u32).map(|i| (i.wrapping_mul(i) >> 7) as u8).collect();
    std::fs::write(b.root.join("Skript.pdf"), &bytes).unwrap();
    let f = File { name: "Skript.pdf".into(), what: "pdf".into(), pages: 12, path: b.root.join("Skript.pdf").to_string_lossy().into_owned(), ..File::default() };
    b.friends_send(&bt, vec![Part::File { file: f }], "").unwrap();
    until("the offer", || t.file(&tb).is_some());
    meet(&t, &b);
    let (id, f) = t.file(&tb).unwrap();
    t.friends_fetch(&tb, &id, &f.hash).unwrap();
    until("the file", || t.file(&tb).unwrap().1.state == FileState::Here);
    let g = t.friends_group("Lerngruppe", &[pb.clone(), pc.clone()]).unwrap();
    for d in [&b, &c] {
        until("invited", || d.o().groups.iter().any(|x| x.chat == g && !x.invited.is_empty()));
        d.friends_group_accept(&g).unwrap();
    }
    until("all are in", || t.o().groups[0].members.iter().all(|m| !m.waiting));
    b.send(&g, "Morgen um drei?");
    until("the group hears it", || t.lines(&g).len() == 1 && c.lines(&g).len() == 1);
    let lib = Library::open(&rt).unwrap();
    let nb = lib.create_notebook("Analysis").unwrap();
    nb.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
    lib.save_notebook(&nb).unwrap();

    t.cloud(&["whole", r#"{"model":"Tab"}"#]);
    t.save();
    if older {
        // More is said and saved, both ways; then she goes back to before that.
        t.send(&tb, "drei");
        until("drei", || b.lines(&bt).len() == 3);
        b.send(&bt, "vier");
        until("both have it", || t.lines(&tb).len() == 4 && b.lines(&bt).len() == 4);
        c.send(&g, "Oder um vier?");
        until("the group too", || t.lines(&g).len() == 2 && b.lines(&g).len() == 2);
        t.save();
    }
    // Said after the last state, and there: the reset tablet doesn't know of it.
    let late = t.send(&tb, "nach dem Sichern");
    until("it arrives", || t.stage(&tb, &late) >= Stage::Arrived);
    let node = t.node_id();
    drop(t);
    std::fs::remove_dir_all(&rt).unwrap();
    // While she is away.
    b.send(&bt, "bist du da?");
    c.send(&g, "Mia?");

    account(&rn, true);
    let n = dev(&town, &rn, "Tablet", Some(&mem));
    n.cloud(&["whole", r#"{"model":"Tab"}"#]);
    until("the account is open", || n.state()["state"] == "ok");
    let o = n.cloud(&["overview", "google-1"]);
    let w = &o["wholes"][0];
    let device = w["device"].as_str().unwrap().to_string();
    // (The oldest is from before "drei".)
    let then = w["older"].as_array().unwrap().last().map(|s| s["at"].to_string()).unwrap_or_default();
    assert!(!older || !then.is_empty(), "{o}");
    let mut args = vec!["setup", "google-1", "on", device.as_str()];
    if older {
        args.push(&then);
    }
    // The line breaks a few times on the way.
    mem.fail_gets_every.store(4, std::sync::atomic::Ordering::Relaxed);
    let mut tries = 0;
    while n.state()["restart"] != true {
        assert!(tries < 60, "{}", n.state());
        tries += 1;
        n.cloud(&args);
        until("a try is over", || n.state()["busy"] == "" || n.state()["restart"] == true);
    }
    mem.fail_gets_every.store(0, std::sync::atomic::Ordering::Relaxed);
    drop(n);
    assert!(n0te_sync::put_in_place(&rn).unwrap());
    let n = dev(&town, &rn, "Tablet", Some(&mem));
    until("her friends are open", || { let o = n.o(); assert_eq!(o.trouble, ""); !o.me.person.is_empty() });
    assert_eq!((n.node_id(), n.o().me.person), (node, pt.clone()));
    assert_eq!(n.o().friends.len(), 2, "no request again");

    // What was said while she was away comes; what was there is there once.
    until("what waited comes", || n.lines(&tb).iter().any(|l| l == "bist du da?") && n.lines(&g).iter().any(|l| l == "Mia?"));
    once(&n, &tb, &["eins", "zwei", "bist du da?"]);
    let (_, f) = n.file(&tb).expect("the file's message");
    assert!(f.state != FileState::Here || std::fs::read(&f.path).unwrap() == bytes, "{f:?}");
    // On both ways, in the chat and in the group; nothing overwrites what the others have.
    let mine = n.send(&tb, "wieder da");
    until("he gets it", || b.lines(&bt).iter().any(|l| l == "wieder da") && n.stage(&tb, &mine) >= Stage::Arrived);
    b.send(&bt, "gut");
    until("she gets it", || n.lines(&tb).iter().any(|l| l == "gut"));
    n.send(&g, "bin zurück");
    until("the group gets it", || [&b, &c].iter().all(|d| d.lines(&g).iter().any(|l| l == "bin zurück")));
    c.send(&g, "schön");
    until("and answers", || [&n, &b].iter().all(|d| d.lines(&g).iter().any(|l| l == "schön")));
    let (chat, group): (&[&str], &[&str]) = if older {
        (&["eins", "zwei", "drei", "vier", "nach dem Sichern", "bist du da?", "wieder da", "gut"], &["Morgen um drei?", "Oder um vier?", "Mia?", "bin zurück", "schön"])
    } else {
        (&["eins", "zwei", "nach dem Sichern", "bist du da?", "wieder da", "gut"], &["Morgen um drei?", "Mia?", "bin zurück", "schön"])
    };
    // The friends still have what was said since the state that came back: as soon as they reach
    // each other directly, both compare what they have, and she gets it from them. (The relays
    // only had what she hadn't fetched yet.)
    eprintln!("before they met: {:?}, group {:?}", n.lines(&tb), n.lines(&g));
    for d in [&b, &c] {
        meet(&n, d);
    }
    until("she has all of it again", || n.lines(&tb).len() >= chat.len() && n.lines(&g).len() >= group.len());
    common::a_while();
    for (d, c) in [(&n, &tb), (&b, &bt)] {
        once(d, c, chat);
    }
    for d in [&n, &b, &c] {
        once(d, &g, group);
    }
    eprintln!("came back after {tries} tries");

    // A file of hers, to him; a notebook of hers.
    std::fs::write(n.root.join("Neu.pdf"), &bytes).unwrap();
    let f = File { name: "Neu.pdf".into(), what: "pdf".into(), pages: 1, path: n.root.join("Neu.pdf").to_string_lossy().into_owned(), ..File::default() };
    n.friends_send(&tb, vec![Part::File { file: f }], "").unwrap();
    until("he is offered it", || b.file(&bt).is_some_and(|f| f.1.name == "Neu.pdf"));
    let (id, f) = b.file(&bt).unwrap();
    b.friends_fetch(&bt, &id, &f.hash).unwrap();
    until("he has it", || b.file(&bt).unwrap().1.state == FileState::Here);
    n.friends_share(&tb, &nb.id(), true, "Schreib mit!").unwrap();
    let link = || b.friends_messages(&bt, "", 9).unwrap().iter().find_map(|m| m.parts.iter().find_map(|p| if let Part::Share { link, .. } = p { Some(link.clone()) } else { None }));
    until("the invitation", || link().is_some());
    b.join(&link().unwrap()).unwrap();
    until("he has the notebook", || Library::open(&b.root).unwrap().load_notebook(&nb.id()).is_ok());
    for d in [n, b, c] {
        d.clean();
    }
}

#[test]
fn a_reset_tablet_goes_on_with_its_chats() {
    chats_go_on(false);
}

#[test]
fn from_an_older_state_chats_go_on_too() {
    chats_go_on(true);
}
