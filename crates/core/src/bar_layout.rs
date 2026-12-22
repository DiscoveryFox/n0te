//! The bar editor's geometry (1.0, pkg L), the same on both apps: where the big bar, its buttons,
//! its grips, the drawer and a button's settings are in a window, and where something dragged
//! lands. Pure numbers (px = dp); the apps only draw them.

use crate::bars::{self, BarDef, Button, Pen, Place, Rows};

/// How far beside the bar a button still lands in it.
const REACH: f32 = 40.0;
/// How near an edge a dragged bar docks there.
pub const EDGE: f32 = 120.0;
/// The gap between two buttons, the room open for a dragged one, a grip's length.
const GAP: f32 = 4.0;
const SPOT: f32 = 60.0;
const GRIP: f32 = 30.0;
/// The window's margin; where the head ends.
const EDGE_IN: f32 = 24.0;
const HEAD: f32 = 92.0;
/// The settings of a button.
const POP_W: f32 = 372.0;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Area {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Area { x, y, w, h }
    }
    pub fn mid(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn holds(&self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.right() && y >= self.y && y <= self.bottom()
    }
}

/// The window the editor is in.
#[derive(Debug, Clone, Copy)]
pub struct View {
    pub w: f32,
    pub h: f32,
    pub left_handed: bool,
    pub english: bool,
    /// The program (settings_index::on): buttons it doesn't have aren't shown.
    pub platform: u8,
}

/// Where everything is.
#[derive(Debug, Clone, PartialEq)]
pub struct Geo {
    pub place: Place,
    /// How much smaller than drawn (the bar fits the window).
    pub k: f32,
    /// Each row's buttons as they stand on screen, left to right (top to bottom).
    pub rows: Vec<Vec<(String, Area)>>,
    /// Each row's frame.
    pub frames: Vec<Area>,
    pub grips: [Area; 2],
    /// The gap a dragged button would take.
    pub gap: Option<Area>,
    pub drawer: Area,
    /// Drawn from right to left (left-handed).
    pub mirrored: bool,
}

/// Where a dragged button or tile lands when let go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Land {
    /// In gap `k` (as the bar counts) of the `row`-th row shown.
    Gap { row: usize, k: usize },
    /// In that Fach.
    Fach(String),
    /// Beside the bar.
    Out,
}

/// What is dragged.
#[derive(Debug, Clone, PartialEq)]
pub enum Dragged {
    /// A button of the bar.
    Button(String),
    /// A new one, out of the drawer.
    New(Button),
}

/// How long a button is along the bar at full size.
fn len(d: &BarDef, b: &Button, up: bool, english: bool) -> f32 {
    let t = 52.0 * b.size.scale();
    match b.kind.as_str() {
        "divider" => 17.0,
        "space" => 34.0,
        "title" if !up => 120.0,
        "colors" => f32::from(d.colors) * 38.0 + 4.0,
        "widths" => f32::from(d.widths) * 32.0 + 4.0,
        _ if b.label && !up => t.max(b.name(english).chars().count() as f32 * 6.2 + 8.0),
        _ => t,
    }
}

/// The layout of `d` in the window; `skip`: a button being dragged (not in its place); `gap`: the
/// one open for it (row, place as the bar counts).
pub fn layout(d: &BarDef, v: &View, skip: Option<&str>, gap: Option<(usize, usize)>) -> Geo {
    let (w, h) = (v.w.max(320.0), v.h.max(320.0));
    let place = if v.left_handed { d.place.mirrored() } else { d.place };
    let up = place.upright();
    let mirrored = v.left_handed && !up;
    let pick = |low: Option<bool>| -> Vec<&Button> { d.buttons.iter().filter(|b| b.kind().is_some_and(|k| k.exists_on(v.platform)) && !(up && b.kind == "title") && low.is_none_or(|l| b.lower == l)).collect() };
    let sum = |r: &[&Button]| r.iter().map(|b| len(d, b, up, v.english) + GAP).sum::<f32>() + 2.0 * GRIP;
    let avail = if up { h - HEAD - EDGE_IN } else { w - 2.0 * EDGE_IN };
    let (one, upper, lower) = (pick(None), pick(Some(false)), pick(Some(true)));
    let two = !upper.is_empty()
        && !lower.is_empty()
        && match d.rows {
            Rows::Two => true,
            Rows::One => false,
            Rows::Auto => sum(&one) * 0.72 > avail,
        };
    let rows: Vec<Vec<&Button>> = if two { vec![upper, lower] } else { vec![one] };
    // (With the gap open the bar still keeps the margin.)
    let open_len = |i: usize, r: &[&Button]| match gap {
        Some(g) if g.0 == i => sum(r) - r.iter().filter(|b| Some(b.id.as_str()) == skip).map(|b| len(d, b, up, v.english) + GAP).sum::<f32>() + SPOT,
        _ => 0.0,
    };
    let longest = rows.iter().enumerate().map(|(i, r)| sum(r).max(open_len(i, r))).fold(1.0, f32::max);
    let k = (avail / longest).clamp(0.2, 1.0);
    let labels = rows.iter().flatten().any(|b| b.label);
    let across = (74.0 + if labels { 10.0 } else { 0.0 }) * k.max(0.7);
    let n = rows.len() as f32;
    let depth = n * across + (n - 1.0) * 8.0;
    let drawer_h = 388.0_f32.min((h - HEAD - EDGE_IN - if up { 0.0 } else { depth + 60.0 }).max(180.0));
    // The bar's near side: under the head, over the foot, at the sides, or where it floats.
    let start = match place {
        Place::Top => 104.0,
        Place::Bottom => h - EDGE_IN - depth,
        Place::Left => EDGE_IN,
        Place::Right => w - EDGE_IN - depth,
        Place::Float => (d.at[1] * h - depth / 2.0).clamp(104.0, (h - EDGE_IN - drawer_h - depth - 28.0).max(104.0)),
    };
    let drawer = match place {
        Place::Bottom => Area::new(EDGE_IN, (start - drawer_h - 20.0).max(HEAD), w - 48.0, drawer_h),
        Place::Left => Area::new(EDGE_IN + depth + 20.0, h - EDGE_IN - drawer_h, w - 68.0 - depth, drawer_h),
        Place::Right => Area::new(EDGE_IN, h - EDGE_IN - drawer_h, w - 68.0 - depth, drawer_h),
        _ => Area::new(EDGE_IN, h - EDGE_IN - drawer_h, w - 48.0, drawer_h),
    };
    let area = |along: f32, l: f32, cross: f32| if up { Area::new(cross, along, across, l) } else { Area::new(along, cross, l, across) };
    let (mut out, mut frames, mut open) = (Vec::new(), Vec::new(), None);
    let mut grips = [Area::default(); 2];
    for (i, r) in rows.iter().enumerate() {
        let cross = start + i as f32 * (across + 8.0);
        let mut r: Vec<&Button> = r.iter().copied().filter(|b| Some(b.id.as_str()) != skip).collect();
        let mut hole = gap.filter(|g| g.0 == i).map(|g| g.1.min(r.len()));
        if mirrored {
            hole = hole.map(|k| r.len() - k);
            r.reverse();
        }
        let l = (sum(&r) + if hole.is_some() { SPOT } else { 0.0 }) * k;
        let mid = match place {
            Place::Float => (d.at[0] * w).clamp(EDGE_IN + l / 2.0, (w - EDGE_IN - l / 2.0).max(EDGE_IN + l / 2.0)),
            _ if up => HEAD + avail / 2.0,
            _ => w / 2.0,
        };
        let from = mid - l / 2.0;
        let mut at = from + GRIP * k;
        let mut line = Vec::new();
        for (j, b) in r.iter().enumerate() {
            if hole == Some(j) {
                open = Some(area(at, SPOT * k, cross));
                at += SPOT * k;
            }
            let bl = len(d, b, up, v.english) * k;
            line.push((b.id.clone(), area(at, bl, cross)));
            at += bl + GAP * k;
        }
        if hole == Some(r.len()) {
            open = Some(area(at, SPOT * k, cross));
        }
        if i == 0 {
            grips = [area(from, GRIP * k, cross), area(from + l - GRIP * k, GRIP * k, cross)];
        }
        frames.push(area(from, l, cross));
        out.push(line);
    }
    Geo { place, k, rows: out, frames, grips, gap: open, drawer, mirrored }
}

impl Geo {
    /// Where button `id` is.
    pub fn button(&self, id: &str) -> Option<Area> {
        self.rows.iter().flatten().find(|x| x.0 == id).map(|x| x.1)
    }

    /// Row `i`'s ids as the bar counts them.
    fn ids(&self, i: usize) -> Vec<String> {
        let mut v: Vec<String> = self.rows.get(i).map(|r| r.iter().map(|x| x.0.clone()).collect()).unwrap_or_default();
        if self.mirrored {
            v.reverse();
        }
        v
    }

    /// Where the settings of button `id` hang: under the bar, over one at the foot, beside one at a
    /// side (their greatest height; a Fach's stay small: the drawer under them is where its
    /// buttons come from).
    pub fn popover(&self, d: &BarDef, v: &View, id: &str) -> Option<Area> {
        let at = self.button(id)?;
        let (first, last) = (self.frames.first()?, self.frames.last()?);
        let (w, h) = (v.w, v.h);
        let pw = POP_W.min(w - 48.0);
        let within = |x: f32, hi: f32| x.clamp(EDGE_IN, hi.max(EDGE_IN));
        let tall: f32 = if d.button(id).is_some_and(|b| b.kind == "fach") { 430.0 } else if self.place.upright() { 660.0 } else { 900.0 };
        let (mx, my) = at.mid();
        Some(match self.place {
            Place::Left | Place::Right => {
                let ph = tall.min(h - 116.0);
                let x = if self.place == Place::Left { last.right() + 18.0 } else { first.x - 18.0 - pw };
                Area::new(x, within(my - 80.0, h - EDGE_IN - ph).max(HEAD), pw, ph)
            }
            Place::Bottom => {
                let ph = tall.min(first.y - 18.0 - 84.0);
                Area::new(within(mx - pw / 2.0, w - EDGE_IN - pw), first.y - 18.0 - ph, pw, ph)
            }
            _ => {
                let y = last.bottom() + 18.0;
                Area::new(within(mx - pw / 2.0, w - EDGE_IN - pw), y, pw, tall.min(h - y - 16.0))
            }
        })
    }
}

/// Where the words beside a dragged button go (top left): beside the finger at (`x`, `y`), and off
/// the bar, whose `frames` are given; `len`: how wide they are.
pub fn hint_at(place: Place, frames: &[Area], w: f32, h: f32, x: f32, y: f32, len: f32) -> (f32, f32) {
    const TALL: f32 = 44.0;
    let mut hx = if x + 60.0 + len < w - EDGE_IN { x + 60.0 } else { x - 60.0 - len };
    let mut hy = y - 20.0;
    if let (Some(a), Some(b)) = (frames.first(), frames.last()) {
        if place.upright() {
            let (l, r) = (a.x.min(b.x), a.right().max(b.right()));
            if hx < r + 14.0 && hx + len > l - 14.0 {
                hx = if place == Place::Left { r + 14.0 } else { l - 14.0 - len };
            }
        } else if hy < b.bottom() + 14.0 && hy + TALL > a.y - 14.0 {
            let under = b.bottom() + 14.0;
            hy = if place == Place::Bottom || under + TALL > h - EDGE_IN { a.y - 14.0 - TALL } else { under };
        }
    }
    (hx.clamp(EDGE_IN, (w - EDGE_IN - len).max(EDGE_IN)), hy.clamp(80.0, (h - 70.0).max(80.0)))
}

/// Where `what` lands when let go at (`x`, `y`); `open`: the button whose settings show.
pub fn land(d: &BarDef, v: &View, what: &Dragged, open: Option<&str>, x: f32, y: f32) -> Land {
    let skip = if let Dragged::Button(id) = what { Some(id.as_str()) } else { None };
    let kind = match what {
        Dragged::New(b) => b.kind.as_str(),
        Dragged::Button(id) => d.button(id).map_or("", |b| b.kind.as_str()),
    };
    let g = layout(d, v, skip, None);
    // Into the Fach whose settings show, or onto one in the bar.
    if !matches!(kind, "fach" | "divider" | "space" | "title" | "colors" | "widths" | "favourites" | bars::BACK) {
        let fach = |id: &str| d.button(id).is_some_and(|b| b.kind == "fach");
        if let Some(f) = open.filter(|f| fach(f))
            && g.popover(d, v, f).is_some_and(|r| r.holds(x, y))
        {
            return Land::Fach(f.to_string());
        }
        for (id, r) in g.rows.iter().flatten().filter(|x| fach(&x.0)) {
            let (mx, my) = r.mid();
            let near = if g.place.upright() { (y - my).abs() < r.h * 0.3 && x > r.x && x < r.right() } else { (x - mx).abs() < r.w * 0.3 && y > r.y && y < r.bottom() };
            if near {
                return Land::Fach(id.clone());
            }
        }
    }
    let up = g.place.upright();
    let off = |r: &Area| if up { (x - r.mid().0).abs() - r.w / 2.0 } else { (y - r.mid().1).abs() - r.h / 2.0 };
    let past = |r: &Area| if up { (y - r.mid().1).abs() - r.h / 2.0 } else { (x - r.mid().0).abs() - r.w / 2.0 };
    let Some((row, frame)) = g.frames.iter().enumerate().min_by(|a, b| off(a.1).total_cmp(&off(b.1))) else { return Land::Out };
    if off(frame) > REACH || past(frame) > REACH * 1.5 {
        return Land::Out;
    }
    let mids: Vec<f32> = g.rows[row].iter().map(|(_, r)| if up { r.mid().1 } else { r.mid().0 }).collect();
    let k = bars::gap_at(&mids, if up { y } else { x });
    Land::Gap { row, k: if g.mirrored { mids.len() - k } else { k } }
}

/// Lets `what` go at `to`. Returns the id of a new button in the bar ("" none).
pub fn drop(d: &mut BarDef, v: &View, what: Dragged, to: &Land) -> String {
    let skip = if let Dragged::Button(id) = &what { Some(id.as_str()) } else { None };
    let g = layout(d, v, skip, None);
    let two = g.rows.len() > 1;
    match (what, to) {
        (Dragged::Button(id), Land::Gap { row, k }) => {
            let ids = g.ids(*row);
            d.move_to(&id, &ids.iter().map(String::as_str).collect::<Vec<_>>(), *k, two.then_some(*row == 1));
        }
        (Dragged::New(b), Land::Gap { row, k }) => {
            let ids = g.ids(*row);
            return d.insert(&ids.iter().map(String::as_str).collect::<Vec<_>>(), *k, two.then_some(*row == 1), b);
        }
        (Dragged::New(b), Land::Fach(f)) => {
            d.add_inner(f, b);
        }
        (Dragged::Button(id), Land::Fach(f)) => {
            if let Some(b) = d.button(&id).cloned()
                && d.add_inner(f, b)
            {
                d.remove(&id);
            }
        }
        (Dragged::Button(id), Land::Out) => {
            d.remove(&id);
        }
        (Dragged::New(_), Land::Out) => {}
    }
    String::new()
}

/// A tapped tile goes to the bar's end, into the open Fach, or (already there) nowhere: the id of
/// the button it is now ("" in a Fach).
pub fn tap_tile(d: &mut BarDef, b: Button, open: Option<&str>) -> String {
    if let Some(f) = open.filter(|f| d.button(f).is_some_and(|b| b.kind == "fach")) {
        let f = f.to_string();
        d.add_inner(&f, b);
        return String::new();
    }
    let once = !b.kind().is_some_and(|k| k.many) || (b.kind == "pen" && b.pen.is_none());
    if once && let Some(there) = d.buttons.iter().find(|x| x.kind == b.kind && x.pen.is_none()) {
        return there.id.clone();
    }
    let ids: Vec<String> = d.buttons.iter().map(|b| b.id.clone()).collect();
    d.insert(&ids.iter().map(String::as_str).collect::<Vec<_>>(), ids.len(), None, b)
}

/// Pen `pen` of another kind: a marker is broad and never dashed, a pen thin.
pub fn pen_as(pen: &Pen, kind: &str) -> Pen {
    let marker = kind == "MARKER";
    let width = match (marker, pen.marker()) {
        (true, false) => 12.0,
        (false, true) => 2.0,
        _ => pen.width,
    };
    Pen { kind: kind.into(), width, dash: if marker { 0 } else { pen.dash }, ..pen.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings_index::on;

    fn view(w: f32, h: f32) -> View {
        View { w, h, left_handed: false, english: false, platform: on::ANDROID }
    }
    fn new(kind: &str) -> Dragged {
        Dragged::New(bars::fresh(kind, None, on::ANDROID, false))
    }

    #[test]
    fn the_bar_fits_its_window_at_every_place() {
        for (w, h) in [(1280.0, 860.0), (900.0, 1400.0), (700.0, 500.0)] {
            for place in Place::ALL {
                let d = BarDef { place, ..BarDef::writing() };
                let g = layout(&d, &view(w, h), None, None);
                for r in g.frames.iter().chain(g.rows.iter().flatten().map(|x| &x.1)) {
                    assert!(r.x >= 0.0 && r.right() <= w + 0.5 && r.y >= 80.0 && r.bottom() <= h + 0.5, "{place:?} {w}×{h}: {r:?}");
                }
                assert!(g.drawer.h >= 180.0 && g.drawer.w > 0.0);
                // Nothing is left out (a bar at a side has no title).
                let shown = g.rows.iter().map(Vec::len).sum::<usize>();
                let all = d.buttons.iter().filter(|b| b.kind().unwrap().exists_on(on::ANDROID)).count();
                assert_eq!(shown, all - usize::from(place.upright() && d.holds("title")), "{place:?}");
            }
        }
    }

    #[test]
    fn a_tile_let_go_in_a_gap_stands_there() {
        let v = view(1280.0, 860.0);
        let mut d = BarDef { rows: Rows::One, ..BarDef::writing() };
        let g = layout(&d, &v, None, None);
        let (a, b) = (&g.rows[0][3], &g.rows[0][4]);
        let x = (a.1.right() + b.1.x) / 2.0;
        let to = land(&d, &v, &new("mark"), None, x, a.1.mid().1);
        assert_eq!(to, Land::Gap { row: 0, k: 4 });
        assert!(layout(&d, &v, None, Some((0, 4))).gap.is_some());
        let id = drop(&mut d, &v, new("mark"), &to);
        let after = layout(&d, &v, None, None);
        assert_eq!(after.rows[0][4].0, id);
        assert_eq!(after.rows[0][3].0, a.0);
        // Far below the bar nothing happens to a tile; a button goes, "Zurück" stays.
        assert_eq!(land(&d, &v, &new("graph"), None, x, 600.0), Land::Out);
        drop(&mut d, &v, Dragged::Button(id.clone()), &Land::Out);
        assert!(d.button(&id).is_none());
        drop(&mut d, &v, Dragged::Button("back".into()), &Land::Out);
        assert!(d.button("back").is_some());
    }

    #[test]
    fn mirrored_for_left_handed_people_the_gap_is_where_it_shows() {
        let v = View { left_handed: true, ..view(1280.0, 860.0) };
        let mut d = BarDef { rows: Rows::One, ..BarDef::writing() };
        let g = layout(&d, &v, None, None);
        assert_eq!(g.rows[0].last().unwrap().0, "back");
        let (a, b) = (g.rows[0][3].clone(), g.rows[0][4].clone());
        let to = land(&d, &v, &new("mark"), None, (a.1.right() + b.1.x) / 2.0, a.1.mid().1);
        let id = drop(&mut d, &v, new("mark"), &to);
        let after = layout(&d, &v, None, None);
        assert_eq!((after.rows[0][3].0.as_str(), after.rows[0][4].0.as_str()), (a.0.as_str(), id.as_str()));
        // A bar on the left is on the right.
        d.place = Place::Left;
        assert_eq!(layout(&d, &v, None, None).place, Place::Right);
    }

    #[test]
    fn a_fach_takes_what_is_dropped_on_it_or_its_settings() {
        let v = view(1280.0, 860.0);
        let mut d = BarDef { rows: Rows::One, ..BarDef::writing() };
        let fach = tap_tile(&mut d, bars::fresh("fach", None, on::ANDROID, false), None);
        let g = layout(&d, &v, None, None);
        let (x, y) = g.button(&fach).unwrap().mid();
        let to = land(&d, &v, &new("graph"), None, x, y);
        assert_eq!(to, Land::Fach(fach.clone()));
        drop(&mut d, &v, new("graph"), &to);
        assert!(d.button(&fach).unwrap().inner.iter().any(|i| i.kind == "graph"));
        let p = g.popover(&d, &v, &fach).unwrap();
        assert_eq!(land(&d, &v, &new("pdf"), Some(&fach), p.mid().0, p.mid().1), Land::Fach(fach.clone()));
        // No Fach in a Fach.
        assert_ne!(land(&d, &v, &new("fach"), None, x, y), Land::Fach(fach));
    }

    #[test]
    fn a_tapped_tile_is_added_once() {
        let mut d = BarDef::writing();
        let n = d.buttons.len();
        let id = tap_tile(&mut d, bars::fresh("mark", None, on::ANDROID, false), None);
        assert_eq!(tap_tile(&mut d, bars::fresh("mark", None, on::ANDROID, false), None), id);
        assert_eq!(d.buttons.len(), n + 1);
        assert_eq!(d.buttons.last().unwrap().id, id);
        assert_ne!(tap_tile(&mut d, bars::fresh("timer", None, on::ANDROID, false), None), tap_tile(&mut d, bars::fresh("timer", None, on::ANDROID, false), None));
    }

    #[test]
    fn the_hint_stays_off_the_bar_and_the_gap_inside_the_margin() {
        let (w, h) = (1280.0, 800.0);
        let mut d = BarDef::writing();
        for place in [Place::Top, Place::Bottom, Place::Left, Place::Right, Place::Float] {
            d.place = place;
            let v = View { w, h, left_handed: false, english: false, platform: on::ANDROID };
            let g = layout(&d, &v, None, Some((0, 2)));
            for f in &g.frames {
                assert!(f.x >= EDGE_IN - 0.5 && f.right() <= w - EDGE_IN + 0.5 && f.bottom() <= h - EDGE_IN + 0.5, "{place:?} {f:?}");
                // The finger anywhere on the bar: the words are beside it, whole in the window.
                for t in [0.05, 0.5, 0.95] {
                    let (x, y) = if place.upright() { (f.mid().0, f.y + f.h * t) } else { (f.x + f.w * t, f.mid().1) };
                    let (hx, hy) = hint_at(place, &g.frames, w, h, x, y, 420.0);
                    let hint = Area::new(hx, hy, 420.0, 44.0);
                    assert!(hx >= EDGE_IN && hint.right() <= w - EDGE_IN && hint.bottom() <= h, "{place:?} {hint:?}");
                    assert!(g.frames.iter().all(|f| hint.right() <= f.x || hint.x >= f.right() || hint.bottom() <= f.y || hint.y >= f.bottom()), "{place:?} {hint:?} over {f:?}");
                }
            }
        }
        // Away from the bar: beside the finger, on its other side at the window's edge.
        let g = layout(&BarDef::writing(), &View { w, h, left_handed: false, english: false, platform: on::ANDROID }, None, None);
        assert_eq!(hint_at(Place::Top, &g.frames, w, h, 400.0, 500.0, 300.0), (460.0, 480.0));
        assert_eq!(hint_at(Place::Top, &g.frames, w, h, 1100.0, 500.0, 300.0), (740.0, 480.0));
    }
}
