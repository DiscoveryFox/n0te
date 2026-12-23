//! End-to-end: engines on temporary libraries talk over real iroh endpoints on localhost
//! (no relays, no address lookup).

use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use n0te_core::ink::{Brush, InkPoint};
use n0te_core::notebook::{Background, SheetSpec};
use n0te_core::store::Library;
use n0te_sync::{Engine, EngineOptions, Event, InviteOptions, LiveBrush, Role};

fn root(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("n0te-sync-{tag}-{}-{}", std::process::id(), n0te_core::ids::new_id(21)))
}

fn engine(root: &Path, name: &str) -> Engine {
    let mut o = EngineOptions::new(name);
    o.local_only = true;
    Engine::start(root, o).expect("engine")
}

/// A guest's engine whose app has `open` open (a guest is "in" a notebook only while it has it
/// open; merely running n0te syncs in the background, unseen).
fn guest(root: &Path, name: &str, open: &[&String]) -> Engine {
    let e = engine(root, name);
    e.set_open("app", &open.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    e
}

fn line(y: f32) -> Vec<InkPoint> {
    (0..6).map(|i| InkPoint { x: 10.0 + i as f32 * 4.0, y, pressure: 0.5, t_ms: i * 8 }).collect()
}

/// Waits until `f` holds (polling), panicking with `what` after 20 s.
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

fn strokes(root: &Path, nb: &str, sheet: &str) -> usize {
    Library::open(root).ok().and_then(|l| l.load_sheet(nb, sheet).ok()).map(|s| s.len()).unwrap_or(0)
}

/// A notebook with one sheet and `n` strokes, written through the app's library handle.
fn notebook_with_strokes(root: &Path, title: &str, n: usize) -> (String, String) {
    let lib = Library::open(root).unwrap();
    let nb = lib.create_notebook(title).unwrap();
    let (_, sheet) = nb.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
    lib.save_notebook(&nb).unwrap();
    add_strokes(root, &nb.id(), &sheet, n);
    (nb.id(), sheet)
}

fn add_strokes(root: &Path, nb: &str, sheet: &str, n: usize) {
    let lib = Library::open(root).unwrap();
    let s = lib.load_sheet(nb, sheet).unwrap();
    for i in 0..n {
        s.add_stroke(Brush::default(), &line(20.0 + i as f32 * 10.0)).unwrap();
    }
    lib.save_sheet(nb, sheet, &s).unwrap();
}

fn pair(a: &Engine, b: &Engine) {
    let code = a.pair_code().unwrap();
    let dev = b.accept_pair(&code).unwrap();
    assert_eq!(dev.name, "Laptop");
    wait("both sides list each other", || a.devices().len() == 1 && b.devices().len() == 1);
}

#[test]
fn two_that_are_connected_can_be_paired_again() {
    // Friends ask for it before a device comes back onto the profile. Whoever keeps which of the
    // two connections (that depends on their ids): it has to work from both sides, every time.
    let (ra, rb) = (root("twice-a"), root("twice-b"));
    let (a, b) = (engine(&ra, "Laptop"), engine(&rb, "Tablet"));
    pair(&a, &b);
    let there = |a: &Engine, b: &Engine| a.devices().iter().chain(&b.devices()).all(|d| d.online);
    for i in 0..12 {
        wait("connected", || there(&a, &b));
        let (from, to) = if i % 2 == 0 { (&a, &b) } else { (&b, &a) };
        let code = from.pair_code().unwrap();
        to.accept_pair(&code).unwrap_or_else(|e| panic!("round {i}: {e}"));
        assert_eq!((a.devices().len(), b.devices().len()), (1, 1));
    }
    wait("still connected", || there(&a, &b));
}

#[test]
fn pairing_needs_the_right_secret() {
    let (ra, rb, rc) = (root("pa"), root("pb"), root("pc"));
    let a = engine(&ra, "Laptop");
    let b = engine(&rb, "Tablet");
    let c = engine(&rc, "Fremd");
    let code = a.pair_code().unwrap();
    // Same address, wrong secret.
    let mut parsed = n0te_sync::proto::PairCode::parse(&code).unwrap();
    parsed.secret[0] ^= 1;
    let err = c.accept_pair(&parsed.to_text()).unwrap_err();
    assert!(matches!(err, n0te_sync::Error::Rejected(_)), "{err}");
    assert!(a.devices().is_empty() && c.devices().is_empty());
    // The right one works, and only once.
    b.accept_pair(&code).unwrap();
    wait("paired", || a.devices().iter().any(|d| d.name == "Tablet") && b.devices().iter().any(|d| d.name == "Laptop"));
    wait("online", || a.devices().iter().all(|d| d.online) && b.devices().iter().all(|d| d.online));
    assert!(c.accept_pair(&code).is_err(), "pair codes are one-time");
}

#[test]
fn strokes_sync_and_offline_edits_merge() {
    let (ra, rb) = (root("sa"), root("sb"));
    let a = engine(&ra, "Laptop");
    let mut b = engine(&rb, "Tablet");
    pair(&a, &b);
    let (nb, sheet) = notebook_with_strokes(&ra, "Analysis", 1);
    a.notify_local_change(&nb);
    wait("notebook and stroke arrive on B", || strokes(&rb, &nb, &sheet) == 1);
    assert_eq!(Library::open(&rb).unwrap().load_notebook(&nb).unwrap().title(), "Analysis");

    // B goes offline; both draw; B comes back: both have all three strokes.
    b.shutdown();
    drop(b);
    add_strokes(&ra, &nb, &sheet, 1);
    add_strokes(&rb, &nb, &sheet, 1);
    let b = engine(&rb, "Tablet");
    wait("A has B's offline stroke", || strokes(&ra, &nb, &sheet) == 3);
    wait("B has A's stroke", || strokes(&rb, &nb, &sheet) == 3);

    // A change saved by the app on B (no notify) is noticed and arrives on A.
    add_strokes(&rb, &nb, &sheet, 1);
    wait("change noticed via stamps", || strokes(&ra, &nb, &sheet) == 4);
    drop(b);
}

#[test]
fn new_notebook_brings_its_pdf_blob() {
    let (ra, rb) = (root("ba"), root("bb"));
    let a = engine(&ra, "Laptop");
    let b = engine(&rb, "Tablet");
    pair(&a, &b);
    let lib = Library::open(&ra).unwrap();
    let pdf: Vec<u8> = (0..700_000u32).map(|i| (i % 251) as u8).collect(); // > 2 chunks
    let blob = lib.put_blob(&pdf).unwrap();
    let nb = lib.create_notebook("Folien").unwrap();
    nb.add_sheet(None, 0, &SheetSpec { pdf: Some((blob.clone(), 0)), ..SheetSpec::a4(Background::Blank) }).unwrap();
    lib.save_notebook(&nb).unwrap();
    a.notify_local_change(&nb.id());
    wait("PDF arrives intact", || Library::open(&rb).unwrap().blob(&blob).map(|d| d == pdf).unwrap_or(false));
}

/// pkg2 D: a video's local copy goes to an own device only under its "Videos abgleichen und
/// sichern"; a big one (here 40 MB) comes piece by piece through a file, never whole in memory.
#[test]
fn video_files_follow_the_setting_and_big_ones_stream() {
    use n0te_core::ytdlp::{VideoSync, write_sync};
    let (ra, rb) = (root("va"), root("vb"));
    write_sync(&rb, VideoSync::None).unwrap();
    let a = engine(&ra, "Laptop");
    let b = engine(&rb, "Tablet");
    pair(&a, &b);
    let lib = Library::open(&ra).unwrap();
    let file = ra.join("lecture.mp4");
    let data: Vec<u8> = (0..40u32 << 20).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8).collect();
    std::fs::write(&file, &data).unwrap();
    let blob = lib.put_blob_file(&file).unwrap();
    drop(data);
    let nb = lib.create_notebook("Vorlesung").unwrap();
    let video = nb.add_video("https://www.youtube.com/watch?v=abcdefghijk", "Vorlesung 1", 60.0).unwrap();
    nb.set_video_file(&video, Some(&n0te_core::video::VideoFile { blob: blob.clone(), name: "lecture.mp4".into(), bytes: 40 << 20, mime: "video/mp4".into() })).unwrap();
    nb.set_video_keep(&video, true).unwrap();
    lib.save_notebook(&nb).unwrap();
    a.notify_local_change(&nb.id());
    let has = |r: &Path| Library::open(r).unwrap().blob_path(&blob).map(|p| p.is_file()).unwrap_or(false);
    wait("the notebook and its video arrive", || Library::open(&rb).ok().and_then(|l| l.load_notebook(&nb.id()).ok()).is_some_and(|n| n.video(&video).is_some()));
    std::thread::sleep(Duration::from_millis(1500));
    assert!(!has(&rb), "\"Keine\": the file stays on the laptop");
    // "Nur ausgewählte" on the tablet, the video kept: the file comes with the next change.
    write_sync(&rb, VideoSync::Selected).unwrap();
    nb.set_video_title(&video, "Vorlesung 1 (Analysis)").unwrap();
    lib.save_notebook(&nb).unwrap();
    a.notify_local_change(&nb.id());
    let deadline = Instant::now() + Duration::from_secs(60);
    while !has(&rb) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(has(&rb), "the kept video's file arrives");
    let got = Library::open(&rb).unwrap().blob_path(&blob).unwrap();
    assert_eq!(std::fs::metadata(&got).unwrap().len(), 40 << 20);
    assert_eq!(blake3::hash(&std::fs::read(&got).unwrap()).to_hex().as_str(), blob, "intact");
    // No piece files are left behind in the blob folder.
    let left: Vec<_> = std::fs::read_dir(got.parent().unwrap()).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(".in-")).collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn guests_get_one_notebook_with_their_rights_and_can_be_revoked() {
    let (ro, rr, rw) = (root("go"), root("gr"), root("gw"));
    let owner = engine(&ro, "Laptop");
    let (nb1, s1) = notebook_with_strokes(&ro, "Geteilt", 1);
    let (nb2, _) = notebook_with_strokes(&ro, "Privat", 1);

    // A read-only guest that (via the test hook) still pushes its edits.
    let mut ro_opts = EngineOptions::new("Gast R");
    ro_opts.local_only = true;
    ro_opts.guest_ignores_role = true;
    let reader = Engine::start(&rr, ro_opts).unwrap();
    reader.set_open("app", std::slice::from_ref(&nb1));
    let read_link = owner.create_invite(&nb1, Role::Read, 0).unwrap();
    // The web form (clickable in chats); joining reads it.
    assert!(read_link.starts_with("https://discoveryfox.github.io/n0te/j#"), "{read_link}");
    assert_eq!(reader.join(&read_link).unwrap(), nb1);
    wait("reader gets the shared notebook", || strokes(&rr, &nb1, &s1) == 1);
    assert!(Library::open(&rr).unwrap().load_notebook(&nb2).is_err(), "only the invited notebook");
    add_strokes(&rr, &nb1, &s1, 1);
    reader.notify_local_change(&nb1);
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(strokes(&ro, &nb1, &s1), 1, "the owner ignores a read-only guest's edits");

    // A read-write guest's edits arrive; the owner's reach the guest.
    let writer = guest(&rw, "Gast W", &[&nb1]);
    let rw_link = owner.create_invite(&nb1, Role::ReadWrite, 0).unwrap();
    writer.join(&rw_link).unwrap();
    wait("writer synced", || strokes(&rw, &nb1, &s1) >= 1);
    add_strokes(&rw, &nb1, &s1, 1);
    writer.notify_local_change(&nb1);
    wait("owner has the writer's stroke", || strokes(&ro, &nb1, &s1) == 2);
    assert_eq!(owner.status().guests.len(), 2);

    // Revoke the writer: disconnected, refused when it comes back, owner edits stay home.
    let events = writer.events().unwrap();
    let owner_events = owner.events().unwrap();
    let rw_id = owner.list_invites().into_iter().find(|i| i.role == Role::ReadWrite).unwrap().id;
    owner.revoke(&rw_id).unwrap();
    wait_event(&events, "access revoked", |e| matches!(e, Event::AccessRevoked { notebook } if *notebook == nb1));
    wait_event(&owner_events, "owner sees the guest leave", |e| matches!(e, Event::GuestLeft { invite, .. } if *invite == rw_id));
    let before = strokes(&rw, &nb1, &s1);
    add_strokes(&ro, &nb1, &s1, 1);
    owner.notify_local_change(&nb1);
    wait("the reader still gets owner edits", || strokes(&rr, &nb1, &s1) >= 3);
    assert_eq!(strokes(&rw, &nb1, &s1), before, "revoked guest gets nothing new");
    assert!(writer.joined()[0].revoked);
    assert!(writer.join(&rw_link).is_err(), "joining again is refused");
}

#[test]
fn owner_switches_a_guest_between_read_and_write_and_sees_its_live_view() {
    let (ro, rg) = (root("ro"), root("rg"));
    let owner = engine(&ro, "Laptop");
    let (nb, s1) = notebook_with_strokes(&ro, "Rollen", 1);
    let guest = guest(&rg, "Mia", &[&nb]);
    let owner_events = owner.events().unwrap();
    let guest_events = guest.events().unwrap();
    let link = owner.create_invite(&nb, Role::Read, 0).unwrap();
    guest.join(&link).unwrap();
    wait("guest synced", || strokes(&rg, &nb, &s1) == 1);
    // The owner learns who joined, with the id their live view carries.
    let device = match wait_event(&owner_events, "guest joined", |e| matches!(e, Event::GuestJoined { .. })) {
        Event::GuestJoined { name, device, .. } => {
            assert_eq!(name, "Mia");
            device
        }
        _ => unreachable!(),
    };
    assert_eq!(owner.status().guests[0].device, device);
    guest.send_presence(&nb, Some(&s1), [0.0, 0.0, 300.0, 400.0], 1.0, None);
    wait_event(&owner_events, "the guest's view", |e| matches!(e, Event::Presence { device: d, .. } if *d == device));

    // Read → write: the guest is told, and its edits arrive.
    let id = owner.list_invites()[0].id.clone();
    owner.set_role(&id, Role::ReadWrite).unwrap();
    wait_event(&guest_events, "rights changed", |e| matches!(e, Event::RoleChanged { write: true, .. }));
    assert_eq!(guest.joined()[0].role, Role::ReadWrite);
    wait("guest back online", || owner.status().guests.len() == 1);
    add_strokes(&rg, &nb, &s1, 1);
    guest.notify_local_change(&nb);
    wait("the owner has the guest's stroke", || strokes(&ro, &nb, &s1) == 2);

    // And back to read-only.
    owner.set_role(&id, Role::Read).unwrap();
    wait_event(&guest_events, "read-only again", |e| matches!(e, Event::RoleChanged { write: false, .. }));
    assert_eq!(owner.list_invites()[0].role, Role::Read);

    // The owner can keep where it looks to itself.
    wait("guest back again", || owner.status().guests.len() == 1);
    owner.set_share_view(false);
    // The guest is told once that the owner looks nowhere (its frame goes) ...
    wait_event(&guest_events, "frame cleared", |e| matches!(e, Event::Presence { sheet: None, .. }));
    owner.send_presence(&nb, Some(&s1), [0.0, 0.0, 100.0, 100.0], 2.0, None);
    std::thread::sleep(Duration::from_millis(800));
    // ... and then gets nothing more.
    assert!(guest_events.try_iter().all(|e| !matches!(e, Event::Presence { .. })), "no presence to guests when not shared");
    owner.set_share_view(true);
    owner.send_presence(&nb, Some(&s1), [0.0, 0.0, 100.0, 100.0], 2.0, None);
    wait_event(&guest_events, "presence when shared", |e| matches!(e, Event::Presence { .. }));
}

#[test]
fn one_guest_can_be_removed_the_others_stay_and_it_can_be_let_back() {
    let (ro, ra, rb) = (root("rmo"), root("rma"), root("rmb"));
    let owner = engine(&ro, "Laptop");
    let (nb, s1) = notebook_with_strokes(&ro, "Entfernen", 1);
    let (mia, ben) = (guest(&ra, "Mia", &[&nb]), guest(&rb, "Ben", &[&nb]));
    let mia_events = mia.events().unwrap();
    let link = owner.create_invite(&nb, Role::Read, 0).unwrap();
    mia.join(&link).unwrap();
    ben.join(&link).unwrap();
    wait("both guests in", || owner.status().guests.len() == 2);
    wait("mia synced", || strokes(&ra, &nb, &s1) == 1);
    let dev = |name: &str| owner.status().guests.iter().find(|g| g.name == name).map(|g| g.device.clone()).unwrap();
    let mia_dev = dev("Mia");

    owner.remove_guest(&mia_dev).unwrap();
    // Mia is out for good (her reconnect is turned away), Ben stays.
    wait_event(&mia_events, "mia told she is out", |e| matches!(e, Event::AccessRevoked { .. }));
    assert!(mia.joined()[0].revoked);
    std::thread::sleep(Duration::from_millis(500));
    let names: Vec<String> = owner.status().guests.iter().map(|g| g.name.clone()).collect();
    assert_eq!(names, vec!["Ben".to_string()]);
    let inv = owner.list_invites()[0].clone();
    assert_eq!((inv.banned.len(), inv.banned[0].name.as_str(), inv.members), (1, "Mia", 1));
    let err = mia.join(&link).unwrap_err().to_string();
    assert!(err.contains("entfernt"), "{err}");

    // Let back in: the same link works again.
    owner.allow_again(&inv.id, &mia_dev).unwrap();
    mia.join(&link).unwrap();
    wait("mia back", || owner.status().guests.len() == 2);
}

#[test]
fn pin_approval_single_use_and_a_changed_expiry() {
    let (ro, ra, rb) = (root("gto"), root("gta"), root("gtb"));
    let owner = engine(&ro, "Laptop");
    let (nb, s1) = notebook_with_strokes(&ro, "Tür", 1);
    let (mia, ben) = (guest(&ra, "Mia", &[&nb]), guest(&rb, "Ben", &[&nb]));
    let owner_events = owner.events().unwrap();
    let mia_events = mia.events().unwrap();
    let link = owner.create_invite_with(&nb, Role::Read, 0, InviteOptions { approve: true, single: true, pin: Some("4821".into()), ..Default::default() }).unwrap();
    let id = owner.list_invites()[0].id.clone();

    // PIN first.
    let err = mia.join(&link).unwrap_err().to_string();
    assert!(err.contains("PIN nötig"), "{err}");
    let err = mia.join_with(&link, Some("1111")).unwrap_err().to_string();
    assert!(err.contains("PIN falsch"), "{err}");

    // Right PIN: Mia waits at the door until the owner lets her in.
    std::thread::scope(|sc| {
        let joining = sc.spawn(|| mia.join_with(&link, Some("4821")));
        let device = match wait_event(&owner_events, "mia knocks", |e| matches!(e, Event::GuestWaiting { on: true, .. })) {
            Event::GuestWaiting { name, device, .. } => {
                assert_eq!(name, "Mia");
                device
            }
            _ => unreachable!(),
        };
        assert_eq!(owner.status().waiting.len(), 1);
        wait_event(&mia_events, "mia is told to wait", |e| matches!(e, Event::JoinWaiting { owner } if owner == "Laptop"));
        owner.admit(&device, true).unwrap();
        assert_eq!(joining.join().unwrap().unwrap(), nb);
    });
    wait("mia synced", || strokes(&ra, &nb, &s1) == 1);
    assert!(owner.status().waiting.is_empty());
    assert_eq!(owner.list_invites()[0].members, 1);

    // Single use: nobody else gets in, even with the PIN.
    let err = ben.join_with(&link, Some("4821")).unwrap_err().to_string();
    assert!(err.contains("schon benutzt"), "{err}");

    // Mia, once in, comes back without PIN or approval (a role change reconnects her).
    owner.set_role(&id, Role::ReadWrite).unwrap();
    wait_event(&mia_events, "rights changed", |e| matches!(e, Event::RoleChanged { write: true, .. }));
    wait("mia back without asking", || owner.status().guests.len() == 1);
    assert!(owner.status().waiting.is_empty());

    // Expiry: the owner's date counts, not the one in the link.
    let short = owner.create_invite(&nb, Role::Read, n0te_sync::proto::now_secs() + 1).unwrap();
    let short_id = owner.list_invites().iter().find(|i| i.link == short).unwrap().id.clone();
    std::thread::sleep(Duration::from_millis(2100));
    let err = ben.join(&short).unwrap_err().to_string();
    assert!(err.contains("abgelaufen"), "{err}");
    owner.set_expiry(&short_id, n0te_sync::proto::now_secs() + 3600).unwrap();
    // (An hour is none of the apps' choices; 30 days picked there shows as picked, 0.53.)
    let days = |o: &Engine| o.list_invites().iter().find(|i| i.id == short_id).and_then(|i| i.days);
    assert_eq!(days(&owner), None);
    ben.join(&short).unwrap();
    wait("ben in with the extended link", || owner.status().guests.len() == 2);
    owner.set_expiry(&short_id, n0te_sync::proto::now_secs() + 30 * 86_400).unwrap();
    assert_eq!(days(&owner), Some(30));
    owner.set_expiry(&short_id, 0).unwrap();
    assert_eq!(days(&owner), Some(0));

    // Turned away at the door.
    let rc = root("gtc");
    let cleo = guest(&rc, "Cleo", &[&nb]);
    let door = owner.create_invite_with(&nb, Role::Read, 0, InviteOptions { approve: true, ..Default::default() }).unwrap();
    std::thread::scope(|sc| {
        let joining = sc.spawn(|| cleo.join(&door));
        let device = match wait_event(&owner_events, "cleo knocks", |e| matches!(e, Event::GuestWaiting { on: true, name, .. } if name == "Cleo")) {
            Event::GuestWaiting { device, .. } => device,
            _ => unreachable!(),
        };
        owner.admit(&device, false).unwrap();
        let err = joining.join().unwrap().unwrap_err().to_string();
        assert!(err.contains("nicht hereingelassen"), "{err}");
    });
}

#[test]
fn a_new_invite_to_the_same_notebook_replaces_the_old_membership() {
    let (ro, rg) = (root("rpo"), root("rpg"));
    let owner = engine(&ro, "Laptop");
    let (nb, s1) = notebook_with_strokes(&ro, "Zweimal", 1);
    let guest = guest(&rg, "Mia", &[&nb]);
    let first = owner.create_invite(&nb, Role::Read, 0).unwrap();
    guest.join(&first).unwrap();
    wait("in with the first invite", || owner.status().guests.len() == 1);
    // A wrong PIN on the new invite keeps the old membership.
    let second = owner.create_invite_with(&nb, Role::ReadWrite, 0, InviteOptions { pin: Some("1234".into()), ..Default::default() }).unwrap();
    assert!(guest.join_with(&second, Some("9999")).is_err());
    assert_eq!(guest.joined().len(), 1);
    wait("still in with the first", || owner.status().guests.len() == 1);
    // The right PIN: one membership, the new one, and it connects (not refused as a duplicate).
    guest.join_with(&second, Some("1234")).unwrap();
    let j = guest.joined();
    assert_eq!((j.len(), j[0].role), (1, Role::ReadWrite));
    let second_id = owner.list_invites().iter().find(|i| i.link == second).unwrap().id.clone();
    wait("connected with the second invite", || owner.status().guests.iter().any(|g| g.invite == second_id) && guest.joined()[0].online);
    assert_eq!(strokes(&rg, &nb, &s1), 1);
}

#[test]
fn the_owner_summons_guests_to_its_view_but_not_the_other_way() {
    let (ro, ra, rb) = (root("smo"), root("sma"), root("smb"));
    let owner = engine(&ro, "Laptop");
    let (nb, s1) = notebook_with_strokes(&ro, "Holen", 1);
    let (mia, ben) = (guest(&ra, "Mia", &[&nb]), guest(&rb, "Ben", &[&nb]));
    let owner_events = owner.events().unwrap();
    let (mia_events, ben_events) = (mia.events().unwrap(), ben.events().unwrap());
    let link = owner.create_invite(&nb, Role::Read, 0).unwrap();
    mia.join(&link).unwrap();
    ben.join(&link).unwrap();
    wait("both in", || owner.status().guests.len() == 2);
    let mia_dev = owner.status().guests.iter().find(|g| g.name == "Mia").unwrap().device.clone();

    // One guest: only Mia comes.
    assert_eq!(owner.summon(&nb, Some(&mia_dev), &s1, [10.0, 20.0, 310.0, 420.0]).unwrap(), 1);
    match wait_event(&mia_events, "mia summoned", |e| matches!(e, Event::Summoned { .. })) {
        Event::Summoned { notebook, sheet, viewport, .. } => assert_eq!((notebook, sheet, viewport), (nb.clone(), s1.clone(), [10.0, 20.0, 310.0, 420.0])),
        _ => unreachable!(),
    }
    std::thread::sleep(Duration::from_millis(500));
    assert!(ben_events.try_iter().all(|e| !matches!(e, Event::Summoned { .. })), "ben stays where he is");

    // Everyone.
    assert_eq!(owner.summon(&nb, None, &s1, [0.0, 0.0, 100.0, 100.0]).unwrap(), 2);
    wait_event(&ben_events, "ben summoned", |e| matches!(e, Event::Summoned { .. }));
    wait_event(&mia_events, "mia summoned again", |e| matches!(e, Event::Summoned { .. }));

    // A guest has no one to summon (its only session is the owner, who isn't its guest).
    assert!(mia.summon(&nb, None, &s1, [0.0, 0.0, 1.0, 1.0]).is_err());
    std::thread::sleep(Duration::from_millis(300));
    assert!(owner_events.try_iter().all(|e| !matches!(e, Event::Summoned { .. })));
}

#[test]
fn two_memberships_of_one_notebook_left_by_an_older_version_become_one() {
    let r = root("dup");
    std::fs::create_dir_all(r.join("sync")).unwrap();
    let rec = |invite: &str, role: &str| serde_json::json!({ "link": "n0te://invite/x", "invite": invite, "notebook": "nb1", "title": "T", "role": role, "owner": "own1", "owner_name": "Alex", "revoked": false });
    let other = serde_json::json!({ "link": "n0te://invite/y", "invite": "c", "notebook": "nb2", "title": "U", "role": "Read", "owner": "own1", "owner_name": "Alex", "revoked": false });
    std::fs::write(r.join("sync/joined.json"), serde_json::to_vec(&vec![rec("a", "Read"), other, rec("b", "ReadWrite")]).unwrap()).unwrap();
    let e = engine(&r, "Tablet");
    let j: Vec<(String, String)> = e.joined().into_iter().map(|j| (j.invite, j.notebook)).collect();
    assert_eq!(j, vec![("c".to_string(), "nb2".to_string()), ("b".to_string(), "nb1".to_string())], "the newest of nb1 stays, nb2 untouched");
}

#[test]
fn a_guest_of_two_notebooks_of_one_owner_stays_in_both() {
    // Before 0.34.1 the two connections replaced each other about every second: the owner saw
    // the guest come and go, and the guest's writing hardly ever arrived.
    let (ro, rg) = (root("two-o"), root("two-g"));
    let owner = engine(&ro, "Tablet");
    let (nb1, s1) = notebook_with_strokes(&ro, "Mathe", 1);
    let (nb2, s2) = notebook_with_strokes(&ro, "Physik", 1);
    let owner_events = owner.events().unwrap();
    {
        let guest = guest(&rg, "Mia", &[&nb1, &nb2]);
        guest.join(&owner.create_invite(&nb1, Role::ReadWrite, 0).unwrap()).unwrap();
        guest.join(&owner.create_invite(&nb2, Role::ReadWrite, 0).unwrap()).unwrap();
        wait("the guest is in both", || owner.status().guests.len() == 2 && guest.joined().iter().all(|j| j.online));
        wait("both notebooks arrived", || strokes(&rg, &nb1, &s1) == 1 && strokes(&rg, &nb2, &s2) == 1);
        // Steady: no more comings and goings once both are in.
        std::thread::sleep(Duration::from_secs(3));
        let flaps = owner_events.try_iter().filter(|e| matches!(e, Event::GuestJoined { .. } | Event::GuestLeft { .. })).count();
        assert!(flaps <= 2, "{flaps} joins/leaves: the connections take turns");
        // Writing in either notebook reaches the owner, saved and live.
        add_strokes(&rg, &nb1, &s1, 1);
        guest.notify_local_change(&nb1);
        add_strokes(&rg, &nb2, &s2, 2);
        guest.notify_local_change(&nb2);
        wait("the owner has the guest's strokes", || strokes(&ro, &nb1, &s1) == 2 && strokes(&ro, &nb2, &s2) == 3);
        let brush = LiveBrush { width: 2.0, thinning: 0.5, color: 0xFF111111, kind: 0 };
        guest.send_live_stroke(&nb2, &s2, 9, 0, brush, &[0u8; 64], true);
        wait_event(&owner_events, "the guest's live stroke", |e| matches!(e, Event::LiveStroke { notebook, stroke: 9, .. } if *notebook == nb2));
    }
    // After a restart the guest comes back into both, side by side.
    let guest = guest(&rg, "Mia", &[&nb1, &nb2]);
    wait("back in both", || owner.status().guests.len() == 2 && guest.joined().iter().all(|j| j.online));
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(owner.status().guests.len(), 2, "still both");
}

#[test]
fn joining_the_same_invite_again_keeps_one_steady_connection() {
    let (ro, rg) = (root("again-o"), root("again-g"));
    let owner = engine(&ro, "Tablet");
    let (nb, s1) = notebook_with_strokes(&ro, "Mathe", 1);
    let owner_events = owner.events().unwrap();
    let guest = guest(&rg, "Mia", &[&nb]);
    let link = owner.create_invite(&nb, Role::ReadWrite, 0).unwrap();
    guest.join(&link).unwrap();
    wait("in", || owner.status().guests.len() == 1);
    // The link opened a second time: still one connection, and it stays.
    guest.join(&link).unwrap();
    std::thread::sleep(Duration::from_secs(2));
    let _ = owner_events.try_iter().count();
    std::thread::sleep(Duration::from_secs(5));
    let flaps = owner_events.try_iter().filter(|e| matches!(e, Event::GuestJoined { .. } | Event::GuestLeft { .. })).count();
    assert_eq!(flaps, 0, "the guest keeps coming and going");
    assert_eq!((owner.status().guests.len(), guest.joined().len()), (1, 1));
    add_strokes(&rg, &nb, &s1, 1);
    guest.notify_local_change(&nb);
    wait("the owner has the guest's stroke", || strokes(&ro, &nb, &s1) == 2);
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

/// Scribbles out (deletes) `n` strokes of the sheet, as the app does (one edit, saved).
fn scribble_out(root: &Path, nb: &str, sheet: &str, n: usize) {
    let lib = Library::open(root).unwrap();
    let s = lib.load_sheet(nb, sheet).unwrap();
    let ids: Vec<String> = s.strokes().into_iter().take(n).map(|st| st.id).collect();
    s.scribble_out(&n0te_core::scribble::Verdict { delete: ids, cut: vec![], path: vec![] }).unwrap();
    lib.save_sheet(nb, sheet, &s).unwrap();
}

#[test]
fn what_a_guest_scribbles_out_goes_at_the_owner_and_the_other_way_round() {
    // Reported on 0.35.0: something a guest scribbled out was sometimes still there at the
    // owner (and the other way round).
    let (ro, rg) = (root("scr-o"), root("scr-g"));
    let owner = engine(&ro, "Laptop");
    let (nb, sheet) = notebook_with_strokes(&ro, "Gemeinsam", 4);
    let owner_events = owner.events().unwrap();
    let guest = guest(&rg, "Mia", &[&nb]);
    let guest_events = guest.events().unwrap();
    guest.join(&owner.create_invite(&nb, Role::ReadWrite, 0).unwrap()).unwrap();
    wait("the guest has the notebook", || strokes(&rg, &nb, &sheet) == 4);
    // The guest scribbles one out: the live stroke goes at once, the stroke with the save.
    guest.send_live_cancel(&nb, &sheet, 77);
    wait_event(&owner_events, "the guest's scribble dropped", |e| matches!(e, Event::LiveCancel { stroke: 77, .. }));
    scribble_out(&rg, &nb, &sheet, 1);
    guest.notify_local_change(&nb);
    wait("gone at the owner", || strokes(&ro, &nb, &sheet) == 3);
    // The owner scribbles two out: gone at the guest.
    owner.send_live_cancel(&nb, &sheet, 78);
    wait_event(&guest_events, "the owner's scribble dropped", |e| matches!(e, Event::LiveCancel { stroke: 78, .. }));
    scribble_out(&ro, &nb, &sheet, 2);
    owner.notify_local_change(&nb);
    wait("gone at the guest", || strokes(&rg, &nb, &sheet) == 1);
    // Both at once, offline from each other's view: both deletions stay.
    add_strokes(&ro, &nb, &sheet, 3);
    owner.notify_local_change(&nb);
    wait("the guest has the new ones", || strokes(&rg, &nb, &sheet) == 4);
    scribble_out(&rg, &nb, &sheet, 1);
    scribble_out(&ro, &nb, &sheet, 1);
    guest.notify_local_change(&nb);
    owner.notify_local_change(&nb);
    wait("the same on both", || strokes(&ro, &nb, &sheet) == strokes(&rg, &nb, &sheet) && strokes(&ro, &nb, &sheet) <= 3);
}

#[test]
fn the_laser_reaches_guests_through_the_owner_and_guests_point_back() {
    // The tablet points, the guest is connected to the laptop: before 0.36 the laptop showed
    // the tablet's laser but never passed it on.
    let (rl, rt, rg) = (root("las-l"), root("las-t"), root("las-g"));
    let laptop = engine(&rl, "Laptop");
    let tablet = engine(&rt, "Tablet");
    pair(&laptop, &tablet);
    wait("online", || laptop.devices().iter().all(|d| d.online) && tablet.devices().iter().all(|d| d.online));
    let (nb, sheet) = notebook_with_strokes(&rl, "Vortrag", 1);
    wait("the tablet has the notebook", || strokes(&rt, &nb, &sheet) == 1);
    let guest = guest(&rg, "Mia", &[&nb]);
    let (guest_events, tablet_events, laptop_events) = (guest.events().unwrap(), tablet.events().unwrap(), laptop.events().unwrap());
    guest.join(&laptop.create_invite(&nb, Role::Read, 0).unwrap()).unwrap();
    wait("the guest is in", || guest.joined().iter().all(|j| j.online));

    let pts: Vec<[f32; 3]> = (0..10).map(|i| [100.0 + i as f32, 200.0, i as f32 * 16.0]).collect();
    tablet.send_laser(&nb, &sheet, &pts, true);
    let e = wait_event(&guest_events, "the tablet's laser at the guest", |e| matches!(e, Event::Laser { .. }));
    assert!(matches!(&e, Event::Laser { who, samples, guest: false, down: true, .. } if *who == tablet.node_id() && samples.len() == 10), "{e:?}");
    wait_event(&laptop_events, "the tablet's laser at the laptop", |e| matches!(e, Event::Laser { guest: false, .. }));

    // A read-only guest points too: the owner's own devices see it, marked as a guest's.
    guest.send_laser(&nb, &sheet, &pts[..3], false);
    let e = wait_event(&tablet_events, "the guest's laser at the tablet", |e| matches!(e, Event::Laser { .. }));
    assert!(matches!(&e, Event::Laser { who, guest: true, down: false, .. } if *who == guest.node_id()), "{e:?}");
    // Nothing comes back round to the one who pointed.
    std::thread::sleep(Duration::from_millis(400));
    assert!(guest_events.try_iter().all(|e| !matches!(e, Event::Laser { who, .. } if who == guest.node_id())));
}

#[test]
fn the_lasers_look_goes_with_it_to_the_laptop_and_its_guests_once_a_stroke() {
    use n0te_core::laser::{AUTO, COLOURS, Pointer, Trail};
    let (rl, rt, rg) = (root("look-l"), root("look-t"), root("look-g"));
    let laptop = engine(&rl, "Laptop");
    let tablet = engine(&rt, "Tablet");
    pair(&laptop, &tablet);
    wait("online", || laptop.devices().iter().all(|d| d.online) && tablet.devices().iter().all(|d| d.online));
    let (nb, sheet) = notebook_with_strokes(&rl, "Vortrag", 1);
    wait("the tablet has the notebook", || strokes(&rt, &nb, &sheet) == 1);
    let guest = guest(&rg, "Mia", &[&nb]);
    let (guest_events, tablet_events, laptop_events) = (guest.events().unwrap(), tablet.events().unwrap(), laptop.events().unwrap());
    guest.join(&laptop.create_invite(&nb, Role::Read, 0).unwrap()).unwrap();
    wait("the guest is in", || guest.joined().iter().all(|j| j.online));

    // The tablet points in green, large, with a long trail: the laptop and its guest are told.
    let tid = tablet.node_id();
    let looks = |colour: u32| {
        let tid = tid.clone();
        move |e: &Event| matches!(e, Event::LaserLook { who, colour: c, .. } if *who == tid && *c == colour)
    };
    let pts: Vec<[f32; 3]> = (0..9).map(|i| [100.0 + i as f32, 200.0, i as f32 * 16.0]).collect();
    tablet.set_laser_look(Pointer::new(COLOURS[1], 1.6, Trail::Long));
    tablet.send_laser(&nb, &sheet, &pts[..3], true);
    let e = wait_event(&laptop_events, "the look at the laptop", looks(COLOURS[1]));
    assert!(matches!(e, Event::LaserLook { size, trail, .. } if size == 1.6 && trail == Trail::Long.code()), "{e:?}");
    wait_event(&guest_events, "the look passed on to the guest", looks(COLOURS[1]));
    // More of the same stroke: no look again; a changed look goes with the next samples.
    tablet.send_laser(&nb, &sheet, &pts[3..6], true);
    tablet.set_laser_look(Pointer::new(COLOURS[2], 1.0, Trail::Dot));
    tablet.send_laser(&nb, &sheet, &pts[6..], false);
    wait_event(&guest_events, "the changed look at the guest", looks(COLOURS[2]));
    std::thread::sleep(Duration::from_millis(400));
    let more: Vec<Event> = laptop_events.try_iter().filter(|e| matches!(e, Event::LaserLook { .. })).collect();
    assert_eq!(more.len(), 1, "once a stroke and when it changes: {more:?}");

    // A guest that chose nothing goes as "automatic": the others keep showing its guest colour.
    guest.send_laser(&nb, &sheet, &pts[..3], false);
    let e = wait_event(&tablet_events, "the guest's look at the tablet", |e| matches!(e, Event::LaserLook { .. }));
    assert!(matches!(&e, Event::LaserLook { who, colour, .. } if *who == guest.node_id() && *colour == AUTO), "{e:?}");
}

#[test]
fn a_picture_reaches_a_guest_of_the_laptop_also_when_the_laptop_gets_it_later() {
    // The tablet pastes a cut-out; the guest is connected to the laptop. The laptop passes the
    // page on at once and the guest asks it for the picture before the laptop has it from the
    // tablet. Before 0.37.1 the laptop answered "don't have it" and the guest never asked again
    // (until something else changed). Here the order is forced: the laptop has the page, the
    // tablet with the picture comes online only after the guest asked.
    let (rl, rt, rg) = (root("pic-l"), root("pic-t"), root("pic-g"));
    let laptop = engine(&rl, "Laptop");
    let mut tablet = engine(&rt, "Tablet");
    pair(&laptop, &tablet);
    let (nb, sheet) = notebook_with_strokes(&rl, "Mitschrift", 1);
    wait("the tablet has the notebook", || strokes(&rt, &nb, &sheet) == 1);
    tablet.shutdown();
    drop(tablet);

    let guest = guest(&rg, "Mia", &[&nb]);
    guest.join(&laptop.create_invite(&nb, Role::Read, 0).unwrap()).unwrap();
    wait("the guest has the notebook", || strokes(&rg, &nb, &sheet) == 1);

    // The tablet's paste: the picture is only on the tablet, the page (as synced) on the laptop.
    let picture: Vec<u8> = (0..8_000_000u32).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect();
    let blob = Library::open(&rt).unwrap().put_blob(&picture).unwrap();
    let lib = Library::open(&rl).unwrap();
    let s = lib.load_sheet(&nb, &sheet).unwrap();
    s.add_image(&blob, 40.0, 60.0, 200.0, 120.0).unwrap();
    lib.save_sheet(&nb, &sheet, &s).unwrap();
    laptop.notify_local_change(&nb);
    wait("the guest has the page with the picture", || {
        Library::open(&rg).ok().and_then(|l| l.load_sheet(&nb, &sheet).ok()).is_some_and(|s| s.images().len() == 1)
    });
    std::thread::sleep(Duration::from_millis(500)); // the guest asked, the laptop couldn't answer yet

    let _tablet = engine(&rt, "Tablet");
    wait("the laptop has the picture", || Library::open(&rl).unwrap().blob(&blob).map(|d| d.len() == picture.len()).unwrap_or(false));
    wait("the guest has the picture", || Library::open(&rg).unwrap().blob(&blob).map(|d| d == picture).unwrap_or(false));
}

#[test]
fn strokes_the_tablet_writes_reach_a_guest_of_the_laptop_while_it_writes() {
    // n0te Laptop shows a stroke from elsewhere live until its stored stroke comes. Each save of
    // the tablet must reach a guest connected to the laptop soon, through the laptop.
    let (rl, rt, rg) = (root("rel-l"), root("rel-t"), root("rel-g"));
    let laptop = engine(&rl, "Laptop");
    let tablet = engine(&rt, "Tablet");
    pair(&laptop, &tablet);
    let (nb, sheet) = notebook_with_strokes(&rl, "Vorlesung", 1);
    wait("the tablet has the notebook", || strokes(&rt, &nb, &sheet) == 1);
    let guest = guest(&rg, "Mia", &[&nb]);
    guest.join(&laptop.create_invite(&nb, Role::Read, 0).unwrap()).unwrap();
    wait("the guest has the notebook", || strokes(&rg, &nb, &sheet) == 1);
    for i in 0..5 {
        add_strokes(&rt, &nb, &sheet, 1);
        tablet.notify_local_change(&nb);
        let t0 = Instant::now();
        wait("the guest has the tablet's stroke", || strokes(&rg, &nb, &sheet) == 2 + i);
        assert!(t0.elapsed() < Duration::from_secs(5), "save {i} reached the guest after {:?}", t0.elapsed());
    }
}

#[test]
fn the_tablet_summons_guests_connected_to_the_laptop() {
    // The guest joined with the laptop's link: the tablet's "Zu mir holen" used to reach only
    // its own guests. Now the laptop passes it on.
    let (rl, rt, rg) = (root("sum-l"), root("sum-t"), root("sum-g"));
    let laptop = engine(&rl, "Laptop");
    let tablet = engine(&rt, "Tablet");
    pair(&laptop, &tablet);
    wait("online", || laptop.devices().iter().all(|d| d.online) && tablet.devices().iter().all(|d| d.online));
    let (nb, sheet) = notebook_with_strokes(&rl, "Seminar", 1);
    wait("the tablet has the notebook", || strokes(&rt, &nb, &sheet) == 1);
    let guest = guest(&rg, "Mia", &[&nb]);
    let events = guest.events().unwrap();
    guest.join(&laptop.create_invite(&nb, Role::Read, 0).unwrap()).unwrap();
    wait("the guest is in", || guest.joined().iter().all(|j| j.online));
    let view = [10.0, 200.0, 310.0, 400.0];
    assert!(tablet.summon(&nb, None, &sheet, view).unwrap() >= 1, "passed to the laptop");
    let e = wait_event(&events, "the tablet's summons at the guest", |e| matches!(e, Event::Summoned { .. }));
    assert!(matches!(&e, Event::Summoned { notebook, sheet: s, viewport, .. } if *notebook == nb && *s == sheet && *viewport == view), "{e:?}");
    // One guest by name, through the laptop too.
    tablet.summon(&nb, Some(&guest.node_id()), &sheet, [0.0, 0.0, 300.0, 200.0]).unwrap();
    wait_event(&events, "summoned by name", |e| matches!(e, Event::Summoned { viewport, .. } if viewport[2] == 300.0));
}

#[test]
fn live_presence_strokes_and_open_requests() {
    let (ra, rb) = (root("la"), root("lb"));
    let a = engine(&ra, "Laptop");
    let b = engine(&rb, "Tablet");
    pair(&a, &b);
    wait("online", || a.devices().iter().all(|d| d.online) && b.devices().iter().all(|d| d.online));
    let (nb, sheet) = notebook_with_strokes(&ra, "Live", 0);
    let events = b.events().unwrap();
    let tablet = a.devices()[0].id.clone();
    a.request_open(&tablet, &nb).unwrap();
    wait_event(&events, "open request", |e| matches!(e, Event::OpenRequest { notebook, .. } if *notebook == nb));
    // "Auf dem Tablet daneben öffnen": that page beside what the tablet shows.
    a.request_open_beside(&tablet, &nb, &sheet).unwrap();
    wait_event(&events, "open beside", |e| matches!(e, Event::OpenBeside { notebook, sheet: s, .. } if *notebook == nb && *s == sheet));
    a.send_presence(&nb, Some(&sheet), [0.0, 0.0, 595.0, 842.0], 1.5, Some([100.0, 200.0]));
    let p = wait_event(&events, "presence", |e| matches!(e, Event::Presence { .. }));
    assert!(matches!(p, Event::Presence { zoom, laser: Some([x, _]), .. } if zoom == 1.5 && x == 100.0));
    let samples: Vec<u8> = (0..200).flat_map(|i| [i as f32, 1.0, 0.5, i as f32].into_iter().flat_map(f32::to_le_bytes)).collect();
    let brush = LiveBrush { width: 2.0, thinning: 0.5, color: 0xFF111111, kind: 0 };
    a.send_live_stroke(&nb, &sheet, 7, 0, brush, &samples, true);
    let mut got = 0;
    let mut done = false;
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done && Instant::now() < deadline {
        if let Ok(Event::LiveStroke { stroke: 7, samples: s, done: d, .. }) = events.recv_timeout(Duration::from_secs(1)) {
            got += s.len();
            done = d;
        }
    }
    assert!(done && got == samples.len(), "{got} of {} bytes, done={done}", samples.len());
    // Erasing shows live too: hidden strokes and area-eraser dabs (many ids are split up).
    let ids: Vec<String> = (0..90).map(|i| format!("stroke{i:03}")).collect();
    a.send_live_erase(&nb, &sheet, &ids, &[[10.0, 20.0, 3.0], [12.0, 21.0, 3.5]]);
    let (mut got_ids, mut got_dabs) = (Vec::new(), Vec::new());
    let deadline = Instant::now() + Duration::from_secs(10);
    while (got_ids.len() < ids.len() || got_dabs.len() < 2) && Instant::now() < deadline {
        if let Ok(Event::LiveErase { ids, dabs, sheet: sh, .. }) = events.recv_timeout(Duration::from_secs(1)) {
            assert_eq!(sh, sheet);
            got_ids.extend(ids);
            got_dabs.extend(dabs);
        }
    }
    got_ids.sort();
    assert_eq!(got_ids, ids);
    assert_eq!(got_dabs, vec![[10.0, 20.0, 3.0], [12.0, 21.0, 3.5]]);
    a.set_follow(&tablet, true).unwrap();
    wait_event(&events, "follow", |e| matches!(e, Event::FollowRequest { on: true, .. }));
    // The laptop asks for a picture of the tablet's screen; it answers with one.
    let a_events = a.events().unwrap();
    a.request_screenshot(&tablet).unwrap();
    let laptop = match wait_event(&events, "screenshot request", |e| matches!(e, Event::ScreenshotRequest { .. })) {
        Event::ScreenshotRequest { device } => device,
        _ => unreachable!(),
    };
    let jpeg: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    b.send_screenshot(&laptop, &jpeg).unwrap();
    match wait_event(&a_events, "screenshot", |e| matches!(e, Event::Screenshot { .. })) {
        Event::Screenshot { image, .. } => assert_eq!(image, jpeg, "the picture arrives whole"),
        _ => unreachable!(),
    }
    // "Senden" on a selection: the picture goes to the laptop's clipboard, with who sent it.
    let png: Vec<u8> = (0..500_000u32).map(|i| (i % 241) as u8).collect();
    b.send_clip(&laptop, &png).unwrap();
    match wait_event(&a_events, "clip", |e| matches!(e, Event::Clip { .. })) {
        Event::Clip { png: got, device, .. } => {
            assert_eq!(got, png, "the picture arrives whole");
            assert_eq!(device, tablet);
        }
        _ => unreachable!(),
    }
    assert!(b.send_clip(&laptop, &vec![0u8; n0te_sync::MAX_CLIP + 1]).is_err(), "too big is refused before it goes");
}

#[test]
fn a_damaged_document_is_repaired_from_a_paired_device() {
    // A file cut short here (a full disk, a broken copy): the engine announces it has nothing
    // of it, the other device sends everything, and the page and index are whole again.
    let (ra, rb) = (root("da"), root("db"));
    let (nb, sheet) = notebook_with_strokes(&ra, "Repariert", 2);
    let a = engine(&ra, "Laptop");
    let b = engine(&rb, "Tablet");
    pair(&a, &b);
    a.notify_local_change(&nb);
    wait("B has the notebook", || strokes(&rb, &nb, &sheet) == 2);
    drop(b);
    let dir = rb.join("notebooks").join(&nb);
    let cut = |p: PathBuf| {
        let bytes = std::fs::read(&p).unwrap();
        std::fs::write(&p, &bytes[..bytes.len() / 2]).unwrap();
    };
    cut(dir.join("index.loro"));
    cut(dir.join("sheets").join(format!("{sheet}.loro")));
    assert!(Library::open(&rb).unwrap().load_notebook(&nb).is_err());
    let b = engine(&rb, "Tablet");
    wait("B's page is whole again", || strokes(&rb, &nb, &sheet) == 2);
    wait("B's index is whole again", || Library::open(&rb).unwrap().load_notebook(&nb).is_ok_and(|n| n.title() == "Repariert"));
    drop((a, b));
}

#[test]
fn history_checkpoint_and_restore_through_the_engine() {
    let r = root("h");
    let e = engine(&r, "Laptop");
    let (nb, sheet) = notebook_with_strokes(&r, "Chemie", 2);
    let pass = e.checkpoint();
    assert_eq!(pass.written.len(), 1, "{pass:?}");
    let cp = e.history(&nb);
    assert_eq!(cp.len(), 1);
    add_strokes(&r, &nb, &sheet, 1);
    let copy = e.restore_as_copy(&nb, cp[0].at).unwrap();
    assert_eq!(strokes(&r, &copy, &sheet), 2);
    assert_eq!(strokes(&r, &nb, &sheet), 3);
}

fn verdict(e: &Engine, nb: &str) -> String {
    e.sync_states().into_iter().find(|s| s.notebook == nb).map(|s| s.verdict().to_string()).unwrap_or_default()
}

#[test]
fn the_library_mark_says_whether_a_notebook_reached_the_other_devices() {
    let (ra, rb) = (root("ma"), root("mb"));
    let a = engine(&ra, "Laptop");
    let (nb, sheet) = notebook_with_strokes(&ra, "Mark", 1);
    // No other device, no cloud: nothing to show.
    assert_eq!(verdict(&a, &nb), "none");
    let mut b = engine(&rb, "Tablet");
    pair(&a, &b);
    a.notify_local_change(&nb);
    wait("arrives on B", || strokes(&rb, &nb, &sheet) == 1);
    wait("A: synced with the tablet", || verdict(&a, &nb) == "synced");
    wait("B: synced with the laptop", || verdict(&b, &nb) == "synced");
    let s = a.sync_states().into_iter().find(|s| s.notebook == nb).unwrap();
    assert!(s.behind.is_empty() && s.synced.len() == 1 && s.cloud.is_none(), "{s:?}");

    // B goes away; A writes on: not on the tablet yet (and the tablet is offline).
    b.shutdown();
    drop(b);
    wait("A sees B offline", || a.devices().iter().all(|d| !d.online));
    add_strokes(&ra, &nb, &sheet, 1);
    wait("A: behind", || verdict(&a, &nb) == "behind");
    let s = a.sync_states().into_iter().find(|s| s.notebook == nb).unwrap();
    assert_eq!(s.behind, vec!["Tablet".to_string()]);

    // B coming back brings it in sync again (B finds A where it was).
    let mut b = engine(&rb, "Tablet");
    wait("B gets the new stroke", || strokes(&rb, &nb, &sheet) == 2);
    wait("A: synced again", || verdict(&a, &nb) == "synced");
    wait("B: synced again", || verdict(&b, &nb) == "synced");

    // A restarts (B stays): the mark is remembered, and stays once they meet again.
    drop(a);
    let a = engine(&ra, "Laptop");
    assert_eq!(verdict(&a, &nb), "synced", "remembered across a restart");
    wait("online again", || a.devices().iter().all(|d| d.online));
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(verdict(&a, &nb), "synced");

    // Behind is remembered too.
    b.shutdown();
    drop(b);
    wait("A sees B offline", || a.devices().iter().all(|d| !d.online));
    add_strokes(&ra, &nb, &sheet, 1);
    wait("A: behind", || verdict(&a, &nb) == "behind");
    drop(a);
    let a = engine(&ra, "Laptop");
    assert_eq!(verdict(&a, &nb), "behind", "remembered as not synced");
}

#[test]
fn the_laptops_guests_show_on_the_tablet_which_may_let_them_in_and_remove_them() {
    // The laptop invited; the guests connect to it. Before 0.47 the paired tablet never heard of
    // them (its guest menu stayed empty, their frames had no name).
    let (rl, rt, rg, rh) = (root("rg-l"), root("rg-t"), root("rg-g"), root("rg-h"));
    let laptop = engine(&rl, "Laptop");
    let tablet = engine(&rt, "Tablet");
    pair(&laptop, &tablet);
    wait("online", || laptop.devices().iter().all(|d| d.online) && tablet.devices().iter().all(|d| d.online));
    let (nb, sheet) = notebook_with_strokes(&rl, "Seminar", 1);
    wait("the tablet has the notebook", || strokes(&rt, &nb, &sheet) == 1);
    let tablet_events = tablet.events().unwrap();
    let mia = guest(&rg, "Mia", &[&nb]);
    mia.join(&laptop.create_invite(&nb, Role::ReadWrite, 0).unwrap()).unwrap();
    let laptop_id = laptop.node_id();
    wait("the tablet lists Mia as the laptop's guest", || tablet.status().guests.iter().any(|g| g.device == mia.node_id() && g.name == "Mia" && g.notebook == nb && g.via.as_deref() == Some(laptop_id.as_str())));
    assert!(laptop.status().guests.iter().all(|g| g.via.is_none()), "the laptop's own guests have no via");
    wait_event(&tablet_events, "Mia joined, told on the tablet", |e| matches!(e, Event::GuestJoined { name, .. } if name == "Mia"));

    // Her view and her live strokes reach the tablet, as hers.
    let mia_id = mia.node_id();
    for _ in 0..20 {
        mia.send_presence(&nb, Some(&sheet), [0.0, 0.0, 100.0, 100.0], 1.0, None);
        std::thread::sleep(Duration::from_millis(50));
        if tablet_events.try_iter().any(|e| matches!(&e, Event::Presence { device, .. } if *device == mia_id)) {
            break;
        }
    }
    let brush = LiveBrush { width: 2.0, thinning: 0.5, color: 0xFF00_0000, kind: 0 };
    mia.send_live_stroke(&nb, &sheet, 7, 0, brush, &[0u8; 32], false);
    wait_event(&tablet_events, "Mia's live stroke on the tablet", |e| matches!(e, Event::LiveStroke { device, stroke: 7, .. } if *device == mia_id));

    // Ben knocks at the laptop's door: the tablet lets him in.
    let ben = guest(&rh, "Ben", &[&nb]);
    let link = laptop.create_invite_with(&nb, Role::Read, 0, InviteOptions { approve: true, ..Default::default() }).unwrap();
    std::thread::scope(|sc| {
        let joining = sc.spawn(|| ben.join(&link));
        wait("the tablet sees Ben waiting", || tablet.status().waiting.iter().any(|g| g.name == "Ben"));
        tablet.admit(&ben.node_id(), true).unwrap();
        assert_eq!(joining.join().unwrap().unwrap(), nb);
    });
    wait("Ben is in, on the tablet too", || tablet.status().guests.iter().any(|g| g.name == "Ben") && tablet.status().waiting.is_empty());
    // The laptop revokes Ben's invite: he goes from the tablet's list as well.
    let ben_invite = laptop.list_invites().iter().find(|i| i.approve).unwrap().id.clone();
    laptop.revoke(&ben_invite).unwrap();
    wait("a revoked guest goes from the tablet", || !tablet.status().guests.iter().any(|g| g.name == "Ben"));

    // The tablet removes Mia: the laptop sends her away and won't let her back in.
    tablet.remove_guest(&mia_id).unwrap();
    wait("Mia is gone at the laptop", || !laptop.status().guests.iter().any(|g| g.device == mia_id));
    wait("and on the tablet", || !tablet.status().guests.iter().any(|g| g.device == mia_id));
    assert!(laptop.list_invites().iter().any(|i| i.banned.iter().any(|b| b.device == mia_id)));
    assert!(tablet.remove_guest(&mia_id).is_err(), "nobody has her any more");

    // The laptop goes: its guests go from the tablet's list.
    drop(laptop);
    wait("the laptop's guests are gone from the tablet", || tablet.status().guests.iter().all(|g| g.via.is_none()));
}

#[test]
fn guests_see_the_persons_name_own_devices_the_device_name_and_renames_apply_at_once() {
    let (rl, rt, rg) = (root("nm-l"), root("nm-t"), root("nm-g"));
    let laptop = engine(&rl, "Laptop");
    let tablet = engine(&rt, "Tablet");
    pair(&laptop, &tablet);
    wait("online", || laptop.devices().iter().all(|d| d.online) && tablet.devices().iter().all(|d| d.online));
    let tablet_events = tablet.events().unwrap();
    laptop.set_names(None, Some("Felix"));
    assert_eq!(laptop.names(), ("Laptop".to_string(), "Felix".to_string()));
    // The tablet learns it (to suggest when it asks for a name); it still calls the laptop "Laptop".
    wait("the tablet knows the laptop's person name", || tablet.person_hint().as_deref() == Some("Felix"));
    assert_eq!(tablet.devices()[0].name, "Laptop");
    wait_event(&tablet_events, "told on the tablet", |e| matches!(e, Event::NamesChanged));

    // A guest sees the person, in the link and while connected.
    let (nb, sheet) = notebook_with_strokes(&rl, "Mathe", 1);
    let link = laptop.create_invite(&nb, Role::Read, 0).unwrap();
    let guest = guest(&rg, "Mia", &[&nb]);
    guest.join(&link).unwrap();
    wait("the guest has the notebook", || strokes(&rg, &nb, &sheet) == 1);
    assert_eq!(guest.joined()[0].owner_name, "Felix");
    wait("the laptop lists Mia", || laptop.status().guests.iter().any(|g| g.name == "Mia"));

    // Renames reach the others at once: the guest's at the laptop (and the tablet, through it),
    // the owner's at the guest.
    guest.set_names(None, Some("Mia K."));
    wait("the laptop shows Mia's new name", || laptop.status().guests.iter().any(|g| g.name == "Mia K."));
    wait("the tablet too", || tablet.status().guests.iter().any(|g| g.name == "Mia K."));
    laptop.set_names(None, Some("Felix F."));
    wait("the guest shows the owner's new name", || guest.joined()[0].owner_name == "Felix F.");
    // The device's name for own devices changes at once too.
    laptop.set_names(Some("Arbeitslaptop"), None);
    wait("the tablet shows the laptop's new device name", || tablet.devices()[0].name == "Arbeitslaptop");

    // Kept for the next start (the service sets no person's name of its own).
    drop(laptop);
    let laptop = engine(&rl, "Laptop");
    assert_eq!(laptop.names().1, "Felix F.");
}

/// Presence events at `rx` until it is quiet for `ms` (their viewports).
fn presences(rx: &Receiver<Event>, ms: u64) -> Vec<[f32; 4]> {
    let mut out = Vec::new();
    while let Ok(e) = rx.recv_timeout(Duration::from_millis(ms)) {
        if let Event::Presence { viewport, .. } = e {
            out.push(viewport);
        }
    }
    out
}

#[test]
fn the_owner_leads_guests_one_or_all_also_unshared_and_again_after_they_reconnect() {
    let (ro, ra, rb) = (root("ld-o"), root("ld-a"), root("ld-b"));
    let owner = engine(&ro, "Laptop");
    let (nb, s1) = notebook_with_strokes(&ro, "Führung", 1);
    let (mia, ben) = (guest(&ra, "Mia", &[&nb]), guest(&rb, "Ben", &[&nb]));
    let owner_events = owner.events().unwrap();
    let (mia_events, ben_events) = (mia.events().unwrap(), ben.events().unwrap());
    let link = owner.create_invite(&nb, Role::Read, 0).unwrap();
    mia.join(&link).unwrap();
    ben.join(&link).unwrap();
    wait("both in", || owner.status().guests.len() == 2);
    let mia_dev = mia.node_id();
    // The owner keeps where it looks to itself: those it leads still get it.
    owner.set_share_view(false);
    assert!(owner.set_lead(&nb, Some("not an id"), true).is_err());

    // One guest: Mia is told who leads, and gets the owner's view; Ben gets nothing.
    owner.set_lead(&nb, Some(&mia_dev), true).unwrap();
    let e = wait_event(&mia_events, "mia led", |e| matches!(e, Event::Led { .. }));
    assert_eq!(e, Event::Led { device: owner.node_id(), notebook: nb.clone(), on: true });
    assert_eq!(owner.leading(&nb), (false, vec![mia_dev.clone()]));
    owner.send_presence(&nb, Some(&s1), [1.0, 2.0, 301.0, 402.0], 1.0, None);
    wait_event(&mia_events, "the owner's view at mia", |e| matches!(e, Event::Presence { viewport, sheet: Some(_), .. } if viewport[0] == 1.0));
    std::thread::sleep(Duration::from_millis(400));
    assert!(ben_events.try_iter().all(|e| !matches!(e, Event::Led { .. } | Event::Presence { sheet: Some(_), .. })), "ben isn't led and doesn't see the unshared view");

    // Mia's connection goes (her rights change, she reconnects): led again at once, with the
    // owner's last view, without the owner doing anything.
    let invite = owner.list_invites()[0].id.clone();
    owner.set_role(&invite, Role::ReadWrite).unwrap();
    wait_event(&mia_events, "free while away", |e| matches!(e, Event::Led { on: false, .. }));
    wait_event(&mia_events, "led again", |e| matches!(e, Event::Led { on: true, .. }));
    wait_event(&mia_events, "the last view again", |e| matches!(e, Event::Presence { viewport, .. } if viewport[0] == 1.0));

    // Everyone: Ben too (and guests coming later); ending "everyone" leaves Mia's own lead.
    wait("both back", || owner.status().guests.len() == 2);
    owner.set_lead(&nb, None, true).unwrap();
    wait_event(&ben_events, "ben led", |e| matches!(e, Event::Led { on: true, .. }));
    wait_event(&ben_events, "ben gets the owner's view", |e| matches!(e, Event::Presence { viewport, .. } if viewport[0] == 1.0));
    assert_eq!(owner.leading(&nb), (true, vec![mia_dev.clone()]));
    owner.set_lead(&nb, None, false).unwrap();
    wait_event(&ben_events, "ben free", |e| matches!(e, Event::Led { on: false, .. }));
    // Let go while the view isn't shared: the owner's frame goes from his screen.
    wait_event(&ben_events, "frame gone", |e| matches!(e, Event::Presence { sheet: None, .. }));
    owner.set_lead(&nb, Some(&mia_dev), false).unwrap();
    wait_event(&mia_events, "mia free", |e| matches!(e, Event::Led { on: false, .. }));
    assert_eq!(owner.leading(&nb), (false, vec![]));
    owner.send_presence(&nb, Some(&s1), [5.0, 5.0, 305.0, 405.0], 1.0, None);
    std::thread::sleep(Duration::from_millis(500));
    assert!(mia_events.try_iter().all(|e| !matches!(e, Event::Presence { sheet: Some(_), .. })), "not led and not shared: nothing");

    // A guest can't lead: its lead goes to nobody, and the owner is never led.
    mia.set_lead(&nb, None, true).unwrap();
    std::thread::sleep(Duration::from_millis(400));
    assert!(owner_events.try_iter().all(|e| !matches!(e, Event::Led { .. })));
    assert!(ben_events.try_iter().all(|e| !matches!(e, Event::Led { .. })));
}

#[test]
fn the_tablet_leads_a_guest_of_the_laptop_with_the_tablets_own_view() {
    let (rl, rt, rg) = (root("tl-l"), root("tl-t"), root("tl-g"));
    let laptop = engine(&rl, "Laptop");
    let mut tablet = engine(&rt, "Tablet");
    pair(&laptop, &tablet);
    wait("online", || laptop.devices().iter().all(|d| d.online) && tablet.devices().iter().all(|d| d.online));
    let (nb, sheet) = notebook_with_strokes(&rl, "Seminar", 1);
    wait("the tablet has the notebook", || strokes(&rt, &nb, &sheet) == 1);
    let guest = guest(&rg, "Mia", &[&nb]);
    let events = guest.events().unwrap();
    guest.join(&laptop.create_invite(&nb, Role::Read, 0).unwrap()).unwrap();
    wait("the tablet sees the laptop's guest", || tablet.status().guests.iter().any(|g| g.device == guest.node_id()));

    // The tablet leads her (she is the laptop's guest): she follows "the owner", i.e. the
    // laptop, which shows her the tablet's view and not its own.
    tablet.set_lead(&nb, Some(&guest.node_id()), true).unwrap();
    let e = wait_event(&events, "led through the laptop", |e| matches!(e, Event::Led { .. }));
    assert_eq!(e, Event::Led { device: laptop.node_id(), notebook: nb.clone(), on: true });
    assert_eq!(tablet.leading(&nb), (false, vec![guest.node_id()]));
    assert_eq!(laptop.leading(&nb), (false, vec![]), "the laptop doesn't lead her itself");
    laptop.send_presence(&nb, Some(&sheet), [9.0, 9.0, 309.0, 409.0], 1.0, None);
    tablet.send_presence(&nb, Some(&sheet), [1.0, 2.0, 301.0, 402.0], 1.0, None);
    let e = wait_event(&events, "the tablet's view", |e| matches!(e, Event::Presence { viewport, .. } if viewport[0] == 1.0));
    assert!(matches!(&e, Event::Presence { device, .. } if *device == laptop.node_id()), "as the owner's: {e:?}");
    laptop.send_presence(&nb, Some(&sheet), [9.0, 9.0, 309.0, 409.0], 1.0, None);
    assert!(presences(&events, 500).iter().all(|v| v[0] != 9.0), "not the laptop's own view while the tablet leads");

    // The laptop takes over: she stays led, now with the laptop's view; the tablet no longer
    // leads her.
    laptop.set_lead(&nb, Some(&guest.node_id()), true).unwrap();
    wait_event(&events, "the laptop's view", |e| matches!(e, Event::Presence { viewport, .. } if viewport[0] == 9.0));
    wait("the tablet let go", || tablet.leading(&nb).1.is_empty());
    laptop.set_lead(&nb, Some(&guest.node_id()), false).unwrap();
    wait_event(&events, "free", |e| matches!(e, Event::Led { on: false, .. }));

    // The tablet leads everyone; when the tablet goes, she is free again.
    tablet.set_lead(&nb, None, true).unwrap();
    wait_event(&events, "led by the tablet", |e| matches!(e, Event::Led { on: true, .. }));
    tablet.shutdown();
    wait_event(&events, "free when the tablet went", |e| matches!(e, Event::Led { on: false, .. }));
}

/// An engine with a short stall limit (beats every fifth of it).
fn quick_stall(root: &Path, name: &str, stall: Duration) -> Engine {
    let mut o = EngineOptions::new(name);
    o.local_only = true;
    o.stall_after = Some(stall);
    Engine::start(root, o).expect("engine")
}

#[test]
fn a_guest_is_in_the_notebook_only_while_its_app_has_it_open() {
    // Reported for 0.48: "X ist beigetreten" came when X merely started n0te at home (its engine
    // syncs joined notebooks in the background). Now only opening the notebook counts.
    let (ro, rg, rh) = (root("att-o"), root("att-g"), root("att-h"));
    let owner = engine(&ro, "Laptop");
    let (nb, s1) = notebook_with_strokes(&ro, "Seminar", 1);
    let owner_events = owner.events().unwrap();
    let link = owner.create_invite(&nb, Role::ReadWrite, 0).unwrap();
    {
        let mia = engine(&rg, "Mia");
        let mia_events = mia.events().unwrap();
        mia.join(&link).unwrap();
        wait("mia syncs in the background", || strokes(&rg, &nb, &s1) == 1 && mia.joined()[0].online);
        std::thread::sleep(Duration::from_millis(600));
        assert!(owner.status().guests.is_empty(), "connected, but not in the notebook");
        assert_eq!(owner.list_invites()[0].online, 0);
        assert!(owner_events.try_iter().all(|e| !matches!(e, Event::GuestJoined { .. })), "nothing to announce");
        // Her edits still arrive (background sync).
        add_strokes(&rg, &nb, &s1, 1);
        mia.notify_local_change(&nb);
        wait("the owner has her stroke", || strokes(&ro, &nb, &s1) == 2);

        // She opens it: she is in, announced.
        mia.set_open("app", std::slice::from_ref(&nb));
        let e = wait_event(&owner_events, "mia came in", |e| matches!(e, Event::GuestJoined { .. }));
        assert!(matches!(&e, Event::GuestJoined { name, quiet: false, .. } if name == "Mia"), "{e:?}");
        assert_eq!(owner.status().guests.len(), 1);
        assert_eq!(owner.list_invites()[0].online, 1);
        // The owner opens it too: her "Geteilt mit mir" shows it live.
        assert!(!mia.joined()[0].live);
        owner.set_open("window-1", std::slice::from_ref(&nb));
        wait_event(&mia_events, "the joined list changed", |e| matches!(e, Event::GuestsChanged));
        wait("live at mia", || mia.joined()[0].live);
        // A second window with the same notebook, then the first closes: still open there.
        owner.set_open("window-2", std::slice::from_ref(&nb));
        owner.set_open("window-1", &[]);
        std::thread::sleep(Duration::from_millis(300));
        assert!(mia.joined()[0].live);
        owner.set_open("window-2", &[]);
        wait("not live any more", || !mia.joined()[0].live);

        // She closes it: gone from the list, while still syncing.
        mia.set_open("app", &[]);
        wait_event(&owner_events, "mia left", |e| matches!(e, Event::GuestLeft { quiet: false, .. }));
        assert!(owner.status().guests.is_empty());
        assert!(mia.joined()[0].online);
    }
    // n0te started again at home: back in the background, nothing announced.
    let _ = owner_events.try_iter().count();
    let mia = engine(&rg, "Mia");
    wait("mia back in the background", || mia.joined()[0].online);
    std::thread::sleep(Duration::from_millis(600));
    assert!(owner.status().guests.is_empty());
    assert!(owner_events.try_iter().all(|e| !matches!(e, Event::GuestJoined { .. })), "a restart at home announces nothing");

    // A guest of 0.48 never says: it is in while connected, as it always was.
    let mut o = EngineOptions::new("Ben");
    o.local_only = true;
    o.like_048 = true;
    let ben = Engine::start(&rh, o).unwrap();
    ben.join(&link).unwrap();
    let e = wait_event(&owner_events, "ben (0.48) is in", |e| matches!(e, Event::GuestJoined { .. }));
    assert!(matches!(&e, Event::GuestJoined { name, .. } if name == "Ben"), "{e:?}");
    assert_eq!(owner.status().guests.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), vec!["Ben"]);
    drop(ben);
    wait_event(&owner_events, "ben left", |e| matches!(e, Event::GuestLeft { .. }));
}

#[test]
fn summons_never_come_before_the_page_they_point_at() {
    // Reported for 0.48: "Holen" did nothing in the first seconds after a guest joined (the
    // summons came before the notebook) — and a page just added didn't work either.
    let (ro, rg) = (root("sw-o"), root("sw-g"));
    let owner = engine(&ro, "Laptop");
    let (nb, s1) = notebook_with_strokes(&ro, "Großes Heft", 40);
    let mia = guest(&rg, "Mia", &[&nb]);
    let events = mia.events().unwrap();
    mia.join(&owner.create_invite(&nb, Role::Read, 0).unwrap()).unwrap();
    // At once, as the owner sees her: by name.
    assert_eq!(owner.summon(&nb, Some(&mia.node_id()), &s1, [10.0, 20.0, 310.0, 420.0]).unwrap(), 1);
    let e = wait_event(&events, "summoned", |e| matches!(e, Event::Summoned { .. }));
    assert!(matches!(&e, Event::Summoned { sheet, viewport, .. } if *sheet == s1 && viewport[0] == 10.0), "{e:?}");
    let lib = Library::open(&rg).unwrap();
    assert!(lib.load_notebook(&nb).unwrap().sheet_specs().contains_key(&s1), "the page was there when the summons came");

    // A page added just now: the summons waits for it.
    let olib = Library::open(&ro).unwrap();
    let onb = olib.load_notebook(&nb).unwrap();
    let (_, fresh) = onb.add_sheet(None, 1, &SheetSpec::a4(Background::Grid)).unwrap();
    olib.save_notebook(&onb).unwrap();
    owner.summon(&nb, None, &fresh, [0.0, 0.0, 200.0, 300.0]).unwrap();
    owner.notify_local_change(&nb);
    let e = wait_event(&events, "summoned to the new page", |e| matches!(e, Event::Summoned { .. }));
    assert!(matches!(&e, Event::Summoned { sheet, .. } if *sheet == fresh), "{e:?}");
    assert!(Library::open(&rg).unwrap().load_notebook(&nb).unwrap().sheet_specs().contains_key(&fresh), "the new page was there");

    // Someone who hasn't opened the notebook isn't brought anywhere by "Alle zu mir holen".
    mia.set_open("app", &[]);
    wait("mia not in", || owner.status().guests.is_empty());
    assert!(owner.summon(&nb, None, &s1, [0.0, 0.0, 1.0, 1.0]).is_err(), "nobody in the notebook");
    // By name it waits until she opens it.
    owner.summon(&nb, Some(&mia.node_id()), &s1, [5.0, 5.0, 105.0, 105.0]).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    assert!(events.try_iter().all(|e| !matches!(e, Event::Summoned { .. })), "not before she opens it");
    mia.set_open("app", std::slice::from_ref(&nb));
    wait_event(&events, "summoned once she opened it", |e| matches!(e, Event::Summoned { viewport, .. } if viewport[0] == 5.0));
}

#[test]
fn a_stalled_link_to_the_owner_is_noticed_and_dialled_again() {
    // Reported for 0.48: a guest's view froze (nothing new came), while its app still worked.
    let (ro, rg, rh) = (root("st-o"), root("st-g"), root("st-h"));
    let stall = Duration::from_secs(2);
    let owner = quick_stall(&ro, "Laptop", stall);
    let (nb, s1) = notebook_with_strokes(&ro, "Protokoll", 1);
    let mia = quick_stall(&rg, "Mia", stall);
    mia.set_open("app", std::slice::from_ref(&nb));
    let events = mia.events().unwrap();
    mia.join(&owner.create_invite(&nb, Role::ReadWrite, 0).unwrap()).unwrap();
    wait("mia has it", || strokes(&rg, &nb, &s1) == 1 && mia.joined()[0].online);
    // Beats went both ways for a while: the link counts as alive.
    std::thread::sleep(Duration::from_millis(1500));
    let _ = events.try_iter().count();

    // The owner's side stops sending (the connection itself stays up).
    owner.hold_writes(true);
    add_strokes(&ro, &nb, &s1, 1);
    owner.notify_local_change(&nb);
    wait_event(&events, "the stall noticed", |e| matches!(e, Event::HostOnline { online: false, .. }));
    wait_event(&events, "dialled again", |e| matches!(e, Event::HostOnline { online: true, .. }));
    owner.hold_writes(false);
    wait("the stroke arrives after all", || strokes(&rg, &nb, &s1) == 2);

    // A guest that never beats (0.48) is never cut off for its silence.
    let mut o = EngineOptions::new("Ben");
    o.local_only = true;
    o.like_048 = true;
    let ben = Engine::start(&rh, o).unwrap();
    let owner_events = owner.events().unwrap();
    ben.join(&owner.create_invite(&nb, Role::Read, 0).unwrap()).unwrap();
    wait_event(&owner_events, "ben in", |e| matches!(e, Event::GuestJoined { name, .. } if name == "Ben"));
    std::thread::sleep(stall * 3);
    assert!(owner_events.try_iter().all(|e| !matches!(e, Event::GuestLeft { .. })), "ben stays");
    // (Android tells of network changes; nothing breaks.)
    mia.network_change();
    add_strokes(&ro, &nb, &s1, 1);
    owner.notify_local_change(&nb);
    wait("still syncing", || strokes(&rg, &nb, &s1) == 3);
}

#[test]
fn an_invite_for_one_person_lets_in_that_persons_devices_and_nobody_else() {
    let (ro, rl, rt, rs, ru) = (root("pp-o"), root("pp-l"), root("pp-t"), root("pp-s"), root("pp-u"));
    let owner = engine(&ro, "Alex");
    let (nb, s1) = notebook_with_strokes(&ro, "Nur für Mia", 1);
    let link = owner.create_invite_with(&nb, Role::ReadWrite, 0, InviteOptions { person: true, ..Default::default() }).unwrap();
    assert!(owner.list_invites()[0].person);
    // Mia's laptop and tablet are paired; her laptop uses the link first.
    let laptop = guest(&rl, "Laptop", &[&nb]);
    let tablet = guest(&rt, "Tablet", &[&nb]);
    pair(&laptop, &tablet);
    laptop.join(&link).unwrap();
    wait("the laptop is in", || owner.status().guests.len() == 1);
    // Her tablet may come in with the same link; a stranger may not.
    wait("the tablet is let in", || tablet.join(&link).is_ok());
    wait("both of hers are in", || owner.status().guests.len() == 2);
    let stranger = guest(&rs, "Sam", &[&nb]);
    let err = stranger.join(&link).unwrap_err().to_string();
    assert!(err.contains("nur für eine Person"), "{err}");
    // A device she pairs later comes in too.
    let phone = guest(&ru, "Handy", &[&nb]);
    let code = laptop.pair_code().unwrap();
    phone.accept_pair(&code).unwrap();
    wait("the new device is let in", || phone.join(&link).is_ok());
    wait("three of hers", || owner.status().guests.len() == 3);
    wait("it syncs", || strokes(&ru, &nb, &s1) == 1);
    assert_eq!(owner.list_invites()[0].members, 3);
    // An invite for everyone with the link (the default) lets the stranger in.
    stranger.join(&owner.create_invite(&nb, Role::Read, 0).unwrap()).unwrap();
}

#[test]
fn an_own_devices_guests_show_quietly_when_it_comes_back_and_renames_show_too() {
    let (rl, rt, rg) = (root("qr-l"), root("qr-t"), root("qr-g"));
    let laptop = engine(&rl, "Laptop");
    let tablet = engine(&rt, "Tablet");
    pair(&laptop, &tablet);
    wait("online", || laptop.devices().iter().all(|d| d.online) && tablet.devices().iter().all(|d| d.online));
    let (nb, sheet) = notebook_with_strokes(&rl, "Seminar", 1);
    wait("the tablet has the notebook", || strokes(&rt, &nb, &sheet) == 1);
    let mia = guest(&rg, "Mia", &[&nb]);
    {
        let tablet_events = tablet.events().unwrap();
        mia.join(&laptop.create_invite(&nb, Role::Read, 0).unwrap()).unwrap();
        let e = wait_event(&tablet_events, "mia came, told on the tablet", |e| matches!(e, Event::GuestJoined { .. }));
        assert!(matches!(&e, Event::GuestJoined { quiet: false, .. }), "{e:?}");
        // She renames herself: the tablet's list shows it.
        mia.set_names(None, Some("Mia K."));
        wait_event(&tablet_events, "the list changed", |e| matches!(e, Event::GuestsChanged | Event::NamesChanged));
        wait("renamed on the tablet", || tablet.status().guests.iter().any(|g| g.name == "Mia K."));
    }
    // The tablet restarts: the laptop's guest is listed at once, without "… ist dazugekommen".
    drop(tablet);
    let tablet = engine(&rt, "Tablet");
    let tablet_events = tablet.events().unwrap();
    wait("listed again", || tablet.status().guests.iter().any(|g| g.device == mia.node_id() && g.via.is_some()));
    std::thread::sleep(Duration::from_millis(300));
    let joins: Vec<Event> = tablet_events.try_iter().filter(|e| matches!(e, Event::GuestJoined { .. })).collect();
    assert!(joins.iter().all(|e| matches!(e, Event::GuestJoined { quiet: true, .. })), "{joins:?}");
    // The laptop goes: she goes from the tablet's list, quietly (she didn't leave).
    drop(laptop);
    let e = wait_event(&tablet_events, "gone with the laptop", |e| matches!(e, Event::GuestLeft { .. }));
    assert!(matches!(&e, Event::GuestLeft { quiet: true, .. }), "{e:?}");
    assert!(tablet.status().guests.is_empty());
}

#[test]
fn a_page_that_could_not_be_stored_is_asked_for_again() {
    // Another program (a virus scanner, a full drive) can keep a page from being written for a
    // moment. The sender takes it as sent: without asking again it was missing until the next
    // change or reconnect.
    let (ra, rb) = (root("sa"), root("sb"));
    let a = engine(&ra, "Laptop");
    let (nb, sheet) = notebook_with_strokes(&ra, "Gesperrt", 1);
    let mut b = engine(&rb, "Tablet");
    pair(&a, &b);
    wait("arrives on B", || strokes(&rb, &nb, &sheet) == 1);
    b.shutdown();
    drop(b);
    wait("A sees B offline", || a.devices().iter().all(|d| !d.online));
    add_strokes(&ra, &nb, &sheet, 1);
    // B's page file is in the way: a folder where it should be.
    let file = rb.join("notebooks").join(&nb).join("sheets").join(format!("{sheet}.loro"));
    let bytes = std::fs::read(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    let b = engine(&rb, "Tablet");
    let events = b.events().unwrap();
    wait_event(&events, "B says it couldn't store", |e| matches!(e, Event::SyncError { .. }));
    // (Longer than the announces the rest of the notebook's news set off.)
    std::thread::sleep(Duration::from_millis(1500));
    std::fs::remove_dir(&file).unwrap();
    std::fs::write(&file, bytes).unwrap();
    wait("B has the stroke after all", || strokes(&rb, &nb, &sheet) == 2);
}
