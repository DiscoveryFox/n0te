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
}

impl From<&Bar> for FfiBar {
    fn from(b: &Bar) -> Self {
        FfiBar { items: b.items.iter().map(|it| FfiBarItem { id: it.id.to_string(), shown: it.shown, lower: it.lower }).collect(), colors: b.colors, widths: b.widths, one_row: b.one_row }
    }
}

impl From<&FfiBar> for Bar {
    fn from(b: &FfiBar) -> Self {
        let items = b
            .items
            .iter()
            .filter_map(|it| toolbar::ITEMS.iter().find(|(id, _)| *id == it.id).map(|(id, _)| Item { id, shown: it.shown, lower: it.lower }))
            .collect();
        Bar { items, colors: b.colors, widths: b.widths, one_row: b.one_row }.normalized()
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
        let moved = toolbar_moved(hidden, 15, 0);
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
