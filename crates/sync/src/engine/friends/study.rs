//! The study room of a group: the timer and the tasks everybody in it shares. The state is
//! `n0te_friends`'; here it becomes what the screens show and ask for.

use n0te_core::friends as view;

use super::*;

pub(super) const LATER: &str = "Das kann dieser Stand noch nicht.";

pub(super) fn shown(_f: &Friends, _chat: &ChatId, _now: Millis) -> Option<view::Study> {
    None
}

impl Engine {
    /// "start" with seconds: a new timer, for all; with 0: goes on where it was paused. "pause",
    /// "reset": away with it.
    pub fn friends_study_timer(&self, _chat: &str, _what: &str, _seconds: u32) -> Result<()> {
        Err(api::bad(LATER))
    }

    /// A new task (`id` ""), or a task as it is to be now: only what differs is told, so two people
    /// changing different things of one both get their way. Returns its id.
    pub fn friends_study_task(&self, _chat: &str, _id: &str, _text: &str, _person: &str, _done: bool) -> Result<String> {
        Err(api::bad(LATER))
    }

    pub fn friends_study_task_delete(&self, _chat: &str, _id: &str) -> Result<()> {
        Err(api::bad(LATER))
    }
}
