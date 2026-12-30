//! pkg F3 (1.0): friends for the windows: every call of the sync service's `friends …`, typed.
//! What comes back and the words for every state are `n0te_core::friends`'.
//!
//! All of it asks the service and may take a moment, so never from the window's thread: use
//! `Task::perform` with [`off`]. Errors are sentences to show.

use std::time::Duration;

use n0te_core::friends::{Code, Message, News, Overview, Part};
use serde_json::Value;

type R<T> = Result<T, String>;

/// Runs one of the calls below away from the window.
pub async fn off<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = iced::futures::channel::oneshot::channel();
    std::thread::Builder::new()
        .name("n0te-friends-ask".into())
        .spawn(move || {
            let _ = tx.send(f());
        })
        .ok()?;
    rx.await.ok()
}

fn ask(args: &[&str], seconds: u64) -> R<Value> {
    let all: Vec<&str> = std::iter::once("friends").chain(args.iter().copied()).collect();
    let out = crate::live::request_within(&all, Duration::from_secs(seconds))?;
    serde_json::from_str(&out).map_err(|e| e.to_string())
}
/// An answer as the type the caller returns.
macro_rules! get {
    ($args:expr, $seconds:expr) => {
        ask($args, $seconds).and_then(|v| serde_json::from_value(v).map_err(|e| e.to_string()))
    };
}
fn go(args: &[&str]) -> R<()> {
    ask(args, SOME).map(drop)
}
fn text(args: &[&str], key: &str) -> R<String> {
    Ok(ask(args, SOME)?[key].as_str().unwrap_or_default().to_string())
}
fn on(b: bool) -> &'static str {
    if b { "on" } else { "off" }
}
fn json(parts: &[Part]) -> String {
    serde_json::to_string(parts).unwrap_or_default()
}

/// Longer than the five seconds after which `live` takes the whole service for stuck.
const SOME: u64 = 10;
const LONG: u64 = 90;

/// Everything but the messages: again after every [`News::Changed`].
pub fn overview() -> R<Overview> {
    get!(&[], SOME)
}
/// The profile, or another name and colour (0xAARRGGBB).
pub fn start(name: &str, colour: u32) -> R<()> {
    go(&["start", name, &colour.to_string()])
}
/// One of `n0te_core::friends::SWITCHES`.
pub fn set(switch: &str, yes: bool) -> R<()> {
    go(&["set", switch, on(yes)])
}
/// Own relays (empty: n0te's choice).
pub fn set_relays(list: &[String]) -> R<()> {
    go(&std::iter::once("relays").chain(list.iter().map(String::as_str)).collect::<Vec<_>>())
}

/// A link to show as a QR code or to send: for one person, good for 7 days.
pub fn code() -> R<String> {
    text(&["code"], "code")
}
/// What a pasted code says; nobody is asked yet.
pub fn read_code(code: &str) -> R<Code> {
    get!(&["read-code", code], SOME)
}
/// Asks that person; returns who it is.
pub fn add(code: &str) -> R<String> {
    text(&["add", code], "person")
}
/// The four words are the same.
pub fn confirm(person: &str) -> R<()> {
    go(&["confirm", person])
}
pub fn decline(person: &str) -> R<()> {
    go(&["decline", person])
}
/// A field of `Rules` by its name.
pub fn rule(person: &str, rule: &str, yes: bool) -> R<()> {
    go(&["rule", person, rule, on(yes)])
}
pub fn block(person: &str, yes: bool) -> R<()> {
    go(&["block", person, on(yes)])
}
pub fn remove(person: &str, with_chat: bool) -> R<()> {
    go(&["remove", person, if with_chat { "chat" } else { "" }])
}
/// False: they aren't connected, it went nowhere.
pub fn nudge(person: &str) -> R<bool> {
    Ok(ask(&["nudge", person], SOME)?["there"] == true)
}

/// The last `limit` messages before the one with this `cursor` ("": the latest), oldest first.
pub fn messages(chat: &str, before: &str, limit: u32) -> R<Vec<Message>> {
    get!(&["messages", chat, before, &limit.to_string()], SOME)
}
pub fn message(chat: &str, id: &str) -> R<Option<Message>> {
    get!(&["message", chat, id], SOME)
}
/// Returns the message's id. Files by `path`, `name`, `what`, `pages`.
pub fn send(chat: &str, parts: &[Part], reply: &str) -> R<String> {
    if parts.is_empty() {
        return Err("Da ist noch nichts drin.".into());
    }
    text(&["send", chat, &json(parts), reply], "id")
}
/// A note on a page: the first part is its [`Part::Place`].
pub fn stick(chat: &str, parts: &[Part]) -> R<String> {
    text(&["stick", chat, &json(parts)], "id")
}
pub fn edit(chat: &str, id: &str, parts: &[Part]) -> R<()> {
    go(&["edit", chat, id, &json(parts)])
}
pub fn delete(chat: &str, id: &str) -> R<()> {
    go(&["delete", chat, id])
}
pub fn done(chat: &str, note: &str, yes: bool) -> R<()> {
    go(&["done", chat, note, on(yes)])
}
/// The messages that answer one, oldest first.
pub fn answers(chat: &str, id: &str) -> R<Vec<Message>> {
    get!(&["answers", chat, id], SOME)
}
/// A sign under someone else's message in place of the own one ("": takes it back).
pub fn react(chat: &str, id: &str, sign: &str) -> R<()> {
    go(&["react", chat, id, if sign.is_empty() { "-" } else { sign }])
}
/// The notes on a page (none while the service isn't there).
pub fn notes(notebook: &str, sheet: &str) -> Vec<Message> {
    get!(&["notes", notebook, sheet], SOME).unwrap_or_default()
}
/// The conversation is on the screen.
pub fn read(chat: &str) -> R<()> {
    go(&["read", chat])
}
/// Every three seconds or so while the user writes.
pub fn typing(chat: &str, page: &str) -> R<()> {
    go(&["typing", chat, page])
}
pub fn fetch(chat: &str, message: &str, hash: &str) -> R<()> {
    go(&["fetch", chat, message, hash])
}

/// Mutes a conversation on this device only.
pub fn chat_quiet(chat: &str, yes: bool) -> R<()> {
    go(&["chat-quiet", chat, on(yes)])
}

/// Invites to a new group; returns its conversation.
pub fn group(name: &str, people: &[String]) -> R<String> {
    text(&["group", name].into_iter().chain(people.iter().map(String::as_str)).collect::<Vec<_>>(), "chat")
}
pub fn group_accept(chat: &str) -> R<()> {
    go(&["group-accept", chat])
}
pub fn group_add(chat: &str, person: &str) -> R<()> {
    go(&["group-add", chat, person])
}
pub fn group_remove(chat: &str, person: &str) -> R<()> {
    go(&["group-remove", chat, person])
}
pub fn group_rename(chat: &str, name: &str) -> R<()> {
    go(&["group-rename", chat, name])
}
/// Also "no" to an invitation.
pub fn group_leave(chat: &str) -> R<()> {
    go(&["group-leave", chat])
}
pub fn group_delete(chat: &str) -> R<()> {
    go(&["group-delete", chat])
}

/// Shares a notebook in a conversation; returns the message.
pub fn share(chat: &str, notebook: &str, write: bool, words: &str) -> R<String> {
    text(&["share", chat, notebook, if write { "write" } else { "read" }, words], "id")
}
pub fn unshare(invite: &str) -> R<()> {
    go(&["unshare", invite])
}
/// `Overview::twin`: this device takes the friends of that one.
pub fn use_other(device: &str) -> R<()> {
    ask(&["use-other", device], LONG).map(drop)
}
/// `keep`: those of its `brings` the user still has; the others go too.
/// `gone`: those shown with it and not ticked; anybody else who goes along is asked about.
pub fn remove_device(id: &str, keep: &[String], gone: &[String]) -> R<()> {
    go(&two(&["remove-device", id], keep, gone))
}
/// Which own devices belong to the user, of `Overview::unclear`, `paused` and `me.devices` (this
/// device always does); the others go, for good. `others`: those shown and not ticked.
pub fn settle_devices(mine: &[String], others: &[String]) -> R<()> {
    go(&two(&["settle-devices"], mine, others))
}
/// A command with two lists of devices, "--" between them.
fn two<'a>(what: &[&'a str], a: &'a [String], b: &'a [String]) -> Vec<&'a str> {
    what.iter().copied().chain(a.iter().map(String::as_str)).chain(["--"]).chain(b.iter().map(String::as_str)).collect()
}
/// The notice about a device that was taken off (`Overview::removed`) was read.
pub fn removed_read(id: &str) -> R<()> {
    go(&["removed-read", id])
}
/// `Overview::paused`: another own device took it off, and that is right (it is unpaired here
/// too). "No" only while there is no friends profile: else [`settle_devices`] says it.
pub fn paused_answer(id: &str, right: bool) -> R<()> {
    go(&["paused-answer", id, if right { "yes" } else { "no" }])
}
/// Deletes a conversation kept after its friend was removed (`ChatRow::former`).
pub fn chat_delete(chat: &str) -> R<()> {
    go(&["chat-delete", chat])
}
/// `what`: "start" (0 seconds: goes on), "pause", "reset".
pub fn study_timer(chat: &str, what: &str, seconds: u32) -> R<()> {
    go(&["study-timer", chat, what, &seconds.to_string()])
}
/// A new task (`id` ""), or the whole task as it is to be now; returns its id.
pub fn study_task(chat: &str, id: &str, words: &str, person: &str, done: bool) -> R<String> {
    fn or(s: &str) -> &str {
        if s.is_empty() { "-" } else { s }
    }
    text(&["study-task", chat, or(id), words, or(person), on(done)], "id")
}
pub fn study_task_delete(chat: &str, id: &str) -> R<()> {
    go(&["study-task-delete", chat, id])
}
pub fn forget() -> R<()> {
    ask(&["forget"], LONG).map(drop)
}

/// pkg F2: news from friends, for the screens and the notifications.
pub fn on_live(app: &mut crate::app::App, news: News) -> iced::Task<crate::app::Message> {
    crate::friends::on_live(app, news)
}
