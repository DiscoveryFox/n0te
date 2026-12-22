//! A person: the Ed25519 person key and the signed card (name, colour, list of devices).
//!
//! The person key is on every own device, so a lost device holds it too. A card therefore needs
//! two signatures: the person key's and one of a key on the *previous* card: a device, or the
//! recovery key that lies in the vault. Messages are signed by device keys, never by the person
//! key, for the same reason.
//!
//! What a friend believes ([`Trust`]) is more than the card with the highest number:
//!
//! * **Off the list is off for good.** Once a believed device took another one off, no card brings
//!   it back, whatever its number is.
//! * **In doubt nobody.** If two lists each take the other's signer off (a lost device and its
//!   owner, say), nobody can tell from here who is right. Then only devices on both lists are
//!   believed, until the two people compare four words again. A device may object like this for
//!   [`OBJECT_DAYS`] after its removal was heard of.
//! * **Words settle it**: a card that came with compared words counts, whatever was known before.
//!
//! A recovery key is worth as much as a device on the list, no more: the own devices know it too.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::codec::{clean_name, dec, enc};
use crate::crypto::{Random, Secret, hash, seal_public, sign, sign_public, verify};
use crate::{DAY, Error, Millis, Result, hex};

pub const MAX_DEVICES: usize = 8;
const MAX_GONE: usize = 64;
const MAX_RECOVERY: usize = 8;
const MAX_NAME: usize = 64;
pub(crate) const MAX_HINTS: usize = 8;
pub(crate) const MAX_HINT: usize = 256;
/// Far beyond any real count: "one more" never runs over.
const MAX_COUNTER: u64 = 1 << 48;
/// How far an own device may be ahead (a way back from the vault leaps 1000). Without this a lost
/// device could bring the count to its end, and no change would be possible any more.
const MAX_JUMP: u64 = 10_000;
/// The latest cards a chain keeps, and with the older ones that are needed to follow it.
const RECENT: usize = 8;
const MAX_CHAIN: usize = 24;
const MAX_CHAIN_BYTES: usize = 64 << 10;
/// How long a device that was taken off can still bring its person into doubt.
pub const OBJECT_DAYS: u64 = 14;
pub(crate) const MAX_CARD: usize = 8 << 10;

const CARD: &str = "n0te friends card v1";

macro_rules! id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        pub struct $name(pub [u8; 32]);
        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(&hex(&self.0))
            }
        }
        impl std::fmt::Debug for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}({})", stringify!($name), &hex(&self.0)[..8])
            }
        }
        impl std::str::FromStr for $name {
            type Err = Error;
            fn from_str(s: &str) -> Result<Self> {
                let b = data_encoding::HEXLOWER.decode(s.as_bytes()).map_err(|_| Error::Unreadable)?;
                Ok($name(b.try_into().map_err(|_| Error::Unreadable)?))
            }
        }
    };
}
pub(crate) use id;

id!(
    /// A person: their public key. Someone who lost every device and has no vault is a new person.
    PersonId
);
id!(
    /// One device of a person: its public signing key (made for friends, not iroh's).
    DeviceId
);

/// The iroh endpoint id of a device: where to reach it. A hint only, never proof of who is there.
pub type Endpoint = [u8; 32];

/// One device on a card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub id: DeviceId,
    /// Its X25519 key: parcels are sealed to it.
    pub seal: [u8; 32],
    pub endpoint: Endpoint,
    pub name: String,
    pub added: Millis,
}

/// What a person tells friends about themselves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    pub person: PersonId,
    pub name: String,
    /// The colour of the round picture (0xAARRGGBB).
    pub colour: u32,
    /// Counts up with every change; friends never go back.
    pub counter: u64,
    pub devices: Vec<Device>,
    /// Keys that never count again: devices taken off the list (their old messages stay readable)
    /// and recovery keys that were replaced.
    pub gone: Vec<DeviceId>,
    /// Keys that may sign the next card although they are no device: the vault's.
    pub recovery: Vec<[u8; 32]>,
    /// Where friends can deliver, in the engine's own words (relays this person reads). In here
    /// because it is signed and counted: nobody can put an old list back in place.
    pub hints: Vec<String>,
}

impl Card {
    pub fn device(&self, id: &DeviceId) -> Option<&Device> {
        self.devices.iter().find(|d| d.id == *id)
    }
    pub fn has_endpoint(&self, e: &Endpoint) -> bool {
        self.devices.iter().any(|d| d.endpoint == *e)
    }
    fn may_sign_next(&self, by: &[u8; 32]) -> bool {
        self.devices.iter().any(|d| d.id.0 == *by) || self.recovery.contains(by)
    }
    fn check(&self) -> Result<()> {
        let ok = (1..=MAX_DEVICES).contains(&self.devices.len())
            && self.counter <= MAX_COUNTER
            && self.gone.len() <= MAX_GONE
            && self.recovery.len() <= MAX_RECOVERY
            && !self.recovery.iter().any(|r| self.gone.contains(&DeviceId(*r)))
            && self.hints.len() <= MAX_HINTS
            && self.hints.iter().all(|h| h.len() <= MAX_HINT)
            && self.name.chars().count() <= MAX_NAME
            && self.devices.iter().enumerate().all(|(i, d)| d.name.chars().count() <= MAX_NAME && !self.gone.contains(&d.id) && self.devices[..i].iter().all(|e| e.id != d.id));
        if ok { Ok(()) } else { Err(Error::Unreadable) }
    }
    fn tidy(&mut self) {
        self.name = clean_name(&self.name, MAX_NAME);
        self.devices.iter_mut().for_each(|d| d.name = clean_name(&d.name, MAX_NAME));
        self.hints.retain(|h| !h.is_empty() && h.chars().all(|c| !c.is_control() && !c.is_whitespace()));
    }
    /// Off the list, for good.
    pub(crate) fn take_off(&mut self, who: impl IntoIterator<Item = DeviceId>) {
        for d in who {
            self.devices.retain(|x| x.id != d);
            self.recovery.retain(|r| *r != d.0);
            if !self.gone.contains(&d) {
                self.gone.push(d);
            }
        }
    }
}

/// A card with its two signatures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SignedCard {
    card: Vec<u8>,
    /// Who signs besides the person key: a device of the card before (the first card: its device).
    by: [u8; 32],
    sig_person: Vec<u8>,
    sig_by: Vec<u8>,
}

impl SignedCard {
    fn open(&self) -> Result<Card> {
        if self.card.len() > MAX_CARD {
            return Err(Error::TooBig);
        }
        let mut card: Card = dec(&self.card)?;
        card.check()?;
        verify(&card.person.0, CARD, &self.card, &self.sig_person)?;
        verify(&self.by, CARD, &self.card, &self.sig_by)?;
        card.tidy();
        Ok(card)
    }
    fn counter(&self) -> u64 {
        dec::<Card>(&self.card).map_or(0, |c| c.counter)
    }
    fn hash(&self) -> [u8; 32] {
        hash("n0te friends card id v1", &[&self.card])
    }
}

/// The latest cards of a person, oldest first: a friend who missed some follows step by step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Cards {
    chain: Vec<SignedCard>,
    #[serde(skip)]
    now: Option<Card>,
}

impl Cards {
    /// Reads a chain from someone met for the first time: every card counts, each signed by the
    /// one before.
    pub(crate) fn meet(mut chain: Cards) -> Result<Cards> {
        if chain.chain.is_empty() || chain.chain.len() > MAX_CHAIN {
            return Err(Error::Unreadable);
        }
        let mut last: Option<Card> = None;
        for s in &chain.chain {
            let c = s.open()?;
            if let Some(l) = &last
                && (c.person != l.person || c.counter <= l.counter || !l.may_sign_next(&s.by))
            {
                return Err(Error::Forged);
            }
            last = Some(c);
        }
        chain.now = last;
        Ok(chain)
    }

    pub(crate) fn card(&self) -> &Card {
        self.now.as_ref().expect("read through meet")
    }

    /// Only the latest card (for a code: small).
    pub(crate) fn short(&self) -> Cards {
        Cards { chain: self.chain.last().cloned().into_iter().collect(), now: self.now.clone() }
    }

    fn last(&self) -> &SignedCard {
        self.chain.last().expect("read through meet")
    }

    /// Who signed the latest card.
    pub(crate) fn signer(&self) -> DeviceId {
        DeviceId(self.last().by)
    }

    /// Who put a device on the list, if the chain still shows it.
    fn added_by(&self, d: &DeviceId) -> Option<DeviceId> {
        let cards: Vec<Card> = self.chain.iter().filter_map(|s| dec(&s.card).ok()).collect();
        let i = cards.iter().position(|c| c.device(d).is_some())?;
        let before = i.checked_sub(1).map_or(0, |b| cards[b].counter);
        (before + 1 == cards[i].counter).then(|| DeviceId(self.chain[i].by))
    }

    /// Not every card is kept, but whoever knew one of the older ones can still follow: besides
    /// the latest ones stay those that first listed a signer.
    fn trim(&mut self) {
        let n = self.chain.len();
        let mut room = MAX_CHAIN_BYTES;
        let fit = self.chain.iter().rev().take_while(|s| room.checked_sub(s.card.len()).map(|r| room = r).is_some()).count();
        if n <= RECENT || fit < n {
            self.chain.drain(..n - fit);
            return;
        }
        let cards: Vec<Option<Card>> = self.chain.iter().map(|s| dec(&s.card).ok()).collect();
        let mut keep: Vec<bool> = (0..n).map(|i| i + RECENT >= n).collect();
        for i in (0..n).rev().filter(|i| *i > 0) {
            if keep[i]
                && let Some(first) = cards[..i].iter().position(|c| c.as_ref().is_some_and(|c| c.may_sign_next(&self.chain[i].by)))
            {
                keep[first] = true;
            }
        }
        let mut k = keep.into_iter();
        self.chain.retain(|_| k.next().expect("one each"));
        let n = self.chain.len();
        self.chain.drain(..n.saturating_sub(MAX_CHAIN));
    }
}

// --- what is believed ---------------------------------------------------------------------------

/// What this device believes about someone else: their cards, and which devices on them not.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Trust {
    cards: Cards,
    /// Devices taken off or not believed, and when that was heard of here.
    off: BTreeMap<DeviceId, Millis>,
    /// Two lists contradict each other: until words are compared again.
    odd: bool,
    /// Signers whose lists were refused: said once each.
    refused: BTreeSet<DeviceId>,
    #[serde(skip)]
    now: Option<Card>,
}

/// What came of someone's cards.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Heard {
    Nothing,
    Changed,
    /// A list that isn't believed, for the first time from this signer: its device's entry.
    Refused(Option<Device>),
    /// From now on in doubt: the devices that aren't believed any more, or not yet.
    Doubt(Vec<Device>),
}

const MAX_OFF: usize = 256;
const MAX_REFUSED: usize = 16;

impl Trust {
    pub(crate) fn new(mut cards: Cards) -> Trust {
        cards.trim();
        let mut t = Trust { cards, off: BTreeMap::new(), odd: false, refused: BTreeSet::new(), now: None };
        t.sum();
        t
    }

    /// One that was stored or came from an own device.
    pub(crate) fn read(mut self) -> Result<Trust> {
        self.cards = Cards::meet(self.cards)?;
        self.sum();
        Ok(self)
    }

    fn sum(&mut self) {
        let mut c = self.cards.card().clone();
        c.take_off(self.off.keys().copied());
        if self.odd {
            // Whoever holds one of the devices knows the recovery key as well.
            c.recovery.clear();
        }
        self.now = Some(c);
    }

    /// The card as it is believed: devices that aren't are among the gone ones.
    pub(crate) fn card(&self) -> &Card {
        self.now.as_ref().expect("summed up")
    }
    /// As it was signed.
    pub(crate) fn cards(&self) -> &Cards {
        &self.cards
    }
    pub(crate) fn odd(&self) -> bool {
        self.odd
    }
    /// Devices on the signed card that aren't believed.
    pub(crate) fn disbelieved(&self) -> Vec<DeviceId> {
        self.cards.card().devices.iter().map(|d| d.id).filter(|d| self.off.contains_key(d)).collect()
    }
    /// Whether some device could still object to having been taken off.
    pub(crate) fn may_object(&self, now: Millis) -> bool {
        self.off.values().any(|t| now.abs_diff(*t) <= OBJECT_DAYS * DAY)
    }
    /// Whether the latest of these cards comes from someone believed.
    pub(crate) fn believes(&self, cards: &Cards) -> bool {
        cards.chain.last().is_some_and(|s| self.card().may_sign_next(&s.by) || self.cards.chain.contains(s))
    }

    fn put_off(&mut self, who: &[DeviceId], now: Millis) {
        for d in who {
            self.off.entry(*d).or_insert(now);
        }
        while self.off.len() > MAX_OFF {
            let Some(old) = self.off.iter().min_by_key(|(_, t)| **t).map(|(d, _)| *d) else { break };
            self.off.remove(&old);
        }
    }

    /// Takes in cards that came from anywhere. `vouched`: someone who has compared words with this
    /// person (an own device, a group's founder) says that they are theirs; then a step that is
    /// missing between does no harm.
    pub(crate) fn learn(&mut self, newer: &Cards, vouched: bool, now: Millis) -> Result<Heard> {
        // All of it or nothing: with an error nobody hears that something changed.
        let mut t = self.clone();
        let heard = t.follow(newer, vouched, now)?;
        *self = t;
        Ok(heard)
    }

    fn follow(&mut self, newer: &Cards, vouched: bool, now: Millis) -> Result<Heard> {
        if newer.chain.len() > MAX_CHAIN {
            return Err(Error::TooBig);
        }
        let (mut changed, mut refused, mut doubt) = (false, None, Vec::new());
        for s in &newer.chain {
            if self.cards.chain.contains(s) {
                continue;
            }
            // A cheap look first: old cards need no signature checks.
            let c: Card = dec(&s.card)?;
            let (known, head) = (self.card(), self.cards.card());
            if c.person != known.person {
                return Err(Error::Forged);
            }
            let by = DeviceId(s.by);
            let ahead = c.counter > head.counter;
            let takes: Vec<DeviceId> = known.devices.iter().map(|d| d.id).filter(|d| c.gone.contains(d)).collect();
            let gone = known.gone.contains(&by);
            if known.may_sign_next(&s.by) || (vouched && ahead && !gone) {
                // A list that takes off whoever signed the latest one counts in its place,
                // whatever the numbers say: else a lost device could count far ahead.
                let instead = c.gone.contains(&self.cards.signer());
                if !ahead && !instead && takes.is_empty() {
                    continue;
                }
                let c = s.open()?;
                self.put_off(&takes, now);
                if ahead || instead {
                    self.cards.chain.retain(|x| x.counter() < c.counter);
                    if !self.cards.chain.last().and_then(|x| dec::<Card>(&x.card).ok()).is_some_and(|x| x.may_sign_next(&s.by)) {
                        self.cards.chain.clear();
                    }
                    self.cards.chain.push(s.clone());
                    self.cards.trim();
                    self.cards.now = Some(c);
                }
                // Someone on both lists has spoken, and no one is left to doubt.
                self.odd &= !self.disbelieved().is_empty();
                self.sum();
                changed = true;
            } else if gone && takes.is_empty() {
                // Its old cards, or a device that doesn't know yet that it is off.
            } else if gone && self.off.get(&by).is_some_and(|t| now.abs_diff(*t) <= OBJECT_DAYS * DAY) {
                let c = s.open()?;
                let out: Vec<Device> = known.devices.iter().filter(|d| c.device(&d.id).is_none()).cloned().collect();
                let odd: Vec<Device> = c.devices.iter().filter(|d| known.device(&d.id).is_none()).chain(&out).cloned().collect();
                if odd.is_empty() {
                    continue; // it says the same: no objection
                }
                doubt = odd;
                self.put_off(&out.iter().map(|d| d.id).collect::<Vec<_>>(), now);
                self.odd = true;
                self.sum();
            } else if gone || ahead {
                let c = s.open()?;
                if self.refused.len() < MAX_REFUSED && self.refused.insert(by) {
                    refused = Some(c.device(&by).cloned());
                }
            }
        }
        Ok(match refused {
            _ if !doubt.is_empty() => Heard::Doubt(doubt),
            _ if changed => Heard::Changed,
            Some(d) => Heard::Refused(d),
            None => Heard::Nothing,
        })
    }

    /// Takes in what a group's founder doesn't believe either.
    pub(crate) fn distrust(&mut self, who: &[DeviceId], odd: bool, now: Millis) {
        self.put_off(who, now);
        self.odd |= odd;
        self.sum();
    }

    /// Takes in what another own device believes. Both compared the same words.
    pub(crate) fn join(&mut self, o: &Trust, now: Millis) -> Result<()> {
        let (mine, theirs) = (self.card().clone(), o.card().clone());
        self.learn(&o.cards, true, now)?;
        // Each of us believes someone the other one doesn't.
        self.odd |= o.odd || (theirs.devices.iter().any(|d| mine.gone.contains(&d.id)) && mine.devices.iter().any(|d| theirs.gone.contains(&d.id)));
        for (d, t) in &o.off {
            self.put_off(&[*d], *t);
        }
        self.refused.extend(&o.refused);
        self.sum();
        Ok(())
    }
}

/// This device's own two secret keys.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct DeviceKeys {
    pub sign: Secret,
    pub seal: Secret,
}

impl DeviceKeys {
    pub(crate) fn new(rng: &mut dyn Random) -> DeviceKeys {
        DeviceKeys { sign: Secret::new(rng), seal: Secret::new(rng) }
    }
    pub(crate) fn id(&self) -> DeviceId {
        DeviceId(sign_public(&self.sign))
    }
    pub(crate) fn entry(&self, endpoint: Endpoint, name: &str, now: Millis) -> Device {
        Device { id: self.id(), seal: seal_public(&self.seal), endpoint, name: clean_name(name, MAX_NAME), added: now }
    }
}

/// The own person: secret key and cards.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Me {
    pub secret: Secret,
    pub cards: Cards,
    /// Cards of this person that someone else made (see [`Me::deny`]).
    pub denied: Vec<[u8; 32]>,
}

impl Me {
    pub(crate) fn create(name: &str, colour: u32, device: Device, keys: &DeviceKeys, rng: &mut dyn Random) -> Me {
        let secret = Secret::new(rng);
        let card = Card { person: PersonId(sign_public(&secret)), name: clean_name(name, MAX_NAME), colour, counter: 1, devices: vec![device], gone: vec![], recovery: vec![], hints: vec![] };
        let mut me = Me { secret, cards: Cards { chain: vec![], now: None }, denied: vec![] };
        me.push(card, &keys.sign);
        me
    }

    fn push(&mut self, card: Card, by: &Secret) {
        let bytes = enc(&card);
        self.cards.chain.push(SignedCard { by: sign_public(by), sig_person: sign(&self.secret, CARD, &bytes), sig_by: sign(by, CARD, &bytes), card: bytes });
        self.cards.trim();
        self.cards.now = Some(card);
    }

    /// The own secret, for everything between the own devices.
    pub(crate) fn own_secret(&self) -> Secret {
        self.secret.derive("n0te friends own devices v1", &[])
    }

    /// Takes the cards of another own device. Two devices that changed the card at the same time
    /// end up with one that holds both changes; what either took off stays off.
    pub(crate) fn merge(&mut self, theirs: &Cards, by: &Secret) -> Result<Merged> {
        let theirs = Cards::meet(theirs.clone())?;
        let (mine, other) = (self.cards.card().clone(), theirs.card().clone());
        if other.person != mine.person || theirs.chain.iter().any(|s| self.denied.contains(&s.hash())) {
            return Err(Error::Forged);
        }
        let me = DeviceId(sign_public(by));
        if self.cards.chain.contains(theirs.last()) {
            return Ok(Merged::Same);
        }
        if other.counter.saturating_sub(mine.counter) > MAX_JUMP {
            return Err(Error::TooMany);
        }
        if other.gone.contains(&me) {
            return Ok(Merged::Out);
        }
        let ahead = theirs.chain.contains(self.cards.last());
        if ahead && !other.devices.iter().any(|d| mine.gone.contains(&d.id)) {
            self.cards = theirs;
            return Ok(Merged::Changed);
        }
        let take = (other.counter, enc(&other)) > (mine.counter, enc(&mine));
        let (first, second) = if take { (&other, &mine) } else { (&mine, &other) };
        let mut all = first.clone();
        all.devices.extend(second.devices.iter().filter(|d| first.device(&d.id).is_none()).cloned());
        all.recovery.extend(second.recovery.iter().filter(|r| !first.recovery.contains(r)));
        let mut off: Vec<DeviceId> = first.gone.iter().chain(&second.gone).copied().collect();
        // Whatever a device added that is off now is off with it; and if each list takes off
        // someone of the other one, only who is on both stays.
        let stale = [(&mine, &other), (&other, &mine)].map(|(a, b)| a.devices.iter().any(|d| b.gone.contains(&d.id)));
        for (i, (a, b, chain)) in [(&mine, &other, &self.cards), (&other, &mine, &theirs)].into_iter().enumerate() {
            if stale[i] {
                let fishy = |d: &&Device| b.device(&d.id).is_none() && (stale[1 - i] || chain.added_by(&d.id).is_none_or(|by| off.contains(&by)));
                let more: Vec<DeviceId> = a.devices.iter().filter(fishy).map(|d| d.id).filter(|d| *d != me).collect();
                off.extend(more);
            }
        }
        all.take_off(off);
        all.devices.truncate(MAX_DEVICES);
        all.recovery.truncate(MAX_RECOVERY);
        let changed = all != *first;
        let base = other.device(&me).is_some();
        if take && base {
            self.cards = theirs;
        }
        if (changed || (take && !base)) && all.device(&me).is_some() {
            self.change(by, |c| *c = all)?;
        }
        Ok(if take || changed { Merged::Changed } else { Merged::Same })
    }

    /// "Das war ich nicht": `out` took this device off, but not on this person's word. From the
    /// last own list on, whoever signed that one is off, and what they brought along.
    pub(crate) fn deny(&mut self, out: &Cards, by: &Secret) -> Result<()> {
        let me = DeviceId(sign_public(by));
        let step = out.chain.iter().find(|s| dec::<Card>(&s.card).is_ok_and(|c| c.gone.contains(&me))).unwrap_or(out.last());
        let (signer, hash) = (DeviceId(step.by), step.hash());
        let known = self.cards.card();
        let strange: Vec<DeviceId> = out.card().devices.iter().map(|d| d.id).filter(|d| known.device(d).is_none()).collect();
        let counter = out.card().counter.min(known.counter + MAX_JUMP);
        self.change(by, |c| {
            c.counter = c.counter.max(counter);
            let keys: Vec<DeviceId> = c.recovery.iter().map(|r| DeviceId(*r)).collect();
            c.take_off([signer].into_iter().chain(strange).chain(keys).filter(|d| *d != me));
        })?;
        self.denied.push(hash);
        Ok(())
    }

    /// Signs a changed card. `by`: a device of the current card, or the vault's recovery key.
    pub(crate) fn change(&mut self, by: &Secret, f: impl FnOnce(&mut Card)) -> Result<()> {
        let mut card = self.cards.card().clone();
        if !card.may_sign_next(&sign_public(by)) {
            return Err(Error::NotAllowed);
        }
        f(&mut card);
        card.counter += 1;
        card.tidy();
        // (So many that nobody gets there; the latest ones matter.)
        let n = card.gone.len();
        card.gone.drain(..n.saturating_sub(MAX_GONE));
        card.check().map_err(|_| Error::TooMany)?;
        self.push(card, by);
        Ok(())
    }
}

/// What came of another own device's cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Merged {
    Same,
    Changed,
    /// They took this device off.
    Out,
}

/// A stable id for the conversation of two people, the same on both sides.
pub(crate) fn pair(a: &PersonId, b: &PersonId) -> [u8; 32] {
    let (x, y) = if a < b { (a, b) } else { (b, a) };
    hash("n0te friends pair v1", &[&x.0, &y.0])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::SeededRandom;

    fn person(rng: &mut SeededRandom) -> (Me, DeviceKeys) {
        let k = DeviceKeys::new(rng);
        (Me::create("Lea", 1, k.entry([1; 32], "Tablet", 5), &k, rng), k)
    }
    fn add(me: &mut Me, by: &DeviceKeys, n: u8, rng: &mut SeededRandom) -> DeviceKeys {
        let k = DeviceKeys::new(rng);
        me.change(&by.sign, |c| c.devices.push(k.entry([n; 32], "Gerät", 6))).unwrap();
        k
    }
    fn take_off(me: &mut Me, by: &DeviceKeys, who: &DeviceKeys) {
        me.change(&by.sign, |c| c.take_off([who.id()])).unwrap();
    }
    fn trust(me: &Me) -> Trust {
        Trust::new(Cards::meet(me.cards.clone()).unwrap())
    }
    fn ids(c: &Card) -> Vec<DeviceId> {
        c.devices.iter().map(|d| d.id).collect()
    }

    #[test]
    fn friends_follow_a_card_step_by_step_and_never_back() {
        let mut rng = SeededRandom::new(1);
        let (mut me, tablet) = person(&mut rng);
        let first = trust(&me);
        let laptop = add(&mut me, &tablet, 2, &mut rng);
        let second = me.cards.clone();
        // The laptop takes the tablet off: a friend who only knows the first card follows both steps.
        take_off(&mut me, &laptop, &tablet);
        let mut friend = first.clone();
        assert_eq!(friend.learn(&me.cards, false, 9).unwrap(), Heard::Changed);
        assert_eq!(ids(friend.card()), [laptop.id()]);
        assert_eq!(friend.learn(&second, false, 9).unwrap(), Heard::Nothing, "an older card changes nothing");
        assert_eq!(friend.card().counter, 3);
        // Without the step between, the laptop's signature means nothing to that friend: said once.
        let mut friend = first.clone();
        assert!(matches!(friend.learn(&me.cards.short(), false, 9).unwrap(), Heard::Refused(Some(_))));
        assert_eq!(friend.learn(&me.cards.short(), false, 9).unwrap(), Heard::Nothing);
        assert_eq!(friend.card().counter, 1);
        // Unless someone vouches for it who compared words.
        assert_eq!(friend.learn(&me.cards.short(), true, 9).unwrap(), Heard::Changed);
    }

    #[test]
    fn a_lost_device_cannot_come_back_with_the_person_key() {
        let mut rng = SeededRandom::new(2);
        let (mut me, tablet) = person(&mut rng);
        let phone = add(&mut me, &tablet, 2, &mut rng);
        let laptop = add(&mut me, &tablet, 3, &mut rng);
        let mut friend = trust(&me);
        let mut thief = me.clone();
        take_off(&mut me, &tablet, &phone);
        friend.learn(&me.cards, false, 9).unwrap();
        for _ in 0..3 {
            thief.change(&phone.sign, |c| c.name = "Lea!".into()).unwrap();
        }
        assert_eq!(friend.learn(&thief.cards, false, 9).unwrap(), Heard::Nothing);
        assert_eq!((friend.card().name.as_str(), ids(friend.card())), ("Lea", vec![tablet.id(), laptop.id()]));
        assert!(me.change(&phone.sign, |_| ()).is_err(), "nor sign here");
        // Not through an own device either that had only heard of its many changes (more than a
        // chain holds), in either order.
        let mut other = thief.clone();
        let extra = add(&mut other, &phone, 9, &mut rng);
        for i in 0..30 {
            other.change(&phone.sign, |c| c.colour = i).unwrap();
        }
        let (a, b) = (me.cards.clone(), other.cards.clone());
        assert_eq!(me.merge(&b, &tablet.sign).unwrap(), Merged::Changed);
        assert_eq!(other.merge(&a, &laptop.sign).unwrap(), Merged::Changed);
        for m in [&me, &other] {
            assert_eq!(ids(m.cards.card()), [tablet.id(), laptop.id()]);
            assert!(m.cards.card().gone.contains(&extra.id()), "nor what it added");
        }
        assert_eq!(friend.learn(&me.cards, false, 9).unwrap(), Heard::Changed);
        assert_eq!(ids(friend.card()), [tablet.id(), laptop.id()]);
    }

    #[test]
    fn a_count_pushed_far_ahead_stops_nobody() {
        let mut rng = SeededRandom::new(5);
        let (mut me, tablet) = person(&mut rng);
        let phone = add(&mut me, &tablet, 2, &mut rng);
        let mut friend = trust(&me);
        let mut thief = me.clone();
        thief.change(&phone.sign, |c| c.counter = MAX_COUNTER - 1).unwrap();
        assert_eq!(friend.learn(&thief.cards, false, 9).unwrap(), Heard::Changed);
        assert!(thief.change(&phone.sign, |_| ()).is_err(), "nothing beyond the end");
        assert!(me.merge(&thief.cards, &tablet.sign).is_err(), "nor does an own device go there");
        // The removal counts all the same, and what the owner changes from then on.
        take_off(&mut me, &tablet, &phone);
        assert_eq!(friend.learn(&me.cards, false, 9).unwrap(), Heard::Changed);
        assert_eq!(ids(friend.card()), [tablet.id()]);
        me.change(&tablet.sign, |c| c.name = "Lea B.".into()).unwrap();
        friend.learn(&me.cards, false, 9).unwrap();
        assert_eq!(friend.card().name, "Lea B.");
        assert!(friend.clone().read().is_ok(), "and it can be read back");
    }

    #[test]
    fn two_lists_that_take_each_other_off_leave_nobody() {
        let mut rng = SeededRandom::new(6);
        let (mut me, tablet) = person(&mut rng);
        let phone = add(&mut me, &tablet, 2, &mut rng);
        let laptop = add(&mut me, &tablet, 3, &mut rng);
        let friend = trust(&me);
        let mut thief = me.clone();
        take_off(&mut me, &tablet, &phone);
        take_off(&mut thief, &phone, &tablet);
        let extra = add(&mut thief, &phone, 9, &mut rng);
        for (one, two) in [(&me, &thief), (&thief, &me)] {
            let mut f = friend.clone();
            assert_eq!(f.learn(&one.cards, false, 0).unwrap(), Heard::Changed);
            let mut late = f.clone();
            let Heard::Doubt(who) = f.learn(&two.cards, false, 13 * DAY).unwrap() else { panic!() };
            assert!(who.iter().any(|d| d.id == tablet.id()) && who.iter().any(|d| d.id == phone.id()));
            // Only the one that is on both lists, whatever either says from now on.
            for c in [&one.cards, &two.cards] {
                assert_eq!(f.learn(c, false, 13 * DAY).unwrap(), Heard::Nothing);
                assert_eq!((ids(f.card()), f.odd()), (vec![laptop.id()], true));
            }
            assert!(f.card().device(&extra.id()).is_none());
            // Too late to object: it stays as it is, but that is said.
            assert!(matches!(late.learn(&two.cards, false, 15 * DAY).unwrap(), Heard::Refused(Some(_))));
            assert!(!late.odd());
            // The laptop hears both and says what counts: nobody is left in doubt.
            let mut own = one.clone();
            own.merge(&two.cards, &laptop.sign).unwrap();
            assert_eq!(ids(own.cards.card()), [laptop.id()]);
            assert_eq!(f.learn(&own.cards, false, 14 * DAY).unwrap(), Heard::Changed);
            assert_eq!((ids(f.card()), f.odd()), (vec![laptop.id()], false));
        }
    }

    #[test]
    fn what_is_only_half_valid_changes_nothing() {
        let mut rng = SeededRandom::new(9);
        let (mut me, tablet) = person(&mut rng);
        let phone = add(&mut me, &tablet, 2, &mut rng);
        let (mut friend, before) = (trust(&me), me.clone());
        take_off(&mut me, &tablet, &phone);
        // One good step, and one that is broken.
        let mut half = me.cards.clone();
        let mut bad = half.last().clone();
        bad.card = enc(&Card { counter: me.cards.card().counter + 1, ..me.cards.card().clone() });
        half.chain.push(bad);
        let was = friend.clone();
        assert!(friend.learn(&half, false, 9).is_err());
        assert!(friend == was, "said to be an error, so nothing may have changed");
        assert_eq!(friend.learn(&me.cards, false, 9).unwrap(), Heard::Changed);
        // The phone's list has the same devices as the real one: that is no objection.
        let mut same = before;
        same.change(&phone.sign, |c| c.devices.retain(|d| d.id != phone.id())).unwrap();
        assert_eq!(friend.learn(&same.cards, false, 9).unwrap(), Heard::Nothing);
        assert!(!friend.odd() && ids(friend.card()) == [tablet.id()]);
    }

    #[test]
    fn it_was_not_me() {
        let mut rng = SeededRandom::new(7);
        let (mut me, tablet) = person(&mut rng);
        let phone = add(&mut me, &tablet, 2, &mut rng);
        let mut friend = trust(&me);
        let mut thief = me.clone();
        take_off(&mut thief, &phone, &tablet);
        let extra = add(&mut thief, &phone, 9, &mut rng);
        assert_eq!(me.merge(&thief.cards, &tablet.sign).unwrap(), Merged::Out);
        friend.learn(&thief.cards, false, 9).unwrap();
        me.deny(&thief.cards, &tablet.sign).unwrap();
        assert_eq!(ids(me.cards.card()), [tablet.id()]);
        assert!([phone.id(), extra.id()].iter().all(|d| me.cards.card().gone.contains(d)));
        assert!(me.merge(&thief.cards, &tablet.sign).is_err(), "that list never counts here again");
        assert!(matches!(friend.learn(&me.cards, false, 10).unwrap(), Heard::Doubt(_)));
        assert!(friend.card().devices.is_empty());
    }

    #[test]
    fn two_own_devices_changing_the_card_at_once_keep_both_changes() {
        let mut rng = SeededRandom::new(4);
        let (mut a, tablet) = person(&mut rng);
        let laptop = add(&mut a, &tablet, 2, &mut rng);
        let mut b = a.clone();
        let mut friend = trust(&a);
        add(&mut a, &tablet, 3, &mut rng);
        b.change(&laptop.sign, |c| c.colour = 9).unwrap();
        friend.learn(&b.cards, false, 9).unwrap();
        let (ca, cb) = (a.cards.clone(), b.cards.clone());
        a.merge(&cb, &tablet.sign).unwrap();
        b.merge(&ca, &laptop.sign).unwrap();
        assert_eq!(ids(a.cards.card()).len(), 3);
        for _ in 0..2 {
            let (ca, cb) = (a.cards.clone(), b.cards.clone());
            a.merge(&cb, &tablet.sign).unwrap();
            b.merge(&ca, &laptop.sign).unwrap();
        }
        assert_eq!(a.cards.card().devices.len(), b.cards.card().devices.len());
        assert_eq!(a.merge(&b.cards.clone(), &tablet.sign).unwrap(), Merged::Same, "settled");
        friend.learn(&a.cards, false, 9).unwrap();
        assert_eq!(friend.card().devices.len(), 3, "a friend who saw one side follows");
    }

    #[test]
    fn whoever_was_away_for_many_changes_still_follows() {
        let mut rng = SeededRandom::new(8);
        let (mut me, tablet) = person(&mut rng);
        let mut friend = trust(&me);
        let laptop = add(&mut me, &tablet, 2, &mut rng);
        for i in 0..40 {
            me.change(&laptop.sign, |c| c.colour = i).unwrap();
        }
        let phone = add(&mut me, &laptop, 3, &mut rng);
        for i in 0..40 {
            me.change(&phone.sign, |c| c.colour = i).unwrap();
        }
        assert!(me.cards.chain.len() <= RECENT + 3);
        assert!(Cards::meet(me.cards.clone()).is_ok());
        assert_eq!(friend.learn(&me.cards, false, 9).unwrap(), Heard::Changed);
        assert_eq!(friend.card(), me.cards.card());
    }

    #[test]
    fn changed_cards_and_too_many_devices_are_refused() {
        let mut rng = SeededRandom::new(3);
        let (mut me, k) = person(&mut rng);
        let mut bad = me.cards.clone();
        let n = bad.chain[0].card.len();
        bad.chain[0].card[n / 2] ^= 1;
        assert!(Cards::meet(bad).is_err());
        assert!(Cards::meet(Cards { chain: vec![], now: None }).is_err());
        let r = me.change(&k.sign, |c| {
            for i in 0..MAX_DEVICES {
                c.devices.push(DeviceKeys::new(&mut rng).entry([i as u8; 32], "x", 0));
            }
        });
        assert!(matches!(r, Err(Error::TooMany)));
        assert_eq!(me.cards.card().counter, 1);
    }
}
