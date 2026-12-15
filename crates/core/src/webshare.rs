//! A web page in n0te's browser pane (Android's WebPane, the desktop apps' web pane), the same
//! on every device: the pane shows the page as pictures ("frames", see [`FrameInfo`]) and takes
//! input as [`WebInput`]: the pane's own mouse, finger, pen and keyboard, and the input of
//! guests the page is shared with. The sync protocol carries these types (postcard), so:
//! new variants go at the END of an enum, fields of a struct are never added or reordered; an
//! old app can't read a newer message and drops it.
//!
//! Coordinates are page pixels (CSS px) from the top left of the page's visible area, never
//! screen or picture pixels: a frame may have more pixels than that (a HiDPI screen), see
//! [`FrameInfo::scale`].
//!
//! Also here: which links stay in the pane and which go to the system ([`is_web`],
//! [`goes_outside`]), as Android's `WebLinks`; and sharing the pane with guests ([`Page`],
//! [`for_guest`], [`frame_size`], [`frame_due`], [`fit`], [`to_page`]: see "Sharing" below).

use serde::{Deserialize, Serialize};

/// Input for the page, in page px (see the module's docs).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum WebInput {
    /// A mouse button, a finger or the pen went down, moved or came up at (`x`, `y`). `Move`
    /// with [`Button::None`] is the mouse hovering.
    Pointer { phase: Phase, x: f32, y: f32, button: Button, mods: Mods },
    /// Scrolling at (`x`, `y`) by (`dx`, `dy`) page px: positive `dy` scrolls down (the page's
    /// content moves up), positive `dx` to the right.
    Wheel { x: f32, y: f32, dx: f32, dy: f32, mods: Mods },
    /// A key that isn't text (Enter, Backspace, the arrows …), or a shortcut ([`Key::Char`] with
    /// Ctrl or Cmd), pressed (`down`) or let go.
    Key { key: Key, down: bool, mods: Mods },
    /// Text typed (from the keyboard, the on-screen keyboard or an input method), put where the
    /// page's caret is.
    Text(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Phase {
    Down,
    Move,
    Up,
}

/// Which button: fingers and the pen are [`Button::Left`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Button {
    #[default]
    None,
    Left,
    Middle,
    Right,
}

/// The modifier keys held (Cmd on the Mac keyboard of an iPad is `meta`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

impl Mods {
    pub const NONE: Mods = Mods { shift: false, ctrl: false, alt: false, meta: false };

    /// Ctrl, Alt or Cmd held: a shortcut rather than typing.
    pub fn command(self) -> bool {
        self.ctrl || self.alt || self.meta
    }
}

/// Keys that aren't text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Key {
    Enter,
    Tab,
    Backspace,
    Delete,
    Escape,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    /// A letter or sign with Ctrl / Alt / Cmd (Ctrl+A …); typed text comes as [`WebInput::Text`].
    Char(char),
}

/// The longest text one [`WebInput::Text`] may bring from a guest.
pub const GUEST_TEXT_MAX: usize = 256;

impl WebInput {
    /// The same input with its position inside a `w` × `h` page px view and sizes that make
    /// sense (no NaN, no scrolling by a mile): what comes from elsewhere is made safe so.
    pub fn clamped(self, w: f32, h: f32) -> WebInput {
        let w = if w.is_finite() { w.max(0.0) } else { 0.0 };
        let h = if h.is_finite() { h.max(0.0) } else { 0.0 };
        let at = |v: f32, max: f32| if v.is_finite() { v.clamp(0.0, max) } else { 0.0 };
        let far = 4.0 * w.max(h).max(100.0);
        let by = |v: f32| if v.is_finite() { v.clamp(-far, far) } else { 0.0 };
        match self {
            WebInput::Pointer { phase, x, y, button, mods } => WebInput::Pointer { phase, x: at(x, w), y: at(y, h), button, mods },
            WebInput::Wheel { x, y, dx, dy, mods } => WebInput::Wheel { x: at(x, w), y: at(y, h), dx: by(dx), dy: by(dy), mods },
            other => other,
        }
    }

    /// Whether a guest with write rights may send this to the owner's page. Since 0.49 guests
    /// type freely: every key and shortcut that stays in the page, but nothing that reaches past
    /// it:
    /// - pointing with the main button (a finger, the pen) or none (hovering): no middle click
    ///   (on Linux it pastes the owner's selection), no right click (the browser's menu);
    /// - scrolling;
    /// - no clipboard: Ctrl/Cmd + V, C, X and Shift+Delete would put the owner's clipboard into
    ///   the page or overwrite it (a guest pastes from their own clipboard, as text);
    /// - no browser: Alt/Cmd + ←/→ and Cmd + [ / ] go back and forward, Ctrl/Cmd + P, S, O, N,
    ///   T, W, Q, R, L, J, H, D print, save, open, reload, open windows, the address, downloads,
    ///   history, bookmarks;
    /// - text without control characters (but line breaks and tabs), at most
    ///   [`GUEST_TEXT_MAX`] characters.
    pub fn guest_safe(&self) -> bool {
        match self {
            WebInput::Pointer { button, .. } => matches!(button, Button::Left | Button::None),
            WebInput::Wheel { .. } => true,
            WebInput::Key { key, mods, .. } => match key {
                Key::Left | Key::Right => !mods.alt && !mods.meta,
                Key::Delete => !mods.shift,
                Key::Char(c) if mods.ctrl || mods.meta => !GUEST_NO_SHORTCUT.contains(&c.to_ascii_lowercase()),
                _ => true,
            },
            WebInput::Text(t) => t.chars().count() <= GUEST_TEXT_MAX && t.chars().all(|c| !c.is_control() || c == '\n' || c == '\t'),
        }
    }
}

/// Letters a guest's Ctrl / Cmd shortcut never has ([`WebInput::guest_safe`]): the clipboard
/// and the browser's own.
const GUEST_NO_SHORTCUT: [char; 17] = ['v', 'c', 'x', 'p', 's', 'o', 'n', 't', 'w', 'q', 'r', 'l', 'j', 'h', 'd', '[', ']'];

/// A guest's text longer than [`GUEST_TEXT_MAX`] (a paste) in pieces that may go one by one.
pub fn text_pieces(text: &str) -> Vec<String> {
    let clean: Vec<char> = text.chars().filter(|c| !c.is_control() || *c == '\n' || *c == '\t').collect();
    clean.chunks(GUEST_TEXT_MAX).map(|c| c.iter().collect()).collect()
}

/// What a frame (a picture of the page) is: its number (counts up with every new picture of
/// the same page view), its size in pixels and how many pixels a page px has (2 on a HiDPI
/// screen): the page's visible area is `width / scale` × `height / scale` page px.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FrameInfo {
    pub seq: u64,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
}

impl FrameInfo {
    /// The page's visible area (page px).
    pub fn page_size(&self) -> (f32, f32) {
        let s = if self.scale > 0.0 { self.scale } else { 1.0 };
        (self.width as f32 / s, self.height as f32 / s)
    }
}

// --- links -----------------------------------------------------------------------------------

/// A web page: shown in the pane (http and https only, never files or programs).
pub fn is_web(url: &str) -> bool {
    let u = url.trim().to_ascii_lowercase();
    u.starts_with("https://") || u.starts_with("http://")
}

/// Handed to the system when a page links to it (mail, phone, maps, the store); anything else
/// that isn't a web page is dropped.
pub fn goes_outside(url: &str) -> bool {
    let u = url.trim().to_ascii_lowercase();
    OUTSIDE.iter().any(|p| u.starts_with(p))
}

const OUTSIDE: [&str; 4] = ["mailto:", "tel:", "geo:", "market:"];

/// What a page makes inside itself (an empty frame, a generated document, a blob): loaded in
/// the pane like a web page, but never asked for from outside (a link in a note or the bar).
pub fn page_internal(url: &str) -> bool {
    let u = url.trim().to_ascii_lowercase();
    u.starts_with("about:") || u.starts_with("data:") || u.starts_with("blob:")
}

/// What the bar shows of an address: the host without "www." (the whole thing if it has none).
pub fn shown(url: &str) -> String {
    let t = url.trim();
    let rest = t.split_once("://").map_or(t, |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
    let host = host.strip_prefix("www.").unwrap_or(host);
    if host.trim().is_empty() { t.to_string() } else { host.to_string() }
}

/// Text for a note or the clipboard: the title, then the address (just the address when the
/// title is it or there is none).
pub fn share_text(title: &str, url: &str) -> String {
    if title.trim().is_empty() || title == url { url.to_string() } else { format!("{title}\n{url}") }
}

// --- the address bar -------------------------------------------------------------------------

/// Where the browser opened from "+" and a new tab start: the search's page (the address bar
/// is ready for typing there).
pub const START: &str = "https://www.google.com/";

/// How many addresses the bar remembers ([`remember`], [`suggest`]).
pub const RECENT_MAX: usize = 50;

/// A web search for `words` (Google; [`crate::browser::Engine::search`] for the one chosen).
pub fn search(words: &str) -> String {
    crate::browser::Engine::Google.search(words)
}

/// Form encoding for a search: letters, digits and `-_.~` as they are, a space as `+`, every
/// other byte as `%XX`.
pub(crate) fn query_text(s: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => {
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    out
}

/// What the address bar opens for what was typed: a web address as it is; a host name with
/// https ("wikipedia.org", "de.wikipedia.org/wiki/Rust"), one on this network with http
/// ("localhost:8080", "192.168.1.5/admin"); anything else a search (also every other kind
/// of address, "file:", "javascript:" …: the bar only ever opens web pages). None for nothing.
/// Searches with Google; [`address_in`] with the search engine chosen.
pub fn address(typed: &str) -> Option<String> {
    address_in(crate::browser::Engine::Google, typed)
}

/// [`address`] searching with `engine`.
pub fn address_in(engine: crate::browser::Engine, typed: &str) -> Option<String> {
    let t = typed.trim();
    if t.is_empty() {
        return None;
    }
    Some(page_of(t).unwrap_or_else(|| engine.search(t)))
}

/// The web page `typed` names (an address, a host, see [`address`]); None for anything to
/// search for.
pub fn page_of(typed: &str) -> Option<String> {
    let t = typed.trim();
    if t.is_empty() || t.contains(char::is_whitespace) {
        return None;
    }
    if is_web(t) {
        return Some(t.to_string());
    }
    let host_port = t.split(['/', '?', '#']).next().unwrap_or("");
    let (host, port) = match host_port.rsplit_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (host_port, None),
    };
    let port_ok = port.is_none_or(|p| !p.is_empty() && p.len() <= 5 && p.bytes().all(|b| b.is_ascii_digit()));
    if port_ok && (host.eq_ignore_ascii_case("localhost") || is_ipv4(host)) {
        return Some(format!("http://{t}"));
    }
    if port_ok && is_domain(host) {
        return Some(format!("https://{t}"));
    }
    None
}

fn is_ipv4(h: &str) -> bool {
    let parts: Vec<&str> = h.split('.').collect();
    parts.len() == 4 && parts.iter().all(|p| !p.is_empty() && p.len() <= 3 && p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u16>().is_ok_and(|n| n <= 255))
}

/// A host name: two labels or more of letters, digits and inner dashes, the last of letters
/// only (a top-level domain, two letters or more).
fn is_domain(h: &str) -> bool {
    let labels: Vec<&str> = h.split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|l| !l.is_empty() && l.len() <= 63 && !l.starts_with('-') && !l.ends_with('-') && l.chars().all(|c| c.is_alphanumeric() || c == '-'))
        && labels.last().is_some_and(|tld| tld.chars().count() >= 2 && tld.chars().all(char::is_alphabetic))
}

/// Web page `url` was opened: first among the recent addresses (once, at most [`RECENT_MAX`]).
/// Only web pages; the search engines' own pages and their result pages aren't kept.
pub fn remember(recent: &mut Vec<String>, url: &str) {
    let u = url.trim();
    if !is_web(u) || u.contains(char::is_whitespace) || crate::browser::is_search_page(u) {
        return;
    }
    recent.retain(|r| r != u);
    recent.insert(0, u.to_string());
    recent.truncate(RECENT_MAX);
}

/// An address as typed ones are compared to it: lower case, without "https://" and "www.".
fn bare(url: &str) -> String {
    let l = url.trim().to_lowercase();
    let rest = l.split_once("://").map_or(l.as_str(), |(_, r)| r);
    rest.strip_prefix("www.").unwrap_or(rest).to_string()
}

/// The recent addresses that fit what is typed, at most `max`: those starting with it
/// ("wiki" → "wikipedia.org/…"), then those holding it, each part most recent first; for
/// nothing typed the most recent ones.
pub fn suggest(recent: &[String], typed: &str, max: usize) -> Vec<String> {
    let t = bare(typed);
    if t.is_empty() {
        return recent.iter().take(max).cloned().collect();
    }
    let starting = recent.iter().filter(|u| bare(u).starts_with(&t));
    let holding = recent.iter().filter(|u| {
        let b = bare(u);
        !b.starts_with(&t) && b.contains(&t)
    });
    starting.chain(holding).take(max).cloned().collect()
}

/// A recent address as the suggestions show it: host and path without "https://", "www." and
/// a lone "/" at the end.
pub fn shown_full(url: &str) -> String {
    let t = url.trim();
    let rest = t.split_once("://").map_or(t, |(_, r)| r);
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    rest.strip_suffix('/').unwrap_or(rest).to_string()
}

// --- sharing with guests -------------------------------------------------------------------
//
// The owner's pane is shared with a notebook's guests as a live picture (sync `Live::WebShare`
// and the variants after it): the owner announces a [`Page`] (its view's size `w` × `h` in the
// page px its input takes: the desktop pane's page px, Android's WebView pixels), pictures go
// at most [`MAX_W`] wide and [`MAX_FPS`] a second while the page changes, guests with write
// rights send [`WebInput`] in those page px ([`to_page`] from a tap on the shown picture), the
// owner's side takes only what [`for_guest`] lets through. While the page moves pictures go
// rough and smaller, once it rests sharp again ([`next_shot`]).

/// Pictures of a shared page are at most this wide (px); the height follows.
pub const MAX_W: u32 = 1280;
/// … and at most this tall.
pub const MAX_H: u32 = 2048;
/// At most this many pictures a second while the page changes (0.48: 10).
pub const MAX_FPS: u32 = 30;
/// Pictures this close together (ms) are a page in motion (scrolling, a video): they go rough
/// ([`Shot::Rough`]: smaller, more compressed, so they keep up), and once it rests this long
/// the last one goes again sharp.
pub const SETTLE_MS: i64 = 250;
/// A rough picture is at most this wide (px) …
pub const ROUGH_W: u32 = 960;
/// … and this JPEG quality.
pub const ROUGH_QUALITY: u8 = 50;
/// A picture at least this often (ms) even if the page didn't say it changed (video, a canvas);
/// one the same as the last isn't sent (the caller compares).
pub const REFRESH_MS: i64 = 2000;
/// JPEG quality of the pictures (0–100).
pub const QUALITY: u8 = 70;
/// A picture at most (bytes): receivers drop larger ones.
pub const MAX_FRAME: usize = 4 << 20;
/// A picture at most this wide and tall (px): receivers drop larger ones before decoding them.
pub const MAX_SIDE: u32 = 4096;

/// Whether a picture that came (`bytes` long, `w` × `h` px as its header says) may be decoded:
/// a guest's defence against an owner sending huge ones.
pub fn frame_ok(w: u32, h: u32, bytes: usize) -> bool {
    w > 0 && h > 0 && w <= MAX_SIDE && h <= MAX_SIDE && bytes <= MAX_FRAME
}

/// A guest's input allowance (the owner's side keeps one per guest): at most [`INPUTS_PER_S`]
/// inputs and [`CHARS_PER_S`] typed characters a second (bursts up to a second's worth of
/// inputs and [`CHARS_BURST`] characters, one text of [`GUEST_TEXT_MAX`] at most); what is more
/// is dropped.
#[derive(Debug, Clone, Copy)]
pub struct Allowance {
    inputs: f32,
    chars: f32,
    at_ms: u64,
}

pub const INPUTS_PER_S: f32 = 120.0;
pub const CHARS_PER_S: f32 = 2000.0;
/// A guest's characters at once at most (a paste of a few pieces).
pub const CHARS_BURST: f32 = 4096.0;

impl Allowance {
    pub fn new(now_ms: u64) -> Allowance {
        Allowance { inputs: INPUTS_PER_S, chars: CHARS_BURST, at_ms: now_ms }
    }

    /// Whether `input` may go now (`now_ms` on a steady clock); takes its share if so.
    pub fn take(&mut self, input: &WebInput, now_ms: u64) -> bool {
        let dt = now_ms.saturating_sub(self.at_ms) as f32 / 1000.0;
        self.at_ms = self.at_ms.max(now_ms);
        self.inputs = (self.inputs + dt * INPUTS_PER_S).min(INPUTS_PER_S);
        self.chars = (self.chars + dt * CHARS_PER_S).min(CHARS_BURST);
        let chars = match input {
            WebInput::Text(t) => t.chars().count() as f32,
            _ => 0.0,
        };
        if self.inputs < 1.0 || chars > self.chars {
            return false;
        }
        self.inputs -= 1.0;
        self.chars -= chars;
        true
    }

    /// Whether one more that isn't text (a mark on the page, core `webmark`) may go now: it
    /// counts as an input; takes its share if so.
    pub fn take_one(&mut self, now_ms: u64) -> bool {
        self.take(&WebInput::Wheel { x: 0.0, y: 0.0, dx: 0.0, dy: 0.0, mods: Mods::NONE }, now_ms)
    }
}

/// A page shared in a notebook: its address and title, the view's size in page px.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Page {
    pub url: String,
    pub title: String,
    pub w: u32,
    pub h: u32,
}

impl Page {
    /// Made safe to show: address and title cut to a sane length, no control characters, a
    /// size of at least 1 × 1 and at most 16384 × 16384.
    pub fn clean(&self) -> Page {
        let cut = |s: &str, n: usize| s.chars().filter(|c| !c.is_control()).take(n).collect::<String>();
        Page { url: cut(&self.url, 2048), title: cut(&self.title, 256), w: self.w.clamp(1, 16384), h: self.h.clamp(1, 16384) }
    }
}

/// A guest's input for a shared page of `w` × `h` page px as the owner takes it: None when a
/// guest may not send it ([`WebInput::guest_safe`]), else inside the page ([`WebInput::clamped`]),
/// pointing and scrolling with Shift at most (Ctrl/Cmd + click opens links elsewhere, Ctrl +
/// wheel zooms the owner's page).
pub fn for_guest(input: WebInput, w: u32, h: u32) -> Option<WebInput> {
    if !input.guest_safe() {
        return None;
    }
    let shift = |m: Mods| Mods { shift: m.shift, ..Mods::NONE };
    Some(match input.clamped(w.max(1) as f32 - 1.0, h.max(1) as f32 - 1.0) {
        WebInput::Pointer { phase, x, y, button, mods } => WebInput::Pointer { phase, x, y, button, mods: shift(mods) },
        WebInput::Wheel { x, y, dx, dy, mods } => WebInput::Wheel { x, y, dx, dy, mods: shift(mods) },
        other => other,
    })
}

/// The size of the picture of a `w` × `h` page view: as it is, or scaled down (keeping its
/// shape) to at most [`MAX_W`] × [`MAX_H`]; at least 1 × 1.
pub fn frame_size(w: u32, h: u32) -> (u32, u32) {
    let (w, h) = (w.max(1), h.max(1));
    let k = (MAX_W as f64 / w as f64).min(MAX_H as f64 / h as f64).min(1.0);
    (((w as f64 * k).round() as u32).max(1), ((h as f64 * k).round() as u32).max(1))
}

/// Whether the next picture is due: not while the last is still being made or sent (`busy`),
/// the first at once, then when the page changed (`dirty`) and 1 / [`MAX_FPS`] s went by, or
/// [`REFRESH_MS`] went by anyway. `since_ms`: since the last picture went (negative: none yet).
pub fn frame_due(since_ms: i64, dirty: bool, busy: bool) -> bool {
    next_shot(since_ms, dirty, busy, false).is_some()
}

/// How the next picture goes: rough while the page moves, sharp otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shot {
    /// At most [`ROUGH_W`] wide, JPEG quality [`ROUGH_QUALITY`]: keeps up while it moves.
    Rough,
    /// At most [`MAX_W`] wide, JPEG quality [`QUALITY`].
    Sharp,
}

/// The next picture, if one is due ([`frame_due`]), and how: a change that comes within
/// [`SETTLE_MS`] of the last picture is motion and goes [`Shot::Rough`], one after a pause goes
/// sharp; when the last went rough (`rough_last`) and the page rested [`SETTLE_MS`], the same
/// picture goes once more sharp.
pub fn next_shot(since_ms: i64, dirty: bool, busy: bool, rough_last: bool) -> Option<Shot> {
    if busy {
        return None;
    }
    if since_ms < 0 {
        return Some(Shot::Sharp);
    }
    if dirty && since_ms >= 1000 / MAX_FPS as i64 {
        return Some(if since_ms < SETTLE_MS { Shot::Rough } else { Shot::Sharp });
    }
    ((rough_last && since_ms >= SETTLE_MS) || since_ms >= REFRESH_MS).then_some(Shot::Sharp)
}

/// The size of a picture of a `w` × `h` page view as it goes ([`frame_size`] when sharp, at most
/// [`ROUGH_W`] wide when rough).
pub fn shot_size(w: u32, h: u32, shot: Shot) -> (u32, u32) {
    let (fw, fh) = frame_size(w, h);
    match shot {
        Shot::Sharp => (fw, fh),
        Shot::Rough if fw > ROUGH_W => (ROUGH_W, ((fh as f64 * ROUGH_W as f64 / fw as f64).round() as u32).max(1)),
        Shot::Rough => (fw, fh),
    }
}

/// The JPEG quality of a picture as it goes.
pub fn shot_quality(shot: Shot) -> u8 {
    match shot {
        Shot::Sharp => QUALITY,
        Shot::Rough => ROUGH_QUALITY,
    }
}

// --- only the changed parts -----------------------------------------------------------------
//
// Between whole pictures the owner sends only what changed (0.49, to guests that take it): the
// parts of the picture on a grid of [`TILE`] px that differ from the last one, neighbours merged
// into rectangles, each a JPEG ([`Tile`]); a picture where much changed (scrolling) goes whole.

/// A changed part of a picture: a JPEG of `w` × `h` px to paint at (`x`, `y`) (picture px).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tile {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub jpeg: Vec<u8>,
}

/// The grid changed parts are found on (px; JPEG's blocks fit it).
pub const TILE: u32 = 32;
/// A picture with more than this share of it changed goes whole.
pub const TILES_SHARE: f32 = 0.4;
/// At most this many changed parts in one picture (else it goes whole).
pub const MAX_TILES: usize = 96;

/// The parts of a `w` × `h` picture (rows of `bpp` bytes a px, top to bottom) that differ
/// between `old` and `new`: rectangles (x, y, w, h) on a grid of [`TILE`] px, neighbours
/// merged (runs along a row, then the same run in the rows below). Empty: nothing changed;
/// None: better sent whole (more than [`TILES_SHARE`] changed, more than [`MAX_TILES`] parts, or
/// the two aren't pictures of that size).
pub fn changed_parts(old: &[u8], new: &[u8], w: u32, h: u32, bpp: usize) -> Option<Vec<[u32; 4]>> {
    let (wu, hu) = (w as usize, h as usize);
    if w == 0 || h == 0 || old.len() != wu * hu * bpp || new.len() != old.len() {
        return None;
    }
    let (gw, gh) = (w.div_ceil(TILE) as usize, h.div_ceil(TILE) as usize);
    let mut changed = vec![false; gw * gh];
    let t = TILE as usize;
    for y in 0..hu {
        let row = y * wu * bpp;
        let g = y / t * gw;
        for gx in 0..gw {
            if changed[g + gx] {
                continue;
            }
            let (a, b) = (row + gx * t * bpp, row + ((gx + 1) * t).min(wu) * bpp);
            if old[a..b] != new[a..b] {
                changed[g + gx] = true;
            }
        }
    }
    // Runs along each grid row, then a run continues downwards while the row below has the same.
    let mut done: Vec<[usize; 4]> = Vec::new();
    let mut open: Vec<[usize; 4]> = Vec::new();
    let mut area = 0usize;
    for gy in 0..gh {
        let mut runs: Vec<(usize, usize)> = Vec::new();
        let mut gx = 0;
        while gx < gw {
            if changed[gy * gw + gx] {
                let start = gx;
                while gx < gw && changed[gy * gw + gx] {
                    gx += 1;
                }
                runs.push((start, gx));
            } else {
                gx += 1;
            }
        }
        let mut next: Vec<[usize; 4]> = Vec::new();
        for (a, b) in runs {
            area += b - a;
            match open.iter().position(|r| r[0] == a && r[2] == b) {
                Some(i) => {
                    let mut r = open.swap_remove(i);
                    r[3] = gy + 1;
                    next.push(r);
                }
                None => next.push([a, gy, b, gy + 1]),
            }
        }
        done.append(&mut open);
        open = next;
        if done.len() + open.len() > MAX_TILES {
            return None;
        }
    }
    done.append(&mut open);
    if area as f32 > TILES_SHARE * (gw * gh) as f32 {
        return None;
    }
    let px = |g: usize, max: u32| ((g * t) as u32).min(max);
    Some(done.into_iter().map(|[x0, y0, x1, y1]| [px(x0, w), px(y0, h), px(x1, w) - px(x0, w), px(y1, h) - px(y0, h)]).collect())
}

/// Whether changed parts that came for a `w` × `h` picture may be painted: inside it, not too
/// many, not too many bytes (a guest's defence against an owner sending nonsense).
pub fn tiles_ok(tiles: &[Tile], w: u32, h: u32) -> bool {
    tiles.len() <= MAX_TILES
        && tiles.iter().map(|t| t.jpeg.len()).sum::<usize>() <= MAX_FRAME
        && tiles.iter().all(|t| t.w > 0 && t.h > 0 && t.x.checked_add(t.w).is_some_and(|r| r <= w) && t.y.checked_add(t.h).is_some_and(|b| b <= h))
}

/// Where a `pic_w` × `pic_h` picture shows in a `room_w` × `room_h` room: as large as fits,
/// whole, in the middle (x, y, w, h).
pub fn fit(pic_w: f32, pic_h: f32, room_w: f32, room_h: f32) -> [f32; 4] {
    if pic_w <= 0.0 || pic_h <= 0.0 || room_w <= 0.0 || room_h <= 0.0 {
        return [0.0; 4];
    }
    let k = (room_w / pic_w).min(room_h / pic_h);
    let (w, h) = (pic_w * k, pic_h * k);
    [(room_w - w) / 2.0, (room_h - h) / 2.0, w, h]
}

/// A point (`x`, `y`) on the picture shown at `shown` (x, y, w, h, as [`fit`] gives) on the page
/// of `page_w` × `page_h` page px (not clamped: the owner's side does that).
pub fn to_page(x: f32, y: f32, shown: [f32; 4], page_w: u32, page_h: u32) -> [f32; 2] {
    let [sx, sy, sw, sh] = shown;
    if sw <= 0.0 || sh <= 0.0 {
        return [0.0, 0.0];
    }
    [(x - sx) / sw * page_w as f32, (y - sy) / sh * page_h as f32]
}

/// Whether (`x`, `y`) is on the picture shown at `shown`.
pub fn inside(x: f32, y: f32, shown: [f32; 4]) -> bool {
    let [sx, sy, sw, sh] = shown;
    x >= sx && y >= sy && x < sx + sw && y < sy + sh
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Base64 (standard, with padding): how pictures travel in the sync service's JSON lines.
pub fn base64(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// [`base64`] read back (None if it isn't).
pub fn unbase64(text: &str) -> Option<Vec<u8>> {
    let s = text.trim_end_matches('=').as_bytes();
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for &b in s {
        let v = B64.iter().position(|&x| x == b)? as u32;
        acc = acc << 6 | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits & 0xFF) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_pages_stay_and_mail_phone_maps_store_go_outside() {
        assert!(is_web("https://example.org/a"));
        assert!(is_web("  HTTP://example.org"));
        for u in ["file:///etc/passwd", "javascript:alert(1)", "ftp://x", "n0te://invite/x", "mailto:a@b.c", "intent://x"] {
            assert!(!is_web(u), "{u}");
        }
        for u in ["mailto:a@b.c", "TEL:+49123", "geo:1,2", "market://details?id=x"] {
            assert!(goes_outside(u), "{u}");
        }
        for u in ["file:///x", "https://x", "javascript:void(0)", "zoommtg://x"] {
            assert!(!goes_outside(u), "{u}");
        }
        assert!(page_internal("about:blank") && page_internal("data:text/html,x") && page_internal("blob:https://x/1"));
        assert!(!page_internal("https://x") && !page_internal("file:///x"));
    }

    #[test]
    fn the_bar_shows_the_host_and_notes_get_title_and_address() {
        assert_eq!(shown("https://www.example.org/path?q=1#x"), "example.org");
        assert_eq!(shown("http://user:pw@host.de:8080/x"), "host.de:8080");
        assert_eq!(shown("https://de.wikipedia.org"), "de.wikipedia.org");
        assert_eq!(shown("about:blank"), "about:blank");
        assert_eq!(share_text("Titel", "https://x.de"), "Titel\nhttps://x.de");
        assert_eq!(share_text("https://x.de", "https://x.de"), "https://x.de");
        assert_eq!(share_text(" ", "https://x.de"), "https://x.de");
    }

    #[test]
    fn the_address_bar_opens_addresses_and_searches_for_the_rest() {
        assert_eq!(address("https://example.org/a?b=1").as_deref(), Some("https://example.org/a?b=1"));
        assert_eq!(address("  wikipedia.org ").as_deref(), Some("https://wikipedia.org"));
        assert_eq!(address("de.wikipedia.org/wiki/Rust").as_deref(), Some("https://de.wikipedia.org/wiki/Rust"));
        assert_eq!(address("münchen.de").as_deref(), Some("https://münchen.de"));
        assert_eq!(address("example.org:8443/x").as_deref(), Some("https://example.org:8443/x"));
        assert_eq!(address("localhost:8080").as_deref(), Some("http://localhost:8080"));
        assert_eq!(address("192.168.1.5/admin").as_deref(), Some("http://192.168.1.5/admin"));
        assert_eq!(address("rust lernen").as_deref(), Some("https://www.google.com/search?q=rust+lernen"));
        assert_eq!(address("c++ & ä?").as_deref(), Some("https://www.google.com/search?q=c%2B%2B+%26+%C3%A4%3F"));
        assert_eq!(address("hallo").as_deref(), Some("https://www.google.com/search?q=hallo"));
        // Never anything but a web page: other kinds of address are searched for.
        for t in ["javascript:alert(1)", "file:///etc/passwd", "about:blank", "data:text/html,x", "3.5", "e.g.", "-a.de", "999.1.1.1", "x.d3"] {
            let a = address(t).unwrap();
            assert!(a.starts_with("https://www.google.com/search?q="), "{t} → {a}");
        }
        assert_eq!(address("https://a b.de").as_deref(), Some("https://www.google.com/search?q=https%3A%2F%2Fa+b.de"));
        assert_eq!(address("   "), None);
        assert!(is_web(START) && is_web(&search("x")));
    }

    #[test]
    fn the_bar_remembers_pages_and_suggests_the_ones_that_fit() {
        let mut recent = Vec::new();
        for u in ["https://de.wikipedia.org/wiki/Rust", "https://www.youtube.com/", "https://moodle.uni.de/course/5", START, "https://www.google.com/search?q=x", "javascript:x", "https://a b"] {
            remember(&mut recent, u);
        }
        assert_eq!(recent, ["https://moodle.uni.de/course/5", "https://www.youtube.com/", "https://de.wikipedia.org/wiki/Rust"]);
        // Again: first, once.
        remember(&mut recent, "https://de.wikipedia.org/wiki/Rust");
        assert_eq!(recent[0], "https://de.wikipedia.org/wiki/Rust");
        assert_eq!(recent.len(), 3);
        assert_eq!(suggest(&recent, "YOU", 6), ["https://www.youtube.com/"]);
        assert_eq!(suggest(&recent, "https://www.you", 6), ["https://www.youtube.com/"]);
        // Starting with it before holding it.
        assert_eq!(suggest(&recent, "de", 6), ["https://de.wikipedia.org/wiki/Rust", "https://moodle.uni.de/course/5"]);
        assert_eq!(suggest(&recent, "", 2), ["https://de.wikipedia.org/wiki/Rust", "https://moodle.uni.de/course/5"]);
        assert!(suggest(&recent, "zzz", 6).is_empty());
        for i in 0..80 {
            remember(&mut recent, &format!("https://x{i}.de"));
        }
        assert_eq!(recent.len(), RECENT_MAX);
        assert_eq!(recent[0], "https://x79.de");
        assert_eq!(shown_full("https://www.youtube.com/"), "youtube.com");
        assert_eq!(shown_full("https://de.wikipedia.org/wiki/Rust"), "de.wikipedia.org/wiki/Rust");
    }

    #[test]
    fn input_from_elsewhere_is_clamped_into_the_view() {
        let p = WebInput::Pointer { phase: Phase::Down, x: -5.0, y: 9999.0, button: Button::Left, mods: Mods::NONE }.clamped(800.0, 600.0);
        assert_eq!(p, WebInput::Pointer { phase: Phase::Down, x: 0.0, y: 600.0, button: Button::Left, mods: Mods::NONE });
        let w = WebInput::Wheel { x: f32::NAN, y: 10.0, dx: f32::INFINITY, dy: 1e9, mods: Mods::NONE }.clamped(800.0, 600.0);
        let WebInput::Wheel { x, dx, dy, .. } = w else { panic!() };
        assert_eq!(x, 0.0);
        assert_eq!(dx, 0.0);
        assert_eq!(dy, 3200.0);
        assert_eq!(WebInput::Text("hi".into()).clamped(1.0, 1.0), WebInput::Text("hi".into()));
    }

    #[test]
    fn guests_cant_reach_past_the_page() {
        let key = |c: char, ctrl: bool| WebInput::Key { key: Key::Char(c), down: true, mods: Mods { ctrl, ..Mods::NONE } };
        assert!(!key('v', true).guest_safe(), "paste would hand them the owner's clipboard");
        assert!(!key('c', true).guest_safe() && !key('p', true).guest_safe() && !key('s', true).guest_safe());
        assert!(key('a', true).guest_safe() && key('Z', true).guest_safe() && key('b', true).guest_safe(), "editing shortcuts are fine");
        assert!(WebInput::Key { key: Key::Enter, down: true, mods: Mods::NONE }.guest_safe());
        assert!(!WebInput::Key { key: Key::Left, down: true, mods: Mods { alt: true, ..Mods::NONE } }.guest_safe(), "Alt+← is the browser's back");
        assert!(WebInput::Text("Grüße\n".into()).guest_safe());
        assert!(!WebInput::Text("a\u{1b}[2J".into()).guest_safe());
        assert!(!WebInput::Text("x".repeat(GUEST_TEXT_MAX + 1)).guest_safe());
        assert!(WebInput::Wheel { x: 1.0, y: 1.0, dx: 0.0, dy: 3.0, mods: Mods::NONE }.guest_safe());
    }

    #[test]
    fn a_long_paste_goes_in_pieces_without_control_characters() {
        let t = format!("{}\u{1b}\n{}", "a".repeat(300), "b".repeat(10));
        let p = text_pieces(&t);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].chars().count(), GUEST_TEXT_MAX);
        assert!(p.iter().all(|x| WebInput::Text(x.clone()).guest_safe()));
        assert_eq!(p.concat(), format!("{}\n{}", "a".repeat(300), "b".repeat(10)));
        assert!(text_pieces("").is_empty());
    }

    #[test]
    fn a_frame_knows_its_page_size() {
        assert_eq!(FrameInfo { seq: 1, width: 1600, height: 1200, scale: 2.0 }.page_size(), (800.0, 600.0));
        assert_eq!(FrameInfo { seq: 1, width: 10, height: 20, scale: 0.0 }.page_size(), (10.0, 20.0));
    }

    #[test]
    fn a_guests_input_is_taken_inside_the_shared_page_or_not_at_all() {
        let tap = |x: f32, y: f32| WebInput::Pointer { phase: Phase::Down, x, y, button: Button::Left, mods: Mods::NONE };
        assert_eq!(for_guest(tap(5000.0, -3.0), 800, 600), Some(tap(799.0, 0.0)));
        assert_eq!(for_guest(tap(f32::NAN, 3.0), 800, 600), Some(tap(0.0, 3.0)));
        assert_eq!(for_guest(WebInput::Key { key: Key::Char('v'), down: true, mods: Mods { ctrl: true, ..Mods::NONE } }, 800, 600), None);
        assert_eq!(for_guest(WebInput::Text("ok".into()), 0, 0), Some(WebInput::Text("ok".into())));
    }

    #[test]
    fn guests_click_only_with_the_main_button_and_type_freely_but_not_past_the_page() {
        let click = |button: Button| WebInput::Pointer { phase: Phase::Down, x: 1.0, y: 1.0, button, mods: Mods::NONE };
        assert!(click(Button::Left).guest_safe() && click(Button::None).guest_safe());
        assert!(!click(Button::Middle).guest_safe(), "a middle click pastes the owner's selection on Linux");
        assert!(!click(Button::Right).guest_safe(), "no browser menu");
        let key = |key: Key, mods: Mods| WebInput::Key { key, down: true, mods };
        let (shift, ctrl, alt, meta) = (Mods { shift: true, ..Mods::NONE }, Mods { ctrl: true, ..Mods::NONE }, Mods { alt: true, ..Mods::NONE }, Mods { meta: true, ..Mods::NONE });
        let both = Mods { shift: true, ctrl: true, ..Mods::NONE };
        // Moving and selecting with any modifier, but never back or forward (Alt/Cmd + ←/→).
        for k in [Key::Up, Key::Down, Key::Home, Key::End, Key::PageUp, Key::PageDown] {
            for m in [Mods::NONE, shift, ctrl, both, alt, meta] {
                assert!(key(k, m).guest_safe(), "{k:?} {m:?}");
            }
        }
        for k in [Key::Left, Key::Right] {
            assert!(key(k, both).guest_safe() && !key(k, alt).guest_safe() && !key(k, meta).guest_safe(), "{k:?}");
        }
        // Editing keys with modifiers too (Ctrl+Backspace deletes a word), but Shift+Delete cuts.
        for k in [Key::Backspace, Key::Delete, Key::Enter, Key::Tab, Key::Escape] {
            for m in [Mods::NONE, ctrl, alt, both] {
                assert!(key(k, m).guest_safe() || (k == Key::Delete && m.shift), "{k:?} {m:?}");
            }
        }
        assert!(!key(Key::Delete, shift).guest_safe(), "Shift+Delete cuts into the owner's clipboard");
        assert!(key(Key::Tab, shift).guest_safe() && key(Key::Enter, shift).guest_safe());
        // Shortcuts: editing ones yes, the clipboard's and the browser's no.
        for c in ['a', 'z', 'y', 'b', 'i', 'u', 'k', 'e', 'f', 'g', '1'] {
            assert!(key(Key::Char(c), ctrl).guest_safe() && key(Key::Char(c), meta).guest_safe() && key(Key::Char(c), both).guest_safe(), "{c}");
        }
        for c in ['v', 'c', 'x', 'p', 's', 'o', 'w', 't', 'n', 'l', 'r', 'q', 'V'] {
            assert!(!key(Key::Char(c), ctrl).guest_safe() && !key(Key::Char(c), meta).guest_safe(), "{c}");
        }
        assert!(key(Key::Char('a'), Mods::NONE).guest_safe() && key(Key::Char('x'), alt).guest_safe(), "no Ctrl/Cmd: no browser shortcut");
        // The owner's side keeps Shift on a click, nothing else.
        let ctrl_click = WebInput::Pointer { phase: Phase::Down, x: 1.0, y: 1.0, button: Button::Left, mods: Mods { shift: true, ctrl: true, meta: true, ..Mods::NONE } };
        assert_eq!(for_guest(ctrl_click, 10, 10), Some(WebInput::Pointer { phase: Phase::Down, x: 1.0, y: 1.0, button: Button::Left, mods: shift }));
        assert_eq!(for_guest(click(Button::Middle), 10, 10), None);
        assert!(!WebInput::Text("x".repeat(GUEST_TEXT_MAX + 1)).guest_safe() && WebInput::Text("x".repeat(GUEST_TEXT_MAX)).guest_safe());
    }

    #[test]
    fn a_guest_sends_at_most_120_inputs_and_2000_characters_a_second() {
        let tap = WebInput::Pointer { phase: Phase::Move, x: 1.0, y: 1.0, button: Button::Left, mods: Mods::NONE };
        let mut a = Allowance::new(1000);
        let went = (0..400).filter(|_| a.take(&tap, 1000)).count();
        assert_eq!(went, 120, "a second's worth at once, the rest dropped");
        assert!(!a.take(&tap, 1005));
        assert!(a.take(&tap, 1010), "it comes back over time");
        let mut a = Allowance::new(0);
        let piece = WebInput::Text("x".repeat(GUEST_TEXT_MAX));
        assert_eq!((0..20).filter(|_| a.take(&piece, 0)).count(), 16, "a paste of 4096 characters at once");
        assert!(!a.take(&WebInput::Text("x".repeat(10)), 1), "then the characters are spent");
        assert!(a.take(&WebInput::Text("x".repeat(200)), 101), "a tenth of a second later: two hundred");
        assert!(!a.take(&WebInput::Text("x".repeat(200)), 102));
    }

    #[test]
    fn a_picture_too_large_is_not_decoded() {
        assert!(frame_ok(1280, 800, 200_000));
        assert!(frame_ok(MAX_SIDE, MAX_SIDE, MAX_FRAME));
        assert!(!frame_ok(MAX_SIDE + 1, 10, 1000) && !frame_ok(10, 60_000, 1000) && !frame_ok(0, 10, 10));
        assert!(!frame_ok(100, 100, MAX_FRAME + 1));
    }

    #[test]
    fn pictures_are_at_most_1280_wide_and_thirty_a_second_while_the_page_changes() {
        assert_eq!(frame_size(800, 1200), (800, 1200));
        assert_eq!(frame_size(2560, 1600), (1280, 800));
        assert_eq!(frame_size(1000, 9000), (228, 2048));
        assert_eq!(frame_size(0, 0), (1, 1));
        assert!(frame_due(-1, false, false), "the first at once");
        assert!(!frame_due(-1, true, true), "not while one is on its way");
        assert!(!frame_due(20, true, false), "at most thirty a second");
        assert!(frame_due(34, true, false));
        assert!(!frame_due(1500, false, false), "unchanged: not yet");
        assert!(frame_due(REFRESH_MS, false, false), "but now and then anyway");
    }

    #[test]
    fn a_moving_page_goes_rough_and_once_it_rests_sharp_again() {
        assert_eq!(next_shot(-1, true, false, false), Some(Shot::Sharp), "the first sharp");
        assert_eq!(next_shot(40, true, false, false), Some(Shot::Rough), "changes in quick succession: motion");
        assert_eq!(next_shot(10, true, false, false), None, "not faster than thirty a second");
        assert_eq!(next_shot(600, true, false, false), Some(Shot::Sharp), "a change after a pause: sharp at once");
        assert_eq!(next_shot(100, false, false, true), None, "still moving maybe");
        assert_eq!(next_shot(SETTLE_MS, false, false, true), Some(Shot::Sharp), "rested: the last one again, sharp");
        assert_eq!(next_shot(SETTLE_MS, false, false, false), None, "already sharp");
        assert_eq!(next_shot(SETTLE_MS, true, true, true), None, "busy");
        assert_eq!(shot_size(2560, 1600, Shot::Sharp), (1280, 800));
        assert_eq!(shot_size(2560, 1600, Shot::Rough), (960, 600));
        assert_eq!(shot_size(800, 600, Shot::Rough), (800, 600), "small ones stay");
        assert!(shot_quality(Shot::Rough) < shot_quality(Shot::Sharp));
    }

    #[test]
    fn only_the_changed_parts_go_merged_into_rectangles() {
        let (w, h) = (200u32, 100u32);
        let old = vec![255u8; (w * h * 3) as usize];
        let mut new = old.clone();
        let mut dot = |x: u32, y: u32| {
            let i = ((y * w + x) * 3) as usize;
            new[i] = 0;
        };
        assert_eq!(changed_parts(&old, &old, w, h, 3), Some(vec![]), "nothing changed");
        // A glyph typed at (40, 10) and its neighbour block: one rectangle of two blocks.
        dot(40, 10);
        dot(70, 12);
        // A caret further down, spanning two grid rows: one rectangle two blocks tall.
        dot(150, 31);
        dot(150, 32);
        let mut parts = changed_parts(&old, &new, w, h, 3).unwrap();
        parts.sort();
        assert_eq!(parts, vec![[32, 0, 64, 32], [128, 0, 32, 64]]);
        // The edge: a block cut by the picture's border is as wide as what is left of it.
        let mut edge = old.clone();
        edge[((99 * w + 199) * 3) as usize] = 1;
        assert_eq!(changed_parts(&old, &edge, w, h, 3), Some(vec![[192, 96, 8, 4]]));
        // Much changed: whole; another size: whole.
        let dark = vec![0u8; old.len()];
        assert_eq!(changed_parts(&old, &dark, w, h, 3), None);
        assert_eq!(changed_parts(&old, &old[3..], w, h, 3), None);
    }

    #[test]
    fn changed_parts_from_elsewhere_are_painted_only_inside_the_picture() {
        let t = |x, y, w, h| Tile { x, y, w, h, jpeg: vec![0xFF, 0xD8] };
        assert!(tiles_ok(&[t(0, 0, 32, 32), t(96, 64, 4, 36)], 100, 100));
        assert!(!tiles_ok(&[t(90, 0, 32, 32)], 100, 100), "past the right edge");
        assert!(!tiles_ok(&[t(0, 0, 0, 32)], 100, 100), "empty");
        assert!(!tiles_ok(&[t(u32::MAX, 0, 2, 2)], 100, 100), "overflowing");
        assert!(!tiles_ok(&vec![t(0, 0, 1, 1); MAX_TILES + 1], 100, 100), "too many");
    }

    #[test]
    fn a_tap_on_the_picture_lands_where_it_is_on_the_page() {
        // A 1280 × 800 picture of a 2560 × 1600 page in a 640 × 600 room: 640 × 400, centred.
        let shown = fit(1280.0, 800.0, 640.0, 600.0);
        assert_eq!(shown, [0.0, 100.0, 640.0, 400.0]);
        assert_eq!(to_page(320.0, 300.0, shown, 2560, 1600), [1280.0, 800.0]);
        assert_eq!(to_page(0.0, 100.0, shown, 2560, 1600), [0.0, 0.0]);
        assert!(inside(320.0, 300.0, shown));
        assert!(!inside(320.0, 50.0, shown), "in the band above the picture");
        // Upright: bands at the sides.
        assert_eq!(fit(100.0, 200.0, 400.0, 200.0), [150.0, 0.0, 100.0, 200.0]);
        assert_eq!(fit(0.0, 10.0, 400.0, 200.0), [0.0; 4]);
        assert_eq!(to_page(5.0, 5.0, [0.0; 4], 10, 10), [0.0, 0.0]);
    }

    #[test]
    fn base64_round_trips_and_refuses_what_isnt() {
        for n in 0..70usize {
            let data: Vec<u8> = (0..n).map(|i| (i * 37 + n) as u8).collect();
            assert_eq!(unbase64(&base64(&data)).as_deref(), Some(&data[..]), "{n}");
        }
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(unbase64("TWE="), Some(b"Ma".to_vec()));
        assert_eq!(unbase64("no spaces!"), None);
    }

    #[test]
    fn a_page_is_made_safe_to_show() {
        let p = Page { url: format!("https://x.org/{}", "a".repeat(5000)), title: "Titel\u{0}\n".into(), w: 0, h: 99999 }.clean();
        assert_eq!(p.url.chars().count(), 2048);
        assert_eq!(p.title, "Titel");
        assert_eq!((p.w, p.h), (1, 16384));
    }
}
