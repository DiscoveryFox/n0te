//! Friends as the screens show them: what the engine hands out (as JSON over the service, as
//! records through the bindings) and the words for every state, the same on every platform.
//!
//! The engine keeps the friends (n0te-sync `Engine::friends_…`); nothing here knows how. Ids are
//! hex texts. Times are unix milliseconds by this device's clock, except [`Message::at`], which is
//! the sender's.

use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

/// THE switch for friends in this version of n0te, on every platform. `false`: nothing of friends
/// shows (no way in, no page, no card, no button in the bars or steps, nothing in the share
/// menus), nothing connects, nothing wakes up, codes and links aren't taken. What lies on the
/// disk stays as it is, for a version with friends. Everything asks [`enabled`], never this.
const SHIPPED: bool = true;

static KEPT_OFF: AtomicBool = AtomicBool::new(false);

/// Whether this n0te has friends at all (not whether somebody uses them: [`Overview::ready`]).
pub fn enabled() -> bool {
    SHIPPED && !KEPT_OFF.load(Ordering::Relaxed)
}

/// For tests of a version without friends: as if the switch were off, for this process.
#[doc(hidden)]
pub fn keep_off(off: bool) {
    KEPT_OFF.store(off, Ordering::Relaxed);
}

/// Bytes as base64 in JSON.
mod b64 {
    use crate::webshare::{base64, unbase64};
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(b: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&base64(b))
    }
    pub fn deserialize<'d, D: Deserializer<'d>>(d: D) -> Result<Vec<u8>, D::Error> {
        unbase64(&String::deserialize(d)?).ok_or_else(|| serde::de::Error::custom("not base64"))
    }
}

/// Everything about friends except the messages themselves.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Overview {
    /// There is a friends profile on this device. False: nobody ever used friends here; only the
    /// way in is to be shown.
    pub ready: bool,
    /// Why friends don't work here right now ("" = they do): see [`trouble`].
    pub trouble: String,
    /// Another own device took this one off the profile.
    pub removed_here: bool,
    /// The own devices disagree which of them are this person's (or this one was taken off): all
    /// those it is about, to ask "Welche davon gehören dir?". Empty: all is well.
    pub unclear: Vec<MyDevice>,
    pub me: Me,
    pub friends: Vec<Friend>,
    /// People who are becoming friends.
    pub requests: Vec<Request>,
    /// Conversations, the latest first.
    pub chats: Vec<ChatRow>,
    pub groups: Vec<Group>,
    pub settings: Settings,
    pub ways: Ways,
    /// Unread messages in all conversations that aren't muted.
    pub unread: u32,
    /// Own messages that haven't reached everybody yet.
    pub waiting: u32,
    /// Own devices that were taken off and the user hasn't confirmed reading of yet ([`removed`]).
    pub removed: Vec<Removed>,
    /// Another own device has a newer n0te, and something of it can't be read here before this one is
    /// updated ([`trouble`]: "newer_own").
    pub newer_own: bool,
    /// Own devices another one took off: a question each ([`paused`]).
    pub paused: Vec<PausedDevice>,
    /// An own device has another friends profile: the user has to choose one.
    pub twin: Option<Twin>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Me {
    pub person: String,
    pub name: String,
    /// The round picture's colour (0xAARRGGBB).
    pub colour: u32,
    pub devices: Vec<MyDevice>,
}

/// One of the person's own devices on the friends profile.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MyDevice {
    pub id: String,
    pub name: String,
    /// The device id sync knows it by.
    pub node: String,
    pub this: bool,
    pub online: bool,
    pub added: u64,
    /// It has shown that it knows the list of devices as it is here.
    pub heard: bool,
    /// The devices (`id`) that came by way of this one: they go along when it is taken off, unless
    /// the user says that they still have them.
    pub brings: Vec<String>,
    /// Those of `brings` that are off already, only because this one had said so: they aren't among
    /// the person's devices. To be shown apart and never ticked beforehand, one of them may be
    /// another lost one ([`doubt`]: "brought_off").
    pub brings_off: Vec<OffDevice>,
}

/// An own device that was taken off the profile.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OffDevice {
    pub id: String,
    pub name: String,
    pub added: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Friend {
    pub person: String,
    pub name: String,
    pub colour: u32,
    /// The conversation with them.
    pub chat: String,
    pub blocked: bool,
    /// They are there now and show it.
    pub online: bool,
    /// The notebook open there and the place in it, if they show that ("" otherwise).
    pub open: String,
    pub place: String,
    /// How this device is connected to one of theirs: "wifi" (same network), "direct", "relay"
    /// (through iroh's relay), "" (not at all: things go over the mailboxes).
    pub line: String,
    /// The last sign of life seen here (0: none yet).
    pub seen: u64,
    pub devices: Vec<String>,
    /// Their devices as n0te's connections know them (the ids of guests and owners), in the
    /// order of `devices`.
    pub nodes: Vec<String>,
    pub rules: Rules,
    /// Their n0te is newer: some of it can't be shown until this one is updated.
    pub newer: bool,
    /// A device list came that wasn't signed by a device known here; it was refused. Comparing
    /// the words again settles it ([`doubt`]).
    pub odd: bool,
    /// Two lists of their devices contradict each other: nothing goes to them and nothing comes
    /// until the words are compared again.
    pub in_doubt: bool,
    /// They don't know which of our devices to believe: compare the words again.
    pub doubts_us: bool,
    /// They know our devices as they are now. False after a device was taken off: until they
    /// heard of it they still write to that one too.
    pub heard: bool,
    /// Notebooks shared with them from this device.
    pub shares: Vec<Share>,
}

/// What a friend may do and see.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rules {
    pub see_online: bool,
    pub see_open: bool,
    pub see_where: bool,
    /// Send things (files, pens, notebooks) without being asked first.
    pub send: bool,
    /// Write in the notebooks shared with them.
    pub write: bool,
    /// Bring me to where they are.
    pub fetch: bool,
    /// No sound for their messages.
    pub quiet: bool,
}

impl Default for Rules {
    fn default() -> Self {
        Rules { see_online: true, see_open: true, see_where: false, send: true, write: true, fetch: false, quiet: false }
    }
}

/// A notebook shared with one friend from this device.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Share {
    pub invite: String,
    pub notebook: String,
    pub title: String,
    pub write: bool,
    /// They took it.
    pub taken: bool,
    /// They have it open now.
    pub open: bool,
}

/// Someone who is becoming a friend. Before both confirmed, only the name is to be shown.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Request {
    pub person: String,
    pub name: String,
    /// This side scanned their code (else they asked).
    pub asked: bool,
    /// The four words both see; empty until the other side answered.
    pub words: Vec<String>,
    pub confirmed: bool,
    pub confirmed_there: bool,
    /// A friend already has this name: say that this may be someone else.
    pub same_name: bool,
    /// It is a friend already, by their key: comparing again settles which devices are theirs.
    pub again: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatRow {
    pub chat: String,
    pub title: String,
    /// The friend, "" for a group.
    pub person: String,
    pub group: bool,
    pub unread: u32,
    /// No sound.
    pub quiet: bool,
    pub last: Option<Message>,
    /// Who is writing there right now.
    pub typing: Vec<String>,
    /// A conversation that was kept after its friend was removed: who that was ("" otherwise).
    /// It can only be read, or deleted.
    pub former: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Group {
    pub chat: String,
    pub name: String,
    pub founder: String,
    pub members: Vec<Member>,
    /// Not a member any more: only to be read.
    pub out: bool,
    /// An invitation, not accepted yet: the name of the friend who invites ("" otherwise). Nothing
    /// is heard of the group until then.
    pub invited: String,
    /// The study room. None while it is only an invitation, and when out of the group.
    pub study: Option<Study>,
}

/// What a group shares while it studies: one timer and a short list of tasks.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Study {
    pub timer: StudyTimer,
    pub tasks: Vec<StudyTask>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StudyTimer {
    pub running: bool,
    /// While it runs: when it ends, by this device's clock (unix ms). Else 0.
    pub until: u64,
    /// Seconds left, when this was asked for. 0 with a `total`: it is over.
    pub left: u32,
    /// How long it was set to, in seconds. 0: there is no timer.
    pub total: u32,
    /// The name of who started it.
    pub by: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StudyTask {
    pub id: String,
    pub text: String,
    /// Who does it ("": nobody yet), and their name.
    pub person: String,
    pub name: String,
    pub done: bool,
    /// The name of who ticked it off.
    pub done_by: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Member {
    pub person: String,
    pub name: String,
    pub colour: u32,
    pub friend: bool,
    pub me: bool,
    pub online: bool,
    /// They said goodbye, but the founder's n0te doesn't know yet: they may still read along.
    pub leaving: bool,
    /// It is unclear which devices are theirs; the founder has to compare words with them.
    pub in_doubt: bool,
    /// Invited, and nothing was heard yet that says they accepted.
    pub waiting: bool,
}

/// The person's choices. They count on all own devices, except `instant`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub on: bool,
    pub online: bool,
    pub read_marks: bool,
    pub relays: bool,
    pub drive: bool,
    /// Carry sealed parcels for friends.
    pub carry: bool,
    /// Give own parcels to mutual friends.
    pub carriers: bool,
    /// Own relays; empty: n0te's choice.
    pub relay_list: Vec<String>,
    /// "Sofort" (Android, this device only): a connection stays open in the background.
    pub instant: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { on: true, online: true, read_marks: true, relays: true, drive: true, carry: true, carriers: true, relay_list: vec![], instant: false }
    }
}

/// How things get to friends right now.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ways {
    pub relays: Vec<RelayRow>,
    /// A Google Drive is linked to n0te's cloud.
    pub drive_linked: bool,
    /// Things of ours lying in it now.
    pub drive_things: u32,
    pub drive_bytes: u64,
    /// The account is full or doesn't allow links: not tried before then (0: all is well).
    pub drive_rests: u64,
    /// This device's clock is off by so many seconds (else 0): things may come late.
    pub clock_off: i64,
    /// What this device carries for friends.
    pub carrying: u32,
    pub carrying_bytes: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RelayRow {
    pub name: String,
    pub own: bool,
    /// "unknown" (not used so far), "good", "line" (on the line now), "rests" (left alone until
    /// `until`), "reads" (refuses or forgets what it is given).
    pub state: String,
    pub until: u64,
    pub last_ok: u64,
    pub trouble: String,
}

/// An own device that sync rests with: another own one took it off ([`paused`]). Until the user has
/// answered nothing goes there and nothing comes from there; nothing is lost either.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PausedDevice {
    pub id: String,
    pub name: String,
    /// Which one took it off; "" if that isn't known.
    pub by: String,
}

/// An own device that was taken off here, for a notice that stays until it was read ([`removed`]).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Removed {
    pub id: String,
    pub name: String,
    /// Who went with it without being asked about.
    pub others: Vec<String>,
    /// Its pairing ended too.
    pub unpaired: bool,
    /// The cloud is linked: its login there still counts.
    pub cloud: bool,
}

/// Another profile on an own device.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Twin {
    /// The device's node id and name.
    pub device: String,
    pub device_name: String,
    pub name: String,
    pub friends: u32,
}

/// A message or a note as shown.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Message {
    pub id: String,
    pub chat: String,
    pub person: String,
    pub name: String,
    pub mine: bool,
    /// The sender's clock; it may be wrong. The order of the list is right anyway.
    pub at: u64,
    /// For asking for the ones before it.
    pub cursor: String,
    pub parts: Vec<Part>,
    /// The message it answers.
    pub reply: String,
    pub edited: bool,
    pub deleted: bool,
    /// A note on a page (its first part says where).
    pub note: bool,
    pub done: bool,
    /// It came after later ones had been read already.
    pub late: bool,
    /// Where an own message is, for all together (the one furthest behind) and for each.
    pub sent: Option<Sent>,
    pub each: Vec<SentTo>,
    /// The short signs under it ([`SIGNS`]), the first one put there first.
    pub signs: Vec<Signed>,
    /// How many messages answer it.
    pub answers: u32,
}

/// One sign under a message and who put it there.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Signed {
    pub sign: String,
    pub names: Vec<String>,
    /// One of them is this side's.
    pub mine: bool,
}

/// The signs there are: what is sent, its words and its glyph. What a later n0te may add isn't
/// shown by this one.
pub const SIGNS: [(&str, &str, &str, crate::glyphs::Glyph); 5] = [
    ("up", "Gut", "Good", crate::glyphs::Glyph::ThumbUp),
    ("heart", "Danke", "Thanks", crate::glyphs::Glyph::Heart),
    ("check", "Verstanden", "Got it", crate::glyphs::Glyph::Check),
    ("question", "Verstehe ich nicht", "I don't get it", crate::glyphs::Glyph::Question),
    ("smile", "Lustig", "Funny", crate::glyphs::Glyph::Smile),
];

/// Who put which sign, gathered by sign.
pub fn signed(each: impl IntoIterator<Item = (String, String, bool)>) -> Vec<Signed> {
    let mut out: Vec<Signed> = Vec::new();
    for (sign, name, mine) in each {
        if !SIGNS.iter().any(|s| s.0 == sign) {
            continue;
        }
        let i = out.iter().position(|s| s.sign == sign).unwrap_or_else(|| {
            out.push(Signed { sign, ..Signed::default() });
            out.len() - 1
        });
        out[i].names.push(name);
        out[i].mine |= mine;
    }
    out
}

/// What a message holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Part {
    Text { text: String },
    /// Handwriting: strokes in points from the top left of a box `w` × `h`.
    Ink { strokes: Vec<InkStroke>, w: f32, h: f32 },
    /// A place in a notebook: `at` is empty or x, y on the sheet. `here`: this device has the page
    /// (else show the picture).
    Place { notebook: String, sheet: String, at: Vec<f32>, title: String, label: String, #[serde(with = "b64")] picture: Vec<u8>, here: bool },
    File { file: File },
    /// A pen, a bar, a design, as core's own JSON.
    Pen { json: String },
    Bar { json: String },
    Design { json: String },
    /// A shared notebook. `taken`: this device is in it already.
    Share { link: String, title: String, write: bool, notebook: String, taken: bool },
    /// From a newer n0te.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InkStroke {
    pub width: f32,
    pub thinning: f32,
    /// 0xAARRGGBB.
    pub colour: u32,
    pub kind: u8,
    /// Packed LE f32: x, y, pressure, t_ms.
    #[serde(with = "b64")]
    pub samples: Vec<u8>,
}

/// A file in a message: it comes when it is tapped.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct File {
    pub hash: String,
    pub name: String,
    pub size: u64,
    /// "file", "pdf", "sheets" (pages as a n0te bundle), "notebook", "picture".
    pub what: String,
    pub pages: u32,
    pub state: FileState,
    /// Bytes so far while it is coming.
    pub done: u64,
    /// Where it lies here ("" until it is here).
    pub path: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileState {
    /// Tap to fetch it.
    #[default]
    Offered,
    /// Asked for; it comes when the other side can send it.
    Asked,
    Coming,
    Here,
    /// The other side doesn't have it any more.
    Gone,
    /// It didn't work; tapping tries again.
    Failed,
}

/// The honest states of an own message.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// Nothing is under way any more (after 30 days): it comes over when both are there at the
    /// same time.
    Late,
    /// Still on this device, and there is no way right now ([`Sent::why`]).
    #[default]
    Here,
    /// Still on this device, being given to a relay, a device or Drive.
    Going,
    /// It lies ready with someone ([`Sent::by`]); the friend's device hasn't fetched it.
    Ready,
    Arrived,
    Read,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sent {
    pub stage: Stage,
    /// For [`Stage::Ready`]: "relay", "drive", "own" (another device of mine), "friend" (someone
    /// both know).
    pub by: String,
    /// For [`Stage::Here`]: "off" (friends are switched off), "offline", "relays" (none of them
    /// answers), "direct" (relays and Drive are off: only when both are there).
    pub why: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SentTo {
    pub person: String,
    pub name: String,
    pub sent: Sent,
}

/// What a code says before anybody is asked.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Code {
    pub person: String,
    pub name: String,
    /// Unix ms.
    pub expires: u64,
    /// Already a friend, or already on the way to being one.
    pub friend: bool,
    pub pending: bool,
}

/// What looking for messages in the background brought.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Round {
    /// What to notify about ([`News::Message`], [`News::Request`] …).
    pub news: Vec<News>,
    /// Own messages still waiting here.
    pub waiting: u32,
    /// Everything was asked and sent (else the time was up).
    pub finished: bool,
    /// Look again after so many seconds; 0: there is nobody to look for.
    pub again: u64,
}

/// News for the screens while they are open, and for notifications.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "what", rename_all = "snake_case")]
pub enum News {
    /// Something in the [`Overview`] changed: ask for it again.
    Changed,
    /// Something in this conversation changed: its messages again.
    Chat { chat: String },
    /// A message came. `ask`: it brings things and this friend may only send them after being
    /// asked.
    Message { chat: String, id: String, person: String, name: String, title: String, text: String, quiet: bool, ask: bool, notebook: String, sheet: String },
    /// Someone scanned a code of ours.
    /// `again`: a friend who wants to compare the words once more; `new_device`: from a device that
    /// isn't known here.
    Request { person: String, name: String, same_name: bool, again: bool, new_device: bool },
    /// The words are there to compare.
    Words { person: String, name: String },
    /// Both confirmed.
    Friend { person: String, name: String },
    Typing { chat: String, person: String, name: String, label: String },
    Nudge { person: String, name: String },
    /// A friend invites to a group (`title`).
    Invited { chat: String, title: String, person: String, name: String },
    /// It is unclear which devices are really theirs ([`doubt`]). `group`: only a member of that
    /// group, no friend.
    InDoubt { person: String, name: String, group: String },
    /// They don't know which of our devices to believe.
    DoubtsUs { person: String, name: String },
    /// How far a file is ([`File::state`]).
    File { hash: String, state: FileState, done: u64, total: u64, path: String },
    /// This device was taken off the profile on another own device.
    RemovedHere,
    /// The own devices disagree which of them are this person's ([`Overview::unclear`]).
    DevicesUnclear,
    /// An own device was unpaired, and `others` went off the profile with it: it had let them in,
    /// and this device isn't paired with them ([`went_with`]).
    WentWith { name: String, others: Vec<String> },
    /// Another own device took this one off, and sync rests with it ([`Overview::paused`]).
    Paused { name: String, by: String },
    /// Something on the disk was damaged and set aside; the rest goes on.
    Damaged,
}

/// The question about a [`PausedDevice`].
pub fn paused(name: &str, by: &str, english: bool) -> Words {
    let mut w = if by.is_empty() {
        words(
            english,
            ("{} wurde entfernt. Stimmt das?", "Es ist von der Liste deiner Geräte. Bis du antwortest, ruht der Abgleich mit {}. Es geht nichts verloren."),
            ("{} was removed. Is that right?", "It is off the list of your devices. Until you answer, syncing with {} is paused. Nothing gets lost."),
        )
    } else {
        words(
            english,
            ("{} wurde von {by} entfernt. Stimmt das?", "Bis du antwortest, ruht der Abgleich mit {}. Es geht nichts verloren. Hast du {by} verloren, sag nein."),
            ("{by} removed {}. Is that right?", "Until you answer, syncing with {} is paused. Nothing gets lost. If you have lost {by}, say no."),
        )
    };
    for t in [&mut w.title, &mut w.text] {
        *t = t.replace("{by}", by).replace("{}", name);
    }
    w
}

/// The notice about a [`Removed`] device.
pub fn removed(r: &Removed, english: bool) -> Words {
    let w = |de: &'static str, en: &'static str| if english { en } else { de };
    let mut t = vec![if r.unpaired {
        w("Es gehört nicht mehr zu deinen Geräten und gleicht nichts mehr mit diesem hier ab.", "It is no longer one of your devices and doesn't sync with this one any more.").to_string()
    } else {
        w("Es gehört nicht mehr zu deinen Geräten. Steht es noch in der Geräteliste, entferne es auch dort.", "It is no longer one of your devices. If it is still in the list of devices, remove it there too.").to_string()
    }];
    if !r.others.is_empty() {
        t.push(w("Mit entfernt, weil sie darüber dazukamen: {}. Hast du eins davon noch, kopple es neu.", "Removed with it, because they were added by way of it: {}. If you still have one of them, pair it again.").replace("{}", &r.others.join(", ")));
    }
    if r.cloud {
        t.push(
            w(
                "Was n0te nicht kann: Seine Anmeldung bei deiner Cloud gilt weiter. Beende sie im Konto bei Google oder Microsoft. Nutzt du einen Wiederherstellungscode, schalte den Schutz danach aus und wieder ein: Dann gilt ein neuer.",
                "What n0te can't do: its login to your cloud still counts. End it in your account at Google or Microsoft. If you use a recovery code, then switch the protection off and on again: a new one counts from then on.",
            )
            .to_string(),
        );
    }
    Words { title: w("{} ist entfernt", "{} is removed").replace("{}", &r.name), text: t.join(" ") }
}

/// The words for [`News::WentWith`].
pub fn went_with(name: &str, others: &[String], english: bool) -> Words {
    let mut w = words(
        english,
        ("Mit {} entfernt", "Diese Geräte kamen über {} dazu und gelten nicht mehr als deine: {others}. Hast du eins davon noch, kopple es neu."),
        ("Removed with {}", "These devices were added by way of {} and no longer count as yours: {others}. If you still have one of them, pair it again."),
    );
    for t in [&mut w.title, &mut w.text] {
        *t = t.replace("{others}", &others.join(", ")).replace("{}", name);
    }
    w
}

/// How many characters a notification shows.
const SHORT: usize = 140;

impl Message {
    /// One line of it, for lists and notifications.
    pub fn line(&self, english: bool) -> String {
        line(&self.parts, self.deleted, english)
    }
}

/// The first words of a message, or what it brings.
pub fn line(parts: &[Part], deleted: bool, english: bool) -> String {
    let w = |de: &str, en: &str| if english { en.to_string() } else { de.to_string() };
    if deleted {
        return w("Gelöscht", "Deleted");
    }
    for p in parts {
        if let Part::Text { text } = p {
            let t = text.split_whitespace().collect::<Vec<_>>().join(" ");
            if !t.is_empty() {
                return match t.char_indices().nth(SHORT) {
                    Some((i, _)) => format!("{}…", t[..i].trim_end()),
                    None => t,
                };
            }
        }
    }
    let rank = |p: &Part| match p {
        Part::Ink { .. } => 1,
        Part::Place { .. } => 2,
        Part::Unknown => 3,
        _ => 0,
    };
    let Some(p) = parts.iter().min_by_key(|p| rank(p)) else { return String::new() };
    let named = |de: &str, en: &str, name: &str| if name.is_empty() { w(de, en) } else { format!("{}: {name}", w(de, en)) };
    match p {
        Part::Text { .. } => String::new(),
        Part::Ink { .. } => w("Handschrift", "Handwriting"),
        Part::Place { title, label, .. } => match (title.is_empty(), label.is_empty()) {
            (false, false) => format!("{title}, {label}"),
            (false, true) => title.clone(),
            _ => label.clone(),
        },
        Part::File { file } => match file.what.as_str() {
            "picture" => named("Bild", "Picture", &file.name),
            "notebook" => named("Notizbuch", "Notebook", &file.name),
            "sheets" => named("Seiten", "Pages", &file.name),
            "pdf" => named("PDF", "PDF", &file.name),
            _ => named("Datei", "File", &file.name),
        },
        Part::Pen { .. } => w("Ein Stift", "A pen"),
        Part::Bar { .. } => w("Eine Leiste", "A toolbar"),
        Part::Design { .. } => w("Ein Design", "A design"),
        Part::Share { title, .. } => named("Notizbuch geteilt", "Notebook shared", title),
        Part::Unknown => w("Dafür braucht n0te ein Update", "n0te needs an update for this"),
    }
}

/// A short name for a state and one sentence that says what it means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Words {
    pub title: String,
    pub text: String,
}

fn words(english: bool, de: (&str, &str), en: (&str, &str)) -> Words {
    let (title, text) = if english { en } else { de };
    Words { title: title.into(), text: text.into() }
}

/// The words for where an own message is. `name`: the friend's, or "alle" for a group.
pub fn sent(s: &Sent, name: &str, english: bool) -> Words {
    let mut w = match s.stage {
        Stage::Here => match s.why.as_str() {
            "off" => words(english, ("Wartet hier", "Freunde sind ausgeschaltet."), ("Waiting here", "Friends are switched off.")),
            "offline" => words(english, ("Wartet hier", "Kein Netz. Geht los, sobald dieses Gerät wieder online ist."), ("Waiting here", "No network. It goes out as soon as this device is online again.")),
            "relays" => words(
                english,
                ("Wartet hier", "Gerade ist keines der Relays erreichbar. n0te versucht es weiter."),
                ("Waiting here", "None of the relays can be reached right now. n0te keeps trying."),
            ),
            "direct" => words(
                english,
                ("Wartet hier", "Relays und Drive sind aus. Geht hin, wenn {} zur gleichen Zeit online ist."),
                ("Waiting here", "Relays and Drive are off. It goes out when {} is online at the same time."),
            ),
            _ => words(english, ("Wartet hier", "Noch auf diesem Gerät."), ("Waiting here", "Still on this device.")),
        },
        Stage::Going => words(english, ("Unterwegs", "n0te gibt es gerade weiter."), ("On its way", "n0te is passing it on right now.")),
        Stage::Ready => match s.by.as_str() {
            "drive" => words(english, ("Liegt bereit", "Verschlüsselt in deinem Google Drive, bis {} es abholt."), ("Ready", "Encrypted in your Google Drive until {} fetches it.")),
            "own" => words(english, ("Liegt bereit", "Auf einem anderen Gerät von dir, das es weitergibt."), ("Ready", "On another device of yours, which passes it on.")),
            "friend" => words(
                english,
                ("Liegt bereit", "Verschlüsselt bei einem gemeinsamen Freund, der es {} gibt, wenn sie sich treffen."),
                ("Ready", "Encrypted with a mutual friend who hands it to {} when they meet."),
            ),
            _ => words(english, ("Liegt bereit", "Verschlüsselt bei mindestens einem Relay, bis {} online ist."), ("Ready", "Encrypted at one relay at least until {} is online.")),
        },
        Stage::Arrived => words(english, ("Angekommen", "Auf einem Gerät von {}."), ("Arrived", "On a device of {}'s.")),
        Stage::Read => words(english, ("Gelesen", "{} hat es gesehen."), ("Read", "{} has seen it.")),
        Stage::Late => words(
            english,
            ("Beim nächsten Treffen", "30 Tage lang nicht abgeholt. Kommt an, sobald ihr beide gleichzeitig online seid."),
            ("When you next meet", "Not fetched for 30 days. It arrives as soon as you are both online at the same time."),
        ),
    };
    w.text = w.text.replace("{}", name);
    w
}

/// The words for where a file is. `name`: whoever sent it.
pub fn file(state: FileState, name: &str, english: bool) -> Words {
    let mut w = match state {
        FileState::Offered => words(english, ("Tippen zum Holen", "Die Datei liegt noch bei {}."), ("Tap to fetch", "The file is still with {}.")),
        FileState::Asked => words(
            english,
            ("Angefragt", "Kommt, sobald ein Gerät von {} mit der Datei online ist."),
            ("Asked for", "It comes as soon as a device of {}'s that has the file is online."),
        ),
        FileState::Coming => words(english, ("Kommt gerade", ""), ("Coming", "")),
        FileState::Here => words(english, ("Hier", ""), ("Here", "")),
        FileState::Gone => words(english, ("Nicht mehr da", "Bitte {}, die Datei noch einmal zu schicken."), ("Not there any more", "Ask {} to send the file again.")),
        FileState::Failed => words(english, ("Hat nicht geklappt", "Tippen, um es noch einmal zu versuchen."), ("That didn't work", "Tap to try again.")),
    };
    w.text = w.text.replace("{}", name);
    w
}

/// The switches of the friends page, in their order: the id [`Settings`] has them under, for
/// [`switch`] and for the engine's `friends_set`.
pub const SWITCHES: [&str; 8] = ["on", "online", "read_marks", "relays", "drive", "carriers", "carry", "instant"];

/// What a switch is called and what it really does.
pub fn switch(id: &str, english: bool) -> Option<Words> {
    Some(match id {
        "on" => words(
            english,
            ("Freunde", "Aus: Es geht nichts hinaus und es kommt nichts herein. Was Freunde inzwischen schicken, bleibt eine Weile bei den Relays liegen und kommt, wenn du es wieder einschaltest."),
            ("Friends", "Off: nothing goes out and nothing comes in. What friends send in the meantime lies at the relays for a while and comes when you switch this on again."),
        ),
        "online" => words(
            english,
            ("Zeigen, dass ich da bin", "Freunde sehen, ob du online bist, und, je nach Freund, welches Heft offen ist. Aus: n0te zeigt es ihnen nicht. Verbinden sich eure Geräte, könnten sie es technisch trotzdem merken."),
            ("Show that I'm here", "Friends see whether you are online and, depending on the friend, which notebook is open. Off: n0te doesn't show them. When your devices connect they could still notice."),
        ),
        "read_marks" => words(
            english,
            ("Lesebestätigung", "Freunde sehen „Gelesen“, und du siehst es bei ihnen. Aus: beides nicht. „Angekommen“ bleibt."),
            ("Read marks", "Friends see “Read”, and you see it of them. Off: neither. “Arrived” stays."),
        ),
        "relays" => words(
            english,
            (
                "Über Relays",
                "Fremde, kostenlose Server bewahren Nachrichten auf, bis ein Freund online ist. Sie können nichts davon lesen und keine Namen sehen. Sie sehen deine Internetadresse, wie viel kommt und wann, und können dich daran über Wochen wiedererkennen. Aus: Nachrichten kommen nur an, wenn ihr zur gleichen Zeit online seid, oder über Drive oder Freunde.",
            ),
            (
                "Through relays",
                "Free servers run by others keep messages until a friend is online. They can't read any of it and see no names. They see your internet address, how much comes and when, and can recognise you by that over weeks. Off: messages only arrive when you are online at the same time, or through Drive or friends.",
            ),
        ),
        "drive" => words(
            english,
            (
                "Über Google Drive",
                "Große Nachrichten und Dateien liegen verschlüsselt in deinem Drive, bis der Freund sie abholt, dann räumt n0te sie weg. Google sieht, dass etwas dort liegt, wie groß es ist und von welcher Internetadresse es geholt wird. Braucht ein verbundenes Google-Konto; dein Freund braucht keins.",
            ),
            (
                "Through Google Drive",
                "Large messages and files lie encrypted in your Drive until the friend fetches them; then n0te clears them away. Google sees that something lies there, how big it is and which internet address fetches it. Needs a linked Google account; your friend needs none.",
            ),
        ),
        "carriers" => words(
            english,
            ("Freunde dürfen für mich tragen", "Ist ein Freund nicht erreichbar, nimmt ein gemeinsamer Freund die verschlüsselte Nachricht mit. Er kann sie nicht lesen, weiß aber, dass du diesem Freund schreibst."),
            ("Friends may carry for me", "If a friend can't be reached, a mutual friend takes the encrypted message along. They can't read it, but know that you write to that friend."),
        ),
        "carry" => words(
            english,
            ("Für Freunde tragen", "Dieses Gerät bewahrt verschlüsselte Nachrichten zwischen Freunden auf, die sich kennen: höchstens 2 MB je Freund, höchstens eine Woche. Du siehst nicht, was darin steht."),
            ("Carry for friends", "This device keeps encrypted messages between friends who know each other: 2 MB per friend at most, a week at most. You don't see what they say."),
        ),
        "instant" => words(
            english,
            (
                "Sofort",
                "n0te hält im Hintergrund eine Verbindung offen, damit Nachrichten gleich kommen. Dafür zeigt Android dauerhaft eine kleine Benachrichtigung, und es kostet Akku. Aus: n0te schaut etwa alle 15 Minuten nach, im Ruhezustand seltener.",
            ),
            (
                "Instantly",
                "n0te keeps a connection open in the background so that messages come at once. Android shows a small permanent notification for that, and it costs battery. Off: n0te looks about every 15 minutes, less often while the device sleeps.",
            ),
        ),
        _ => return None,
    })
}

/// What one friend's switch does ([`Rules`]).
pub fn rule(id: &str, english: bool) -> Option<Words> {
    Some(match id {
        "see_online" => words(english, ("Sieht, ob ich da bin", ""), ("Sees whether I'm here", "")),
        "see_open" => words(english, ("Sieht, welches Heft offen ist", "Nur den Namen des Hefts."), ("Sees which notebook is open", "Only the notebook's name.")),
        "see_where" => words(english, ("Sieht, auf welcher Seite ich bin", ""), ("Sees which page I'm on", "")),
        "send" => words(english, ("Darf mir Sachen schicken", "Aus: n0te fragt dich erst. Text und Handschrift kommen immer."), ("May send me things", "Off: n0te asks you first. Text and handwriting always come.")),
        "write" => words(
            english,
            ("Darf in geteilten Heften schreiben", "Gilt für alles, was du von diesem Gerät aus teilst, auch schon Geteiltes."),
            ("May write in shared notebooks", "Counts for everything you share from this device, also what is shared already."),
        ),
        "fetch" => words(english, ("Darf mich zu sich holen", ""), ("May bring me to where they are", "")),
        "quiet" => words(english, ("Stumm", "Keine Benachrichtigungen; gezählt wird trotzdem."), ("Muted", "No notifications; unread messages still count.")),
        _ => return None,
    })
}

/// Why friends don't work here ([`Overview::trouble`]).
pub fn trouble(id: &str, english: bool) -> Words {
    match id {
        "busy" => words(english, ("Freunde sind woanders offen", "Ein anderes n0te auf diesem Gerät benutzt sie gerade."), ("Friends are open elsewhere", "Another n0te on this device is using them.")),
        "key" => words(
            english,
            (
                "Der Schlüssel ist beschädigt",
                "Der Freunde-Schlüssel dieses Geräts lässt sich nicht mehr lesen. Fang hier neu an und kopple dieses Gerät dann noch einmal mit einem anderen eigenen: So kommen Freunde und Unterhaltungen von dort zurück.",
            ),
            ("The key is damaged", "This device's friends key can't be read any more. Start anew here, then pair this device once more with another one of yours: friends and conversations come back from there."),
        ),
        "old" => words(
            english,
            ("Von einer Testversion", "Die Freunde auf diesem Gerät stammen aus einer Testversion von n0te und lassen sich nicht übernehmen. Fang hier neu an."),
            ("From a test version", "Friends on this device come from a test version of n0te and can't be taken over. Start anew here."),
        ),
        "newer_own" => words(
            english,
            ("Ein anderes Gerät ist neuer", "Eins deiner Geräte hat ein neueres n0te und sagt etwas, das dieses hier noch nicht versteht. Aktualisiere n0te hier."),
            ("Another device is newer", "One of your devices has a newer n0te and says something this one doesn't understand yet. Update n0te here."),
        ),
        "newer" => words(
            english,
            ("Braucht ein neueres n0te", "Die Freunde auf diesem Gerät wurden mit einem neueren n0te gespeichert. Aktualisiere n0te; bis dahin bleibt alles unberührt."),
            ("Needs a newer n0te", "Friends on this device were saved by a newer n0te. Update n0te; nothing is touched until then."),
        ),
        "disk" => words(english, ("Speicher voll oder gesperrt", "n0te kann hier gerade nichts ablegen."), ("Storage full or locked", "n0te can't write here right now.")),
        "stopped" => words(
            english,
            ("Freunde sind stehen geblieben", "Ein Fehler hat den Freunde-Teil angehalten. Deine Hefte sind davon nicht betroffen. Ein Neustart von n0te hilft."),
            ("Friends stopped", "An error stopped the friends part. Your notebooks aren't affected. Restarting n0te helps."),
        ),
        _ => words(english, ("Freunde gehen gerade nicht", ""), ("Friends don't work right now", "")),
    }
}

/// When it is unclear whose devices are whose: "odd" ([`Friend::odd`]), "in_doubt", "doubts_us",
/// "group" ([`Member::in_doubt`]; `founder` leads it), "heard" (a friend who knows of a device that
/// was taken off), "unheard" (one who doesn't yet), "removed_here" ([`Overview::removed_here`]).
pub fn doubt(id: &str, name: &str, founder: &str, english: bool) -> Option<Words> {
    let mut w = match id {
        "odd" => words(
            english,
            ("Neue Geräte?", "Von {} kam eine Geräteliste, die kein bekanntes Gerät bestätigt hat. n0te hat sie abgelehnt. Hat {} wirklich neue Geräte, vergleicht die vier Wörter noch einmal."),
            ("New devices?", "A list of devices came from {} that no known device confirmed. n0te refused it. If {} really has new devices, compare the four words again."),
        ),
        "in_doubt" => words(
            english,
            ("Welches Gerät ist echt?", "Bei {} ist unklar, welches Gerät wirklich zu {} gehört. Bis ihr die vier Wörter noch einmal vergleicht, geht nichts hin und kommt nichts an."),
            ("Which device is real?", "It is unclear which device really belongs to {}. Until you compare the four words again nothing goes there and nothing arrives."),
        ),
        "doubts_us" => words(
            english,
            ("{} ist unsicher", "{} weiß nicht mehr, welches deiner Geräte wirklich deins ist. Vergleicht die vier Wörter noch einmal."),
            ("{} is unsure", "{} no longer knows which of your devices is really yours. Compare the four words again."),
        ),
        "group" => words(
            english,
            ("Welches Gerät ist echt?", "Bei {} ist unklar, welches Gerät wirklich zu {} gehört. {founder} leitet die Gruppe und muss die vier Wörter mit {} vergleichen."),
            ("Which device is real?", "It is unclear which device really belongs to {}. {founder} leads the group and has to compare the four words with {}."),
        ),
        "heard" => words(english, ("Weiß es schon", ""), ("Knows already", "")),
        "unheard" => words(english, ("Weiß es noch nicht", "Bis dahin schreibt {} noch an das entfernte Gerät."), ("Doesn't know yet", "Until then {} still writes to the removed device.")),
        "removed_here" => words(
            english,
            ("Dieses Gerät wurde entfernt", "Ein anderes deiner Geräte hat es von deiner Liste genommen. Freunde sind hier aus, und der Abgleich mit deinen Geräten ruht. Warst du das nicht, sag es: Dann vergleichen deine Freunde die vier Wörter noch einmal mit dir."),
            ("This device was removed", "Another device of yours took it off your list. Friends are off here, and syncing with your devices is paused. If that wasn't you, say so: your friends then compare the four words with you again."),
        ),
        "own" => words(
            english,
            ("Deine Geräte sind sich nicht einig", "Eins deiner Geräte sagt, dass ein anderes nicht mehr dir gehört. Sag n0te, welche du noch hast. Bis dahin geht von hier nichts an die Geräte, um die es geht."),
            ("Your devices disagree", "One of your devices says that another one no longer belongs to you. Tell n0te which ones you still have. Until then nothing goes from here to the devices in question."),
        ),
        "brought" => words(
            english,
            ("Welche hast du noch?", "Diese Geräte kamen über {} dazu. Was du nicht auswählst, wird für immer entfernt."),
            ("Which ones do you still have?", "These devices were added by way of {}. The ones you don't choose are removed for good."),
        ),
        "remove" => words(
            english,
            ("{} entfernen?", "Es gehört dann nicht mehr zu deinen Geräten: Freunde schreiben ihm nicht mehr, und es wird entkoppelt. Notizen, die schon darauf sind, bleiben dort."),
            ("Remove {}?", "It is no longer one of your devices then: friends don't write to it any more, and it is unpaired. Notes that are on it already stay there."),
        ),
        "brought_off" => words(
            english,
            ("Schon entfernt", "Wurde schon entfernt. Nur ankreuzen, wenn du es in der Hand hast."),
            ("Removed already", "Was removed already. Only choose it if you are holding it."),
        ),
        _ => return None,
    };
    for t in [&mut w.title, &mut w.text] {
        *t = t.replace("{founder}", founder).replace("{}", name);
    }
    Some(w)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_are_gathered_and_unknown_ones_left_out() {
        let one = |s: &str, n: &str, mine| (s.to_string(), n.to_string(), mine);
        let got = signed([one("up", "Lea", false), one("rocket", "Max", false), one("heart", "Jona", false), one("up", "Du", true)]);
        assert_eq!(got, [Signed { sign: "up".into(), names: vec!["Lea".into(), "Du".into()], mine: true }, Signed { sign: "heart".into(), names: vec!["Jona".into()], mine: false }]);
    }

    #[test]
    fn every_switch_and_state_has_words_in_both_languages() {
        for en in [false, true] {
            for s in SWITCHES {
                let w = switch(s, en).unwrap_or_else(|| panic!("no words for {s}"));
                assert!(!w.title.is_empty() && !w.text.is_empty(), "{s}");
            }
            for r in serde_json::to_value(Rules::default()).unwrap().as_object().unwrap().keys() {
                assert!(!rule(r, en).unwrap_or_else(|| panic!("no words for {r}")).title.is_empty());
            }
            for stage in [Stage::Here, Stage::Going, Stage::Ready, Stage::Arrived, Stage::Read, Stage::Late] {
                for (by, why) in [("", ""), ("relay", "off"), ("drive", "offline"), ("own", "relays"), ("friend", "direct")] {
                    let w = sent(&Sent { stage, by: by.into(), why: why.into() }, "Lena", en);
                    assert!(!w.title.is_empty() && !w.text.contains("{}"), "{stage:?} {by} {why}");
                }
            }
            for f in [FileState::Offered, FileState::Asked, FileState::Coming, FileState::Here, FileState::Gone, FileState::Failed] {
                assert!(!file(f, "Lena", en).title.is_empty());
            }
            for d in ["odd", "in_doubt", "doubts_us", "group", "heard", "unheard", "removed_here"] {
                let w = doubt(d, "Lena", "Alex", en).unwrap();
                assert!(!w.title.is_empty() && !format!("{w:?}").contains("{}"), "{d}");
            }
            for t in ["busy", "newer", "newer_own", "old", "key", "disk", "stopped", "none", "open", "saved", "due", "found", "?"] {
                assert!(!trouble(t, en).title.is_empty());
            }
        }
        // The switches are fields of the settings.
        let s = serde_json::to_value(Settings::default()).unwrap();
        assert!(SWITCHES.iter().all(|k| s[k].is_boolean()));
    }

    #[test]
    fn a_line_says_what_a_message_brings() {
        let t = |s: &str| Part::Text { text: s.into() };
        let ink = Part::Ink { strokes: vec![], w: 1.0, h: 1.0 };
        let place = Part::Place { notebook: "n".into(), sheet: "s".into(), at: vec![], title: "Analysis".into(), label: "Seite 4".into(), picture: vec![], here: true };
        assert_eq!(line(&[place.clone(), t("Kommst du\n hier  weiter?")], false, false), "Kommst du hier weiter?");
        assert_eq!(line(&[place.clone(), ink], false, false), "Handschrift");
        assert_eq!(line(&[place], false, true), "Analysis, Seite 4");
        assert_eq!(line(&[Part::File { file: File { name: "Skript.pdf".into(), what: "pdf".into(), ..File::default() } }], false, false), "PDF: Skript.pdf");
        assert_eq!(line(&[t("weg")], true, false), "Gelöscht");
        let long = line(&[t(&"ä".repeat(500))], false, false);
        assert_eq!(long.chars().count(), SHORT + 1);
        assert_eq!(line(&[], false, false), "");
    }

    #[test]
    fn json_goes_there_and_back() {
        let m = Message {
            id: "1".into(),
            parts: vec![
                Part::Text { text: "x".into() },
                Part::Ink { strokes: vec![InkStroke { width: 2.0, thinning: 0.5, colour: 0xff112233, kind: 1, samples: vec![0, 1, 255] }], w: 10.0, h: 20.0 },
                Part::Place { notebook: "n".into(), sheet: "s".into(), at: vec![1.0, 2.5], title: "T".into(), label: "L".into(), picture: vec![9; 10], here: false },
                Part::Unknown,
            ],
            sent: Some(Sent { stage: Stage::Ready, by: "relay".into(), why: String::new() }),
            ..Message::default()
        };
        let s = serde_json::to_string(&m).unwrap();
        assert_eq!(serde_json::from_str::<Message>(&s).unwrap(), m);
        // An overview from an older or newer n0te still reads.
        let o: Overview = serde_json::from_str(r#"{"ready":true,"later":[1],"settings":{"on":false}}"#).unwrap();
        assert!(o.ready && !o.settings.on && o.settings.relays);
    }
}
