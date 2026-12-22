//! The friends profile in the cloud's vault, for who loses every device: two small files under
//! the person's (shortened) id, sealed with the vault's key like everything there, and only while
//! a recovery code protects that key: whoever has the profile can pose as its person.
//!
//! People are saved soon after they changed, conversations once a day. All own devices write the
//! same files; before writing one looks whether another has just done so.

use n0te_cloud::manager::side::{Place, Side};
use n0te_core::friends::Vault;

use super::api::bad;
use super::notes::Saved;
use super::*;

/// Between a change and the copy; more for each own device before this one.
const SETTLE: Duration = Duration::from_secs(120);
const DAILY: Millis = n0te_friends::DAY;
/// A profile with years of conversations.
const MAX: usize = 200 << 20;

/// What lies beside the profile, to say whose it is without fetching all of it.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Head {
    v: u32,
    person: String,
    name: String,
    friends: u32,
    at: Millis,
    people: String,
    all: String,
}

/// Marks of who there is, and of that with the conversations: the same on every own device.
fn marks(f: &Friends) -> (String, String) {
    let mut h = blake3::Hasher::new();
    let mut add = |s: &str| {
        h.update(&(s.len() as u32).to_le_bytes());
        h.update(s.as_bytes());
    };
    add(&f.my_card().name);
    let mut friends = f.friends();
    friends.sort();
    for p in &friends {
        add(&format!("{p}{}", f.is_blocked(p)));
    }
    let mut groups = f.groups();
    groups.sort_by_key(|g| g.chat);
    for g in &groups {
        add(&format!("{}{}{}", g.chat, g.name, g.out));
        g.members.iter().for_each(|m| add(&m.0.to_string()));
    }
    // A device that was taken off knew the key in the vault: it needs a new one.
    let mut gone: Vec<String> = f.my_card().gone.iter().map(|d| d.to_string()).collect();
    gone.sort();
    gone.iter().for_each(|d| add(d));
    let people = h.finalize().to_hex()[..32].to_string();
    let mut chats: Vec<(ChatId, usize)> = f.chats().iter().map(|c| (c.chat, f.chat(&c.chat).map_or(0, |c| c.len()))).collect();
    chats.sort();
    for (c, n) in chats {
        h.update(&c.0);
        h.update(&(n as u64).to_le_bytes());
    }
    (people, h.finalize().to_hex()[..32].to_string())
}

fn anybody(f: &Friends) -> bool {
    !f.friends().is_empty() || !f.groups().is_empty()
}

fn cloud(inner: &Inner) -> Place {
    inner.cloud.get().map_or(Place::None, |c| c.side())
}

/// The vault, if one is open and protected.
pub(super) fn place(inner: &Inner) -> Option<Side> {
    if let Place::Protected(s) = cloud(inner) { Some(s) } else { None }
}

/// How long until the next copy (None: nothing to save, or nowhere).
pub(super) fn due(inner: &Inner, run: &Run) -> Option<Duration> {
    let saved = lock(&run.notes).saved.clone();
    let side = match cloud(inner) {
        Place::Protected(s) => s,
        Place::Open(s) => {
            // The code was given up: the profile must not lie there any more.
            if saved.at > 0 {
                run.rt.spawn_blocking(move || s.clear());
                run.note(|n| n.saved = Saved::default());
            }
            return None;
        }
        Place::None => return None,
    };
    if run.removed.load(Ordering::Relaxed) {
        return None;
    }
    let (any, (people, all), before) = run.read(|f| {
        let mut own: Vec<_> = f.my_card().devices.iter().map(|d| d.id).collect();
        own.sort();
        (anybody(f), marks(f), own.iter().position(|d| *d == f.my_device()).unwrap_or(0))
    });
    let settle = inner.friends.opts.settle.unwrap_or(SETTLE + Duration::from_secs(90) * before as u32);
    if !any || (saved.vault == side.vault() && saved.mark == format!("{people}{all}")) {
        None
    } else if saved.vault != side.vault() || !saved.mark.starts_with(&people) {
        Some(settle)
    } else {
        Some(settle + Duration::from_millis((saved.at + DAILY).saturating_sub(run.now()).min(DAILY)))
    }
}

fn names(person: &str) -> (String, String) {
    let p = &person[..person.len().min(32)];
    (format!("{p}.h"), format!("{p}.f"))
}

/// Puts a copy into the vault, unless an own device did it just now. Runs beside everything else.
pub(super) fn save(run: &Run, side: &Side) -> std::result::Result<Saved, String> {
    let e = |e: n0te_cloud::Error| e.to_string();
    side.check().map_err(e)?;
    let now = run.now();
    let (card, friends, (people, all)) = run.read(|f| (f.my_card().clone(), f.friends().len() as u32, marks(f)));
    let person = card.person.to_string();
    let (head, body) = names(&person);
    let mark = format!("{people}{all}");
    let there: Option<Head> = side.get(&head).ok().flatten().and_then(|b| serde_json::from_slice(&b).ok());
    if let Some(h) = there.filter(|h| h.person == person && h.people == people && (h.all == all || now.saturating_sub(h.at) < DAILY)) {
        return Ok(Saved { at: h.at, mark: format!("{}{}", h.people, h.all), vault: side.vault().into() });
    }
    let bundle = run.change(|f, now| f.vault(true, now)).map_err(|e| e.to_string())?;
    if bundle.len() > MAX {
        return Err(format!("too big: {}", bundle.len()));
    }
    let h = Head { v: 1, person, name: card.name, friends, at: now, people, all };
    side.put(&body, &bundle).and_then(|()| side.put(&head, &serde_json::to_vec(&h).expect("serializable"))).map_err(e)?;
    // Whoever has a device from before a restore can't come back with its key any more.
    run.change(|f, now| f.vault_stored(now)).map_err(|e| e.to_string())?;
    Ok(Saved { at: now, mark, vault: side.vault().into() })
}

/// The line in the settings.
pub(super) fn shown(inner: &Inner, run: &Run) -> Vault {
    if !run.read(anybody) {
        return Vault { state: "none".into(), ..Vault::default() };
    }
    let saved = lock(&run.notes).saved.clone();
    let state = match cloud(inner) {
        Place::None => "none",
        Place::Open(_) => "open",
        Place::Protected(s) if saved.vault == s.vault() && saved.mark.starts_with(&run.read(|f| marks(f).0)) => "saved",
        Place::Protected(_) => "due",
    };
    Vault { state: state.into(), at: saved.at, ..Vault::default() }
}

/// The profiles in the vault, the latest first.
fn found(side: &Side) -> n0te_cloud::Result<Vec<Head>> {
    let mut all: Vec<Head> = Vec::new();
    for name in side.list()?.iter().filter(|n| n.ends_with(".h")).take(16) {
        all.extend(side.get(name)?.and_then(|b| serde_json::from_slice::<Head>(&b).ok()).filter(|h| h.v == 1 && h.person.len() == 64));
    }
    all.sort_by_key(|h| std::cmp::Reverse(h.at));
    Ok(all)
}

impl Engine {
    /// Looks for a friends profile in the cloud's vault, because the user asked (the first page
    /// of friends on a device that has none). Waits for the network.
    pub fn friends_vault_find(&self) -> Result<Vault> {
        if !n0te_core::friends::enabled() {
            return Ok(Vault { state: "none".into(), ..Vault::default() });
        }
        let side = match cloud(&self.inner) {
            Place::Protected(s) => s,
            Place::Open(_) => return Ok(Vault { state: "open".into(), ..Vault::default() }),
            Place::None => return Ok(Vault { state: "none".into(), ..Vault::default() }),
        };
        let h = found(&side).map_err(|e| Error::Net(e.to_string()))?.into_iter().next();
        Ok(h.map_or(Vault { state: "none".into(), ..Vault::default() }, |h| Vault { state: "found".into(), at: h.at, name: n0te_friends::clean(&h.name, 64), friends: h.friends }))
    }

    /// Brings that profile back: this device becomes the person's only one, friends are told.
    /// Only right for who lost all the others.
    pub fn friends_vault_restore(&self) -> Result<()> {
        if self.inner.friends.exists() && self.inner.friends.get().is_ok_and(|r| r.read(anybody)) {
            return Err(bad("Auf diesem Gerät gibt es schon Freunde."));
        }
        let side = place(&self.inner).ok_or_else(|| bad("Die Cloud ist gerade nicht erreichbar oder nicht geschützt."))?;
        let net = |e: n0te_cloud::Error| Error::Net(e.to_string());
        let h = found(&side).map_err(net)?.into_iter().next().ok_or_else(|| bad("In der Cloud liegt kein Freunde-Profil."))?;
        let bundle = side.get(&names(&h.person).1).map_err(net)?.ok_or_else(|| bad("In der Cloud liegt kein Freunde-Profil."))?;
        self.ask_hub(|done| Cmd::Restore { bundle, done })
    }
}
