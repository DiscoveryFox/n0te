//! Groups up to eight people ("Lerngruppe").
//!
//! The founder keeps the list of members and signs it. Every change gets a new number and a new
//! group secret, sent only to who is in the new list. Parcels to the group are sealed to every
//! member's devices and mixed with the group secret, so whoever was removed reads nothing new:
//! no wrapped key is made for them, and the old secret no longer gives the mailbox address.
//!
//! A group's id is the hash of its first founder and a random seed, and whoever hands the group
//! on signs that. So nobody can make up a group with the id of another one, or of two people's
//! own conversation ([`crate::person::pair`] uses another hash).
//!
//! A list from someone else is an invitation until this person accepts it.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::chat::ChatId;
use crate::codec::{clean_name, dec, enc};
use crate::crypto::{Secret, hash, sign, verify};
use crate::person::{Barred, Card, Cards, DeviceId, PersonId, Trust};
use crate::{Error, Millis, Result};

pub const MAX_MEMBERS: usize = 8;
const GROUP: &str = "n0te friends group v1";
/// Old secrets kept, for parcels still on their way.
const MAX_SECRETS: usize = 6;
const MAX_HANDOVERS: usize = 16;
/// Former members the list still names, for who was away meanwhile.
pub(crate) const MAX_PAST: usize = 8;
/// Far beyond any real count; keeps "one more" from running over.
const MAX_EPOCH: u64 = 1 << 48;
/// How far one list may be ahead of the one known (a way back from the vault leaps 1000).
pub(crate) const MAX_JUMP: u64 = 10_000;
pub(crate) const MAX_GROUP_NAME: usize = 100;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Member {
    pub person: PersonId,
    /// The conversation's clock when they came in: nobody sends them what was before.
    pub since: u64,
    /// The list that took them in: an older goodbye doesn't count.
    pub epoch: u64,
    /// So members who aren't friends of each other can write to each other.
    pub cards: Cards,
    /// When the founder last compared words with them.
    pub compared: u64,
    /// Whom the founder doesn't believe although the cards say nothing against them.
    pub off: Vec<Barred>,
}

/// Someone who was a member: what they wrote until then stays theirs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Past {
    pub person: PersonId,
    pub until: u64,
    pub cards: Cards,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct State {
    pub id: ChatId,
    /// Who began the group, and the random part of its id.
    pub first: PersonId,
    pub seed: [u8; 32],
    pub name: String,
    pub founder: PersonId,
    pub epoch: u64,
    /// The hash of this list's secret, so that nobody can deliver the list with another one.
    pub lock: [u8; 32],
    pub members: Vec<Member>,
    pub past: Vec<Past>,
}

pub(crate) fn group_id(first: &PersonId, seed: &[u8; 32]) -> ChatId {
    ChatId(hash("n0te friends group id v1", &[&first.0, seed]))
}

impl State {
    fn read_cards(&mut self) -> Result<()> {
        for (person, cards) in self.members.iter_mut().map(|m| (m.person, &mut m.cards)).chain(self.past.iter_mut().map(|p| (p.person, &mut p.cards))) {
            *cards = Cards::meet(cards.clone())?;
            if cards.card().person != person {
                return Err(Error::Forged);
            }
        }
        Ok(())
    }
    pub(crate) fn member(&self, p: &PersonId) -> Option<&Member> {
        self.members.iter().find(|m| m.person == *p)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct SignedState {
    state: Vec<u8>,
    device: DeviceId,
    sig: Vec<u8>,
}

impl SignedState {
    pub(crate) fn make(state: &State, device: DeviceId, key: &Secret) -> SignedState {
        let bytes = enc(state);
        SignedState { device, sig: sign(key, GROUP, &bytes), state: bytes }
    }
    /// Which group it is about (nothing is checked yet).
    pub(crate) fn id(&self) -> Result<ChatId> {
        dec::<State>(&self.state).map(|s| s.id)
    }
    pub(crate) fn epoch(&self) -> Result<u64> {
        dec::<State>(&self.state).map(|s| s.epoch)
    }
    /// Reads and checks a state that `founder` must have signed.
    fn open(&self, founder: &Card) -> Result<State> {
        let mut s: State = dec(&self.state)?;
        if s.id != group_id(&s.first, &s.seed) {
            return Err(Error::Forged);
        }
        if founder.device(&self.device).is_none() {
            return Err(Error::NotAllowed);
        }
        verify(&self.device.0, GROUP, &self.state, &self.sig)?;
        if s.members.len() > MAX_MEMBERS || s.members.is_empty() || s.past.len() > MAX_PAST || s.epoch > MAX_EPOCH {
            return Err(Error::TooMany);
        }
        // (Nobody came in with a later list than this one: they could never leave.)
        if s.members.iter().any(|m| m.epoch > s.epoch) {
            return Err(Error::Forged);
        }
        s.read_cards()?;
        let people: BTreeSet<PersonId> = s.members.iter().map(|m| m.person).collect();
        if people.len() != s.members.len() || !people.contains(&s.founder) {
            return Err(Error::Forged);
        }
        s.name = clean_name(&s.name, MAX_GROUP_NAME);
        Ok(s)
    }
}

/// What the founder sends to each member.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct GroupNews {
    pub signed: SignedState,
    /// The states in which one founder passed the group on to the next, oldest first.
    pub handovers: Vec<SignedState>,
    pub secret: Secret,
}

/// What is known of a member who isn't a friend.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Mate {
    pub trust: Trust,
    compared: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Group {
    pub state: State,
    pub signed: SignedState,
    pub handovers: Vec<SignedState>,
    /// The latest last.
    pub secrets: Vec<(u64, Secret)>,
    /// Members who said they leave, until a list of the founder is without them (or takes them in
    /// again). Whoever else heard of it is unknown, so they still count as listening.
    pub leaving: BTreeSet<PersonId>,
    /// Members who have said something here since they were invited: they accepted.
    pub here: BTreeSet<PersonId>,
    /// This person left, or was taken out, when this was the latest list; and the membership
    /// they accepted ([`Member::epoch`]). Whoever is taken in again is asked again.
    pub left: u64,
    pub accepted: u64,
    /// What follows from it ([`Group::look`]): this person isn't in it any more (the conversation
    /// stays readable).
    pub out: bool,
    /// An invitation: nothing goes out and nothing is taken until it is accepted.
    pub open: bool,
    /// Who invited.
    pub by: PersonId,
    /// Not shown any more; stays only until the goodbye is delivered.
    pub deleted: bool,
    pub mates: BTreeMap<PersonId, Mate>,
    /// The highest number each device signed: an old list never counts again.
    epochs: BTreeMap<DeviceId, u64>,
}

pub(crate) fn lock_of(secret: &Secret) -> [u8; 32] {
    hash("n0te friends group secret v1", &[&secret.0])
}

/// Which of two lists counts: the higher number, and between two with the same one (two devices
/// of the founder at once) the same one everywhere.
fn rank(s: &SignedState) -> (u64, [u8; 32]) {
    (s.epoch().unwrap_or(0), hash("n0te friends group rank v1", &[&s.state]))
}

/// In both lists, and not taken in anew in between.
fn same_stay(a: &State, b: &State, p: &PersonId) -> bool {
    a.member(p).zip(b.member(p)).is_some_and(|(a, b)| a.epoch == b.epoch)
}

impl Group {
    /// A group this person founds.
    pub(crate) fn new(state: State, signed: SignedState, secret: Secret, now: Millis) -> Group {
        let (epoch, by) = (state.epoch, state.founder);
        let mut g = Group { signed, handovers: vec![], secrets: vec![(epoch, secret)], leaving: BTreeSet::new(), here: BTreeSet::new(), left: 0, accepted: epoch, out: false, open: false, by, deleted: false, mates: BTreeMap::new(), epochs: BTreeMap::new(), state };
        g.meet_mates(now);
        g
    }

    /// Whether `me` is in it, by the latest list and what they said themselves.
    pub(crate) fn look(&mut self, me: &PersonId) {
        let since = self.state.member(me).map(|m| m.epoch).filter(|e| *e > self.left);
        self.out = since.is_none();
        self.open = since.is_some_and(|e| e > self.accepted);
    }

    /// Yes to the invitation.
    pub(crate) fn accept(&mut self, me: &PersonId) {
        self.accepted = self.accepted.max(self.state.member(me).map_or(0, |m| m.epoch));
        self.look(me);
    }

    /// `me` is out as of a list, by their own word or the founder's.
    pub(crate) fn leave(&mut self, me: &PersonId, epoch: u64) {
        self.left = self.left.max(epoch);
        self.look(me);
    }

    /// A group someone invites to.
    pub(crate) fn join(news: GroupNews, founder: &Card, now: Millis) -> Result<Group> {
        if news.handovers.len() > MAX_HANDOVERS {
            return Err(Error::TooMany);
        }
        let state = news.signed.open(founder)?;
        if state.founder != founder.person || state.lock != lock_of(&news.secret) {
            return Err(Error::Forged);
        }
        // From whoever began it, step by step, to who invites. (Each step names its signer's
        // card, and that is signed by the person themselves.)
        let (mut lead, mut epoch) = (state.first, 0);
        for h in &news.handovers {
            let mut s: State = dec(&h.state)?;
            s.read_cards()?;
            let s = h.open(s.member(&lead).ok_or(Error::Forged)?.cards.card())?;
            if s.id != state.id || s.epoch <= epoch {
                return Err(Error::Forged);
            }
            (lead, epoch) = (s.founder, s.epoch);
        }
        if lead != state.founder || state.epoch < epoch {
            return Err(Error::Forged);
        }
        let mut g = Group::new(state, news.signed, news.secret, now);
        (g.handovers, g.accepted, g.open) = (news.handovers, 0, true);
        Ok(g)
    }

    /// Checks one that was stored or came from an own device.
    pub(crate) fn read(mut self) -> Result<Group> {
        self.state.read_cards()?;
        for m in self.mates.values_mut() {
            m.trust = m.trust.clone().read()?;
        }
        if self.secrets.is_empty() || self.state.id != group_id(&self.state.first, &self.state.seed) { Err(Error::Unreadable) } else { Ok(self) }
    }

    /// Someone who was let in and is still in it.
    pub(crate) fn active(&self) -> bool {
        !self.out && !self.open && !self.deleted
    }

    pub(crate) fn rank(&self) -> (u64, [u8; 32]) {
        rank(&self.signed)
    }

    pub(crate) fn secret(&self) -> &Secret {
        &self.secrets.last().expect("never empty").1
    }

    /// The secret of one list, if it isn't too old.
    pub(crate) fn secret_at(&self, epoch: u64) -> Option<&Secret> {
        self.secrets.iter().find(|s| s.0 == epoch).map(|s| &s.1)
    }

    pub(crate) fn news(&self) -> GroupNews {
        GroupNews { signed: self.signed.clone(), handovers: self.handovers.clone(), secret: self.secret().clone() }
    }

    /// Where the conversation's clock is at least: whoever came in last is sent what is written
    /// from there on, so nobody may write below it.
    pub(crate) fn begins(&self) -> u64 {
        self.state.members.iter().map(|m| m.since).max().unwrap_or(0)
    }

    pub(crate) fn has(&self, p: &PersonId) -> bool {
        self.state.member(p).is_some() && !self.leaving.contains(p)
    }

    pub(crate) fn member(&self, p: &PersonId) -> Option<&Member> {
        self.state.member(p)
    }

    /// The card of a member, as it is believed.
    pub(crate) fn card(&self, p: &PersonId) -> Option<&Card> {
        self.member(p)?;
        self.mates.get(p).map(|m| m.trust.card())
    }

    /// Takes in what the list says about its members. The founder has compared words with them.
    fn meet_mates(&mut self, now: Millis) {
        let list = &self.state.members;
        self.mates.retain(|p, _| list.iter().any(|m| m.person == *p));
        for m in list {
            let new = || Mate { trust: Trust::new(m.cards.clone()), compared: m.compared };
            let mate = self.mates.entry(m.person).or_insert_with(new);
            if m.compared > mate.compared {
                *mate = new();
            }
            let _ = mate.trust.learn(&m.cards, now);
            if !m.off.is_empty() {
                mate.trust.distrust(&m.off);
            }
        }
        let top = self.epochs.entry(self.signed.device).or_default();
        *top = (*top).max(self.state.epoch);
        while self.epochs.len() > 64 {
            self.epochs.pop_first();
        }
    }

    /// Someone who isn't a friend tells their own cards.
    pub(crate) fn mate(&mut self, p: &PersonId) -> Option<&mut Trust> {
        self.mates.get_mut(p).map(|m| &mut m.trust)
    }

    /// The entry of a member who isn't a friend, for the next list.
    pub(crate) fn describe(&self, m: &mut Member) {
        if let Some(t) = self.mates.get(&m.person).map(|x| &x.trust) {
            (m.cards, m.off) = (t.cards().short(), t.barred().to_vec());
        }
    }

    /// Whether a device signed the list that its founder has taken off since. (Unless they had just
    /// passed the group on.)
    fn wrong(&self, founder: Option<&Card>) -> bool {
        founder.is_some_and(|f| f.gone.contains(&self.signed.device)) && self.handovers.last() != Some(&self.signed)
    }

    /// The group as two own devices know it, put together. `mine`, `theirs`: the card known of
    /// each one's founder.
    pub(crate) fn with(&self, o: &Group, me: &PersonId, mine: Option<&Card>, theirs: Option<&Card>, now: Millis) -> Group {
        let (a, b) = ((!self.wrong(mine), self.rank()), (!o.wrong(theirs), o.rank()));
        let (mut g, other) = if b > a { (o.clone(), self) } else { (self.clone(), o) };
        let left = other.leaving.iter().filter(|p| same_stay(&g.state, &other.state, p)).copied().collect::<Vec<_>>();
        g.leaving.extend(left);
        let here = other.here.iter().filter(|p| same_stay(&g.state, &other.state, p)).copied().collect::<Vec<_>>();
        g.here.extend(here);
        // Parcels under secrets that only one of them knows may still be on their way.
        let last = g.secrets.pop().expect("never empty");
        g.secrets.extend(other.secrets.iter().filter(|s| s.1 != last.1).cloned());
        g.secrets.sort_by_key(|s| s.0);
        g.secrets.dedup_by(|a, b| a.1 == b.1);
        g.secrets.push(last);
        let n = g.secrets.len();
        g.secrets.drain(..n.saturating_sub(MAX_SECRETS));
        (g.left, g.accepted) = (self.left.max(o.left), self.accepted.max(o.accepted));
        g.join_mates(other, now);
        g.deleted = self.deleted;
        g.look(me);
        g
    }

    /// What an own device knows of the same list.
    fn join_mates(&mut self, o: &Group, now: Millis) {
        for (p, m) in &o.mates {
            if let Some(mine) = self.mates.get_mut(p) {
                if m.compared > mine.compared {
                    *mine = m.clone();
                } else {
                    let _ = mine.trust.join(&m.trust, now);
                }
            }
        }
        for (d, e) in &o.epochs {
            let top = self.epochs.entry(*d).or_default();
            *top = (*top).max(*e);
        }
    }

    /// The founder replaces the list (already signed) and the secret.
    pub(crate) fn replace(&mut self, state: State, signed: SignedState, secret: Secret, now: Millis) {
        if state.founder != self.state.founder {
            self.handovers.push(signed.clone());
        }
        self.secrets.retain(|s| s.0 != state.epoch);
        // The latest one last, also where a lower number took the place of a wrong one.
        self.secrets.push((state.epoch, secret));
        let n = self.secrets.len();
        self.secrets.drain(..n.saturating_sub(MAX_SECRETS));
        self.leaving.retain(|p| same_stay(&state, &self.state, p));
        self.here.retain(|p| same_stay(&state, &self.state, p));
        self.state = state;
        self.signed = signed;
        self.meet_mates(now);
    }

    /// Whether the founder can still pass it on.
    pub(crate) fn may_pass_on(&self) -> bool {
        self.handovers.len() < MAX_HANDOVERS
    }

    /// Takes a newer list. `card`: the best card known of a person (a friend's own wins over the
    /// list's). Ok(false): nothing new.
    pub(crate) fn update(&mut self, news: GroupNews, now: Millis, card: impl Fn(&PersonId) -> Option<Card>) -> Result<bool> {
        if news.handovers.len() > MAX_HANDOVERS {
            return Err(Error::TooMany);
        }
        let best = |s: &State| card(&s.founder).or(s.member(&s.founder).map(|m| m.cards.card().clone())).ok_or(Error::NotAllowed);
        // A list that its founder doesn't stand for any more isn't in the way of theirs, however
        // far it has counted.
        let founder = best(&self.state)?;
        let wrong = self.wrong(Some(&founder));
        let mut low = if wrong { (self.epochs.iter().filter(|(d, _)| founder.device(d).is_some()).map(|e| *e.1).max().unwrap_or(0), [0xFF; 32]) } else { self.rank() };
        if rank(&news.signed) <= low {
            return Ok(false);
        }
        // From founder to founder up to the list itself; each step signed by the founder before.
        let (mut state, mut last) = (self.state.clone(), None);
        for next in news.handovers.iter().chain([&news.signed]) {
            let r = rank(next);
            if r > low
                && (wrong || r.0 - low.0 <= MAX_JUMP)
                && let Ok(s) = next.open(&best(&state)?)
                && s.id == self.state.id
            {
                (state, low, last) = (s, r, Some(next));
            }
        }
        if last != Some(&news.signed) || state.lock != lock_of(&news.secret) {
            return Err(Error::Forged);
        }
        self.replace(state, news.signed, news.secret, now);
        self.handovers = news.handovers;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::person::{DeviceKeys, Me};
    use crate::testing::SeededRandom;

    #[test]
    fn a_list_counts_only_from_the_founder_with_its_own_secret() {
        let mut rng = SeededRandom::new(8);
        let mut person = |n: &str| {
            let k = DeviceKeys::new(&mut rng);
            (Me::create(n, 0, k.entry([0; 32], n, 0), &k, &mut rng), k)
        };
        let ((alex, ak), (lea, lk), (max, mk)) = (person("Alex"), person("Lea"), person("Max"));
        let member = |m: &Me| Member { person: m.card().person, since: 0, epoch: 1, cards: m.cards().clone(), compared: 0, off: vec![] };
        let first = alex.card().person;
        let state = |epoch, secret: &Secret, founder: &Me, who: &[&Me]| State {
            id: group_id(&first, &[3; 32]),
            first,
            seed: [3; 32],
            name: "G".into(),
            founder: founder.card().person,
            epoch,
            lock: lock_of(secret),
            members: who.iter().map(|m| member(m)).collect(),
            past: vec![],
        };
        let news = |s: &State, k: &DeviceKeys, secret: &Secret| GroupNews { signed: SignedState::make(s, k.id(), &k.sign), handovers: vec![], secret: secret.clone() };
        let (s1, s2, evil) = (Secret([1; 32]), Secret([2; 32]), Secret([9; 32]));
        let all = [&alex, &lea, &max];
        let one = state(1, &s1, &alex, &all);
        let g = Group::join(news(&one, &ak, &s1), alex.card(), 0).unwrap();
        assert!(g.open);
        let none = |_: &PersonId| None;
        // The founder's real list with someone else's secret.
        let second = state(2, &s2, &alex, &all);
        assert!(g.clone().update(news(&second, &ak, &evil), 0, none).is_err());
        assert!(Group::join(news(&one, &ak, &evil), alex.card(), 0).is_err());
        // A member's own list, as founder or in the founder's name.
        assert!(g.clone().update(news(&state(2, &evil, &max, &all), &mk, &evil), 0, none).is_err());
        assert!(g.clone().update(news(&state(2, &evil, &alex, &all), &mk, &evil), 0, none).is_err());
        // An old one, a number near the end.
        let mut now = g.clone();
        assert!(now.update(news(&second, &ak, &s2), 0, none).unwrap());
        assert!(!now.update(news(&one, &ak, &s1), 0, none).unwrap());
        assert!(g.clone().update(news(&state(u64::MAX, &s2, &alex, &all), &ak, &s2), 0, none).is_err());
        // Handed over, step by step, also for who missed the step.
        let over = state(3, &s2, &lea, &[&lea, &max]);
        let step = SignedState::make(&over, ak.id(), &ak.sign);
        let last = GroupNews { handovers: vec![step.clone()], ..news(&state(4, &s1, &lea, &[&lea, &max]), &lk, &s1) };
        assert!(now.update(last.clone(), 0, none).unwrap());
        assert_eq!((now.state.epoch, now.state.members.len()), (4, 2));

        // Someone new is shown the way from who began it. The step has to name its signer.
        assert!(Group::join(last, lea.card(), 0).is_err());
        let over = state(3, &s2, &lea, &all);
        let step = SignedState::make(&over, ak.id(), &ak.sign);
        let last = news(&state(4, &s1, &lea, &all), &lk, &s1);
        assert!(Group::join(GroupNews { handovers: vec![step.clone()], ..last.clone() }, lea.card(), 0).is_ok());
        assert!(Group::join(last, lea.card(), 0).is_err());
        // Max can't pretend that this group is his, nor that it has another id.
        assert!(Group::join(news(&state(5, &s1, &max, &all), &mk, &s1), max.card(), 0).is_err());
        assert!(Group::join(GroupNews { handovers: vec![step], ..news(&state(5, &s1, &max, &all), &mk, &s1) }, max.card(), 0).is_err());
        let own = State { first: max.card().person, ..state(1, &s1, &max, &all) };
        assert!(Group::join(news(&own, &mk, &s1), max.card(), 0).is_err());
        let own = State { id: group_id(&own.first, &own.seed), ..own };
        assert!(Group::join(news(&own, &mk, &s1), max.card(), 0).is_ok());
    }

    #[test]
    fn a_founders_lost_device_cannot_pin_the_list() {
        let mut rng = SeededRandom::new(9);
        let tablet = DeviceKeys::new(&mut rng);
        let phone = DeviceKeys::new(&mut rng);
        let mut alex = Me::create("Alex", 0, tablet.entry([1; 32], "Tablet", 0), &tablet, &mut rng);
        alex.add(&tablet.sign, phone.entry([2; 32], "Handy", 0)).unwrap();
        let first = alex.card().person;
        let list = |alex: &Me, epoch, k: &DeviceKeys| {
            let secret = Secret([epoch as u8; 32]);
            let m = Member { person: first, since: 0, epoch: 1, cards: alex.cards().clone(), compared: 0, off: vec![] };
            let s = State { id: group_id(&first, &[3; 32]), first, seed: [3; 32], name: "G".into(), founder: first, epoch, lock: lock_of(&secret), members: vec![m], past: vec![] };
            GroupNews { signed: SignedState::make(&s, k.id(), &k.sign), handovers: vec![], secret }
        };
        let old = list(&alex, 2, &tablet);
        let mut g = Group::join(list(&alex, 1, &tablet), alex.card(), 0).unwrap();
        g.update(old.clone(), 0, |_| None).unwrap();
        assert!(g.clone().update(list(&alex, 90_000, &phone), 0, |_| None).is_err(), "too far at once");
        assert!(g.update(list(&alex, 9000, &phone), 0, |_| None).unwrap());
        alex.take_off(&tablet.sign, &phone.id(), &[], &[]).unwrap();
        let card = alex.card().clone();
        let believed = |_: &PersonId| Some(card.clone());
        // Neither the old list again nor the lost device's next one, only the owner's.
        assert!(!g.update(old, 0, believed).unwrap());
        assert!(!g.update(list(&alex, 2, &tablet), 0, believed).unwrap());
        assert!(g.clone().update(list(&alex, 9001, &phone), 0, believed).is_err());
        assert!(g.update(list(&alex, 3, &tablet), 0, believed).unwrap());
        assert_eq!((g.state.epoch, g.secret()), (3, &Secret([3; 32])));
    }
}
