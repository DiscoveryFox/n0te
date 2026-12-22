//! "Seiten teilen" (1.0): the notebook as a map to pick pages from, the same on every device.
//! Rows of pages top to bottom (each main page with its side pages left and right of it, in
//! columns "Links · Seiten · Rechts 1 …"), groups as frames around their rows, boards wide.
//! Picking goes by page, row, column, group, a dragged frame or a preset (everything, only the
//! main pages, the marked ones); the picked pages become the PDF's order (as the notebook has
//! them, or as dragged by hand).
//!
//! Coordinates are map units: dp (logical px) at 100 %; the apps draw the map scaled by their
//! zoom, with a strip at the left for the row numbers and one at the top for the column names
//! ([`GUTTER_LEFT`], [`GUTTER_TOP`], screen units).

use std::collections::HashSet;

use crate::ink::Rect;
use crate::layout::A4_W;
use crate::notebook::{ExportOrder, OutlineRow, SheetSpec};

/// An A4 page's width in the main column at 100 %.
pub const MAIN_W: f32 = 175.0;
/// Side pages are drawn a little smaller than main pages (the main column leads).
pub const SIDE_SCALE: f32 = 0.83;
/// The widest and narrowest a page is drawn (other formats in proportion to A4, then fitted).
pub const MAX_W: f32 = 350.0;
pub const MIN_W: f32 = 60.0;
/// Height over width a page is drawn with at most and at least: a 5 m long page shows its top.
pub const MAX_ASPECT: f32 = 1.8;
pub const MIN_ASPECT: f32 = 0.3;
/// A board in the main column: wide, over the side columns next to it (a row without side pages).
pub const BOARD_W: f32 = 455.0;
pub const BOARD_H: f32 = 170.0;
/// Between columns and between rows.
pub const COL_GAP: f32 = 60.0;
pub const ROW_GAP: f32 = 45.0;
/// A group's frame around the columns (each level further out by [`GROUP_INSET`]).
pub const GROUP_PAD: f32 = 42.0;
pub const GROUP_INSET: f32 = 18.0;
/// From a frame's top (its name sits on that line) to its first row, from its last row to its bottom.
pub const GROUP_TOP: f32 = 64.0;
pub const GROUP_BOTTOM: f32 = 34.0;
/// Around everything.
pub const MARGIN: f32 = 24.0;
/// The strips the apps keep for the row numbers (left) and the column names (top), screen units.
pub const GUTTER_LEFT: f32 = 60.0;
pub const GUTTER_TOP: f32 = 34.0;
/// The zooms − and + step through, and how far zooming goes.
pub const ZOOMS: [f32; 9] = [0.2, 0.25, 0.33, 0.4, 0.5, 0.67, 0.8, 1.0, 1.5];
pub const MIN_ZOOM: f32 = 0.15;
pub const MAX_ZOOM: f32 = 2.0;

/// A page on the map.
#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
    pub sheet_id: String,
    pub node: String,
    /// 0 a main page, -1, -2 … left of it (outward), 1, 2 … right (as `layout::Placed`).
    pub side: i32,
    /// How many side pages its row has on that side (0 for a main page): "2 · rechts" when
    /// alone there, "2 · rechts 1" when there are more.
    pub of: u32,
    /// Page number over all pages; side pages carry their page's.
    pub number: u32,
    /// Index into [`PageMap::rows`] and [`PageMap::columns`].
    pub row: usize,
    pub column: usize,
    pub rect: Rect,
    pub spec: SheetSpec,
    /// A main page's title (side pages have none).
    pub title: String,
    /// The groups it lies in, outermost first.
    pub groups: Vec<String>,
    /// Marked to find again ("Gemerkte").
    pub marked: bool,
}

impl Tile {
    pub fn is_board(&self) -> bool {
        self.spec.is_board()
    }
}

/// A main page and its side pages: one row, its number at the left.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub number: u32,
    pub node: String,
    pub y0: f32,
    pub y1: f32,
    /// Its tiles (indices into [`PageMap::tiles`]), left to right.
    pub tiles: Vec<usize>,
}

/// A column: the main pages (side 0) or the n-th side pages to the left (-n) or right (n).
#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub side: i32,
    /// How many columns there are on its side ("Links" alone, else "Links 1", "Links 2").
    pub of: u32,
    pub x0: f32,
    pub x1: f32,
}

/// A group as a frame around its rows, its name on the frame's top line.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub node: String,
    pub title: String,
    pub depth: u32,
    pub rect: Rect,
}

/// A dashed line from a page to the side page next to it (`x0` → `x1` at `y`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Link {
    pub x0: f32,
    pub x1: f32,
    pub y: f32,
}

/// How many of some pages are picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Share {
    None,
    Some,
    All,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PageMap {
    /// In the notebook's reading order: per row the left side pages outermost first, the page,
    /// the right ones (the order of [`ExportOrder::Inline`]).
    pub tiles: Vec<Tile>,
    pub rows: Vec<Row>,
    /// Left to right.
    pub columns: Vec<Column>,
    /// Outer frames before the ones inside them.
    pub frames: Vec<Frame>,
    pub links: Vec<Link>,
    /// Everything with [`MARGIN`] around it, from (0, 0).
    pub bounds: Rect,
}

/// How large a page is drawn (side pages a little smaller; boards wide, or 4:3 beside a page).
pub fn tile_size(spec: &SheetSpec, side: bool) -> (f32, f32) {
    let k = if side { SIDE_SCALE } else { 1.0 };
    if spec.is_board() {
        return if side { (MAIN_W * k, MAIN_W * k * 0.75) } else { (BOARD_W, BOARD_H) };
    }
    let w = (spec.width * MAIN_W / A4_W).clamp(MIN_W, MAX_W) * k;
    let aspect = (spec.height / spec.width.max(1.0)).clamp(MIN_ASPECT, MAX_ASPECT);
    (w, w * aspect)
}

struct Open {
    node: String,
    title: String,
    depth: u32,
    y0: f32,
}

/// Lays out every page of the notebook (`rows`: `outline(true)`, groups expanded, so pages in
/// folded groups are there too); `marked`: the marked pages' nodes.
pub fn page_map(rows: &[OutlineRow], marked: &[String]) -> PageMap {
    let marked: HashSet<&str> = marked.iter().map(String::as_str).collect();
    // The columns: as many on each side as the row with the most, each as wide as its widest page.
    let (mut lefts, mut rights) = (0usize, 0usize);
    for r in rows {
        if let OutlineRow::Sheet { left, right, .. } = r {
            lefts = lefts.max(left.len());
            rights = rights.max(right.len());
        }
    }
    let side_w = MAIN_W * SIDE_SCALE;
    let mut widths: Vec<f32> = (0..lefts + 1 + rights).map(|i| if i == lefts { MAIN_W } else { side_w }).collect();
    for r in rows {
        if let OutlineRow::Sheet { spec, left, right, .. } = r {
            if !spec.is_board() {
                widths[lefts] = widths[lefts].max(tile_size(spec, false).0);
            }
            for (i, s) in left.iter().enumerate() {
                widths[lefts - 1 - i] = widths[lefts - 1 - i].max(tile_size(&s.spec, true).0);
            }
            for (i, s) in right.iter().enumerate() {
                widths[lefts + 1 + i] = widths[lefts + 1 + i].max(tile_size(&s.spec, true).0);
            }
        }
    }
    let mut columns = Vec::with_capacity(widths.len());
    let mut x = 0.0;
    for (i, w) in widths.iter().enumerate() {
        let side = i as i32 - lefts as i32;
        let of = if side < 0 { lefts } else if side > 0 { rights } else { 0 } as u32;
        columns.push(Column { side, of, x0: x, x1: x + w });
        x += w + COL_GAP;
    }
    let col_of = |side: i32| (side + lefts as i32) as usize;

    let mut map = PageMap { columns, ..Default::default() };
    let mut open: Vec<Open> = Vec::new();
    let mut closed: Vec<(Open, f32)> = Vec::new();
    let mut y = 0.0f32;
    let close_to = |depth: u32, open: &mut Vec<Open>, closed: &mut Vec<(Open, f32)>, y: &mut f32| {
        while open.last().is_some_and(|g| g.depth >= depth) {
            let g = open.pop().expect("an open group");
            let bottom = (*y - ROW_GAP).max(g.y0 + 8.0) + GROUP_BOTTOM;
            closed.push((g, bottom));
            *y = bottom + ROW_GAP;
        }
    };
    let mut number = 0u32;
    for r in rows {
        match r {
            OutlineRow::Group { node, depth, title, .. } => {
                close_to(*depth, &mut open, &mut closed, &mut y);
                open.push(Open { node: node.clone(), title: title.clone(), depth: *depth, y0: y });
                y += GROUP_TOP;
            }
            OutlineRow::Sheet { node, depth, sheet_id, title, spec, left, right } => {
                close_to(*depth, &mut open, &mut closed, &mut y);
                number += 1;
                let row = map.rows.len();
                let groups: Vec<String> = open.iter().map(|g| g.node.clone()).collect();
                // The sizes first: the row is as tall as its tallest page, each page in its middle.
                let alone = left.is_empty() && right.is_empty();
                let main = {
                    let c = &map.columns[col_of(0)];
                    if spec.is_board() && !alone { (c.x1 - c.x0, (c.x1 - c.x0) * 0.75) } else { tile_size(spec, false) }
                };
                let lefts_sz: Vec<(f32, f32)> = left.iter().map(|s| tile_size(&s.spec, true)).collect();
                let rights_sz: Vec<(f32, f32)> = right.iter().map(|s| tile_size(&s.spec, true)).collect();
                let h = lefts_sz.iter().chain(rights_sz.iter()).map(|s| s.1).fold(main.1, f32::max);
                let place = |side: i32, (w, th): (f32, f32)| {
                    let c = &map.columns[col_of(side)];
                    let cx = (c.x0 + c.x1) / 2.0;
                    let top = y + (h - th) / 2.0;
                    Rect::new(cx - w / 2.0, top, cx + w / 2.0, top + th)
                };
                let mut idx = Vec::with_capacity(1 + left.len() + right.len());
                let mut tile = |sheet_id: &str, node: &str, side: i32, of: usize, rect: Rect, spec: &SheetSpec, title: &str| {
                    idx.push(map.tiles.len());
                    map.tiles.push(Tile {
                        sheet_id: sheet_id.to_string(),
                        node: node.to_string(),
                        side,
                        of: of as u32,
                        number,
                        row,
                        column: col_of(side),
                        rect,
                        spec: spec.clone(),
                        title: title.to_string(),
                        groups: groups.clone(),
                        marked: marked.contains(node),
                    });
                };
                let main_rect = place(0, main);
                let left_rects: Vec<Rect> = lefts_sz.iter().enumerate().map(|(i, s)| place(-(i as i32 + 1), *s)).collect();
                let right_rects: Vec<Rect> = rights_sz.iter().enumerate().map(|(i, s)| place(i as i32 + 1, *s)).collect();
                for (i, s) in left.iter().enumerate().rev() {
                    tile(&s.sheet_id, &s.node, -(i as i32 + 1), left.len(), left_rects[i], &s.spec, "");
                }
                tile(sheet_id, node, 0, 0, main_rect, spec, title);
                for (i, s) in right.iter().enumerate() {
                    tile(&s.sheet_id, &s.node, i as i32 + 1, right.len(), right_rects[i], &s.spec, "");
                }
                // Dashed lines from the page out to its side pages, at the row's middle.
                let mid = y + h / 2.0;
                let mut inner = main_rect;
                for r in &left_rects {
                    map.links.push(Link { x0: r.x1, x1: inner.x0, y: mid });
                    inner = *r;
                }
                let mut inner = main_rect;
                for r in &right_rects {
                    map.links.push(Link { x0: inner.x1, x1: r.x0, y: mid });
                    inner = *r;
                }
                map.rows.push(Row { number, node: node.clone(), y0: y, y1: y + h, tiles: idx });
                y += h + ROW_GAP;
            }
        }
    }
    close_to(0, &mut open, &mut closed, &mut y);

    // Frames around everything drawn (boards may be wider than the columns), deeper ones inside.
    let mut span = map.columns.iter().fold(Rect::EMPTY, |r, c| r.union(&Rect::new(c.x0, 0.0, c.x1, 0.0)));
    for t in &map.tiles {
        span = span.union(&Rect::new(t.rect.x0, 0.0, t.rect.x1, 0.0));
    }
    let deepest = closed.iter().map(|(g, _)| g.depth).max().unwrap_or(0);
    closed.sort_by(|a, b| a.0.y0.total_cmp(&b.0.y0).then(a.0.depth.cmp(&b.0.depth)));
    for (g, bottom) in closed {
        let out = GROUP_PAD + (deepest - g.depth) as f32 * GROUP_INSET;
        map.frames.push(Frame { node: g.node, title: g.title, depth: g.depth, rect: Rect::new(span.x0 - out, g.y0, span.x1 + out, bottom) });
    }

    // From (MARGIN, MARGIN): a frame's name stands a little above its top line.
    let mut all = span;
    for t in &map.tiles {
        all = all.union(&t.rect);
    }
    for f in &map.frames {
        all = all.union(&f.rect).union(&Rect::new(f.rect.x0, f.rect.y0 - 12.0, f.rect.x0, f.rect.y0));
    }
    let (dx, dy) = (MARGIN - all.x0, MARGIN - all.y0);
    let shift = |r: &mut Rect| *r = Rect::new(r.x0 + dx, r.y0 + dy, r.x1 + dx, r.y1 + dy);
    for t in &mut map.tiles {
        shift(&mut t.rect);
    }
    for f in &mut map.frames {
        shift(&mut f.rect);
    }
    for c in &mut map.columns {
        c.x0 += dx;
        c.x1 += dx;
    }
    for r in &mut map.rows {
        r.y0 += dy;
        r.y1 += dy;
    }
    for l in &mut map.links {
        l.x0 += dx;
        l.x1 += dx;
        l.y += dy;
    }
    map.bounds = Rect::new(0.0, 0.0, all.x1 + dx + MARGIN, all.y1 + dy + MARGIN);
    map
}

impl PageMap {
    fn ids(&self, keep: impl Fn(&Tile) -> bool) -> Vec<String> {
        self.tiles.iter().filter(|t| keep(t)).map(|t| t.sheet_id.clone()).collect()
    }

    /// Every page ("Alles").
    pub fn all_ids(&self) -> Vec<String> {
        self.ids(|_| true)
    }

    /// The main pages, no side pages ("Nur Hauptseiten").
    pub fn main_ids(&self) -> Vec<String> {
        self.ids(|t| t.side == 0)
    }

    /// The marked pages ("Gemerkte").
    pub fn marked_ids(&self) -> Vec<String> {
        self.ids(|t| t.marked)
    }

    /// A row's pages (its number tapped).
    pub fn row_ids(&self, row: usize) -> Vec<String> {
        self.rows.get(row).map(|r| r.tiles.iter().map(|&i| self.tiles[i].sheet_id.clone()).collect()).unwrap_or_default()
    }

    /// A column's pages (its name tapped).
    pub fn column_ids(&self, column: usize) -> Vec<String> {
        self.ids(|t| t.column == column)
    }

    /// The pages in a group, also in the groups inside it (its name tapped).
    pub fn group_ids(&self, node: &str) -> Vec<String> {
        self.ids(|t| t.groups.iter().any(|g| g == node))
    }

    /// The pages a dragged frame touches (`r` in map units).
    pub fn in_frame(&self, r: Rect) -> Vec<String> {
        self.ids(|t| t.rect.intersects(&r))
    }

    /// The page at (`x`, `y`) (a few units around each count, for fingers).
    pub fn tile_at(&self, x: f32, y: f32) -> Option<&Tile> {
        self.tiles.iter().rev().find(|t| t.rect.inflate(4.0).contains(x, y))
    }

    pub fn tile(&self, sheet_id: &str) -> Option<&Tile> {
        self.tiles.iter().find(|t| t.sheet_id == sheet_id)
    }

    /// The picked pages (`picked`, any order) in the order the notebook gives the PDF:
    /// side pages beside theirs ([`ExportOrder::Inline`], also for `AsListed`) or at the end.
    pub fn natural(&self, picked: &HashSet<&str>, order: ExportOrder) -> Vec<String> {
        let keep = |t: &&Tile| picked.contains(t.sheet_id.as_str());
        match order {
            ExportOrder::SidesAtEnd => {
                let mains = self.tiles.iter().filter(|t| t.side == 0).filter(keep);
                let sides = self.tiles.iter().filter(|t| t.side != 0).filter(keep);
                mains.chain(sides).map(|t| t.sheet_id.clone()).collect()
            }
            ExportOrder::Inline | ExportOrder::AsListed => self.tiles.iter().filter(keep).map(|t| t.sheet_id.clone()).collect(),
        }
    }

    /// The PDF's order after the picks changed: `prev` (perhaps dragged into an order of its
    /// own) without the pages no longer picked; each page picked anew right after the last of
    /// the listed pages that come before it in the notebook's order (`order`), else at the
    /// start. Without a hand-made order that is simply [`PageMap::natural`].
    pub fn merged(&self, prev: &[String], picked: &HashSet<&str>, order: ExportOrder) -> Vec<String> {
        let known: HashSet<&str> = self.tiles.iter().map(|t| t.sheet_id.as_str()).collect();
        let mut out: Vec<String> = Vec::new();
        for id in prev {
            if picked.contains(id.as_str()) && known.contains(id.as_str()) && !out.contains(id) {
                out.push(id.clone());
            }
        }
        let all: HashSet<&str> = known.clone();
        let natural = self.natural(&all, order);
        for (i, id) in natural.iter().enumerate() {
            if !picked.contains(id.as_str()) || out.contains(id) {
                continue;
            }
            let at = natural[..i].iter().filter_map(|p| out.iter().position(|o| o == p)).max().map_or(0, |p| p + 1);
            out.insert(at, id.clone());
        }
        out
    }

    /// The zoom the map opens with in a view `w` × `h` (screen units): all its columns side by
    /// side if that leaves the pages readable, between 25 % and 50 %.
    pub fn fit_zoom(&self, w: f32, _h: f32) -> f32 {
        let room = (w - GUTTER_LEFT).max(1.0);
        (room / self.bounds.width().max(1.0)).clamp(0.25, 0.5)
    }

    /// Where the view's top left is (map units) for a wished one: the map stays in view — the
    /// middle when it is narrower than the view, its top when it is shorter.
    pub fn clamp_camera(&self, x: f32, y: f32, zoom: f32, w: f32, h: f32) -> (f32, f32) {
        let seen_w = (w - GUTTER_LEFT).max(1.0) / zoom;
        let seen_h = (h - GUTTER_TOP).max(1.0) / zoom;
        let (mw, mh) = (self.bounds.width(), self.bounds.height());
        let x = if mw <= seen_w { (mw - seen_w) / 2.0 } else { x.clamp(0.0, mw - seen_w) };
        let y = if mh <= seen_h { 0.0 } else { y.clamp(0.0, mh - seen_h) };
        (x, y)
    }
}

/// How many of `ids` are in `picked`.
pub fn share(ids: &[String], picked: &HashSet<&str>) -> Share {
    let n = ids.iter().filter(|i| picked.contains(i.as_str())).count();
    if n == 0 {
        Share::None
    } else if n == ids.len() {
        Share::All
    } else {
        Share::Some
    }
}

/// A tap on a row number, a column name, a group's name or a dragged frame: when all of `ids`
/// are picked they are dropped, else the missing ones are picked too.
pub fn toggle(picked: &[String], ids: &[String]) -> Vec<String> {
    if ids.is_empty() {
        return picked.to_vec();
    }
    let have: HashSet<&str> = picked.iter().map(String::as_str).collect();
    if ids.iter().all(|i| have.contains(i.as_str())) {
        let drop: HashSet<&str> = ids.iter().map(String::as_str).collect();
        picked.iter().filter(|p| !drop.contains(p.as_str())).cloned().collect()
    } else {
        let mut out = picked.to_vec();
        for i in ids {
            if !have.contains(i.as_str()) && !out.contains(i) {
                out.push(i.clone());
            }
        }
        out
    }
}

/// `order` with the entry at `from` moved to `to` (a row of the PDF's list dragged).
pub fn moved(order: &[String], from: usize, to: usize) -> Vec<String> {
    let mut out = order.to_vec();
    if from < out.len() {
        let id = out.remove(from);
        out.insert(to.min(out.len()), id);
    }
    out
}

/// The zoom menu's − (`up` false) or + from `now`: the next of [`ZOOMS`] that way.
pub fn zoom_step(now: f32, up: bool) -> f32 {
    let next = if up { ZOOMS.iter().copied().find(|z| *z > now + 0.005) } else { ZOOMS.iter().rev().copied().find(|z| *z < now - 0.005) };
    next.unwrap_or(now).clamp(MIN_ZOOM, MAX_ZOOM)
}

/// The view's top left after zooming from `from` to `to` about the screen point (`sx`, `sy`)
/// (relative to the view, gutters included): the map point under it stays there.
pub fn zoom_about(x: f32, y: f32, from: f32, to: f32, sx: f32, sy: f32) -> (f32, f32) {
    let (px, py) = ((sx - GUTTER_LEFT) / from + x, (sy - GUTTER_TOP) / from + y);
    (px - (sx - GUTTER_LEFT) / to, py - (sy - GUTTER_TOP) / to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notebook::{Background, Notebook, Side};

    fn a4() -> SheetSpec {
        SheetSpec::a4(Background::Grid)
    }

    /// The board's notebook: page 1 with a right side page, page 2 with one left and two right
    /// ones, a group "Integrale" with pages 3 and 4 (4 with one left, one right), a board.
    fn board_notebook() -> (Notebook, Vec<String>) {
        let nb = Notebook::create(1, "Karte").unwrap();
        let (p1, s1) = nb.add_sheet(None, 0, &a4()).unwrap();
        let (_, r11) = nb.add_side_sheet(&p1, Side::Right, 0, &SheetSpec::a4(Background::Lines)).unwrap();
        let (p2, s2) = nb.add_sheet(None, 1, &a4()).unwrap();
        let (_, l21) = nb.add_side_sheet(&p2, Side::Left, 0, &SheetSpec::a4(Background::Blank)).unwrap();
        let (_, r21) = nb.add_side_sheet(&p2, Side::Right, 0, &SheetSpec::a4(Background::Lines)).unwrap();
        let (_, r22) = nb.add_side_sheet(&p2, Side::Right, 1, &SheetSpec::a4(Background::Dots)).unwrap();
        let g = nb.add_group(None, 2, "Kapitel 2 · Integrale").unwrap();
        let (_, s3) = nb.add_sheet(Some(&g), 0, &SheetSpec::a4(Background::Text)).unwrap();
        let (p4, s4) = nb.add_sheet(Some(&g), 1, &a4()).unwrap();
        let (_, l41) = nb.add_side_sheet(&p4, Side::Left, 0, &a4()).unwrap();
        let (_, r41) = nb.add_side_sheet(&p4, Side::Right, 0, &SheetSpec::a4(Background::Lines)).unwrap();
        let (_, s5) = nb.add_sheet(None, 3, &SheetSpec::board()).unwrap();
        (nb, vec![s1, r11, s2, l21, r21, r22, s3, s4, l41, r41, s5])
    }

    fn set(v: &[String]) -> HashSet<&str> {
        v.iter().map(String::as_str).collect()
    }

    #[test]
    fn the_notebook_lies_in_rows_and_columns_with_groups_framed() {
        let (nb, ids) = board_notebook();
        let [s1, r11, s2, l21, r21, r22, s3, s4, l41, r41, s5] = ids.as_slice() else { panic!() };
        let map = page_map(&nb.outline(true), &[]);
        // Links · Seiten · Rechts 1 · Rechts 2.
        assert_eq!(map.columns.iter().map(|c| (c.side, c.of)).collect::<Vec<_>>(), vec![(-1, 1), (0, 0), (1, 2), (2, 2)]);
        assert!(map.columns.windows(2).all(|w| (w[1].x0 - w[0].x1 - COL_GAP).abs() < 1e-3), "columns a gap apart");
        assert_eq!(map.rows.len(), 5);
        assert_eq!(map.rows.iter().map(|r| r.number).collect::<Vec<_>>(), vec![1, 2, 3, 4, 5]);
        // Reading order: left side pages, the page, the right ones.
        let order: Vec<&str> = map.tiles.iter().map(|t| t.sheet_id.as_str()).collect();
        assert_eq!(order, vec![s1, r11, l21, s2, r21, r22, s3, l41, s4, r41, s5].iter().map(|s| s.as_str()).collect::<Vec<_>>());
        let t = |id: &str| map.tile(id).unwrap();
        // Side pages in their columns, a little smaller, in the middle of their row.
        assert_eq!((t(l21).column, t(s2).column, t(r21).column, t(r22).column), (0, 1, 2, 3));
        assert!(t(r21).rect.width() < t(s2).rect.width());
        let mid = |r: &Rect| (r.y0 + r.y1) / 2.0;
        assert!((mid(&t(r21).rect) - mid(&t(s2).rect)).abs() < 1e-3);
        assert_eq!((t(r21).of, t(r22).side, t(l21).side, t(r11).of), (2, 2, -1, 1));
        // Rows go down, a gap apart.
        assert!(map.rows.windows(2).all(|w| w[1].y0 >= w[0].y1 + ROW_GAP - 1e-3));
        // The group's frame holds rows 3 and 4 and nothing else, its name on its top line.
        assert_eq!(map.frames.len(), 1);
        let f = &map.frames[0];
        assert_eq!(f.title, "Kapitel 2 · Integrale");
        for id in [s3, s4, l41, r41] {
            let r = t(id).rect;
            assert!(f.rect.x0 < r.x0 && r.x1 < f.rect.x1 && f.rect.y0 < r.y0 && r.y1 < f.rect.y1, "{id} in the frame");
        }
        for id in [s1, s2, s5] {
            assert!(!f.rect.intersects(&t(id).rect), "{id} outside the frame");
        }
        assert_eq!(t(s4).groups, vec![f.node.clone()]);
        // The board: wide, over the side columns, numbered on.
        let b = t(s5);
        assert!(b.is_board() && b.rect.width() == BOARD_W && b.number == 5);
        assert!(b.rect.x0 < map.columns[1].x0 && b.rect.x1 > map.columns[1].x1);
        // Everything inside the bounds, with the margin.
        for tile in &map.tiles {
            assert!(tile.rect.x0 >= MARGIN - 1e-3 && tile.rect.y0 >= MARGIN - 1e-3 && tile.rect.x1 <= map.bounds.x1 && tile.rect.y1 <= map.bounds.y1);
        }
        assert!(f.rect.x0 >= MARGIN - 1e-3 && f.rect.y0 - 12.0 >= MARGIN - 1e-3);
        // A dashed line from each page out to its side pages.
        assert_eq!(map.links.len(), 6);
        assert!(map.links.iter().all(|l| l.x1 - l.x0 > COL_GAP - 1.0));
    }

    #[test]
    fn rows_columns_groups_frames_and_presets_pick_their_pages() {
        let (nb, ids) = board_notebook();
        let [s1, r11, s2, l21, r21, r22, s3, s4, l41, r41, s5] = ids.as_slice() else { panic!() };
        nb.set_marked(&nb.outline(true).iter().find_map(|r| match r {
            OutlineRow::Sheet { node, sheet_id, .. } if sheet_id == s4 => Some(node.clone()),
            _ => None,
        }).unwrap(), true)
        .unwrap();
        let map = page_map(&nb.outline(true), &nb.marked());
        assert_eq!(map.row_ids(1), vec![l21.clone(), s2.clone(), r21.clone(), r22.clone()]);
        assert_eq!(map.column_ids(2), vec![r11.clone(), r21.clone(), r41.clone()]);
        assert_eq!(map.group_ids(&map.frames[0].node), vec![s3.clone(), l41.clone(), s4.clone(), r41.clone()]);
        assert_eq!(map.main_ids(), vec![s1.clone(), s2.clone(), s3.clone(), s4.clone(), s5.clone()]);
        assert_eq!(map.marked_ids(), vec![s4.clone()]);
        assert_eq!(map.all_ids().len(), 11);
        // A frame dragged over rows 1 and 2 (as on the board) takes all their pages.
        let r = Rect::new(0.0, map.rows[0].y0 - 10.0, map.bounds.x1, map.rows[1].y1 + 5.0);
        assert_eq!(map.in_frame(r), vec![s1.clone(), r11.clone(), l21.clone(), s2.clone(), r21.clone(), r22.clone()]);
        // A tap on a page finds it; beside every page: nothing.
        let c = map.tile(s3).unwrap().rect;
        assert_eq!(map.tile_at((c.x0 + c.x1) / 2.0, (c.y0 + c.y1) / 2.0).map(|t| t.sheet_id.as_str()), Some(s3.as_str()));
        assert!(map.tile_at(2.0, 2.0).is_none());
        // Toggling: some missing → all picked; all there → all dropped.
        let picked = vec![s2.clone()];
        let row = map.row_ids(1);
        let all = toggle(&picked, &row);
        assert_eq!(share(&row, &set(&all)), Share::All);
        assert_eq!(share(&row, &set(&picked)), Share::Some);
        assert!(toggle(&all, &row).is_empty());
        assert_eq!(toggle(&picked, &[]), picked, "nothing to toggle changes nothing");
    }

    #[test]
    fn the_pdf_order_follows_the_notebook_until_dragged_by_hand() {
        let (nb, ids) = board_notebook();
        let [s1, r11, s2, l21, r21, r22, _s3, s4, ..] = ids.as_slice() else { panic!() };
        let map = page_map(&nb.outline(true), &[]);
        let picked = vec![s4.clone(), r22.clone(), s1.clone(), l21.clone(), s2.clone(), r11.clone(), r21.clone()];
        let p = set(&picked);
        // Beside their page: the left one before it (as the export does), the right ones after.
        let inline = map.natural(&p, ExportOrder::Inline);
        assert_eq!(inline, vec![s1, r11, l21, s2, r21, r22, s4].into_iter().cloned().collect::<Vec<_>>());
        assert_eq!(inline, crate::import::export_list(&nb, Some(&picked), ExportOrder::Inline), "the map's order is the export's");
        let at_end = map.natural(&p, ExportOrder::SidesAtEnd);
        assert_eq!(at_end, crate::import::export_list(&nb, Some(&picked), ExportOrder::SidesAtEnd));
        // Without a hand-made order, merging is the natural order.
        assert_eq!(map.merged(&[], &p, ExportOrder::Inline), inline);
        // Page 4 dragged to the front, then page 2's right side page dropped and row 1's... kept.
        let hand = moved(&inline, 6, 0);
        assert_eq!(hand[0], *s4);
        let fewer: Vec<String> = picked.iter().filter(|i| *i != r21).cloned().collect();
        let after = map.merged(&hand, &set(&fewer), ExportOrder::Inline);
        assert_eq!(after, vec![s4, s1, r11, l21, s2, r22].into_iter().cloned().collect::<Vec<_>>());
        // Picked again: back right after the page before it in the notebook (2), not at the end.
        let again = map.merged(&after, &p, ExportOrder::Inline);
        assert_eq!(again, vec![s4, s1, r11, l21, s2, r21, r22].into_iter().cloned().collect::<Vec<_>>());
        // Page 1's side page dragged to the front, page 2 picked anew: after everything of the
        // notebook before it that is listed (page 1), not after the side page at the front.
        let two = [s1.clone(), r11.clone()];
        let front = moved(&map.natural(&set(&two), ExportOrder::Inline), 1, 0);
        let with = [s1.clone(), r11.clone(), s2.clone()];
        assert_eq!(map.merged(&front, &set(&with), ExportOrder::Inline), vec![r11.clone(), s1.clone(), s2.clone()]);
        // An id the map doesn't know is left out; moving past the end puts it last.
        assert_eq!(map.merged(&["x".to_string()], &set(&["x".to_string()]), ExportOrder::Inline), Vec::<String>::new());
        assert_eq!(moved(&inline, 0, 99).last(), Some(s1));
    }

    #[test]
    fn formats_boards_and_nested_groups_have_their_shape() {
        let nb = Notebook::create(1, "Formen").unwrap();
        let g = nb.add_group(None, 0, "Außen").unwrap();
        let h = nb.add_group(Some(&g), 0, "Innen").unwrap();
        let (p, landscape) = nb.add_sheet(Some(&h), 0, &SheetSpec { width: 842.0, height: 595.0, ..a4() }).unwrap();
        let (_, long) = nb.add_sheet(Some(&g), 1, &SheetSpec { width: 595.0, height: 14400.0, ..a4() }).unwrap();
        let (_, side_board) = nb.add_side_sheet(&p, Side::Right, 0, &SheetSpec::board()).unwrap();
        let (_, board) = nb.add_sheet(None, 1, &SheetSpec::board()).unwrap();
        let (b2, _) = nb.add_sheet(None, 2, &SheetSpec::board()).unwrap();
        let (_, beside) = nb.add_side_sheet(&b2, Side::Left, 0, &a4()).unwrap();
        let empty = nb.add_group(None, 3, "Leer").unwrap();
        let map = page_map(&nb.outline(true), &[]);
        let t = |id: &str| map.tile(id).unwrap();
        // Landscape wider than tall; a 5 m page shows its top (at most 1.8 its width).
        assert!(t(&landscape).rect.width() > t(&landscape).rect.height());
        let lr = t(&long).rect;
        assert!((lr.height() / lr.width() - MAX_ASPECT).abs() < 1e-3);
        // A board beside a page: 4:3 and small; a board alone: wide; with a side page: as wide as the column.
        let sb = t(&side_board).rect;
        assert!((sb.width() / sb.height() - 4.0 / 3.0).abs() < 1e-3);
        assert_eq!(t(&board).rect.width(), BOARD_W);
        let with = t(&map.rows[3].tiles.iter().map(|&i| map.tiles[i].sheet_id.clone()).find(|s| *s != beside).unwrap()).rect;
        assert!(with.width() < BOARD_W && !with.intersects(&t(&beside).rect));
        // Frames: the inner one inside the outer one; the outer holds both pages; an empty group still shows.
        let outer = map.frames.iter().find(|f| f.title == "Außen").unwrap();
        let inner = map.frames.iter().find(|f| f.title == "Innen").unwrap();
        assert!(outer.rect.x0 < inner.rect.x0 && inner.rect.x1 < outer.rect.x1 && outer.rect.y0 < inner.rect.y0 && inner.rect.y1 < outer.rect.y1);
        assert!(inner.rect.y0 < t(&landscape).rect.y0 && t(&landscape).rect.y1 < inner.rect.y1 && inner.rect.y1 < t(&long).rect.y0);
        assert!(t(&long).rect.y1 < outer.rect.y1);
        let e = map.frames.iter().find(|f| f.node == empty).unwrap();
        assert!(e.rect.height() > 0.0 && e.rect.y0 > t(&beside).rect.y1);
        assert!(map.frames.iter().position(|f| f.title == "Außen") < map.frames.iter().position(|f| f.title == "Innen"), "outer frames are drawn first");
        // Nothing overlaps.
        for (i, a) in map.tiles.iter().enumerate() {
            for b in &map.tiles[i + 1..] {
                assert!(!a.rect.intersects(&b.rect), "{} and {} overlap", a.sheet_id, b.sheet_id);
            }
        }
        // An empty notebook: an empty map with its margin.
        let none = page_map(&[], &[]);
        assert!(none.tiles.is_empty() && none.bounds.width() > 0.0);
    }

    #[test]
    fn zooming_steps_fits_and_keeps_the_map_in_view() {
        assert_eq!(zoom_step(0.4, true), 0.5);
        assert_eq!(zoom_step(0.4, false), 0.33);
        assert_eq!(zoom_step(0.45, false), 0.4);
        assert_eq!(zoom_step(1.5, true), 1.5);
        assert_eq!(zoom_step(0.2, false), 0.2);
        let (nb, _) = board_notebook();
        let map = page_map(&nb.outline(true), &[]);
        // A wide view shows the columns at half size, a narrow one at a quarter.
        assert_eq!(map.fit_zoom(4000.0, 900.0), 0.5);
        assert_eq!(map.fit_zoom(200.0, 900.0), 0.25);
        // Narrower than the view: in the middle; shorter: at the top; else within the map.
        let (x, y) = map.clamp_camera(500.0, -80.0, 0.25, 4000.0, 6000.0);
        assert!(x < 0.0 && y == 0.0);
        let (x, y) = map.clamp_camera(1e6, 1e6, 1.0, 400.0, 300.0);
        assert!((x - (map.bounds.width() - (400.0 - GUTTER_LEFT))).abs() < 1e-2 && (y - (map.bounds.height() - (300.0 - GUTTER_TOP))).abs() < 1e-2);
        // Zooming about a point keeps that point where it is.
        let (x, y) = zoom_about(100.0, 200.0, 0.4, 0.8, 300.0, 250.0);
        let before = ((300.0 - GUTTER_LEFT) / 0.4 + 100.0, (250.0 - GUTTER_TOP) / 0.4 + 200.0);
        let after = ((300.0 - GUTTER_LEFT) / 0.8 + x, (250.0 - GUTTER_TOP) / 0.8 + y);
        assert!((before.0 - after.0).abs() < 1e-3 && (before.1 - after.1).abs() < 1e-3);
    }
}
