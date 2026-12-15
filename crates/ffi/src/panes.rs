//! More than two panes in the split (core `panes`): the cuts as text ("a0.5(p1,p2)"), changed
//! and laid out here.

use n0te_core::panes::{Room, Tile};

/// A pane's place: its key and rectangle (px).
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiPanePlace {
    pub key: u64,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// A cut's divider: its number, side by side, the part it cuts (px), its share.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiPaneCut {
    pub index: u32,
    pub across: bool,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub at: f32,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiPaneLayout {
    pub panes: Vec<FfiPanePlace>,
    pub cuts: Vec<FfiPaneCut>,
}

fn tree(s: &str) -> Option<Tile> {
    Tile::parse(s)
}

/// Two panes cut as given.
#[uniffi::export]
pub fn panes_two(across: bool, at: f32, a: u64, b: u64) -> String {
    Tile::two(across, at, a, b).text()
}

/// Pane `key` split once more: `new` after it, side by side or above each other ("" when not there).
#[uniffi::export]
pub fn panes_split(cuts: String, key: u64, new: u64, across: bool) -> String {
    tree(&cuts).map(|mut t| if t.split(key, new, across) { t.text() } else { String::new() }).unwrap_or_default()
}

/// Without pane `key` ("" when one or none is left: back to the usual split).
#[uniffi::export]
pub fn panes_without(cuts: String, key: u64) -> String {
    tree(&cuts).and_then(|t| t.without(key)).filter(|t| t.keys().len() > 1).map(|t| t.text()).unwrap_or_default()
}

/// The panes in reading order.
#[uniffi::export]
pub fn panes_keys(cuts: String) -> Vec<u64> {
    tree(&cuts).map(|t| t.keys()).unwrap_or_default()
}

/// Where "beside `key`" is: the pane after it in reading order.
#[uniffi::export]
pub fn panes_next_after(cuts: String, key: u64) -> Option<u64> {
    tree(&cuts)?.next_after(key)
}

/// Pane `key` and the one beside it in its cut change places.
#[uniffi::export]
pub fn panes_swap(cuts: String, key: u64) -> String {
    tree(&cuts).map(|mut t| { t.swap(key); t.text() }).unwrap_or(cuts)
}

/// Cut number `index` rests at share `at`.
#[uniffi::export]
pub fn panes_set_at(cuts: String, index: u32, at: f32) -> String {
    tree(&cuts).map(|mut t| { t.set_at(index as usize, at); t.text() }).unwrap_or(cuts)
}

/// The panes' places and the cuts' dividers in a `w` × `h` room, `gap` px between parts.
#[uniffi::export]
pub fn panes_layout(cuts: String, w: f32, h: f32, gap: f32) -> FfiPaneLayout {
    let (mut panes, mut list) = (Vec::new(), Vec::new());
    if let Some(t) = tree(&cuts) {
        t.rects(Room { x: 0.0, y: 0.0, w, h }, gap, &mut panes, &mut list);
    }
    FfiPaneLayout {
        panes: panes.into_iter().map(|(key, r)| FfiPanePlace { key, x: r.x, y: r.y, w: r.w, h: r.h }).collect(),
        cuts: list.into_iter().map(|c| FfiPaneCut { index: c.index as u32, across: c.across, x: c.room.x, y: c.room.y, w: c.room.w, h: c.room.h, at: c.at }).collect(),
    }
}
