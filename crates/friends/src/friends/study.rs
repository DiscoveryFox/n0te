//! The timer and the tasks of a group ([`crate::study`]): what the person does with them, and how
//! they get around. No messages: nothing here is unread, and nothing makes a sound.

use super::*;
use crate::study::{Board, Body, Clock as Watch, Entry, Job, LIFE, MAX_TASKS, Slot, Study, Task, TaskChange, TaskId, Timer, TimerStep, WAIT, WAIT_MOST, Writers, between, spread, timer_length};

/// A board that has to go out.
pub(super) struct Due {
    first: Millis,
    at: Millis,
    /// To the others in the group too, not just to the own devices.
    all: bool,
    /// The own devices can't have it from where it came from.
    news: bool,
}

/// What of a board goes into letters.
enum What {
    /// What the own person signed.
    Mine,
    All,
}

impl Friends {
    /// The relays' time, as far as it is known.
    fn world(&self, now: Millis) -> Millis {
        now.saturating_add_signed(self.clock.off)
    }

    /// Who has a say in a group's timer and tasks.
    pub(super) fn writers(&self, g: &Group) -> Writers {
        let id = g.state.id;
        g.state.members.iter().filter_map(|m| Some((m.person, self.card_of(&m.person, Some(&id))?))).flat_map(|(p, c)| c.devices.iter().map(move |d| (p, d.id))).collect()
    }

    /// The board of a group this person is in, and who may write on it.
    fn board(&self, id: &ChatId) -> Option<(Option<&Board>, Writers)> {
        let g = self.groups.get(id).filter(|g| g.active())?;
        Some((self.boards.get(id), self.writers(g)))
    }

    /// The timer and the tasks of a group. None: this person isn't in it (or hasn't accepted yet).
    /// What someone blocked changed last isn't shown.
    pub fn study(&self, id: &ChatId, now: Millis) -> Option<Study> {
        let (board, mut who) = self.board(id)?;
        who.retain(|(p, _)| !self.blocked(p));
        let Some(board) = board else { return Some(Study::default()) };
        let g = &self.groups[id];
        let timer = board.valid(&who).find(|e| e.body.clock.is_some()).and_then(|e| {
            let (c, left) = (e.body.clock.as_ref()?, e.body.clock.as_ref()?.length - e.passed(now, self.world(now))?);
            let running = c.paused.is_none() && left > 0;
            Some(Timer { length: c.length, left, running, ends: running.then_some(now.saturating_add(left)), by: c.by })
        });
        let tasks = board.jobs(&who).into_iter().map(|(id, j)| Task { id, text: j.text.clone(), who: j.who.filter(|p| g.member(p).is_some()), done: j.done }).collect();
        Some(Study { timer, tasks })
    }

    /// Starts, pauses, goes on with or takes away a group's timer.
    pub fn set_timer(&mut self, id: &ChatId, step: TimerStep, now: Millis) -> Result<()> {
        let (board, who) = self.board(id).filter(|_| !self.removed_here).ok_or(Error::NotAllowed)?;
        let (me, world) = (self.me(), self.world(now));
        let there = board.and_then(|b| b.valid(&who).find(|e| e.body.clock.is_some()));
        let (anew, watch) = match (step, there.and_then(|e| Some((e.body.clock.clone()?, e.passed(now, world)?)))) {
            (TimerStep::Start(length), _) if timer_length(length) => (true, Some(Watch { length, started: world, paused: None, by: me })),
            (TimerStep::Start(_), _) => return Err(Error::TooBig),
            (TimerStep::Stop, None) => return Ok(()),
            (TimerStep::Stop, Some(_)) => (true, None),
            (_, None) => return Err(Error::Unknown),
            (TimerStep::Pause, Some((c, passed))) if c.paused.is_none() && passed < c.length => (false, Some(Watch { paused: Some(passed), ..c })),
            (TimerStep::Go, Some((c, passed))) if c.paused.is_some() && passed < c.length => (false, Some(Watch { paused: None, started: world.saturating_sub(passed), ..c })),
            _ => return Ok(()),
        };
        self.write_entry(id, None, anew, watch, None, now)?;
        self.board_changed(id, true, true, true, now)
    }

    /// A new task (none given), or a change to one.
    pub fn put_task(&mut self, id: &ChatId, task: Option<&TaskId>, change: TaskChange, now: Millis) -> Result<TaskId> {
        let (board, mut who) = self.board(id).filter(|_| !self.removed_here).ok_or(Error::NotAllowed)?;
        let (me, device) = (self.me(), self.device());
        if change.who.flatten().is_some_and(|p| self.groups[id].member(&p).is_none()) {
            return Err(Error::Unknown);
        }
        let text = change.text.map(|t| clean_name(&t, crate::study::MAX_TASK));
        if text.as_ref().map_or(task.is_none(), String::is_empty) {
            return Err(Error::Empty);
        }
        let free = board.map_or(Some(Some((device, 0))), |b| b.free(device, &who));
        who.retain(|(p, _)| !self.blocked(p));
        let mut all: Vec<(TaskId, Job)> = board.map(|b| b.jobs(&who).into_iter().map(|(i, j)| (i, j.clone())).collect()).unwrap_or_default();
        let (slot, old): (Slot, Option<Job>) = match task {
            Some(t) => {
                let i = all.iter().position(|x| x.0 == *t).ok_or(Error::Unknown)?;
                (Some((t.device, t.slot)), Some(all.remove(i).1))
            }
            None if all.len() >= MAX_TASKS => return Err(Error::TooMany),
            None => (free.ok_or(Error::TooMany)?, None),
        };
        let mut job = old.clone().unwrap_or(Job { text: String::new(), who: None, done: None, place: 0 });
        job.text = text.unwrap_or(job.text);
        job.who = change.who.unwrap_or(job.who);
        job.done = match change.done {
            Some(true) => job.done.or(Some(me)),
            Some(false) => None,
            None => job.done,
        };
        if let Some(i) = change.place.or(old.is_none().then_some(all.len())).map(|i| i.min(all.len())) {
            let places: Vec<u64> = all.iter().map(|x| x.1.place).collect();
            // (There already?)
            let fits = old.is_some() && (i == 0 || places[i - 1] < job.place) && places.get(i).is_none_or(|p| *p > job.place);
            match between(&places, i) {
                _ if fits => {}
                Some(p) => job.place = p,
                None => {
                    for (n, (t, mut j)) in all.into_iter().enumerate() {
                        j.place = spread(n + usize::from(n >= i));
                        self.write_entry(id, Some((t.device, t.slot)), false, None, Some(j), now)?;
                    }
                    job.place = spread(i);
                }
            }
        }
        if old.as_ref() != Some(&job) {
            self.write_entry(id, slot, old.is_none(), None, Some(job), now)?;
            self.board_changed(id, true, false, true, now)?;
        }
        Ok(self.boards[id].entries[&slot].id().expect("a task"))
    }

    /// Takes a task off. It doesn't come back, also not from who was offline.
    pub fn remove_task(&mut self, id: &ChatId, task: &TaskId, now: Millis) -> Result<()> {
        let (board, who) = self.board(id).filter(|_| !self.removed_here).ok_or(Error::NotAllowed)?;
        if board.is_some_and(|b| b.jobs(&who).iter().any(|(t, _)| t == task)) {
            self.write_entry(id, Some((task.device, task.slot)), true, None, None, now)?;
            self.board_changed(id, true, false, true, now)?;
        }
        Ok(())
    }

    /// Signs what stands there from now on. (Written down by [`Friends::board_changed`].)
    fn write_entry(&mut self, id: &ChatId, slot: Slot, anew: bool, clock: Option<Watch>, job: Option<Job>, now: Millis) -> Result<()> {
        let (person, device, at) = (self.me(), self.device(), self.world(now));
        let board = self.boards.entry(*id).or_default();
        let old = board.entries.get(&slot);
        let (life, step) = old.map_or((1, 0), |e| e.next(anew));
        // What only a later n0te knows about the same task stays.
        let more = old.filter(|_| !anew).map(|e| e.body.more.clone()).unwrap_or_default();
        let start = clock.as_ref().filter(|c| c.paused.is_none()).map(|c| now.saturating_sub(at.saturating_sub(c.started)));
        let e = Entry::make(Body { chat: *id, person, slot, life, step, at, clock, job, more }, device, &self.id.keys.sign);
        board.entries.insert(slot, Entry { start, ..e });
        Ok(())
    }

    /// `all`: the group hears of it, not just the own devices; `quick`: without waiting for more.
    fn board_changed(&mut self, id: &ChatId, all: bool, quick: bool, news: bool, now: Millis) -> Result<()> {
        if let Some(b) = self.boards.get_mut(id) {
            b.unsent |= all;
        }
        self.save_board(id)?;
        self.say_once(Event::Study { chat: *id });
        let d = self.boards_due.entry(*id).or_insert(Due { first: now, at: now + WAIT, all, news });
        (d.all, d.news) = (d.all || all, d.news || news);
        d.at = if quick || d.at <= now { d.at.min(now) } else { (now + WAIT).min(d.first + WAIT_MOST) };
        Ok(())
    }

    fn save_board(&self, id: &ChatId) -> Result<()> {
        let name = format!("study/{id}.bin");
        match self.boards.get(id) {
            Some(b) => self.store.put(&name, &b.file(*id)),
            None => self.store.remove(&name),
        }
    }

    /// Reads the boards; what was changed before the stop and never went out goes out now.
    pub(super) fn load_boards(&mut self, files: Vec<crate::study::File>) {
        self.boards = files.into_iter().map(Board::read).collect();
        self.boards_due = self.boards.iter().filter(|(_, b)| b.unsent).map(|(id, _)| (*id, Due { first: 0, at: 0, all: true, news: true })).collect();
    }

    /// Someone isn't in the group any more, or a device isn't one of the own: what they wrote last
    /// is still wanted, so it is signed anew. (For who left by the founder, so that it is one.)
    pub(super) fn adopt(&mut self, id: &ChatId, now: Millis) -> Result<()> {
        let me = self.me();
        let Some(g) = self.groups.get(id).filter(|g| g.active() && !self.removed_here) else { return Ok(()) };
        let mine = g.state.founder == me;
        let left = |e: &Entry| if e.body.person == me { self.my_card().device(&e.signed.device).is_none() } else { mine && g.member(&e.body.person).is_none() };
        let old: Vec<Body> = self.boards.get(id).map(|b| b.entries.values().filter(|e| left(e)).map(|e| e.body.clone()).collect()).unwrap_or_default();
        if old.is_empty() {
            return Ok(());
        }
        for b in old {
            let start = self.boards[id].entries[&b.slot].start;
            self.write_entry(id, b.slot, false, b.clock, b.job, now)?;
            if let Some(e) = self.boards.get_mut(id).and_then(|x| x.entries.get_mut(&b.slot)) {
                e.start = start;
            }
        }
        self.board_changed(id, true, true, true, now)
    }

    /// After coming back from the vault: what this person's old devices wrote, all of which are off
    /// now, is signed by this one.
    pub(super) fn bring_back(&mut self, studies: Vec<StudyNews>, now: Millis) -> Result<()> {
        let (me, most) = (self.me(), crate::study::most(self.world(now)));
        for s in studies.into_iter().filter(|s| self.groups.get(&s.chat).is_some_and(Group::active)).collect::<Vec<_>>() {
            let board = self.boards.entry(s.chat).or_default();
            s.entries.into_iter().filter_map(|x| Entry::open(x, &s.chat).ok()).filter(|e| e.body.person == me && e.body.life <= most).for_each(|e| board.put_back(e));
        }
        self.adopt_all(now)
    }

    pub(super) fn adopt_all(&mut self, now: Millis) -> Result<()> {
        self.boards.keys().copied().collect::<Vec<_>>().iter().try_for_each(|id| self.adopt(id, now))
    }

    /// Boards of groups this person isn't in any more.
    pub(super) fn tidy_boards(&mut self) {
        for id in self.boards.keys().filter(|id| self.groups.get(id).is_none_or(|g| !g.active())).copied().collect::<Vec<_>>() {
            self.boards.remove(&id);
            self.boards_due.remove(&id);
            let _ = self.save_board(&id);
        }
    }

    /// In letters of a sensible size.
    fn board_letters(&self, id: &ChatId, what: What) -> Vec<Vec<u8>> {
        let Some((Some(board), who)) = self.board(id) else { return vec![] };
        let me = self.me();
        let mut v: Vec<&Entry> = board.valid(&who).filter(|e| matches!(what, What::All) || e.body.person == me).collect();
        // The timer and the latest first.
        v.sort_by_key(|e| (e.body.slot.is_some(), std::cmp::Reverse(e.body.at)));
        let (mut letters, mut size) = (vec![vec![]], 0);
        for e in v {
            let n = enc(&e.signed).len();
            if size + n > BATCH {
                letters.push(vec![]);
                size = 0;
            }
            size += n;
            letters.last_mut().expect("one").push(e.signed.clone());
        }
        letters.into_iter().filter(|l| !l.is_empty()).map(|entries| enc(&StudyNews { chat: *id, off: self.clock.off, entries })).collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn post_board(&mut self, id: &ChatId, rel: Rel, to: &[Who], what: What, name: &str, direct: bool, life: Millis, now: Millis) -> Result<()> {
        for (n, data) in self.board_letters(id, what).into_iter().enumerate() {
            let mut i = Item::new(self.new_id(), rel, to.to_vec(), STUDY, data, now);
            (i.replace, i.direct, i.life) = (Some(format!("{name} {id} {n}")), direct, life);
            self.enqueue(i)?;
        }
        Ok(())
    }

    /// What was changed goes on its way, if nothing more was changed for a moment.
    pub(super) fn pump_boards(&mut self, now: Millis) {
        for id in self.boards_due.iter().filter(|(_, d)| now >= d.at || d.at - now > WAIT_MOST).map(|(id, _)| *id).collect::<Vec<_>>() {
            let d = self.boards_due.remove(&id).expect("listed");
            let mates: Vec<Who> = self.mates(&id).into_iter().map(Who::Person).collect();
            let own = self.others();
            let sent = if d.all { self.post_board(&id, Rel::Group(id), &mates, What::Mine, "study", false, LIFE, now) } else { Ok(()) };
            let sent = sent.and_then(|_| self.post_board(&id, Rel::Own, &own, What::All, "study", !d.news, LIFE, now));
            if sent.is_ok()
                && let Some(b) = self.boards.get_mut(&id).filter(|b| b.unsent)
            {
                b.unsent = false;
                let _ = self.save_board(&id);
            }
        }
    }

    pub(super) fn boards_next(&self) -> Option<Millis> {
        self.boards_due.values().map(|d| d.at).min()
    }

    /// For the summary: whoever has another one sends theirs.
    pub(super) fn board_digest(&self, id: &ChatId) -> Option<[u8; 32]> {
        let (board, who) = self.board(id)?;
        Some(board.map_or_else(|| Board::default().digest(&who), |b| b.digest(&who)))
    }

    /// Someone told what they have ([`Summary::study`]).
    pub(super) fn answer_board(&mut self, id: &ChatId, theirs: Option<[u8; 32]>, to: Who, direct: bool, now: Millis) -> Result<()> {
        if theirs.is_none() || self.board_digest(id).is_none_or(|d| Some(d) == theirs) {
            return Ok(());
        }
        let rel = match to {
            Who::Device(_) => Rel::Own,
            Who::Person(p) => {
                // Asking costs them nothing, so answers count as theirs.
                let size = self.board_letters(id, What::All).iter().map(Vec::len).sum();
                if !self.allow(Payer::Study(p), size, now) {
                    return Ok(());
                }
                Rel::Group(*id)
            }
        };
        self.post_board(id, rel, &[to], What::All, &format!("study for {}", who_name(&to)), direct, if direct { HOUR } else { DAY }, now)
    }

    pub(super) fn own_boards(&self) -> Vec<StudyNews> {
        self.boards.keys().flat_map(|id| self.board_letters(id, What::All)).filter_map(|b| dec(&b).ok()).collect()
    }

    /// `from`: the person and the device that brought it, and when it left there, if it came
    /// straight from there.
    pub(super) fn on_study(&mut self, from: PersonId, device: DeviceId, s: StudyNews, sent: Option<Millis>, now: Millis) -> Result<bool> {
        let own = from == self.me();
        let Some(g) = self.groups.get(&s.chat) else { return Ok(false) };
        if !g.active() {
            return Ok(true);
        }
        if s.entries.len() > 1000 {
            return Err(Error::TooBig);
        }
        let (who, world) = (self.writers(g), self.world(now));
        let most = crate::study::most(world);
        let mut board = self.boards.remove(&s.chat).unwrap_or_default();
        let mut changed = false;
        for x in s.entries {
            // (Known already, as most are: that needs no look at the signature.)
            if board.entries.values().any(|e| e.signed == x) {
                continue;
            }
            let Ok(mut e) = Entry::open(x, &s.chat) else { continue };
            if let Some(c) = e.body.clock.as_ref().filter(|c| c.paused.is_none()) {
                // Whoever started it says how long ago, by their own clock, right or wrong. And
                // it can't have begun after this device heard of it.
                e.start = match sent.filter(|_| e.signed.device == device) {
                    Some(at) => Some(now.saturating_sub(at.saturating_add_signed(s.off).saturating_sub(c.started))),
                    None => (c.started > world).then_some(now),
                };
            }
            changed |= board.take(e, most, &who);
        }
        self.boards.insert(s.chat, board);
        if changed {
            self.board_changed(&s.chat, false, true, sent.is_some(), now)?;
            if own {
                // They have it, and tell the others themselves.
                self.boards_due.remove(&s.chat).filter(|d| d.all).map(|d| self.boards_due.insert(s.chat, d));
            }
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::super::lab::*;
    use super::*;
    use crate::study::{MAX_TASK, More, File};

    /// Everybody with everybody.
    fn all(f: &mut [Friends], now: &mut Millis, rounds: usize) -> usize {
        let mut wires = 0;
        for _ in 0..rounds {
            for i in 0..f.len() {
                for j in 0..f.len() {
                    if i != j {
                        let (a, b) = f.split_at_mut(i.max(j));
                        let (x, y) = if i < j { (&mut a[i], &mut b[0]) } else { (&mut b[0], &mut a[j]) };
                        wires += one_way(x, y, *now).len();
                    }
                }
            }
            *now += MINUTE;
        }
        wires
    }
    fn group(r: &Root, now: &mut Millis) -> (Vec<Friends>, ChatId) {
        let (mut a, mut l, mut m) = (r.person(1, "Alex"), r.person(2, "Lea"), r.person(3, "Max"));
        befriend(&mut a, &mut l, now);
        befriend(&mut a, &mut m, now);
        let g = a.create_group("Lerngruppe", &[l.me(), m.me()], *now).unwrap();
        let mut f = vec![a, l, m];
        all(&mut f, now, 3);
        f[1].accept_group(&g, *now).unwrap();
        f[2].accept_group(&g, *now).unwrap();
        all(&mut f, now, 5);
        f.iter_mut().for_each(|f| drop(f.events()));
        (f, g)
    }
    fn new(t: &str) -> TaskChange {
        TaskChange { text: Some(t.into()), ..TaskChange::default() }
    }
    fn tick(done: bool) -> TaskChange {
        TaskChange { done: Some(done), ..TaskChange::default() }
    }
    #[track_caller]
    fn list(f: &Friends, g: &ChatId) -> Vec<String> {
        f.study(g, T).unwrap().tasks.into_iter().map(|t| format!("{}{}", if t.done.is_some() { "x " } else { "" }, t.text)).collect()
    }

    #[test]
    fn tasks_and_the_timer_get_around_without_a_message() {
        let r = Root::new("study");
        let mut now = T;
        let (mut f, g) = group(&r, &mut now);
        let lea = f[1].me();
        let ids: Vec<TaskId> = (1..=5).map(|n| f[0].put_task(&g, None, new(&format!(" Aufgabe\n{n}")), now).unwrap()).collect();
        f[0].put_task(&g, Some(&ids[1]), TaskChange { who: Some(Some(lea)), ..TaskChange::default() }, now).unwrap();
        f[0].set_timer(&g, TimerStep::Start(25 * MINUTE), now).unwrap();
        let start = now;
        all(&mut f, &mut now, 2);
        for x in &mut f[1..] {
            let s = x.study(&g, now).unwrap();
            assert_eq!(s.tasks.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), ["Aufgabe 1", "Aufgabe 2", "Aufgabe 3", "Aufgabe 4", "Aufgabe 5"]);
            assert_eq!((s.tasks[1].who, s.tasks[2].who), (Some(lea), None));
            let t = s.timer.unwrap();
            assert_eq!((t.left, t.running, t.ends), (25 * MINUTE - (now - start), true, Some(start + 25 * MINUTE)));
            assert_eq!(x.events(), [Event::Study { chat: g }]);
            assert!(x.chats().iter().all(|c| c.unread == 0 && c.last.is_none()));
        }
        // Five ticks are one letter to each, and none of it is a message that waits.
        f[1].events();
        ids.iter().for_each(|i| _ = f[1].put_task(&g, Some(i), tick(true), now).unwrap());
        assert_eq!((f[1].waiting(), f[1].next(now)), (0, now + WAIT));
        assert!(one_way_to(&mut f, 1, 0, now) == 0, "it waits for more");
        now += WAIT;
        // (To Alex, and one that he takes to Max.)
        assert_eq!(one_way_to(&mut f, 1, 0, now), 2);
        all(&mut f, &mut now, 3);
        assert!(f.iter().all(|x| x.study(&g, now).unwrap().tasks.iter().all(|t| t.done == Some(lea))));
        assert_eq!(all(&mut f, &mut now, 5), 0, "at rest");
        // Nothing changed: nothing to send.
        f[2].put_task(&g, Some(&ids[0]), tick(true), now).unwrap();
        f[2].put_task(&g, Some(&ids[0]), TaskChange { place: Some(0), ..new("Aufgabe 1") }, now).unwrap();
        assert!(f[2].boards_due.is_empty() && f[2].events().iter().all(|e| *e == Event::Study { chat: g }));

        // The last one to the top, then in between until there is no room.
        f[2].put_task(&g, Some(&ids[4]), TaskChange { place: Some(0), ..TaskChange::default() }, now).unwrap();
        for n in 0..80 {
            f[2].put_task(&g, Some(&ids[n % 2]), TaskChange { place: Some(1), ..tick(false) }, now).unwrap();
            assert_eq!(f[2].study(&g, now).unwrap().tasks[1].id, ids[n % 2]);
        }
        all(&mut f, &mut now, 3);
        assert_eq!(list(&f[0], &g), ["x Aufgabe 5", "Aufgabe 2", "Aufgabe 1", "x Aufgabe 3", "x Aufgabe 4"]);

        // Pause, go on, over, away.
        f[2].set_timer(&g, TimerStep::Pause, start + 10 * MINUTE).unwrap();
        now += HOUR;
        all(&mut f, &mut now, 2);
        let t = f[0].study(&g, now).unwrap().timer.unwrap();
        assert_eq!((t.left, t.running, t.ends, t.by), (15 * MINUTE, false, None, f[0].me()));
        f[1].set_timer(&g, TimerStep::Go, now).unwrap();
        all(&mut f, &mut now, 5);
        assert_eq!(f[0].study(&g, now).unwrap().timer.unwrap().left, 10 * MINUTE);
        let t = f[2].study(&g, now + DAY).unwrap().timer.unwrap();
        assert_eq!((t.left, t.running, t.ends), (0, false, None));
        f[0].set_timer(&g, TimerStep::Stop, now).unwrap();
        all(&mut f, &mut now, 2);
        assert!(f.iter().all(|x| x.study(&g, now).unwrap().timer.is_none()));
        assert!(matches!(f[0].set_timer(&g, TimerStep::Pause, now), Err(Error::Unknown)));
        assert!(matches!(f[0].set_timer(&g, TimerStep::Start(2 * DAY), now), Err(Error::TooBig)));
    }
    fn one_way_to(f: &mut [Friends], i: usize, j: usize, now: Millis) -> usize {
        let (a, b) = f.split_at_mut(i.max(j));
        let (x, y) = if i < j { (&mut a[i], &mut b[0]) } else { (&mut b[0], &mut a[j]) };
        one_way(x, y, now).len()
    }

    #[test]
    fn a_task_taken_off_stays_off_and_there_is_an_end() {
        let r = Root::new("study-off");
        let mut now = T;
        let (mut f, g) = group(&r, &mut now);
        let id = f[0].put_task(&g, None, new("alt"), now).unwrap();
        all(&mut f, &mut now, 3);
        // Max is offline and does a lot with it; meanwhile it is taken off, and its place used.
        let mut max = f.pop().unwrap();
        for n in 0..30 {
            max.put_task(&g, Some(&id), tick(n % 2 == 0), now).unwrap();
        }
        f[1].remove_task(&g, &id, now).unwrap();
        all(&mut f, &mut now, 2);
        let next = f[0].put_task(&g, None, new("neu"), now).unwrap();
        assert!((next.device, next.slot) == (id.device, id.slot) && next != id);
        assert!(matches!(f[1].put_task(&g, Some(&id), tick(true), now), Err(Error::Unknown)));
        f.push(max);
        all(&mut f, &mut now, 4);
        assert!(f.iter().all(|x| list(x, &g) == ["neu"]));
        // The same if both have only the clock to blame.
        for n in 1..MAX_TASKS {
            f[1].put_task(&g, None, new(&"ä".repeat(150 + n)), now).unwrap();
        }
        assert!(matches!(f[1].put_task(&g, None, new("zu viel"), now), Err(Error::TooMany)));
        assert!(matches!(f[1].put_task(&g, None, new(" \n"), now), Err(Error::Empty)));
        all(&mut f, &mut now, 3);
        assert!(f.iter().all(|x| list(x, &g).len() == MAX_TASKS && list(x, &g).iter().all(|t| t.chars().count() <= MAX_TASK)));
        // Hundreds of tasks later nothing is left of them.
        for _ in 0..6 {
            for t in f[1].study(&g, now).unwrap().tasks {
                f[1].remove_task(&g, &t.id, now).unwrap();
            }
            (0..40).for_each(|n| _ = f[1].put_task(&g, None, new(&n.to_string()), now).unwrap());
            all(&mut f, &mut now, 2);
        }
        assert!(f.iter().all(|x| list(x, &g).len() == 40 && x.boards[&g].entries.len() <= 51));
    }

    #[test]
    fn only_who_is_in_it_sees_and_changes_it() {
        let r = Root::new("study-in");
        let mut now = T;
        let (mut f, g) = group(&r, &mut now);
        let mut jona = r.person(4, "Jona");
        befriend(&mut f[0], &mut jona, &mut now);
        let id = f[2].put_task(&g, None, new("von Max"), now).unwrap();
        f[2].set_timer(&g, TimerStep::Start(HOUR), now).unwrap();
        all(&mut f, &mut now, 3);
        f[0].add_member(&g, &jona.me(), now).unwrap();
        f.push(jona);
        all(&mut f, &mut now, 3);
        f[1].put_task(&g, None, new("von Lea"), now).unwrap();
        all(&mut f, &mut now, 3);
        // Invited, but no yes yet.
        assert!(f[3].study(&g, now).is_none() && f[3].boards.is_empty() && !f[3].events().contains(&Event::Study { chat: g }));
        assert!(f[3].put_task(&g, None, new("x"), now).is_err() && f[3].set_timer(&g, TimerStep::Stop, now).is_err());
        f[3].accept_group(&g, now).unwrap();
        all(&mut f, &mut now, 5);
        assert_eq!((list(&f[3], &g), f[3].study(&g, now).unwrap().timer.is_some()), (vec!["von Max".into(), "von Lea".into()], true));

        // Max is out. What he did stays, and what he goes on doing reaches nobody, also not
        // through someone who hasn't heard yet.
        let (mut max, mut lea) = (f.remove(2), f.remove(1));
        let pm = max.me();
        f[0].remove_member(&g, &pm, now).unwrap();
        max.put_task(&g, Some(&id), new("böse"), now).unwrap();
        max.put_task(&g, None, new("noch mehr"), now).unwrap();
        talk(&mut max, &mut lea, &mut now, 2);
        assert_eq!(list(&lea, &g), ["böse", "von Lea", "noch mehr"]);
        f.push(lea);
        all(&mut f, &mut now, 6);
        meet_all(&mut f, &mut now);
        for x in &f {
            assert_eq!(list(x, &g), ["von Max", "von Lea"]);
            assert!(x.study(&g, now).unwrap().timer.is_some_and(|t| t.by == pm));
            assert!(x.boards[&g].valid(&x.writers(&x.groups[&g])).all(|e| e.body.person != pm));
        }
        f.push(max);
        all(&mut f, &mut now, 4);
        assert!(f[3].study(&g, now).is_none() && f[3].boards.is_empty() && r.size_of(3, &format!("study/{g}.bin")) == 0);
        assert_eq!(list(&f[0], &g), ["von Max", "von Lea"]);

        // Blocked: not shown, but the others go on.
        let pl = f[2].me();
        f[0].block(&pl, now).unwrap();
        assert_eq!(list(&f[0], &g), ["von Max"]);
    }
    fn meet_all(f: &mut [Friends], now: &mut Millis) {
        let ends: Vec<Endpoint> = f.iter().map(|x| x.id.endpoint).collect();
        for x in f.iter_mut() {
            let own = x.id.endpoint;
            ends.iter().filter(|e| **e != own).for_each(|e| x.met(e, *now).unwrap());
        }
        all(f, now, 5);
    }

    #[test]
    fn a_wrong_clock_makes_no_timer_wrong() {
        let r = Root::new("study-clock");
        let mut now = T;
        let (mut f, g) = group(&r, &mut now);
        // Lea's clock is far ahead or behind; both are connected directly.
        for off in [5 * HOUR as i64, -(40 * DAY as i64)] {
            let hers = |now: Millis| now.saturating_add_signed(off);
            f[1].set_timer(&g, TimerStep::Start(30 * MINUTE), hers(now)).unwrap();
            let start = now;
            let (alex, lea) = f.split_at_mut(1);
            for _ in 0..3 {
                now += 5 * MINUTE;
                let e = [alex[0].id.endpoint, lea[0].id.endpoint];
                for d in lea[0].pump(hers(now), &[&Open(vec![e[0]])]) {
                    d.wires.iter().for_each(|w| drop(alex[0].receive(w, Some(&e[1]), now)));
                    lea[0].sent(d.ticket, Outcome::Handed, hers(now)).unwrap();
                }
            }
            let t = alex[0].study(&g, now).unwrap().timer.unwrap();
            assert_eq!((t.left, t.ends), (30 * MINUTE - (now - start), Some(start + 30 * MINUTE)), "{off}");
            assert_eq!(lea[0].study(&g, hers(now)).unwrap().timer.unwrap().left, t.left);
            // Her changes count in turn, whatever the clocks say.
            let id = f[0].put_task(&g, None, new("eins"), now).unwrap();
            f[0].set_timer(&g, TimerStep::Stop, now).unwrap();
            all(&mut f, &mut now, 2);
            f[1].put_task(&g, Some(&id), new("zwei"), hers(now)).unwrap();
            now += WAIT_MOST;
            one_way_at(&mut f, hers(now), now);
            assert_eq!(list(&f[0], &g), ["zwei"], "{off}");
            f[0].remove_task(&g, &id, now).unwrap();
            all(&mut f, &mut now, 2);
        }
        // Not from her directly and from the future: it began now at the latest.
        let e = Entry::make(Body { chat: g, person: f[1].me(), slot: None, life: 99, step: 0, at: 0, clock: Some(Watch { length: HOUR, started: now + DAY, paused: None, by: f[1].me() }), job: None, more: vec![] }, f[1].device(), &f[1].id.keys.sign);
        let (pl, d) = (f[1].me(), f[1].device());
        f[0].on_study(pl, d, StudyNews { chat: g, off: 0, entries: vec![e.signed] }, None, now).unwrap();
        assert_eq!(f[0].study(&g, now + MINUTE).unwrap().timer.unwrap().left, HOUR - MINUTE);
    }
    fn one_way_at(f: &mut [Friends], hers: Millis, now: Millis) {
        let (alex, lea) = f.split_at_mut(1);
        let e = [alex[0].id.endpoint, lea[0].id.endpoint];
        for d in lea[0].pump(hers, &[&Open(vec![e[0]])]) {
            d.wires.iter().for_each(|w| drop(alex[0].receive(w, Some(&e[1]), now)));
        }
    }

    #[test]
    fn it_survives_a_stop_new_devices_and_a_lost_one() {
        let r = Root::new("study-own");
        let mut now = T;
        let (mut f, g) = group(&r, &mut now);
        let id = f[1].put_task(&g, None, new("eins"), now).unwrap();
        // Stopped before it went out.
        drop(f.remove(1));
        f.insert(1, r.open(2, 77));
        all(&mut f, &mut now, 3);
        assert_eq!(list(&f[0], &g), ["eins"]);
        assert!(!f[1].boards[&g].unsent);
        // A new device has it with the pairing, and hears of changes from the other one.
        let second = { let l = &mut f[1]; r.device(l, 5, now) };
        assert_eq!(list(&second, &g), ["eins"]);
        f.push(second);
        all(&mut f, &mut now, 3);
        f[3].put_task(&g, None, new("vom Zweiten"), now).unwrap();
        f[3].put_task(&g, Some(&id), tick(true), now).unwrap();
        all(&mut f, &mut now, 4);
        assert!(f.iter().all(|x| list(x, &g) == ["x eins", "vom Zweiten"]));
        // It gets lost: what it wrote stays, signed by the one that is there.
        let lost = f.pop().unwrap();
        f[1].remove_device(&lost.device(), &[], now).unwrap();
        all(&mut f, &mut now, 4);
        assert!(f.iter().all(|x| list(x, &g) == ["x eins", "vom Zweiten"] && x.boards[&g].entries.values().all(|e| e.signed.device != lost.device())));
        // From the vault.
        let v = f[1].vault(true, now).unwrap();
        let back = Friends::restore(&r.0.join("back"), &v, [9; 32], "Neu", now, Box::new(crate::testing::SeededRandom::new(50))).unwrap();
        assert_eq!(list(&back, &g), ["x eins", "vom Zweiten"]);
    }

    #[test]
    fn a_later_version_loses_nothing_and_messages_have_their_own_room() {
        let r = Root::new("study-later");
        let mut now = T;
        let (mut f, g) = group(&r, &mut now);
        let id = f[1].put_task(&g, None, new("eins"), now).unwrap();
        // Lea's later n0te knows more about a task: a field here, one there.
        #[derive(serde::Serialize)]
        struct LaterFile {
            chat: ChatId,
            entries: Vec<()>,
            unsent: bool,
            new: String,
        }
        let f0: File = dec(&enc(&LaterFile { chat: g, entries: vec![], unsent: true, new: "x".into() })).unwrap();
        assert!(Board::read(f0).1.unsent);
        let (key, dev) = (f[1].id.keys.sign.clone(), f[1].device());
        let e = f[1].boards.get_mut(&g).unwrap().entries.values_mut().next().unwrap();
        e.body.more = vec![More { what: 9, data: vec![1, 2, 3] }];
        *e = Entry::make(e.body.clone(), dev, &key);
        all(&mut f, &mut now, 3);
        f[0].put_task(&g, Some(&id), tick(true), now).unwrap();
        all(&mut f, &mut now, 3);
        assert_eq!(list(&f[1], &g), ["x eins"]);
        assert_eq!(f[1].boards[&g].entries[&Some((id.device, id.slot))].body.more, [More { what: 9, data: vec![1, 2, 3] }]);

        // Whoever floods it uses up only the room for this.
        let (pl, dev) = (f[1].me(), f[1].device());
        let news = enc(&StudyNews { chat: g, off: 0, entries: vec![] });
        let refused = (0..2000u32).filter(|n| {
            let l = Letter { item: as_id(hash("x", &[&n.to_le_bytes()])), from: pl, at: now, kind: STUDY, data: news.clone() };
            f[0].take_letter(Box_::Group(g), dev, l, None, 500, false, now).is_err()
        });
        assert!(refused.count() >= 1000);
        assert!(!f[0].events().iter().any(|e| matches!(e, Event::TooMuch { .. })));
        let m = say(&mut f[1], &g, "geht noch", now);
        all(&mut f, &mut now, 2);
        assert!(f[0].chat(&g).unwrap().message(&m).is_some());
    }

    /// A lost own device leaps ahead with the timer before it is taken off: after that the owner and the
    /// group must still agree about the timer.
    fn leap(name: &str, life: u64) {
        let r = Root::new(name);
        let mut now = T;
        let (mut a, mut l) = (r.person(1, "Alex"), r.person(2, "Lea"));
        befriend(&mut a, &mut l, &mut now);
        let g = a.create_group("Lerngruppe", &[l.me()], now).unwrap();
        let phone = r.device(&mut a, 9, now);
        let mut f = vec![a, l, phone];
        _ = all(&mut f, &mut now, 3);
        f[1].accept_group(&g, now).unwrap();
        _ = all(&mut f, &mut now, 5);
        f[0].set_timer(&g, TimerStep::Start(DAY), now).unwrap();
        _ = all(&mut f, &mut now, 3);
        assert!(f.iter().all(|f| f.study(&g, now).unwrap().timer.is_some()));

        let x = &mut f[2];
        let body = Body { chat: g, person: x.me(), slot: None, life, step: 3, at: now, clock: None, job: None, more: vec![] };
        let e = Entry::make(body, x.device(), &x.id.keys.sign);
        x.boards.entry(g).or_default().entries.insert(None, e);
        x.board_changed(&g, true, true, true, now).unwrap();
        _ = all(&mut f, &mut now, 3);
        let phone = f.pop().unwrap().device();
        f[0].remove_device(&phone, &[], now).unwrap();
        _ = all(&mut f, &mut now, 5);

        f[0].set_timer(&g, TimerStep::Start(DAY), now).unwrap();
        _ = all(&mut f, &mut now, 5);
        let of = |f: &Friends| f.study(&g, now).unwrap().timer.map(|t| t.by);
        let first = (of(&f[0]), of(&f[1]));
        f[1].set_timer(&g, TimerStep::Stop, now).unwrap();
        f[1].set_timer(&g, TimerStep::Start(HOUR), now).unwrap();
        _ = all(&mut f, &mut now, 5);
        let len = |f: &Friends| f.study(&g, now).unwrap().timer.map(|t| t.length);
        let second = (len(&f[0]), len(&f[1]));
        let life = |f: &Friends| f.boards[&g].entries[&None].body.life;
        assert!(first.0 == first.1 && second.0 == second.1, "after Alex: {first:?}, after Lea: {second:?}, lives {} {}", life(&f[0]), life(&f[1]));
    }
    #[test]
    fn a_leap_of_a_lost_device_parts_nobody() {
        for (n, life) in [50, crate::study::most(T), crate::study::most(T + HOUR), 1 << 59, 1 << 60, u64::MAX].into_iter().enumerate() {
            leap(&format!("leap-{n}"), life);
        }
    }
}
