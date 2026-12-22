//! The wire protocol (ALPN `n0te/sync/1`).
//!
//! One bidirectional QUIC stream per connection carries [`Msg`] frames (`u32` big-endian
//! length + postcard body): the handshake, notebook state, document updates, blobs and small
//! requests. Presence and live strokes go as QUIC datagrams ([`Live`]); losing one only costs
//! a frame of the live view, the finished stroke always arrives as a document update.
//!
//! Sync is state-based: a side [`Msg::Announce`]s the version vectors of a notebook's docs;
//! the other side sends the updates the announcer lacks and, if it lacks something itself,
//! announces back once. Loro merges are idempotent, so duplicates are harmless.

use iroh::{EndpointAddr, EndpointId, PublicKey, SecretKey, Signature};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::{Error, Result};

pub const ALPN: &[u8] = b"n0te/sync/1";
pub const PROTO: u32 = 1;
/// Largest frame (a full snapshot of a very dense sheet fits easily).
pub const MAX_FRAME: usize = 64 << 20;
/// Blob chunk size.
pub const CHUNK: usize = 256 << 10;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Auth {
    /// A paired own device (known by its endpoint id).
    Own,
    /// Pairing: proves knowledge of the one-time secret from the pair code.
    Pair { proof: [u8; 32] },
    /// A guest with a signed invite ([`SignedInvite`] bytes).
    Guest { invite: Vec<u8> },
    /// The same with the invite's PIN (added later: only sent when a PIN is given).
    GuestPin { invite: Vec<u8>, pin: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DocKey {
    Index,
    Sheet(String),
}

/// A notebook's state on one side: version vectors (Loro encoding) of the index and of every
/// sheet that has a file. An empty `index` means "I don't have this notebook".
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct NbState {
    pub id: String,
    pub index: Vec<u8>,
    pub sheets: Vec<(String, Vec<u8>)>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Msg {
    Hello { proto: u32, name: String, addr: EndpointAddr, auth: Auth },
    /// Accepted. `scope`: for guests, the one notebook they may see.
    Welcome { name: String, scope: Option<String>, role: Option<Role> },
    Reject { reason: String },
    Announce { state: NbState, want_reply: bool },
    Updates { notebook: String, doc: DocKey, data: Vec<u8> },
    WantBlob { id: String },
    BlobChunk { id: String, offset: u64, total: u64, data: Vec<u8> },
    NoBlob { id: String },
    /// "Open this notebook" (live session button).
    Open { notebook: String },
    /// "Follow my view" on / off.
    Follow { on: bool },
    /// A live message that didn't fit in a datagram.
    Live(Vec<u8>),
    /// "Send me a picture of your n0te screen" (own devices only: testing without the tablet).
    Shot,
    /// The picture (JPEG).
    ShotData { image: Vec<u8> },
    /// "Turn this handwriting into LaTeX" (PNG; the laptop has the recognizers).
    LatexRequest { id: u64, png: Vec<u8> },
    /// The answer: LaTeX and which engine read it, or why it failed.
    LatexResult { id: u64, latex: String, engine: String, error: Option<String> },
    /// Owner to a new guest: "wait, the owner lets you in" (Welcome or Reject follows).
    Waiting { name: String },
    /// "Come and look here": the owner brings a guest's view to its own (sheet points).
    Summon { notebook: String, sheet: String, viewport: [f32; 4] },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Role {
    Read,
    ReadWrite,
}

/// Width, thinning, colour (0xAARRGGBB), kind — like the core's brush.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct LiveBrush {
    pub width: f32,
    pub thinning: f32,
    pub color: u32,
    pub kind: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Live {
    Presence { notebook: String, sheet: Option<String>, viewport: [f32; 4], zoom: f32, laser: Option<[f32; 2]> },
    /// Samples (packed LE f32 x, y, pressure, t_ms) of a stroke being drawn, in sheet points,
    /// appended in `seq` order; `done` = pen lifted.
    Stroke { notebook: String, sheet: String, stroke: u64, seq: u32, brush: LiveBrush, samples: Vec<u8>, done: bool },
    /// Erasing as it happens (the stored result follows with the next save): whole strokes
    /// hidden by the stroke eraser, and/or area-eraser dabs (x, y, radius in sheet points).
    /// Added after v1: older peers can't decode it and ignore it.
    Erase { notebook: String, sheet: String, ids: Vec<String>, dabs: Vec<[f32; 3]> },
    /// A laser pointer moving, added after 0.35 (older peers can't decode it and ignore it):
    /// its samples since the last message (x, y in sheet points, t in ms on the pointing
    /// device's clock), `down` false once it lifts. `who` is the pointing device (kept when an
    /// owner passes the pointer on), `guest` whether it points as a guest.
    Laser { notebook: String, sheet: String, who: String, samples: Vec<[f32; 3]>, down: bool, guest: bool },
    /// A stroke sent live won't be kept (it scribbled something out), added after 0.35: drop
    /// it now. Older peers can't decode it and ignore it (theirs time out).
    Cancel { notebook: String, sheet: String, stroke: u64 },
    /// "Zu mir holen" passed on, added after 0.39: an own device asks the others to bring their
    /// guests in `notebook` to `viewport` on `sheet` (all of them, or only `guest`). Guests
    /// connected to the laptop, not to the tablet, were never summoned. Older peers can't decode
    /// it and ignore it.
    Summon { notebook: String, sheet: String, viewport: [f32; 4], guest: Option<String> },
    /// Cloud accounts (with their tokens and vault keys) handed to another of the user's own
    /// devices, so it needn't sign in again; added after 0.45. Only ever sent to and accepted
    /// from own devices (never guests). Older peers can't decode it and ignore it.
    Cloud { data: Vec<u8> },
    /// An owner's guests, passed to its own devices (added after 0.46; older peers can't decode
    /// it and ignore it): who is connected and who waits at the door, the whole list each time
    /// it changes and when an own device connects, so the tablet sees the laptop's guests.
    Guests { guests: Vec<RemoteGuest>, waiting: Vec<RemoteGuest> },
    /// A guest's live message (an encoded Presence, Stroke, Cancel or Erase), passed on by the
    /// owner to its own devices with the guest's id (added after 0.46).
    Relay { guest: String, live: Vec<u8> },
    /// An own device asks the owner to let a waiting guest in, turn it away or remove it
    /// (added after 0.46).
    GuestAct { device: String, act: GuestAct },
    /// "My name for you" changed (added after 0.46): to own devices the device's name and the
    /// person's (they suggest it when asked for a name); to guests and owners the person's name
    /// only (`device` empty).
    Names { device: String, person: String },
    /// How `who`'s laser pointer looks (added after 0.47; older peers can't decode it, ignore
    /// it and draw the pointer red as ever): `colour` 0xAARRGGBB (0: automatic, red or a
    /// guest's own colour), `size` times the standard size, `trail` 0 dot, 1 short, 2 long,
    /// 3 keep (unknown: short). Sent with the pointer's first samples each time it goes down
    /// (and when the look changes), as a message, not a datagram, so it isn't lost; passed on
    /// like [`Live::Laser`]. Receivers keep the last look per `who`.
    LaserLook { notebook: String, who: String, colour: u32, size: f32, trail: u8 },
    /// "Follow me", which the guest can't end (added after 0.47; older peers can't decode it
    /// and ignore it: their guests don't follow). An own device asks the owner to lead its
    /// guests in `notebook` (all of them, also later ones, or only `guest`) with that device's
    /// view (`on`) or to let them go; the owner tells each guest it leads (`guest` None there).
    /// Never accepted from a guest: a guest can't lead anyone.
    Lead { notebook: String, guest: Option<String>, on: bool },
    /// A browser page shared in `notebook` with its guests (added after 0.47; older peers can't
    /// decode it and ignore it, their guests see nothing): on, its address and title changed,
    /// or off. `id` names the share (a new one each time sharing starts), `w` × `h` is the page
    /// view in page px (guests' input is in those), `by` the person sharing. As a message; the
    /// owner's own devices pass it on to their guests (the tablet shares, the guests are the
    /// laptop's), and it is sent again to whoever connects while it is on.
    WebShare { notebook: String, id: u64, on: bool, url: String, title: String, w: u32, h: u32, by: String },
    /// "Send me pictures of the shared page" (`on`) or no more (added after 0.47): from a guest
    /// that shows it, from an own device for its guests that do. Only those who asked get
    /// pictures (so never an older peer).
    WebWatch { notebook: String, id: u64, on: bool },
    /// A picture of the shared page, JPEG of `w` × `h` px (added after 0.47). Each on a QUIC
    /// stream of its own (lower priority than the session's), only the newest while one is on
    /// its way: a slow viewer gets fewer, never a queue.
    WebFrame { notebook: String, id: u64, seq: u32, w: u32, h: u32, jpeg: Vec<u8> },
    /// A guest's input for the shared page (added after 0.47): only from guests with write
    /// rights, only while that share is on, made safe with `n0te_core::webshare::for_guest`; the
    /// owner passes it to the own device that shares as a [`Live::Relay`].
    WebInput { notebook: String, id: u64, input: n0te_core::webshare::WebInput },
    /// A picture for this device's clipboard ("Senden" on a selection, added after 0.48; own
    /// devices only, older ones can't decode it and ignore it): PNG.
    Clip { png: Vec<u8> },
    /// "Show this page beside yours" (added after 0.48; older peers can't decode it and ignore
    /// it): an own device asks another to open page `sheet` of `notebook` in a split beside
    /// what it shows. Only ever sent to and accepted from own devices.
    OpenBeside { notebook: String, sheet: String },
    /// Whether the sender's apps have `notebook` open (added after 0.48; older peers can't decode
    /// it and ignore it). A guest sends it as the very first message of every connection to the
    /// owner and whenever it opens or closes the notebook: it counts as "in the notebook" (listed,
    /// "… ist dazugekommen", summoned) only while it has it open — merely running n0te at home
    /// keeps it syncing in the background, unseen. An older guest never sends it: its first message
    /// is something else, and it counts as in while connected (as before). The owner and own
    /// devices send theirs too (a guest's "Geteilt mit mir" shows where the owner is in it now).
    Attend { notebook: String, open: bool },
    /// "Still here" (added after 0.48; older peers ignore it): every few seconds on the session's
    /// stream. A peer that sent one once and then falls silent for long has a stalled link: the
    /// connection is closed and dialled again (a guest's view froze before, until a restart).
    Beat,
    /// A guest's own paired devices (added after 0.48; older owners ignore it): sent to the owner
    /// after joining. An invite "für eine Person" lets in the first device that uses it and these
    /// — the same person's laptop and tablet — nobody else.
    Household { devices: Vec<String> },
    /// The shared page's state for its viewers (added in 0.49; older peers can't decode it and
    /// ignore it): whether guests with write rights may type (`typing`), which guest's tap put
    /// the page's focus into a field (`field`, their device id: that guest's own keyboard comes
    /// up; empty: none, or the owner's), who typed a moment ago (`typist`, a name; empty: no
    /// one). From the sharer (never a guest), passed on by own devices like [`Live::WebShare`],
    /// sent again to whoever connects while it is shared.
    WebState { notebook: String, id: u64, typing: bool, field: String, typist: String },
    /// Only the changed parts of the shared page's next picture (added in 0.49): picture `seq`
    /// is picture `base` (`w` × `h` px) with `tiles` painted over it. On a stream of its own like
    /// [`Live::WebFrame`], in order, only to watchers that said they take them ([`Live::WebTake`]);
    /// everyone else gets whole pictures.
    WebTiles { notebook: String, id: u64, seq: u32, base: u32, w: u32, h: u32, tiles: Vec<n0te_core::webshare::Tile> },
    /// A guest watching the shared page takes changed parts ([`Live::WebTiles`]) too (added in
    /// 0.49; sent after its [`Live::WebWatch`]). Own devices passing pictures on don't.
    WebTake { notebook: String, id: u64, tiles: bool },
    /// A guest's mark on the shared page (added in 0.50; older peers can't decode it and ignore
    /// it): with the pen, to show something, not input. Only from guests with write rights, only
    /// while that share is on, made safe with `n0te_core::webmark::for_guest` and within the
    /// guest's input allowance; the owner passes it to the own device that shares as a
    /// [`Live::Relay`]. The sharer puts it into the page, everyone sees it in the pictures.
    WebMark { notebook: String, id: u64, mark: n0te_core::webmark::WebMark },
    /// The browser's lists (added in 0.51, pkg2 T; older peers can't decode it and ignore it):
    /// bookmarks, the history, Schnellzugriff and the notebooks' own tabs as core
    /// `websync::Snapshot` JSON, at most `websync::SNAPSHOT_MAX` bytes. Only ever sent to and
    /// accepted from own devices (never guests): when one connects and whenever the lists change.
    Browser { data: Vec<u8> },
    // pkg2 V
    /// "Gemeinsam schauen" (added in 0.51; older peers can't decode it and ignore it): what the
    /// one steering a video tells everyone in the notebook (play, pause, where, how fast; each
    /// device plays its own copy and follows). From own devices, the owner, and guests with write
    /// rights (apps follow a guest only while the owner lets guests steer); passed on like
    /// [`Live::LaserLook`]. Never a video file.
    Watch { watch: n0te_core::video::player::Watch },
    // pkg G (1.0): own devices working together. Each only ever sent to and accepted from own
    // devices (never guests or owners); older peers can't decode them and ignore them.
    /// What the sender is doing (core `together::Now` as JSON: its kind, the notebook and page
    /// open there, its battery): when an own device connects and whenever it changes.
    Now { data: Vec<u8> },
    /// The settings the person's devices share (core `together::Shared` as JSON, at most
    /// [`SETTINGS_MAX`] bytes): when an own device connects and whenever they change; a device
    /// answers only when the other lacks something, so two settle after one round.
    Settings { data: Vec<u8> },
    /// "Anklopfen": the receiver shows a short notice that the sender is looking for it.
    Knock,
    /// "Umbenennen" on another own device: the receiver calls itself `name` from now on (and
    /// tells everyone with [`Live::Names`]).
    Rename { name: String },
    /// "Dort öffnen" / "Weitermachen": open `notebook` at page `sheet` showing `viewport` (sheet
    /// points; all 0: wherever it opens) at `zoom`. An older peer gets [`Msg::Open`] instead.
    OpenAt { notebook: String, sheet: String, viewport: [f32; 4], zoom: f32 },
    /// Something copied on the sender (core `together::Copied`, postcard; at most
    /// `engine::MAX_CLIP` bytes): for the receiver's clipboard and n0te's own paste.
    Copied { data: Vec<u8> },
    /// Two views of `notebook` working together (`on`) or no more: `mode` [`MUTUAL`] = following
    /// each other ("Ein Heft, zwei Fenster"), [`BE_MY_PEN`] = the receiver becomes the sender's
    /// writing surface ("Tablet als Stift"), [`I_AM_YOUR_PEN`] = the sender is the receiver's
    /// writing surface (the receiver shows the page big).
    Together { notebook: String, mode: u8, on: bool },
    // pkg F3 (1.0): friends.
    /// The person's friends, between the devices of one person: the profile for a device that
    /// has none, and sealed parcels (`engine::friends`, postcard). Only ever sent to and
    /// accepted from own devices; older peers can't decode it and ignore it. Nothing is sent
    /// while nobody uses friends.
    Friends { data: Vec<u8> },
}

/// [`Live::Together`] modes (core `together`).
pub const MUTUAL: u8 = n0te_core::together::PAIR_MUTUAL;
pub const BE_MY_PEN: u8 = n0te_core::together::PAIR_BE_MY_PEN;
pub const I_AM_YOUR_PEN: u8 = n0te_core::together::PAIR_I_AM_YOUR_PEN;

/// The largest shared settings document sent (own designs included).
pub const SETTINGS_MAX: usize = 4 << 20;

/// A guest of the owner as its own devices hear of it ([`Live::Guests`]).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RemoteGuest {
    pub invite: String,
    pub notebook: String,
    pub name: String,
    pub device: String,
    pub write: bool,
}

/// What an own device asks the owner to do with one of its guests ([`Live::GuestAct`]).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum GuestAct {
    Admit,
    Deny,
    Remove,
}

pub fn encode<T: Serialize>(v: &T) -> Vec<u8> {
    postcard::to_allocvec(v).expect("serializable")
}

pub fn decode<'a, T: Deserialize<'a>>(b: &'a [u8]) -> Result<T> {
    postcard::from_bytes(b).map_err(|e| Error::Protocol(format!("bad message: {e}")))
}

pub async fn write_msg(w: &mut (impl AsyncWriteExt + Unpin), m: &Msg) -> Result<()> {
    let body = encode(m);
    w.write_all(&(body.len() as u32).to_be_bytes()).await.map_err(|e| Error::Net(e.to_string()))?;
    w.write_all(&body).await.map_err(|e| Error::Net(e.to_string()))?;
    Ok(())
}

pub async fn read_msg(r: &mut (impl AsyncReadExt + Unpin)) -> Result<Msg> {
    read_msg_with(r, || {}).await
}

/// [`read_msg`], telling `progress` each time a piece of the frame came (a big snapshot on a
/// slow link takes long, but it moves: not a stalled link).
pub async fn read_msg_with(r: &mut (impl AsyncReadExt + Unpin), mut progress: impl FnMut()) -> Result<Msg> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len).await.map_err(|e| Error::Net(e.to_string()))?;
    progress();
    let len = u32::from_be_bytes(len) as usize;
    if len > MAX_FRAME {
        return Err(Error::Protocol(format!("frame of {len} bytes")));
    }
    let mut body = vec![0u8; len];
    for piece in body.chunks_mut(64 << 10) {
        r.read_exact(piece).await.map_err(|e| Error::Net(e.to_string()))?;
        progress();
    }
    decode(&body)
}

// --- pairing ------------------------------------------------------------------------------

/// What a pair code carries: where to reach the device that made it, and a one-time secret.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PairCode {
    pub addr: EndpointAddr,
    pub secret: [u8; 32],
    pub name: String,
}

const PAIR_PREFIX: &str = "n0te-pair:";

impl PairCode {
    pub fn to_text(&self) -> String {
        format!("{PAIR_PREFIX}{}", data_encoding::BASE64URL_NOPAD.encode(&encode(self)))
    }
    pub fn parse(s: &str) -> Result<Self> {
        let body = s.trim().strip_prefix(PAIR_PREFIX).ok_or_else(|| Error::Invalid("kein n0te-Kopplungscode".into()))?;
        let bytes = data_encoding::BASE64URL_NOPAD.decode(body.as_bytes()).map_err(|_| Error::Invalid("Kopplungscode beschädigt".into()))?;
        decode(&bytes)
    }
}

/// Proof that the dialer knows the secret, bound to both endpoint ids (a relay or replay
/// can't reuse it for another pair of devices).
pub fn pair_proof(secret: &[u8; 32], code_maker: &EndpointId, dialer: &EndpointId) -> [u8; 32] {
    let mut msg = b"n0te-pair/1".to_vec();
    msg.extend_from_slice(code_maker.as_bytes());
    msg.extend_from_slice(dialer.as_bytes());
    *blake3::keyed_hash(secret, &msg).as_bytes()
}

// --- guest invites ------------------------------------------------------------------------

/// A capability: who may see which notebook how, until when. Signed by the owner's key.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Invite {
    pub v: u32,
    pub id: String,
    pub notebook: String,
    pub title: String,
    pub role: Role,
    /// Unix seconds; 0 = never expires.
    pub expires: u64,
    pub owner: EndpointAddr,
    pub owner_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SignedInvite {
    pub invite: Vec<u8>,
    pub sig: Vec<u8>,
}

const INVITE_PREFIX: &str = "n0te://invite/";
/// The same invite as a web link, clickable in every chat: a page that opens n0te with it
/// (docs/j.html on GitHub Pages). What follows `#` never reaches a server.
pub const WEB_INVITE_PREFIX: &str = "https://discoveryfox.github.io/n0te/j#";

/// What follows `#` in the web form of an invite (also `j.html#` and `j/#`).
fn web_body(s: &str) -> Option<&str> {
    let rest = s.strip_prefix(&WEB_INVITE_PREFIX[..WEB_INVITE_PREFIX.len() - 1])?;
    let rest = rest.strip_prefix(".html").unwrap_or(rest);
    let rest = rest.strip_prefix('/').unwrap_or(rest);
    rest.strip_prefix('#')
}

impl SignedInvite {
    pub fn sign(invite: &Invite, key: &SecretKey) -> Self {
        let bytes = encode(invite);
        let sig = key.sign(&bytes).to_bytes().to_vec();
        SignedInvite { invite: bytes, sig }
    }

    pub fn to_link(&self) -> String {
        format!("{INVITE_PREFIX}{}", data_encoding::BASE64URL_NOPAD.encode(&encode(self)))
    }

    /// The web form ([`WEB_INVITE_PREFIX`]): the same invite, clickable where `n0te://` isn't.
    pub fn to_web_link(&self) -> String {
        format!("{WEB_INVITE_PREFIX}{}", data_encoding::BASE64URL_NOPAD.encode(&encode(self)))
    }

    /// Either form: `n0te://invite/…` or `https://discoveryfox.github.io/n0te/j#…`.
    pub fn parse_link(s: &str) -> Result<Self> {
        let s = s.trim();
        let body = s.strip_prefix(INVITE_PREFIX).or_else(|| web_body(s)).ok_or_else(|| Error::Invalid("kein n0te-Einladungslink".into()))?;
        let bytes = data_encoding::BASE64URL_NOPAD.decode(body.as_bytes()).map_err(|_| Error::Invalid("Einladungslink beschädigt".into()))?;
        decode(&bytes)
    }

    /// [`SignedInvite::sign`] with what the link says beyond 0.53's invite (1.0: a PIN asked,
    /// approval, for one person), signed with it. It follows the invite's bytes: older n0te
    /// reads the invite and ignores it (postcard leaves what follows), the signature covers both.
    pub fn sign_with(invite: &Invite, more: &InviteMore, key: &SecretKey) -> Self {
        let mut bytes = encode(invite);
        bytes.extend(encode(more));
        let sig = key.sign(&bytes).to_bytes().to_vec();
        SignedInvite { invite: bytes, sig }
    }

    /// What the link says beyond the invite (an older link: nothing, all off).
    pub fn more(&self) -> InviteMore {
        match postcard::take_from_bytes::<Invite>(&self.invite) {
            Ok((_, rest)) if !rest.is_empty() => postcard::from_bytes(rest).unwrap_or_default(),
            _ => InviteMore::default(),
        }
    }

    /// The invite, if the signature matches its own owner key (used by guests to reject a
    /// tampered link, and by the owner — who additionally checks the owner is itself).
    pub fn verify(&self) -> Result<Invite> {
        let invite: Invite = decode(&self.invite)?;
        let sig: [u8; 64] = self.sig.as_slice().try_into().map_err(|_| Error::Invalid("Signatur fehlt".into()))?;
        let key: PublicKey = invite.owner.id;
        key.verify(&self.invite, &Signature::from_bytes(&sig)).map_err(|_| Error::Invalid("Einladung ist nicht echt".into()))?;
        Ok(invite)
    }
}

/// What a link says beyond 0.53's [`Invite`] (1.0), at the time it was made: the join dialog
/// asks for the PIN before joining. New fields go at its end (an older one reads as far as it knows).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct InviteMore {
    /// The owner asks new guests for a PIN.
    pub pin: bool,
    /// New guests wait until the owner lets them in.
    pub approve: bool,
    /// "Für eine Person": the first one who opens it, with that person's own devices.
    pub person: bool,
}

/// What an invite link says before anyone joins (the join dialog shows it, both apps): the
/// notebook's title, who shares it, what guests may do, until when, whether a PIN is asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InviteFacts {
    pub title: String,
    pub owner_name: String,
    pub write: bool,
    /// Unix seconds; 0 = no end (as the link was made: the owner may change it since).
    pub expires: u64,
    pub pin: bool,
    pub approve: bool,
    pub person: bool,
}

/// [`InviteFacts`] of a link (either form, also inside a sentence it was sent in); an error for
/// what isn't one or was changed (its signature).
pub fn invite_facts(text: &str) -> Result<InviteFacts> {
    let link = invite_in(text).ok_or_else(|| Error::Invalid("kein n0te-Einladungslink".into()))?;
    let signed = SignedInvite::parse_link(link)?;
    let invite = signed.verify()?;
    let more = signed.more();
    Ok(InviteFacts { title: invite.title, owner_name: invite.owner_name, write: invite.role == Role::ReadWrite, expires: invite.expires, pin: more.pin, approve: more.approve, person: more.person })
}

/// The invite link in a text (a sentence sent with it, a pasted message): its first word that
/// is one, in either form.
pub fn invite_in(text: &str) -> Option<&str> {
    text.split(|c: char| c.is_whitespace() || c == '"' || c == '<' || c == '>' || c == '“' || c == '”' || c == '„')
        .map(|w| w.trim_end_matches(['.', ',', ')', ';']))
        .find(|w| w.starts_with(INVITE_PREFIX) || web_body(w).is_some_and(|b| !b.is_empty()))
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invites_sign_and_detect_tampering() {
        let key = SecretKey::generate();
        let inv = Invite { v: 1, id: "abc".into(), notebook: "nb".into(), title: "T".into(), role: Role::Read, expires: 0, owner: EndpointAddr::new(key.public()), owner_name: "Laptop".into() };
        let signed = SignedInvite::sign(&inv, &key);
        let back = SignedInvite::parse_link(&signed.to_link()).unwrap();
        assert_eq!(back.verify().unwrap(), inv);
        // The web form says the same; so do its spellings with .html or a slash.
        let web = signed.to_web_link();
        assert!(web.starts_with("https://discoveryfox.github.io/n0te/j#"), "{web}");
        let code = web.split_once('#').unwrap().1;
        for l in [web.clone(), format!("https://discoveryfox.github.io/n0te/j.html#{code}"), format!("https://discoveryfox.github.io/n0te/j/#{code}"), format!("  {web}\n")] {
            assert_eq!(SignedInvite::parse_link(&l).unwrap().verify().unwrap(), inv, "{l}");
        }
        for bad in ["https://discoveryfox.github.io/n0te/j", "https://discoveryfox.github.io/n0te/j#", "https://example.org/n0te/j#AAAA", "https://discoveryfox.github.io/n0te/jx#AAAA"] {
            assert!(SignedInvite::parse_link(bad).is_err(), "{bad}");
        }
        let mut forged = inv.clone();
        forged.role = Role::ReadWrite;
        let tampered = SignedInvite { invite: encode(&forged), sig: back.sig.clone() };
        assert!(tampered.verify().is_err());
    }

    /// 1.0: a link says whether a PIN is asked (and more); older n0te reads it as before, and an
    /// older link reads as "nothing asked".
    #[test]
    fn a_link_tells_its_facts_and_older_n0te_still_reads_it() {
        let key = SecretKey::generate();
        let inv = Invite { v: 1, id: "abc".into(), notebook: "nb".into(), title: "Handschrift".into(), role: Role::Read, expires: 1_766_620_800, owner: EndpointAddr::new(key.public()), owner_name: "Max".into() };
        let more = InviteMore { pin: true, approve: false, person: true };
        let signed = SignedInvite::sign_with(&inv, &more, &key);
        let link = signed.to_web_link();
        // What 0.53 does with it: parse, verify, decode the invite (what follows is left).
        let back = SignedInvite::parse_link(&link).unwrap();
        assert_eq!(back.verify().unwrap(), inv);
        assert_eq!(decode::<Invite>(&back.invite).unwrap(), inv);
        assert_eq!(back.more(), more);
        let facts = invite_facts(&format!("Einladung zu „Handschrift“ in n0te: {link}")).unwrap();
        assert_eq!(facts, InviteFacts { title: "Handschrift".into(), owner_name: "Max".into(), write: false, expires: 1_766_620_800, pin: true, approve: false, person: true });
        // An older link: nothing beyond the invite.
        let old = SignedInvite::sign(&inv, &key);
        assert_eq!(old.more(), InviteMore::default());
        let f = invite_facts(&old.to_link()).unwrap();
        assert!(!f.pin && !f.person && f.title == "Handschrift");
        // Changed after signing (the extra part too): not believed.
        let mut forged = signed.clone();
        let n = forged.invite.len();
        forged.invite[n - 3] = 0;
        assert!(forged.verify().is_err());
        assert!(invite_facts("hallo").is_err());
        assert!(invite_facts("https://discoveryfox.github.io/n0te/j#AAAA").is_err());
        assert_eq!(invite_in("schau: n0te://invite/XYZ."), Some("n0te://invite/XYZ"));
        assert_eq!(invite_in("nichts hier"), None);
    }

    #[test]
    fn pair_codes_round_trip() {
        let key = SecretKey::generate();
        let code = PairCode { addr: EndpointAddr::new(key.public()), secret: [7; 32], name: "Laptop".into() };
        assert_eq!(PairCode::parse(&code.to_text()).unwrap(), code);
        assert!(PairCode::parse("hallo").is_err());
        let other = SecretKey::generate().public();
        assert_ne!(pair_proof(&[7; 32], &key.public(), &other), pair_proof(&[8; 32], &key.public(), &other));
    }

    /// `Live` as 0.47 knew it (no `LaserLook`).
    #[derive(Debug, Serialize, Deserialize, PartialEq)]
    enum Live047 {
        Presence { notebook: String, sheet: Option<String>, viewport: [f32; 4], zoom: f32, laser: Option<[f32; 2]> },
        Stroke { notebook: String, sheet: String, stroke: u64, seq: u32, brush: LiveBrush, samples: Vec<u8>, done: bool },
        Erase { notebook: String, sheet: String, ids: Vec<String>, dabs: Vec<[f32; 3]> },
        Laser { notebook: String, sheet: String, who: String, samples: Vec<[f32; 3]>, down: bool, guest: bool },
        Cancel { notebook: String, sheet: String, stroke: u64 },
        Summon { notebook: String, sheet: String, viewport: [f32; 4], guest: Option<String> },
        Cloud { data: Vec<u8> },
        Guests { guests: Vec<RemoteGuest>, waiting: Vec<RemoteGuest> },
        Relay { guest: String, live: Vec<u8> },
        GuestAct { device: String, act: GuestAct },
        Names { device: String, person: String },
    }

    #[test]
    fn the_laser_look_is_new_to_older_peers_and_the_old_laser_still_decodes() {
        let look = Live::LaserLook { notebook: "nb".into(), who: "tablet".into(), colour: 0xFF30D158, size: 1.6, trail: 2 };
        let bytes = encode(&look);
        assert_eq!(decode::<Live>(&bytes).unwrap(), look);
        assert!(decode::<Live047>(&bytes).is_err(), "an older peer can't decode it (and ignores it)");
        // The laser itself is what it was, both ways.
        let old = Live047::Laser { notebook: "nb".into(), sheet: "s".into(), who: "tablet".into(), samples: vec![[1.0, 2.0, 3.0]], down: true, guest: false };
        let new = Live::Laser { notebook: "nb".into(), sheet: "s".into(), who: "tablet".into(), samples: vec![[1.0, 2.0, 3.0]], down: true, guest: false };
        assert_eq!(encode(&old), encode(&new));
        assert_eq!(decode::<Live>(&encode(&old)).unwrap(), new);
        let names = Live047::Names { device: "d".into(), person: "p".into() };
        assert_eq!(decode::<Live>(&encode(&names)).unwrap(), Live::Names { device: "d".into(), person: "p".into() });
    }

    /// `Live` as 0.48 knew it (up to `WebInput`).
    #[derive(Debug, Serialize, Deserialize, PartialEq)]
    #[allow(dead_code)]
    enum Live048 {
        Presence { notebook: String, sheet: Option<String>, viewport: [f32; 4], zoom: f32, laser: Option<[f32; 2]> },
        Stroke { notebook: String, sheet: String, stroke: u64, seq: u32, brush: LiveBrush, samples: Vec<u8>, done: bool },
        Erase { notebook: String, sheet: String, ids: Vec<String>, dabs: Vec<[f32; 3]> },
        Laser { notebook: String, sheet: String, who: String, samples: Vec<[f32; 3]>, down: bool, guest: bool },
        Cancel { notebook: String, sheet: String, stroke: u64 },
        Summon { notebook: String, sheet: String, viewport: [f32; 4], guest: Option<String> },
        Cloud { data: Vec<u8> },
        Guests { guests: Vec<RemoteGuest>, waiting: Vec<RemoteGuest> },
        Relay { guest: String, live: Vec<u8> },
        GuestAct { device: String, act: GuestAct },
        Names { device: String, person: String },
        LaserLook { notebook: String, who: String, colour: u32, size: f32, trail: u8 },
        Lead { notebook: String, guest: Option<String>, on: bool },
        WebShare { notebook: String, id: u64, on: bool, url: String, title: String, w: u32, h: u32, by: String },
        WebWatch { notebook: String, id: u64, on: bool },
        WebFrame { notebook: String, id: u64, seq: u32, w: u32, h: u32, jpeg: Vec<u8> },
        WebInput { notebook: String, id: u64, input: n0te_core::webshare::WebInput },
    }

    #[test]
    fn attendance_beats_and_households_are_new_to_0_48_and_the_rest_still_decodes() {
        for live in [Live::Attend { notebook: "nb".into(), open: true }, Live::Beat, Live::Household { devices: vec!["a".into(), "b".into()] }] {
            let bytes = encode(&live);
            assert_eq!(decode::<Live>(&bytes).unwrap(), live);
            assert!(decode::<Live048>(&bytes).is_err(), "a 0.48 peer can't decode it (and ignores it): {live:?}");
        }
        // What 0.48 sends still reads the same.
        let lead = Live048::Lead { notebook: "nb".into(), guest: None, on: true };
        assert_eq!(decode::<Live>(&encode(&lead)).unwrap(), Live::Lead { notebook: "nb".into(), guest: None, on: true });
        let watch = Live048::WebWatch { notebook: "nb".into(), id: 3, on: false };
        assert_eq!(decode::<Live>(&encode(&watch)).unwrap(), Live::WebWatch { notebook: "nb".into(), id: 3, on: false });
    }

    #[tokio::test]
    async fn a_frame_read_in_pieces_reports_its_progress() {
        let msg = Msg::Updates { notebook: "nb".into(), doc: DocKey::Index, data: vec![7u8; 200 << 10] };
        let mut wire = Vec::new();
        write_msg(&mut wire, &msg).await.unwrap();
        let mut n = 0;
        let back = read_msg_with(&mut wire.as_slice(), || n += 1).await.unwrap();
        assert_eq!(back, msg);
        assert!(n >= 4, "length + 200 KiB in 64 KiB pieces: {n}");
    }

    /// `Live` as 0.49 knew it (up to `WebTake`).
    #[derive(Debug, Serialize, Deserialize, PartialEq)]
    #[allow(dead_code)]
    enum Live049 {
        Presence { notebook: String, sheet: Option<String>, viewport: [f32; 4], zoom: f32, laser: Option<[f32; 2]> },
        Stroke { notebook: String, sheet: String, stroke: u64, seq: u32, brush: LiveBrush, samples: Vec<u8>, done: bool },
        Erase { notebook: String, sheet: String, ids: Vec<String>, dabs: Vec<[f32; 3]> },
        Laser { notebook: String, sheet: String, who: String, samples: Vec<[f32; 3]>, down: bool, guest: bool },
        Cancel { notebook: String, sheet: String, stroke: u64 },
        Summon { notebook: String, sheet: String, viewport: [f32; 4], guest: Option<String> },
        Cloud { data: Vec<u8> },
        Guests { guests: Vec<RemoteGuest>, waiting: Vec<RemoteGuest> },
        Relay { guest: String, live: Vec<u8> },
        GuestAct { device: String, act: GuestAct },
        Names { device: String, person: String },
        LaserLook { notebook: String, who: String, colour: u32, size: f32, trail: u8 },
        Lead { notebook: String, guest: Option<String>, on: bool },
        WebShare { notebook: String, id: u64, on: bool, url: String, title: String, w: u32, h: u32, by: String },
        WebWatch { notebook: String, id: u64, on: bool },
        WebFrame { notebook: String, id: u64, seq: u32, w: u32, h: u32, jpeg: Vec<u8> },
        WebInput { notebook: String, id: u64, input: n0te_core::webshare::WebInput },
        Clip { png: Vec<u8> },
        OpenBeside { notebook: String, sheet: String },
        Attend { notebook: String, open: bool },
        Beat,
        Household { devices: Vec<String> },
        WebState { notebook: String, id: u64, typing: bool, field: String, typist: String },
        WebTiles { notebook: String, id: u64, seq: u32, base: u32, w: u32, h: u32, tiles: Vec<n0te_core::webshare::Tile> },
        WebTake { notebook: String, id: u64, tiles: bool },
    }

    #[test]
    fn a_guests_mark_is_new_to_0_49_and_the_rest_still_decodes() {
        use n0te_core::webmark::{MarkKind, WebMark};
        for mark in [WebMark::Draw { stroke: 3, kind: MarkKind::Laser, colour: 0xFFFF_3B30, points: vec![[10.5, 20.0], [11.0, 21.0]], done: true }, WebMark::Clear] {
            let live = Live::WebMark { notebook: "nb".into(), id: 7, mark };
            let bytes = encode(&live);
            assert_eq!(decode::<Live>(&bytes).unwrap(), live);
            assert!(decode::<Live049>(&bytes).is_err(), "a 0.49 peer can't decode it (and ignores it): {live:?}");
        }
        // A kind and a mark's variants travel as their index (new ones only at the end).
        assert_eq!(encode(&MarkKind::Laser), [2]);
        assert_eq!(encode(&WebMark::Clear), [1]);
        // What 0.49 sends still reads the same.
        let take = Live049::WebTake { notebook: "nb".into(), id: 3, tiles: true };
        assert_eq!(decode::<Live>(&encode(&take)).unwrap(), Live::WebTake { notebook: "nb".into(), id: 3, tiles: true });
    }

    /// `Live` as 0.53 knew it (up to `Watch`).
    #[derive(Debug, Serialize, Deserialize, PartialEq)]
    #[allow(dead_code)]
    enum Live053 {
        Presence { notebook: String, sheet: Option<String>, viewport: [f32; 4], zoom: f32, laser: Option<[f32; 2]> },
        Stroke { notebook: String, sheet: String, stroke: u64, seq: u32, brush: LiveBrush, samples: Vec<u8>, done: bool },
        Erase { notebook: String, sheet: String, ids: Vec<String>, dabs: Vec<[f32; 3]> },
        Laser { notebook: String, sheet: String, who: String, samples: Vec<[f32; 3]>, down: bool, guest: bool },
        Cancel { notebook: String, sheet: String, stroke: u64 },
        Summon { notebook: String, sheet: String, viewport: [f32; 4], guest: Option<String> },
        Cloud { data: Vec<u8> },
        Guests { guests: Vec<RemoteGuest>, waiting: Vec<RemoteGuest> },
        Relay { guest: String, live: Vec<u8> },
        GuestAct { device: String, act: GuestAct },
        Names { device: String, person: String },
        LaserLook { notebook: String, who: String, colour: u32, size: f32, trail: u8 },
        Lead { notebook: String, guest: Option<String>, on: bool },
        WebShare { notebook: String, id: u64, on: bool, url: String, title: String, w: u32, h: u32, by: String },
        WebWatch { notebook: String, id: u64, on: bool },
        WebFrame { notebook: String, id: u64, seq: u32, w: u32, h: u32, jpeg: Vec<u8> },
        WebInput { notebook: String, id: u64, input: n0te_core::webshare::WebInput },
        Clip { png: Vec<u8> },
        OpenBeside { notebook: String, sheet: String },
        Attend { notebook: String, open: bool },
        Beat,
        Household { devices: Vec<String> },
        WebState { notebook: String, id: u64, typing: bool, field: String, typist: String },
        WebTiles { notebook: String, id: u64, seq: u32, base: u32, w: u32, h: u32, tiles: Vec<n0te_core::webshare::Tile> },
        WebTake { notebook: String, id: u64, tiles: bool },
        WebMark { notebook: String, id: u64, mark: n0te_core::webmark::WebMark },
        Browser { data: Vec<u8> },
        Watch { watch: n0te_core::video::player::Watch },
    }

    /// pkg G: what own devices tell each other in 1.0 is new to 0.53 (it can't decode it and
    /// ignores it), and everything 0.53 sends still reads the same.
    #[test]
    fn devices_working_together_is_new_to_0_53_and_the_rest_still_decodes() {
        let all = [
            Live::Now { data: br#"{"kind":"tablet"}"#.to_vec() },
            Live::Settings { data: b"{}".to_vec() },
            Live::Knock,
            Live::Rename { name: "Küchen-Tablet".into() },
            Live::OpenAt { notebook: "nb".into(), sheet: "s".into(), viewport: [0.0, 10.0, 300.0, 410.0], zoom: 2.0 },
            Live::Copied { data: encode(&n0te_core::together::Copied { png: vec![1, 2], text: "Analysis".into(), ..Default::default() }) },
            Live::Together { notebook: "nb".into(), mode: BE_MY_PEN, on: true },
        ];
        for live in all {
            let bytes = encode(&live);
            assert_eq!(decode::<Live>(&bytes).unwrap(), live);
            assert!(decode::<Live053>(&bytes).is_err(), "a 0.53 peer can't decode it (and ignores it): {live:?}");
        }
        let browser = Live053::Browser { data: b"{}".to_vec() };
        assert_eq!(decode::<Live>(&encode(&browser)).unwrap(), Live::Browser { data: b"{}".to_vec() });
        let beside = Live053::OpenBeside { notebook: "nb".into(), sheet: "s".into() };
        assert_eq!(decode::<Live>(&encode(&beside)).unwrap(), Live::OpenBeside { notebook: "nb".into(), sheet: "s".into() });
    }

    #[test]
    fn a_shared_web_page_is_new_to_older_peers_and_round_trips() {
        use n0te_core::webshare::{Button, Key, Mods, Phase, WebInput};
        let all = [
            Live::WebShare { notebook: "nb".into(), id: 7, on: true, url: "https://example.org/".into(), title: "Beispiel".into(), w: 1600, h: 2000, by: "Alex".into() },
            Live::WebWatch { notebook: "nb".into(), id: 7, on: true },
            Live::WebFrame { notebook: "nb".into(), id: 7, seq: 3, w: 1280, h: 1600, jpeg: vec![0xFF, 0xD8, 0xFF, 0xD9] },
            Live::WebInput { notebook: "nb".into(), id: 7, input: WebInput::Pointer { phase: Phase::Down, x: 10.5, y: 20.0, button: Button::Left, mods: Mods::NONE } },
            Live::WebInput { notebook: "nb".into(), id: 7, input: WebInput::Key { key: Key::Char('ä'), down: true, mods: Mods { shift: true, ..Mods::NONE } } },
            Live::WebInput { notebook: "nb".into(), id: 7, input: WebInput::Text("Grüße".into()) },
        ];
        for live in all {
            let bytes = encode(&live);
            assert_eq!(decode::<Live>(&bytes).unwrap(), live);
            assert!(decode::<Live047>(&bytes).is_err(), "an older peer can't decode it (and ignores it): {live:?}");
        }
    }
}
