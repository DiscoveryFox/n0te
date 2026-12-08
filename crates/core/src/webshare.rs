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

    /// Whether a guest with write rights may send this to the owner's page (a whitelist):
    /// - pointing with the main button (a finger, the pen) or none (hovering): no middle click
    ///   (on Linux it pastes the owner's selection), no right click (the browser's menu);
    /// - scrolling;
    /// - the arrows, Home/End, PageUp/PageDown, also with Shift and/or Ctrl (selecting, moving
    ///   by words); Backspace, Delete, Enter, Tab, Escape without any modifier (Shift+Delete
    ///   cuts, Shift+Insert pastes: no other key and no other combination);
    /// - Ctrl/Cmd + A, Z, Y (select all, undo, redo; with Shift too) and no other shortcut:
    ///   paste would put the owner's clipboard into the page, copy/cut overwrite it,
    ///   Ctrl+P/S/O … open the browser's dialogs;
    /// - text without control characters (but line breaks and tabs), at most
    ///   [`GUEST_TEXT_MAX`] characters.
    pub fn guest_safe(&self) -> bool {
        let moving = |m: &Mods| !m.alt && !m.meta;
        let plain = |m: &Mods| *m == Mods::NONE;
        match self {
            WebInput::Pointer { button, .. } => matches!(button, Button::Left | Button::None),
            WebInput::Wheel { .. } => true,
            WebInput::Key { key, mods, .. } => match key {
                Key::Left | Key::Right | Key::Up | Key::Down | Key::Home | Key::End | Key::PageUp | Key::PageDown => moving(mods),
                Key::Backspace | Key::Delete | Key::Enter | Key::Tab | Key::Escape => plain(mods),
                Key::Char(c) => !mods.alt && (mods.ctrl || mods.meta) && matches!(c.to_ascii_lowercase(), 'a' | 'z' | 'y'),
            },
            WebInput::Text(t) => t.chars().count() <= GUEST_TEXT_MAX && t.chars().all(|c| !c.is_control() || c == '\n' || c == '\t'),
        }
    }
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

// --- sharing with guests -------------------------------------------------------------------
//
// The owner's pane is shared with a notebook's guests as a live picture (sync `Live::WebShare`
// and the variants after it): the owner announces a [`Page`] (its view's size `w` × `h` in the
// page px its input takes: the desktop pane's page px, Android's WebView pixels), pictures go
// at most [`MAX_W`] wide and [`MAX_FPS`] a second while the page changes, guests with write
// rights send [`WebInput`] in those page px ([`to_page`] from a tap on the shown picture), the
// owner's side takes only what [`for_guest`] lets through.

/// Pictures of a shared page are at most this wide (px); the height follows.
pub const MAX_W: u32 = 1280;
/// … and at most this tall.
pub const MAX_H: u32 = 2048;
/// At most this many pictures a second while the page changes.
pub const MAX_FPS: u32 = 10;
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
/// inputs and [`CHARS_PER_S`] typed characters a second (bursts up to a second's worth, one
/// text of [`GUEST_TEXT_MAX`] at most); what is more is dropped.
#[derive(Debug, Clone, Copy)]
pub struct Allowance {
    inputs: f32,
    chars: f32,
    at_ms: u64,
}

pub const INPUTS_PER_S: f32 = 60.0;
pub const CHARS_PER_S: f32 = 200.0;

impl Allowance {
    pub fn new(now_ms: u64) -> Allowance {
        Allowance { inputs: INPUTS_PER_S, chars: GUEST_TEXT_MAX as f32, at_ms: now_ms }
    }

    /// Whether `input` may go now (`now_ms` on a steady clock); takes its share if so.
    pub fn take(&mut self, input: &WebInput, now_ms: u64) -> bool {
        let dt = now_ms.saturating_sub(self.at_ms) as f32 / 1000.0;
        self.at_ms = self.at_ms.max(now_ms);
        self.inputs = (self.inputs + dt * INPUTS_PER_S).min(INPUTS_PER_S);
        self.chars = (self.chars + dt * CHARS_PER_S).min(GUEST_TEXT_MAX as f32);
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
    if busy {
        return false;
    }
    since_ms < 0 || (dirty && since_ms >= 1000 / MAX_FPS as i64) || since_ms >= REFRESH_MS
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
        assert!(key('a', true).guest_safe() && key('Z', true).guest_safe());
        assert!(WebInput::Key { key: Key::Enter, down: true, mods: Mods::NONE }.guest_safe());
        assert!(!WebInput::Key { key: Key::Left, down: true, mods: Mods { alt: true, ..Mods::NONE } }.guest_safe(), "Alt+← is the browser's back");
        assert!(WebInput::Text("Grüße\n".into()).guest_safe());
        assert!(!WebInput::Text("a\u{1b}[2J".into()).guest_safe());
        assert!(!WebInput::Text("x".repeat(GUEST_TEXT_MAX + 1)).guest_safe());
        assert!(WebInput::Wheel { x: 1.0, y: 1.0, dx: 0.0, dy: 3.0, mods: Mods::NONE }.guest_safe());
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
    fn guests_click_only_with_the_main_button_and_use_only_the_whitelisted_keys() {
        let click = |button: Button| WebInput::Pointer { phase: Phase::Down, x: 1.0, y: 1.0, button, mods: Mods::NONE };
        assert!(click(Button::Left).guest_safe() && click(Button::None).guest_safe());
        assert!(!click(Button::Middle).guest_safe(), "a middle click pastes the owner's selection on Linux");
        assert!(!click(Button::Right).guest_safe(), "no browser menu");
        let key = |key: Key, mods: Mods| WebInput::Key { key, down: true, mods };
        let (shift, ctrl, alt, meta) = (Mods { shift: true, ..Mods::NONE }, Mods { ctrl: true, ..Mods::NONE }, Mods { alt: true, ..Mods::NONE }, Mods { meta: true, ..Mods::NONE });
        let both = Mods { shift: true, ctrl: true, ..Mods::NONE };
        // Moving and selecting: plain, Shift, Ctrl, both; never Alt or Cmd.
        for k in [Key::Left, Key::Right, Key::Up, Key::Down, Key::Home, Key::End, Key::PageUp, Key::PageDown] {
            for m in [Mods::NONE, shift, ctrl, both] {
                assert!(key(k, m).guest_safe(), "{k:?} {m:?}");
            }
            assert!(!key(k, alt).guest_safe() && !key(k, meta).guest_safe(), "{k:?}");
        }
        // Editing keys only plain (Shift+Delete cuts into the owner's clipboard).
        for k in [Key::Backspace, Key::Delete, Key::Enter, Key::Tab, Key::Escape] {
            assert!(key(k, Mods::NONE).guest_safe(), "{k:?}");
            for m in [shift, ctrl, alt, meta, both] {
                assert!(!key(k, m).guest_safe(), "{k:?} {m:?}");
            }
        }
        // Select all, undo, redo with Ctrl or Cmd (and Shift); nothing else, no letters alone.
        assert!(key(Key::Char('a'), ctrl).guest_safe() && key(Key::Char('z'), meta).guest_safe() && key(Key::Char('z'), both).guest_safe());
        for c in ['v', 'c', 'x', 'p', 's', 'o', 'w', 't', 'n', 'l'] {
            assert!(!key(Key::Char(c), ctrl).guest_safe() && !key(Key::Char(c), meta).guest_safe(), "{c}");
        }
        assert!(!key(Key::Char('a'), Mods::NONE).guest_safe(), "letters come as text");
        assert!(!key(Key::Char('z'), Mods { ctrl: true, alt: true, ..Mods::NONE }).guest_safe());
        // The owner's side keeps Shift on a click, nothing else.
        let ctrl_click = WebInput::Pointer { phase: Phase::Down, x: 1.0, y: 1.0, button: Button::Left, mods: Mods { shift: true, ctrl: true, meta: true, ..Mods::NONE } };
        assert_eq!(for_guest(ctrl_click, 10, 10), Some(WebInput::Pointer { phase: Phase::Down, x: 1.0, y: 1.0, button: Button::Left, mods: shift }));
        assert_eq!(for_guest(click(Button::Middle), 10, 10), None);
        assert!(!WebInput::Text("x".repeat(GUEST_TEXT_MAX + 1)).guest_safe() && WebInput::Text("x".repeat(GUEST_TEXT_MAX)).guest_safe());
    }

    #[test]
    fn a_guest_sends_at_most_sixty_inputs_and_two_hundred_characters_a_second() {
        let tap = WebInput::Pointer { phase: Phase::Move, x: 1.0, y: 1.0, button: Button::Left, mods: Mods::NONE };
        let mut a = Allowance::new(1000);
        let went = (0..200).filter(|_| a.take(&tap, 1000)).count();
        assert_eq!(went, 60, "a second's worth at once, the rest dropped");
        assert!(!a.take(&tap, 1005));
        assert!(a.take(&tap, 1020), "it comes back over time");
        let mut a = Allowance::new(0);
        assert!(a.take(&WebInput::Text("x".repeat(GUEST_TEXT_MAX)), 0), "one long text");
        assert!(!a.take(&WebInput::Text("x".repeat(10)), 10), "then the characters are spent");
        assert!(a.take(&WebInput::Text("x".repeat(100)), 510), "half a second later: a hundred");
        assert!(!a.take(&WebInput::Text("x".repeat(100)), 520));
    }

    #[test]
    fn a_picture_too_large_is_not_decoded() {
        assert!(frame_ok(1280, 800, 200_000));
        assert!(frame_ok(MAX_SIDE, MAX_SIDE, MAX_FRAME));
        assert!(!frame_ok(MAX_SIDE + 1, 10, 1000) && !frame_ok(10, 60_000, 1000) && !frame_ok(0, 10, 10));
        assert!(!frame_ok(100, 100, MAX_FRAME + 1));
    }

    #[test]
    fn pictures_are_at_most_1280_wide_and_ten_a_second_while_the_page_changes() {
        assert_eq!(frame_size(800, 1200), (800, 1200));
        assert_eq!(frame_size(2560, 1600), (1280, 800));
        assert_eq!(frame_size(1000, 9000), (228, 2048));
        assert_eq!(frame_size(0, 0), (1, 1));
        assert!(frame_due(-1, false, false), "the first at once");
        assert!(!frame_due(-1, true, true), "not while one is on its way");
        assert!(!frame_due(50, true, false), "at most ten a second");
        assert!(frame_due(100, true, false));
        assert!(!frame_due(1500, false, false), "unchanged: not yet");
        assert!(frame_due(REFRESH_MS, false, false), "but now and then anyway");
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
