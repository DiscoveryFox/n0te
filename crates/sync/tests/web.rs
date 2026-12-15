//! A browser page shared with guests (0.48): announcement, pictures (also through the laptop
//! when the tablet shares), input only from guests with write rights, slow viewers get the
//! newest picture instead of a queue. Real engines on localhost (no relays, no lookup).

use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use iroh::endpoint::presets;
use iroh::{Endpoint, RelayMode, SecretKey};
use n0te_core::notebook::{Background, SheetSpec};
use n0te_core::store::Library;
use n0te_core::webshare::{Button, Key, Mods, Page, Phase, WebInput};
use n0te_sync::proto::{self, ALPN, Auth, Live, Msg, SignedInvite};
use n0te_sync::{Engine, EngineOptions, Event, Role};

fn root(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("n0te-sync-web-{tag}-{}-{}", std::process::id(), n0te_core::ids::new_id(21)))
}

fn engine(root: &Path, name: &str) -> Engine {
    let mut o = EngineOptions::new(name);
    o.local_only = true;
    // Guests here talk like 0.48: in the notebook while connected (no app says it has it open).
    o.like_048 = true;
    Engine::start(root, o).expect("engine")
}

/// A guest that sends what its read-only invite doesn't allow (the owner must refuse).
fn pushy_guest(root: &Path, name: &str) -> Engine {
    let mut o = EngineOptions::new(name);
    o.local_only = true;
    o.guest_ignores_role = true;
    o.like_048 = true;
    Engine::start(root, o).expect("engine")
}

fn wait(what: &str, mut f: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        if f() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("timed out waiting for: {what}");
}

fn wait_event(rx: &Receiver<Event>, what: &str, f: impl Fn(&Event) -> bool) -> Event {
    let deadline = Instant::now() + Duration::from_secs(20);
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        if let Ok(e) = rx.recv_timeout(left)
            && f(&e)
        {
            return e;
        }
    }
    panic!("timed out waiting for event: {what}");
}

/// Nothing like `f` comes within a moment.
fn none_of(rx: &Receiver<Event>, what: &str, f: impl Fn(&Event) -> bool) {
    std::thread::sleep(Duration::from_millis(600));
    let bad: Vec<Event> = rx.try_iter().filter(|e| f(e)).collect();
    assert!(bad.is_empty(), "{what}: {bad:?}");
}

fn notebook(root: &Path, title: &str) -> String {
    let lib = Library::open(root).unwrap();
    let nb = lib.create_notebook(title).unwrap();
    nb.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
    lib.save_notebook(&nb).unwrap();
    nb.id()
}

fn pair(a: &Engine, b: &Engine) {
    let code = a.pair_code().unwrap();
    b.accept_pair(&code).unwrap();
    wait("both online", || a.devices().iter().any(|d| d.online) && b.devices().iter().any(|d| d.online));
}

fn page() -> Page {
    Page { url: "https://example.org/wiki".into(), title: "Beispiel".into(), w: 1600, h: 2000 }
}

/// A JPEG-ish picture of `n` bytes, told apart by `tag`.
fn jpeg(tag: u8, n: usize) -> Vec<u8> {
    let mut v = vec![tag; n];
    v[..2].copy_from_slice(&[0xFF, 0xD8]);
    v
}

/// A finger at (`x`, `y`) page px.
fn tap(phase: Phase, x: f32, y: f32) -> WebInput {
    WebInput::Pointer { phase, x, y, button: Button::Left, mods: Mods::NONE }
}

fn is_share(on: bool) -> impl Fn(&Event) -> bool {
    move |e| matches!(e, Event::WebShare { on: o, .. } if *o == on)
}

#[test]
fn a_page_the_owner_shares_reaches_its_guests_and_only_writers_can_use_it() {
    let (ro, rw, rr) = (root("own-o"), root("own-w"), root("own-r"));
    let owner = engine(&ro, "Laptop");
    owner.set_names(None, Some("Alex"));
    let nb = notebook(&ro, "Recherche");
    let owner_events = owner.events().unwrap();
    let writer = engine(&rw, "Mia");
    let reader = pushy_guest(&rr, "Ben");
    let (writer_events, reader_events) = (writer.events().unwrap(), reader.events().unwrap());
    writer.join(&owner.create_invite(&nb, Role::ReadWrite, 0).unwrap()).unwrap();
    reader.join(&owner.create_invite(&nb, Role::Read, 0).unwrap()).unwrap();
    wait("both guests in", || owner.status().guests.len() == 2);

    // Shared: both hear of it, with the address, the size and who shares.
    owner.web_share(&nb, Some(page()));
    for (rx, who) in [(&writer_events, "writer"), (&reader_events, "reader")] {
        let e = wait_event(rx, who, is_share(true));
        assert!(matches!(&e, Event::WebShare { notebook, url, w: 1600, h: 2000, by, .. } if *notebook == nb && url == "https://example.org/wiki" && by == "Alex"), "{e:?}");
    }
    // Pictures go only to those who watch.
    owner.web_frame(&nb, 640, 800, jpeg(1, 5000));
    none_of(&writer_events, "a picture before watching", |e| matches!(e, Event::WebFrame { .. }));
    writer.web_watch(&nb, true);
    reader.web_watch(&nb, true);
    // The newest at once for a new viewer, then the next ones.
    for (rx, who) in [(&writer_events, "writer"), (&reader_events, "reader")] {
        let e = wait_event(rx, who, |e| matches!(e, Event::WebFrame { .. }));
        assert!(matches!(&e, Event::WebFrame { w: 640, h: 800, jpeg, seq: 1, .. } if jpeg.len() == 5000 && jpeg[3] == 1), "{who}: {e:?}");
    }
    wait("two watch", || owner.web_shared(&nb).is_some_and(|w| w.watchers == 2));
    owner.web_frame(&nb, 640, 800, jpeg(2, 7000));
    wait_event(&writer_events, "the next picture", |e| matches!(e, Event::WebFrame { seq: 2, jpeg, .. } if jpeg[3] == 2));

    // The writer taps (outside the page: clamped) and types; the owner's app gets it.
    assert!(writer.web_input(&nb, tap(Phase::Down, 5000.0, 10.0)));
    let e = wait_event(&owner_events, "the writer's tap", |e| matches!(e, Event::WebInput { .. }));
    assert!(matches!(&e, Event::WebInput { notebook, guest, input: WebInput::Pointer { phase: Phase::Down, x, y, .. } } if *x == 1599.0 && *y == 10.0 && *notebook == nb && *guest == writer.node_id()), "{e:?}");
    writer.web_input(&nb, WebInput::Text("Hallo".into()));
    wait_event(&owner_events, "the writer's text", |e| matches!(e, Event::WebInput { input: WebInput::Text(text), .. } if text == "Hallo"));
    // Paste would show the owner's clipboard, control characters could steer a terminal page: dropped.
    writer.web_input(&nb, WebInput::Key { key: Key::Char('v'), down: true, mods: Mods { ctrl: true, ..Mods::NONE } });
    writer.web_input(&nb, WebInput::Text("a\u{1b}[2J".into()));
    none_of(&owner_events, "a paste or control characters", |e| matches!(e, Event::WebInput { input: WebInput::Key { .. } | WebInput::Text(_), .. }));

    // The reader watches but may not use it (its own engine is told to send anyway).
    assert!(reader.web_input(&nb, tap(Phase::Down, 10.0, 10.0)));
    none_of(&owner_events, "the reader's input", |e| matches!(e, Event::WebInput { .. }));
    // A guest with write rights whose engine knows better doesn't even send for a read-only invite.
    let r2 = root("own-r2");
    let polite = engine(&r2, "Lea");
    polite.join(&owner.create_invite(&nb, Role::Read, 0).unwrap()).unwrap();
    wait("lea hears of the page", || polite.web_shared(&nb).is_some());
    assert!(!polite.web_input(&nb, WebInput::Text("x".into())));

    // The owner stops: everyone's pane closes, input goes nowhere.
    owner.web_share(&nb, None);
    wait_event(&writer_events, "off at the writer", is_share(false));
    wait_event(&reader_events, "off at the reader", is_share(false));
    assert!(!writer.web_input(&nb, tap(Phase::Up, 1.0, 1.0)));
    assert!(!owner.web_frame(&nb, 10, 10, jpeg(3, 100)), "no picture without a share");
}

#[test]
fn the_tablets_page_reaches_the_laptops_guests_and_their_input_goes_back_to_the_tablet() {
    let (rl, rt, rg, rr, rn) = (root("rel-l"), root("rel-t"), root("rel-g"), root("rel-r"), root("rel-n"));
    let laptop = engine(&rl, "Laptop");
    let tablet = engine(&rt, "Tablet");
    pair(&laptop, &tablet);
    let nb = notebook(&rl, "Seminar");
    wait("the tablet has the notebook", || Library::open(&rt).ok().is_some_and(|l| l.load_notebook(&nb).is_ok()));
    let guest = engine(&rg, "Mia");
    let reader = pushy_guest(&rr, "Ben");
    let (guest_events, reader_events, tablet_events) = (guest.events().unwrap(), reader.events().unwrap(), tablet.events().unwrap());
    guest.join(&laptop.create_invite(&nb, Role::ReadWrite, 0).unwrap()).unwrap();
    reader.join(&laptop.create_invite(&nb, Role::Read, 0).unwrap()).unwrap();
    wait("the tablet sees the laptop's guests", || tablet.status().guests.len() == 2);

    // The tablet shares: the laptop passes it on to its guests.
    tablet.web_share(&nb, Some(page()));
    let e = wait_event(&guest_events, "the tablet's page at the laptop's guest", is_share(true));
    assert!(matches!(&e, Event::WebShare { device, url, .. } if *device == laptop.node_id() && url == "https://example.org/wiki"), "{e:?}");
    wait_event(&reader_events, "and at the reader", is_share(true));
    // The guest watches: the laptop asks the tablet, pictures come through it.
    tablet.web_frame(&nb, 800, 1000, jpeg(1, 30_000));
    guest.web_watch(&nb, true);
    let e = wait_event(&guest_events, "the tablet's picture at the guest", |e| matches!(e, Event::WebFrame { .. }));
    assert!(matches!(&e, Event::WebFrame { w: 800, h: 1000, jpeg, .. } if jpeg.len() == 30_000 && jpeg[5] == 1), "{e:?}");
    wait("the laptop watches for its guest", || tablet.web_shared(&nb).is_some_and(|w| w.watchers == 1) && laptop.web_shared(&nb).is_some_and(|w| w.watchers == 1 && !w.mine));
    tablet.web_frame(&nb, 800, 1000, jpeg(2, 20_000));
    wait_event(&guest_events, "the next one", |e| matches!(e, Event::WebFrame { jpeg, .. } if jpeg[5] == 2));

    // The guest's input reaches the tablet, with the guest's id; the reader's doesn't.
    assert!(guest.web_input(&nb, WebInput::Wheel { x: 100.0, y: 200.0, dx: 0.0, dy: 300.0, mods: Mods::NONE }));
    let e = wait_event(&tablet_events, "the guest's scrolling at the tablet", |e| matches!(e, Event::WebInput { .. }));
    assert!(matches!(&e, Event::WebInput { guest: g, input: WebInput::Wheel { dy, .. }, .. } if *g == guest.node_id() && *dy == 300.0), "{e:?}");
    reader.web_input(&nb, tap(Phase::Down, 1.0, 1.0));
    none_of(&tablet_events, "the reader's input at the tablet", |e| matches!(e, Event::WebInput { .. }));

    // Someone joining later gets the page and the newest picture at once.
    let late = engine(&rn, "Lea");
    let late_events = late.events().unwrap();
    late.web_watch(&nb, true);
    late.join(&laptop.create_invite(&nb, Role::Read, 0).unwrap()).unwrap();
    wait_event(&late_events, "the page for the late guest", is_share(true));
    let e = wait_event(&late_events, "the newest picture for the late guest", |e| matches!(e, Event::WebFrame { .. }));
    assert!(matches!(&e, Event::WebFrame { jpeg, .. } if jpeg[5] == 2), "{e:?}");

    // The guest closes its pane: the laptop keeps watching for Lea only.
    guest.web_watch(&nb, false);
    wait("one watcher left at the laptop", || laptop.web_shared(&nb).is_some_and(|w| w.watchers == 1));
    // The tablet stops: gone everywhere.
    tablet.web_share(&nb, None);
    wait_event(&guest_events, "off at the guest", is_share(false));
    wait_event(&late_events, "off at the late guest", is_share(false));
    wait("gone at the laptop", || laptop.web_shared(&nb).is_none());
}

#[test]
fn a_slow_viewer_gets_the_newest_picture_never_a_queue() {
    let (ro, rg) = (root("lag-o"), root("lag-g"));
    let owner = engine(&ro, "Laptop");
    let nb = notebook(&ro, "Video");
    let guest = engine(&rg, "Mia");
    let events = guest.events().unwrap();
    guest.join(&owner.create_invite(&nb, Role::Read, 0).unwrap()).unwrap();
    wait("in", || owner.status().guests.len() == 1);
    owner.web_share(&nb, Some(page()));
    wait_event(&events, "shared", is_share(true));
    // (Built before: pushing them must not depend on how fast pictures are made.)
    let frames: Vec<Vec<u8>> = (1..=90u8).map(|i| jpeg(i, 400_000)).collect();
    let pictures = |events: &Receiver<Event>, last: u8| {
        let mut got: Vec<u8> = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(20);
        while got.last() != Some(&last) && Instant::now() < deadline {
            if let Ok(Event::WebFrame { jpeg, .. }) = events.recv_timeout(Duration::from_millis(500)) {
                got.push(jpeg[5]);
            }
        }
        got
    };
    // Sixty pictures before the guest watches: none waits in a queue, the newest goes, once.
    for f in &frames[..60] {
        assert!(owner.web_frame(&nb, 1280, 1600, f.clone()));
    }
    guest.web_watch(&nb, true);
    let got = pictures(&events, 60);
    assert_eq!(got, vec![60], "only the newest");
    std::thread::sleep(Duration::from_millis(500));
    assert!(events.try_iter().all(|e| !matches!(e, Event::WebFrame { .. })), "nothing older after it");
    assert_eq!(owner.web_shared(&nb).unwrap().frames_sent, 1);
    // Thirty back to back while it watches: in order, never an older one after a newer, the
    // last one arrives (how many in between depends on the link).
    for f in &frames[60..] {
        assert!(owner.web_frame(&nb, 1280, 1600, f.clone()));
    }
    let got = pictures(&events, 90);
    assert_eq!(got.last(), Some(&90), "the newest arrives: {got:?}");
    assert!(got.windows(2).all(|w| w[0] < w[1]) && got.iter().all(|i| *i > 60), "in order, each once: {got:?}");
    wait("all sent that went", || owner.web_shared(&nb).is_some_and(|w| w.frames_sent == 1 + got.len() as u64));
}

/// A guest client speaking the protocol by hand: it tries what the app never would.
#[test]
fn a_guest_cannot_announce_a_page_send_pictures_or_use_one_without_write_rights() {
    let ro = root("raw-o");
    let owner = engine(&ro, "Laptop");
    let nb = notebook(&ro, "Privat");
    let events = owner.events().unwrap();
    let read_link = owner.create_invite(&nb, Role::Read, 0).unwrap();
    let write_link = owner.create_invite(&nb, Role::ReadWrite, 0).unwrap();
    owner.web_share(&nb, Some(page()));
    let id = owner.web_shared(&nb).unwrap().id;
    let addr = owner.addr();
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let input = |x: f32| Live::WebInput { notebook: nb.clone(), id, input: tap(Phase::Down, x, 1.0) };
    rt.block_on(async {
        for (link, write) in [(&read_link, false), (&write_link, true)] {
            let ep = Endpoint::builder(presets::Minimal).relay_mode(RelayMode::Disabled).bind_addr("127.0.0.1:0").unwrap().secret_key(SecretKey::generate()).alpns(vec![ALPN.to_vec()]).bind().await.unwrap();
            let conn = ep.connect(addr.clone(), ALPN).await.unwrap();
            let (mut send, mut recv) = conn.open_bi().await.unwrap();
            let invite = proto::encode(&SignedInvite::parse_link(link).unwrap());
            proto::write_msg(&mut send, &Msg::Hello { proto: proto::PROTO, name: "Raw".into(), addr: ep.addr(), auth: Auth::Guest { invite } }).await.unwrap();
            assert!(matches!(proto::read_msg(&mut recv).await.unwrap(), Msg::Welcome { .. }));
            // It hears of the page like any guest.
            let heard = tokio::time::timeout(Duration::from_secs(10), async {
                loop {
                    if let Ok(Msg::Live(b)) = proto::read_msg(&mut recv).await
                        && let Ok(Live::WebShare { id: i, on: true, .. }) = proto::decode::<Live>(&b)
                    {
                        return i;
                    }
                }
            })
            .await
            .unwrap();
            assert_eq!(heard, id);
            // A guest announcing a page, a picture on a stream, input for another share or
            // another notebook: all ignored.
            let fake = Live::WebShare { notebook: nb.clone(), id: 99, on: true, url: "https://evil.example/".into(), title: "x".into(), w: 1, h: 1, by: "x".into() };
            proto::write_msg(&mut send, &Msg::Live(proto::encode(&fake))).await.unwrap();
            if let Ok(mut uni) = conn.open_uni().await {
                let _ = uni.write_all(&proto::encode(&Live::WebFrame { notebook: nb.clone(), id, seq: 1, w: 1, h: 1, jpeg: vec![1; 10] })).await;
                let _ = uni.finish();
            }
            proto::write_msg(&mut send, &Msg::Live(proto::encode(&Live::WebInput { notebook: nb.clone(), id: id + 2, input: WebInput::Text("x".into()) }))).await.unwrap();
            proto::write_msg(&mut send, &Msg::Live(proto::encode(&Live::WebInput { notebook: "other".into(), id, input: WebInput::Text("x".into()) }))).await.unwrap();
            // Its input for this share, as a datagram and as a message.
            let _ = conn.send_datagram(proto::encode(&input(if write { 7.0 } else { 8.0 })).into());
            proto::write_msg(&mut send, &Msg::Live(proto::encode(&input(if write { 7.0 } else { 8.0 })))).await.unwrap();
            tokio::time::sleep(Duration::from_millis(400)).await;
            conn.close(0u32.into(), b"done");
            ep.close().await;
        }
    });
    let got: Vec<Event> = events.try_iter().filter(|e| matches!(e, Event::WebInput { .. } | Event::WebShare { .. } | Event::WebFrame { .. })).collect();
    assert!(!got.is_empty() && got.iter().all(|e| matches!(e, Event::WebInput { input: WebInput::Pointer { x, .. }, .. } if *x == 7.0)), "only the writer's input for this share: {got:?}");
    let w = owner.web_shared(&nb).unwrap();
    assert!(w.mine && w.id == id && w.page.url == "https://example.org/wiki", "still the owner's own page");
}

/// The owner, a guest with write rights in, the page shared and watched (one picture there).
fn shared_with_a_writer(tag: &str) -> (Engine, Engine, String, Receiver<Event>, Receiver<Event>) {
    let (ro, rg) = (root(&format!("{tag}-o")), root(&format!("{tag}-g")));
    let owner = engine(&ro, "Laptop");
    let nb = notebook(&ro, "Rate");
    let guest = engine(&rg, "Mia");
    let (owner_events, guest_events) = (owner.events().unwrap(), guest.events().unwrap());
    guest.join(&owner.create_invite(&nb, Role::ReadWrite, 0).unwrap()).unwrap();
    wait("in", || owner.status().guests.len() == 1);
    owner.web_share(&nb, Some(page()));
    wait_event(&guest_events, "shared", is_share(true));
    owner.web_frame(&nb, 64, 48, jpeg(1, 3000));
    guest.web_watch(&nb, true);
    wait_event(&guest_events, "the first picture", |e| matches!(e, Event::WebFrame { seq: 1, .. }));
    (owner, guest, nb, owner_events, guest_events)
}

#[test]
fn a_guest_sending_too_much_input_has_the_excess_dropped() {
    let (_owner, guest, nb, owner_events, _guest_events) = shared_with_a_writer("rate");
    // 600 moves at once: about a second's worth (120) gets through.
    for i in 0..600 {
        guest.web_input(&nb, tap(Phase::Move, i as f32, 1.0));
    }
    std::thread::sleep(Duration::from_millis(800));
    let moves = owner_events.try_iter().filter(|e| matches!(e, Event::WebInput { input: WebInput::Pointer { .. }, .. })).count();
    assert!((110..=240).contains(&moves), "{moves} of 600 moves");
    // Typing (a paste in pieces): 4096 characters at once, then 2000 a second; the rest is dropped.
    std::thread::sleep(Duration::from_millis(1100));
    for _ in 0..60 {
        guest.web_input(&nb, WebInput::Text("x".repeat(100)));
    }
    std::thread::sleep(Duration::from_millis(600));
    let texts = owner_events.try_iter().filter(|e| matches!(e, Event::WebInput { input: WebInput::Text(_), .. })).count();
    assert!((40..=50).contains(&texts), "{texts} of 60 texts of 100 characters");
    // A text longer than 256 characters never goes.
    std::thread::sleep(Duration::from_millis(1500));
    guest.web_input(&nb, WebInput::Text("y".repeat(300)));
    none_of(&owner_events, "an overlong text", |e| matches!(e, Event::WebInput { input: WebInput::Text(_), .. }));
}

#[test]
fn watching_off_and_on_again_sends_no_picture_twice_and_a_revoked_guest_watches_no_more() {
    let (owner, guest, nb, _owner_events, guest_events) = shared_with_a_writer("rewatch");
    wait("one picture sent", || owner.web_shared(&nb).is_some_and(|w| w.frames_sent == 1 && w.watchers == 1));
    // Off and on (also quickly, again and again): the guest shows its own copy at once, the
    // owner sends nothing it sent before.
    for _ in 0..3 {
        guest.web_watch(&nb, false);
        guest.web_watch(&nb, true);
        wait_event(&guest_events, "the picture again, from the guest's own copy", |e| matches!(e, Event::WebFrame { seq: 1, .. }));
    }
    std::thread::sleep(Duration::from_millis(2500));
    let w = owner.web_shared(&nb).unwrap();
    assert_eq!((w.frames_sent, w.watchers), (1, 1), "no picture twice, still watching");
    // A newer one goes.
    owner.web_frame(&nb, 64, 48, jpeg(2, 3000));
    wait_event(&guest_events, "the newer picture", |e| matches!(e, Event::WebFrame { seq: 2, .. }));
    wait("two pictures sent", || owner.web_shared(&nb).is_some_and(|w| w.frames_sent == 2));
    // The invite revoked: its watcher goes at once.
    let invite = owner.list_invites().into_iter().find(|i| i.notebook == nb).unwrap().id;
    owner.revoke(&invite).unwrap();
    assert_eq!(owner.web_shared(&nb).unwrap().watchers, 0, "a revoked guest watches no more");
    owner.web_frame(&nb, 64, 48, jpeg(3, 3000));
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(owner.web_shared(&nb).unwrap().frames_sent, 2);
}

#[test]
fn a_guest_of_the_laptop_closing_and_opening_its_pane_doesnt_flip_the_laptops_request_to_the_tablet() {
    let (rl, rt, rg) = (root("flip-l"), root("flip-t"), root("flip-g"));
    let laptop = engine(&rl, "Laptop");
    let tablet = engine(&rt, "Tablet");
    pair(&laptop, &tablet);
    let nb = notebook(&rl, "Seminar");
    wait("the tablet has the notebook", || Library::open(&rt).ok().is_some_and(|l| l.load_notebook(&nb).is_ok()));
    let guest = engine(&rg, "Mia");
    let guest_events = guest.events().unwrap();
    guest.join(&laptop.create_invite(&nb, Role::Read, 0).unwrap()).unwrap();
    wait("the tablet sees the laptop's guest", || tablet.status().guests.len() == 1);
    tablet.web_share(&nb, Some(page()));
    wait_event(&guest_events, "shared", is_share(true));
    tablet.web_frame(&nb, 64, 48, jpeg(1, 3000));
    guest.web_watch(&nb, true);
    wait_event(&guest_events, "the picture", |e| matches!(e, Event::WebFrame { seq: 1, .. }));
    wait("the laptop watches for its guest", || tablet.web_shared(&nb).is_some_and(|w| w.watchers == 1));
    // The guest closes its pane: the laptop's own watcher goes off, its request to the tablet stays.
    std::thread::sleep(Duration::from_millis(1100));
    guest.web_watch(&nb, false);
    wait("the guest watches no more at the laptop", || laptop.web_shared(&nb).is_some_and(|w| w.watchers == 0));
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(tablet.web_shared(&nb).unwrap().watchers, 1, "still asked by the laptop");
    guest.web_watch(&nb, true);
    tablet.web_frame(&nb, 64, 48, jpeg(2, 3000));
    wait_event(&guest_events, "the newer picture through the laptop", |e| matches!(e, Event::WebFrame { seq: 2, .. }));
    wait("both pictures went to the laptop", || tablet.web_shared(&nb).is_some_and(|w| w.frames_sent == 2));
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(tablet.web_shared(&nb).unwrap().frames_sent, 2, "one picture each, none twice");
}

#[test]
fn the_shared_pages_state_reaches_its_guests_also_through_the_laptop_and_late_ones() {
    let (rl, rt, rg, rn) = (root("state-l"), root("state-t"), root("state-g"), root("state-n"));
    let laptop = engine(&rl, "Laptop");
    let tablet = engine(&rt, "Tablet");
    pair(&laptop, &tablet);
    let nb = notebook(&rl, "Seminar");
    wait("the tablet has the notebook", || Library::open(&rt).ok().is_some_and(|l| l.load_notebook(&nb).is_ok()));
    let guest = engine(&rg, "Mia");
    let guest_events = guest.events().unwrap();
    guest.join(&laptop.create_invite(&nb, Role::ReadWrite, 0).unwrap()).unwrap();
    wait("the tablet sees the laptop's guest", || tablet.status().guests.len() == 1);
    // The laptop shares: its guest hears who may type and whose field has the focus.
    laptop.web_share(&nb, Some(page()));
    wait_event(&guest_events, "shared", is_share(true));
    laptop.web_state(&nb, true, &guest.node_id(), "Mia");
    let e = wait_event(&guest_events, "the state", |e| matches!(e, Event::WebState { .. }));
    assert!(matches!(&e, Event::WebState { notebook, typing: true, field, typist, .. } if *notebook == nb && *field == guest.node_id() && typist == "Mia"), "{e:?}");
    // The same again: nothing goes; typing switched off: it does.
    laptop.web_state(&nb, true, &guest.node_id(), "Mia");
    none_of(&guest_events, "an unchanged state", |e| matches!(e, Event::WebState { .. }));
    laptop.web_state(&nb, false, "", "");
    wait_event(&guest_events, "typing off", |e| matches!(e, Event::WebState { typing: false, .. }));
    // Someone joining later hears the share and its state at once.
    let late = engine(&rn, "Lea");
    let late_events = late.events().unwrap();
    late.join(&laptop.create_invite(&nb, Role::Read, 0).unwrap()).unwrap();
    wait_event(&late_events, "the page for the late guest", is_share(true));
    wait_event(&late_events, "and its state", |e| matches!(e, Event::WebState { typing: false, .. }));
    // The tablet shares instead (the laptop stops): its state goes through the laptop.
    laptop.web_share(&nb, None);
    wait_event(&guest_events, "off", is_share(false));
    tablet.web_share(&nb, Some(page()));
    wait_event(&guest_events, "the tablet's page", is_share(true));
    tablet.web_state(&nb, true, "", "Alex");
    wait_event(&guest_events, "the tablet's state through the laptop", |e| matches!(e, Event::WebState { typist, .. } if typist == "Alex"));
    assert_eq!(guest.web_state_of(&nb), Some((true, String::new(), "Alex".into())));
}

fn tile(x: u32, y: u32, tag: u8) -> n0te_core::webshare::Tile {
    n0te_core::webshare::Tile { x, y, w: 32, h: 32, jpeg: jpeg(tag, 300) }
}

#[test]
fn after_a_whole_picture_a_guest_gets_only_the_changed_parts_and_an_older_one_whole_pictures() {
    let (owner, guest, nb, owner_events, guest_events) = shared_with_a_writer("tiles");
    // (The first picture, 64 × 48, went whole.) Changed parts on it reach the guest, in order.
    assert!(owner.web_tiles(&nb, 64, 48, vec![tile(0, 0, 7)]));
    assert!(owner.web_tiles(&nb, 64, 48, vec![tile(32, 16, 8)]));
    let e = wait_event(&guest_events, "the first parts", |e| matches!(e, Event::WebTiles { .. }));
    assert!(matches!(&e, Event::WebTiles { seq: 2, base: 1, w: 64, h: 48, tiles, .. } if tiles.len() == 1 && tiles[0].jpeg[3] == 7), "{e:?}");
    let e = wait_event(&guest_events, "the next parts", |e| matches!(e, Event::WebTiles { .. }));
    assert!(matches!(&e, Event::WebTiles { seq: 3, base: 2, .. }), "{e:?}");
    // Parts that don't fit the picture are refused (the app sends it whole then).
    assert!(!owner.web_tiles(&nb, 80, 48, vec![tile(0, 0, 9)]), "another size");
    assert!(!owner.web_tiles(&nb, 64, 48, vec![tile(48, 0, 9)]), "past the edge");
    // Shown again: the whole picture and the parts after it, from the guest's own copy.
    std::thread::sleep(Duration::from_millis(1100));
    guest.web_watch(&nb, false);
    guest.web_watch(&nb, true);
    wait_event(&guest_events, "the whole one again", |e| matches!(e, Event::WebFrame { seq: 1, .. }));
    wait_event(&guest_events, "its parts again", |e| matches!(e, Event::WebTiles { seq: 2, .. }));
    wait_event(&guest_events, "in order", |e| matches!(e, Event::WebTiles { seq: 3, .. }));
    // Nobody wanted whole pictures only so far.
    assert!(!owner_events.try_iter().any(|e| matches!(e, Event::WebWhole { on: true, .. })));

    // An older guest (it watches, but never says it takes parts): the app hears "whole only",
    // and that guest gets whole pictures.
    let addr = owner.addr();
    let link = owner.create_invite(&nb, Role::Read, 0).unwrap();
    let id = owner.web_shared(&nb).unwrap().id;
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let got: Vec<&'static str> = rt.block_on(async {
        let ep = Endpoint::builder(presets::Minimal).relay_mode(RelayMode::Disabled).bind_addr("127.0.0.1:0").unwrap().secret_key(SecretKey::generate()).alpns(vec![ALPN.to_vec()]).bind().await.unwrap();
        let conn = ep.connect(addr.clone(), ALPN).await.unwrap();
        let (mut send, mut recv) = conn.open_bi().await.unwrap();
        let invite = proto::encode(&SignedInvite::parse_link(&link).unwrap());
        proto::write_msg(&mut send, &Msg::Hello { proto: proto::PROTO, name: "Alt".into(), addr: ep.addr(), auth: Auth::Guest { invite } }).await.unwrap();
        assert!(matches!(proto::read_msg(&mut recv).await.unwrap(), Msg::Welcome { .. }));
        proto::write_msg(&mut send, &Msg::Live(proto::encode(&Live::WebWatch { notebook: nb.clone(), id, on: true }))).await.unwrap();
        let mut kinds = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(4), async {
            while let Ok(mut r) = conn.accept_uni().await {
                let Ok(data) = r.read_to_end(1 << 22).await else { continue };
                kinds.push(match proto::decode::<Live>(&data) {
                    Ok(Live::WebFrame { .. }) => "whole",
                    Ok(Live::WebTiles { .. }) => "parts",
                    _ => "other",
                });
            }
        })
        .await;
        conn.close(0u32.into(), b"done");
        ep.close().await;
        kinds
    });
    assert_eq!(got, vec!["whole"], "the older guest got the whole picture only");
    wait_event(&owner_events, "whole pictures only", |e| matches!(e, Event::WebWhole { on: true, .. }));
    wait_event(&owner_events, "parts again once it left", |e| matches!(e, Event::WebWhole { on: false, .. }));
}

/// A stroke's points (page px), the way the apps send them.
fn mark(stroke: u32, points: Vec<[f32; 2]>, done: bool) -> n0te_core::webmark::WebMark {
    n0te_core::webmark::WebMark::Draw { stroke, kind: n0te_core::webmark::MarkKind::Marker, colour: n0te_core::webmark::COLOURS[0], points, done }
}

#[test]
fn a_writers_marks_reach_the_owner_inside_the_page_and_a_readers_dont() {
    use n0te_core::webmark::WebMark;
    let (ro, rw, rr) = (root("mark-o"), root("mark-w"), root("mark-r"));
    let owner = engine(&ro, "Laptop");
    let nb = notebook(&ro, "Lernen");
    let owner_events = owner.events().unwrap();
    let writer = engine(&rw, "Mia");
    let reader = pushy_guest(&rr, "Ben");
    writer.join(&owner.create_invite(&nb, Role::ReadWrite, 0).unwrap()).unwrap();
    reader.join(&owner.create_invite(&nb, Role::Read, 0).unwrap()).unwrap();
    wait("both guests in", || owner.status().guests.len() == 2);
    // Nothing shared: a mark can't go.
    assert!(!writer.web_mark(&nb, mark(1, vec![[1.0, 1.0]], false)));
    owner.web_share(&nb, Some(page()));
    wait("the writer hears of the page", || writer.web_shared(&nb).is_some());
    wait("the reader too", || reader.web_shared(&nb).is_some());

    // The writer marks (a point beside the page: inside it), then lifts.
    assert!(writer.web_mark(&nb, mark(1, vec![[10.0, 20.0], [5000.0, -3.0]], false)));
    let e = wait_event(&owner_events, "the writer's mark", |e| matches!(e, Event::WebMark { .. }));
    assert!(matches!(&e, Event::WebMark { notebook, guest, mark: WebMark::Draw { stroke: 1, points, done: false, .. } } if *notebook == nb && *guest == writer.node_id() && *points == vec![[10.0, 20.0], [1599.0, 0.0]]), "{e:?}");
    writer.web_mark(&nb, mark(1, vec![], true));
    wait_event(&owner_events, "the end of the stroke", |e| matches!(e, Event::WebMark { mark: WebMark::Draw { done: true, .. }, .. }));
    writer.web_mark(&nb, WebMark::Clear);
    wait_event(&owner_events, "the writer clears its marks", |e| matches!(e, Event::WebMark { mark: WebMark::Clear, .. }));
    // Nothing to say: dropped.
    writer.web_mark(&nb, mark(2, vec![], false));
    none_of(&owner_events, "an empty piece", |e| matches!(e, Event::WebMark { .. }));

    // The reader may not mark (its engine is told to send anyway).
    assert!(reader.web_mark(&nb, mark(1, vec![[1.0, 1.0]], true)));
    none_of(&owner_events, "the reader's mark", |e| matches!(e, Event::WebMark { .. }));

    // A flood: no more than the allowance (marks count as input).
    for i in 0..400 {
        writer.web_mark(&nb, mark(10 + i, vec![[1.0, 1.0]], true));
    }
    std::thread::sleep(Duration::from_millis(1500));
    let came = owner_events.try_iter().filter(|e| matches!(e, Event::WebMark { .. })).count();
    assert!((100..=n0te_core::webshare::INPUTS_PER_S as usize * 3).contains(&came), "at most the allowance: {came}");

    // Stopped: marks go nowhere.
    owner.web_share(&nb, None);
    wait("off at the writer", || writer.web_shared(&nb).is_none());
    assert!(!writer.web_mark(&nb, mark(3, vec![[1.0, 1.0]], true)));
}

#[test]
fn a_laptop_guests_mark_reaches_the_tablet_that_shares() {
    let (rl, rt, rg) = (root("markrel-l"), root("markrel-t"), root("markrel-g"));
    let laptop = engine(&rl, "Laptop");
    let tablet = engine(&rt, "Tablet");
    pair(&laptop, &tablet);
    let nb = notebook(&rl, "Seminar");
    wait("the tablet has the notebook", || Library::open(&rt).ok().is_some_and(|l| l.load_notebook(&nb).is_ok()));
    let guest = engine(&rg, "Mia");
    let tablet_events = tablet.events().unwrap();
    guest.join(&laptop.create_invite(&nb, Role::ReadWrite, 0).unwrap()).unwrap();
    wait("the tablet sees the laptop's guest", || tablet.status().guests.len() == 1);
    tablet.web_share(&nb, Some(page()));
    wait("the guest hears of the tablet's page", || guest.web_shared(&nb).is_some());
    assert!(guest.web_mark(&nb, mark(4, vec![[100.0, 200.0]], true)));
    let e = wait_event(&tablet_events, "the guest's mark at the tablet", |e| matches!(e, Event::WebMark { .. }));
    assert!(matches!(&e, Event::WebMark { guest: g, mark: n0te_core::webmark::WebMark::Draw { stroke: 4, points, done: true, .. }, .. } if *g == guest.node_id() && *points == vec![[100.0, 200.0]]), "{e:?}");
}
