//! Which relay for which mailbox. Pure arithmetic, the same on every device.
//!
//! A relay that is asked for all mailboxes of a person knows which ones belong together. So the
//! mailboxes are spread: every address has its own order of the relays (a hash of both), nobody
//! has to agree on anything, and each week, with the new addresses, it is another one.
//!
//! * A sender uses the first [`STORE`] relays of that order that work, out of the first [`REACH`].
//! * A reader asks one of the first [`STORE`] each time, another one each time, and as few relays
//!   as possible at once. In case the sender couldn't get through to the first ones, whatever
//!   relay is connected anyway is asked for all its addresses once an hour, and the remaining
//!   ones up to [`REACH`] every six hours, each address at a time of its own.
//! * On the line (an open connection) each address is at one relay.

use std::collections::{BTreeMap, BTreeSet};

use n0te_friends::parcel::ADDRESS_DAYS;
use serde::{Deserialize, Serialize};

use crate::address::Relay;

pub type Address = [u8; 32];

/// Relays a parcel is put into at once.
pub const STORE: usize = 3;
/// Relays that come into question for an address.
pub const REACH: usize = 5;

const HOUR: u64 = 3600;
const DAY: u64 = 24 * HOUR;
/// How often the relays after the first ones are asked.
const OTHERS: u64 = 6 * HOUR;

fn mix(address: &Address, relay: &Relay, what: &str) -> u64 {
    let mut h = blake3::Hasher::new_derive_key("n0te friends relay order v1");
    h.update(address);
    h.update(what.as_bytes());
    h.update(&[0]);
    h.update(relay.name().as_bytes());
    u64::from_le_bytes(h.finalize().as_bytes()[..8].try_into().expect("8 bytes"))
}

/// The relays that come into question for an address, the first choice first.
pub fn order(address: &Address, relays: &[Relay]) -> Vec<Relay> {
    let mut v: Vec<(u64, &Relay)> = relays.iter().map(|r| (mix(address, r, "order"), r)).collect();
    v.sort();
    v.dedup();
    v.into_iter().take(REACH).map(|(_, r)| r.clone()).collect()
}

/// When a relay was last asked for an address: by our clock, and by its own.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct When {
    pub here: u64,
    pub there: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Asks(BTreeMap<String, BTreeMap<Address, When>>);

impl Asks {
    pub(crate) fn get(&self, r: &Relay, a: &Address) -> Option<When> {
        self.0.get(r.name())?.get(a).copied()
    }
    pub(crate) fn set(&mut self, r: &Relay, a: Address, w: When) {
        self.0.entry(r.name().into()).or_default().insert(a, w);
    }
    /// When something was last asked.
    pub(crate) fn latest(&self) -> u64 {
        self.0.values().flat_map(|m| m.values()).map(|w| w.here).max().unwrap_or(0)
    }
    /// Only addresses that still exist.
    pub(crate) fn keep(&mut self, live: &BTreeSet<Address>) {
        self.0.values_mut().for_each(|m| m.retain(|a, _| live.contains(a)));
        self.0.retain(|_, m| !m.is_empty());
    }
}

/// A mailbox to look into.
#[derive(Debug, Clone)]
pub(crate) struct Box {
    pub address: Address,
    /// Nothing older lies there (seconds).
    pub since: u64,
    pub week: i8,
    /// [`current`], by the world's clock.
    pub current: bool,
    /// From [`order`].
    pub relays: Vec<Relay>,
}

/// Whether senders use this address now: this week's, and around midnight between two weeks both.
pub(crate) fn current(week: i8, now: u64) -> bool {
    let long = ADDRESS_DAYS * DAY;
    let into = now % long;
    week == 0 || (week == 1 && long - into < 12 * HOUR) || (week == -1 && into < 12 * HOUR)
}

/// What to ask whom now. `from`: when this round began (addresses asked since then are done),
/// `last`: when the one before began. `there`: whether a relay can be asked. `asking`: what is
/// being asked right now. `broken`: where something came only in part, so that all relays are
/// asked for the rest. Clocks in seconds; the times in the answer are the relays' own.
pub(crate) fn round(boxes: &[Box], asks: &Asks, asking: &BTreeSet<(Relay, Address)>, broken: &BTreeSet<Address>, from: u64, last: u64, there: &dyn Fn(&Relay) -> bool) -> BTreeMap<Relay, Vec<(Address, u64)>> {
    let mut out: BTreeMap<Relay, Vec<(Address, u64)>> = BTreeMap::new();
    let mut due: Vec<(&Box, Vec<&Relay>)> = vec![];
    for b in boxes {
        let good: Vec<&Relay> = b.relays.iter().filter(|r| there(r)).collect();
        let (near, _) = good.split_at(good.len().min(STORE));
        let busy = |r: &Relay| asking.contains(&(r.clone(), b.address));
        if broken.contains(&b.address) {
            for r in b.relays.iter().filter(|r| there(r) && !busy(r) && asks.get(r, &b.address).is_none_or(|w| w.here < from || w.here > from + HOUR)) {
                out.entry(r.clone()).or_default().push((b.address, since(asks, r, b)));
            }
            continue;
        }
        let every = match b.week {
            _ if b.current => 0,
            -1..=1 => 6 * HOUR,
            _ => DAY,
        };
        // (Asked in the future: the clock has been put right since.)
        let was = near.iter().filter_map(|r| asks.get(r, &b.address)).map(|w| w.here).filter(|l| *l <= from + HOUR).max();
        let done = was.is_some_and(|l| if every == 0 { l >= from } else { l + every > from });
        if !done && !b.relays.iter().any(busy) && !near.is_empty() {
            // Not the one that was asked last, unless there is no other.
            let mut near = near.to_vec();
            near.sort_by_key(|r| asks.get(r, &b.address).map_or(0, |w| w.here));
            if near.len() > 1 && asks.get(near[near.len() - 1], &b.address).is_some() {
                near.pop();
            }
            due.push((b, near));
        }
        if b.current || b.week == -1 {
            for r in b.relays.iter().filter(|r| there(r) && !near.contains(r) && !busy(r)) {
                // At a time that only this address and this relay have.
                let next = last - last % OTHERS + mix(&b.address, r, "time") % OTHERS;
                let next = if next <= last { next + OTHERS } else { next };
                if next <= from && asks.get(r, &b.address).is_none_or(|w| w.here < next || w.here > from + HOUR) {
                    out.entry(r.clone()).or_default().push((b.address, since(asks, r, b)));
                }
            }
        }
    }
    // As few relays as possible: always the one that covers the most of what is left.
    while !due.is_empty() {
        let mut count: BTreeMap<&Relay, usize> = BTreeMap::new();
        due.iter().flat_map(|(_, n)| n).for_each(|r| *count.entry(r).or_default() += 1);
        let best = (*count.iter().max_by_key(|(r, n)| (**n + usize::from(out.contains_key(**r)), mix(&due[0].0.address, r, "tie"))).expect("not empty").0).clone();
        due.retain(|(b, near)| {
            let here = near.contains(&&best);
            if here {
                out.entry(best.clone()).or_default().push((b.address, since(asks, &best, b)));
            }
            !here
        });
    }
    for (r, list) in &mut out {
        for b in boxes.iter().filter(|b| (b.current || b.week == -1) && b.relays.contains(r)) {
            let old = asks.get(r, &b.address).is_none_or(|w| w.here + HOUR <= from || w.here > from + HOUR);
            if old && !list.iter().any(|l| l.0 == b.address) && !asking.contains(&(r.clone(), b.address)) {
                list.push((b.address, since(asks, r, b)));
            }
        }
    }
    out
}

/// From when on a relay is asked: a little before the last time.
fn since(asks: &Asks, r: &Relay, b: &Box) -> u64 {
    asks.get(r, &b.address).map_or(b.since, |w| w.there.saturating_sub(HOUR / 4)).max(b.since)
}

/// Who should be on the line for what: every address in use at one relay, on as few as possible,
/// and staying where it is as long as that works. `steady`: not one that failed and has to show
/// first that it is back; those only if there is no other.
pub(crate) fn line(boxes: &[Box], on: &BTreeMap<Relay, Vec<Address>>, there: &dyn Fn(&Relay) -> bool, steady: &dyn Fn(&Relay) -> bool) -> BTreeMap<Relay, Vec<Address>> {
    let mut out: BTreeMap<Relay, Vec<Address>> = BTreeMap::new();
    let mut open: Vec<(Address, Vec<&Relay>)> = vec![];
    for b in boxes.iter().filter(|b| b.current) {
        let mut near: Vec<&Relay> = b.relays.iter().filter(|r| there(r) && steady(r)).take(STORE).collect();
        if near.is_empty() {
            near = b.relays.iter().filter(|r| there(r)).take(STORE).collect();
        }
        match near.iter().find(|r| on.get(**r).is_some_and(|l| l.contains(&b.address))) {
            Some(r) => out.entry((*r).clone()).or_default().push(b.address),
            None if near.is_empty() => {}
            None => open.push((b.address, near)),
        }
    }
    while !open.is_empty() {
        let mut count: BTreeMap<&Relay, usize> = BTreeMap::new();
        open.iter().flat_map(|(_, n)| n).for_each(|r| *count.entry(r).or_default() += 1);
        let best = (*count.iter().max_by_key(|(r, n)| (out.contains_key(**r), **n, mix(&open[0].0, r, "tie"))).expect("not empty").0).clone();
        open.retain(|(a, near)| {
            let here = near.contains(&&best);
            if here {
                out.entry(best.clone()).or_default().push(*a);
            }
            !here
        });
    }
    out.values_mut().for_each(|v| v.sort());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn relays(n: u16) -> Vec<Relay> {
        (0..n).map(|i| Relay::parse(&format!("r{i}.example")).unwrap()).collect()
    }
    fn addr(n: u32) -> Address {
        *blake3::hash(&n.to_le_bytes()).as_bytes()
    }
    fn boxes(friends: u32, rs: &[Relay]) -> Vec<Box> {
        boxes_at(friends, rs, NOW)
    }
    fn boxes_at(friends: u32, rs: &[Relay], now: u64) -> Vec<Box> {
        (0..friends).flat_map(|f| (-5..=2).map(move |w| (addr(f * 100 + (w + 5) as u32), w))).map(|(address, week)| Box { address, since: 1000, week, current: current(week, now), relays: order(&address, rs) }).collect()
    }
    /// Three days into a week.
    const NOW: u64 = 100 * 7 * DAY + 3 * DAY;

    /// The relays a sender uses for an address if `down` don't work for it.
    fn stores(b: &Box, down: &[Relay]) -> Vec<Relay> {
        b.relays.iter().filter(|r| !down.contains(r)).take(STORE).cloned().collect()
    }

    #[test]
    fn everybody_finds_the_same_order_and_each_relay_sees_a_part() {
        let rs = relays(8);
        let mut other = rs.clone();
        other.reverse();
        let mut seen: BTreeMap<Relay, u32> = BTreeMap::new();
        for n in 0..1000 {
            let o = order(&addr(n), &rs);
            assert_eq!(o, order(&addr(n), &other));
            assert_eq!(o.iter().collect::<BTreeSet<_>>().len(), REACH);
            // One relay more or less changes little: old and new versions still meet.
            let less = order(&addr(n), &rs[..7]);
            assert!(o.iter().take(STORE).filter(|r| less[..STORE].contains(r)).count() >= STORE - 1);
            o.into_iter().take(STORE).for_each(|r| *seen.entry(r).or_default() += 1);
        }
        assert!(seen.len() == 8 && seen.values().all(|n| (300..450).contains(n)), "{seen:?}");
        assert_eq!(order(&addr(1), &rs[..2]).len(), 2);
        assert!(order(&addr(1), &[]).is_empty());
    }

    /// Runs rounds every 15 minutes and says after how many each current address was asked at a
    /// relay where the sender put something.
    fn rounds_until_found(friends: u32, sender_down: &[Relay], reader_down: &[Relay], rounds: u64) -> Vec<Option<u64>> {
        let rs = relays(8);
        let bs = boxes(friends, &rs);
        let now: Vec<&Box> = bs.iter().filter(|b| b.week == 0).collect();
        let mut found = vec![None; now.len()];
        let mut asks = Asks::default();
        // Everything was asked before: only what comes from now on counts.
        for r in &rs {
            bs.iter().for_each(|b| asks.set(r, b.address, When { here: NOW - 900, there: NOW - 900 }));
        }
        for k in 0..rounds {
            let from = NOW + k * 900;
            let plan = round(&bs, &asks, &BTreeSet::new(), &BTreeSet::new(), from, from - 900, &|r| !reader_down.contains(r));
            for (r, list) in &plan {
                assert!(!reader_down.contains(r));
                for (a, _) in list {
                    asks.set(r, *a, When { here: from, there: from });
                    if let Some(i) = now.iter().position(|b| b.address == *a)
                        && stores(now[i], sender_down).contains(r)
                    {
                        found[i].get_or_insert(k);
                    }
                }
            }
        }
        found
    }

    #[test]
    fn what_lies_there_is_found_at_the_first_look() {
        let found = rounds_until_found(10, &[], &[], 4);
        assert!(found.iter().all(|f| *f == Some(0)), "{found:?}");
        let rs = relays(8);
        // One relay is down for one side only: still within three looks.
        assert!(rounds_until_found(10, &rs[..1], &[], 4).iter().all(|f| f.is_some_and(|k| k <= 2)));
        assert!(rounds_until_found(10, &[], &rs[..1], 4).iter().all(|f| f.is_some_and(|k| k <= 2)));
        // Half of them blocked in the sender's network: within six hours.
        let found = rounds_until_found(10, &rs[..4], &[], 25);
        let reachable = boxes(10, &rs).iter().filter(|b| b.week == 0).map(|b| !stores(b, &rs[..4]).is_empty()).collect::<Vec<_>>();
        assert!(found.iter().zip(reachable).all(|(f, r)| f.is_some() || !r), "{found:?}");
    }

    #[test]
    fn a_look_needs_few_relays_and_asks_no_more_than_it_has_to() {
        let rs = relays(8);
        for friends in [1, 5, 30] {
            let bs = boxes(friends, &rs);
            let mut asks = Asks::default();
            let (mut used, mut questions) = (0, 0);
            for k in 0..96 {
                let from = NOW + k * 900;
                let plan = round(&bs, &asks, &BTreeSet::new(), &BTreeSet::new(), from, from - 900, &|_| true);
                for (r, l) in &plan {
                    assert_eq!(l.len(), l.iter().map(|x| x.0).collect::<BTreeSet<_>>().len(), "nothing twice");
                    assert!(l.iter().all(|(a, _)| order(a, &rs).contains(r)));
                }
                if k > 0 {
                    used += plan.len();
                    questions += plan.values().flatten().filter(|(a, _)| bs.iter().any(|b| b.address == *a && b.current)).count();
                }
                for (r, l) in plan {
                    l.iter().for_each(|(a, _)| asks.set(&r, *a, When { here: from, there: from }));
                }
            }
            assert!(used <= 95 * 6, "{friends} friends: {used} connections in a day");
            // Every quarter of an hour at one relay, and once an hour at the others.
            assert!(questions <= friends as usize * (95 + 24 * REACH), "{friends} friends: {questions} questions");
            // The old weeks aren't asked all the time.
            let from = NOW + 96 * 900;
            let old = |p: BTreeMap<Relay, Vec<(Address, u64)>>| p.values().flatten().filter(|(a, _)| bs.iter().any(|b| b.address == *a && b.week < -1)).count();
            assert!(old(round(&bs, &asks, &BTreeSet::new(), &BTreeSet::new(), from, from - 900, &|_| true)) <= friends as usize * 4);
        }
    }

    #[test]
    fn a_round_ends_and_failures_are_made_up_for() {
        let rs = relays(8);
        let bs = boxes(3, &rs);
        let mut asks = Asks::default();
        let mut asking = BTreeSet::new();
        let first = round(&bs, &asks, &asking, &BTreeSet::new(), NOW, NOW - 900, &|_| true);
        assert!(first.values().map(Vec::len).sum::<usize>() >= bs.len(), "never asked: all of them");
        assert!(first.values().flatten().all(|(_, s)| *s == 1000));
        asking.extend(first.iter().flat_map(|(r, l)| l.iter().map(|(a, _)| (r.clone(), *a))));
        assert!(round(&bs, &asks, &asking, &BTreeSet::new(), NOW, NOW - 900, &|_| true).is_empty(), "all under way");
        // One relay fails, the others answer: only what it was asked for goes to others.
        let bad = first.keys().next().unwrap().clone();
        for (r, l) in first.iter().filter(|(r, _)| **r != bad) {
            l.iter().for_each(|(a, _)| asks.set(r, *a, When { here: NOW, there: NOW - 5000 }));
        }
        let second = round(&bs, &asks, &BTreeSet::new(), &BTreeSet::new(), NOW, NOW - 900, &|r| *r != bad);
        let mut again: Vec<Address> = second.values().flatten().map(|x| x.0).collect();
        again.sort();
        again.dedup();
        assert!(!second.contains_key(&bad) && again.iter().all(|a| first[&bad].iter().any(|x| x.0 == *a)));
        second.iter().for_each(|(r, l)| l.iter().for_each(|(a, _)| asks.set(r, *a, When { here: NOW + 1, there: NOW })));
        assert!(round(&bs, &asks, &BTreeSet::new(), &BTreeSet::new(), NOW, NOW - 900, &|r| *r != bad).is_empty());
        assert!(round(&bs, &asks, &BTreeSet::new(), &BTreeSet::new(), NOW, NOW - 900, &|_| false).is_empty(), "nobody there: no plan");
        // The next round starts a little before the last one, by the relay's clock.
        let next = round(&bs, &asks, &BTreeSet::new(), &BTreeSet::new(), NOW + 900, NOW, &|r| *r != bad);
        assert!(next.values().flatten().all(|(_, s)| [1000, NOW - 5000 - HOUR / 4, NOW - HOUR / 4].contains(s)));
        // Something came only in part: the other relays are asked at once, each one time.
        let b = &bs[5];
        assert!(b.current);
        let broken: BTreeSet<Address> = [b.address].into();
        let more = round(&bs, &asks, &BTreeSet::new(), &broken, NOW, NOW - 900, &|r| *r != bad);
        let left: BTreeSet<&Relay> = b.relays.iter().filter(|r| **r != bad && asks.get(r, &b.address).is_none()).collect();
        assert!(left.len() >= 2 && more.keys().collect::<BTreeSet<_>>() == left);
        assert!(more.values().all(|l| l.iter().filter(|(a, _)| *a == b.address).count() == 1));
        more.iter().for_each(|(r, l)| l.iter().for_each(|(a, _)| asks.set(r, *a, When { here: NOW, there: NOW })));
        assert!(round(&bs, &asks, &BTreeSet::new(), &broken, NOW, NOW - 900, &|r| *r != bad).is_empty());
    }

    #[test]
    fn a_clock_put_right_does_not_silence_anything() {
        let rs = relays(8);
        let bs = boxes(1, &rs);
        let mut asks = Asks::default();
        for r in &rs {
            bs.iter().for_each(|b| asks.set(r, b.address, When { here: NOW + 400 * DAY, there: NOW }));
        }
        let plan = round(&bs, &asks, &BTreeSet::new(), &BTreeSet::new(), NOW, NOW + 400 * DAY, &|_| true);
        assert!(bs.iter().all(|b| plan.values().flatten().any(|(a, _)| *a == b.address)));
    }

    #[test]
    fn the_line_covers_everything_and_stays() {
        let rs = relays(8);
        let bs = boxes(12, &rs);
        let on = line(&bs, &BTreeMap::new(), &|_| true, &|_| true);
        assert!(on.len() <= 4, "{}", on.len());
        let all: Vec<Address> = on.values().flatten().copied().collect();
        assert_eq!(all.len(), 12, "each once");
        assert_eq!(line(&bs, &on, &|_| true, &|_| true), on, "nothing moves without need");
        let lost = on.keys().next().unwrap().clone();
        let after = line(&bs, &on, &|r| *r != lost, &|_| true);
        // Once its rest is over it isn't gone back to before it has shown that it is there.
        assert_eq!(line(&bs, &after, &|_| true, &|r| *r != lost), after);
        assert_eq!(line(&bs, &BTreeMap::new(), &|_| true, &|_| false).values().flatten().count(), 12, "better than nothing");
        assert!(!after.contains_key(&lost));
        assert_eq!(after.values().flatten().count(), 12);
        for (r, l) in &after {
            assert!(l.iter().all(|a| on.get(r).is_some_and(|o| o.contains(a)) || on[&lost].contains(a)));
        }
        // Around the change of week both addresses.
        assert_eq!(line(&boxes_at(12, &rs, 101 * 7 * DAY - HOUR), &BTreeMap::new(), &|_| true, &|_| true).values().flatten().count(), 24);
        assert_eq!(line(&boxes_at(12, &rs, 101 * 7 * DAY + HOUR), &BTreeMap::new(), &|_| true, &|_| true).values().flatten().count(), 24);
        assert!(line(&bs, &on, &|_| false, &|_| true).is_empty());
    }
}
