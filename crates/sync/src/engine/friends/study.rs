//! The study room of a group: the timer and the tasks everybody in it shares. The state is
//! `n0te_friends`'; here it becomes what the screens show and ask for.

use n0te_core::friends as view;
use n0te_friends::{TaskChange, TaskId, TimerStep};

use super::api::{bad, id};
use super::*;

fn seconds(ms: Millis) -> u32 {
    ms.div_ceil(1000).min(u32::MAX as u64) as u32
}

pub(super) fn shown(f: &Friends, chat: &ChatId, now: Millis) -> Option<view::Study> {
    let s = f.study(chat, now)?;
    let members = f.groups().into_iter().find(|g| g.chat == *chat).map(|g| g.members).unwrap_or_default();
    // (As the group calls them: not everybody in it is a friend.)
    let name = |p: &PersonId| members.iter().find(|m| m.0 == *p).map(|m| m.1.clone()).or_else(|| f.name_of(p)).unwrap_or_default();
    let timer = s.timer.map(|t| view::StudyTimer { running: t.running, until: t.ends.filter(|_| t.running).unwrap_or(0), left: seconds(t.left), total: seconds(t.length), by: name(&t.by) }).unwrap_or_default();
    let tasks = s
        .tasks
        .into_iter()
        .map(|t| view::StudyTask { id: t.id.to_string(), text: t.text, person: t.who.map(|p| p.to_string()).unwrap_or_default(), name: t.who.map(|p| name(&p)).unwrap_or_default(), done: t.done.is_some(), done_by: t.done.map(|p| name(&p)).unwrap_or_default() })
        .collect();
    Some(view::Study { timer, tasks })
}

impl Engine {
    /// "start" with seconds: a new timer, for all; with 0: goes on where it was paused. "pause",
    /// "reset": away with it.
    pub fn friends_study_timer(&self, chat: &str, what: &str, seconds: u32) -> Result<()> {
        let (run, c) = (self.friends_run()?, id::<ChatId>(chat)?);
        let step = match (what, seconds) {
            ("start", 0) => TimerStep::Go,
            ("start", s) => TimerStep::Start(s as Millis * 1000),
            ("pause", _) => TimerStep::Pause,
            ("reset", _) => TimerStep::Stop,
            _ => return Err(bad("start, pause oder reset")),
        };
        run.change(|f, now| f.set_timer(&c, step, now))
    }

    /// A new task (`task` ""), or a task as it is to be now: only what differs is told, so two
    /// people changing different things of one both get their way. Returns its id.
    pub fn friends_study_task(&self, chat: &str, task: &str, text: &str, person: &str, done: bool) -> Result<String> {
        let (run, c) = (self.friends_run()?, id::<ChatId>(chat)?);
        let who: Option<PersonId> = if person.is_empty() { None } else { Some(id(person)?) };
        let known: Option<TaskId> = if task.is_empty() { None } else { Some(id(task)?) };
        let made = run.change(|f, now| {
            let was = match &known {
                Some(t) => Some(f.study(&c, now).and_then(|s| s.tasks.into_iter().find(|x| x.id == *t)).ok_or(n0te_friends::Error::Unknown)?),
                None => None,
            };
            let (old_text, old_who, old_done) = was.map(|t| (t.text, t.who, t.done.is_some())).unwrap_or_default();
            let change = TaskChange { text: (known.is_none() || old_text != text).then(|| text.to_string()), who: (old_who != who).then_some(who), done: (old_done != done).then_some(done), ..TaskChange::default() };
            match known {
                Some(t) if change.text.is_none() && change.who.is_none() && change.done.is_none() => Ok(t),
                _ => f.put_task(&c, known.as_ref(), change, now),
            }
        })?;
        Ok(made.to_string())
    }

    pub fn friends_study_task_delete(&self, chat: &str, task: &str) -> Result<()> {
        let (run, c, t) = (self.friends_run()?, id::<ChatId>(chat)?, id::<TaskId>(task)?);
        run.change(|f, now| f.remove_task(&c, &t, now))
    }
}
