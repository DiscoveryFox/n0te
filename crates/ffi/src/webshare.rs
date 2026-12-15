//! Sharing the browser pane with guests, for the Android app (core `webshare`): a guest's input
//! as Kotlin sees it, the pictures' size and pace, where a tap on the picture lands on the page.

use n0te_core::webshare::{self, Button, Key, Mods, Phase, WebInput};

/// Input for a shared page (page px, see core `webshare`). `mods`: 1 Shift, 2 Ctrl, 4 Alt,
/// 8 Meta (⌘).
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum FfiWebInput {
    /// `phase`: "down", "move", "up"; `button`: "none" (the mouse hovering), "left" (also a
    /// finger or the pen), "middle", "right".
    Pointer { phase: String, x: f32, y: f32, button: String, mods: u32 },
    /// Scrolling by `dx`, `dy` page px (positive: down / to the right).
    Wheel { x: f32, y: f32, dx: f32, dy: f32, mods: u32 },
    /// `key`: "Enter", "Tab", "Backspace", "Delete", "Escape", "ArrowLeft", "ArrowRight",
    /// "ArrowUp", "ArrowDown", "Home", "End", "PageUp", "PageDown", or one character (a
    /// shortcut with Ctrl / ⌘); pressed (`down`) or let go.
    Key { key: String, down: bool, mods: u32 },
    /// Typed text.
    Text { text: String },
}

const PHASES: [(Phase, &str); 3] = [(Phase::Down, "down"), (Phase::Move, "move"), (Phase::Up, "up")];
const BUTTONS: [(Button, &str); 4] = [(Button::None, "none"), (Button::Left, "left"), (Button::Middle, "middle"), (Button::Right, "right")];
const KEYS: [(Key, &str); 13] = [
    (Key::Enter, "Enter"),
    (Key::Tab, "Tab"),
    (Key::Backspace, "Backspace"),
    (Key::Delete, "Delete"),
    (Key::Escape, "Escape"),
    (Key::Left, "ArrowLeft"),
    (Key::Right, "ArrowRight"),
    (Key::Up, "ArrowUp"),
    (Key::Down, "ArrowDown"),
    (Key::Home, "Home"),
    (Key::End, "End"),
    (Key::PageUp, "PageUp"),
    (Key::PageDown, "PageDown"),
];

fn mods_of(bits: u32) -> Mods {
    Mods { shift: bits & 1 != 0, ctrl: bits & 2 != 0, alt: bits & 4 != 0, meta: bits & 8 != 0 }
}

fn bits_of(m: Mods) -> u32 {
    m.shift as u32 | (m.ctrl as u32) << 1 | (m.alt as u32) << 2 | (m.meta as u32) << 3
}

fn key_name(k: Key) -> String {
    match k {
        Key::Char(c) => c.to_string(),
        k => KEYS.iter().find(|(x, _)| *x == k).map(|(_, n)| n.to_string()).unwrap_or_default(),
    }
}

fn key_named(name: &str) -> Option<Key> {
    if let Some((k, _)) = KEYS.iter().find(|(_, n)| *n == name) {
        return Some(*k);
    }
    let mut chars = name.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => Some(Key::Char(c)),
        _ => None,
    }
}

/// The core's form (None: a name it doesn't know).
pub(crate) fn to_core(i: FfiWebInput) -> Option<WebInput> {
    Some(match i {
        FfiWebInput::Pointer { phase, x, y, button, mods } => WebInput::Pointer {
            phase: PHASES.iter().find(|(_, n)| *n == phase)?.0,
            x,
            y,
            button: BUTTONS.iter().find(|(_, n)| *n == button)?.0,
            mods: mods_of(mods),
        },
        FfiWebInput::Wheel { x, y, dx, dy, mods } => WebInput::Wheel { x, y, dx, dy, mods: mods_of(mods) },
        FfiWebInput::Key { key, down, mods } => WebInput::Key { key: key_named(&key)?, down, mods: mods_of(mods) },
        FfiWebInput::Text { text } => WebInput::Text(text),
    })
}

pub(crate) fn from_core(i: WebInput) -> FfiWebInput {
    let phase = |p: Phase| PHASES.iter().find(|(x, _)| *x == p).map(|(_, n)| n.to_string()).unwrap_or_default();
    let button = |b: Button| BUTTONS.iter().find(|(x, _)| *x == b).map(|(_, n)| n.to_string()).unwrap_or_default();
    match i {
        WebInput::Pointer { phase: p, x, y, button: b, mods } => FfiWebInput::Pointer { phase: phase(p), x, y, button: button(b), mods: bits_of(mods) },
        WebInput::Wheel { x, y, dx, dy, mods } => FfiWebInput::Wheel { x, y, dx, dy, mods: bits_of(mods) },
        WebInput::Key { key, down, mods } => FfiWebInput::Key { key: key_name(key), down, mods: bits_of(mods) },
        WebInput::Text(text) => FfiWebInput::Text { text },
    }
}

/// A changed part of a shared page's picture: a JPEG of `w` × `h` px to paint at (`x`, `y`).
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiWebTile {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub jpeg: Vec<u8>,
}

/// Whether changed parts that came for a `w` × `h` picture may be painted (inside it, not too
/// many, not too many bytes).
#[uniffi::export]
pub fn web_tiles_ok(tiles: Vec<FfiWebTile>, w: u32, h: u32) -> bool {
    let tiles: Vec<webshare::Tile> = tiles.into_iter().map(|t| webshare::Tile { x: t.x, y: t.y, w: t.w, h: t.h, jpeg: t.jpeg }).collect();
    webshare::tiles_ok(&tiles, w, h)
}

/// How the pictures go: at most `max_w` × `max_h` px, `max_fps` a second while the page
/// changes, JPEG `quality`, at least every `refresh_ms` (an unchanged one isn't sent).
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiWebRules {
    pub max_w: u32,
    pub max_h: u32,
    pub max_fps: u32,
    pub quality: u32,
    pub refresh_ms: i64,
}

#[uniffi::export]
pub fn web_rules() -> FfiWebRules {
    FfiWebRules { max_w: webshare::MAX_W, max_h: webshare::MAX_H, max_fps: webshare::MAX_FPS, quality: webshare::QUALITY as u32, refresh_ms: webshare::REFRESH_MS }
}

/// The picture's size for a `w` × `h` page view: [w, h].
#[uniffi::export]
pub fn web_frame_size(w: u32, h: u32) -> Vec<u32> {
    let (w, h) = webshare::frame_size(w, h);
    vec![w, h]
}

/// Whether a picture from the owner (`w` × `h` px by its header, `bytes` long) may be decoded.
#[uniffi::export]
pub fn web_frame_ok(w: u32, h: u32, bytes: u64) -> bool {
    webshare::frame_ok(w, h, usize::try_from(bytes).unwrap_or(usize::MAX))
}

/// The longest text a guest may type into the owner's page in one go (characters).
#[uniffi::export]
pub fn web_text_max() -> u32 {
    webshare::GUEST_TEXT_MAX as u32
}

/// Whether the next picture is due (`since_ms` since the last went, negative: none yet).
#[uniffi::export]
pub fn web_frame_due(since_ms: i64, dirty: bool, busy: bool) -> bool {
    webshare::frame_due(since_ms, dirty, busy)
}

/// The next picture, if one is due, and how: "rough" while the page moves (smaller, more
/// compressed), "sharp" otherwise (also the last one once more when it rested after rough ones);
/// null: none due (core `next_shot`).
#[uniffi::export]
pub fn web_next_shot(since_ms: i64, dirty: bool, busy: bool, rough_last: bool) -> Option<String> {
    webshare::next_shot(since_ms, dirty, busy, rough_last).map(|s| if s == webshare::Shot::Rough { "rough".into() } else { "sharp".into() })
}

/// A picture's size as it goes (`rough` or sharp) for a `w` × `h` page view: [w, h, JPEG quality].
#[uniffi::export]
pub fn web_shot(w: u32, h: u32, rough: bool) -> Vec<u32> {
    let shot = if rough { webshare::Shot::Rough } else { webshare::Shot::Sharp };
    let (w, h) = webshare::shot_size(w, h, shot);
    vec![w, h, webshare::shot_quality(shot) as u32]
}

/// A guest's paste in pieces the owner takes (each at most `web_text_max` characters, no
/// control characters but line breaks and tabs).
#[uniffi::export]
pub fn web_text_pieces(text: String) -> Vec<String> {
    webshare::text_pieces(&text)
}

/// What the address bar opens for what was typed (an address, a host, else a search; only
/// ever a web page); null for nothing typed (core `webshare::address`).
#[uniffi::export]
pub fn web_address(typed: String) -> Option<String> {
    webshare::address(&typed)
}

/// Where the browser opened from "+" and a new tab start (the search's page).
#[uniffi::export]
pub fn web_start() -> String {
    webshare::START.to_string()
}

/// The recent addresses with `url` first (once; web pages only; at most core `RECENT_MAX`).
#[uniffi::export]
pub fn web_remember(recent: Vec<String>, url: String) -> Vec<String> {
    let mut r = recent;
    webshare::remember(&mut r, &url);
    r
}

/// The recent addresses that fit what is typed, at most `max` (core `webshare::suggest`).
#[uniffi::export]
pub fn web_suggest(recent: Vec<String>, typed: String, max: u32) -> Vec<String> {
    webshare::suggest(&recent, &typed, max as usize)
}

/// A recent address as the suggestions show it ("de.wikipedia.org/wiki/Rust").
#[uniffi::export]
pub fn web_shown_full(url: String) -> String {
    webshare::shown_full(&url)
}

/// Where a picture shows in a room, as large as fits, in the middle: [x, y, w, h].
#[uniffi::export]
pub fn web_fit(pic_w: f32, pic_h: f32, room_w: f32, room_h: f32) -> Vec<f32> {
    webshare::fit(pic_w, pic_h, room_w, room_h).to_vec()
}

fn rect(v: &[f32]) -> [f32; 4] {
    [0, 1, 2, 3].map(|i| v.get(i).copied().unwrap_or(0.0))
}

/// A point on the picture shown at `shown` ([x, y, w, h]) on the page (page px): [x, y].
#[uniffi::export]
pub fn web_to_page(x: f32, y: f32, shown: Vec<f32>, page_w: u32, page_h: u32) -> Vec<f32> {
    webshare::to_page(x, y, rect(&shown), page_w, page_h).to_vec()
}

/// Whether a point is on the picture shown at `shown` ([x, y, w, h]).
#[uniffi::export]
pub fn web_inside(x: f32, y: f32, shown: Vec<f32>) -> bool {
    webshare::inside(x, y, rect(&shown))
}

/// A guest's input as the owner's side takes it for a `w` × `h` page (None: dropped). The sync
/// engine does this already; for the owner's side to be sure.
#[uniffi::export]
pub fn web_for_guest(input: FfiWebInput, w: u32, h: u32) -> Option<FfiWebInput> {
    webshare::for_guest(to_core(input)?, w, h).map(from_core)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inputs_cross_the_ffi_both_ways_and_unknown_names_go() {
        let all = [
            FfiWebInput::Pointer { phase: "down".into(), x: 1.0, y: 2.0, button: "left".into(), mods: 0 },
            FfiWebInput::Pointer { phase: "move".into(), x: 1.0, y: 2.0, button: "none".into(), mods: 9 },
            FfiWebInput::Wheel { x: 1.0, y: 2.0, dx: 0.0, dy: 120.0, mods: 2 },
            FfiWebInput::Key { key: "ArrowLeft".into(), down: true, mods: 1 },
            FfiWebInput::Key { key: "a".into(), down: false, mods: 2 },
            FfiWebInput::Text { text: "Grüße".into() },
        ];
        for i in all {
            assert_eq!(from_core(to_core(i.clone()).unwrap()), i);
        }
        assert!(to_core(FfiWebInput::Pointer { phase: "hover".into(), x: 0.0, y: 0.0, button: "left".into(), mods: 0 }).is_none());
        assert!(to_core(FfiWebInput::Pointer { phase: "down".into(), x: 0.0, y: 0.0, button: "fourth".into(), mods: 0 }).is_none());
        assert!(to_core(FfiWebInput::Key { key: "F13".into(), down: true, mods: 0 }).is_none());
        assert_eq!(web_for_guest(FfiWebInput::Key { key: "v".into(), down: true, mods: 2 }, 10, 10), None, "no paste");
        assert_eq!(
            web_for_guest(FfiWebInput::Pointer { phase: "up".into(), x: 99.0, y: -4.0, button: "left".into(), mods: 0 }, 10, 10),
            Some(FfiWebInput::Pointer { phase: "up".into(), x: 9.0, y: 0.0, button: "left".into(), mods: 0 })
        );
        assert_eq!(web_frame_size(2560, 1600), vec![1280, 800]);
        assert_eq!(web_fit(1280.0, 800.0, 640.0, 600.0), vec![0.0, 100.0, 640.0, 400.0]);
        assert_eq!(web_to_page(320.0, 300.0, vec![0.0, 100.0, 640.0, 400.0], 2560, 1600), vec![1280.0, 800.0]);
        assert!(!web_inside(1.0, 1.0, vec![]));
        assert_eq!(web_rules().max_w, 1280);
        assert!(web_frame_ok(1280, 800, 100_000) && !web_frame_ok(5000, 10, 100) && !web_frame_ok(10, 10, u64::MAX));
        assert_eq!(web_text_max(), 256);
    }
}
