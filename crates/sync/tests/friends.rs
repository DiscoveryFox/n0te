//! pkg F3: friends in the engine, end to end: real engines on localhost, relays and a Drive that
//! live in this test (never the network). First of all what must not happen: anything at all while
//! nobody uses friends, and anything to the notebooks when friends are in trouble.

// (The relays, the Drive and their manners are friends-net's.)
#[allow(dead_code)]
#[path = "../../friends-net/tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{Account, Town, quick, until};
use n0te_core::friends::{File, FileState, Message, News, Overview, Part, Stage, Study};
use n0te_core::notebook::{Background, SheetSpec};
use n0te_core::store::Library;
use n0te_sync::{Engine, EngineOptions, Event, FriendsOptions};

type Told = Arc<Mutex<Vec<Event>>>;

/// One device of somebody.
struct Dev {
    e: Engine,
    told: Told,
    root: PathBuf,
}

impl std::ops::Deref for Dev {
    type Target = Engine;
    fn deref(&self) -> &Engine {
        &self.e
    }
}

fn root(town: &Town, name: &str) -> PathBuf {
    let _ = town;
    std::env::temp_dir().join(format!("n0te-sync-friends-{name}-{}-{}", std::process::id(), n0te_core::ids::new_id(21)))
}

fn options(town: &Town) -> FriendsOptions {
    let world = town.world.clone();
    FriendsOptions {
        relays: Some(town.relays.iter().map(|r| r.relay()).collect()),
        pace: Some(quick()),
        clock: Some(Arc::new(move || (common::real_now() as i64 + world.load(std::sync::atomic::Ordering::SeqCst)) as u64)),
        shared: Some(vec![town.cloud.address()]),
        ..FriendsOptions::default()
    }
}

fn dev_with(root: &Path, name: &str, set: impl FnOnce(&mut EngineOptions)) -> Dev {
    let mut o = EngineOptions::new(name);
    o.local_only = true;
    let told = Told::default();
    let t = told.clone();
    o.listener = Some(Arc::new(move |e| t.lock().unwrap().push(e)));
    set(&mut o);
    Dev { e: Engine::start(root, o).expect("engine"), told, root: root.to_path_buf() }
}

fn dev(town: &Town, name: &str) -> Dev {
    dev_with(&root(town, name), name, |o| o.friends = options(town))
}

impl Dev {
    fn news(&self, f: impl Fn(&News) -> bool) -> usize {
        self.told.lock().unwrap().iter().filter(|e| matches!(e, Event::Friends { news } if f(news))).count()
    }
    fn o(&self) -> Overview {
        self.friends()
    }
    fn person(&self) -> String {
        self.o().me.person
    }
    fn chat(&self, with: &Dev) -> String {
        let p = with.person();
        self.o().friends.into_iter().find(|f| f.person == p).expect("a friend").chat
    }
    fn say(&self, to: &Dev, text: &str) -> String {
        self.friends_send(&self.chat(to), vec![Part::Text { text: text.into() }], "").unwrap()
    }
    fn messages(&self, with: &Dev) -> Vec<Message> {
        self.friends_messages(&self.chat(with), "", 50).unwrap()
    }
    fn texts(&self, with: &Dev) -> Vec<String> {
        self.messages(with).iter().map(|m| m.line(false)).collect()
    }
    fn stage(&self, with: &Dev, m: &str) -> Stage {
        self.friends_message(&self.chat(with), m).unwrap().unwrap().sent.unwrap().stage
    }
    fn clean(self) {
        let r = self.root.clone();
        drop(self);
        let _ = std::fs::remove_dir_all(r);
    }
}

/// Two become friends as people do: a code, a request, four words, twice yes.
fn befriend(a: &Dev, b: &Dev) {
    for (d, n) in [(a, "Mia"), (b, "Jonas")] {
        if !d.o().ready {
            d.friends_start(n, 0xff00_8080).unwrap();
        }
    }
    let code = a.friends_code().unwrap();
    let c = b.friends_read_code(&format!("Mein Code: {code} Bis gleich")).unwrap();
    assert!(!c.friend && !c.name.is_empty());
    let (pa, pb) = (b.friends_add(&code).unwrap(), b.person());
    until("both see the words", || [(a, &pb), (b, &pa)].iter().all(|(d, p)| d.o().requests.iter().any(|r| r.person == **p && r.words.len() == 4)));
    let words = |d: &Dev, p: &str| d.o().requests.into_iter().find(|r| r.person == p).unwrap().words;
    assert_eq!(words(a, &pb), words(b, &pa));
    a.friends_confirm(&pb).unwrap();
    b.friends_confirm(&pa).unwrap();
    until("both are friends", || a.o().friends.iter().any(|f| f.person == pb) && b.o().friends.iter().any(|f| f.person == pa));
}

/// They learn where the other is (elsewhere iroh's lookup does this).
fn meet(a: &Dev, b: &Dev) {
    a.friends_where(b.addr());
    b.friends_where(a.addr());
    let there = |x: &Dev, y: &Dev| {
        let p = y.person();
        x.friends_nudge(&p).unwrap()
    };
    until("they are connected", || there(a, b) && there(b, a));
}

/// `until`, telling how things stand when it takes too long.
#[track_caller]
fn until_all(what: &str, all: &[&Dev], mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(60);
    while !f() {
        if Instant::now() > end {
            for d in all {
                let o = d.o();
                let names = |v: &[n0te_core::friends::MyDevice]| v.iter().map(|x| format!("{} {}{}", x.name, &x.id[..6], if x.heard { "" } else { "?" })).collect::<Vec<_>>().join(", ");
                eprintln!("{}: devices [{}] unclear [{}] removed {}", d.root.file_name().unwrap().to_string_lossy(), names(&o.me.devices), names(&o.unclear), o.removed_here);
            }
            panic!("waited too long: {what}");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn pair(a: &Dev, b: &Dev) {
    let code = a.pair_code().unwrap();
    b.accept_pair(&code).unwrap();
    until("both online", || a.devices().iter().any(|d| d.online) && b.devices().iter().any(|d| d.online));
}

fn at(title: &str, page: u32) -> Vec<u8> {
    use n0te_core::together::{Now, Place};
    Now { kind: "tablet".into(), place: Some(Place { notebook: "nb".into(), title: title.into(), sheet: "s".into(), page, viewport: [0.0; 4], zoom: 1.0, at: 1 }), ..Now::default() }.json()
}

fn notebook(root: &Path, title: &str) -> (String, String) {
    let lib = Library::open(root).unwrap();
    let nb = lib.create_notebook(title).unwrap();
    let (_, sheet) = nb.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
    lib.save_notebook(&nb).unwrap();
    (nb.id(), sheet)
}

/// Whether somebody who knocks as a friend is answered at all.
fn answers(town: &Town, d: &Dev) -> bool {
    let addr = d.addr();
    town.rt.block_on(async move {
        let ep = iroh::Endpoint::builder(iroh::endpoint::presets::Minimal).relay_mode(iroh::RelayMode::Disabled).bind_addr("127.0.0.1:0").unwrap().bind().await.unwrap();
        let r = tokio::time::timeout(Duration::from_secs(5), ep.connect(addr, b"n0te/friends/1")).await;
        let yes = matches!(r, Ok(Ok(_)));
        ep.close().await;
        yes
    })
}

#[test]
fn nothing_happens_while_nobody_uses_friends() {
    let town = Town::new("silent", 3);
    let (a, b) = (dev(&town, "Laptop"), dev(&town, "Tablet"));
    // Everything the app does all day.
    pair(&a, &b);
    a.set_now(&at("Analysis", 3)).unwrap();
    a.network_change();
    a.set_metered(true);
    a.friends_awake(true);
    a.friends_network(true, false);
    assert!(a.friends_notes("nb", "s").is_empty());
    assert_eq!(a.o(), Overview::default());
    assert_eq!((a.friends_wants_waking(), a.friends_round(Duration::from_secs(1)).again), (0, 0));
    assert!(a.friends_code().is_err() && a.friends_set("relays", true).is_err() && a.friends_send("00", vec![], "").is_err());
    std::thread::sleep(Duration::from_millis(500));
    assert!(a.friends_idle() && b.friends_idle());
    assert!(!a.root.join("sync/friends").exists() && !b.root.join("sync/friends").exists());
    assert!(!answers(&town, &a));

    // A profile alone changes nothing about that, on the other own device neither (it has it now).
    a.friends_start("Mia", 1).unwrap();
    until("the tablet is on the profile", || b.o().ready && b.person() == a.person());
    assert_eq!(a.o().me.devices.len(), 2);
    a.friends_awake(false);
    a.friends_awake(true);
    std::thread::sleep(Duration::from_millis(700));
    until("they are idle", || a.friends_idle() && b.friends_idle());
    assert!(!answers(&town, &a) && !answers(&town, &b));
    assert_eq!((a.friends_wants_waking(), town.connections()), (0, 0));

    // A code somebody could use: now relays are asked and strangers may knock. Until it is over.
    a.friends_code().unwrap();
    until("the relays are asked", || town.connections() > 0);
    until("somebody may knock", || answers(&town, &a));
    assert!(a.friends_wants_waking() > 0);
    // (A day at a time: a leap of the clock alone counts as one.)
    for n in 0..11 {
        town.pass(86_400_000);
        a.friends_set("read_marks", n % 2 == 1).unwrap();
        std::thread::sleep(Duration::from_millis(100));
    }
    until("the code is over", || !answers(&town, &a) && a.friends_wants_waking() == 0);
    until("the lines are closed", || town.relays.iter().all(|r| r.open() == 0));
    a.clean();
    b.clean();
}

#[test]
fn two_friends_from_the_first_code_to_a_shared_notebook() {
    let town = Town::new("two", 3);
    let (a, b) = (dev(&town, "Mias Laptop"), dev(&town, "Jonas Tablet"));
    befriend(&a, &b);
    assert_eq!(a.o().friends[0].nodes, [b.node_id()]);
    until("both apps were told", || a.news(|n| matches!(n, News::Friend { name, .. } if name == "Jonas")) == 1 && b.news(|n| matches!(n, News::Friend { .. })) == 1);
    assert_eq!((b.news(|n| matches!(n, News::Words { .. })), a.news(|n| matches!(n, News::Request { .. }))), (1, 1));

    // Over the relays, as they don't know where the other is.
    let m = a.say(&b, "Kommst du weiter?");
    until("it arrives", || b.texts(&a) == ["Kommst du weiter?"]);
    until("the app was told", || b.news(|n| matches!(n, News::Message { text, name, .. } if text == "Kommst du weiter?" && name == "Mia")) == 1);
    until("Mia knows", || a.stage(&b, &m) == Stage::Arrived);
    assert_eq!((b.o().unread, b.o().chats[0].unread), (1, 1));
    b.friends_read(&b.chat(&a)).unwrap();
    until("Mia knows it was read", || a.stage(&b, &m) == Stage::Read);
    assert_eq!(b.o().unread, 0);

    // Connected: straight there, and the relays hear nothing of it.
    meet(&a, &b);
    // (What was on its way to the relays before gets there first.)
    let mut before = town.lying();
    let mut since = Instant::now();
    until("the relays are quiet", || {
        if town.lying() != before {
            (before, since) = (town.lying(), Instant::now());
        }
        since.elapsed() > Duration::from_secs(2)
    });
    let m = b.say(&a, "Ja, Aufgabe 3 ist fertig");
    until("it arrives", || a.texts(&b).len() == 2);
    until("Jonas knows", || b.stage(&a, &m) == Stage::Arrived);
    assert_eq!(town.lying(), before);

    // Being there: shown to friends who may see it, and only as much as they may.
    let (pa, pb) = (a.person(), b.person());
    let seen = |d: &Dev, p: &str| d.o().friends.into_iter().find(|f| f.person == p).unwrap();
    assert!(!seen(&b, &pa).online && seen(&b, &pa).line.is_empty(), "connected, but Mia hasn't n0te open");
    a.set_now(&at("Analysis", 4)).unwrap();
    until("Jonas sees Mia", || seen(&b, &pa).online);
    assert_eq!((seen(&b, &pa).open.as_str(), seen(&b, &pa).place.as_str()), ("Analysis", ""));
    // (Which of this machine's addresses they met on is up to the machine.)
    until("the line is a direct one", || ["wifi", "direct"].contains(&seen(&b, &pa).line.as_str()));
    a.friends_rule(&pb, "see_where", true).unwrap();
    until("and where", || seen(&b, &pa).place == "Seite 4");
    // (Said again and again while somebody writes: each one is only a sign, not kept.)
    let mut said: Option<Instant> = None;
    until("Jonas sees her write", || {
        if said.is_none_or(|t| t.elapsed() > Duration::from_secs(1)) {
            said = Some(Instant::now());
            a.friends_typing(&a.chat(&b), "Seite 4").unwrap();
        }
        b.o().chats[0].typing == ["Mia"]
    });
    a.friends_set("online", false).unwrap();
    until("not any more", || !seen(&b, &pa).online && seen(&b, &pa).line.is_empty());
    assert!(seen(&b, &pa).seen > 0);
    until("they still find each other", || a.friends_nudge(&pb).unwrap());
    until("the nudge came", || b.news(|n| matches!(n, News::Nudge { name, .. } if name == "Mia")) > 0);

    // A file: offered, fetched when tapped, straight from device to device.
    let path = a.root.join("Skript.pdf");
    let bytes: Vec<u8> = (0..700_000u32).map(|i| (i.wrapping_mul(i) >> 7) as u8).collect();
    std::fs::write(&path, &bytes).unwrap();
    let f = File { name: "Skript.pdf".into(), what: "pdf".into(), pages: 12, path: path.to_string_lossy().into_owned(), ..File::default() };
    a.friends_send(&a.chat(&b), vec![Part::File { file: f }], "").unwrap();
    let file = |d: &Dev, w: &Dev| d.messages(w).iter().rev().find_map(|m| m.parts.iter().find_map(|p| if let Part::File { file } = p { Some((m.id.clone(), file.clone())) } else { None }));
    until("the offer comes", || file(&b, &a).is_some());
    let (id, f) = file(&b, &a).unwrap();
    assert_eq!((f.state, f.size, f.pages, f.path.as_str()), (FileState::Offered, 700_000, 12, ""));
    b.friends_fetch(&b.chat(&a), &id, &f.hash).unwrap();
    until("the file comes", || file(&b, &a).unwrap().1.state == FileState::Here);
    assert_eq!(std::fs::read(file(&b, &a).unwrap().1.path).unwrap(), bytes);
    until("the app was told of the file", || b.news(|n| matches!(n, News::File { state: FileState::Here, .. })) == 1);
    assert_eq!(file(&a, &b).unwrap().1.state, FileState::Here, "the sender has it anyway");

    // A shared notebook goes with an invitation of their own; the friend's rule is the limit.
    let (nb, _) = notebook(&a.root, "Analysis");
    a.friends_share(&a.chat(&b), &nb, true, "Schreib mit!").unwrap();
    let share = |d: &Dev, w: &Dev| d.messages(w).iter().rev().find_map(|m| m.parts.iter().find_map(|p| if let Part::Share { link, notebook, taken, write, .. } = p { Some((link.clone(), notebook.clone(), *taken, *write)) } else { None }));
    until("the invitation comes", || share(&b, &a).is_some());
    let (link, id, taken, write) = share(&b, &a).unwrap();
    assert_eq!((id.as_str(), taken, write), (nb.as_str(), false, true));
    b.join(&link).unwrap();
    until("he has it", || Library::open(&b.root).unwrap().load_notebook(&nb).is_ok() && share(&b, &a).unwrap().2);
    let shares = |d: &Dev, p: &str| seen(d, p).shares;
    until("Mia sees that he took it", || shares(&a, &pb).iter().any(|s| s.taken && s.write && s.notebook == nb));
    a.friends_rule(&pb, "write", false).unwrap();
    until("only reading now", || b.joined().iter().any(|j| j.role == n0te_sync::Role::Read) && !shares(&a, &pb)[0].write);

    // A note on a page: on both sides, in no notebook, gone when it is done or taken back.
    let place = Part::Place { notebook: nb.clone(), sheet: "s4".into(), at: vec![10.0, 20.0], title: "Analysis".into(), label: "Seite 4".into(), picture: vec![1, 2, 3], here: false };
    let n = a.friends_stick(&a.chat(&b), vec![place, Part::Text { text: "Vorzeichen!".into() }]).unwrap();
    until("the note is there", || b.friends_notes(&nb, "s4").len() == 1);
    until("the app was told of it", || b.news(|x| matches!(x, News::Message { notebook, sheet, .. } if *notebook == nb && sheet == "s4")) == 1);
    b.friends_done(&b.chat(&a), &n, true).unwrap();
    until("done", || a.friends_notes(&nb, "s4").iter().all(|m| m.done));
    // It is answered: found by the note, counted on it.
    let said = b.friends_send(&b.chat(&a), vec![Part::Text { text: "Stimmt, danke!".into() }], &n).unwrap();
    until("the answer", || a.friends_answers(&a.chat(&b), &n).unwrap().iter().map(|m| m.id.clone()).eq([said.clone()]));
    assert_eq!(a.friends_notes(&nb, "s4")[0].answers, 1);
    // A sign under it, with who put it there on both sides; one there isn't is refused.
    b.friends_react(&b.chat(&a), &n, "heart").unwrap();
    let signs = |d: &Dev, c: &str| d.friends_message(c, &n).unwrap().unwrap().signs.into_iter().map(|s| (s.sign, s.names, s.mine)).collect::<Vec<_>>();
    until("the sign is there", || signs(&a, &a.chat(&b)) == [("heart".to_string(), vec!["Jonas".to_string()], false)]);
    assert_eq!(signs(&b, &b.chat(&a)), [("heart".to_string(), vec!["Du".to_string()], true)]);
    assert!(b.friends_react(&b.chat(&a), &n, "rocket").is_err());
    b.friends_react(&b.chat(&a), &n, "").unwrap();
    until("and taken back", || signs(&a, &a.chat(&b)).is_empty());

    // No friends any more: what was shared is taken back, and she is out of reach.
    a.friends_block(&pb, true).unwrap();
    until("his access is gone", || b.joined().iter().all(|j| j.revoked));
    until("nothing reaches her", || !b.friends_nudge(&pa).unwrap());
    b.say(&a, "Hallo?");
    std::thread::sleep(Duration::from_millis(800));
    assert!(!a.texts(&b).contains(&"Hallo?".to_string()));
    a.clean();
    b.clean();
}

#[test]
fn own_devices_have_the_same_friends_and_guests_get_nothing_of_them() {
    let town = Town::new("own", 3);
    let (laptop, tablet, jonas, guest) = (dev(&town, "Laptop"), dev(&town, "Tablet"), dev(&town, "Jonas"), dev(&town, "Gast"));
    // A guest in a notebook, before and after.
    let (nb, _) = notebook(&laptop.root, "Analysis");
    let link = laptop.create_invite(&nb, n0te_sync::Role::ReadWrite, 0).unwrap();
    guest.join(&link).unwrap();
    befriend(&laptop, &jonas);
    laptop.say(&jonas, "Vom Laptop");
    until("it arrives", || jonas.texts(&laptop).len() == 1);

    // The tablet is paired later and has everything at once, without being asked.
    pair(&laptop, &tablet);
    until("the tablet has the friends", || tablet.o().friends.len() == 1);
    assert_eq!((tablet.person(), tablet.texts(&jonas)), (laptop.person(), vec!["Vom Laptop".to_string()]));
    until("they know each other's devices", || laptop.o().me.devices.iter().filter(|d| d.online).count() == 2);
    // From either of them, to both of them.
    tablet.say(&jonas, "Vom Tablet");
    until("it arrives", || jonas.texts(&tablet).len() == 2 && laptop.texts(&jonas).len() == 2);
    jonas.say(&laptop, "An beide");
    until("both have it", || laptop.texts(&jonas).len() == 3 && tablet.texts(&jonas).len() == 3);
    tablet.friends_read(&tablet.chat(&jonas)).unwrap();
    until("read there, read here", || laptop.o().unread == 0);

    // A file that lies on the tablet; the request goes to whichever hears of it first.
    let path = tablet.root.join("Bild.png");
    std::fs::write(&path, vec![7u8; 50_000]).unwrap();
    let f = File { name: "Bild.png".into(), what: "picture".into(), path: path.to_string_lossy().into_owned(), ..File::default() };
    tablet.friends_send(&tablet.chat(&jonas), vec![Part::File { file: f }], "").unwrap();
    let file = |d: &Dev, w: &Dev| d.messages(w).iter().find_map(|m| m.parts.iter().find_map(|p| if let Part::File { file } = p { Some((m.id.clone(), file.clone())) } else { None }));
    until("the offer comes", || file(&jonas, &laptop).is_some());
    meet(&laptop, &jonas);
    let (id, f) = file(&jonas, &laptop).unwrap();
    jonas.friends_fetch(&jonas.chat(&laptop), &id, &f.hash).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    tablet.friends_where(jonas.addr());
    jonas.friends_where(tablet.addr());
    until("the picture comes from the tablet", || file(&jonas, &laptop).unwrap().1.state == FileState::Here);

    // The guest has heard nothing, and knows nothing.
    assert!(!guest.root.join("sync/friends").exists() && guest.o() == Overview::default());
    assert_eq!(guest.news(|_| true), 0);

    // The tablet is lost: it is off the profile and stays off, although it still knows the laptop.
    laptop.remove_device(&tablet.node_id()).unwrap();
    until("one device left", || laptop.o().me.devices.len() == 1);
    until("Jonas knows", || jonas.o().friends[0].devices.len() == 1);
    jonas.say(&laptop, "Nur für dich");
    until("the laptop has it", || laptop.texts(&jonas).contains(&"Nur für dich".to_string()));
    std::thread::sleep(Duration::from_millis(500));
    assert!(!tablet.texts(&jonas).contains(&"Nur für dich".to_string()));
    for d in [laptop, tablet, jonas, guest] {
        d.clean();
    }
}

#[test]
fn unpairing_brings_nobody_back_and_takes_nobody_silently() {
    for off_already in [false, true] {
        let town = Town::new("unpair", 4);
        let (laptop, tablet, phone, jonas) = (dev(&town, "Laptop"), dev(&town, "Tablet"), dev(&town, "Handy"), dev(&town, "Jonas"));
        befriend(&laptop, &jonas);
        pair(&laptop, &tablet);
        until_all("the tablet has the friends", &[&laptop, &tablet], || tablet.person() == laptop.person());
        pair(&tablet, &phone);
        let mine = |d: &Dev| d.o().me.devices;
        let all = [&laptop, &tablet, &phone];
        until_all("all three know each other", &all, || all.iter().all(|d| mine(d).len() == 3));
        let p = mine(&laptop).into_iter().find(|x| x.name == "Handy").unwrap().id;
        let brought = || mine(&laptop).into_iter().find(|x| x.name == "Tablet").map(|t| (t.brings, t.brings_off)).unwrap_or_default();
        assert_eq!(brought(), (vec![p.clone()], vec![]));
        if off_already {
            // The tablet says that the phone is lost. The laptop is still paired with it.
            pair(&laptop, &phone);
            tablet.friends_remove_device(&p, &[], &[]).unwrap();
            until_all("the phone is off", &all, || phone.o().removed_here && mine(&laptop).len() == 2);
            let (brings, off) = brought();
            assert_eq!((brings, off.iter().map(|d| (d.id.as_str(), d.name.as_str())).collect::<Vec<_>>()), (vec![p.clone()], vec![(p.as_str(), "Handy")]));
            until("sync rests with it", || laptop.o().paused.iter().any(|q| q.id == p));
        }
        laptop.remove_device(&tablet.node_id()).unwrap();
        until_all("only the laptop is left", &all, || mine(&laptop).len() == 1 && phone.o().removed_here);
        common::a_while();
        assert!(mine(&laptop).len() == 1 && phone.o().removed_here);
        // Whoever goes along is named, once; what was off before is nothing new.
        let told = laptop.news(|n| matches!(n, News::WentWith { name, others } if name == "Tablet" && *others == ["Handy"]));
        assert_eq!((told, laptop.news(|n| matches!(n, News::WentWith { .. }))), if off_already { (0, 0) } else { (1, 1) });
        for d in [laptop, tablet, phone, jonas] {
            d.clean();
        }
    }
}

#[test]
fn own_devices_that_disagree_ask_whose_they_are() {
    let town = Town::new("doubt", 4);
    let (laptop, tablet, phone, jonas) = (dev(&town, "Laptop"), dev(&town, "Tablet"), dev(&town, "Handy"), dev(&town, "Jonas"));
    befriend(&laptop, &jonas);
    pair(&laptop, &tablet);
    until_all("the tablet has the friends", &[&laptop, &tablet, &phone], || tablet.person() == laptop.person() && laptop.o().me.devices.iter().all(|d| d.heard));
    // (Off for a moment: it doesn't hear of the phone.)
    laptop.friends_set("on", false).unwrap();
    pair(&tablet, &phone);
    let mine = |d: &Dev| d.o().me.devices;
    until_all("the phone too", &[&laptop, &tablet, &phone], || phone.person() == laptop.person() && mine(&tablet).len() == 3 && mine(&phone).len() == 3);
    let id = |name: &str| mine(&tablet).into_iter().find(|x| x.name == name).unwrap().id;
    let (l, t, p) = (id("Laptop"), id("Tablet"), id("Handy"));
    assert!(tablet.o().unclear.is_empty());
    assert!(laptop.friends_settle_devices(&[], &[]).is_err(), "nothing to settle");
    assert!(laptop.friends_remove_device(&l, &[], &[]).is_err() && laptop.friends_remove_device("x", &[], &[]).is_err());

    // The tablet is lost. What it let in goes with it: the phone hears so, also after a restart.
    assert_eq!(mine(&laptop).len(), 2);
    laptop.friends_remove_device(&t, &[], &[]).unwrap();
    laptop.friends_set("on", true).unwrap();
    until_all("Jonas knows", &[&laptop, &tablet, &phone], || jonas.o().friends[0].devices.len() == 1);
    phone.friends_start("Mia!", 0xff00_8080).unwrap(); // (something the laptop is told)
    until_all("the phone hears of it", &[&laptop, &tablet, &phone], || phone.o().removed_here && phone.news(|n| matches!(n, News::RemovedHere)) >= 1);
    let root = phone.root.clone();
    drop(phone);
    let phone = dev_with(&root, "Handy", |o| o.friends = options(&town));
    until_all("still off", &[&laptop, &tablet, &phone], || phone.o().removed_here);
    assert!(phone.o().unclear.iter().any(|d| d.id == l) && phone.o().unclear.iter().any(|d| d.id == p && d.this));

    // "The laptop and this one are mine": it goes on, and the laptop is asked too.
    phone.friends_settle_devices(&[l.clone()], &[]).unwrap();
    assert!(!phone.o().removed_here);
    until_all("the laptop asks", &[&laptop, &tablet, &phone], || laptop.o().unclear.iter().any(|d| d.id == p) && laptop.news(|n| matches!(n, News::DevicesUnclear)) >= 1);
    laptop.friends_settle_devices(&[p], &[]).unwrap();
    until_all("they agree again", &[&laptop, &tablet, &phone], || [&laptop, &phone].iter().all(|d| d.o().unclear.is_empty() && !d.o().removed_here && mine(d).len() == 2));
    assert!([&laptop, &phone].iter().all(|d| mine(d).iter().all(|x| x.id != t)), "the lost one stays off");
    for d in [laptop, tablet, phone, jonas] {
        d.clean();
    }
}

#[test]
fn what_a_lost_device_let_in_stays_if_the_user_has_it() {
    let town = Town::new("brought", 4);
    let (laptop, tablet, phone, jonas) = (dev(&town, "Laptop"), dev(&town, "Tablet"), dev(&town, "Handy"), dev(&town, "Jonas"));
    befriend(&laptop, &jonas);
    pair(&laptop, &tablet);
    until_all("the tablet has the friends", &[&laptop, &tablet, &phone], || tablet.person() == laptop.person());
    pair(&tablet, &phone);
    let mine = |d: &Dev| d.o().me.devices;
    until_all("all three know each other", &[&laptop, &tablet, &phone], || [&laptop, &tablet, &phone].iter().all(|d| mine(d).len() == 3));
    let of = |name: &str| mine(&laptop).into_iter().find(|x| x.name == name).unwrap();
    let (t, p) = (of("Tablet"), of("Handy"));
    assert_eq!((t.brings, p.brings), (vec![p.id.clone()], vec![]));
    laptop.friends_remove_device(&t.id, std::slice::from_ref(&p.id), &[]).unwrap();
    until_all("the tablet is off", &[&laptop, &tablet, &phone], || tablet.o().removed_here);
    until_all("the phone knows", &[&laptop, &tablet, &phone], || mine(&phone).len() == 2);
    until_all("Jonas too", &[&laptop, &tablet, &phone], || jonas.o().friends[0].devices.len() == 2);
    assert!(!phone.o().removed_here && phone.o().unclear.is_empty() && laptop.o().unclear.is_empty());

    // It doesn't get back in by itself, though it is still paired with the phone.
    common::a_while();
    let ids = |d: &Dev| mine(d).into_iter().map(|d| d.id).collect::<std::collections::BTreeSet<_>>();
    assert!(tablet.o().removed_here && !ids(&laptop).contains(&t.id) && ids(&laptop).len() == 2);
    assert_eq!(ids(&laptop), ids(&phone));
    // Found again, and paired anew by hand: it is back.
    laptop.remove_device(&tablet.node_id()).unwrap();
    pair(&laptop, &tablet);
    until_all("the tablet is back", &[&laptop, &tablet, &phone], || !tablet.o().removed_here && [&laptop, &tablet, &phone].iter().all(|d| mine(d).len() == 3));
    for d in [laptop, tablet, phone, jonas] {
        d.clean();
    }
}

#[test]
fn a_conversation_stays_to_be_read_after_its_friend_is_removed() {
    let town = Town::new("former", 3);
    let (a, b) = (dev(&town, "Mia"), dev(&town, "Jonas"));
    befriend(&a, &b);
    let (c, pb) = (a.chat(&b), b.person());
    a.say(&b, "Bis morgen");
    until("he has it", || b.texts(&a) == ["Bis morgen"]);
    a.friends_remove(&pb, false).unwrap();
    let row = a.o().chats.into_iter().find(|r| r.chat == c).unwrap();
    assert_eq!((row.former.as_str(), row.person.as_str(), row.group, row.title.as_str()), (pb.as_str(), "", false, "Jonas"));
    assert!(a.o().friends.is_empty());
    assert_eq!(a.friends_messages(&c, "", 9).unwrap().iter().map(|m| m.line(false)).collect::<Vec<_>>(), ["Bis morgen"]);
    assert!(a.friends_send(&c, vec![Part::Text { text: "x".into() }], "").is_err());
    a.friends_chat_delete(&c).unwrap();
    assert!(a.o().chats.is_empty() && a.friends_chat_delete(&c).is_err());
    assert!(b.friends_chat_delete(&b.chat(&a)).is_err(), "not with a friend");
    for d in [a, b] {
        d.clean();
    }
}

#[test]
fn two_devices_with_friends_each_are_a_question_for_the_user() {
    let town = Town::new("twin", 3);
    let (laptop, tablet, jonas, emma) = (dev(&town, "Laptop"), dev(&town, "Tablet"), dev(&town, "Jonas"), dev(&town, "Emma"));
    befriend(&laptop, &jonas);
    befriend(&tablet, &emma);
    pair(&laptop, &tablet);
    until("both ask", || laptop.o().twin.is_some() && tablet.o().twin.is_some());
    let t = tablet.o().twin.unwrap();
    assert_eq!((t.device.as_str(), t.device_name.as_str(), t.friends), (laptop.node_id().as_str(), "Laptop", 1));
    assert_ne!(laptop.person(), tablet.person());
    tablet.friends_use_other(&t.device).unwrap();
    until("one person now", || tablet.person() == laptop.person() && tablet.o().friends.len() == 1);
    until("no question left", || laptop.o().twin.is_none() && tablet.o().twin.is_none());
    // The old one is put aside, not lost.
    assert!(std::fs::read_dir(tablet.root.join("sync")).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("friends-old-")));
    // Nothing to lose on one side: no question.
    let phone = dev(&town, "Handy");
    phone.friends_start("Mia", 1).unwrap();
    pair(&laptop, &phone);
    until("it takes the friends", || phone.person() == laptop.person());
    for d in [laptop, tablet, jonas, emma, phone] {
        d.clean();
    }
}

#[test]
fn a_group_is_joined_by_saying_yes() {
    let town = Town::new("group", 3);
    let (a, b, c) = (dev(&town, "Mia"), dev(&town, "Jonas"), dev(&town, "Emma"));
    befriend(&a, &b);
    befriend(&a, &c);
    let (pb, pc) = (b.person(), c.person());
    let g = a.friends_group("Lerngruppe", &[pb.clone(), pc.clone()]).unwrap();
    until("both are invited", || [&b, &c].iter().all(|d| d.o().groups.iter().any(|x| x.chat == g && !x.invited.is_empty())));
    until("the app was told", || b.news(|n| matches!(n, News::Invited { title, .. } if title == "Lerngruppe")) == 1);
    let waits = |p: &str| a.o().groups[0].members.iter().any(|m| m.person == p && m.waiting);
    assert!(waits(&pb) && waits(&pc) && a.o().groups[0].members.iter().filter(|m| m.waiting).count() == 2);
    b.friends_group_accept(&g).unwrap();
    until("he isn't waited for any more", || !waits(&pb));
    c.friends_group_leave(&g).unwrap();
    until("Jonas is in", || b.o().groups.iter().any(|x| x.chat == g && x.invited.is_empty() && !x.out));
    a.friends_send(&g, vec![Part::Text { text: "Morgen um drei?".into() }], "").unwrap();
    let texts = |d: &Dev| d.friends_messages(&g, "", 9).unwrap_or_default().iter().map(|m| m.line(false)).collect::<Vec<_>>();
    until("he reads it", || texts(&b) == ["Morgen um drei?"]);
    until("Emma is out", || a.o().groups[0].members.iter().all(|m| m.person != pc || m.leaving));
    assert!(texts(&c).is_empty());
    // The study room: one timer and one list for all, and no message of it.
    let room = |d: &Dev| d.o().groups.into_iter().find(|x| x.chat == g).and_then(|x| x.study);
    assert_eq!(room(&a), Some(Study::default()), "nothing in it yet");
    assert_eq!(room(&c), None, "Emma isn't in the group");
    // (A message can be read a moment before the app is told of it.)
    let news = 1;
    until("told of the message", || b.news(|n| matches!(n, News::Message { .. })) == news);
    a.friends_study_timer(&g, "start", 1500).unwrap();
    let t = a.friends_study_task(&g, "", "Aufgabe 1", "", false).unwrap();
    until("Jonas sees both", || room(&b).is_some_and(|s| s.timer.running && s.tasks.len() == 1));
    let (s, now) = (room(&b).unwrap(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64);
    assert_eq!((s.timer.total, s.timer.by.as_str(), s.tasks[0].id.as_str(), s.tasks[0].text.as_str(), s.tasks[0].person.as_str()), (1500, "Mia", t.as_str(), "Aufgabe 1", ""));
    assert!((1400..=1500).contains(&s.timer.left) && (now + 1_400_000..=now + 1_510_000).contains(&s.timer.until));
    b.friends_study_task(&g, &t, "Aufgabe 1", &pb, false).unwrap();
    until("Mia sees who does it", || room(&a).unwrap().tasks[0].name == "Jonas");
    a.friends_study_task(&g, &t, "Aufgabe 1", &pb, true).unwrap();
    b.friends_study_timer(&g, "pause", 0).unwrap();
    until("both know", || [&a, &b].iter().all(|d| room(d).is_some_and(|s| !s.timer.running && s.timer.until == 0 && s.timer.left > 1400 && s.tasks[0].done && s.tasks[0].done_by == "Mia" && s.tasks[0].name == "Jonas")));
    b.friends_study_timer(&g, "start", 0).unwrap();
    until("it goes on", || room(&a).unwrap().timer.running);
    a.friends_study_timer(&g, "reset", 0).unwrap();
    a.friends_study_task_delete(&g, &t).unwrap();
    until("the room is empty", || [&a, &b].iter().all(|d| room(d) == Some(Study::default())));
    assert!(a.friends_study_task(&g, &t, "Aufgabe 1", "", false).is_err(), "it is gone");
    assert!(a.friends_study_task(&g, "", " ", "", false).is_err() && a.friends_study_timer(&g, "start", 90_000).is_err() && a.friends_study_timer(&g, "x", 1).is_err());
    assert!(c.friends_study_timer(&g, "start", 60).is_err());
    assert_eq!(b.news(|n| matches!(n, News::Message { .. })), news, "nothing to notify of");

    // Muted here: said with the news, not counted, nobody else hears of it.
    assert_eq!(b.o().unread, 1);
    b.friends_chat_quiet(&g, true).unwrap();
    assert!(b.o().unread == 0 && b.o().chats.iter().any(|c| c.chat == g && c.quiet && c.unread == 1));
    a.friends_send(&g, vec![Part::Text { text: "Oder um vier?".into() }], "").unwrap();
    until("told quietly", || b.news(|n| matches!(n, News::Message { quiet: true, text, .. } if text == "Oder um vier?")) == 1);
    assert!(a.o().chats.iter().all(|c| !c.quiet));
    b.friends_chat_quiet(&g, false).unwrap();
    assert_eq!(b.o().unread, 2);
    b.friends_group_delete(&g).unwrap();
    until("it is gone", || b.o().groups.iter().all(|x| x.chat != g));
    for d in [a, b, c] {
        d.clean();
    }
}

/// How long the sync of a new notebook from one to the other takes.
fn sync_time(a: &Dev, b: &Dev, title: &str) -> Duration {
    let t = Instant::now();
    let (nb, _) = notebook(&a.root, title);
    a.notify_local_change(&nb);
    until("the notebook is there", || Library::open(&b.root).unwrap().load_notebook(&nb).is_ok());
    t.elapsed()
}

#[test]
fn trouble_with_friends_never_reaches_the_notebooks() {
    let town = Town::new("trouble", 2);
    let t = Instant::now();
    let mut a = dev(&town, "Laptop");
    let start = t.elapsed();
    let (b, jonas) = (dev(&town, "Tablet"), dev(&town, "Jonas"));
    pair(&a, &b);
    befriend(&a, &jonas);
    until("the tablet has them", || b.o().friends.len() == 1);
    meet(&a, &jonas);
    let normal = sync_time(&a, &b, "Vorher");

    // Friends hang on both: notebooks sync as ever, pages open at once, the app's calls return.
    let chat = jonas.chat(&a);
    a.friends_hang(Duration::from_secs(12));
    b.friends_hang(Duration::from_secs(12));
    std::thread::sleep(Duration::from_millis(100));
    let t = Instant::now();
    jonas.friends_send(&chat, vec![Part::Text { text: "Kommt später".into() }], "").unwrap();
    assert!(sync_time(&a, &b, "Währenddessen") < normal + Duration::from_secs(3));
    let page = Instant::now();
    for _ in 0..20 {
        a.friends_notes("nb", "s");
    }
    a.set_now(&at("Analysis", 1)).unwrap();
    a.network_change();
    a.set_metered(false);
    assert!(page.elapsed() < Duration::from_secs(2), "{:?}", page.elapsed());
    assert!(t.elapsed() < Duration::from_secs(12), "the friends must still hang here");
    until("friends come back by themselves", || a.texts(&jonas).contains(&"Kommt später".to_string()));

    // Its files are broken: everything else starts and goes on, and it says what is wrong.
    let root = a.root.clone();
    a.e.shutdown();
    drop(a);
    let person = root.join("sync/friends/person");
    for f in std::fs::read_dir(&person).unwrap().flatten().filter(|f| f.path().is_file()) {
        std::fs::write(f.path(), b"broken").unwrap();
    }
    let t = Instant::now();
    let a = dev_with(&root, "Laptop", |o| o.friends = options(&town));
    assert!(t.elapsed() < start + Duration::from_secs(2), "{:?}, else {start:?}", t.elapsed());
    until("they find each other", || a.devices().iter().any(|d| d.online));
    sync_time(&a, &b, "Danach");
    until("it says so", || a.o().trouble == "key");
    let o = a.o();
    assert!(o.ready && o.friends.is_empty());
    assert!(a.friends_code().is_err() && a.friends_notes("nb", "s").is_empty());
    // Starting anew brings the friends back from the tablet, once the user has paired the two
    // again: a lost device could ask for the same.
    a.friends_forget().unwrap();
    until("nothing is wrong any more", || a.o().trouble.is_empty());
    common::a_while();
    assert!(a.o().friends.is_empty() && b.o().me.devices.len() == 2);
    pair(&b, &a);
    until_all("they are back", &[&a, &b], || a.o().friends.len() == 1 && a.o().trouble.is_empty());
    for d in [a, b, jonas] {
        d.clean();
    }
}

#[test]
fn nothing_waits_for_a_system_that_is_slow_to_open_connections() {
    let town = Town::new("slow", 2);
    let r = root(&town, "langsam");
    let (nb, _) = notebook(&r, "Analysis");
    let t = Instant::now();
    let a = dev_with(&r, "Langsam", |o| {
        o.slow_line = Duration::from_secs(4);
        o.friends = options(&town);
    });
    // The device knows who it is, copies are kept, friends can begin.
    assert_eq!(a.node_id().len(), 64);
    a.checkpoint();
    a.set_now(&at("Analysis", 1)).unwrap();
    a.friends_start("Mia", 1).unwrap();
    a.friends_code().unwrap();
    assert!(a.o().ready && !a.status().node_id.is_empty());
    assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
    // Then everything is as always, also what was wanted before.
    let b = dev(&town, "Tablet");
    pair(&a, &b);
    until("the notebook is there", || Library::open(&b.root).unwrap().load_notebook(&nb).is_ok());
    assert!(answers(&town, &a), "the code was made before");
    // Closing doesn't wait either.
    let c = dev_with(&root(&town, "kurz"), "Kurz", |o| o.slow_line = Duration::from_secs(60));
    let t = Instant::now();
    c.clean();
    assert!(t.elapsed() < Duration::from_secs(3));
    a.clean();
    b.clean();
}

#[test]
fn a_system_that_refuses_connections_is_reported_and_tried_again() {
    let town = Town::new("refused", 2);
    let r = root(&town, "ohne");
    let a = dev_with(&r, "Ohne", |o| {
        o.fail_line = 2;
        o.friends = options(&town);
    });
    let said = || a.told.lock().unwrap().iter().filter(|e| matches!(e, Event::SyncError { message } if message.starts_with("Verbindungen gehen gerade nicht"))).count();
    until("it is said", || said() == 1);
    // Everything that needs no connection goes on: copies, the list of devices, friends.
    let (nb, _) = notebook(&r, "Analysis");
    a.notify_local_change(&nb);
    assert!(a.checkpoint().failed.is_empty());
    assert!(a.status().devices.is_empty());
    a.friends_start("Mia", 1).unwrap();
    assert!(a.o().ready);
    // The third try works, and nothing is missing: other devices come in and out.
    let b = dev(&town, "Tablet");
    pair(&a, &b);
    until("the notebook is there", || Library::open(&b.root).unwrap().load_notebook(&nb).is_ok());
    until("friends too", || b.o().ready);
    assert_eq!(said(), 1, "said once, not with every try");
    a.clean();
    b.clean();
}

#[test]
fn an_older_n0te_on_the_other_side_is_left_alone() {
    let town = Town::new("older", 2);
    let (a, old) = (dev(&town, "Laptop"), dev_with(&root(&town, "alt"), "Alt", |o| o.like_048 = true));
    pair(&a, &old);
    a.friends_start("Mia", 1).unwrap();
    a.friends_code().unwrap();
    sync_time(&a, &old, "Analysis");
    std::thread::sleep(Duration::from_millis(500));
    assert!(!old.root.join("sync/friends").exists());
    assert_eq!((a.o().me.devices.len(), old.devices().iter().filter(|d| d.online).count()), (1, 1));
    a.clean();
    old.clean();
}

#[test]
fn asleep_nothing_is_open_and_a_look_brings_what_came() {
    let town = Town::new("asleep", 3);
    let mut o = options(&town);
    o.asleep = true;
    let (a, b) = (dev(&town, "Laptop"), dev_with(&root(&town, "handy"), "Handy", |x| x.friends = o.clone()));
    b.friends_awake(true);
    befriend(&a, &b);
    meet(&a, &b);
    b.friends_awake(false);
    until("he is gone", || !a.friends_nudge(&b.person()).unwrap());
    until("and the lines with him", || !b.friends_nudge(&a.person()).unwrap());
    let m = a.say(&b, "Bist du da?");
    until("it lies ready", || a.stage(&b, &m) == Stage::Ready);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(b.texts(&a), Vec::<String>::new());
    assert!(b.friends_wants_waking() >= 600);
    let r = b.friends_round(Duration::from_secs(20));
    assert!(r.finished && r.again > 0);
    until("it came with the look", || b.texts(&a) == ["Bist du da?"]);
    until("the app was told", || b.news(|n| matches!(n, News::Message { .. })) == 1);

    // n0te isn't running at all: the same without the engine.
    let (chat, r) = (a.chat(&b), b.root.clone());
    drop(b);
    a.friends_send(&chat, vec![Part::Text { text: "Und jetzt?".into() }], "").unwrap();
    until("it lies ready", || a.friends_messages(&chat, "", 1).unwrap()[0].sent.as_ref().unwrap().stage == Stage::Ready);
    let got = n0te_sync::friends_alone(&r, &o, Duration::from_secs(20));
    assert!(got.news.iter().any(|n| matches!(n, News::Message { text, name, .. } if text == "Und jetzt?" && name == "Mia")), "{got:?}");
    assert!(got.finished && got.again > 0);
    let b = dev_with(&r, "Handy", |x| x.friends = o.clone());
    until("it is there", || b.o().friends.len() == 1);
    assert_eq!(b.texts(&a), ["Bist du da?", "Und jetzt?"]);
    // While n0te is open it isn't done twice.
    assert!(n0te_sync::friends_alone(&r, &o, Duration::from_secs(5)).news.is_empty());
    // Who has nobody costs nothing.
    assert_eq!(n0te_sync::friends_alone(&root(&town, "nobody"), &o, Duration::from_secs(5)), Default::default());
    a.clean();
    b.clean();
}

#[test]
fn drive_takes_a_file_when_they_are_never_there_at_the_same_time() {
    let town = Town::new("drive", 3);
    let (a, b) = (dev_with(&root(&town, "a"), "Laptop", |o| o.friends = FriendsOptions { store: Some(Arc::new(Account(town.cloud.clone(), "Mia".into()))), ..options(&town) }), dev(&town, "Tablet"));
    befriend(&a, &b);
    until("the Drive is there", || a.o().ways.drive_linked && !b.o().ways.drive_linked);
    let path = a.root.join("Seiten.n0te");
    std::fs::write(&path, vec![3u8; 300_000]).unwrap();
    a.friends_send(&a.chat(&b), vec![Part::File { file: File { name: "Seiten.n0te".into(), what: "sheets".into(), path: path.to_string_lossy().into_owned(), ..File::default() } }], "").unwrap();
    let file = || b.messages(&a).iter().find_map(|m| m.parts.iter().find_map(|p| if let Part::File { file } = p { Some((m.id.clone(), file.clone())) } else { None }));
    until("the offer comes", || file().is_some());
    let (id, f) = file().unwrap();
    assert_eq!(town.cloud.names().len(), 0, "nothing lies there before somebody wants it");
    b.friends_fetch(&b.chat(&a), &id, &f.hash).unwrap();
    until("the file comes", || file().unwrap().1.state == FileState::Here);
    assert_eq!(std::fs::read(file().unwrap().1.path).unwrap(), vec![3u8; 300_000]);
    until("and is cleared away", || town.cloud.names().is_empty());
    a.clean();
    b.clean();
}

/// A signed-in cloud that is memory.
fn with_cloud(town: &Town, root: &Path, name: &str, mem: &Arc<n0te_cloud::backend::Mem>) -> Dev {
    std::fs::create_dir_all(root.join("cloud")).unwrap();
    if !root.join("cloud/cloud.json").exists() {
        let settings = serde_json::json!({
            "accounts": [{ "id": "google-1", "kind": "google", "label": "x", "token": { "access": "x", "refresh": "y", "expires": 4_000_000_000u64 } }],
            "pull_every_s": 15, "push_after_s": 0, "last_version": env!("CARGO_PKG_VERSION"),
        });
        std::fs::write(root.join("cloud/cloud.json"), settings.to_string()).unwrap();
    }
    let m = mem.clone();
    dev_with(root, name, |o| {
        o.friends = options(town);
        o.cloud_backends = Some(Arc::new(move |_, _| Ok(m.clone() as Arc<dyn n0te_cloud::backend::Backend>)));
    })
}

/// Every own device can open the vault, a lost one too, and whoever has the profile is the person.
#[test]
fn the_profile_never_lies_in_the_cloud_and_old_copies_go() {
    let town = Town::new("vault", 3);
    let mem = Arc::new(n0te_cloud::backend::Mem::new());
    let put = |p: &str| n0te_cloud::backend::Backend::put(&*mem, p, b"x").unwrap();
    let friends = || mem.paths().into_iter().filter(|p| p.starts_with("friends/")).collect::<Vec<_>>();
    let cmd = |d: &Dev, args: &[&str]| d.cloud_command(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap();
    let state = |d: &Dev| cmd(d, &["status"])["accounts"][0].clone();
    // As a test version left it. Letters to friends lie beside it.
    let (copy, letter) = ("0123456789abcdef0123456789abcdef", "friends/letter");
    for p in [&format!("friends/{copy}.h"), &format!("friends/{copy}.f"), letter] {
        put(p);
    }
    let (a, b) = (with_cloud(&town, &root(&town, "a"), "Laptop", &mem), dev(&town, "Jonas"));
    until("the cloud is there", || state(&a)["state"] == "ok");
    befriend(&a, &b);
    until("the copy is gone", || friends() == [letter]);
    cmd(&a, &["protect", "google-1", "prepare"]);
    cmd(&a, &["protect", "google-1", "on"]);
    until("it is protected", || state(&a)["protected"] == true && state(&a)["protecting"] == "");
    a.say(&b, "Heb das nicht auf");
    until("it arrives", || b.texts(&a).len() == 1);
    common::a_while();
    assert_eq!(friends(), [letter]);
    a.clean();
    b.clean();
}

fn endpoint(d: &Dev) -> [u8; 32] {
    data_encoding::HEXLOWER.decode(d.node_id().as_bytes()).unwrap().try_into().unwrap()
}

/// A device in the list only claims its address. One that a lost device let in with the laptop's
/// goes with it, and the laptop itself is left alone.
#[test]
fn an_address_that_is_only_claimed_keeps_nobody_and_harms_nobody() {
    let town = Town::new("puppet", 4);
    let (tablet, laptop, phone, jonas) = (dev(&town, "Tablet"), dev(&town, "Laptop"), dev(&town, "Handy"), dev(&town, "Jonas"));
    befriend(&tablet, &jonas);
    pair(&tablet, &phone);
    let mine = |d: &Dev| d.o().me.devices;
    until_all("the phone is on it", &[&tablet, &phone], || mine(&tablet).len() == 2 && mine(&phone).len() == 2);
    // While the phone is off the laptop comes, and the phone lets in one with its address. (If it
    // knew the laptop, that one would go for it, as after installing n0te anew.)
    let folder = phone.root.clone();
    drop(phone);
    pair(&tablet, &laptop);
    until_all("the laptop too", &[&tablet, &laptop], || mine(&tablet).len() == 3 && mine(&laptop).len() == 3);
    let (at, l) = (endpoint(&laptop), mine(&laptop).into_iter().find(|d| d.this).unwrap().id);
    {
        let mut p = n0te_friends::Friends::open(&folder.join("sync/friends/person"), Box::new(n0te_friends::OsRandom)).unwrap();
        let (now, mut rng) = (common::real_now(), n0te_friends::OsRandom);
        p.add_device(&n0te_friends::NewDevice::new(at, "Laptop", &mut rng).entry(now), &at, now).unwrap();
    }
    let phone = dev_with(&folder, "Handy", |o| o.friends = options(&town));
    until_all("the puppet is on the list", &[&tablet, &laptop, &phone], || mine(&tablet).len() == 4);

    tablet.remove_device(&phone.node_id()).unwrap();
    until_all("both are off", &[&tablet, &laptop, &phone], || mine(&tablet).len() == 2 && jonas.o().friends[0].devices.len() == 2);
    common::a_while();
    let o = tablet.o();
    assert!(o.me.devices.iter().any(|d| d.id == l), "the real one stays");
    assert!(o.paused.is_empty(), "{:?}", o.paused);
    // Told until it was read.
    let told = o.removed.iter().map(|r| (r.name.as_str(), r.others.clone(), r.unpaired, r.cloud)).collect::<Vec<_>>();
    assert_eq!(told, [("Handy", vec!["Laptop".to_string()], true, false)]);
    tablet.friends_removed_read(&o.removed[0].id).unwrap();
    assert!(tablet.o().removed.is_empty());
    sync_time(&laptop, &tablet, "Weiter wie immer");
    sync_time(&tablet, &laptop, "Und zurück");
    for d in [tablet, laptop, phone, jonas] {
        d.clean();
    }
}

/// Taken off here: its pairing ends here at once. The others only ask, as a lost device that is
/// still on the list could say the same of an honest one. Meanwhile nothing goes there, and
/// nothing is lost.
#[test]
fn sync_rests_with_a_device_another_one_took_off_until_the_user_says() {
    let town = Town::new("rests", 4);
    let (tablet, laptop, phone, jonas) = (dev(&town, "Tablet"), dev(&town, "Laptop"), dev(&town, "Handy"), dev(&town, "Jonas"));
    befriend(&tablet, &jonas);
    pair(&tablet, &laptop);
    pair(&tablet, &phone);
    let mine = |d: &Dev| d.o().me.devices;
    until_all("all know each other", &[&tablet, &laptop, &phone], || [&tablet, &laptop, &phone].iter().all(|d| mine(d).len() == 3));
    let id = |name: &str| mine(&tablet).into_iter().find(|x| x.name == name).unwrap().id;
    let (l, t, p) = (id("Laptop"), id("Tablet"), id("Handy"));
    let (n_tablet, n_laptop, n_phone) = (tablet.node_id(), laptop.node_id(), phone.node_id());
    let paired = |d: &Dev, n: &str| d.devices().iter().any(|x| x.id == n);
    sync_time(&laptop, &tablet, "Vorher");

    // The phone is lost, and its finder takes the laptop off.
    phone.friends_remove_device(&l, &[], &[]).unwrap();
    until_all("the tablet asks", &[&tablet, &laptop, &phone], || tablet.o().paused.iter().any(|q| q.id == l && q.name == "Laptop" && q.by == "Handy"));
    until("and says so, once", || tablet.news(|n| matches!(n, News::Paused { name, .. } if name == "Laptop")) == 1);
    until("the laptop knows", || laptop.o().removed_here);
    assert!(paired(&tablet, &n_laptop) && paired(&laptop, &n_tablet) && laptop.o().paused.is_empty());
    let (nb1, _) = notebook(&laptop.root, "Vom Laptop");
    laptop.notify_local_change(&nb1);
    let (nb2, _) = notebook(&tablet.root, "Vom Tablet");
    tablet.notify_local_change(&nb2);
    let has = |d: &Dev, nb: &str| Library::open(&d.root).unwrap().load_notebook(nb).is_ok();
    common::a_while();
    // (Not after a restart either.)
    // (One of them: only the network's lookup would find both at a new address.)
    let root = tablet.root.clone();
    drop(tablet);
    let tablet = dev_with(&root, "Tablet", |o| o.friends = options(&town));
    assert_eq!(tablet.o().paused.len(), 1);
    std::thread::sleep(Duration::from_secs(3));
    assert!(!has(&tablet, &nb1) && !has(&laptop, &nb2) && !tablet.devices().iter().any(|d| d.id == n_laptop && d.online));
    assert!(tablet.friends_paused_answer(&l, false).is_err(), "no needs the whole list");

    // "The laptop and this one are mine", on both: the notes come, and the finder is out.
    tablet.friends_settle_devices(&[l.clone()], &[p.clone()]).unwrap();
    laptop.friends_settle_devices(&[t.clone()], &[]).unwrap();
    until_all("they agree", &[&tablet, &laptop, &phone], || [&tablet, &laptop].iter().all(|d| d.o().unclear.is_empty() && !d.o().removed_here && mine(d).len() == 2 && d.o().paused.is_empty()));
    until("nothing is lost", || has(&tablet, &nb1) && has(&laptop, &nb2));
    until("the phone is unpaired", || !paired(&tablet, &n_phone));
    assert!(mine(&tablet).iter().all(|d| d.id != p) && paired(&laptop, &n_tablet));
    // (Its own word doesn't reach anybody any more.)
    for d in [tablet, laptop, phone, jonas] {
        d.clean();
    }
}

#[test]
fn a_device_taken_off_here_is_unpaired_and_yes_ends_it_elsewhere() {
    let town = Town::new("off", 4);
    let (tablet, laptop, phone, jonas) = (dev(&town, "Tablet"), dev(&town, "Laptop"), dev(&town, "Handy"), dev(&town, "Jonas"));
    befriend(&tablet, &jonas);
    pair(&tablet, &laptop);
    pair(&tablet, &phone);
    pair(&laptop, &phone);
    let mine = |d: &Dev| d.o().me.devices;
    until_all("all know each other", &[&tablet, &laptop, &phone], || [&tablet, &laptop, &phone].iter().all(|d| mine(d).len() == 3));
    let p = mine(&tablet).into_iter().find(|x| x.name == "Handy").unwrap().id;
    let n = phone.node_id();
    tablet.friends_remove_device(&p, &[], &[]).unwrap();
    until("it is unpaired", || !tablet.devices().iter().any(|d| d.id == n));
    until("told", || tablet.o().removed.iter().any(|r| r.id == p && r.unpaired && r.others.is_empty()));
    assert!(tablet.o().paused.is_empty());
    until_all("the laptop asks", &[&tablet, &laptop, &phone], || laptop.o().paused.iter().any(|q| q.id == p));
    assert!(laptop.devices().iter().any(|d| d.id == n));
    // It is off itself: it unpairs nobody.
    until("the phone knows", || phone.o().removed_here);
    assert_eq!(phone.devices().len(), 2);
    laptop.friends_paused_answer(&p, true).unwrap();
    until("ended there too", || !laptop.devices().iter().any(|d| d.id == n) && laptop.o().paused.is_empty());
    assert!(laptop.friends_paused_answer(&p, true).is_err());
    sync_time(&laptop, &tablet, "Zu zweit");
    for d in [tablet, laptop, phone, jonas] {
        d.clean();
    }
}

/// Changes a stopped device's profile, as if it had been offline meanwhile.
fn offline(town: &Town, d: Dev, name: &str, f: impl FnOnce(&mut n0te_friends::Friends, u64)) -> Dev {
    let root = d.root.clone();
    drop(d);
    {
        let mut p = n0te_friends::Friends::open(&root.join("sync/friends/person"), Box::new(n0te_friends::OsRandom)).unwrap();
        f(&mut p, common::real_now());
    }
    dev_with(&root, name, |o| o.friends = options(town))
}

/// The user takes the lost phone off on the tablet, and its finder the tablet, whoever is first:
/// while the laptop asks, the phone gets no more notes. (The reviewer's s1 and s2.)
#[test]
fn a_finder_who_is_quicker_gets_no_more_notes_either() {
    for finder_first in [true, false] {
        let town = Town::new("quicker", 4);
        let (tablet, laptop, phone, jonas) = (dev(&town, "Tablet"), dev(&town, "Laptop"), dev(&town, "Handy"), dev(&town, "Jonas"));
        befriend(&tablet, &jonas);
        pair(&tablet, &laptop);
        pair(&tablet, &phone);
        pair(&laptop, &phone);
        let mine = |d: &Dev| d.o().me.devices;
        until_all("all know each other", &[&tablet, &laptop, &phone], || [&tablet, &laptop, &phone].iter().all(|d| mine(d).len() == 3));
        let id = |name: &str| mine(&laptop).into_iter().find(|x| x.name == name).unwrap().id;
        let (l, t, p) = (id("Laptop"), id("Tablet"), id("Handy"));
        let rests = |x: &str| laptop.o().paused.iter().any(|q| q.id == x);
        let of = |f: &n0te_friends::Friends, x: &str| f.my_card().devices.iter().find(|d| d.id.to_string() == x).unwrap().id;
        let (tablet, phone) = if finder_first {
            let tablet = offline(&town, tablet, "Tablet", |f, now| {
                f.remove_device(&of(f, &p), &[], now).unwrap();
                phone.friends_remove_device(&t, std::slice::from_ref(&l), &[]).unwrap();
                until("the laptop heard the finder", || rests(&t));
            });
            (tablet, phone)
        } else {
            let phone = offline(&town, phone, "Handy", |f, now| {
                f.remove_device(&of(f, &t), &[of(f, &l)], now).unwrap();
                tablet.friends_remove_device(&p, &[], &[]).unwrap();
                until("the laptop heard the user", || rests(&p));
            });
            (tablet, phone)
        };
        until_all("the laptop rests with the phone", &[&tablet, &laptop, &phone], || rests(&p));
        common::a_while();
        let (nb, _) = notebook(&laptop.root, "Nach dem Verlust");
        laptop.notify_local_change(&nb);
        let has = |d: &Dev| Library::open(&d.root).unwrap().load_notebook(&nb).is_ok();
        std::thread::sleep(Duration::from_secs(5));
        assert!(rests(&p) && !has(&phone));
        if finder_first {
            // The user answers, on both. Of the phone the laptop wasn't told: it asks once more.
            assert!(!laptop.o().unclear.is_empty());
            laptop.friends_settle_devices(std::slice::from_ref(&t), &[]).unwrap();
            until("one question is left", || laptop.o().paused.iter().map(|q| q.id.clone()).eq([p.clone()]));
            let n = phone.node_id();
            assert!(laptop.devices().iter().any(|d| d.id == n));
            if tablet.o().removed_here || !tablet.o().unclear.is_empty() || !tablet.o().paused.is_empty() {
                tablet.friends_settle_devices(std::slice::from_ref(&l), std::slice::from_ref(&p)).unwrap();
            }
            until_all("both are back", &[&tablet, &laptop, &phone], || [&tablet, &laptop].iter().all(|d| mine(d).len() == 2 && !d.o().removed_here && d.o().unclear.is_empty()));
            until("the notes go on", || has(&tablet));
            laptop.friends_paused_answer(&p, true).unwrap();
            until("and the phone is unpaired", || !laptop.devices().iter().any(|d| d.id == n) && laptop.o().paused.is_empty());
            assert!(!has(&phone));
        }
        for d in [tablet, laptop, phone, jonas] {
            d.clean();
        }
    }
}
