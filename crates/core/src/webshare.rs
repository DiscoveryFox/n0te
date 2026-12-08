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
//! [`goes_outside`]), as Android's `WebLinks`.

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
pub const GUEST_TEXT_MAX: usize = 2000;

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

    /// Whether a guest with write rights may send this to the owner's page: pointing, scrolling,
    /// typing and editing keys, but no shortcut that reaches past the page (paste would put the
    /// owner's clipboard into it, copy/cut overwrite it, Ctrl+P/S/O … open the browser's
    /// dialogs), only Ctrl/Cmd + A, Z, Y (select all, undo, redo); text without control
    /// characters and at most [`GUEST_TEXT_MAX`] characters.
    pub fn guest_safe(&self) -> bool {
        match self {
            WebInput::Pointer { .. } | WebInput::Wheel { .. } => true,
            WebInput::Key { key: Key::Char(c), mods, .. } => !mods.alt && matches!(c.to_ascii_lowercase(), 'a' | 'z' | 'y'),
            WebInput::Key { mods, .. } => !mods.alt,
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
}
