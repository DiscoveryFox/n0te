//! The same as commands with texts, for the service (n0te Laptop, the command line): answers are
//! JSON. `friends help` lists them.

use n0te_core::friends::Part as Shown;
use serde_json::{Value, json};

use super::api::bad;
use super::*;

pub const HELP: &str = "\
friends                              everything but the messages
friends start NAME [COLOUR]          a profile (or another name); COLOUR 0xAARRGGBB as a number
friends set SWITCH on|off            on, online, read_marks, relays, drive, carriers, carry
friends relays [ADDRESS …]           own relays (none: n0te's choice)
friends code                         a code for one person, good for 7 days
friends read-code TEXT | add TEXT    what a code says | ask that person
friends confirm|decline PERSON       after comparing the four words
friends rule PERSON RULE on|off      see_online, see_open, see_where, send, write, fetch, quiet
friends block PERSON on|off | remove PERSON [chat] | nudge PERSON
friends messages CHAT [CURSOR [N]] | message CHAT ID | read CHAT | typing CHAT [PAGE]
friends send CHAT PARTS [REPLY] | edit CHAT ID PARTS | delete CHAT ID     PARTS: JSON or a text
friends stick CHAT PARTS | done CHAT ID on|off | react CHAT ID SIGN|- | answers CHAT ID | notes NOTEBOOK SHEET
friends fetch CHAT ID HASH           a file somebody offered
friends group NAME PERSON … | group-add CHAT PERSON | group-remove CHAT PERSON
friends chat-quiet CHAT on|off
friends group-accept CHAT | group-rename CHAT NAME | group-leave CHAT | group-delete CHAT
friends share CHAT NOTEBOOK read|write [TEXT] | unshare INVITE
friends use-other DEVICE | remove-device ID [KEEP …] [-- GONE …] | settle-devices [MINE …] [-- OTHERS …] | forget
friends paused-answer ID yes|no | removed-read ID
friends chat-delete CHAT             a conversation kept after its friend was removed
friends study-timer CHAT start|pause|reset [SECONDS]        start without SECONDS goes on
friends study-task CHAT ID|- TEXT PERSON|- on|off           the whole task; ID - is a new one
friends study-task-delete CHAT ID
friends round [SECONDS]              ask everywhere once";

fn on(text: &str) -> Result<bool> {
    match text {
        "on" | "an" | "1" | "true" => Ok(true),
        "off" | "aus" | "0" | "false" => Ok(false),
        _ => Err(bad("on oder off")),
    }
}

/// Parts as JSON, or a mere text.
fn parts(text: &str) -> Result<Vec<Shown>> {
    if text.trim_start().starts_with("[{") {
        serde_json::from_str(text).map_err(|e| Error::Invalid(format!("Teile: {e}")))
    } else {
        Ok(vec![Shown::Text { text: text.into() }])
    }
}

impl Engine {
    /// Friends by command: `args` without the leading "friends".
    pub fn friends_command(&self, args: &[String]) -> Result<Value> {
        let a = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
        let need = |i: usize| args.get(i).map(String::as_str).filter(|s| !s.is_empty()).ok_or_else(|| Error::Invalid(format!("es fehlt etwas:\n{HELP}")));
        let to = |v: Value| Ok(v);
        let ok = |r: Result<()>| r.map(|()| json!({ "ok": true }));
        match a(0) {
            "" => to(json!(self.friends())),
            "help" => to(json!({ "help": HELP })),
            "start" => ok(self.friends_start(need(1)?, a(2).parse().unwrap_or(0xff5b_8def))),
            "set" => ok(self.friends_set(need(1)?, on(a(2))?)),
            "relays" => ok(self.friends_set_relays(&args[1..])),
            "code" => to(json!({ "code": self.friends_code()? })),
            "read-code" => to(json!(self.friends_read_code(need(1)?)?)),
            "add" => to(json!({ "person": self.friends_add(need(1)?)? })),
            "confirm" => ok(self.friends_confirm(need(1)?)),
            "decline" => ok(self.friends_decline(need(1)?)),
            "rule" => ok(self.friends_rule(need(1)?, need(2)?, on(a(3))?)),
            "block" => ok(self.friends_block(need(1)?, on(a(2))?)),
            "remove" => ok(self.friends_remove(need(1)?, a(2) == "chat")),
            "nudge" => to(json!({ "there": self.friends_nudge(need(1)?)? })),
            "messages" => to(json!(self.friends_messages(need(1)?, a(2), a(3).parse().unwrap_or(50))?)),
            "message" => to(json!(self.friends_message(need(1)?, need(2)?)?)),
            "read" => ok(self.friends_read(need(1)?)),
            "typing" => ok(self.friends_typing(need(1)?, a(2))),
            "send" => to(json!({ "id": self.friends_send(need(1)?, parts(need(2)?)?, a(3))? })),
            "edit" => ok(self.friends_edit(need(1)?, need(2)?, parts(need(3)?)?)),
            "delete" => ok(self.friends_delete(need(1)?, need(2)?)),
            "stick" => to(json!({ "id": self.friends_stick(need(1)?, parts(need(2)?)?)? })),
            "done" => ok(self.friends_done(need(1)?, need(2)?, on(a(3))?)),
            "answers" => to(json!(self.friends_answers(need(1)?, need(2)?)?)),
            "react" => ok(self.friends_react(need(1)?, need(2)?, if a(3) == "-" { "" } else { a(3) })),
            "notes" => to(json!(self.friends_notes(need(1)?, need(2)?))),
            "fetch" => ok(self.friends_fetch(need(1)?, need(2)?, need(3)?)),
            "group" => to(json!({ "chat": self.friends_group(need(1)?, args.get(2..).unwrap_or_default())? })),
            "group-add" => ok(self.friends_group_add(need(1)?, need(2)?)),
            "group-remove" => ok(self.friends_group_remove(need(1)?, need(2)?)),
            "group-rename" => ok(self.friends_group_rename(need(1)?, need(2)?)),
            "chat-quiet" => ok(self.friends_chat_quiet(need(1)?, on(need(2)?)?)),
            "group-accept" => ok(self.friends_group_accept(need(1)?)),
            "group-delete" => ok(self.friends_group_delete(need(1)?)),
            "group-leave" => ok(self.friends_group_leave(need(1)?)),
            "share" => to(json!({ "id": self.friends_share(need(1)?, need(2)?, need(3)? == "write", a(4))? })),
            "unshare" => ok(self.friends_unshare(need(1)?)),
            "use-other" => ok(self.friends_use_other(need(1)?)),
            "remove-device" => {
                let (keep, gone) = halves(args.get(2..).unwrap_or_default());
                ok(self.friends_remove_device(need(1)?, keep, gone))
            },
            "settle-devices" => {
                let (mine, others) = halves(&args[1..]);
                ok(self.friends_settle_devices(mine, others))
            },
            "paused-answer" => ok(self.friends_paused_answer(need(1)?, a(2) == "yes")),
            "removed-read" => ok(self.friends_removed_read(need(1)?)),
            "chat-delete" => ok(self.friends_chat_delete(need(1)?)),
            "study-timer" => ok(self.friends_study_timer(need(1)?, need(2)?, if a(3).is_empty() { 0 } else { a(3).parse().map_err(|_| bad("SECONDS: eine Zahl"))? })),
            "study-task" => to(json!({ "id": self.friends_study_task(need(1)?, if need(2)? == "-" { "" } else { a(2) }, need(3)?, if need(4)? == "-" { "" } else { a(4) }, on(need(5)?)?)? })),
            "study-task-delete" => ok(self.friends_study_task_delete(need(1)?, need(2)?)),
            "forget" => ok(self.friends_forget()),
            "round" => to(json!(self.friends_round(Duration::from_secs(a(1).parse().unwrap_or(25).clamp(1, 120))))),
            x => Err(Error::Invalid(format!("unbekannt: {x}\n{HELP}"))),
        }
    }
}

/// What was chosen, and after "--" what was shown and not chosen.
fn halves(args: &[String]) -> (&[String], &[String]) {
    match args.iter().position(|a| a == "--") {
        Some(i) => (&args[..i], &args[i + 1..]),
        None => (args, &[]),
    }
}
