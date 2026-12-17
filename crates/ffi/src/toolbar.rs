//! The tool bar as the user arranges it, for the Android app (see `n0te_core::toolbar`): read
//! and write the stored line, carry the old switches over, edit it, and what each row shows.

use n0te_core::toolbar::{self, Bar, Item};

/// One item of the bar: its id, whether it shows, whether it goes into the lower bar.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiBarItem {
    pub id: String,
    pub shown: bool,
    pub lower: bool,
}

/// The bar: every item in order (hidden ones keep their place), how many colours (1..=6) and
/// widths (1..=4) show, always one bar.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiBar {
    pub items: Vec<FfiBarItem>,
    pub colors: u8,
    pub widths: u8,
    pub one_row: bool,
    /// A row too wide slides sideways (true) or flows onto another (false); None: as the app does.
    pub scroll: Option<bool>,
}

impl From<&Bar> for FfiBar {
    fn from(b: &Bar) -> Self {
        FfiBar { items: b.items.iter().map(|it| FfiBarItem { id: it.id.to_string(), shown: it.shown, lower: it.lower }).collect(), colors: b.colors, widths: b.widths, one_row: b.one_row, scroll: b.scroll }
    }
}

impl From<&FfiBar> for Bar {
    fn from(b: &FfiBar) -> Self {
        let items = b
            .items
            .iter()
            .filter_map(|it| toolbar::ITEMS.iter().find(|(id, _)| *id == it.id).map(|(id, _)| Item { id, shown: it.shown, lower: it.lower }))
            .collect();
        Bar { items, colors: b.colors, widths: b.widths, one_row: b.one_row, scroll: b.scroll }.normalized()
    }
}

fn edit(b: &FfiBar, f: impl FnOnce(&mut Bar)) -> FfiBar {
    let mut bar = Bar::from(b);
    f(&mut bar);
    FfiBar::from(&bar)
}

/// Every item id, in the default order.
#[uniffi::export]
pub fn toolbar_ids() -> Vec<String> {
    toolbar::ITEMS.iter().map(|(id, _)| id.to_string()).collect()
}

/// The bar as it comes (the order before it could be arranged).
#[uniffi::export]
pub fn toolbar_default() -> FfiBar {
    FfiBar::from(&Bar::default())
}

/// The stored line read (unknown ids dropped, missing ones beside their neighbour).
#[uniffi::export]
pub fn toolbar_parse(text: String) -> FfiBar {
    FfiBar::from(&Bar::parse(&text))
}

/// The line to store.
#[uniffi::export]
pub fn toolbar_text(bar: FfiBar) -> String {
    Bar::from(&bar).text()
}

/// The default bar with what the old switches turned off hidden (`off`: those settings keys,
/// e.g. "tool_marker").
#[uniffi::export]
pub fn toolbar_migrated(off: Vec<String>) -> FfiBar {
    FfiBar::from(&Bar::migrated(|k| off.iter().any(|o| o == k)))
}

/// The old switches' settings keys (the app reads which are off).
#[uniffi::export]
pub fn toolbar_old_switches() -> Vec<String> {
    toolbar::OLD_SWITCHES.iter().map(|(k, _)| k.to_string()).collect()
}

/// Whether item `id` shows (back always; settings also when the outline's button is hidden).
#[uniffi::export]
pub fn toolbar_shown(bar: FfiBar, id: String) -> bool {
    Bar::from(&bar).shown(&id)
}

/// Whether item `id` may be hidden.
#[uniffi::export]
pub fn toolbar_can_hide(id: String) -> bool {
    toolbar::can_hide(&id)
}

/// Settings is hidden from the bar: the outline's head carries it.
#[uniffi::export]
pub fn toolbar_settings_in_outline(bar: FfiBar) -> bool {
    Bar::from(&bar).settings_in_outline()
}

/// The bar with item `id` shown or hidden.
#[uniffi::export]
pub fn toolbar_with_shown(bar: FfiBar, id: String, on: bool) -> FfiBar {
    edit(&bar, |b| b.set_shown(&id, on))
}

/// The bar with item `id` in the lower bar (or the upper one).
#[uniffi::export]
pub fn toolbar_with_lower(bar: FfiBar, id: String, lower: bool) -> FfiBar {
    edit(&bar, |b| b.set_lower(&id, lower))
}

/// The bar with the item at `from` moved to `to`.
#[uniffi::export]
pub fn toolbar_moved(bar: FfiBar, from: u32, to: u32) -> FfiBar {
    edit(&bar, |b| b.move_item(from as usize, to as usize))
}

/// What each row shows: item ids, "|" for a divider, "text_tools" while typing. `has`: the
/// items the app has here; `two`: the upper and the lower bar.
#[uniffi::export]
pub fn toolbar_rows(bar: FfiBar, has: Vec<String>, two: bool, texting: bool) -> Vec<Vec<String>> {
    Bar::from(&bar).rows(|id| has.iter().any(|h| h == id), two, texting).into_iter().map(|r| r.into_iter().map(String::from).collect()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_goes_through_unchanged_and_edits_apply() {
        let d = toolbar_default();
        assert_eq!(toolbar_parse(toolbar_text(d.clone())), d);
        let hidden = toolbar_with_shown(d.clone(), "marker".into(), false);
        assert!(!toolbar_shown(hidden.clone(), "marker".into()));
        // (Found by name: new items, "present" in 0.53.0, shift the places.)
        let undo = hidden.items.iter().position(|it| it.id == "undo").expect("undo in the bar");
        let moved = toolbar_moved(hidden, undo as u32, 0);
        assert_eq!(moved.items[0].id, "undo");
        assert_eq!(toolbar_migrated(vec!["tool_tape".into()]), toolbar_with_shown(d.clone(), "tape".into(), false));
        assert_eq!(toolbar_old_switches().len(), 7);
        // An item the core doesn't know is dropped; one missing comes back.
        let mut odd = d.clone();
        odd.items.insert(0, FfiBarItem { id: "zauberstab".into(), shown: true, lower: false });
        odd.items.retain(|it| it.id != "share");
        assert_eq!(Bar::from(&odd), Bar::default());
        let rows = toolbar_rows(d, toolbar_ids(), true, false);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1][0], "pen");
    }
}

/// The pen's or the marker's inks as they come (core pens::InkSet): the palettes' names, their
/// colours (six each, 0xAARRGGBB) and the four widths (points).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiInkDefaults {
    pub names: Vec<String>,
    pub palettes: Vec<Vec<u32>>,
    pub widths: Vec<f32>,
    /// The colour menu's presets (the same for both).
    pub presets: Vec<u32>,
}

#[uniffi::export]
pub fn ink_defaults(marker: bool) -> FfiInkDefaults {
    let set = if marker { n0te_core::pens::InkSet::marker() } else { n0te_core::pens::InkSet::pen() };
    FfiInkDefaults { names: set.names().iter().map(|n| n.to_string()).collect(), palettes: set.palettes.iter().map(|p| p.to_vec()).collect(), widths: set.widths.to_vec(), presets: n0te_core::pens::PRESETS.to_vec() }
}

/// A favourite pen's mark in the bar (core pens::favourite_line): the short line it draws on a
/// 24 × 24 square as pieces (x0, y0, x1, y1, width: five numbers each) and how opaque. `pen`:
/// FOUNTAIN, BALLPOINT, PENCIL or BRUSH.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiFavouriteLine {
    pub segments: Vec<f32>,
    pub alpha: f32,
}

#[uniffi::export]
pub fn favourite_line(marker: bool, pen: String, width: f32, dash: u8) -> FfiFavouriteLine {
    let pen = n0te_core::pens::PenType::from_key(&pen).unwrap_or(n0te_core::pens::PenType::Fountain);
    let l = n0te_core::pens::favourite_line(marker, pen, width, dash);
    FfiFavouriteLine { segments: l.segments.iter().flat_map(|s| [s.0, s.1, s.2, s.3, s.4]).collect(), alpha: l.alpha }
}
