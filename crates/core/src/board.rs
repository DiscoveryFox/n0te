//! A board turned into ordinary pages: work freely on the endless board, then, once only
//! corrections are left, make pages of it (easier to page through, print and export).
//!
//! Two ways, the same on every device:
//! - [`Split::Grid`]: pages of a chosen format laid over the content as a grid. Rows become main
//!   pages, columns their right side pages; rows and columns with nothing in them are left out.
//!   Every object (stroke, fill, text box, picture, graph, tape) goes whole to the page holding
//!   its centre, moved with it.
//! - [`Split::One`]: one page of its own size around everything (at most [`format::MAX_PT`]).
//!
//! The pages take the board's place in one step that can be taken back
//! ([`Notebook::replace_undoable`]); the board's own document stays as it was.

use crate::error::{Error, Result};
use crate::format;
use crate::ink::Rect;
use crate::notebook::{Background, Notebook, SheetSpec};
use crate::sheet::Sheet;
use crate::store::Library;

/// Room left around the content on the pages (pt).
pub const MARGIN: f32 = 28.0;

/// How a board becomes pages.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Split {
    /// Pages of `width` × `height` pt in a grid over the content.
    Grid { width: f32, height: f32 },
    /// One page around everything.
    One,
}

/// One new page: its row (a main page) and column (0 = the main page, then its right side
/// pages), the part of the board it shows (board points) and the objects it takes.
#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub row: usize,
    pub col: usize,
    pub area: Rect,
    pub objects: Vec<String>,
}

/// The pages a board becomes: their size and the cells row by row.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub width: f32,
    pub height: f32,
    pub rows: Vec<Vec<Cell>>,
}

impl Plan {
    /// How many pages (main and side pages).
    pub fn pages(&self) -> usize {
        self.rows.iter().map(Vec::len).sum()
    }

    /// The widest row (main page and its side pages).
    pub fn columns(&self) -> usize {
        self.rows.iter().map(Vec::len).max().unwrap_or(0)
    }
}

/// The box around these objects (None: there are none); what lies nowhere a page could be is
/// left out.
pub fn bounds_of(objects: &[(String, Rect)]) -> Option<Rect> {
    objects.iter().map(|(_, r)| *r).filter(usable).reduce(|a, b| a.union(&b))
}

/// The box around everything on the board (None: it is empty).
pub fn content_bounds(sheet: &Sheet) -> Option<Rect> {
    bounds_of(&sheet.object_boxes())
}

/// The size one page around `objects` would have (their box plus margin, at least
/// [`format::MIN_PT`]); None without objects.
pub fn one_page_size_of(objects: &[(String, Rect)]) -> Option<(f32, f32)> {
    let b = bounds_of(objects)?;
    Some(((b.x1 - b.x0 + 2.0 * MARGIN).max(format::MIN_PT), (b.y1 - b.y0 + 2.0 * MARGIN).max(format::MIN_PT)))
}

/// The size one page around everything on the board would have; None for an empty board.
pub fn one_page_size(sheet: &Sheet) -> Option<(f32, f32)> {
    one_page_size_of(&sheet.object_boxes())
}

/// Whether one page around everything fits within [`format::MAX_PT`].
pub fn fits_one_page(sheet: &Sheet) -> bool {
    one_page_size(sheet).is_some_and(|(w, h)| w <= format::MAX_PT && h <= format::MAX_PT)
}

/// Lays the pages over the board. Errors for an empty board, a page format out of range, and
/// for [`Split::One`] when the content is larger than a page may be.
pub fn plan(sheet: &Sheet, split: Split) -> Result<Plan> {
    plan_objects(sheet.object_boxes(), split)
}

/// [`plan`] for objects given with their boxes ([`Sheet::object_boxes`]): a dialog keeps them
/// and shows what each choice makes without reading the board again.
pub fn plan_objects(objects: Vec<(String, Rect)>, split: Split) -> Result<Plan> {
    // What lies nowhere a page could be (not a number, kilometres away: a damaged or hostile
    // document) is left out; it stays on the board, which "Rückgängig" brings back.
    let objects: Vec<(String, Rect)> = objects.into_iter().filter(|(_, r)| usable(r)).collect();
    let Some(b) = bounds_of(&objects) else { return Err(Error::Invalid("the board is empty".into())) };
    match split {
        Split::One => {
            let (w, h) = one_page_size_of(&objects).expect("content");
            if w > format::MAX_PT || h > format::MAX_PT {
                return Err(Error::Invalid(format!("{w:.0} × {h:.0} pt is larger than a page may be")));
            }
            // Centred on a page made larger to the smallest size.
            let (x0, y0) = ((b.x0 + b.x1 - w) / 2.0, (b.y0 + b.y1 - h) / 2.0);
            let cell = Cell { row: 0, col: 0, area: Rect::new(x0, y0, x0 + w, y0 + h), objects: objects.into_iter().map(|(id, _)| id).collect() };
            Ok(Plan { width: w, height: h, rows: vec![vec![cell]] })
        }
        Split::Grid { width, height } => {
            let ok = |v: f32| v.is_finite() && (format::MIN_PT..=format::MAX_PT).contains(&v);
            if !ok(width) || !ok(height) {
                return Err(Error::Invalid(format!("page size {width}×{height} pt is out of range")));
            }
            let grid = Grid::of(&objects, &b, width, height);
            let pages = grid.pages();
            if pages > MAX_PAGES as u64 {
                return Err(Error::Invalid(format!("{pages} pages, more than {MAX_PAGES}")));
            }
            let Grid { mut cells, used_cols, ox, oy } = grid;
            let mut out: Vec<Vec<Cell>> = Vec::new();
            let rows: Vec<u64> = cells.keys().map(|k| k.0).collect::<std::collections::BTreeSet<u64>>().into_iter().collect();
            for r in rows {
                // A row ends with its last page that holds something; columns empty in every
                // row are left out (only cells holding something exist at all).
                let Some(last) = used_cols.iter().rposition(|c| cells.contains_key(&(r, *c))) else { continue };
                let row = out.len();
                let mut line = Vec::with_capacity(last + 1);
                for (k, &c) in used_cols[..=last].iter().enumerate() {
                    let (x0, y0) = (ox + c as f32 * width, oy + r as f32 * height);
                    line.push(Cell { row, col: k, area: Rect::new(x0, y0, x0 + width, y0 + height), objects: cells.remove(&(r, c)).unwrap_or_default() });
                }
                out.push(line);
            }
            Ok(Plan { width, height, rows: out })
        }
    }
}

/// At most this many pages come out of a board (else the grid is refused: a larger format or
/// one page then).
pub const MAX_PAGES: usize = 500;

/// Positions further out than this (pt, about 3.5 km) are no place on a board.
const FAR: f32 = 1.0e7;

fn usable(r: &Rect) -> bool {
    [r.x0, r.y0, r.x1, r.y1].iter().all(|v| v.is_finite() && v.abs() <= FAR) && r.x0 <= r.x1 && r.y0 <= r.y1
}

/// How many pages the grid of `width` × `height` pages over `objects` makes (also when that
/// is more than [`MAX_PAGES`]: the dialogs say so).
pub fn grid_pages(objects: &[(String, Rect)], width: f32, height: f32) -> u64 {
    let objects: Vec<(String, Rect)> = objects.iter().filter(|(_, r)| usable(r)).cloned().collect();
    match bounds_of(&objects) {
        Some(b) if width > 0.0 && height > 0.0 => Grid::of(&objects, &b, width, height).pages(),
        _ => 0,
    }
}

/// The grid over a board: the cells holding something (row, column), the columns holding
/// something in any row (in order), where the first cell starts.
struct Grid {
    cells: std::collections::BTreeMap<(u64, u64), Vec<String>>,
    used_cols: Vec<u64>,
    ox: f32,
    oy: f32,
}

impl Grid {
    /// Each object to the cell holding its centre; `b` is their box.
    fn of(objects: &[(String, Rect)], b: &Rect, width: f32, height: f32) -> Grid {
        let (ox, oy) = (b.x0 - MARGIN, b.y0 - MARGIN);
        let mut cells: std::collections::BTreeMap<(u64, u64), Vec<String>> = std::collections::BTreeMap::new();
        for (id, r) in objects {
            let (cx, cy) = ((r.x0 as f64 + r.x1 as f64) / 2.0, (r.y0 as f64 + r.y1 as f64) / 2.0);
            let c = ((cx - ox as f64) / width as f64).floor().max(0.0) as u64;
            let row = ((cy - oy as f64) / height as f64).floor().max(0.0) as u64;
            cells.entry((row, c)).or_default().push(id.clone());
        }
        let used_cols: Vec<u64> = cells.keys().map(|k| k.1).collect::<std::collections::BTreeSet<u64>>().into_iter().collect();
        Grid { cells, used_cols, ox, oy }
    }

    /// Pages it makes: per row its pages up to the last one holding something.
    fn pages(&self) -> u64 {
        let mut last: std::collections::BTreeMap<u64, usize> = std::collections::BTreeMap::new();
        for (row, c) in self.cells.keys() {
            let k = self.used_cols.binary_search(c).unwrap_or(0);
            let e = last.entry(*row).or_insert(0);
            *e = (*e).max(k);
        }
        last.values().map(|k| *k as u64 + 1).sum()
    }
}

/// The pages of `plan` as sheets: each with the objects of its cell (moved onto it), made with
/// `peer`.
pub fn sheets(board: &Sheet, plan: &Plan, peer: u64) -> Result<Vec<Vec<Sheet>>> {
    plan.rows
        .iter()
        .map(|row| {
            row.iter()
                .map(|cell| {
                    let s = Sheet::create(peer)?;
                    board.copy_objects_into(&cell.objects, &s, -cell.area.x0, -cell.area.y0)?;
                    Ok(s)
                })
                .collect()
        })
        .collect()
}

/// Turns board `node` of notebook `nb` (stored as `notebook` in `lib`; its sheet `board`) into
/// the pages of `plan` with paper `background` / `spacing`: their documents are written, the
/// pages take the board's place (one step to take back, see [`Notebook::replace_undoable`]).
/// The notebook itself is the caller's to save. The new sheet ids (main pages first in each row).
pub fn convert(lib: &Library, nb: &Notebook, notebook: &str, node: &str, board: &Sheet, plan: &Plan, background: Background, spacing: f32) -> Result<Vec<Vec<String>>> {
    let made = sheets(board, plan, lib.peer())?;
    let spec = SheetSpec { width: plan.width, height: plan.height, background, spacing, pdf: None, gaps: Vec::new(), turns: 0, web: None };
    let pages: Vec<(SheetSpec, Vec<SheetSpec>)> = plan.rows.iter().map(|row| (spec.clone(), vec![spec.clone(); row.len().saturating_sub(1)])).collect();
    // The documents first: the pages never show up empty on another device.
    let ids = nb.replace_undoable(node, &pages)?;
    let mut out = Vec::with_capacity(ids.len());
    for ((main, rights), sheets) in ids.into_iter().zip(made) {
        let row: Vec<String> = std::iter::once(main).chain(rights).collect();
        for (id, sheet) in row.iter().zip(&sheets) {
            lib.save_sheet(notebook, id, sheet)?;
        }
        out.push(row);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ink::{Brush, InkPoint};
    use crate::notebook::{OutlineRow, Side};

    fn line(sheet: &Sheet, x0: f32, y0: f32, x1: f32, y1: f32) -> String {
        let pts: Vec<InkPoint> = (0..=10).map(|i| i as f32 / 10.0).map(|t| InkPoint { x: x0 + (x1 - x0) * t, y: y0 + (y1 - y0) * t, pressure: 0.5, t_ms: 0 }).collect();
        sheet.add_stroke(Brush::default(), &pts).unwrap()
    }

    #[test]
    fn an_empty_board_has_no_pages() {
        let s = Sheet::create(1).unwrap();
        assert!(plan(&s, Split::One).is_err());
        assert!(plan(&s, Split::Grid { width: 595.0, height: 842.0 }).is_err());
        assert_eq!(one_page_size(&s), None);
    }

    #[test]
    fn rows_become_pages_and_columns_side_pages_empty_ones_left_out() {
        let s = Sheet::create(1).unwrap();
        // Top left, top right two pages further (the column between stays empty), and a row
        // far below; nothing in the rows between.
        let a = line(&s, 0.0, 0.0, 100.0, 0.0);
        let b = line(&s, 1300.0, 10.0, 1400.0, 10.0);
        let c = line(&s, 50.0, 3000.0, 150.0, 3000.0);
        let p = plan(&s, Split::Grid { width: 595.0, height: 842.0 }).unwrap();
        assert_eq!(p.rows.len(), 2, "empty rows are left out: {p:?}");
        assert_eq!(p.rows[0].len(), 2, "the empty column in between is left out");
        assert_eq!(p.rows[1].len(), 1, "a row ends with its last page holding something");
        assert_eq!(p.rows[0][0].objects, vec![a]);
        assert_eq!(p.rows[0][1].objects, vec![b]);
        assert_eq!(p.rows[1][0].objects, vec![c]);
        assert_eq!((p.pages(), p.columns()), (3, 2));
        // The first cell starts a margin above and left of the content.
        let b = content_bounds(&s).unwrap();
        assert_eq!((p.rows[0][0].area.x0, p.rows[0][0].area.y0), (b.x0 - MARGIN, b.y0 - MARGIN));
    }

    #[test]
    fn an_object_goes_whole_to_the_page_of_its_centre() {
        let s = Sheet::create(1).unwrap();
        // Long line across the first page's edge, its centre on the second column.
        let long = line(&s, 300.0, 100.0, 1000.0, 100.0);
        let small = line(&s, 10.0, 100.0, 20.0, 100.0);
        let p = plan(&s, Split::Grid { width: 595.0, height: 842.0 }).unwrap();
        assert_eq!(p.rows[0][0].objects, vec![small]);
        assert_eq!(p.rows[0][1].objects, vec![long.clone()]);
        let made = sheets(&s, &p, 2).unwrap();
        let moved = made[0][1].stroke(&long).unwrap().expect("copied whole");
        let dx = -p.rows[0][1].area.x0;
        assert!((moved.points[0].x - (300.0 + dx)).abs() < 0.01 && moved.points.len() == 11, "{:?}", moved.points[0]);
        assert!(made[0][0].stroke(&long).unwrap().is_none());
    }

    #[test]
    fn one_page_holds_everything_up_to_the_largest_page() {
        let s = Sheet::create(1).unwrap();
        line(&s, -200.0, -50.0, 600.0, 300.0);
        s.add_text_box(700.0, 400.0, 200.0, 14.0, "Notiz").unwrap();
        let (w, h) = one_page_size(&s).unwrap();
        assert!(w > 1100.0 && h > 400.0, "{w}×{h}");
        let p = plan(&s, Split::One).unwrap();
        assert_eq!((p.pages(), p.width, p.height), (1, w, h));
        let made = sheets(&s, &p, 3).unwrap();
        let page = &made[0][0];
        assert_eq!(page.strokes().len(), 1);
        let t = &page.text_boxes()[0];
        assert!(t.x > 0.0 && t.x + t.w <= w + 0.5 && t.text == "Notiz", "{t:?}");
        // Larger than a page may be: only the grid.
        line(&s, 0.0, 0.0, 20000.0, 0.0);
        assert!(!fits_one_page(&s));
        assert!(plan(&s, Split::One).is_err());
        assert!(plan(&s, Split::Grid { width: 595.0, height: 842.0 }).is_ok());
    }

    #[test]
    fn every_kind_of_object_and_its_index_comes_along() {
        use crate::sheet::IndexLine;
        let s = Sheet::create(1).unwrap();
        let st = line(&s, 0.0, 0.0, 100.0, 20.0);
        let img = s.add_image(&"a".repeat(64), 10.0, 40.0, 80.0, 60.0).unwrap();
        let tape = s.add_tape(&crate::tape::Tape { x0: 0.0, y0: 120.0, x1: 100.0, y1: 120.0, w: 12.0, color: 0xFFB8C4D6 }).unwrap();
        let mut plot = crate::plot::Plot::centered(10.0, 150.0, 120.0, 90.0, 10.0, 0xFF202428, 1.2);
        plot.objs.push(crate::plot::Obj { id: "f".into(), def: "f(x) = x^2".into(), order: 0.0, style: Default::default() });
        let plot_id = s.add_plot(&plot).unwrap();
        s.set_index(&[IndexLine { key: "k1".into(), text: "Grenzwert".into(), alts: vec![], strokes: vec![st.clone()], x0: 0.0, y0: 0.0, x1: 100.0, y1: 20.0 }], &[]).unwrap();
        s.add_heading("Kapitel", std::slice::from_ref(&st)).unwrap();
        let p = plan(&s, Split::One).unwrap();
        let page = &sheets(&s, &p, 4).unwrap()[0][0];
        let ids: std::collections::HashSet<String> = page.object_boxes().into_iter().map(|(id, _)| id).collect();
        for id in [&st, &img, &tape, &plot_id] {
            assert!(ids.contains(id), "{id} came along");
        }
        assert_eq!(page.index_lines().iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), vec!["Grenzwert"]);
        assert_eq!(page.headings()[0].text, "Kapitel");
        // The graph still changes as before (its functions sit in a mergeable map).
        let mut g = page.plots()[0].clone();
        assert_eq!(g.objs.len(), 1);
        g.objs[0].def = "f(x) = x^3".into();
        page.set_plot(&g).unwrap();
        assert_eq!(page.plots()[0].objs[0].def, "f(x) = x^3");
        assert!(page.search("Grenzwert", 595.0).iter().any(|h| h.kind == crate::search::HitKind::Ink));
    }

    #[test]
    fn far_or_broken_positions_are_left_out_and_too_many_pages_refused() {
        let ok = ("a".to_string(), Rect::new(0.0, 0.0, 100.0, 10.0));
        // A picture with x = 1e30 or no number at all: no page for it, no panic.
        let objects = vec![ok.clone(), ("far".into(), Rect::new(1.0e30, 0.0, 1.0e30 + 10.0, 10.0)), ("nan".into(), Rect { x0: f32::NAN, y0: 0.0, x1: 1.0, y1: 1.0 })];
        let p = plan_objects(objects.clone(), Split::Grid { width: 595.0, height: 842.0 }).unwrap();
        assert_eq!(p.pages(), 1);
        assert_eq!(p.rows[0][0].objects, vec!["a".to_string()]);
        assert_eq!(plan_objects(objects, Split::One).unwrap().pages(), 1);
        // Strokes a million points apart: a few pages, nothing allocated for the space between.
        let apart = vec![ok.clone(), ("b".into(), Rect::new(1.0e6, 1.0e6, 1.0e6 + 50.0, 1.0e6 + 10.0))];
        let p = plan_objects(apart.clone(), Split::Grid { width: 595.0, height: 842.0 }).unwrap();
        assert_eq!((p.rows.len(), p.pages()), (2, 3), "two rows, the second with an empty main page");
        assert_eq!(grid_pages(&apart, 595.0, 842.0), 3);
        // A diagonal of 40 objects makes 40 rows of up to 40 pages: refused, the count told.
        let diagonal: Vec<(String, Rect)> = (0..40).map(|i| (format!("d{i}"), Rect::new(i as f32 * 2000.0, i as f32 * 2000.0, i as f32 * 2000.0 + 10.0, i as f32 * 2000.0 + 10.0))).collect();
        assert_eq!(grid_pages(&diagonal, 595.0, 842.0), 820);
        assert!(plan_objects(diagonal, Split::Grid { width: 595.0, height: 842.0 }).is_err());
    }

    #[test]
    fn the_pages_take_the_boards_place_and_one_undo_brings_it_back() {
        let root = std::env::temp_dir().join(format!("n0te-board-{}-{}", std::process::id(), crate::ids::new_id(7)));
        let lib = Library::open(&root).unwrap();
        let nb = lib.create_notebook("t").unwrap();
        let (_, first) = nb.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
        let (board_node, board_id) = nb.add_sheet(None, 1, &SheetSpec::board()).unwrap();
        nb.add_side_sheet(&board_node, Side::Left, 0, &SheetSpec::a4(Background::Lines)).unwrap();
        let (_, last) = nb.add_sheet(None, 2, &SheetSpec::a4(Background::Grid)).unwrap();
        let board = lib.load_sheet(&nb.id(), &board_id).unwrap();
        line(&board, 0.0, 0.0, 100.0, 0.0);
        line(&board, 0.0, 2000.0, 100.0, 2000.0);
        line(&board, 900.0, 2000.0, 1000.0, 2000.0);
        let p = plan(&board, Split::Grid { width: 595.0, height: 842.0 }).unwrap();
        let ids = convert(&lib, &nb, &nb.id(), &board_node, &board, &p, Background::Dots, 20.0).unwrap();
        assert_eq!(ids.iter().map(Vec::len).collect::<Vec<_>>(), vec![1, 2]);
        let mains = |nb: &Notebook| -> Vec<(String, usize, usize)> {
            nb.outline(true).into_iter().filter_map(|r| if let OutlineRow::Sheet { sheet_id, left, right, .. } = r { Some((sheet_id, left.len(), right.len())) } else { None }).collect()
        };
        let after = mains(&nb);
        assert_eq!(after.iter().map(|m| m.0.clone()).collect::<Vec<_>>(), vec![first.clone(), ids[0][0].clone(), ids[1][0].clone(), last.clone()]);
        assert_eq!((after[1].1, after[1].2), (1, 0), "the board's side page went to the first new page");
        assert_eq!(after[2].2, 1, "the second row has a side page");
        let spec = &nb.sheet_specs()[&ids[1][1]];
        assert_eq!((spec.width, spec.height, spec.background), (595.0, 842.0, Background::Dots));
        assert_eq!(lib.load_sheet(&nb.id(), &ids[1][1]).unwrap().strokes().len(), 1);
        // One undo: the board is back where it was, the pages are gone.
        assert!(nb.undo_delete().unwrap());
        let back = mains(&nb);
        assert_eq!(back.iter().map(|m| m.0.clone()).collect::<Vec<_>>(), vec![first, board_id, last]);
        assert_eq!(back[1].1, 1, "with its side page");
        let _ = std::fs::remove_dir_all(root);
    }
}
