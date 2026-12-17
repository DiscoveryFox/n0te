//! The editor's tool bar as the user arranges it ("Leiste anpassen"), shared by the Android app
//! and n0te Tablet / n0te Laptop: which buttons show and in what order, how many colours and
//! widths, one bar always or two where one doesn't fit, and which buttons go into the lower bar
//! then.
//!
//! The bar is a list of every button and block ([`ITEMS`], the order the apps had before it
//! could be arranged). Each keeps its place when hidden, so showing it again puts it back where
//! it was. Dividers aren't items: one stands wherever two neighbours belong to different
//! [`Group`]s (with the default order that is exactly where they stood before). While a text box
//! is typed in, its formatting tools take the place of the first pen tool (hidden or not) and
//! the other pen tools go.
//!
//! Stored as one line ([`Bar::text`]): `items=back,outline,-title,pen/2,…;colors=6;widths=4;one=0`
//! (`-` hidden, `/2` the lower bar). Reading it ([`Bar::parse`]) drops ids it doesn't know (a
//! newer version's) and puts buttons it lacks (this version's new ones) beside their neighbour
//! in the default order, shown.

/// The kind of a bar item: a divider stands between neighbours of different groups.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// Back, the outline, the title, settings, ⧉, Präsentieren.
    Nav,
    /// Pen, marker, tape, eraser, selection, laser, text.
    Tools,
    /// The current palette's colours.
    Colors,
    /// The width dots.
    Widths,
    /// The favourite pens and "+".
    Favourites,
    /// Undo and redo.
    History,
    /// The hand, the instrument, the loupe, a board, "+", share.
    More,
}

/// Every item, in the default order (the bar as it was before it could be arranged).
/// "board" is n0te Tablet's / n0te Laptop's own (Android opens boards with a chip), "tape" the
/// Android app's own; each app leaves out what it doesn't have.
pub const ITEMS: [(&str, Group); 24] = [
    ("back", Group::Nav),
    ("outline", Group::Nav),
    ("title", Group::Nav),
    ("settings", Group::Nav),
    ("split", Group::Nav),
    // 0.53.0: slide mode and presenting (before, only in the zoom menu).
    ("present", Group::Nav),
    ("pen", Group::Tools),
    ("marker", Group::Tools),
    ("tape", Group::Tools),
    ("eraser", Group::Tools),
    ("select", Group::Tools),
    ("laser", Group::Tools),
    ("text", Group::Tools),
    ("colors", Group::Colors),
    ("widths", Group::Widths),
    ("favourites", Group::Favourites),
    ("undo", Group::History),
    ("redo", Group::History),
    ("hand", Group::More),
    ("instrument", Group::More),
    ("loupe", Group::More),
    ("board", Group::More),
    ("add", Group::More),
    ("share", Group::More),
];

/// A divider in [`Bar::rows`].
pub const DIVIDER: &str = "|";
/// The text box's formatting tools in [`Bar::rows`] (while typing).
pub const TEXT_TOOLS: &str = "text_tools";
/// The button that can't be hidden.
pub const BACK: &str = "back";
/// Settings: hidden, it moves into the outline's head (and shows anyway when the outline's
/// button is hidden too).
pub const SETTINGS: &str = "settings";
pub const OUTLINE: &str = "outline";
/// Buttons newer than the bar editor that a bar the user arranged gets switched off (in the
/// editor's list to switch on), so an arranged bar stays as it was; an unchanged bar shows them.
pub const QUIET: [&str; 1] = ["present"];
/// At most this many colours (a palette's) and widths.
pub const MAX_COLORS: u8 = 6;
pub const MAX_WIDTHS: u8 = 4;

/// The Android app's switches before the bar could be arranged ("Welche Werkzeuge oben
/// angeboten werden"): the setting and the item it showed. One switched off is a hidden item.
pub const OLD_SWITCHES: [(&str, &str); 7] = [
    ("tool_marker", "marker"),
    ("tool_lasso", "select"),
    ("tool_ruler", "instrument"),
    ("tool_loupe", "loupe"),
    ("tool_laser", "laser"),
    ("tool_tape", "tape"),
    ("tool_favourites", "favourites"),
];

/// The group of item `id` (None: no such item).
pub fn group(id: &str) -> Option<Group> {
    ITEMS.iter().find(|(i, _)| *i == id).map(|(_, g)| *g)
}

/// The item's id as this version knows it (None: unknown).
fn known(id: &str) -> Option<&'static str> {
    ITEMS.iter().find(|(i, _)| *i == id).map(|(i, _)| *i)
}

/// A pen tool, a colour, a width or a favourite: what the text tools replace while typing, and
/// what goes into the lower bar by default.
fn is_tool(g: Group) -> bool {
    matches!(g, Group::Tools | Group::Colors | Group::Widths | Group::Favourites)
}

/// Whether `id` may be hidden (all but back).
pub fn can_hide(id: &str) -> bool {
    id != BACK
}

/// One item of the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Item {
    pub id: &'static str,
    pub shown: bool,
    /// In the lower bar when the bar takes two (the pens are by default).
    pub lower: bool,
}

/// The bar as arranged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bar {
    /// Every item, in order (hidden ones keep their place).
    pub items: Vec<Item>,
    /// How many of the palette's colours show (1..=6) and how many widths (1..=4).
    pub colors: u8,
    pub widths: u8,
    /// Always one bar (it slides sideways where it doesn't fit); else two where one doesn't fit.
    pub one_row: bool,
    /// A row still too wide for the window slides sideways (true) or flows onto another row
    /// (false); None: as the app does it unless told (Android slides, n0te Tablet / Laptop flow).
    /// Stored as `scroll=1` / `scroll=0` (added in 0.49; older apps skip it).
    pub scroll: Option<bool>,
}

impl Default for Bar {
    fn default() -> Self {
        Bar { items: ITEMS.iter().map(|&(id, g)| Item { id, shown: true, lower: is_tool(g) }).collect(), colors: MAX_COLORS, widths: MAX_WIDTHS, one_row: false, scroll: None }
    }
}

impl Bar {
    /// The default bar with the items the old switches turned off hidden (`off(key)`: that
    /// switch, e.g. "tool_marker", was off).
    pub fn migrated(off: impl Fn(&str) -> bool) -> Bar {
        let mut b = Bar::default();
        for (key, id) in OLD_SWITCHES {
            if off(key) {
                b.set_shown(id, false);
            }
        }
        b
    }

    /// A stored bar (see the module docs); anything unreadable is the default's.
    pub fn parse(text: &str) -> Bar {
        let mut b = Bar::default();
        let mut items = None;
        for field in text.trim().split(';') {
            let Some((k, v)) = field.split_once('=') else { continue };
            let v = v.trim();
            match k.trim() {
                "items" => {
                    items = Some(
                        v.split(',')
                            .filter_map(|t| {
                                let t = t.trim();
                                let (shown, t) = match t.strip_prefix('-') {
                                    Some(rest) => (false, rest),
                                    None => (true, t),
                                };
                                let (id, row) = t.split_once('/').unwrap_or((t, "1"));
                                Some(Item { id: known(id.trim())?, shown, lower: row.trim() == "2" })
                            })
                            .collect::<Vec<_>>(),
                    )
                }
                "colors" => b.colors = v.parse::<u8>().unwrap_or(MAX_COLORS).clamp(1, MAX_COLORS),
                "widths" => b.widths = v.parse::<u8>().unwrap_or(MAX_WIDTHS).clamp(1, MAX_WIDTHS),
                "one" => b.one_row = v == "1",
                "scroll" => b.scroll = Some(v == "1"),
                _ => {}
            }
        }
        if let Some(items) = items {
            // Arranged by the user: the stored items aren't the default's in the default's order.
            let default: Vec<Item> = Bar::default().items.into_iter().filter(|d| items.iter().any(|it| it.id == d.id)).collect();
            let arranged = items != default;
            let missing: Vec<&str> = QUIET.iter().copied().filter(|q| !items.iter().any(|it| it.id == *q)).collect();
            b.items = items;
            b.normalize();
            if arranged {
                for q in missing {
                    b.set_shown(q, false);
                }
            }
        }
        b
    }

    /// Each known item once, the ones missing beside their neighbour in the default order
    /// (shown, in their default bar), back shown.
    fn normalize(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.items.retain(|it| seen.insert(it.id));
        for (k, &(id, g)) in ITEMS.iter().enumerate() {
            if self.items.iter().any(|it| it.id == id) {
                continue;
            }
            // After the nearest item before it in the default order that is there; else first.
            let at = ITEMS[..k].iter().rev().find_map(|(prev, _)| self.items.iter().position(|it| it.id == *prev)).map_or(0, |p| p + 1);
            self.items.insert(at, Item { id, shown: true, lower: is_tool(g) });
        }
        if let Some(back) = self.items.iter_mut().find(|it| it.id == BACK) {
            back.shown = true;
        }
        self.colors = self.colors.clamp(1, MAX_COLORS);
        self.widths = self.widths.clamp(1, MAX_WIDTHS);
    }

    /// Normalized after being edited from outside (the Android app's copy).
    pub fn normalized(mut self) -> Bar {
        self.normalize();
        self
    }

    /// The bar as one line, for the settings (what [`Bar::parse`] reads back).
    pub fn text(&self) -> String {
        let items: Vec<String> = self.items.iter().map(|it| format!("{}{}{}", if it.shown { "" } else { "-" }, it.id, if it.lower { "/2" } else { "" })).collect();
        let scroll = self.scroll.map(|s| format!(";scroll={}", u8::from(s))).unwrap_or_default();
        format!("items={};colors={};widths={};one={}{scroll}", items.join(","), self.colors, self.widths, u8::from(self.one_row))
    }

    fn item(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|it| it.id == id)
    }

    /// Whether item `id` shows: as set, but back always, and settings also when the outline's
    /// button is hidden too (else nothing would reach the settings).
    pub fn shown(&self, id: &str) -> bool {
        let set = |id: &str| self.item(id).is_some_and(|it| it.shown);
        match id {
            BACK => true,
            SETTINGS => set(SETTINGS) || !set(OUTLINE),
            _ => set(id),
        }
    }

    /// Settings is hidden from the bar and the outline's head carries it instead.
    pub fn settings_in_outline(&self) -> bool {
        !self.shown(SETTINGS)
    }

    /// Shows or hides item `id` (back can't be hidden).
    pub fn set_shown(&mut self, id: &str, on: bool) {
        if !on && !can_hide(id) {
            return;
        }
        if let Some(it) = self.items.iter_mut().find(|it| it.id == id) {
            it.shown = on;
        }
    }

    /// Puts item `id` into the lower bar (or the upper one) for when there are two.
    pub fn set_lower(&mut self, id: &str, lower: bool) {
        if let Some(it) = self.items.iter_mut().find(|it| it.id == id) {
            it.lower = lower;
        }
    }

    /// Moves the item at `from` to `to` (the others close up; both kept within the list).
    pub fn move_item(&mut self, from: usize, to: usize) {
        if from >= self.items.len() {
            return;
        }
        let it = self.items.remove(from);
        self.items.insert(to.min(self.items.len()), it);
    }

    /// What the bar shows, row by row: item ids, [`DIVIDER`]s between groups and, while
    /// `texting`, [`TEXT_TOOLS`] where the first pen tool is. `has(id)`: the app has that item
    /// (and it belongs in the bar now); `two`: split into the upper and the lower bar (rows
    /// left empty are left out).
    pub fn rows(&self, has: impl Fn(&str) -> bool, two: bool, texting: bool) -> Vec<Vec<&'static str>> {
        let first_tool = self.items.iter().position(|it| group(it.id).is_some_and(is_tool));
        let mut placed: Vec<(&'static str, Group, bool)> = Vec::new();
        for (k, it) in self.items.iter().enumerate() {
            let Some(g) = group(it.id) else { continue };
            if texting && is_tool(g) {
                if Some(k) == first_tool {
                    placed.push((TEXT_TOOLS, Group::Tools, it.lower));
                }
                continue;
            }
            if has(it.id) && self.shown(it.id) {
                placed.push((it.id, g, it.lower));
            }
        }
        let rows: Vec<Vec<(&'static str, Group)>> = if two {
            vec![placed.iter().filter(|p| !p.2).map(|p| (p.0, p.1)).collect(), placed.iter().filter(|p| p.2).map(|p| (p.0, p.1)).collect()]
        } else {
            vec![placed.iter().map(|p| (p.0, p.1)).collect()]
        };
        rows.into_iter()
            .filter(|r| !r.is_empty())
            .map(|r| {
                let mut out = Vec::with_capacity(r.len() * 2);
                for (k, (id, g)) in r.iter().enumerate() {
                    if k > 0 && r[k - 1].1 != *g {
                        out.push(DIVIDER);
                    }
                    out.push(*id);
                }
                out
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(_: &str) -> bool {
        true
    }

    #[test]
    fn the_default_is_the_bar_as_it_was() {
        let b = Bar::default();
        assert_eq!(b.items.iter().map(|it| it.id).collect::<Vec<_>>(), ITEMS.iter().map(|(id, _)| *id).collect::<Vec<_>>());
        assert!(b.items.iter().all(|it| it.shown));
        assert_eq!((b.colors, b.widths, b.one_row), (6, 4, false));
        // One bar: nav | pens | colours | widths | favourites | undo, redo | the rest.
        let one = b.rows(|id| id != "board", false, false);
        assert_eq!(one.len(), 1);
        assert_eq!(
            one[0],
            vec!["back", "outline", "title", "settings", "split", "present", "|", "pen", "marker", "tape", "eraser", "select", "laser", "text", "|", "colors", "|", "widths", "|", "favourites", "|", "undo", "redo", "|", "hand", "instrument", "loupe", "add", "share"]
        );
        // Two: nav and history above, the pens below (as before).
        let two = b.rows(|id| id != "board", true, false);
        assert_eq!(two.len(), 2);
        assert_eq!(two[0], vec!["back", "outline", "title", "settings", "split", "present", "|", "undo", "redo", "|", "hand", "instrument", "loupe", "add", "share"]);
        assert_eq!(two[1], vec!["pen", "marker", "tape", "eraser", "select", "laser", "text", "|", "colors", "|", "widths", "|", "favourites"]);
    }

    #[test]
    fn a_bar_survives_a_save_and_unknown_ids_go() {
        let mut b = Bar::default();
        b.set_shown("title", false);
        b.set_lower("undo", true);
        b.move_item(16, 0);
        b.colors = 3;
        b.widths = 2;
        b.one_row = true;
        let t = b.text();
        assert!(t.contains("-title") && t.contains("undo/2") && t.contains("one=1"), "{t}");
        assert_eq!(Bar::parse(&t), b);
        // A newer version's button is dropped, the rest kept as they were.
        let newer = t.replace("items=", "items=zauberstab/2,-laserschwert,");
        assert_eq!(Bar::parse(&newer), b);
        // Rows too wide slide or flow as chosen; unset: as the app does it.
        assert_eq!(b.scroll, None);
        assert!(!t.contains("scroll"));
        for on in [true, false] {
            let s = Bar { scroll: Some(on), ..b.clone() };
            assert_eq!(Bar::parse(&s.text()), s);
        }
        // Nonsense is the default.
        assert_eq!(Bar::parse(""), Bar::default());
        assert_eq!(Bar::parse("garbage;;=;colors=99"), Bar { colors: 6, ..Bar::default() });
        assert_eq!(Bar::parse("items=pen;colors=0;widths=-3").colors, 1, "at least one colour");
    }

    #[test]
    fn missing_buttons_come_back_beside_their_neighbour() {
        // As an older version wrote it: no tape, no favourites, no board, nothing on the
        // laser; the user had moved undo first and hidden the marker.
        let b = Bar::parse("items=undo,back,outline,title,settings,split,pen/2,-marker/2,eraser/2,select/2,text/2,colors/2,widths/2,redo,hand,instrument,loupe,add,share");
        let ids: Vec<&str> = b.items.iter().map(|it| it.id).collect();
        assert_eq!(ids.len(), ITEMS.len(), "every item once");
        let at = |id: &str| ids.iter().position(|i| *i == id).unwrap();
        assert_eq!(at("undo"), 0, "the order kept");
        assert_eq!(at("tape"), at("marker") + 1, "a new tool beside its neighbour");
        assert_eq!(at("laser"), at("select") + 1);
        assert_eq!(at("favourites"), at("widths") + 1);
        assert_eq!(at("board"), at("loupe") + 1);
        let tape = b.items[at("tape")];
        assert!(tape.shown && tape.lower, "new ones show, in their default bar");
        assert!(!b.shown("marker"), "hidden stays hidden");
        // Each id once: a doubled one keeps its first place.
        let d = Bar::parse("items=back,pen,back,pen/2");
        assert_eq!(d.items.iter().filter(|it| it.id == "pen").count(), 1);
        assert!(!d.items.iter().find(|it| it.id == "pen").unwrap().lower);
    }

    #[test]
    fn present_comes_shown_into_an_unchanged_bar_and_off_into_an_arranged_one() {
        // As 0.52 wrote the default bar (n0te Laptop / Tablet save it always): the new button shows.
        let old: Vec<&str> = ITEMS.iter().map(|(id, _)| *id).filter(|id| *id != "present").collect();
        let line = |ids: &[&str]| format!("items={};colors=6;widths=4;one=0", ids.iter().map(|id| if matches!(group(id), Some(g) if is_tool(g)) { format!("{id}/2") } else { id.to_string() }).collect::<Vec<_>>().join(","));
        let b = Bar::parse(&line(&old));
        assert_eq!(b, Bar::default(), "an unchanged bar is the default, Präsentieren after ⧉");
        assert_eq!(b.rows(all, false, false)[0][..7], ["back", "outline", "title", "settings", "split", "present", "|"]);
        // Arranged (the marker hidden, undo first): kept as it was, Präsentieren in the list but off.
        let mut arranged: Vec<String> = old.iter().map(|s| s.to_string()).collect();
        arranged.retain(|id| id != "undo");
        arranged.insert(0, "undo".into());
        let text = line(&arranged.iter().map(String::as_str).collect::<Vec<_>>()).replace(",marker/2", ",-marker/2");
        let b = Bar::parse(&text);
        let at = |id: &str| b.items.iter().position(|it| it.id == id).unwrap();
        assert_eq!(at("present"), at("split") + 1, "listed beside ⧉");
        assert!(!b.shown("present") && !b.shown("marker") && b.shown("pen"));
        assert!(!b.rows(all, false, false)[0].contains(&"present"));
        // Once saved with it, it stays as the user set it.
        let mut on = b.clone();
        on.set_shown("present", true);
        assert!(Bar::parse(&on.text()).shown("present"));
        assert!(!Bar::parse(&b.text()).shown("present"));
    }

    #[test]
    fn the_old_switches_carry_over() {
        let off = ["tool_marker", "tool_ruler", "tool_favourites"];
        let b = Bar::migrated(|k| off.contains(&k));
        for (id, shown) in [("marker", false), ("instrument", false), ("favourites", false), ("select", true), ("loupe", true), ("laser", true), ("tape", true), ("pen", true)] {
            assert_eq!(b.shown(id), shown, "{id}");
        }
        assert_eq!(Bar::migrated(|_| false), Bar::default());
        let row = &b.rows(all, false, false)[0];
        assert!(!row.contains(&"marker") && !row.contains(&"instrument") && !row.contains(&"favourites"));
        // (No divider is left dangling where the favourites were: widths | undo.)
        let w = row.iter().position(|i| *i == "widths").unwrap();
        assert_eq!(&row[w..w + 3], &["widths", "|", "undo"]);
    }

    #[test]
    fn back_stays_and_settings_stays_reachable() {
        let mut b = Bar::default();
        assert!(!can_hide("back"));
        b.set_shown("back", false);
        assert!(b.shown("back"));
        assert_eq!(Bar::parse("items=-back").items.iter().find(|it| it.id == "back").map(|it| it.shown), Some(true));
        // Settings hidden: the outline's head carries it.
        b.set_shown("settings", false);
        assert!(!b.shown("settings") && b.settings_in_outline());
        assert!(!b.rows(all, false, false)[0].contains(&"settings"));
        // The outline hidden too: settings stays in the bar.
        b.set_shown("outline", false);
        assert!(b.shown("settings"));
        assert!(b.rows(all, false, false)[0].contains(&"settings"));
        b.set_shown("settings", true);
        assert!(!b.settings_in_outline());
    }

    #[test]
    fn the_order_and_the_lower_bar_are_the_users() {
        let mut b = Bar::default();
        // Undo and redo first, the pen last; the eraser up into the upper bar.
        let undo = b.items.iter().position(|it| it.id == "undo").unwrap();
        b.move_item(undo, 0);
        let redo = b.items.iter().position(|it| it.id == "redo").unwrap();
        b.move_item(redo, 1);
        let pen = b.items.iter().position(|it| it.id == "pen").unwrap();
        b.move_item(pen, 99);
        b.set_lower("eraser", false);
        let one = &b.rows(all, false, false)[0];
        assert_eq!(&one[..4], &["undo", "redo", "|", "back"]);
        assert_eq!(one.last(), Some(&"pen"));
        assert_eq!(one[one.len() - 2], "|", "share | pen");
        let two = b.rows(all, true, false);
        assert!(two[0].contains(&"eraser") && !two[1].contains(&"eraser"));
        assert_eq!(two[1].last(), Some(&"pen"));
        // Everything up: one row left (no empty lower bar).
        for id in ITEMS.map(|(id, _)| id) {
            b.set_lower(id, false);
        }
        assert_eq!(b.rows(all, true, false).len(), 1);
        // A move past the end goes last; from past the end does nothing.
        let before = b.clone();
        b.move_item(500, 0);
        assert_eq!(b, before);
    }

    #[test]
    fn the_text_tools_take_the_first_pen_tools_place() {
        let b = Bar::default();
        let one = &b.rows(all, false, true)[0];
        assert_eq!(one, &vec!["back", "outline", "title", "settings", "split", "present", "|", "text_tools", "|", "undo", "redo", "|", "hand", "instrument", "loupe", "board", "add", "share"]);
        let two = b.rows(all, true, true);
        assert_eq!(two[1], vec!["text_tools"], "in the pens' bar");
        // Every pen tool hidden: still there (the box must be finished somehow).
        let mut h = Bar::default();
        for (id, g) in ITEMS {
            if is_tool(g) {
                h.set_shown(id, false);
            }
        }
        assert!(h.rows(all, false, true)[0].contains(&TEXT_TOOLS));
        assert!(!h.rows(all, false, false)[0].contains(&"pen"));
        // n0te Laptop has no pens but types too: the text tools still come.
        let laptop = |id: &str| matches!(group(id), Some(Group::Nav | Group::History)) || matches!(id, "add" | "share");
        assert_eq!(b.rows(laptop, false, false)[0], vec!["back", "outline", "title", "settings", "split", "present", "|", "undo", "redo", "|", "add", "share"]);
        assert!(b.rows(laptop, false, true)[0].contains(&TEXT_TOOLS));
        // Moved first: the text tools are first too.
        let mut m = Bar::default();
        let colors = m.items.iter().position(|it| it.id == "colors").unwrap();
        m.move_item(colors, 0);
        assert_eq!(m.rows(all, false, true)[0][0], TEXT_TOOLS);
    }
}
