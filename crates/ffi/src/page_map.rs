//! "Seiten teilen" as a map (core `page_map`, 1.0): the notebook's pages in rows and columns,
//! groups as frames, what a tap, a frame or a preset picks, and the PDF's order.

use std::collections::HashSet;
use std::sync::Arc;

use n0te_core::ink::Rect;
use n0te_core::notebook::ExportOrder;
use n0te_core::page_map::{self, PageMap};

use crate::pdf::PdfService;
use crate::video::FfiVideoExport;
use crate::{FfiSheetSpec, N0teError, NotebookHandle, lock};

type R<T> = Result<T, N0teError>;

/// A page on the map (map units: dp at 100 %). `side`: 0 a main page, -1, -2 … left, 1, 2 …
/// right; `of`: how many its row has on that side.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiMapTile {
    pub sheet_id: String,
    pub node: String,
    pub side: i32,
    pub of: u32,
    pub number: u32,
    pub row: u32,
    pub column: u32,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub spec: FfiSheetSpec,
    pub title: String,
    pub groups: Vec<String>,
    pub marked: bool,
}

/// A row: its number, from `y0` to `y1`, its pages left to right.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiMapRow {
    pub number: u32,
    pub y0: f32,
    pub y1: f32,
    pub ids: Vec<String>,
}

/// A column: `side` 0 the pages, -n the n-th to the left, n to the right; `of` on that side.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiMapColumn {
    pub side: i32,
    pub of: u32,
    pub x0: f32,
    pub x1: f32,
    pub ids: Vec<String>,
}

/// A group's frame (outer ones first) and its pages (also those in groups inside it).
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiMapFrame {
    pub node: String,
    pub title: String,
    pub depth: u32,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub ids: Vec<String>,
}

/// Everything to draw: the pages (in reading order), rows, columns, frames, the dashed lines
/// to side pages (x0, x1, y each), and the map's size.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiPageMap {
    pub tiles: Vec<FfiMapTile>,
    pub rows: Vec<FfiMapRow>,
    pub columns: Vec<FfiMapColumn>,
    pub frames: Vec<FfiMapFrame>,
    pub links: Vec<f32>,
    pub width: f32,
    pub height: f32,
}

/// The map of one notebook, to ask what to pick and in which order.
#[derive(uniffi::Object)]
pub struct PageMapHandle {
    map: PageMap,
}

fn order_of(sides_at_end: bool) -> ExportOrder {
    if sides_at_end { ExportOrder::SidesAtEnd } else { ExportOrder::Inline }
}

fn set(v: &[String]) -> HashSet<&str> {
    v.iter().map(String::as_str).collect()
}

#[uniffi::export]
impl NotebookHandle {
    /// Every page laid out as a map (groups opened: pages in folded groups too).
    pub fn page_map(&self) -> Arc<PageMapHandle> {
        let nb = lock(&self.nb);
        Arc::new(PageMapHandle { map: page_map::page_map(&nb.outline(true), &nb.marked()) })
    }

    /// The pages `sheet_ids` as a PDF in exactly that order (each once) at `path`; with videos
    /// as `videos` says (null: a notebook without videos). Returns the number of pages.
    pub fn export_listed_to_file(&self, pdf: Arc<PdfService>, sheet_ids: Vec<String>, path: String, videos: Option<FfiVideoExport>) -> R<u32> {
        match videos {
            Some(v) => self.export_videos_by(pdf, Some(sheet_ids), ExportOrder::AsListed, path, v),
            None => {
                let (bytes, pages) = self.export_bytes_by(&pdf, Some(sheet_ids), ExportOrder::AsListed)?;
                n0te_core::store::write_atomic(std::path::Path::new(&path), &bytes)?;
                Ok(pages)
            }
        }
    }
}

#[uniffi::export]
impl PageMapHandle {
    /// What to draw.
    pub fn layout(&self) -> FfiPageMap {
        let m = &self.map;
        FfiPageMap {
            tiles: m
                .tiles
                .iter()
                .map(|t| FfiMapTile {
                    sheet_id: t.sheet_id.clone(),
                    node: t.node.clone(),
                    side: t.side,
                    of: t.of,
                    number: t.number,
                    row: t.row as u32,
                    column: t.column as u32,
                    x0: t.rect.x0,
                    y0: t.rect.y0,
                    x1: t.rect.x1,
                    y1: t.rect.y1,
                    spec: t.spec.clone().into(),
                    title: t.title.clone(),
                    groups: t.groups.clone(),
                    marked: t.marked,
                })
                .collect(),
            rows: m.rows.iter().enumerate().map(|(i, r)| FfiMapRow { number: r.number, y0: r.y0, y1: r.y1, ids: m.row_ids(i) }).collect(),
            columns: m.columns.iter().enumerate().map(|(i, c)| FfiMapColumn { side: c.side, of: c.of, x0: c.x0, x1: c.x1, ids: m.column_ids(i) }).collect(),
            frames: m
                .frames
                .iter()
                .map(|f| FfiMapFrame { node: f.node.clone(), title: f.title.clone(), depth: f.depth, x0: f.rect.x0, y0: f.rect.y0, x1: f.rect.x1, y1: f.rect.y1, ids: m.group_ids(&f.node) })
                .collect(),
            links: m.links.iter().flat_map(|l| [l.x0, l.x1, l.y]).collect(),
            width: m.bounds.width(),
            height: m.bounds.height(),
        }
    }

    pub fn all_ids(&self) -> Vec<String> {
        self.map.all_ids()
    }

    pub fn main_ids(&self) -> Vec<String> {
        self.map.main_ids()
    }

    pub fn marked_ids(&self) -> Vec<String> {
        self.map.marked_ids()
    }

    /// The pages a frame dragged from (x0, y0) to (x1, y1) touches (map units).
    pub fn in_frame(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<String> {
        self.map.in_frame(Rect::new(x0, y0, x1, y1))
    }

    /// The page at (x, y) (map units), if any.
    pub fn tile_at(&self, x: f32, y: f32) -> Option<String> {
        self.map.tile_at(x, y).map(|t| t.sheet_id.clone())
    }

    /// The picked pages in the order the notebook gives the PDF.
    pub fn order(&self, picked: Vec<String>, sides_at_end: bool) -> Vec<String> {
        self.map.natural(&set(&picked), order_of(sides_at_end))
    }

    /// The PDF's order after the picks changed, keeping what was dragged by hand (`prev`).
    pub fn merged(&self, prev: Vec<String>, picked: Vec<String>, sides_at_end: bool) -> Vec<String> {
        self.map.merged(&prev, &set(&picked), order_of(sides_at_end))
    }

    /// The zoom the map opens with in a view `w` × `h` (dp).
    pub fn fit_zoom(&self, w: f32, h: f32) -> f32 {
        self.map.fit_zoom(w, h)
    }

    /// The view's top left (map units) kept so the map stays in view: [x, y].
    pub fn clamp_camera(&self, x: f32, y: f32, zoom: f32, w: f32, h: f32) -> Vec<f32> {
        let (x, y) = self.map.clamp_camera(x, y, zoom, w, h);
        vec![x, y]
    }
}

/// A tap on a row number, column name, group name or a dragged frame: all of `ids` picked →
/// dropped, else the missing ones picked too.
#[uniffi::export]
pub fn page_map_toggle(picked: Vec<String>, ids: Vec<String>) -> Vec<String> {
    page_map::toggle(&picked, &ids)
}

/// How many of `ids` are picked: 0 none, 1 some, 2 all.
#[uniffi::export]
pub fn page_map_share(ids: Vec<String>, picked: Vec<String>) -> u8 {
    match page_map::share(&ids, &set(&picked)) {
        page_map::Share::None => 0,
        page_map::Share::Some => 1,
        page_map::Share::All => 2,
    }
}

/// `order` with the entry at `from` moved to `to`.
#[uniffi::export]
pub fn page_map_moved(order: Vec<String>, from: u32, to: u32) -> Vec<String> {
    page_map::moved(&order, from as usize, to as usize)
}

/// The map's − (`up` false) or + from `now`.
#[uniffi::export]
pub fn page_map_zoom_step(now: f32, up: bool) -> f32 {
    page_map::zoom_step(now, up)
}

/// The view's top left after zooming from `from` to `to` about (sx, sy) (in the view, dp): [x, y].
#[uniffi::export]
pub fn page_map_zoom_about(x: f32, y: f32, from: f32, to: f32, sx: f32, sy: f32) -> Vec<f32> {
    let (x, y) = page_map::zoom_about(x, y, from, to, sx, sy);
    vec![x, y]
}

/// The map's fixed measures: the strips for the row numbers (left) and column names (top), dp,
/// and how far it zooms.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiMapLimits {
    pub gutter_left: f32,
    pub gutter_top: f32,
    pub min_zoom: f32,
    pub max_zoom: f32,
}

#[uniffi::export]
pub fn page_map_limits() -> FfiMapLimits {
    FfiMapLimits { gutter_left: page_map::GUTTER_LEFT, gutter_top: page_map::GUTTER_TOP, min_zoom: page_map::MIN_ZOOM, max_zoom: page_map::MAX_ZOOM }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FfiBackground, NoteLibrary};

    #[test]
    fn the_map_crosses_the_ffi_and_picks_and_orders_through_it() {
        let dir = std::env::temp_dir().join(format!("n0te-ffi-page-map-{}", n0te_core::ids::new_id(5)));
        let lib = NoteLibrary::open(dir.to_string_lossy().into_owned()).unwrap();
        let nb = lib.create_notebook("Karte".into()).unwrap();
        let a4 = FfiSheetSpec { width: 595.0, height: 842.0, background: FfiBackground::Grid, spacing: 20.0, pdf_blob: None, pdf_page: 0, gaps: vec![], turns: 0, web_url: None };
        let p1 = nb.add_sheet(None, 0, a4.clone()).unwrap();
        let p2 = nb.add_sheet(None, 1, a4.clone()).unwrap();
        let r1 = nb.add_side_sheet(p1[0].clone(), true, 0, a4.clone()).unwrap();
        let map = nb.page_map();
        let l = map.layout();
        assert_eq!(l.tiles.len(), 3);
        assert_eq!(l.rows.len(), 2);
        assert_eq!(l.columns.iter().map(|c| c.side).collect::<Vec<_>>(), vec![0, 1]);
        assert_eq!(l.links.len(), 3);
        assert!(l.width > 0.0 && l.height > 0.0);
        let t = &l.tiles[1];
        assert_eq!((t.sheet_id.as_str(), t.side, t.of), (r1[1].as_str(), 1, 1));
        assert_eq!(map.tile_at((t.x0 + t.x1) / 2.0, (t.y0 + t.y1) / 2.0), Some(r1[1].clone()));
        let row = l.rows[0].ids.clone();
        let picked = page_map_toggle(vec![], row.clone());
        assert_eq!(page_map_share(row.clone(), picked.clone()), 2);
        assert_eq!(map.order(vec![p2[1].clone(), r1[1].clone(), p1[1].clone()], true), vec![p1[1].clone(), p2[1].clone(), r1[1].clone()]);
        let hand = page_map_moved(map.order(picked.clone(), false), 1, 0);
        assert_eq!(hand, vec![r1[1].clone(), p1[1].clone()]);
        let mut more = picked.clone();
        more.push(p2[1].clone());
        assert_eq!(map.merged(hand, more, false), vec![r1[1].clone(), p1[1].clone(), p2[1].clone()]);
        assert_eq!(page_map_zoom_step(0.4, true), 0.5);
        assert!(page_map_limits().min_zoom < page_map_limits().max_zoom);
        let _ = std::fs::remove_dir_all(dir);
    }
}
