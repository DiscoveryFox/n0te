//! pkg F3 (1.0): friends for the Android app. The types are core's (`n0te_core::friends`), told to
//! uniffi here; the words for every state come from there too. The calls never hold the lock the
//! rest of the sync uses: whatever friends do, notebooks go on.
//!
//! All of it may wait (the disk, sharing also the network): never from the UI thread, except
//! [`SyncEngine::friends_notes`] and the words.

use n0te_core::friends as view;

use crate::R;
use crate::sync::SyncEngine;

pub type FriendsOverview = view::Overview;
pub type FriendsMe = view::Me;
pub type FriendsDevice = view::MyDevice;
pub type FriendsOffDevice = view::OffDevice;
pub type FriendInfo = view::Friend;
pub type FriendRules = view::Rules;
pub type FriendShare = view::Share;
pub type FriendRequest = view::Request;
pub type FriendsChat = view::ChatRow;
pub type FriendsGroup = view::Group;
pub type FriendsMember = view::Member;
pub type FriendsStudy = view::Study;
pub type FriendsTimer = view::StudyTimer;
pub type FriendsTask = view::StudyTask;
pub type FriendsSettings = view::Settings;
pub type FriendsWays = view::Ways;
pub type FriendsRelay = view::RelayRow;
pub type FriendsRemoved = view::Removed;
pub type FriendsPausedDevice = view::PausedDevice;
pub type FriendsTwin = view::Twin;
pub type FriendMessage = view::Message;
pub type FriendPart = view::Part;
pub type FriendInk = view::InkStroke;
pub type FriendFile = view::File;
pub type FriendFileState = view::FileState;
pub type FriendStage = view::Stage;
pub type FriendSent = view::Sent;
pub type FriendSentTo = view::SentTo;
pub type FriendCode = view::Code;
pub type FriendsRound = view::Round;
pub type FriendsNews = view::News;
pub type FriendsWords = view::Words;
pub type FriendSigned = view::Signed;

#[uniffi::remote(Record)]
pub struct FriendsOverview {
    pub ready: bool,
    pub trouble: String,
    pub removed_here: bool,
    pub unclear: Vec<FriendsDevice>,
    pub me: FriendsMe,
    pub friends: Vec<FriendInfo>,
    pub requests: Vec<FriendRequest>,
    pub chats: Vec<FriendsChat>,
    pub groups: Vec<FriendsGroup>,
    pub settings: FriendsSettings,
    pub ways: FriendsWays,
    pub unread: u32,
    pub waiting: u32,
    pub removed: Vec<FriendsRemoved>,
    pub newer_own: bool,
    pub paused: Vec<FriendsPausedDevice>,
    pub twin: Option<FriendsTwin>,
}

#[uniffi::remote(Record)]
pub struct FriendsMe {
    pub person: String,
    pub name: String,
    pub colour: u32,
    pub devices: Vec<FriendsDevice>,
}

#[uniffi::remote(Record)]
pub struct FriendsOffDevice {
    pub id: String,
    pub name: String,
    pub added: u64,
}

#[uniffi::remote(Record)]
pub struct FriendsDevice {
    pub id: String,
    pub name: String,
    pub node: String,
    pub this: bool,
    pub online: bool,
    pub added: u64,
    pub heard: bool,
    pub brings: Vec<String>,
    pub brings_off: Vec<FriendsOffDevice>,
}

#[uniffi::remote(Record)]
pub struct FriendInfo {
    pub person: String,
    pub name: String,
    pub colour: u32,
    pub chat: String,
    pub blocked: bool,
    pub online: bool,
    pub open: String,
    pub place: String,
    pub line: String,
    pub seen: u64,
    pub devices: Vec<String>,
    /// Their devices as n0te's connections know them (the ids of guests and owners), in the
    /// order of `devices`.
    pub nodes: Vec<String>,
    pub rules: FriendRules,
    pub newer: bool,
    pub odd: bool,
    pub in_doubt: bool,
    pub doubts_us: bool,
    pub heard: bool,
    pub shares: Vec<FriendShare>,
}

#[uniffi::remote(Record)]
pub struct FriendRules {
    pub see_online: bool,
    pub see_open: bool,
    pub see_where: bool,
    pub send: bool,
    pub write: bool,
    pub fetch: bool,
    pub quiet: bool,
}

#[uniffi::remote(Record)]
pub struct FriendShare {
    pub invite: String,
    pub notebook: String,
    pub title: String,
    pub write: bool,
    pub taken: bool,
    pub open: bool,
}

#[uniffi::remote(Record)]
pub struct FriendRequest {
    pub person: String,
    pub name: String,
    pub asked: bool,
    pub words: Vec<String>,
    pub confirmed: bool,
    pub confirmed_there: bool,
    pub same_name: bool,
    pub again: bool,
}

#[uniffi::remote(Record)]
pub struct FriendsChat {
    pub chat: String,
    pub title: String,
    pub person: String,
    pub group: bool,
    pub unread: u32,
    pub quiet: bool,
    pub last: Option<FriendMessage>,
    pub typing: Vec<String>,
    pub former: String,
}

#[uniffi::remote(Record)]
pub struct FriendsGroup {
    pub chat: String,
    pub name: String,
    pub founder: String,
    pub members: Vec<FriendsMember>,
    pub out: bool,
    pub invited: String,
    pub study: Option<FriendsStudy>,
}

#[uniffi::remote(Record)]
pub struct FriendsStudy {
    pub timer: FriendsTimer,
    pub tasks: Vec<FriendsTask>,
}

#[uniffi::remote(Record)]
pub struct FriendsTimer {
    pub running: bool,
    pub until: u64,
    pub left: u32,
    pub total: u32,
    pub by: String,
}

#[uniffi::remote(Record)]
pub struct FriendsTask {
    pub id: String,
    pub text: String,
    pub person: String,
    pub name: String,
    pub done: bool,
    pub done_by: String,
}

#[uniffi::remote(Record)]
pub struct FriendsMember {
    pub person: String,
    pub name: String,
    pub colour: u32,
    pub friend: bool,
    pub me: bool,
    pub online: bool,
    pub leaving: bool,
    pub in_doubt: bool,
    pub waiting: bool,
}

#[uniffi::remote(Record)]
pub struct FriendsSettings {
    pub on: bool,
    pub online: bool,
    pub read_marks: bool,
    pub relays: bool,
    pub drive: bool,
    pub carry: bool,
    pub carriers: bool,
    pub relay_list: Vec<String>,
    pub instant: bool,
}

#[uniffi::remote(Record)]
pub struct FriendsWays {
    pub relays: Vec<FriendsRelay>,
    pub drive_linked: bool,
    pub drive_things: u32,
    pub drive_bytes: u64,
    pub drive_rests: u64,
    pub clock_off: i64,
    pub carrying: u32,
    pub carrying_bytes: u64,
}

#[uniffi::remote(Record)]
pub struct FriendsRelay {
    pub name: String,
    pub own: bool,
    pub state: String,
    pub until: u64,
    pub last_ok: u64,
    pub trouble: String,
}

#[uniffi::remote(Record)]
pub struct FriendsRemoved {
    pub id: String,
    pub name: String,
    pub others: Vec<String>,
    pub unpaired: bool,
    pub cloud: bool,
}

#[uniffi::remote(Record)]
pub struct FriendsPausedDevice {
    pub id: String,
    pub name: String,
    pub by: String,
}

#[uniffi::remote(Record)]
pub struct FriendsTwin {
    pub device: String,
    pub device_name: String,
    pub name: String,
    pub friends: u32,
}

#[uniffi::remote(Record)]
pub struct FriendMessage {
    pub id: String,
    pub chat: String,
    pub person: String,
    pub name: String,
    pub mine: bool,
    pub at: u64,
    pub cursor: String,
    pub parts: Vec<FriendPart>,
    pub reply: String,
    pub edited: bool,
    pub deleted: bool,
    pub note: bool,
    pub done: bool,
    pub late: bool,
    pub sent: Option<FriendSent>,
    pub each: Vec<FriendSentTo>,
    pub signs: Vec<FriendSigned>,
    pub answers: u32,
}

/// One sign under a message and who put it there.
#[uniffi::remote(Record)]
pub struct FriendSigned {
    pub sign: String,
    pub names: Vec<String>,
    pub mine: bool,
}

#[uniffi::remote(Enum)]
pub enum FriendPart {
    Text { text: String },
    Ink { strokes: Vec<FriendInk>, w: f32, h: f32 },
    Place { notebook: String, sheet: String, at: Vec<f32>, title: String, label: String, picture: Vec<u8>, here: bool },
    File { file: FriendFile },
    Pen { json: String },
    Bar { json: String },
    Design { json: String },
    Share { link: String, title: String, write: bool, notebook: String, taken: bool },
    Unknown,
}

#[uniffi::remote(Record)]
pub struct FriendInk {
    pub width: f32,
    pub thinning: f32,
    pub colour: u32,
    pub kind: u8,
    pub samples: Vec<u8>,
}

#[uniffi::remote(Record)]
pub struct FriendFile {
    pub hash: String,
    pub name: String,
    pub size: u64,
    pub what: String,
    pub pages: u32,
    pub state: FriendFileState,
    pub done: u64,
    pub path: String,
}

#[uniffi::remote(Enum)]
pub enum FriendFileState {
    Offered,
    Asked,
    Coming,
    Here,
    Gone,
    Failed,
}

#[uniffi::remote(Enum)]
pub enum FriendStage {
    Late,
    Here,
    Going,
    Ready,
    Arrived,
    Read,
}

#[uniffi::remote(Record)]
pub struct FriendSent {
    pub stage: FriendStage,
    pub by: String,
    pub why: String,
}

#[uniffi::remote(Record)]
pub struct FriendSentTo {
    pub person: String,
    pub name: String,
    pub sent: FriendSent,
}

#[uniffi::remote(Record)]
pub struct FriendCode {
    pub person: String,
    pub name: String,
    pub expires: u64,
    pub friend: bool,
    pub pending: bool,
}

#[uniffi::remote(Record)]
pub struct FriendsRound {
    pub news: Vec<FriendsNews>,
    pub waiting: u32,
    pub finished: bool,
    pub again: u64,
}

#[uniffi::remote(Enum)]
pub enum FriendsNews {
    Changed,
    Chat { chat: String },
    Message { chat: String, id: String, person: String, name: String, title: String, text: String, quiet: bool, ask: bool, notebook: String, sheet: String },
    Request { person: String, name: String, same_name: bool, again: bool, new_device: bool },
    Words { person: String, name: String },
    Friend { person: String, name: String },
    Typing { chat: String, person: String, name: String, label: String },
    Nudge { person: String, name: String },
    Invited { chat: String, title: String, person: String, name: String },
    InDoubt { person: String, name: String, group: String },
    DoubtsUs { person: String, name: String },
    File { hash: String, state: FriendFileState, done: u64, total: u64, path: String },
    RemovedHere,
    DevicesUnclear,
    WentWith { name: String, others: Vec<String> },
    Paused { name: String, by: String },
    Damaged,
}

#[uniffi::remote(Record)]
pub struct FriendsWords {
    pub title: String,
    pub text: String,
}

/// Friends: see `n0te_sync::Engine::friends_…` for what each does.
#[uniffi::export]
impl SyncEngine {
    /// Everything but the messages.
    pub fn friends(&self) -> R<FriendsOverview> {
        Ok(self.apart()?.friends())
    }
    pub fn friends_start(&self, name: String, colour: u32) -> R<()> {
        Ok(self.apart()?.friends_start(&name, colour)?)
    }
    /// One of `friends_switches()`.
    pub fn friends_set(&self, id: String, on: bool) -> R<()> {
        Ok(self.apart()?.friends_set(&id, on)?)
    }
    pub fn friends_set_relays(&self, relays: Vec<String>) -> R<()> {
        Ok(self.apart()?.friends_set_relays(&relays)?)
    }
    /// A link to show as a QR code or to send: for one person, good for 7 days.
    pub fn friends_code(&self) -> R<String> {
        Ok(self.apart()?.friends_code()?)
    }
    /// What a scanned or pasted code says; nobody is asked yet.
    pub fn friends_read_code(&self, text: String) -> R<FriendCode> {
        Ok(self.apart()?.friends_read_code(&text)?)
    }
    /// Asks that person; returns who it is.
    pub fn friends_add(&self, text: String) -> R<String> {
        Ok(self.apart()?.friends_add(&text)?)
    }
    pub fn friends_confirm(&self, person: String) -> R<()> {
        Ok(self.apart()?.friends_confirm(&person)?)
    }
    pub fn friends_decline(&self, person: String) -> R<()> {
        Ok(self.apart()?.friends_decline(&person)?)
    }
    /// One of `FriendRules`, by its name ("see_online" …).
    pub fn friends_rule(&self, person: String, rule: String, on: bool) -> R<()> {
        Ok(self.apart()?.friends_rule(&person, &rule, on)?)
    }
    pub fn friends_block(&self, person: String, on: bool) -> R<()> {
        Ok(self.apart()?.friends_block(&person, on)?)
    }
    pub fn friends_remove(&self, person: String, with_chat: bool) -> R<()> {
        Ok(self.apart()?.friends_remove(&person, with_chat)?)
    }
    /// False: they aren't connected, so it went nowhere.
    pub fn friends_nudge(&self, person: String) -> R<bool> {
        Ok(self.apart()?.friends_nudge(&person)?)
    }
    /// The last `limit` messages before `before` (a message's `cursor`; "": the latest), the
    /// oldest first.
    pub fn friends_messages(&self, chat: String, before: String, limit: u32) -> R<Vec<FriendMessage>> {
        Ok(self.apart()?.friends_messages(&chat, &before, limit as usize)?)
    }
    pub fn friends_message(&self, chat: String, message: String) -> R<Option<FriendMessage>> {
        Ok(self.apart()?.friends_message(&chat, &message)?)
    }
    /// Sends a message; returns its id. Files are given by `path`, `name`, `what`, `pages`.
    pub fn friends_send(&self, chat: String, parts: Vec<FriendPart>, reply: String) -> R<String> {
        Ok(self.apart()?.friends_send(&chat, parts, &reply)?)
    }
    /// Sticks a note on a page: the first part is its place.
    pub fn friends_stick(&self, chat: String, parts: Vec<FriendPart>) -> R<String> {
        Ok(self.apart()?.friends_stick(&chat, parts)?)
    }
    pub fn friends_edit(&self, chat: String, message: String, parts: Vec<FriendPart>) -> R<()> {
        Ok(self.apart()?.friends_edit(&chat, &message, parts)?)
    }
    pub fn friends_delete(&self, chat: String, message: String) -> R<()> {
        Ok(self.apart()?.friends_delete(&chat, &message)?)
    }
    pub fn friends_done(&self, chat: String, note: String, done: bool) -> R<()> {
        Ok(self.apart()?.friends_done(&chat, &note, done)?)
    }
    /// The messages that answer one, oldest first.
    pub fn friends_answers(&self, chat: String, message: String) -> R<Vec<FriendMessage>> {
        Ok(self.apart()?.friends_answers(&chat, &message)?)
    }
    /// Puts a sign under someone else's message in place of the own one ("": takes it back).
    pub fn friends_react(&self, chat: String, message: String, sign: String) -> R<()> {
        Ok(self.apart()?.friends_react(&chat, &message, &sign)?)
    }
    /// The notes on a page. Quick; empty while friends are still being opened (then
    /// `FriendsNews.Changed` comes).
    pub fn friends_notes(&self, notebook: String, sheet: String) -> Vec<FriendMessage> {
        self.apart().map(|e| e.friends_notes(&notebook, &sheet)).unwrap_or_default()
    }
    /// The conversation is on the screen.
    pub fn friends_read(&self, chat: String) -> R<()> {
        Ok(self.apart()?.friends_read(&chat)?)
    }
    /// Every three seconds or so while somebody writes.
    pub fn friends_typing(&self, chat: String, label: String) -> R<()> {
        Ok(self.apart()?.friends_typing(&chat, &label)?)
    }
    pub fn friends_fetch(&self, chat: String, message: String, hash: String) -> R<()> {
        Ok(self.apart()?.friends_fetch(&chat, &message, &hash)?)
    }
    pub fn friends_group(&self, name: String, people: Vec<String>) -> R<String> {
        Ok(self.apart()?.friends_group(&name, &people)?)
    }
    pub fn friends_group_add(&self, chat: String, person: String) -> R<()> {
        Ok(self.apart()?.friends_group_add(&chat, &person)?)
    }
    pub fn friends_group_remove(&self, chat: String, person: String) -> R<()> {
        Ok(self.apart()?.friends_group_remove(&chat, &person)?)
    }
    pub fn friends_group_rename(&self, chat: String, name: String) -> R<()> {
        Ok(self.apart()?.friends_group_rename(&chat, &name)?)
    }
    /// Mutes a conversation on this device only (`FriendsChatRow.quiet`).
    pub fn friends_chat_quiet(&self, chat: String, on: bool) -> R<()> {
        Ok(self.apart()?.friends_chat_quiet(&chat, on)?)
    }
    /// Yes to an invitation (`FriendsGroup.invited`); no is `friends_group_leave`.
    pub fn friends_group_accept(&self, chat: String) -> R<()> {
        Ok(self.apart()?.friends_group_accept(&chat)?)
    }
    /// Leaves the group; its conversation goes from all own devices.
    pub fn friends_group_delete(&self, chat: String) -> R<()> {
        Ok(self.apart()?.friends_group_delete(&chat)?)
    }
    pub fn friends_group_leave(&self, chat: String) -> R<()> {
        Ok(self.apart()?.friends_group_leave(&chat)?)
    }
    /// Shares a notebook in a conversation; returns the message.
    pub fn friends_share(&self, chat: String, notebook: String, write: bool, text: String) -> R<String> {
        Ok(self.apart()?.friends_share(&chat, &notebook, write, &text)?)
    }
    pub fn friends_unshare(&self, invite: String) -> R<()> {
        Ok(self.apart()?.friends_unshare(&invite)?)
    }
    /// `FriendsOverview.twin`: take that device's friends.
    pub fn friends_use_other(&self, device: String) -> R<()> {
        Ok(self.apart()?.friends_use_other(&device)?)
    }
    /// `FriendsDevice.id`. `keep`: those of its `brings` the user still has; the others go too.
    pub fn friends_remove_device(&self, device: String, keep: Vec<String>, gone: Vec<String>) -> R<()> {
        Ok(self.apart()?.friends_remove_device(&device, &keep, &gone)?)
    }
    /// Which of `FriendsOverview.unclear` belong to the user (this device always does). The
    /// others go, for good.
    pub fn friends_settle_devices(&self, mine: Vec<String>, others: Vec<String>) -> R<()> {
        Ok(self.apart()?.friends_settle_devices(&mine, &others)?)
    }
    /// Deletes a conversation kept after its friend was removed (`FriendsChat.former`).
    pub fn friends_chat_delete(&self, chat: String) -> R<()> {
        Ok(self.apart()?.friends_chat_delete(&chat)?)
    }
    /// "start" with seconds: a new timer for the group; with 0: goes on. "pause", "reset".
    pub fn friends_study_timer(&self, chat: String, what: String, seconds: u32) -> R<()> {
        Ok(self.apart()?.friends_study_timer(&chat, &what, seconds)?)
    }
    /// A new task (`id` ""), or the whole task as it is to be now. Returns its id.
    pub fn friends_study_task(&self, chat: String, id: String, text: String, person: String, done: bool) -> R<String> {
        Ok(self.apart()?.friends_study_task(&chat, &id, &text, &person, done)?)
    }
    pub fn friends_study_task_delete(&self, chat: String, id: String) -> R<()> {
        Ok(self.apart()?.friends_study_task_delete(&chat, &id)?)
    }
    /// Puts this device's profile aside.
    pub fn friends_forget(&self) -> R<()> {
        Ok(self.apart()?.friends_forget()?)
    }
    /// "{name} wurde entfernt. Stimmt das?" (`FriendsOverview.paused`). Yes ends the pairing. No:
    /// ask which are theirs, of `me.devices` and all of `paused`, and give the whole list to
    /// `friendsSettleDevices`; only without a profile here (`ready` false) no is said by this.
    pub fn friends_paused_answer(&self, device: String, right: bool) -> R<()> {
        Ok(self.apart()?.friends_paused_answer(&device, right)?)
    }
    /// The notice in `FriendsOverview.removed` was read.
    pub fn friends_removed_read(&self, device: String) -> R<()> {
        Ok(self.apart()?.friends_removed_read(&device)?)
    }
    /// n0te is in front, or not.
    pub fn friends_awake(&self, on: bool) -> R<()> {
        self.apart()?.friends_awake(on);
        Ok(())
    }
    pub fn friends_network(&self, online: bool, metered: bool) -> R<()> {
        self.apart()?.friends_network(online, metered);
        Ok(())
    }
    /// After how many seconds to wake up for friends (0: not at all).
    pub fn friends_wants_waking(&self) -> R<u64> {
        Ok(self.apart()?.friends_wants_waking())
    }
    /// Asks everywhere once; blocks for `seconds` at most.
    pub fn friends_round(&self, seconds: u32) -> R<FriendsRound> {
        Ok(self.apart()?.friends_round(std::time::Duration::from_secs(seconds.clamp(1, 600) as u64)))
    }
}

/// A look for messages while no `SyncEngine` runs (the system woke the app): blocks for `seconds`
/// at most. Costs nothing for who doesn't use friends.
#[uniffi::export]
pub fn friends_alone(library_root: String, seconds: u32) -> FriendsRound {
    n0te_sync::friends_alone(library_root.as_ref(), &n0te_sync::FriendsOptions::default(), std::time::Duration::from_secs(seconds.clamp(1, 600) as u64))
}

/// Whether this n0te has friends at all (core `friends::enabled`, the one switch). False: the app
/// shows nothing of them and starts nothing for them.
#[uniffi::export]
pub fn friends_enabled() -> bool {
    view::enabled()
}
/// The switches of the friends page, in their order.
#[uniffi::export]
pub fn friends_switches() -> Vec<String> {
    view::SWITCHES.iter().map(|s| s.to_string()).collect()
}
/// What a switch is called and what it really does.
#[uniffi::export]
pub fn friends_switch_words(id: String) -> FriendsWords {
    view::switch(&id, false).unwrap_or(view::Words { title: id, text: String::new() })
}
/// The same for one friend's switches (`FriendRules`).
#[uniffi::export]
pub fn friends_rule_words(id: String) -> FriendsWords {
    view::rule(&id, false).unwrap_or(view::Words { title: id, text: String::new() })
}
/// A sign there is: what is sent, its words, its glyph's name (`THUMB_UP`).
#[derive(uniffi::Record)]
pub struct FriendSign {
    pub id: String,
    pub word: String,
    pub glyph: String,
}
#[uniffi::export]
pub fn friends_signs() -> Vec<FriendSign> {
    view::SIGNS.iter().map(|s| FriendSign { id: s.0.into(), word: s.1.into(), glyph: s.3.name() }).collect()
}
/// Where an own message is. `name`: the friend's, or "alle".
#[uniffi::export]
pub fn friends_sent_words(sent: FriendSent, name: String) -> FriendsWords {
    view::sent(&sent, &name, false)
}
#[uniffi::export]
pub fn friends_file_words(state: FriendFileState, name: String) -> FriendsWords {
    view::file(state, &name, false)
}
#[uniffi::export]
pub fn friends_trouble_words(id: String) -> FriendsWords {
    view::trouble(&id, false)
}
#[uniffi::export]
pub fn friends_removed_words(removed: FriendsRemoved) -> FriendsWords {
    view::removed(&removed, false)
}
#[uniffi::export]
pub fn friends_paused_words(name: String, by: String) -> FriendsWords {
    view::paused(&name, &by, false)
}
/// Unclear devices: "odd", "in_doubt", "doubts_us", "group", "heard", "unheard", "removed_here", "own",
/// "brought".
/// `founder`: who leads the group, for "group".
#[uniffi::export]
pub fn friends_went_with_words(name: String, others: Vec<String>) -> FriendsWords {
    view::went_with(&name, &others, false)
}
#[uniffi::export]
pub fn friends_doubt_words(id: String, name: String, founder: String) -> FriendsWords {
    view::doubt(&id, &name, &founder, false).unwrap_or(view::Words { title: id, text: String::new() })
}
/// One line of a message, for lists.
#[uniffi::export]
pub fn friends_line(message: FriendMessage) -> String {
    message.line(false)
}
